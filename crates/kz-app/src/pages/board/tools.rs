//! 左侧工具面板（T56 / B2，样机 09）：九工具两列竖排（选择黑底白字 = 当前工具）、
//! 下方「着色 ■」展开色板小面板。本任务只做按钮切换与着色状态存取；各工具的画布
//! 行为在 T57（卡牌/便签/链接）、T58（画笔/橡皮/文字/直线/图形）、T59（图片）。
//!
//! 着色口径（决策 #105）：11 色色板挂账后续统一处理，当前色板只放黑一格
//! （值 = [`kz_core::COLOR_BLACK`]）；着色状态只存 [`super::BoardPage::brush_color`]，
//! T58+ 各工具取色从这里读。■ 方块 painter 自绘（坑 #73：字形不在字体子集里）。

use egui::{Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use kz_core::COLOR_BLACK;

use crate::style;
use crate::widgets::pixel;

/// 工具（旧版 Fabric 页 `data-tool` 九键，顺序 = 样机 09 两列自上而下）。pub =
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
        }
    }

    /// 两列排布的全部工具（顺序 = 样机 09：行序从左到右）。
    const ALL: [Tool; 9] = [
        Tool::Select,
        Tool::ImportCard,
        Tool::Image,
        Tool::Text,
        Tool::Pen,
        Tool::Eraser,
        Tool::Line,
        Tool::Shape,
        Tool::Link,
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

/// 面板总宽（两列工具 + 列距；画布左缘 = 面板右缘 + [`super::TOOL_CANVAS_GAP`]）。
pub(crate) const TOOL_PANEL_W: f32 = TOOL_W * 2.0 + GAP;

/// 着色值 → 屏显色（当前值空间只有黑 = COLOR_BLACK #1B1D19；T58 色板扩 11 色时换解析）。
pub(crate) fn brush_to_color32(_value: &str) -> Color32 {
    Color32::from_rgb(0x1B, 0x1D, 0x19)
}

/// 工具面板 + 着色小面板（B2）。`origin` = 面板左上（画布顶对齐）。
/// 返回本帧点中的工具（无点击 = None）。
pub(crate) fn tools_panel(
    ui: &mut egui::Ui,
    origin: Pos2,
    current: Tool,
    color_open: &mut bool,
    brush_color: &mut String,
) -> Option<Tool> {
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
            clicked = Some(tool);
        }
    }

    // ── 着色行：「着色 ■」——方块 painter 自绘（坑 #73），整行可点开/收色板。
    let color_y = origin.y + 5.0 * (TOOL_H + GAP) + COLOR_GAP_TOP;
    let square = Rect::from_min_size(
        Pos2::new(origin.x + TOOL_W - COLOR_SQUARE, color_y + (TOOL_H - COLOR_SQUARE) / 2.0),
        Vec2::splat(COLOR_SQUARE),
    );
    let row_rect = Rect::from_min_size(Pos2::new(origin.x, color_y), Vec2::new(TOOL_W, TOOL_H));
    let resp = ui.interact(
        row_rect,
        egui::Id::unique("board_color_toggle"),
        egui::Sense::click(),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::accesskit::Role::Button,
            true,
            *color_open,
            "着色",
        )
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
    if *color_open {
        let pal_y = color_y + TOOL_H + GAP;
        let panel = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(origin.x, pal_y),
                Vec2::new(TOOL_W, SWATCH + 16.0),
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
        let swatch = pixel::snap_rect(
            Rect::from_min_size(
                Pos2::new(panel.left() + 8.0, panel.top() + 8.0),
                Vec2::splat(SWATCH),
            ),
            ppp,
        );
        let sw = ui.interact(swatch, egui::Id::unique("board_color_black"), egui::Sense::click());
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
    }
    clicked
}

/// 一颗工具钮：当前工具黑底白字（B2 口径），其余白底描边、悬停淡底。
/// 返回是否本帧被点中。
fn tool_button(ui: &mut egui::Ui, rect: Rect, tool: Tool, selected: bool) -> bool {
    let resp = ui.interact(rect, egui::Id::unique(("board_tool", tool.label())), egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, tool.label())
    });
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 0.0, style::INK);
    } else {
        painter.rect_filled(rect, 0.0, if resp.hovered() { style::SURFACE2 } else { style::BG });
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
        tool.label(),
        style::side_font(),
        if selected { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}
