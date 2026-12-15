//! 左侧工具面板（T56 / B2，样机 09）：九工具两列竖排（选择黑底白字 = 当前工具）、
//! 下方「着色 ■」展开色板小面板；T58 起按当前工具挂子面板——图形工具 = 矩形 /
//! 三角形 / 圆形三键（旧版 shapePanel），橡皮工具 = 半径滑杆（旧版 eraserPanel，
//! 5–80px 默认 20 同值域）。各工具的画布行为：T57（卡牌/便签/链接）、T58
//! （画笔/橡皮/文字/直线/图形，见 interact.rs）、T59（图片）。
//!
//! 着色口径（决策 #105）：11 色色板挂账后续统一处理，当前色板只放黑一格
//! （值 = [`kz_core::COLOR_BLACK`]）；着色状态只存 [`super::BoardPage::brush_color`]，
//! T58 起画笔 / 文字 / 直线 / 图形取色从这里读。■ 方块 painter 自绘（坑 #73：
//! 字形不在字体子集里）。

use egui::{Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use kz_core::{ShapeKind, COLOR_BLACK};

use crate::style;
use crate::widgets::pixel;

/// 工具（样机 09 两列自上而下；T57 增第 10 钮「便签」补产品 67 的「便签工具」
/// ——旧版实体是侧栏底部「＋ 便签」长钮（见 T57 验收文档旧版对照），样机 09 的
/// 工具网格在「链接」旁留了空位，落位该空位不挤动九钮原序）。pub =
/// [`super::BoardPage::tool`] 的测试直驱口径（T95 起页面状态 pub 字段惯例）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// 选择（默认；T55 现有交互专属）。
    #[default]
    Select,
    /// 导入卡牌（T57 选卡浮层）。
    ImportCard,
    /// 图片（T59）。
    Image,
    /// 文字（T58 点画布输入）。
    Text,
    /// 画笔（T58，色取着色面板）。
    Pen,
    /// 橡皮（T58）。
    Eraser,
    /// 直线（T58 拖出两点）。
    Line,
    /// 图形：矩形 / 三角形 / 圆形（T58 拖出包围盒）。
    Shape,
    /// 链接（T57 点两个便签成链）。
    Link,
    /// 便签（T57 点画布弹「添加便签」浮层；产品 67）。
    Note,
}

impl Tool {
    /// 面板钮文案（= 样机 09 / B2 口径）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Tool::Select => "选择",
            Tool::ImportCard => "导入卡牌",
            Tool::Image => "图片",
            Tool::Text => "文字",
            Tool::Pen => "画笔",
            Tool::Eraser => "橡皮",
            Tool::Line => "直线",
            Tool::Shape => "图形",
            Tool::Link => "链接",
            Tool::Note => "便签",
        }
    }

    /// 两列排布的全部工具（顺序 = 样机 09：行序从左到右；Note 追加补空位）。
    const ALL: [Tool; 10] = [
        Tool::Select,
        Tool::ImportCard,
        Tool::Image,
        Tool::Text,
        Tool::Pen,
        Tool::Eraser,
        Tool::Line,
        Tool::Shape,
        Tool::Link,
        Tool::Note,
    ];
}

/// 工具钮宽（样机 09 实测比例：约 72×22 小框）。
const TOOL_W: f32 = 72.0;
/// 工具钮高（侧栏控件同款 22）。
const TOOL_H: f32 = style::CHIP_H;
/// 两列列距 / 行距。
const GAP: f32 = 8.0;
/// 「着色」行与工具区、色板之间的留白（样机 09 着色行离工具区更远）。
const COLOR_GAP_TOP: f32 = 14.0;
/// 着色方块边长（「着色 ■」的 ■）。
const COLOR_SQUARE: f32 = 10.0;
/// 色板色块边长。
const SWATCH: f32 = 16.0;
/// 图形子面板 / 橡皮半径面板的面板内距（同色板 8）。
const PANEL_PAD: f32 = 8.0;
/// 图形子面板三键键宽（三键一行：3×45 + 2×4 内距内放下）。
const SHAPE_BTN_W: f32 = 45.0;
/// 图形三键列距。
const SHAPE_BTN_GAP: f32 = 4.0;

/// 面板总宽（两列工具 + 列距；画布左缘 = 面板右缘 + [`super::TOOL_CANVAS_GAP`]）。
pub(crate) const TOOL_PANEL_W: f32 = TOOL_W * 2.0 + GAP;

/// 着色值 → 屏显色（当前值空间只有黑 = COLOR_BLACK #1B1D19；T58 色板扩 11 色时换解析）。
pub(crate) fn brush_to_color32(_value: &str) -> Color32 {
    Color32::from_rgb(0x1B, 0x1D, 0x19)
}

/// 工具面板的点击动作（T58：图形面板三键切 [`ShapeKind`]，其余 = 切工具）。
pub(crate) enum PanelAction {
    /// 切当前工具（B2 九钮）。
    Tool(Tool),
    /// 切图形种类（旧版 shape 面板 `data-shape` 三键；仅图形工具下可见）。
    ShapeKind(ShapeKind),
}

/// 工具面板 + 着色小面板（B2）+ 工具子面板（T58：图形三键 / 橡皮半径；T57：链接
/// 工具 = 「双向链接」勾选框，旧版 `linkPanel` 同位落法 = 工具列下方，当前工具
/// 对应才显示）。`origin` = 面板左上（画布顶对齐）。返回本帧点中的动作（无点击
/// = None）。
#[allow(clippy::too_many_arguments)] // 面板输入即这八样（wall_tile / top_bar::show 先例）
pub(crate) fn tools_panel(
    ui: &mut egui::Ui,
    origin: Pos2,
    current: Tool,
    color_open: &mut bool,
    brush_color: &mut String,
    current_shape: ShapeKind,
    eraser_radius: &mut f32,
    bidirectional: &mut bool,
) -> Option<PanelAction> {
    let mut clicked = None;
    let ppp = ui.ctx().pixels_per_point();

    // 九工具两列（行序 = ALL 数组序）。
    for (i, tool) in Tool::ALL.into_iter().enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(
                    origin.x + col * (TOOL_W + GAP),
                    origin.y + row * (TOOL_H + GAP),
                ),
                Vec2::new(TOOL_W, TOOL_H),
            ),
            ppp,
        );
        if tool_button(ui, r, tool, tool == current) && tool != current {
            clicked = Some(PanelAction::Tool(tool));
        }
    }

    // ── 着色行：「着色 ■」——方块 painter 自绘（坑 #73），整行可点开/收色板。
    let color_y = origin.y + 5.0 * (TOOL_H + GAP) + COLOR_GAP_TOP;
    let square = Rect::from_min_size(
        Pos2::new(
            origin.x + TOOL_W - COLOR_SQUARE,
            color_y + (TOOL_H - COLOR_SQUARE) / 2.0,
        ),
        Vec2::splat(COLOR_SQUARE),
    );
    let row_rect = Rect::from_min_size(Pos2::new(origin.x, color_y), Vec2::new(TOOL_W, TOOL_H));
    let resp = ui.interact(
        row_rect,
        egui::Id::unique("board_color_toggle"),
        egui::Sense::click(),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, *color_open, "着色")
    });
    if resp.clicked() {
        *color_open = !*color_open;
    }
    let painter = ui.painter_at(row_rect);
    if resp.hovered() {
        painter.rect_filled(row_rect, 0.0, style::SURFACE2);
    }
    painter.text(
        Pos2::new(origin.x, row_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "着色",
        style::side_font(),
        style::INK,
    );
    painter.rect_filled(square, 0.0, brush_to_color32(brush_color));
    pixel::stroke_rect(
        &painter,
        square,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );

    // ── 色板小面板（决策 #105：当前只黑一格；11 色色板挂账）。
    let mut sub_y = color_y + TOOL_H + GAP; // 子面板基线（色板收起时贴着色行）
    if *color_open {
        let pal_h = SWATCH + 16.0;
        let panel = pixel::snap_rect(
            Rect::from_min_size(Pos2::new(origin.x, sub_y), Vec2::new(TOOL_W, pal_h)),
            ppp,
        );
        let painter = ui.painter_at(panel);
        painter.rect_filled(panel, 0.0, style::BG);
        pixel::stroke_rect(
            &painter,
            panel,
            Stroke::new(1.0, style::HAIR),
            StrokeKind::Inside,
        );
        let swatch = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(panel.left() + 8.0, panel.top() + 8.0),
                Vec2::splat(SWATCH),
            ),
            ppp,
        );
        let sw = ui.interact(
            swatch,
            egui::Id::unique("board_color_black"),
            egui::Sense::click(),
        );
        // 当前唯一可选值恒为选中态（色板只有黑一格）。
        sw.widget_info(|| {
            egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, true, "黑色")
        });
        if sw.clicked() {
            *brush_color = COLOR_BLACK.to_owned();
        }
        painter.rect_filled(swatch, 0.0, brush_to_color32(brush_color));
        pixel::stroke_rect(
            &painter,
            swatch,
            Stroke::new(1.5, style::INK),
            StrokeKind::Inside,
        );
        sub_y += pal_h + GAP; // 色板开着 → 子面板往下让
    }

    // ── 工具子面板（T58 shapePanel / eraserPanel，T57 linkPanel 同位）：当前工具
    //    对应才显示。
    match current {
        Tool::Shape => {
            if let Some(kind) = shape_panel(ui, origin.x, sub_y, current_shape, ppp) {
                clicked = Some(PanelAction::ShapeKind(kind));
            }
        }
        Tool::Eraser => eraser_panel(ui, origin.x, sub_y, eraser_radius, ppp),
        Tool::Link => link_panel(ui, origin.x, sub_y, bidirectional, ppp),
        _ => {}
    }
    clicked
}

/// 链接子面板（旧版 `linkPanel`：`<input type=checkbox> 双向链接` 同文案复刻）。
/// 勾选态 = 建链时的 bidirectional（true = 两端都画箭头）。
fn link_panel(ui: &mut egui::Ui, x: f32, y: f32, bidirectional: &mut bool, ppp: f32) {
    let panel = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x, y),
            Vec2::new(TOOL_PANEL_W, TOOL_H + PANEL_PAD * 2.0),
        ),
        ppp,
    );
    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, 0.0, style::BG);
    pixel::stroke_rect(
        &painter,
        panel,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );
    let box_rect = Rect::from_min_size(
        Pos2::new(panel.left() + PANEL_PAD, panel.top() + PANEL_PAD),
        Vec2::new(TOOL_PANEL_W - PANEL_PAD * 2.0, TOOL_H),
    );
    // egui Checkbox 自带无障碍标签「双向链接」（kittest 按标签点击）。
    ui.put(box_rect, egui::Checkbox::new(bidirectional, "双向链接"));
}

/// 图形子面板（旧版 `shapePanel` 三键）：矩形 / 三角形 / 圆形一行，当前形状黑底。
/// 返回本帧点中的形状。
fn shape_panel(
    ui: &mut egui::Ui,
    x: f32,
    y: f32,
    current: ShapeKind,
    ppp: f32,
) -> Option<ShapeKind> {
    const KINDS: [(ShapeKind, &str); 3] = [
        (ShapeKind::Rect, "矩形"),
        (ShapeKind::Triangle, "三角形"),
        (ShapeKind::Circle, "圆形"),
    ];
    let mut clicked = None;
    let panel = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x, y),
            Vec2::new(TOOL_PANEL_W, TOOL_H + PANEL_PAD * 2.0),
        ),
        ppp,
    );
    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, 0.0, style::BG);
    pixel::stroke_rect(
        &painter,
        panel,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );
    for (i, (kind, label)) in KINDS.into_iter().enumerate() {
        let r = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(
                    panel.left() + PANEL_PAD + i as f32 * (SHAPE_BTN_W + SHAPE_BTN_GAP),
                    panel.top() + PANEL_PAD,
                ),
                Vec2::new(SHAPE_BTN_W, TOOL_H),
            ),
            ppp,
        );
        if button_at(
            ui,
            r,
            egui::Id::unique(("board_shape", label)),
            label,
            kind == current,
        ) && kind != current
        {
            clicked = Some(kind);
        }
    }
    clicked
}

/// 橡皮半径面板（旧版 `eraserPanel`：`橡皮擦半径 <input type=range min=5 max=80
/// value=20> 20px` 同口径复刻 = 文案行 + 滑杆行，值域 / 默认值照抄）。
fn eraser_panel(ui: &mut egui::Ui, x: f32, y: f32, radius: &mut f32, ppp: f32) {
    let panel = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(x, y),
            Vec2::new(TOOL_PANEL_W, TOOL_H * 2.0 + PANEL_PAD * 2.0 + 4.0),
        ),
        ppp,
    );
    let painter = ui.painter_at(panel);
    painter.rect_filled(panel, 0.0, style::BG);
    pixel::stroke_rect(
        &painter,
        panel,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );
    // 文案行：左「橡皮擦半径」，右当前值「Npx」（旧版 span 同义； painter 自绘）。
    let label_rect = Rect::from_min_size(
        Pos2::new(panel.left() + PANEL_PAD, panel.top() + PANEL_PAD),
        Vec2::new(TOOL_PANEL_W - PANEL_PAD * 2.0, TOOL_H),
    );
    painter.text(
        Pos2::new(label_rect.left(), label_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "橡皮擦半径",
        style::side_font(),
        style::INK,
    );
    painter.text(
        Pos2::new(label_rect.right(), label_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{}px", *radius as i32),
        style::side_font(),
        style::DIM,
    );
    // 滑杆行：egui Slider（键盘 / 拖动 / accesskit 全带；柄 = 方框直角，方案 A）。
    // 无障碍标签 = 面板名（kittest 按含「橡皮擦半径」查）。
    let slider_rect = Rect::from_min_size(
        Pos2::new(
            panel.left() + PANEL_PAD,
            panel.top() + PANEL_PAD + TOOL_H + 4.0,
        ),
        Vec2::new(TOOL_PANEL_W - PANEL_PAD * 2.0, TOOL_H),
    );
    let rail_w = slider_rect.width();
    ui.scope(|ui| {
        // 滑杆宽默认 spacing.slider_width(≈100) ≠ 面板行宽 → 局部覆写；
        // scheme_a 把 widget 态 bg_fill 全覆成白（方案 A 面板底），白轨落在白
        // 面板上不可见 → 本面板局部把 inactive 填充调回 hair 灰（描边仍 ink），
        // 覆写关在 scope 子 Ui 里不外泄。
        ui.spacing_mut().slider_width = rail_w;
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

/// 一颗工具钮：当前工具黑底白字（B2 口径），其余白底描边、悬停淡底。
/// 返回是否本帧被点中。
fn tool_button(ui: &mut egui::Ui, rect: Rect, tool: Tool, selected: bool) -> bool {
    button_at(
        ui,
        rect,
        egui::Id::unique(("board_tool", tool.label())),
        tool.label(),
        selected,
    )
}

/// 自绘小钮（工具钮 / 图形三键共用）：选中黑底白字，其余白底描边、悬停淡底。
/// 返回是否本帧被点中。
fn button_at(ui: &mut egui::Ui, rect: Rect, id: egui::Id, label: &str, selected: bool) -> bool {
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, label)
    });
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 0.0, style::INK);
    } else {
        painter.rect_filled(
            rect,
            0.0,
            if resp.hovered() {
                style::SURFACE2
            } else {
                style::BG
            },
        );
        pixel::stroke_rect(
            &painter,
            rect,
            Stroke::new(1.0, style::HAIR),
            StrokeKind::Inside,
        );
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        style::side_font(),
        if selected { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}
