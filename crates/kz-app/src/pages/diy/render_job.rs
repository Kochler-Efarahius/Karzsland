//! 后台渲染链（T77 任务卡：渲染放后台线程）。
//!
//! 管线（T70 mpsc + 任务 id 丢弃模式同构）：
//! `改输入 → mark_dirty（35ms 防抖）→ 发 [`RenderJob`]（自增 id）→ 常驻工作线程
//! latest-wins 排干 → [`kz_render::diy_render::render_card`] 出 1000×1404 RGBA →
//! mpsc 回主线程 → 帧首 [`super::DiyPage::poll`] 按 id 匹配采纳（过期丢弃）→
//! 上传纹理`。计算在途界面照常响应；取消 = id 失配丢弃，在途跑完自然消亡。
//!
//! 字体：[`DiyFonts::load`] 在工作线程首任务时按 `font_roots` 顺序加载一次常驻
//! （生产 = 先 `data/diy-assets/fonts-private` 后 `data/diy-assets/fonts`；测试 =
//! 仅 `fonts`——公开仓不含私字体，路径由 App 装配注入，本层不写死）。
//!
//! 插画传递：位图以 `Arc<RgbaImage>` 进任务（工作副本常驻，任务侧零解码）。
//! [`ArtLayer`] 收 owned 位图（kz-render 公开面如此），每任务一次像素 memcpy——
//! 与卡面合成同量级，挂账实机：若明显偏慢再给 kz-render 加 Arc 入口。
//!
//! 国家 / 兵种 → 素材名映射（T75 偏差 D8 的调用方职责，[`build_style`] 收口）：
//! 旧版 renderCanvas L196-219 + frameAsset L112-124 口径——
//! - 国标条：单位 = `{素材名}陆军`（中立 = `中立单位`）；指令 = 素材名；
//! - 右上徽记 = 素材名（澳新映射英国由 [`kz_render::diy_render::nation`] 承担）；
//! - 种类 = 兵种短名（反制 → `反制指令`）。
//!
//! 成品缩略（保存时）：416×585 = 官方卡图尺寸（旧版 thumbCanvas L500-508 口径），
//! [`downscale_rgba`] 面积均值重采样 + [`kz_render::encode_png_rgba`]。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use image::RgbaImage;
use kz_core::diy::{diy_nation_code, DiyCardFull, DiyTemplateKind};
use kz_render::diy_render::{self, nation, ArtLayer, CardStyle, DiyFonts, Template};

use super::state::Mode;

/// 插画层输入（工作副本位图 + 旧版 offsetX/Y、artScale、artHeight 三参数）。
#[derive(Clone)]
pub struct ArtInput {
    pub image: Arc<RgbaImage>,
    pub scale: f32,
    pub height: f32,
    pub offset: (f32, f32),
}

impl ArtInput {
    /// 从工作副本取插画三参数（diy.js payload offsetX/Y/artScale/artHeight 同名）。
    pub fn from_card(image: Arc<RgbaImage>, card: &DiyCardFull) -> Self {
        Self {
            image,
            scale: card.layout.art_scale as f32,
            height: card.layout.art_height as f32,
            offset: (card.layout.offset_x as f32, card.layout.offset_y as f32),
        }
    }
}

/// 后台任务：(请求 id, 卡面样式, 插画输入, 自定义种类图)。全 owned / Arc（Send）。
pub struct RenderJob {
    pub id: u64,
    pub style: CardStyle,
    pub art: Option<ArtInput>,
    /// 自定义种类图（type 预设应用 / 载入卡后入栈；kz-media 公开面收 owned
    /// 位图，每任务一次 memcpy——与插画通道同口径，挂账实机）。
    pub type_image: Option<Arc<RgbaImage>>,
}

/// 回包：(请求 id, 结果)。`Err` = 结构性素材缺失 / 解码失败，画布保留旧帧。
pub struct RenderDone {
    pub id: u64,
    pub result: Result<RgbaImage, String>,
}

/// 常驻渲染线程句柄（发送端全 drop = recv 断开 = 线程自然退出，kz-media worker
/// 池通道生命周期同口径）。
pub struct Renderer {
    tx: Sender<RenderJob>,
    rx: Receiver<RenderDone>,
}

impl Renderer {
    /// 启动工作线程。`card_make_dir` = `data/diy-assets/CardMake/`；
    /// `font_roots` = 字体根目录按序（App 装配注入）。`ctx` = 回包唤醒句柄——
    /// 事件驱动的 sw 循环无输入不醒，回包只进通道的话 UI 会睡到下次交互才采纳；
    /// 工作线程回包后 `request_repaint` 一帧（kz-media 纹理池同款通道生命周期，
    /// 采纳后不再唤醒——静止零重绘保持）。
    pub fn spawn(ctx: egui::Context, card_make_dir: PathBuf, font_roots: Vec<PathBuf>) -> Self {
        let (job_tx, job_rx) = channel::<RenderJob>();
        let (done_tx, done_rx) = channel::<RenderDone>();
        std::thread::Builder::new()
            .name("diy-render".to_owned())
            .spawn(move || worker(ctx, job_rx, done_tx, card_make_dir, font_roots))
            .expect("DIY 渲染线程启动失败");
        Self {
            tx: job_tx,
            rx: done_rx,
        }
    }

    /// 提交渲染请求（latest-wins：线程侧只算最新一份）。
    pub fn send(&self, job: RenderJob) {
        // 发送失败仅发生在页面销毁后（接收端已 drop），静默丢弃。
        let _ = self.tx.send(job);
    }

    /// 排空回包，取最新一条（旧帧直接丢弃）。
    pub fn try_recv(&self) -> Option<RenderDone> {
        let mut latest = None;
        while let Ok(msg) = self.rx.try_recv() {
            latest = Some(msg);
        }
        latest
    }
}

/// 工作线程主循环：recv → 排干积压只留最新 → 首次加载字体常驻 → 渲染 → 回包。
fn worker(
    ctx: egui::Context,
    rx: Receiver<RenderJob>,
    tx: Sender<RenderDone>,
    card_make_dir: PathBuf,
    font_roots: Vec<PathBuf>,
) {
    let mut fonts: Option<DiyFonts> = None;
    while let Ok(job) = rx.recv() {
        let mut latest = job;
        while let Ok(later) = rx.try_recv() {
            latest = later;
        }
        let RenderJob {
            id,
            mut style,
            art,
            type_image,
        } = latest;
        style.art = art.map(|a| ArtLayer {
            image: (*a.image).clone(),
            scale: a.scale,
            height: a.height,
            offset: a.offset,
        });
        style.type_image = type_image.map(|t| (*t).clone());
        let f = fonts.get_or_insert_with(|| {
            let roots: Vec<&std::path::Path> = font_roots.iter().map(|p| p.as_path()).collect();
            DiyFonts::load(&roots)
        });
        let result = diy_render::render_card(&card_make_dir, f, &style)
            .map_err(|e| format!("卡面渲染失败：{e}"));
        if tx.send(RenderDone { id, result }).is_err() {
            break; // 接收端已销毁（页面 drop）。
        }
        ctx.request_repaint(); // 唤醒 UI 采纳回包（无此则事件循环睡到下次输入）。
    }
}

/// 工作副本 + 模式 → 渲染样式（字段映射见模块头；插画不在此装配——走
/// [`RenderJob::art`] 免拷贝通道）。四模式样式全装配（渲染器四模板全支持）。
/// 自定义种类图走 [`RenderJob::type_image`] 通道（T78 预设应用 / 载入卡）。
pub fn build_style(card: &DiyCardFull, mode: Mode) -> CardStyle {
    let code = diy_nation_code(card.nation);
    let nat = nation::nation(code);
    let template = match mode {
        Mode::Common(k) => match k {
            DiyTemplateKind::Order => Template::Order,
            _ => Template::Unit,
        },
        Mode::Location => Template::Location,
        Mode::Flash => Template::Flash,
        Mode::Preset => Template::Unit,
    };
    let unit = template == Template::Unit;
    // 国标条素材（renderCanvas L215-219）：单位「{国}陆军」（中立「中立单位」）；
    // 其余（指令 / 总部 / 闪卡）= 素材名（总部 / 闪卡不消费 bar_stem，装配完整防漏）。
    let bar_stem = if unit {
        if nat.neutral {
            "中立单位".to_owned()
        } else {
            format!("{}陆军", nat.asset_name)
        }
    } else {
        nat.asset_name.to_owned()
    };
    // 种类素材（renderCanvas L201-203）：闪卡走短名（反制不并词）；common 反制
    // →「反制指令」，其余兵种短名直用。
    let branch = nation::flash_branch(&card.card_type);
    let category_stem = if template != Template::Flash && card.card_type == "反制" {
        "反制指令".to_owned()
    } else {
        branch.type_stem.to_owned()
    };
    CardStyle {
        template,
        nation: code.to_owned(),
        bar_stem,
        emblem_stem: nat.asset_name.to_owned(),
        category_stem,
        rarity: Some(card.rarity.as_str().to_owned()),
        set_icon: non_empty(card.set_icon.clone()),
        cost: card.cost.map(u32::from),
        action_cost: card.action_cost.map(u32::from),
        attack: card.attack.map(u32::from),
        defense: card.defense.map(u32::from),
        name: card.name.clone(),
        name_size: Some(card.layout.name_size as f32),
        name_light: !card.layout.name_color_deep,
        name_dday: card.layout.name_dday,
        name_latin_offset: card.layout.name_latin_offset as f32,
        keywords: card.keywords.clone(),
        keyword_height: card.layout.keyword_height as f32,
        text: card.text.clone(),
        text_size: Some(card.layout.text_size as f32),
        text_offset: card.layout.text_offset as f32,
        overall_height: card.layout.overall_height as f32,
        text_latin_offset: Some(card.layout.text_latin_offset as f32),
        symbol_height: card.layout.symbol_height as f32,
        text_custom: card.layout.text_custom,
        show_country: card.layout.show_country,
        show_number: card.layout.show_number,
        show_category: card.layout.show_category,
        show_footer: card.layout.show_footer,
        footer_text: card.layout.footer_text.clone(),
        footer_size: Some(card.layout.footer_size as f32),
        footer_offset: (
            card.layout.footer_offset_x as f32,
            card.layout.footer_offset_y as f32,
        ),
        bar_show: card.layout.bar_show,
        bar_rgb: card.layout.bar_rgb,
        cost_offset: card.layout.cost_offset as f32,
        action_offset: card.layout.action_offset as f32,
        stat_offset: card.layout.stat_offset as f32,
        category_scale: Some(card.layout.category_scale as f32),
        category_offset: (
            card.layout.category_offset_x as f32,
            card.layout.category_offset_y as f32,
        ),
        set_icon_scale: Some(card.layout.set_icon_scale as f32),
        set_icon_offset: (
            card.layout.set_icon_offset_x as f32,
            card.layout.set_icon_offset_y as f32,
        ),
        country_offset: (
            card.layout.country_offset_x as f32,
            card.layout.country_offset_y as f32,
        ),
        art: None,
        type_image: None,
        unit_type: card.card_type.clone(),
        flash_color: card.flash_color.as_str().to_owned(),
        flash_text_black: card.flash_text.as_str() == "black",
        english_name: card.english_name.clone(),
        hq_defense: Some(u32::from(card.hq_defense)),
        country_scale: Some(card.layout.country_scale as f32),
    }
}

fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 416×585 成品缩略重采样（面积均值；非整数比 1000/416 ≈ 2.404，盒内按源像素
/// 覆盖度加权）。`src` = RGBA 行主序。
pub fn downscale_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let (dw, dh) = (dw.max(1), dh.max(1));
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let fx = f64::from(sw) / f64::from(dw);
    let fy = f64::from(sh) / f64::from(dh);
    for dy in 0..dh {
        let y0 = ((dy as f64 * fy).floor() as u32).min(sh - 1);
        let y1 = ((((dy + 1) as f64) * fy).ceil() as u32).clamp(y0 + 1, sh);
        for dx in 0..dw {
            let x0 = ((dx as f64 * fx).floor() as u32).min(sw - 1);
            let x1 = ((((dx + 1) as f64) * fx).ceil() as u32).clamp(x0 + 1, sw);
            let mut acc = [0f64; 4];
            let mut wsum = 0f64;
            for y in y0..y1 {
                let wy = fy.min(f64::from(y + 1)) - (dy as f64 * fy).max(f64::from(y));
                for x in x0..x1 {
                    let wx = fx.min(f64::from(x + 1)) - (dx as f64 * fx).max(f64::from(x));
                    if wx <= 0.0 || wy <= 0.0 {
                        continue;
                    }
                    let w = wx * wy;
                    let i = ((y * sw + x) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += f64::from(src[i + c]) * w;
                    }
                    wsum += w;
                }
            }
            let o = ((dy * dw + dx) * 4) as usize;
            let k = if wsum > 0.0 { 1.0 / wsum } else { 1.0 };
            for c in 0..4 {
                out[o + c] = (acc[c] * k).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// base64 编码（[`kz_core::diy::decode_image`] 严格字母表的对偶实现；标准字母表
/// + `=` 补齐。插画 data URL 组装用，kz-core 只解不编）。
pub fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let pad = 3 - chunk.len();
        for i in 0..4 - pad {
            out.push(T[((n >> (18 - i * 6)) & 63) as usize] as char);
        }
        for _ in 0..pad {
            out.push('=');
        }
    }
    out
}

/// 组 PNG data URL（保存缩略 / 插画落库共用格式）。
pub fn png_data_url(rgba: &[u8], w: u32, h: u32) -> Option<String> {
    let png = kz_render::encode_png_rgba(rgba, w, h)?;
    Some(format!("data:image/png;base64,{}", base64_encode(&png)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::diy::DiyLayout;

    fn sample_card() -> DiyCardFull {
        DiyCardFull {
            nation: kz_core::Nation::UnitedStates,
            card_type: "反制".to_owned(),
            ..DiyCardFull::default()
        }
    }

    #[test]
    fn build_style_maps_nation_stems() {
        // 单位：美国 → bar「美国陆军」；徽记「美国」；反制 → 种类「反制指令」。
        let s = build_style(&sample_card(), Mode::Common(DiyTemplateKind::Unit));
        assert_eq!(s.nation, "05美国");
        assert_eq!(s.bar_stem, "美国陆军");
        assert_eq!(s.emblem_stem, "美国");
        assert_eq!(s.category_stem, "反制指令");
        assert_eq!(s.template, Template::Unit);
        assert_eq!(s.rarity.as_deref(), Some("普通"), "T73 拍板默认普通");
        assert_eq!(s.name_size, Some(90.0), "旧版初值 90");
    }

    #[test]
    fn build_style_order_bar_uses_asset_name() {
        let s = build_style(&sample_card(), Mode::Common(DiyTemplateKind::Order));
        assert_eq!(s.template, Template::Order);
        assert_eq!(s.bar_stem, "美国", "指令国标条 = 素材名（L217-218）");
        assert_eq!(s.category_stem, "反制指令");
    }

    #[test]
    fn build_style_neutral_unit_bar() {
        let card = DiyCardFull {
            nation: kz_core::Nation::Neutral,
            ..DiyCardFull::default()
        };
        let s = build_style(&card, Mode::Common(DiyTemplateKind::Unit));
        assert_eq!(s.nation, "11中立");
        assert_eq!(s.bar_stem, "中立单位", "L219 中立单位条");
        assert_eq!(s.emblem_stem, "中立");
    }

    #[test]
    fn build_style_layout_passthrough() {
        let mut card = sample_card();
        card.layout = DiyLayout {
            name_size: 60.0,
            name_color_deep: true,
            keyword_height: -10.0,
            text_size: 80.0,
            text_custom: true,
            bar_show: true,
            bar_rgb: [1, 2, 3],
            ..DiyLayout::default()
        };
        card.keywords = vec!["闪击".to_owned()];
        card.set_icon = String::new();
        let s = build_style(&card, Mode::default());
        assert_eq!(s.name_size, Some(60.0));
        assert!(!s.name_light, "深色卡名 = name_color_deep");
        assert_eq!(s.keyword_height, -10.0);
        assert_eq!(s.text_size, Some(80.0));
        assert!(s.text_custom);
        assert!(s.bar_show);
        assert_eq!(s.bar_rgb, [1, 2, 3]);
        assert!(s.set_icon.is_none(), "空套装不画角标");
        assert_eq!(s.keywords, vec!["闪击"]);
        assert!(s.art.is_none(), "插画走任务通道不进样式");
    }

    #[test]
    fn downscale_rgba_averages_boxes() {
        // 2×2 全 255 → 1×1 应为 255。
        let src = vec![255u8; 16];
        assert_eq!(downscale_rgba(&src, 2, 2, 1, 1), vec![255u8; 4]);
        // 2×2 半黑半白 → 1×1 均值 127/128。
        let mut src = vec![0u8; 8];
        src.extend([255u8; 8]);
        let out = downscale_rgba(&src, 2, 2, 1, 1);
        assert!((127..=128).contains(&out[0]), "均值重采样实测 {}", out[0]);
        // 尺寸守恒。
        let out = downscale_rgba(&vec![9u8; 400], 10, 10, 4, 10);
        assert_eq!(out.len(), 4 * 10 * 4);
    }

    #[test]
    fn base64_encode_matches_kz_core_decoder() {
        // 1/2/3 字节补齐路径（已知标准值）；kz-core 解码器带魔数校验，短字节流
        // 不构成合法图片，只能对标准值断言。
        assert_eq!(base64_encode(b"A"), "QQ==");
        assert_eq!(base64_encode(b"AB"), "QUI=");
        assert_eq!(base64_encode(b"ABC"), "QUJD");
        assert_eq!(base64_encode(b""), "");
        // 合法 PNG 魔数：与 kz-core 严格解码器对偶回环。
        let magic: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let data_url = format!("data:image/png;base64,{}", base64_encode(magic));
        let (decoded, ext) = kz_core::diy::decode_image(&data_url).expect("解码应成功");
        assert_eq!(decoded, magic);
        assert_eq!(ext, "png");
    }
}
