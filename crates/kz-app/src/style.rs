//! 设计 tokens 唯一落点 = 方案 A 实物（旧库 `05_KARDS 工作台/frontend/css`：tokens.css +
//! schemes/A.css；截图 design/app-shots/redesign/shots/A/）。决策 #34：沿用方案 A，
//! YSL 抽象契约（决策 #2）作废。色板/尺寸均出自 A.css 实值。

use egui::{Color32, Context, FontDefinitions, FontFamily, FontId, Stroke, Theme};

/// `--bg` / `--surface` #FFFFFF——页面与面板底。
pub const BG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// `--surface-2` #F8F7F5——瓦片未加载底、淡底。
pub const SURFACE2: Color32 = Color32::from_rgb(0xF8, 0xF7, 0xF5);
/// `--ink` / `--accent` #000000——文字、选中 pill 黑底、主按钮。
pub const INK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
/// `--ink-2` #1A1A1A——正文强调。
pub const INK2: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);
/// `--muted` #595959——次级文字、计数。
pub const MUTED: Color32 = Color32::from_rgb(0x59, 0x59, 0x59);
/// `--muted-2` #6E6E6E——占位文字。
pub const MUTED2: Color32 = Color32::from_rgb(0x6E, 0x6E, 0x6E);
/// `--line` #CFCFCF——pill 描边、柱状图、分隔线。
pub const LINE: Color32 = Color32::from_rgb(0xCF, 0xCF, 0xCF);
/// `--line-soft` #E6E6E6——更淡分隔。
pub const LINE_SOFT: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6);
/// `--on-accent` #FFFFFF——黑底上的文字。
pub const ON_INK: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

/// Medium 子集字族名（known-pitfalls #3：加粗走独立字族）。
pub const MEDIUM: &str = "medium";

/// 12.5px（A.css `--fs-12`）正文。
pub fn label() -> FontId {
    FontId::new(12.5, FontFamily::Proportional)
}

/// 12.5px Medium——区题、选中态、强调。
pub fn label_strong() -> FontId {
    FontId::new(12.5, FontFamily::Name(MEDIUM.into()))
}

/// 顶栏品牌字。
pub fn brand() -> FontId {
    FontId::new(14.0, FontFamily::Name(MEDIUM.into()))
}

/// 启动时整体覆写 egui 默认样式（A.css：r-* = 0、shadow-1 = none、accent = 黑）。
/// 两套主题都覆写，主题偏好不影响外观。
pub fn install(ctx: &Context, fonts: FontDefinitions) {
    ctx.set_fonts(fonts);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, scheme_a);
    }
}

fn scheme_a(style: &mut egui::Style) {
    let v = &mut style.visuals;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = INK;
    v.selection.stroke = Stroke::new(1.0, BG);
    v.hyperlink_color = INK;
    v.faint_bg_color = BG;
    v.extreme_bg_color = BG;
    v.text_edit_bg_color = Some(BG);
    v.window_fill = BG;
    v.panel_fill = BG;
    v.window_stroke = Stroke::new(1.0, LINE_SOFT);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.window_corner_radius = egui::CornerRadius::ZERO;
    v.text_cursor.stroke = Stroke::new(1.0, INK);

    let states = [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ];
    for w in states {
        w.corner_radius = egui::CornerRadius::ZERO;
        w.expansion = 0.0;
        w.fg_stroke = Stroke::new(1.0, INK);
        w.bg_stroke = Stroke::NONE;
        w.bg_fill = BG;
        w.weak_bg_fill = BG;
    }
    // 分隔线/面板描边 = 1px line（--line #CFCFCF；更淡处用 LINE_SOFT）。
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE_SOFT);

    // tokens.css 间距刻度（4/6/8/10/12/14/16/20/24）——常用项落 6/8。
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);

    // 字号（A.css --fs-*）：正文 12.5，标题不放大靠字重。
    use egui::TextStyle;
    style.text_styles = [
        (TextStyle::Body, label()),
        (TextStyle::Button, label()),
        (TextStyle::Small, label()),
        (TextStyle::Heading, label_strong()),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
}
