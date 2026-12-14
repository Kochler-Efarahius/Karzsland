//! 浏览区共享件：卡牌库与编辑器（左筛选 + 中候选 + 右清单）共用的布局 / 滚动 / 文本裁剪。
//!
//! 归属理由（A/B 体检）：这些曾是 `pages::cards` 里的 `pub(crate)`，被 `pages::deck_edit`
//! 反向 import，`pages::home` 也伸手拿网格公式——页面模块被迫兼任公共 UI 库。
//! 它们与「卡牌库这一页」无关，只与「浏览一块卡牌网格」有关，所以落 widgets。

use egui::{pos2, vec2, Id, Rect};

use crate::style;
use crate::widgets::card_tile::IMG_RATIO;

/// 网格间距（卡牌库瓦片 / 首页卡牌墙 / 编辑器候选共用）。
pub const GAP: f32 = 8.0;
/// 列数优先模式（编辑器 `grid_cols_max`）的最小瓦片宽：1440 宽下中栏 ≈906 → 7 列，
/// 窄窗按宽度降到 2 列（决策 #83「2–7 自适应」）。卡牌库仍走行数优先公式。
pub const GRID_MIN_TILE_W: f32 = 112.0;
/// 露出行可见高度占整卡高的比例（第 n+1 行顶部露出 + 渐变——需求方 2026-12-10）。
pub const PEEK_FRACTION: f32 = 0.3;

/// 网格布局解（行数优先口径，`grid_view` 与首页卡牌墙共用——需求方 2026-12-11
/// 拍板「墙卡尺寸 = 卡牌库行数 6、全屏、无右侧边框时的绝对卡牌像素大小」，
/// 复用同一公式 = 改网格布局墙自动跟随，不写死像素）：返回 (瓦片宽, 列数)。
/// ①瓦片宽按「可视高 ÷ (n + 露出比)」估；②列数 = 宽度装得下的整数列 + 1，
/// 瓦片收窄到正好铺满（最右列贴边）；③收窄后 n 行放不下（极端窗口）加一列重算。
pub fn grid_layout(budget_h: f32, avail_w: f32, rows: f32) -> (f32, usize) {
    let target_w = ((budget_h / (rows + PEEK_FRACTION)) - GAP) / IMG_RATIO;
    let mut cols = (((avail_w + GAP) / (target_w + GAP)).floor().max(1.0) as usize) + 1;
    loop {
        let tile_w = ((avail_w - (cols as f32 + 1.0) * GAP) / cols as f32).max(40.0);
        if cols >= 60 || rows * (tile_w * IMG_RATIO + GAP) + GAP <= budget_h {
            return (tile_w, cols);
        }
        cols += 1;
    }
}

/// 侧栏收窄下限 = 200：①「卡片 / 列表 / 限制」行（≈147）+ 左右内边距 24 不溢出；
/// ②编辑器右清单的卡名列还有 ~44px（缩略 28 + 费用槽 22 + 数量区 ≈60 + 留白）。
pub const SIDE_MIN_W: f32 = 200.0;
/// 中间区最小宽（编辑器 2 列候选 / 卡牌库 2 列瓦片）。
pub const CONTENT_MIN_W: f32 = 220.0;

/// 响应式侧栏布局（需求方 2026-12-14：极限窄窗两侧栏不许叠在一起）：
/// ①够放「两栏 + 中间最小」时，两栏**按可用宽一起收窄**（上限 = 标准 253，下限 200）；
/// ②窄到下限也放不下时，**右栏收起**（编辑器 = 清单、卡牌库 = 详情），左栏回到标准宽（最多占一半）。
/// 返回 `(侧栏宽, 右栏是否显示)`——两页同源，避免各算各的。
pub fn side_layout(avail_w: f32) -> (f32, bool) {
    let fitted = ((avail_w - CONTENT_MIN_W) / 2.0).floor();
    if fitted >= SIDE_MIN_W {
        (fitted.min(style::SIDE_FILTER_W), true)
    } else {
        let left = style::SIDE_FILTER_W.min((avail_w * 0.5).max(SIDE_MIN_W));
        (left, false)
    }
}

/// 自绘滚动区（T96 返工二）：egui 0.38 `ScrollArea` 在 Panel 内滚轮实测失效
/// （四路滚动通道全数落空——坑 #29：wheel 消费被指针悬停门控、滚动动画按距离计时、
/// offset 记账不进布局）。自绘 = 视口裁剪 + 滚轮/拖把直接改偏移，全确定性数学：
/// 无状态机、无动画、当帧钳制。`pin_bottom`（取证 bottom: 用）= 恒钳到底。
pub fn scroll_region(
    ui: &mut egui::Ui,
    id: Id,
    offset: &mut f32,
    pin_bottom: bool,
    bar_left: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let viewport = ui.available_rect_before_wrap();
    // 内容 Ui：原点上移 offset、垂直不封顶（同 egui ScrollArea::begin 的做法）。
    let mut content_max = viewport;
    content_max.min.y -= *offset;
    content_max.max.y = f32::INFINITY;
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .ui_stack_info(egui::UiStackInfo::new(egui::UiKind::ScrollArea))
            .max_rect(content_max),
    );
    content.set_clip_rect(viewport);
    add_contents(&mut content);
    let content_h = content.min_rect().height().max(viewport.height());
    let max_off = (content_h - viewport.height()).max(0.0);

    // 滚轮：指针悬停在视口内才生效（与系统习惯一致）；本帧钳制，零动画。
    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
    let hovered = ui
        .input(|i| i.pointer.latest_pos())
        .is_some_and(|p| viewport.contains(p));
    if pin_bottom {
        *offset = max_off;
    } else if hovered && wheel != 0.0 {
        *offset = (*offset - wheel).clamp(0.0, max_off);
    }

    // 浮动滚动条：可滚且指针悬停/拖动时显示；拖把位移按内容/视口比映射。
    // 样式 = 中间卡牌排列区同款（egui 浮动条：纯黑块、直角、悬停加浓），不画轨道。
    if max_off > 0.0 {
        let bar = if bar_left {
            // 编辑器右清单：滑块放进面板内边距（面板边框线与行内容之间，需求方 2026-12-14），
            // 不再压住缩略图；拖动热区同块。
            Rect::from_min_max(
                pos2(viewport.left() - 8.0, viewport.top() + 2.0),
                pos2(viewport.left() - 2.0, viewport.bottom() - 2.0),
            )
        } else {
            Rect::from_min_max(
                pos2(viewport.right() - 10.0, viewport.top() + 2.0),
                pos2(viewport.right() - 2.0, viewport.bottom() - 2.0),
            )
        };
        let resp = ui.interact(bar, id, egui::Sense::click_and_drag());
        if hovered || resp.dragged() {
            let shown = (viewport.height() / content_h).clamp(0.08, 1.0);
            let handle_h = bar.height() * shown;
            let travel = bar.height() - handle_h;
            let handle = Rect::from_min_size(
                pos2(bar.left(), bar.top() + travel * (*offset / max_off)),
                vec2(bar.width(), handle_h),
            );
            // bar_left 的滑块在视口左侧（面板内边距里），painter 不能按视口裁剪。
            let p = if bar_left {
                ui.painter().clone()
            } else {
                ui.painter_at(viewport)
            };
            let alpha = if resp.hovered() || resp.dragged() {
                1.0
            } else {
                0.6
            };
            p.rect_filled(handle, 0.0, style::INK.gamma_multiply(alpha));
        }
        if resp.dragged() {
            let dy = ui.input(|i| i.pointer.delta().y);
            *offset = (*offset + dy * (content_h / viewport.height())).clamp(0.0, max_off);
        }
    }
}

/// 单行省略 galley：宽到 `max_w` 截断加「…」（`max_rows = 1`，CJK 名称无空格、
/// break_anywhere 允许任意点截断；epaint text_layout_types.rs 实查）。
pub fn elided(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat::simple(font, color));
    job.wrap.max_width = max_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// 编辑器候选区加卡上下文（T36）：卡组工作副本 + 本帧加卡请求（App/编辑器取走）。
pub struct DeckAddCtx {
    /// D3：与编辑器工作副本共享（Rc 只加引用计数，不整份 clone）。
    pub deck: std::rc::Rc<kz_core::Deck>,
    pub add: Option<String>,
    /// 候选挂拖源（T37；卡牌库不拖）。
    pub drag: bool,
}
