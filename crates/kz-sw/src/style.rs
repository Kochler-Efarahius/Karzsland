//! 设计 tokens 唯一落点 = 方案 A 实物（旧库 `05_KARDS 工作台/frontend/css`：tokens.css +
//! schemes/A.css；截图 design/app-shots/redesign/shots/A/）。决策 #34：沿用方案 A，
//! YSL 抽象契约（决策 #2）作废。色板/尺寸均出自 A.css 实值。
//! 落点（决策 #136）：自 kz-app `src/style.rs` 下沉本 crate——白板离屏渲染与屏显
//! 同用一份 tokens；kz-app 侧保留 re-export 垫片（`crate::style::…` 引用路径不变）。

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
/// 编辑器清单的**盟国行底**（需求方 2026-12-14「SURFACE2 太淡、几乎察觉不到」→
/// 取 `--line-soft` 同值加深；不改 `--surface-2` 免得连累瓦片未加载底）。
pub const ROW_ALLY: Color32 = LINE_SOFT;
/// `--on-accent` #FFFFFF——黑底上的文字。
pub const ON_INK: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// 卡组库高亮金条 #D4AF37（决策 #69 示意值，需求方可调）。
pub const DECK_GOLD: Color32 = Color32::from_rgb(0xD4, 0xAF, 0x37);
/// 卡组信息条辅助字，黑底浅灰、金底深色。
pub const DECK_ON_BLACK: Color32 = Color32::from_gray(188);
pub const DECK_ON_GOLD: Color32 = Color32::from_black_alpha(180);
/// 警示红（浮层关闭 × 等；需求方 2026-12-13「× 换成红色」）——与彩蛋红同值、分开命名，
/// 以后调彩蛋不连累警示色。
pub const DANGER: Color32 = Color32::from_rgb(0xC8, 0x10, 0x2E);
/// 卡组库彩蛋红底 #C8102E（苏联国旗红，决策 #69 示意值，需求方可调）。
pub const DECK_EGG_RED: Color32 = Color32::from_rgb(0xC8, 0x10, 0x2E);

/// Medium 子集字族名（known-pitfalls #3：加粗走独立字族）。
pub const MEDIUM: &str = "medium";

// ===== 侧栏 tokens（决策 #49 三层数值；T96 起数值源 = 样机交互源 redesign/src/A/A.css——
// T96 返工（同日需求方实测）：右栏宽对齐左栏占比、侧栏字号 11px / 控件 22px 高、分区留白压缩） =====
/// 左筛选栏宽 ≈253px（样机 02 实测；A.css 对 `.cards-page .filter-panel` 无宽度覆写，以样机图为准）。
pub const SIDE_FILTER_W: f32 = 253.0;
/// 右详情面板宽 = 左栏同宽（T96 返工：需求方「右侧栏水平占比对齐左侧栏」——原样机值 340 作废）。
pub const SIDE_DETAIL_W: f32 = SIDE_FILTER_W;
/// 筛选控件高 22px（样机 26px 基础上按需求方返工压密——字号 11px 配套）。
pub const CHIP_H: f32 = 22.0;
/// hair 线 = rgba(0,0,0,.16)（样机 A.css `--hair`：组底线 / chip 与国家格描边 / 属性行线）。
pub const HAIR: Color32 = Color32::from_black_alpha(41);
/// dim 灰字 = rgba(0,0,0,.55)（样机 A.css `--dim`：清除 / 计数 / 组注 / 标签灰字）。
pub const DIM: Color32 = Color32::from_black_alpha(140);
/// 黑底上的次级白 = rgba(255,255,255,.55)（样机 A.css `--dimw`：选中 chip 的计数）。
/// premultiplied 白 α140 = (140,140,140,140)（from_white_alpha 非 const，等效替身）。
pub const DIMW: Color32 = Color32::from_rgba_premultiplied(140, 140, 140, 140);
/// 组块上留白（样机 14px 按需求方返工压密到 10）。
pub const GROUP_PAD_V: f32 = 10.0;
/// 组题与内容的距（样机 10px 按需求方返工压密到 8）。
pub const GROUP_TITLE_GAP: f32 = 8.0;
/// 详情面板属性行高 28px（样机 A.css `.kz-stats > div { height: 28px }`）。
pub const ATTR_ROW_H: f32 = 28.0;
/// 详情面板属性两列列距 20px（样机 A.css `.kz-stats { gap: 0 20px }`）。
pub const ATTR_GAP: f32 = 20.0;
/// 11px 侧栏正文（T96 返工：需求方「缩小整个字号」——样机 12.5px 基础上压密）。
pub fn side_font() -> FontId {
    FontId::new(11.0, FontFamily::Proportional)
}
/// 11px Medium 侧栏组题 / 选中态（加粗走独立字族，坑 #3）。
pub fn side_font_strong() -> FontId {
    FontId::new(11.0, FontFamily::Name(MEDIUM.into()))
}
/// 10px 辅助小字（样机 A.css：国家格数量 `.kz-nation small`、柱状图张数 `.kz-fbar small`、
/// 套装计数 `.kz-srow small`、「最新」标 `.kz-srow em`）。
pub fn label_xs() -> FontId {
    FontId::new(10.0, FontFamily::Proportional)
}
/// 13px 粗命中数数字（样机 14px 按需求方返工压密到 13）。
pub fn count_font() -> FontId {
    FontId::new(13.0, FontFamily::Name(MEDIUM.into()))
}
/// 浮层标题 20px 粗（新建卡组浮层居中标题；需求方 2026-12-13 版式）。
pub fn overlay_title_font() -> FontId {
    FontId::new(20.0, FontFamily::Name(MEDIUM.into()))
}
/// 详情面板卡名 16px 粗（样机 `.kz-detail h2`）。
pub fn detail_name_font() -> FontId {
    FontId::new(16.0, FontFamily::Name(MEDIUM.into()))
}
/// pill 字号 9.5px（live 版 components.css `.pill` 规格残留：仅剩内容区顶部「已选条件」
/// 小标签 chip() 在用；筛选钮已于 T96 全部换样机控件，此 token 不再进新 UI）。
pub fn pill_font() -> FontId {
    FontId::new(9.5, FontFamily::Proportional)
}
/// pill 内距 6×1（同上，仅 chip() 使用）。
pub const PILL_PAD: egui::Vec2 = egui::Vec2::new(6.0, 1.0);
/// 组内行距 4px（A.css `.fgroup { gap: 4px }`）。
pub const ROW_GAP: f32 = 4.0;

// ===== 动效 tokens（docs/design/motion-spec.md §2；决策 #45 初版值，T90 实装，微调回写规范） =====
// T90 只落基建，部分档位 T15 起才被页面使用——逐常量豁免 dead_code。
/// 缓动函数签名（emath::easing 系列全部匹配）。
pub type Easing = fn(f32) -> f32;

/// 一档动效 = 进/出的时长与曲线成对（规范 §2 的四行）。
pub struct Motion {
    pub open_dur: f32,
    pub close_dur: f32,
    pub open_ease: Easing,
    pub close_ease: Easing,
}

/// 微 · 即时反馈：120/120ms 线性（悬停、按下、选中、勾选、底色与描边）。
#[allow(dead_code)]
pub const MOTION_MICRO: Motion = Motion {
    open_dur: 0.120,
    close_dur: 0.120,
    open_ease: egui::emath::easing::linear,
    close_ease: egui::emath::easing::linear,
};
/// 小 · 常规状态变化：进 180 / 出 120（下拉、状态提示、内容切换、清单行）。
#[allow(dead_code)]
pub const MOTION_SMALL: Motion = Motion {
    open_dur: 0.180,
    close_dur: 0.120,
    open_ease: egui::emath::easing::cubic_out,
    close_ease: egui::emath::easing::cubic_in,
};
/// 中 · 布局与浮层：进 300 / 出 180（浮层、面板展开、顶栏收起、页面切换）。
#[allow(dead_code)]
pub const MOTION_MID: Motion = Motion {
    open_dur: 0.300,
    close_dur: 0.180,
    open_ease: egui::emath::easing::cubic_out,
    close_ease: egui::emath::easing::cubic_in,
};
/// 焦点 · 放大浮层：进 320 / 出 200（M-07）。
#[allow(dead_code)]
pub const MOTION_FOCUS: Motion = Motion {
    open_dur: 0.320,
    close_dur: 0.200,
    open_ease: egui::emath::easing::cubic_out,
    close_ease: egui::emath::easing::cubic_in,
};
/// DIY 画布档位缩放过渡（T77 / M-17）：进 320 / 出 200 cubic。任务书拍 320ms
/// （≤320ms 上限内）；动效规范 M-17 表档位 = 小（180ms）——按任务书落独立 token，
/// 是否回写规范 M-17 行随验收留需求方审。滚轮缩放 / 拖动平移不走此 token（§4
/// 直接操作不缓动）。
#[allow(dead_code)]
pub const MOTION_CANVAS_ZOOM: Motion = Motion {
    open_dur: 0.320,
    close_dur: 0.200,
    open_ease: egui::emath::easing::cubic_out,
    close_ease: egui::emath::easing::cubic_in,
};
/// 小位移上限（规范 §1：动效只动透明度与 ≤8px 小位移）。
pub const SHIFT_MAX: f32 = 8.0;

/// 12.5px（A.css `--fs-12`）正文。
pub fn label() -> FontId {
    FontId::new(12.5, FontFamily::Proportional)
}

/// 14px Medium 块题（设置页 `.block h2` 交互源实值；T82）。
pub fn block_title_font() -> FontId {
    FontId::new(14.0, FontFamily::Name(MEDIUM.into()))
}

/// 13px 行标签（设置页 `.row` 交互源实值；T82）。
pub fn row_font() -> FontId {
    FontId::new(13.0, FontFamily::Proportional)
}

/// 13px Medium 行内主题（设置页导入导出卡 `.io h3`；T82）。
pub fn row_font_strong() -> FontId {
    FontId::new(13.0, FontFamily::Name(MEDIUM.into()))
}

/// 11px（A.css `--fs-11`）辅助小字（紧凑列表池标记行等）。
pub fn label_small() -> FontId {
    FontId::new(11.0, FontFamily::Proportional)
}

/// 局部强调沿用已有 Medium 字族，不改动正文的字号。
pub fn medium_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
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
        ctx.style_mut_of(theme, |st| {
            scheme_a(st);
            // 网格滚动条横向厚度翻倍（egui 默认 6px，需求方 2026-12-09：太细）。
            st.spacing.scroll.bar_width = 12.0;
        });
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
    // 分隔线/面板描边 = 1px ink（决策 #49：A.css `.filter-panel`/`.side.detail` 分隔线
    // 实值 = 1px solid var(--ink)；egui Panel 分隔线 idle 色取自这里——panel.rs:932）。
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, INK);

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
