//! 右栏（T77 步骤 3，Y8–Y10 + 保存态）：导入码块、国家图标条（NationGrid 复用）、
//! 动作钮组、版本历史 / DIY 库空态骨架（T78 填）。
//!
//! - 导入码（Y8）：`IMPORT CODE` 小标 + 16 位码（等宽字距）+「复制」（剪贴板 +
//!   toast）+「重新发号」（样机新增钮，调 [`kz_store::Store::diy_card_next_code`]
//!   换码——偏差留审）；
//! - 保存态指示 = 状态行（旧版 statusOverride 口径，[`DiyEditorState::status_line`]）；
//! - 国家图标条（Y9）：10 国两行 5 列 + 中立整行，选中黑底反白（C11 同源组件）；
//! - 动作（Y10）：保存到 DIY 库（黑底长钮，保存前强制渲染最新帧出缩略图——
//!   保存编排见 [`super::DiyPage`]）、导出 PNG（T79 占位禁用）、预览（浮层全屏
//!   显示当前纹理）、打包 DIY zip（T79 占位禁用）。

use std::collections::BTreeSet;

use egui::{vec2, Align2, Pos2, RichText, Sense, Stroke};

use kz_core::Nation;
use kz_media::CardMedia;

use super::state::{DiyEditorState, SaveState};
use crate::style;
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::pixel;

/// 本帧右栏动作上报（mod.rs 编排）。
#[derive(Debug, Default, PartialEq, Eq)]
pub enum RightAction {
    #[default]
    None,
    /// 保存到 DIY 库（等最新帧出缩略图 → store 落库）。
    Save,
    /// 复制导入码（剪贴板 + toast）。
    CopyCode,
    /// 重新发号（diy_card_next_code 换码；偏差留审）。
    NewCode,
    /// 打开预览浮层（全屏显示当前纹理）。
    Preview,
}

/// 右栏一帧。`icon_dir` = 国家图标目录（App 装配注入）。
pub fn show(
    ui: &mut egui::Ui,
    st: &mut DiyEditorState,
    media: &mut CardMedia,
    icon_dir: &std::path::Path,
) -> RightAction {
    let mut action = RightAction::None;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 24,
            right: 32,
            top: 20,
            bottom: 24,
        })
        .show(ui, |ui| {
            action = right_content(ui, st, media, icon_dir);
        });
    action
}

fn right_content(
    ui: &mut egui::Ui,
    st: &mut DiyEditorState,
    media: &mut CardMedia,
    icon_dir: &std::path::Path,
) -> RightAction {
    let mut action = RightAction::None;
    let now = ui.ctx().time();
    let _ = now;

    // 导入码块（Y8）。
    ui.label(
        RichText::new("IMPORT CODE")
            .font(style::label_xs())
            .color(style::DIM),
    );
    ui.add_space(4.0);
    // 等宽族在子集字体里为空（坑 #73 同源：界面只用 Proportional/medium 两族），
    // 码位用 Medium 字重 + 字距留白近似旧版 Consolas 口径；缺位回显 ASCII 连字符。
    ui.label(
        RichText::new(if st.card.code.is_empty() {
            "-"
        } else {
            &st.card.code
        })
        .font(style::detail_name_font()),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if small_btn(ui, "复制导入码", "复制", st.save != SaveState::Saving).clicked() {
            action = RightAction::CopyCode;
        }
        let rec = small_btn(ui, "重新发号", "重新发号", st.save != SaveState::Saving);
        let rec_clicked = rec.clicked();
        rec.on_hover_text("换一个新导入码（旧码作废）");
        if rec_clicked {
            action = RightAction::NewCode;
        }
    });
    ui.add_space(10.0);
    // 保存态指示（旧版 statusOverride 口径）。
    ui.label(
        RichText::new(st.status_line())
            .font(style::label_small())
            .color(style::DIM),
    );
    // 分隔线（kz-code border-bottom hair）。
    hr(ui);
    ui.add_space(16.0);

    // 国家图标条（Y9：5×2 + 中立整行；选中黑底反白）。
    ui.label(RichText::new("国家 · 原版图标").font(style::label_strong()));
    ui.add_space(8.0);
    let mut selected = BTreeSet::new();
    selected.insert(st.card.nation);
    let rows = vec![
        NationRow {
            nations: vec![
                Nation::Germany,
                Nation::UnitedKingdom,
                Nation::Japan,
                Nation::SovietUnion,
                Nation::UnitedStates,
            ],
            wide: false,
            locked: false,
        },
        NationRow {
            nations: vec![
                Nation::France,
                Nation::Italy,
                Nation::Poland,
                Nation::Finland,
                Nation::Anzac,
            ],
            wide: false,
            locked: false,
        },
        NationRow {
            nations: vec![Nation::Neutral],
            wide: true,
            locked: false,
        },
    ];
    let grid = NationGrid {
        rows,
        selected: &selected,
        count: &|_| 0,
        tag: &|_| None,
        cell_h: 50.0,
        show_count: false,
    };
    let page_ctx = ui.ctx().clone();
    grid.show(ui, media, icon_dir, &mut |n| {
        if st.card.nation != n {
            st.card.nation = n;
            st.mark_dirty(page_ctx.time());
        }
    });
    ui.add_space(20.0);

    // 动作钮组（Y10）。
    ui.label(RichText::new("保存与导出").font(style::label_strong()));
    ui.add_space(8.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
        let saving = st.save == SaveState::Saving;
        // 保存 = 主钮（黑底长钮；保存中禁点）。
        if primary_btn(ui, "保存到 DIY 库", !saving) {
            action = RightAction::Save;
        }
        ui.add_space(8.0);
        let png = secondary_btn(ui, "导出 PNG（1000×1404）", false);
        let png_clicked = png.clicked();
        png.on_hover_text("T79 接入文件对话框");
        if png_clicked {
            // 禁用态不响应（enabled=false 时 widget_info 已标不可用）。
        }
        ui.add_space(8.0);
        if secondary_btn(ui, "预览", true).clicked() {
            action = RightAction::Preview;
        }
        ui.add_space(8.0);
        let zip = secondary_btn(ui, "打包 DIY zip", false);
        let zip_clicked = zip.clicked();
        zip.on_hover_text("T79 接入");
        if zip_clicked {}
    });
    ui.add_space(24.0);

    // 版本历史（空态骨架；T78 填）。
    ui.label(RichText::new("版本历史").font(style::label_strong()));
    ui.add_space(8.0);
    let ver_empty = if st.card.code.is_empty() {
        "保存后显示版本"
    } else {
        "版本列表 T78 接入"
    };
    ui.label(
        RichText::new(ver_empty)
            .font(style::label_small())
            .color(style::MUTED2),
    );
    ui.add_space(24.0);

    // DIY 库（空态骨架；T78 填）。
    let n = st.cards_cache.len();
    ui.label(RichText::new("DIY 库").font(style::label_strong()));
    ui.add_space(8.0);
    if n == 0 {
        ui.label(
            RichText::new("DIY 库为空")
                .font(style::label_small())
                .color(style::MUTED2),
        );
    } else {
        ui.label(
            RichText::new(format!("共 {n} 张 · 载入列表 T78 接入"))
                .font(style::label_small())
                .color(style::MUTED2),
        );
    }

    action
}

// ===== 小控件 =====

/// 分隔线（1px hair）。
fn hr(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, style::HAIR),
    );
}

/// 小钮（复制 / 重新发号：无框、dim 字、悬停下划线——kz-btn 边框口径）。
fn small_btn(ui: &mut egui::Ui, a11y: &str, label: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(72.0, 24.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, a11y.to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered() && enabled;
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, if hover { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if hover || enabled {
            style::INK
        } else {
            style::MUTED2
        },
    );
    resp
}

/// 主钮（黑底白字长钮；kz-pri：height 30、700 字重）。
fn primary_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let p = ui.painter();
    p.rect_filled(rect, 0.0, style::INK);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label_strong(),
        style::ON_INK,
    );
    enabled && resp.clicked()
}

/// 次钮（1px hair 描边长钮；enabled = 可点）。
fn secondary_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered() && enabled;
    if hover {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if enabled { style::INK } else { style::MUTED2 },
    );
    resp
}
