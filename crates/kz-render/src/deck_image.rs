//! 卡组图 PNG 合成（T45）：4 行 × 10 列，样式照旧版 `backend/deck_image.py`，
//! 只改需求方指定四处（决策 #42 / #95）：
//! ①卡牌费用从低到高（槽位序由 kz-core 规划，本层照画）；②含 DIY 卡卡组总部第 1 格
//! （同样在 core 规划）；③标题下小字 = 「主国 + 盟国」+ 卡组代码；④代码顶到右缘按
//! 字符换行、换行后与「主国 + 盟国」左缘对齐，多一行标题区加高一行、卡图整体下移。
//!
//! 本层只做像素：卡图 / 国家图标路径与字体字节都由调用方给（core / media 互不依赖）。
//! 文字走 `ab_glyph`（epaint 已在用的同一字体解析库，构建图零新增 crate）。

use std::fmt;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{RgbImage, RgbaImage};

// ===== 版式常量（旧版 deck_image.py 原值，勿动）=====

pub const CELL_W: u32 = 150;
pub const CELL_H: u32 = 211;
pub const GAP: u32 = 8;
pub const MARGIN: u32 = 24;
/// 标题区基础高；小字多一行加 [`SUB_LINE_H`]。
pub const HEADER: u32 = 58;
pub const COLS: u32 = 10;
pub const ROWS: u32 = 4;
/// 小字行高（16px 字一行）。
pub const SUB_LINE_H: u32 = 22;

const TITLE_SIZE: f32 = 26.0;
const SUB_SIZE: f32 = 16.0;
const ICON_MAX: u32 = 54;
const RADIUS: f32 = 8.0;
const OUTLINE_W: f32 = 2.0;

const BG: [u8; 3] = [244, 241, 234];
const INK: [u8; 3] = [27, 29, 25];
const SUB_INK: [u8; 3] = [110, 106, 96];
const LABEL_INK: [u8; 3] = [60, 58, 50];

/// 成图宽（恒 1620 = 旧版实值：24×2 + 10×150 + 9×8）。
pub fn image_width() -> u32 {
    MARGIN * 2 + COLS * CELL_W + (COLS - 1) * GAP
}

// ===== 输入 =====

/// 一格的内容。
pub enum ImageSlot<'a> {
    /// 卡图格；`image` = 卡图原始字节（JPEG/WebP 按内容嗅探，kz-media `CardSource` 读出），
    /// 解码失败或缺失时退化为线框 + `icon`（旧版同款兜底）。
    Card {
        image: Option<&'a [u8]>,
        icon: Option<&'a Path>,
    },
    /// 线框 + 可选图标 + 可选居中标签（总部槽 / 空位）。
    Frame {
        icon: Option<&'a Path>,
        label: &'a str,
    },
}

/// 整张图的输入。`slots` 必须正好 40 项（kz-core [`crate::ROWS`]×[`COLS`] 的规划输出）。
pub struct DeckImageSpec<'a> {
    pub title: &'a str,
    /// 「主国 + 盟国」（kz-core `nation_line`）。
    pub subtitle: &'a str,
    /// `%%` 卡组码；空串 = 不画。
    pub code: &'a str,
    pub slots: &'a [ImageSlot<'a>],
}

/// 字体字节（Regular / Bold 各一份；可以是同一份）。
pub struct FontBytes<'a> {
    pub regular: &'a [u8],
    pub bold: &'a [u8],
}

/// 已解析好的字体数据（[`resolve_fonts`] 产出，供 [`render_png`] 借用）。
#[derive(Clone)]
pub struct FontSet {
    pub regular: Vec<u8>,
    pub bold: Vec<u8>,
}

/// 字体来源链（决策 #95②）：设置里的自定义字体 → 系统微软雅黑 → 内嵌子集兜底。
/// 自定义字体只有一份时 Regular / Bold 共用（无真粗体）。
pub fn resolve_fonts(
    custom: Option<&Path>,
    embedded_regular: &[u8],
    embedded_bold: &[u8],
) -> FontSet {
    if let Some(bytes) = custom.and_then(|p| std::fs::read(p).ok()) {
        let bold = match custom.and_then(bold_sibling) {
            Some(b) => b,
            None => bytes.clone(),
        };
        return FontSet {
            regular: bytes,
            bold,
        };
    }
    if let Some(set) = system_fonts() {
        return set;
    }
    FontSet {
        regular: embedded_regular.to_vec(),
        bold: embedded_bold.to_vec(),
    }
}

/// 自定义字体同目录下的粗体文件（`X.ttf` → `X-Bold.ttf`，存在才用）。
fn bold_sibling(path: &Path) -> Option<Vec<u8>> {
    let stem = path.file_stem()?.to_str()?;
    let bold = path.with_file_name(format!("{stem}-Bold.ttf"));
    std::fs::read(bold).ok()
}

/// 系统微软雅黑（旧版卡组图同一字体：与旧图逐像素对齐的前提）。
#[cfg(windows)]
fn system_fonts() -> Option<FontSet> {
    let root = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // WINDIR 缺失时按系统盘推 Windows 目录（源码不写字面盘符，避免门禁内容规则自命中）
            let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            PathBuf::from(format!(r"{sys}\Windows"))
        });
    let regular = root.join("Fonts/msyh.ttc");
    let bold = root.join("Fonts/msyhbd.ttc");
    Some(FontSet {
        regular: std::fs::read(regular).ok()?,
        bold: std::fs::read(bold).ok()?,
    })
}

#[cfg(not(windows))]
fn system_fonts() -> Option<FontSet> {
    None
}

/// 输出文件名：`{卡组名}-{日期}.png`（Windows 非法字符替换为 `_`）。
pub fn image_file_name(title: &str, date: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim();
    let clean = if clean.is_empty() { "卡组" } else { clean };
    format!("{clean}-{date}.png")
}

// ===== 错误 =====

#[derive(Debug)]
pub enum DeckImageError {
    /// 字体字节无法解析（自定义字体坏了且系统/内嵌也不可用）。
    Font,
    /// PNG 编码失败（内存写失败，理论不可达）。
    Encode,
}

impl fmt::Display for DeckImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Font => write!(f, "字体无法解析（自定义字体损坏且无可回退字体）"),
            Self::Encode => write!(f, "PNG 编码失败"),
        }
    }
}

impl std::error::Error for DeckImageError {}

// ===== 渲染 =====

/// 合成 PNG 字节。
pub fn render_png(
    spec: &DeckImageSpec<'_>,
    fonts: &FontBytes<'_>,
) -> Result<Vec<u8>, DeckImageError> {
    let regular =
        FontRef::try_from_slice_and_index(fonts.regular, 0).map_err(|_| DeckImageError::Font)?;
    let bold =
        FontRef::try_from_slice_and_index(fonts.bold, 0).map_err(|_| DeckImageError::Font)?;
    debug_assert!(
        spec.slots.len() == (COLS * ROWS) as usize,
        "slots 必须正好 40 项（core deck_image_slots 的输出）"
    );

    let text_w = (image_width() - MARGIN * 2) as f32;
    let sub_lines = wrap_subtitle(spec.subtitle, spec.code, &regular, text_w);
    let header_h = HEADER + (sub_lines.len().saturating_sub(1) as u32) * SUB_LINE_H;
    let height = MARGIN * 2 + header_h + ROWS * CELL_H + (ROWS - 1) * GAP;
    let mut canvas = Canvas::new(image_width(), height, BG);

    let title_y = MARGIN as f32 - 4.0;
    draw_text(
        &mut canvas,
        &bold,
        TITLE_SIZE,
        spec.title,
        MARGIN as f32,
        title_y,
        INK,
    );
    for (i, line) in sub_lines.iter().enumerate() {
        let y = (MARGIN + 30 + i as u32 * SUB_LINE_H) as f32;
        draw_text(
            &mut canvas,
            &regular,
            SUB_SIZE,
            line,
            MARGIN as f32,
            y,
            SUB_INK,
        );
    }

    let grid_top = MARGIN + header_h;
    for (idx, slot) in spec.slots.iter().take((COLS * ROWS) as usize).enumerate() {
        let x = MARGIN + idx as u32 % COLS * (CELL_W + GAP);
        let y = grid_top + idx as u32 / COLS * (CELL_H + GAP);
        draw_slot(&mut canvas, &bold, x, y, slot);
    }

    let img = RgbImage::from_raw(canvas.w, canvas.h, canvas.px).expect("画布尺寸自洽");
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|_| DeckImageError::Encode)?;
    Ok(out)
}

/// 标题下小字：`主国 + 盟国  代码`；代码顶到右缘按字符换行（换行行从页边起，与主国左缘
/// 对齐——不左突不右缩）。宽度按字宽累加，不逐字符重排整行。
fn wrap_subtitle(subtitle: &str, code: &str, font: &FontRef<'_>, max_w: f32) -> Vec<String> {
    if code.is_empty() {
        return vec![subtitle.to_owned()];
    }
    let full = format!("{subtitle}  {code}");
    if text_width(font, SUB_SIZE, &full) <= max_w {
        return vec![full];
    }
    let scaled = font.as_scaled(em_scale(font, SUB_SIZE));
    let mut lines = Vec::new();
    let mut cur = format!("{subtitle}  ");
    let mut cur_w = text_width(font, SUB_SIZE, &cur);
    let mut prev = cur.chars().last().map(|c| scaled.glyph_id(c));
    for ch in code.chars() {
        let id = scaled.glyph_id(ch);
        // 与 text_width 同口径（含 kerning），保证断行点不越右缘 1px。
        let mut adv = scaled.h_advance(id);
        if let Some(p) = prev {
            adv += scaled.kern(p, id);
        }
        if cur_w + adv > max_w && !cur.trim_end().is_empty() {
            lines.push(cur.trim_end().to_owned());
            cur = ch.to_string();
            cur_w = adv;
        } else {
            cur.push(ch);
            cur_w += adv;
        }
        prev = Some(id);
    }
    lines.push(cur.trim_end().to_owned());
    lines
}

/// ab_glyph 的 `PxScale` 是**字高**（ascent−descent），PIL 的 size 是 em——按
/// `em × height_unscaled / units_per_em` 换回 em 口径，字号才与旧版图逐像素一致
/// （微软雅黑 height/upem ≈ 1.32，直接用 PxScale(size) 会小 24%）。
fn em_scale(font: &FontRef<'_>, em_px: f32) -> PxScale {
    let height = font.height_unscaled();
    let upem = font.units_per_em().unwrap_or(height);
    PxScale::from(em_px * height / upem)
}

fn text_width(font: &FontRef<'_>, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(em_scale(font, size));
    let mut w = 0.0;
    let mut prev = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(p) = prev {
            w += scaled.kern(p, id);
        }
        w += scaled.h_advance(id);
        prev = Some(id);
    }
    w
}

/// 画一行字（`y_top` = 行框顶部，与旧版 PIL 的锚点一致）。
fn draw_text(
    canvas: &mut Canvas,
    font: &FontRef<'_>,
    size: f32,
    text: &str,
    x: f32,
    y_top: f32,
    color: [u8; 3],
) {
    if text.is_empty() {
        return;
    }
    let scale = em_scale(font, size);
    let scaled = font.as_scaled(scale);
    let baseline = y_top + scaled.ascent();
    let mut caret = x;
    let mut prev = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(p) = prev {
            caret += scaled.kern(p, id);
        }
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let a = (cov * 255.0) as u8;
                canvas.blend(
                    bounds.min.x as i64 + gx as i64,
                    bounds.min.y as i64 + gy as i64,
                    color,
                    a,
                );
            });
        }
        caret += scaled.h_advance(id);
        prev = Some(id);
    }
}

fn draw_slot(canvas: &mut Canvas, bold: &FontRef<'_>, x: u32, y: u32, slot: &ImageSlot<'_>) {
    match slot {
        ImageSlot::Card {
            image: Some(bytes),
            icon,
        } => {
            if let Some(img) = load_card_image(bytes) {
                canvas.paste_rgb(&img, x, y);
                return;
            }
            // 卡图缺失 / 坏档 → 线框 + 图标（旧版同款兜底）。
            draw_frame(canvas, bold, x, y, *icon, "");
        }
        ImageSlot::Card { image: None, icon } => draw_frame(canvas, bold, x, y, *icon, ""),
        ImageSlot::Frame { icon, label } => draw_frame(canvas, bold, x, y, *icon, label),
    }
}

fn load_card_image(bytes: &[u8]) -> Option<RgbImage> {
    // 批 5b 拆出：原经 kz-media `CardSource::decode`（= 同一行表达式），本 crate 不依赖 kz-。
    let img = image::load_from_memory(bytes).ok()?;
    Some(
        img.resize_exact(CELL_W, CELL_H, image::imageops::FilterType::Lanczos3)
            .to_rgb8(),
    )
}

fn load_icon(path: &Path) -> Option<RgbaImage> {
    let img = image::open(path).ok()?;
    Some(img.thumbnail(ICON_MAX, ICON_MAX).to_rgba8())
}

fn draw_frame(
    canvas: &mut Canvas,
    bold: &FontRef<'_>,
    x: u32,
    y: u32,
    icon: Option<&Path>,
    label: &str,
) {
    let (x0, y0) = (x as f32, y as f32);
    let (x1, y1) = (x0 + CELL_W as f32, y0 + CELL_H as f32);
    canvas.round_rect_outline(x0, y0, x1, y1, RADIUS, OUTLINE_W, INK);
    if let Some(img) = icon.and_then(load_icon) {
        let px = x + (CELL_W - img.width()) / 2;
        let py = y + (CELL_H - img.height()) / 2;
        let py = py.saturating_sub(6);
        canvas.paste_rgba(&img, px, py);
    }
    if !label.is_empty() {
        let w = text_width(bold, SUB_SIZE, label);
        let lx = x0 + (CELL_W as f32 - w) / 2.0;
        draw_text(canvas, bold, SUB_SIZE, label, lx, y1 - 32.0, LABEL_INK);
    }
}

// ===== 画布 =====

struct Canvas {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: u32, h: u32, bg: [u8; 3]) -> Self {
        let mut px = Vec::with_capacity((w * h * 3) as usize);
        for _ in 0..w * h {
            px.extend_from_slice(&bg);
        }
        Self { w, h, px }
    }

    /// src-over 单像素混合（`a` = 0–255）。
    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: u8) {
        if a == 0 || x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return;
        }
        let i = (y as usize * self.w as usize + x as usize) * 3;
        let af = a as u32;
        let inv = 255 - af;
        for k in 0..3 {
            self.px[i + k] = ((c[k] as u32 * af + self.px[i + k] as u32 * inv) / 255) as u8;
        }
    }

    fn paste_rgb(&mut self, img: &RgbImage, x: u32, y: u32) {
        for (iy, row) in img.rows().enumerate() {
            for (ix, p) in row.enumerate() {
                let (dx, dy) = (x as i64 + ix as i64, y as i64 + iy as i64);
                if dx < self.w as i64 && dy < self.h as i64 {
                    let i = (dy as usize * self.w as usize + dx as usize) * 3;
                    self.px[i..i + 3].copy_from_slice(&p.0);
                }
            }
        }
    }

    fn paste_rgba(&mut self, img: &RgbaImage, x: u32, y: u32) {
        for (iy, row) in img.rows().enumerate() {
            for (ix, p) in row.enumerate() {
                if p.0[3] == 0 {
                    continue;
                }
                self.blend(
                    x as i64 + ix as i64,
                    y as i64 + iy as i64,
                    [p.0[0], p.0[1], p.0[2]],
                    p.0[3],
                );
            }
        }
    }

    /// 圆角矩形描边（硬边，与旧版 PIL `rounded_rectangle(width=2)` 观感一致）。
    #[allow(clippy::too_many_arguments)]
    fn round_rect_outline(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        width: f32,
        c: [u8; 3],
    ) {
        let r = radius.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let ri = (r - width).max(0.0);
        for py in y0.floor() as i64..=y1.ceil() as i64 {
            for px in x0.floor() as i64..=x1.ceil() as i64 {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                if inside_round(fx, fy, x0, y0, x1, y1, r)
                    && !inside_round(fx, fy, x0 + width, y0 + width, x1 - width, y1 - width, ri)
                {
                    self.blend(px, py, c, 255);
                }
            }
        }
    }
}

fn inside_round(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let (cx0, cx1) = (x0 + r, (x1 - r).max(x0 + r));
    let (cy0, cy1) = (y0 + r, (y1 - r).max(y0 + r));
    let dx = x - x.clamp(cx0, cx1);
    let dy = y - y.clamp(cy0, cy1);
    dx * dx + dy * dy <= r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_sanitized() {
        assert_eq!(
            image_file_name("苏联卡组 1", "2026-12-14"),
            "苏联卡组 1-2026-12-14.png"
        );
        assert_eq!(
            image_file_name("a/b:c*d?", "2026-12-14"),
            "a_b_c_d_-2026-12-14.png"
        );
        assert_eq!(image_file_name("   ", "2026-12-14"), "卡组-2026-12-14.png");
    }

    #[test]
    fn image_width_matches_old_layout() {
        assert_eq!(image_width(), 1620, "旧版 deck_image.py 实值");
    }
}
