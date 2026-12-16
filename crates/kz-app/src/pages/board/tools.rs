//! 左侧工具面板（T56r 照抄旧版原版）。旧版事实源：
//! - `frontend/js/pages/boards.js` 866–882：面板 DOM = 撤销/前进组 → 着色 →
//!   工具组 1（选择/导入卡牌/导入图片/删除选中）→ 工具组 2（文字/画笔/橡皮擦/
//!   直线/基本图形/链接）→ 橡皮/链接/图形/对齐四子面板 → 「＋ 便签」长钮 →
//!   「白板导出 PNG」长钮（primary）→ hint 小字。
//! - `frontend/css/pages.css` 602–644：`.board-tools` 宽 212 / padding 10 / 纵向
//!   gap 8；`.tool-group` 组内两列 grid 1fr 1fr gap 4 + 组间 border-bottom（最后一个
//!   工具组无底线）；`.tool-btn` 高 32；`.undo-group disabled` opacity .35（方案 A
//!   黑白灰无透明语义 → 落地 = 置灰）；`.btn.long` 高 34；`.mini-btn` 高 24；
//!   `.shape-btn` 高 26；`.tool-hint` 9px 上边线。
//! - `frontend/css/schemes/A.css` 944–948：`.tool-btn.on` = 黑底白字粗体；面板白底
//!   （surface）+ 右缘 1px 墨线（border-right ink）。
//!
//! 修订二（三栏化）：面板升格左栏（App 顶栏下缘起全高），顶部加功能区切换键——
//! 下拉列表 = 常量表 [`BOARD_FEATURES`]（当前仅「测评白板」；未来功能区加进表即
//! 自动入列），其余项点击 = 占位 toast「该功能区尚未开放」。
//!
//! 字形口径（坑 #73 实测子集 cmap）：↶ / ↷ / ＋ / ▼ 均不在字体子集 → 撤销 / 前进
//! 箭头与下拉箭头 painter 自绘、「＋ 便签」长钮画子集内 ASCII 加号，accesskit
//! 标签仍用旧版全角文案（标签不经字形绘制，kittest 按标签定位）。
//!
//! 着色口径（决策 #105）：色板当前只黑一格（值 = [`kz_core::COLOR_BLACK`]，
//! 11 色色板挂账）；着色状态只存 [`super::BoardPage::brush_color`]，画笔 / 文字 /
//! 直线 / 图形取色从这里读。■ 方块 painter 自绘。

use egui::{Color32, Order, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};

use kz_core::board::AlignMode;
use kz_core::{ShapeKind, COLOR_BLACK};

use crate::style;
use crate::widgets::{pixel, text};

/// 功能区常量表（切换键下拉；当前仅测评白板一项，未来功能区加进表即自动入列）。
pub(crate) const BOARD_FEATURES: [&str; 1] = ["测评白板"];

/// 工具（面板两组切换钮；`pub` = [`super::BoardPage::tool`] 的测试直驱口径）。
/// 旧版面板无「便签」工具（底部长钮同入口，W 键保留）——T56r 去掉第 10 钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// 选择（默认；T55 现有交互专属）。
    #[default]
    Select,
    /// 导入卡牌（T57 选卡浮层）。
    ImportCard,
    /// 导入图片（T59）。
    Image,
    /// 文字（T58 点画布输入）。
    Text,
    /// 画笔（T58，色取着色面板）。
    Pen,
    /// 橡皮擦（T58）。
    Eraser,
    /// 直线（T58 拖出两点）。
    Line,
    /// 基本图形：矩形 / 三角形 / 圆形（T58 拖出包围盒）。
    Shape,
    /// 链接（T57 点两个便签成链）。
    Link,
}

impl Tool {
    /// 面板钮文案（= 旧版 boards.js data-tool 同文案：导入图片 / 橡皮擦 / 基本图形）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Tool::Select => "选择",
            Tool::ImportCard => "导入卡牌",
            Tool::Image => "导入图片",
            Tool::Text => "文字",
            Tool::Pen => "画笔",
            Tool::Eraser => "橡皮擦",
            Tool::Line => "直线",
            Tool::Shape => "基本图形",
            Tool::Link => "链接",
        }
    }

    /// 工具组 1（旧版第二个 tool-group 前三钮；第四格 = 删除选中动作钮，非工具）。
    const GROUP1: [Tool; 3] = [Tool::Select, Tool::ImportCard, Tool::Image];
    /// 工具组 2（旧版第三个 tool-group 六钮）。
    const GROUP2: [Tool; 6] = [
        Tool::Text,
        Tool::Pen,
        Tool::Eraser,
        Tool::Line,
        Tool::Shape,
        Tool::Link,
    ];
}

/// 面板总宽（pages.css `.board-tools` width 212；左栏同宽）。
pub(crate) const TOOL_PANEL_W: f32 = 212.0;
/// 面板内距（`.board-tools` padding 10）。
const PANEL_PAD: f32 = 10.0;
/// 面板纵向块间距（`.board-tools` gap 8）。
const ROW_GAP: f32 = 8.0;
/// 组内两列间距（`.tool-group` grid gap 4）。
const GRID_GAP: f32 = 4.0;
/// 工具钮高（`.tool-btn` height 32）。
const BTN_H: f32 = 32.0;
/// 组内钮宽（两列撑满：(212 − 2×10 − 4) / 2 = 94）。
const BTN_W: f32 = (TOOL_PANEL_W - PANEL_PAD * 2.0 - GRID_GAP) / 2.0;
/// 组底线离钮的间距（`.tool-group` padding-bottom 7）。
const GROUP_PAD_B: f32 = 7.0;
/// 长钮高（`.btn.long` height 34）。
const LONG_H: f32 = 34.0;
/// 对齐 mini 钮高（`.mini-btn` height 24）。
const MINI_H: f32 = 24.0;
/// 对齐 mini 钮宽（`.mini-btn` min-width 26）。
const MINI_W: f32 = 26.0;
/// mini 钮间距（`.align-panel` gap 3）。
const MINI_GAP: f32 = 3.0;
/// 图形三键高（`.shape-btn` height 26）。
const SHAPE_H: f32 = 26.0;
/// 着色方块边长（`.color-current` 14）。
const COLOR_SQUARE: f32 = 14.0;
/// 色板色块边长（弹窗色板同款 20）。
const SWATCH: f32 = 20.0;
/// 子面板行高（橡皮半径 / 双向链接行）。
const SUB_ROW_H: f32 = 26.0;
/// 下拉项高（切换键下拉菜单行）。
const DROP_ITEM_H: f32 = 28.0;

/// 着色值 → 屏显色（当前值空间只有黑 = COLOR_BLACK #1B1D19；11 色扩容时换解析）。
pub(crate) fn brush_to_color32(_value: &str) -> Color32 {
    Color32::from_rgb(0x1B, 0x1D, 0x19)
}

/// 工具面板的点击动作（mod.rs 执行；面板不自持页面状态）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PanelAction {
    /// 切当前工具。
    Tool(Tool),
    /// 切图形种类（图形子面板三键）。
    ShapeKind(ShapeKind),
    /// 撤销（等价 Ctrl+Z 出口）。
    Undo,
    /// 前进（等价 Ctrl+Y 出口）。
    Redo,
    /// 删除当前选中集（无选中时钮置灰不会产生）。
    DeleteSelected,
    /// 对齐六动作之一。
    Align(AlignMode),
    /// 「＋ 便签」长钮 → 开便签弹窗（W 键同入口）。
    NewNote,
    /// 「白板导出 PNG」长钮 → 与标签行「导出 PNG」同流程。
    Export,
    /// 功能区下拉点项（当前项 = 收起；其余项 = 占位 toast）。
    SelectFeature(usize),
}

/// 面板一帧的输入集（字段全来自 [`super::BoardPage`]；`&mut` = 面板内直改的视觉态）。
pub(crate) struct PanelCtx<'a> {
    pub current: Tool,
    pub color_open: &'a mut bool,
    pub brush_color: &'a mut String,
    pub current_shape: ShapeKind,
    pub eraser_radius: &'a mut f32,
    pub bidirectional: &'a mut bool,
    /// 撤销栈非空（撤销钮可点）。
    pub can_undo: bool,
    /// 重做栈非空（前进钮可点）。
    pub can_redo: bool,
    /// 选中集大小（删除选中钮置灰 / 对齐面板显隐 ≥2）。
    pub selected_count: usize,
    /// 功能区下拉展开中。
    pub feature_open: &'a mut bool,
    /// 当前功能区下标（BOARD_FEATURES）。
    pub feature_idx: usize,
    /// 导出长钮可点（未载板置灰——与标签行导出口径同）。
    pub export_enabled: bool,
}

/// 工具面板整栏（T56r 旧版复刻 + 修订二切换键）。`panel` = 左栏矩形（全高），
/// 面板底白 + 右缘墨线在此画。返回本帧点中的动作（无 = None）。
pub(crate) fn tools_panel(
    ui: &mut egui::Ui,
    panel: Rect,
    ctx: PanelCtx<'_>,
) -> Option<PanelAction> {
    let ppp = ui.ctx().pixels_per_point();
    let mut action = None;

    // 栏底 + 右缘墨线（A.css `.board-tools { background: surface; border-right: 1px ink }`）。
    // 线画在栏内末列（1px 实心列）：线段骑在 clip 边上会被整体裁没。
    let base = ui.painter_at(panel);
    base.rect_filled(panel, 0.0, style::BG);
    base.rect_filled(
        Rect::from_min_max(
            Pos2::new(panel.right() - 1.0, panel.top()),
            panel.right_bottom(),
        ),
        0.0,
        style::INK,
    );

    let x0 = panel.left() + PANEL_PAD;
    let w = TOOL_PANEL_W - PANEL_PAD * 2.0;
    let mut y = panel.top() + PANEL_PAD;

    // ── 顶部功能区切换键（修订二）：全宽钮 = 当前功能区名 + 下拉箭头（自绘）。
    let feat_rect = pixel::snap_rect(
        Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, BTN_H)),
        ppp,
    );
    let feat_clicked = feature_button(ui, feat_rect, ctx.feature_idx, ctx.feature_open);
    if *ctx.feature_open {
        // 下拉（Area 前景层：面板先画、画布后画，普通 painter 会被画布盖掉）。
        let drop_rect = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(feat_rect.left(), feat_rect.bottom() + 2.0),
                Vec2::new(feat_rect.width(), DROP_ITEM_H * BOARD_FEATURES.len() as f32),
            ),
            ppp,
        );
        // 外点关闭：本帧有点击且不在按钮 / 下拉内（按钮点击 = 刚翻转，不关）。
        let (clicked, pos) = ui.input(|i| (i.pointer.any_click(), i.pointer.interact_pos()));
        let inside = pos
            .map(|p| feat_rect.contains(p) || drop_rect.contains(p))
            .unwrap_or(false);
        if clicked && !inside && !feat_clicked {
            *ctx.feature_open = false;
        }
        egui::Area::new(egui::Id::unique("board_feature_dropdown"))
            .fixed_pos(drop_rect.min)
            .order(Order::Foreground)
            .show(ui.ctx(), |ui| {
                let p = ui.painter_at(drop_rect);
                p.rect_filled(drop_rect, 0.0, style::BG);
                pixel::stroke_rect(
                    &p,
                    drop_rect,
                    Stroke::new(1.0, style::LINE),
                    StrokeKind::Inside,
                );
                for (i, name) in BOARD_FEATURES.iter().enumerate() {
                    let r = Rect::from_min_size(
                        Pos2::new(drop_rect.left(), drop_rect.top() + i as f32 * DROP_ITEM_H),
                        Vec2::new(drop_rect.width(), DROP_ITEM_H),
                    );
                    let selected = i == ctx.feature_idx;
                    let resp = ui.interact(
                        r,
                        egui::Id::unique(("board_feature_item", i)),
                        Sense::click(),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::accesskit::Role::Button,
                            true,
                            selected,
                            (*name).to_owned(),
                        )
                    });
                    if selected {
                        p.rect_filled(r, 0.0, style::INK);
                    } else if resp.hovered() {
                        p.rect_filled(r, 0.0, style::SURFACE2);
                    }
                    p.text(
                        Pos2::new(r.left() + PANEL_PAD, r.center().y),
                        egui::Align2::LEFT_CENTER,
                        name,
                        style::side_font(),
                        if selected { style::ON_INK } else { style::INK },
                    );
                    if resp.clicked() {
                        action = Some(PanelAction::SelectFeature(i));
                        *ctx.feature_open = false;
                    }
                }
            });
    }
    y += BTN_H + ROW_GAP;

    // ── 撤销 / 前进组（旧版 undo-group；disabled opacity .35 → 置灰）。
    let undo_r = pixel::snap_rect(
        Rect::from_min_size(Pos2::new(x0, y), Vec2::new(BTN_W, BTN_H)),
        ppp,
    );
    let redo_r = pixel::snap_rect(
        Rect::from_min_size(Pos2::new(x0 + BTN_W + GRID_GAP, y), Vec2::new(BTN_W, BTN_H)),
        ppp,
    );
    if icon_button(ui, undo_r, "↶ 撤销", "撤销", Icon::Undo, ctx.can_undo) && ctx.can_undo {
        action = Some(PanelAction::Undo);
    }
    if icon_button(ui, redo_r, "↷ 前进", "前进", Icon::Redo, ctx.can_redo) && ctx.can_redo {
        action = Some(PanelAction::Redo);
    }
    y += BTN_H;
    group_sep(&base, x0, w, &mut y);

    // ── 着色（旧版 color-section：外框线盒 + toggle 居中「着色 ■」）。
    let section_h = if *ctx.color_open {
        BTN_H + SWATCH + 16.0
    } else {
        BTN_H
    };
    let section = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, section_h));
    pixel::stroke_rect(
        &base,
        section,
        Stroke::new(1.0, style::LINE),
        StrokeKind::Inside,
    );
    let tog = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, BTN_H));
    let resp = ui.interact(tog, egui::Id::unique("board_color_toggle"), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, *ctx.color_open, "着色")
    });
    if resp.clicked() {
        *ctx.color_open = !*ctx.color_open;
    }
    if *ctx.color_open {
        // aria-expanded = accent-soft → 方案 A 浅灰底（A.css 966）。
        base.rect_filled(tog, 0.0, style::SURFACE2);
    }
    // 居中「着色 ■」：文本 + 8px 间距 + 方块（■ 自绘，坑 #73）。
    let tw = text::text_w(ui, "着色", &style::side_font());
    let tx = tog.center().x - (tw + ROW_GAP + COLOR_SQUARE) / 2.0;
    base.text(
        Pos2::new(tx, tog.center().y),
        egui::Align2::LEFT_CENTER,
        "着色",
        style::side_font(),
        style::INK,
    );
    let square = Rect::from_center_size(
        Pos2::new(tx + tw + ROW_GAP + COLOR_SQUARE / 2.0, tog.center().y),
        Vec2::splat(COLOR_SQUARE),
    );
    base.rect_filled(square, 0.0, brush_to_color32(ctx.brush_color));
    pixel::stroke_rect(
        &base,
        square,
        Stroke::new(1.0, style::INK),
        StrokeKind::Inside,
    );
    y += BTN_H;
    if *ctx.color_open {
        // 色板区（决策 #105：只黑一格；顶部 hair 分隔线 = .color-panel border-top）。
        pixel::line(
            &base,
            [Pos2::new(x0, y), Pos2::new(x0 + w, y)],
            Stroke::new(1.0, style::HAIR),
        );
        let swatch = pixel::snap_rect(
            Rect::from_min_size(Pos2::new(x0 + 8.0, y + 8.0), Vec2::splat(SWATCH)),
            ppp,
        );
        let sw = ui.interact(
            swatch,
            egui::Id::unique("board_color_black"),
            Sense::click(),
        );
        // 当前唯一可选值恒为选中态（色板只有黑一格）。
        sw.widget_info(|| {
            egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, true, "黑色")
        });
        if sw.clicked() {
            *ctx.brush_color = COLOR_BLACK.to_owned();
        }
        base.rect_filled(swatch, 0.0, brush_to_color32(ctx.brush_color));
        pixel::stroke_rect(
            &base,
            swatch,
            Stroke::new(1.5, style::INK),
            StrokeKind::Inside,
        );
        y += SWATCH + 16.0;
    }
    y += ROW_GAP;

    // ── 工具组 1（2×2：三工具 + 删除选中动作钮）。
    for (i, tool) in Tool::GROUP1.into_iter().enumerate() {
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(
                    x0 + (i % 2) as f32 * (BTN_W + GRID_GAP),
                    y + (i / 2) as f32 * (BTN_H + GRID_GAP),
                ),
                Vec2::new(BTN_W, BTN_H),
            ),
            ppp,
        );
        if tool_button(ui, r, tool, tool == ctx.current) && tool != ctx.current {
            action = Some(PanelAction::Tool(tool));
        }
    }
    let del_r = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x0 + BTN_W + GRID_GAP, y + BTN_H + GRID_GAP),
            Vec2::new(BTN_W, BTN_H),
        ),
        ppp,
    );
    // 删除选中 = 动作钮（非工具）：删当前选中集，无选中置灰。
    if action_button(ui, del_r, "删除选中", ctx.selected_count > 0) {
        action = Some(PanelAction::DeleteSelected);
    }
    y += BTN_H * 2.0 + GRID_GAP;
    group_sep(&base, x0, w, &mut y);

    // ── 工具组 2（2×3；旧版 :last-of-type 无底线）。
    for (i, tool) in Tool::GROUP2.into_iter().enumerate() {
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(
                    x0 + (i % 2) as f32 * (BTN_W + GRID_GAP),
                    y + (i / 2) as f32 * (BTN_H + GRID_GAP),
                ),
                Vec2::new(BTN_W, BTN_H),
            ),
            ppp,
        );
        if tool_button(ui, r, tool, tool == ctx.current) && tool != ctx.current {
            action = Some(PanelAction::Tool(tool));
        }
    }
    y += BTN_H * 3.0 + GRID_GAP * 2.0 + ROW_GAP;

    // ── 子面板区（旧版 DOM 序：橡皮半径 → 双向链接 → 基本图形三键 → 对齐）。
    if ctx.current == Tool::Eraser {
        eraser_panel(ui, &base, x0, y, w, ctx.eraser_radius);
        y += SUB_ROW_H + ROW_GAP;
    }
    if ctx.current == Tool::Link {
        link_panel(ui, x0, y, w, ctx.bidirectional);
        y += SUB_ROW_H + ROW_GAP;
    }
    if ctx.current == Tool::Shape {
        if let Some(kind) = shape_panel(ui, x0, y, w, ctx.current_shape, ppp) {
            action = Some(PanelAction::ShapeKind(kind));
        }
        y += SHAPE_H + 10.0 + ROW_GAP;
    }
    if ctx.selected_count >= 2 {
        if let Some(mode) = align_panel(ui, &base, x0, y, ppp) {
            action = Some(PanelAction::Align(mode));
        }
    }

    // ── 底部长钮区（旧版 tool-spacer 弹性 + 两长钮 + hint 贴底）。
    let hint_text = "橡皮擦只擦除画笔、文字、直线与基本图形；便签与图片不会被擦除。";
    let galley = base.layout(hint_text.to_owned(), style::label_xs(), style::MUTED, w);
    let hint_top = panel.bottom() - PANEL_PAD - galley.size().y;
    // 「白板导出 PNG」长钮（黑底 primary 形态；与标签行导出同流程）。
    let export_r = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x0, hint_top - 6.0 - 1.0 - LONG_H),
            Vec2::new(w, LONG_H),
        ),
        ppp,
    );
    let resp = ui.interact(
        export_r,
        egui::Id::unique("board_export_long"),
        btn_sense(ctx.export_enabled),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            ctx.export_enabled,
            "白板导出 PNG",
        )
    });
    if resp.clicked() && ctx.export_enabled {
        action = Some(PanelAction::Export);
    }
    if ctx.export_enabled {
        base.rect_filled(
            export_r,
            0.0,
            if resp.hovered() {
                style::INK2
            } else {
                style::INK
            },
        );
        base.text(
            export_r.center(),
            egui::Align2::CENTER_CENTER,
            "白板导出 PNG",
            style::side_font(),
            style::ON_INK,
        );
    } else {
        base.rect_filled(export_r, 0.0, style::BG);
        pixel::stroke_rect(
            &base,
            export_r,
            Stroke::new(1.0, style::HAIR),
            StrokeKind::Inside,
        );
        base.text(
            export_r.center(),
            egui::Align2::CENTER_CENTER,
            "白板导出 PNG",
            style::side_font(),
            style::DIM,
        );
    }
    // 「＋ 便签」长钮（旧版 btn.long：白底墨框；画 ASCII 加号——全角 ＋ 字形不在子集）。
    let note_r = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x0, export_r.top() - ROW_GAP - LONG_H),
            Vec2::new(w, LONG_H),
        ),
        ppp,
    );
    let resp = ui.interact(note_r, egui::Id::unique("board_note_long"), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "＋ 便签"));
    if resp.clicked() {
        action = Some(PanelAction::NewNote);
    }
    base.rect_filled(
        note_r,
        0.0,
        if resp.hovered() {
            style::SURFACE2
        } else {
            style::BG
        },
    );
    pixel::stroke_rect(
        &base,
        note_r,
        Stroke::new(1.0, style::INK),
        StrokeKind::Inside,
    );
    base.text(
        note_r.center(),
        egui::Align2::CENTER_CENTER,
        "+ 便签",
        style::side_font(),
        style::INK,
    );
    // hint（.tool-hint：上边线 + 9px 灰字可换行）。无障碍标签随挂（galley 自绘
    // 不入树——kittest / 读屏按文案定位用）。
    pixel::line(
        &base,
        [
            Pos2::new(x0, hint_top - 6.0),
            Pos2::new(x0 + w, hint_top - 6.0),
        ],
        Stroke::new(1.0, style::HAIR),
    );
    base.galley(Pos2::new(x0, hint_top), galley.clone(), style::MUTED);
    let hint_resp = ui.interact(
        Rect::from_min_size(
            Pos2::new(x0, hint_top - 6.0),
            Vec2::new(w, galley.size().y + 6.0),
        ),
        egui::Id::unique("board_tool_hint"),
        Sense::hover(),
    );
    hint_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, hint_text));

    action
}

/// 组间分隔线（`.tool-group` border-bottom，方案 A = line-soft）。
fn group_sep(p: &egui::Painter, x0: f32, w: f32, y: &mut f32) {
    pixel::line(
        p,
        [
            Pos2::new(x0, *y + GROUP_PAD_B),
            Pos2::new(x0 + w, *y + GROUP_PAD_B),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
    *y += GROUP_PAD_B + 1.0 + ROW_GAP;
}

fn btn_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// 功能区切换键：当前功能区名（粗）+ 下拉箭头（▼ 自绘，坑 #73）。返回是否被点。
fn feature_button(ui: &mut egui::Ui, rect: Rect, feature_idx: usize, open: &mut bool) -> bool {
    let resp = ui.interact(
        rect,
        egui::Id::unique("board_feature_switch"),
        Sense::click(),
    );
    let name = BOARD_FEATURES
        .get(feature_idx)
        .copied()
        .unwrap_or("测评白板");
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, *open, name.to_owned())
    });
    if resp.clicked() {
        *open = !*open;
    }
    let p = ui.painter_at(rect);
    if resp.hovered() || *open {
        p.rect_filled(rect, 0.0, style::SURFACE2);
    }
    pixel::stroke_rect(&p, rect, Stroke::new(1.0, style::LINE), StrokeKind::Inside);
    p.text(
        Pos2::new(rect.left() + PANEL_PAD, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        style::side_font_strong(),
        style::INK,
    );
    let cx = rect.right() - PANEL_PAD - 4.0;
    let cy = rect.center().y;
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(cx - 4.0, cy - 2.0),
            Pos2::new(cx + 4.0, cy - 2.0),
            Pos2::new(cx, cy + 2.5),
        ],
        style::INK,
        Stroke::NONE,
    ));
    resp.clicked()
}

/// 撤销 / 前进钮图标（↶ / ↷ 自绘 = 弧线 + 实心箭头；redo 镜像）。
#[derive(Clone, Copy)]
enum Icon {
    Undo,
    Redo,
}

fn draw_icon(p: &egui::Painter, center: Pos2, icon: Icon, color: Color32) {
    let dir = match icon {
        Icon::Undo => 1.0,
        Icon::Redo => -1.0,
    };
    const R: f32 = 4.0;
    // 弧：θ 从 180°（起点 = 左端）经顶（90°）扫到 −45°（右下）；redo 沿 x 镜像。
    let n = 12;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let deg = 180.0 - 225.0 * i as f32 / n as f32;
            let (s, c) = deg.to_radians().sin_cos();
            Pos2::new(center.x - dir * R * c, center.y - R * s)
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(1.4, color)));
    // 箭头（实心三角）指弧起点下方向（↶ 左端朝下 / ↷ 右端朝下）。
    let sx = center.x - dir * R;
    let tip = Pos2::new(sx - dir * 1.0, center.y + 4.0);
    let b1 = Pos2::new(sx - dir * 4.0, center.y - 0.5);
    let b2 = Pos2::new(sx + dir * 2.5, center.y - 0.5);
    p.add(Shape::convex_polygon(
        vec![tip, b1, b2],
        color,
        Stroke::NONE,
    ));
}

/// 撤销 / 前进钮：自绘箭头图标 + 文案；`enabled=false` 置灰不可点（opacity .35 语义
/// = 方案 A 置灰）。`label` = 无障碍标签（旧版全角「↶ 撤销」），`text` = 实画文案。
fn icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    text: &str,
    icon: Icon,
    enabled: bool,
) -> bool {
    let resp = ui.interact(
        rect,
        egui::Id::unique(("board_icon_btn", label)),
        btn_sense(enabled),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let p = ui.painter_at(rect);
    if enabled && resp.hovered() {
        p.rect_filled(rect, 0.0, style::SURFACE2);
    }
    pixel::stroke_rect(&p, rect, Stroke::new(1.0, style::HAIR), StrokeKind::Inside);
    let color = if enabled { style::INK } else { style::DIM };
    let tw = text::text_w(ui, text, &style::side_font());
    let (icon_w, gap) = (10.0, 4.0);
    let ix = rect.center().x - (icon_w + gap + tw) / 2.0;
    draw_icon(
        &p,
        Pos2::new(ix + icon_w / 2.0, rect.center().y),
        icon,
        color,
    );
    p.text(
        Pos2::new(ix + icon_w + gap, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        style::side_font(),
        color,
    );
    enabled && resp.clicked()
}

/// 橡皮半径面板（旧版 eraserPanel 一行式：`橡皮擦半径 <range 5–80> 20px`）。
fn eraser_panel(ui: &mut egui::Ui, p: &egui::Painter, x0: f32, y: f32, w: f32, radius: &mut f32) {
    let row = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, SUB_ROW_H));
    let font = style::label_xs();
    p.text(
        Pos2::new(row.left(), row.center().y),
        egui::Align2::LEFT_CENTER,
        "橡皮擦半径",
        font.clone(),
        style::MUTED,
    );
    let val = format!("{}px", *radius as i32);
    let label_w = text::text_w(ui, "橡皮擦半径", &font);
    let val_w = text::text_w(ui, &val, &font);
    p.text(
        Pos2::new(row.right(), row.center().y),
        egui::Align2::RIGHT_CENTER,
        val,
        font.clone(),
        style::MUTED,
    );
    let slider_rect = Rect::from_min_size(
        Pos2::new(row.left() + label_w + 6.0, y),
        Vec2::new(w - label_w - val_w - 12.0, SUB_ROW_H),
    );
    ui.scope(|ui| {
        // 滑杆宽默认 spacing.slider_width ≠ 剩余行宽 → 局部覆写；scheme_a 把
        // inactive 填充覆成白，白轨落白底不可见 → 局部调回 hair 灰（同旧实现）。
        ui.spacing_mut().slider_width = slider_rect.width();
        ui.style_mut().visuals.widgets.inactive.bg_fill = style::HAIR;
        let resp = ui.put(
            slider_rect,
            egui::Slider::new(radius, 5.0..=80.0)
                .show_value(false)
                .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 1.0 }),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::slider(
                true,
                *radius as i32 as f64,
                format!("橡皮擦半径 {radius:.0}"),
            )
        });
    });
}

/// 链接子面板（旧版 linkPanel：`<input type=checkbox> 双向链接` 同文案复刻）。
fn link_panel(ui: &mut egui::Ui, x0: f32, y: f32, w: f32, bidirectional: &mut bool) {
    let row = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w, SUB_ROW_H));
    // egui Checkbox 自带无障碍标签「双向链接」（kittest 按标签点击）。
    ui.put(row, egui::Checkbox::new(bidirectional, "双向链接"));
}

/// 图形子面板（旧版 shapePanel 三键，高 26）：矩形 / 三角形 / 圆形一行，当前黑底。
fn shape_panel(
    ui: &mut egui::Ui,
    x0: f32,
    y: f32,
    w: f32,
    current: ShapeKind,
    ppp: f32,
) -> Option<ShapeKind> {
    const KINDS: [(ShapeKind, &str); 3] = [
        (ShapeKind::Rect, "矩形"),
        (ShapeKind::Triangle, "三角形"),
        (ShapeKind::Circle, "圆形"),
    ];
    let mut clicked = None;
    let btn_w = (w - GRID_GAP * 2.0) / 3.0;
    for (i, (kind, label)) in KINDS.into_iter().enumerate() {
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (btn_w + GRID_GAP), y),
                Vec2::new(btn_w, SHAPE_H),
            ),
            ppp,
        );
        if button_at(
            ui,
            r,
            egui::Id::unique(("board_shape", label)),
            label,
            kind == current,
            true,
        ) && kind != current
        {
            clicked = Some(kind);
        }
    }
    clicked
}

/// 对齐面板（T56r 新功能；旧版 alignPanel 六 mini 钮「左/中/右/上/中/下」）。
/// 实画单字照旧版；无障碍标签用方向全名（两枚「中」按名可分）。
fn align_panel(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    x0: f32,
    y: f32,
    ppp: f32,
) -> Option<AlignMode> {
    const MODES: [(AlignMode, &str, &str); 6] = [
        (AlignMode::Left, "左", "左对齐"),
        (AlignMode::HCenter, "中", "水平居中"),
        (AlignMode::Right, "右", "右对齐"),
        (AlignMode::Top, "上", "顶对齐"),
        (AlignMode::VCenter, "中", "垂直居中"),
        (AlignMode::Bottom, "下", "底对齐"),
    ];
    let mut clicked = None;
    for (i, (mode, glyph, label)) in MODES.into_iter().enumerate() {
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (MINI_W + MINI_GAP), y),
                Vec2::new(MINI_W, MINI_H),
            ),
            ppp,
        );
        let resp = ui.interact(r, egui::Id::unique(("board_align", label)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
        if resp.hovered() {
            p.rect_filled(r, 0.0, style::SURFACE2);
        }
        pixel::stroke_rect(p, r, Stroke::new(1.0, style::HAIR), StrokeKind::Inside);
        p.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            style::label_xs(),
            style::INK,
        );
        if resp.clicked() {
            clicked = Some(mode);
        }
    }
    clicked
}

/// 一颗工具钮：当前工具黑底白字（A.css `.tool-btn.on`），其余白底描边、悬停淡底。
fn tool_button(ui: &mut egui::Ui, rect: Rect, tool: Tool, selected: bool) -> bool {
    button_at(
        ui,
        rect,
        egui::Id::unique(("board_tool", tool.label())),
        tool.label(),
        selected,
        true,
    )
}

/// 动作钮（删除选中）：形态同工具钮，`enabled=false` 置灰不可点。
fn action_button(ui: &mut egui::Ui, rect: Rect, label: &str, enabled: bool) -> bool {
    button_at(
        ui,
        rect,
        egui::Id::unique(("board_action", label)),
        label,
        false,
        enabled,
    )
}

/// 自绘小钮：选中黑底白字，其余白底描边、悬停淡底；disabled 置灰不可点。
fn button_at(
    ui: &mut egui::Ui,
    rect: Rect,
    id: egui::Id,
    label: &str,
    selected: bool,
    enabled: bool,
) -> bool {
    let resp = ui.interact(rect, id, btn_sense(enabled));
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::accesskit::Role::Button,
            enabled,
            selected,
            label.to_owned(),
        )
    });
    let p = ui.painter_at(rect);
    if selected {
        p.rect_filled(rect, 0.0, style::INK);
    } else {
        p.rect_filled(
            rect,
            0.0,
            if enabled && resp.hovered() {
                style::SURFACE2
            } else {
                style::BG
            },
        );
        pixel::stroke_rect(&p, rect, Stroke::new(1.0, style::HAIR), StrokeKind::Inside);
    }
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        style::side_font(),
        if selected {
            style::ON_INK
        } else if enabled {
            style::INK
        } else {
            style::DIM
        },
    );
    enabled && resp.clicked()
}
