//! F11 取证快照（T94，决策 #50 通道 B；`debug_assertions` + `dev-shot` feature 双门）。
//!
//! 进程内一键：窗口 rect / DPI / 页面状态 → meta.json，物理像素拷屏 → PNG，
//! 落 `userdata/dev/shots/`（旧名 `用户数据_user` 存在则沿用）。替代外部 PowerShell 取证链
//! （坑 #21 遮挡与 Add-Type 冷启动、坑 #24 PrintWindow 不可信、IME 拦截、坐标手测）。
//!
//! 实现口径：
//! - 拷屏 = `GetDC(0)` + `BitBlt`——与外部验证可信的 CopyFromScreen 同一条路线；
//!   **勿改 PrintWindow**：egui GPU 窗口在 WM_PRINT 同步重绘路径错乱（坑 #24）。
//! - Win32 只手写 `extern "system"` 声明（9 个函数），不引 windows crate（#25）。
//! - 遮挡纪律保留：拍到遮挡物属预期行为，用户操作机器时停止取证（坑 #21）。
//! - 连拍（决策 #72）：按住 Shift+F11 期间每帧一张 / 脚本通道 `KARZS_DEV_SHOT=burst:<场景>`；
//!   拍时只存原始像素（静止帧丢弃），收拍后 [`Burst::save`] 统一编码成 `f11-burst-<时间>/`。
//! - meta.json 手写拼接：serde_json 不进主依赖（#25）；值均来自固定枚举 / 数字，
//!   转义函数兜底引号、反斜杠与控制字符。

// Win32 结构按 API 文档原名（RECT/POINT/BITMAPINFO*），改驼峰反而失配。
#![allow(clippy::upper_case_acronyms)]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context};

/// 本帧已知状态（main.rs 的 F11 钩子传入，避免 dev_shot 反向依赖页面层）。
pub struct ShotMeta<'a> {
    /// 页面路由（Debug 名，如 "Cards"）。
    pub route: &'a str,
    /// 卡牌库模式标签（TopBar 计数口径，随模式 T18）。
    pub mode: &'a str,
    /// 当前命中数。
    pub hit_count: usize,
}

/// F11 入口：取句柄 → 拷屏存 PNG → 落 meta.json → 返回 toast 文本。
/// `hwnd` 由调用方提供（S1 解耦：sw 主路径 winit Window，
/// 双后端同一条 BitBlt 拷屏链）。
pub fn capture(hwnd: isize, out_dir: PathBuf, meta: &ShotMeta<'_>) -> anyhow::Result<String> {
    std::fs::create_dir_all(&out_dir)
        .with_context(|| format!("建目录失败：{}", out_dir.display()))?;

    let (epoch, stamp) = local_timestamp();
    let name = format!("f11-{stamp}");
    let png_path = out_dir.join(format!("{name}.png"));
    let json_path = out_dir.join(format!("{name}.json"));

    let (geo, img) = grab(hwnd)?;
    img.save(&png_path)
        .with_context(|| format!("写 PNG 失败：{}", png_path.display()))?;
    std::fs::write(&json_path, render_meta(&name, epoch, &stamp, &geo, meta))
        .with_context(|| format!("写 meta 失败：{}", json_path.display()))?;

    Ok(format!(
        "F11 快照已存 {name}（{}×{} @{}dpi）",
        geo.shot_w, geo.shot_h, geo.dpi
    ))
}

/// 连拍会话（决策 #72）：每帧收一张原始像素，收拍后 [`Burst::save`] 统一编码。
/// 编码不在拍的途中做——debug 下编一张 PNG 要上百毫秒，180–300ms 的动画边拍边编只来得及两三张。
#[derive(Default)]
pub struct Burst {
    /// 首帧时刻与窗口几何。
    first: Option<(f64, Geo)>,
    /// （相对首帧的毫秒数，原始像素）。
    frames: Vec<(u32, image::RgbaImage)>,
}

/// 连拍内存上限（原始像素累计）：窗口很大时按它提前收拍，防吃内存。
const BURST_MAX_BYTES: usize = 256 << 20;

impl Burst {
    /// 拷屏并收一帧。和上一张完全相同（界面静止）的丢弃；
    /// `Ok(false)` = 已到内存上限，调用方该收拍。
    pub fn push(&mut self, now_s: f64, hwnd: isize) -> anyhow::Result<bool> {
        let (geo, img) = grab(hwnd)?;
        Ok(self.keep(now_s, geo, img, BURST_MAX_BYTES))
    }

    fn keep(&mut self, now_s: f64, geo: Geo, img: image::RgbaImage, max_bytes: usize) -> bool {
        let t0 = self.first.get_or_insert((now_s, geo)).0;
        if self.frames.last().is_none_or(|(_, last)| last != &img) {
            let ms = ((now_s - t0) * 1000.0).round() as u32;
            self.frames.push((ms, img));
        }
        let frame_bytes = self
            .first
            .as_ref()
            .map_or(0, |(_, g)| (g.shot_w * g.shot_h * 4) as usize);
        self.frames.len() * frame_bytes <= max_bytes
    }

    /// 统一编码落盘：`f11-burst-<时间>/NN.png` + meta.json（每帧相对首帧的毫秒数）。
    pub fn save(self, out_dir: PathBuf, meta: &ShotMeta<'_>) -> anyhow::Result<String> {
        anyhow::ensure!(
            !self.frames.is_empty(),
            "连拍一帧都没收到（窗口句柄缺失或拷屏失败）"
        );
        let (epoch, stamp) = local_timestamp();
        let name = format!("f11-burst-{stamp}");
        let dir = out_dir.join(&name);
        std::fs::create_dir_all(&dir).with_context(|| format!("建目录失败：{}", dir.display()))?;
        let mut frames = Vec::with_capacity(self.frames.len());
        for (i, (ms, img)) in self.frames.iter().enumerate() {
            let file = format!("{i:02}.png");
            let path = dir.join(&file);
            img.save(&path)
                .with_context(|| format!("写 PNG 失败：{}", path.display()))?;
            frames.push(format!("{{\"file\": {}, \"ms\": {ms}}}", json_str(&file)));
        }
        let (dpi, win, client) = match self.first {
            Some((_, g)) => (g.dpi, g.win, g.client),
            None => (0, [0; 4], [0; 4]),
        };
        let json = format!(
            "{{\n  \"dir\": {},\n  \"ts_local\": {},\n  \"ts_epoch\": {},\n  \"dpi\": {},\n  \
             \"window_rect_phys\": [{}, {}, {}, {}],\n  \"client_rect_phys\": [{}, {}, {}, {}],\n  \
             \"route\": {},\n  \"mode\": {},\n  \"hit_count\": {},\n  \"frames\": [{}],\n  \"note\": {}\n}}\n",
            json_str(&name),
            json_str(&stamp),
            epoch,
            dpi,
            win[0],
            win[1],
            win[2],
            win[3],
            client[0],
            client[1],
            client[2],
            client[3],
            json_str(meta.route),
            json_str(meta.mode),
            meta.hit_count,
            frames.join(", "),
            json_str("F11 连拍（决策 #72；ms = 相对首帧；静止帧已丢弃）"),
        );
        std::fs::write(dir.join("meta.json"), json)
            .with_context(|| format!("写 meta 失败：{}", dir.display()))?;
        Ok(format!(
            "连拍 {} 张已存 {name}（{}×{} @{}dpi）",
            frames.len(),
            win[2],
            win[3],
            dpi
        ))
    }
}

#[cfg(all(test, debug_assertions, feature = "dev-shot"))]
mod tests {
    //! 连拍收帧规则：静止帧丢弃、毫秒数相对首帧、到内存上限就报收拍。
    use super::*;

    fn frame(px: u8) -> image::RgbaImage {
        image::RgbaImage::from_raw(1, 1, vec![px, 0, 0, 255]).expect("1×1 缓冲合法")
    }

    /// 1×1 窗口：每帧 4 字节。
    fn geo() -> Geo {
        Geo {
            dpi: 96,
            win: [0; 4],
            client: [0; 4],
            shot_w: 1,
            shot_h: 1,
        }
    }

    #[test]
    fn burst_drops_still_frames_and_reports_cap() {
        let mut b = Burst::default();
        assert!(b.keep(100.5, geo(), frame(1), 8), "首帧");
        b.keep(100.52, geo(), frame(1), 8);
        assert_eq!(b.frames.len(), 1, "与上一张相同的帧（界面静止）应丢弃");
        assert!(b.keep(100.546, geo(), frame(2), 8));
        assert_eq!(
            b.frames.iter().map(|(ms, _)| *ms).collect::<Vec<_>>(),
            [0, 46]
        );
        // 每帧 4 字节、上限 8：第三张不同的帧超限 → 报收拍（本帧仍收下，首尾都有）。
        assert!(!b.keep(100.6, geo(), frame(3), 8));
        assert_eq!(b.frames.len(), 3);
    }
}

// --- Win32 声明与最小结构（只声明用到的，字段名按 Windows 文档） ---

#[repr(C)]
#[derive(Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmi_header: BITMAPINFOHEADER,
    /// 32bpp BI_RGB 不取色调表，占位 1 项满足结构布局。
    bmi_colors: [u32; 1],
}

/// `TIME_ZONE_INFORMATION` 的 172 字节裸布局（172 = 43 × 4）；只用首字段 bias。
#[repr(C)]
struct Tzi([u32; 43]);

const SRCCOPY: u32 = 0x00CC_0020;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

#[link(name = "user32")]
extern "system" {
    fn GetWindowRect(hwnd: isize, rect: *mut RECT) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut RECT) -> i32;
    fn ClientToScreen(hwnd: isize, point: *mut POINT) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn CreateCompatibleBitmap(hdc: isize, width: i32, height: i32) -> isize;
    fn SelectObject(hdc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> isize;
    fn DeleteDC(hdc: isize) -> isize;
    fn BitBlt(
        dst: isize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: isize,
        x_src: i32,
        y_src: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: isize,
        bmp: isize,
        start: u32,
        lines: u32,
        bits: *mut u8,
        bi: *mut BITMAPINFO,
        usage: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTimeZoneInformation(tzi: *mut Tzi) -> u32;
}

/// 屏幕 DC（GetDC(0)），Drop 时 ReleaseDC。
struct ScreenDc(isize);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // Safety:句柄来自本函数链路的 GetDC(0)，仅在此释放一次。
        unsafe {
            ReleaseDC(0, self.0);
        }
    }
}

/// 兼容 DC + 选中位图，Drop 时按序恢复并清理（含早退路径）。
struct MemDc {
    dc: isize,
    bmp: isize,
    old: isize,
}

impl Drop for MemDc {
    fn drop(&mut self) {
        // Safety:dc/bmp 成对来自 CreateCompatibleDC + CreateCompatibleBitmap，
        // old 为 SelectObject 返回的原对象，按「恢复选中 → 删位图 → 删 DC」顺序清理。
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

/// 拷屏产物几何信息（meta.json 用）。
struct Geo {
    dpi: u32,
    /// 窗口 rect（物理像素，含标题栏）：[left, top, width, height]。
    win: [i32; 4],
    /// 客户区（物理像素，屏幕坐标）：[left, top, width, height]。
    client: [i32; 4],
    shot_w: u32,
    shot_h: u32,
}

/// 拷屏：GetDC(0) + BitBlt（窗口 rect 物理像素）→ GetDIBits 负高度
/// top-down BGRA → RGBA。
fn grab(hwnd: isize) -> anyhow::Result<(Geo, image::RgbaImage)> {
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    // Safety:RECT 指针指向栈上合法结构；hwnd 来自自身窗口句柄。
    unsafe {
        if GetWindowRect(hwnd, &mut wr) == 0 {
            bail!("GetWindowRect 失败");
        }
        if GetClientRect(hwnd, &mut cr) == 0 {
            bail!("GetClientRect 失败");
        }
    }
    let mut cp = POINT {
        x: cr.left,
        y: cr.top,
    };
    // Safety:POINT 指针指向栈上合法结构。
    unsafe {
        if ClientToScreen(hwnd, &mut cp) == 0 {
            bail!("ClientToScreen 失败");
        }
    }
    // 老系统 GetDpiForWindow 可能返回 0，按 96（100%）兜底。
    let dpi = {
        // Safety:常数句柄调用。
        let d = unsafe { GetDpiForWindow(hwnd) };
        if d == 0 {
            96
        } else {
            d
        }
    };

    let w = (wr.right - wr.left) as u32;
    let h = (wr.bottom - wr.top) as u32;
    if w == 0 || h == 0 {
        bail!("窗口尺寸为 0（窗口最小化？）");
    }

    // Safety:以下句柄链 screen_dc → mem → bmp 均为本次调用的局部资源，
    // RAII（ScreenDc/MemDc）保证早退时按序释放；指针均指向栈上/本地缓冲。
    unsafe {
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            bail!("GetDC(0) 失败");
        }
        let _screen = ScreenDc(screen_dc);

        let mem = CreateCompatibleDC(screen_dc);
        if mem == 0 {
            bail!("CreateCompatibleDC 失败");
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w as i32, h as i32);
        if bmp == 0 {
            bail!("CreateCompatibleBitmap 失败");
        }
        let old = SelectObject(mem, bmp);
        let _mem = MemDc { dc: mem, bmp, old };

        // 源 = 屏幕 DC 的窗口左上角（物理像素）；与外部 CopyFromScreen 同口径。
        if BitBlt(
            mem, 0, 0, w as i32, h as i32, screen_dc, wr.left, wr.top, SRCCOPY,
        ) == 0
        {
            bail!("BitBlt 失败");
        }

        let mut bi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w as i32,
                bi_height: -(h as i32), // 负高度 = top-down 行序，免翻转
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0; 1],
        };
        let mut buf = vec![0u8; w as usize * 4 * h as usize];
        let lines = GetDIBits(mem, bmp, 0, h, buf.as_mut_ptr(), &mut bi, DIB_RGB_COLORS);
        if lines != h as i32 {
            bail!("GetDIBits 失败（{lines}/{h} 行）");
        }

        // 32bpp = BGRA（X 未用），换序成 RGBA。
        for px in buf.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }

        let img = image::RgbaImage::from_raw(w, h, buf).context("像素缓冲尺寸不匹配")?;

        Ok((
            Geo {
                dpi,
                win: [wr.left, wr.top, w as i32, h as i32],
                client: [cp.x, cp.y, cr.right - cr.left, cr.bottom - cr.top],
                shot_w: w,
                shot_h: h,
            },
            img,
        ))
    }
}

/// meta.json 手写拼接（字段固定；字符串过 json_str 转义兜底）。
fn render_meta(name: &str, epoch: u64, stamp: &str, geo: &Geo, meta: &ShotMeta<'_>) -> String {
    format!(
        "{{\n  \"file\": {},\n  \"ts_local\": {},\n  \"ts_epoch\": {},\n  \
         \"dpi\": {},\n  \"window_rect_phys\": [{}, {}, {}, {}],\n  \
         \"client_rect_phys\": [{}, {}, {}, {}],\n  \"route\": {},\n  \"mode\": {},\n  \
         \"hit_count\": {},\n  \"note\": {}\n}}\n",
        json_str(&format!("{name}.png")),
        json_str(stamp),
        epoch,
        geo.dpi,
        geo.win[0],
        geo.win[1],
        geo.win[2],
        geo.win[3],
        geo.client[0],
        geo.client[1],
        geo.client[2],
        geo.client[3],
        json_str(meta.route),
        json_str(meta.mode),
        meta.hit_count,
        json_str("T94 F11 取证快照（debug + dev-shot，决策 #50 通道 B）"),
    )
}

/// 最小 JSON 字符串转义（引号 / 反斜杠 / 控制字符；UTF-8 直接合法内嵌）。
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// (epoch 秒, "YYYYMMDD-HHMMSS" 本地时间)。
/// 时区 = UTC − bias（GetTimeZoneInformation 分钟值，中国 −480 → UTC+8）；
/// 取不到时按 UTC 落盘（debug 取证，误差可接受）。
fn local_timestamp() -> (u64, String) {
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // i64 全程（负 bias = 加偏移），防 as u64 回绕；上界远未触及（64 位到 2262 年）。
    let local = (epoch as i64 - (tz_bias_minutes() as i64) * 60).max(0) as u64;
    let (y, m, d) = civil_from_days((local / 86_400) as i64);
    let sod = local % 86_400;
    (
        epoch,
        format!(
            "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
            sod / 3_600,
            (sod % 3_600) / 60,
            sod % 60
        ),
    )
}

/// 时区 bias（分钟，UTC = local + bias）。
fn tz_bias_minutes() -> i32 {
    let mut tzi = Tzi([0; 43]);
    // Safety:tzi 指向栈上合法结构；返回值（未知/标准/夏令时）不影响 bias 可用。
    let _ = unsafe { GetTimeZoneInformation(&mut tzi) };
    i32::from_ne_bytes(tzi.0[0].to_ne_bytes())
}

/// 天数（1970-01-01 = 0）→ (年, 月, 日)；Howard Hinnant civil_from_days 算法。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
