//! zip 导入导出的两个浮层（T51 / #101⑤）：导出 = 小浮层勾「附带卡组图片」→
//! rfd 保存（B 方案）；导入 = 结果浮层（导入 / 跳过 / 错误三段，设置键
//! `import_result_popup` 可关——UI 随 M10，键先立，默认开）。
//! 动作只上报：落盘 / 读库在 app.rs（浮层无 IO，kittest 可直接驱动）。

use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use kz_store::ImportReport;

use crate::style;
use crate::widgets::{modal, pixel};

const PANEL_W: f32 = 420.0;
const PAD: f32 = 20.0;
const HEAD_H: f32 = 48.0;
const FOOT_H: f32 = 56.0;
const ROW_H: f32 = 26.0;
const GAP: f32 = 8.0;
const MAX_ROWS: f32 = 8.0;

// ─────────────────────────── 导出勾选浮层 ───────────────────────────

pub struct PackExportPage {
    modal: modal::Modal,
    pub include_images: bool,
}

impl Default for PackExportPage {
    fn default() -> Self {
        Self {
            modal: modal::Modal::new(),
            include_images: false,
        }
    }
}

impl PackExportPage {
    /// 打开（A7 F3）：勾选随打开复位为默认不勾——上次留着「已勾选」直接导出会
    /// 意外走含图的同步渲染。
    pub fn open(&mut self, now: f64) {
        self.include_images = false;
        self.modal.open(now);
    }

    pub fn active(&self) -> bool {
        self.modal.active()
    }

    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    /// show → `Some(include_images)` = 用户点了「导出」（app.rs 落盘 + toast）。
    pub fn show(&mut self, ui: &mut egui::Ui, official_count: usize) -> Option<bool> {
        let (t, done) = self.modal.progress(ui.ctx())?;
        if done {
            self.modal.finish();
            return None;
        }
        let live = self.modal.live();
        if self.modal.mask_clicked(ui, t) {
            return None;
        }
        let ppp = ui.ctx().pixels_per_point();
        let panel_h = HEAD_H + ROW_H * 3.0 + FOOT_H + PAD * 2.0;

        let mut close = false;
        let mut export = false;
        modal::panel(
            ui,
            "pack_export_panel",
            Vec2::new(PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                // ── 头部：标题居中 + × 右上 ──
                let head_cy = panel.top() + PAD + HEAD_H * 0.5;
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "导出卡组库",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x = ui.interact(
                    pixel::snap_rect(
                        Rect::from_center_size(
                            Pos2::new(panel.right() - PAD - 12.0, head_cy),
                            Vec2::splat(28.0),
                        ),
                        ppp,
                    ),
                    Id::unique("pack_export_close"),
                    Sense::click(),
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "关闭导出浮层")
                });
                p.text(
                    x.rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::DIM,
                );
                if live && x.clicked() {
                    close = true;
                }

                // ── 说明两行 ──
                let line = |_ui: &mut egui::Ui, cy: f32, text: String| {
                    p.text(
                        Pos2::new(panel.left() + PAD, cy),
                        Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(12.0),
                        style::DIM,
                    );
                };
                line(
                    ui,
                    panel.top() + PAD + HEAD_H + ROW_H * 0.5,
                    format!("将导出官方卡组 {official_count} 套；DIY 卡组自动跳过。"),
                );
                line(
                    ui,
                    panel.top() + PAD + HEAD_H + ROW_H * 1.5,
                    "导入以卡组码为准，同名自动改名。".to_owned(),
                );

                // ── 勾选行：方块 + 文案整行可点 ──
                let row_top = panel.top() + PAD + HEAD_H + ROW_H * 2.0;
                let row = Rect::from_min_size(
                    Pos2::new(panel.left() + PAD, row_top),
                    Vec2::new(panel.width() - PAD * 2.0, ROW_H),
                );
                let r = ui.interact(row, Id::unique("pack_export_images_row"), Sense::click());
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::CheckBox,
                        live,
                        if self.include_images {
                            "附带卡组图片：已勾选"
                        } else {
                            "附带卡组图片：未勾选"
                        },
                    )
                });
                if live && r.clicked() {
                    self.include_images = !self.include_images;
                }
                let box_rect = Rect::from_center_size(
                    Pos2::new(row.left() + 8.0, row.center().y),
                    Vec2::splat(14.0),
                );
                let pp = ui.painter();
                if self.include_images {
                    pp.rect_filled(pixel::snap_rect(box_rect, ppp), 0.0, style::INK);
                    let c = box_rect.center();
                    let tick = Stroke::new(1.5, style::ON_INK);
                    pp.line_segment(
                        [Pos2::new(c.x - 3.5, c.y), Pos2::new(c.x - 1.0, c.y + 2.5)],
                        tick,
                    );
                    pp.line_segment(
                        [
                            Pos2::new(c.x - 1.0, c.y + 2.5),
                            Pos2::new(c.x + 3.5, c.y - 2.5),
                        ],
                        tick,
                    );
                } else {
                    pp.rect_stroke(
                        pixel::snap_rect(box_rect, ppp),
                        0.0,
                        Stroke::new(1.0, style::HAIR),
                        egui::StrokeKind::Inside,
                    );
                }
                p.text(
                    Pos2::new(box_rect.right() + 8.0, row.center().y),
                    Align2::LEFT_CENTER,
                    "附带卡组图片（每套一张 PNG）",
                    FontId::proportional(12.0),
                    style::INK,
                );

                // ── 底部：取消 + 导出 ──
                let foot_cy = panel.bottom() - PAD - FOOT_H * 0.5;
                let (btn_w, btn_h) = (88.0, 30.0);
                let ok_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - PAD - btn_w * 0.5, foot_cy),
                        Vec2::new(btn_w, btn_h),
                    ),
                    ppp,
                );
                let cancel_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(ok_rect.left() - GAP - btn_w * 0.5, foot_cy),
                        Vec2::new(btn_w, btn_h),
                    ),
                    ppp,
                );
                let cancel = ui.put(
                    cancel_rect,
                    egui::Button::new(
                        egui::RichText::new("取消")
                            .font(FontId::proportional(12.0))
                            .color(style::INK),
                    )
                    .fill(style::BG)
                    .stroke(Stroke::new(1.0, style::HAIR))
                    .corner_radius(0.0),
                );
                if live && cancel.clicked() {
                    close = true;
                }
                let ok = ui.put(
                    ok_rect,
                    egui::Button::new(
                        egui::RichText::new("导出")
                            .font(FontId::proportional(12.0))
                            .color(style::ON_INK),
                    )
                    .fill(style::INK)
                    .corner_radius(0.0),
                );
                if live && ok.clicked() {
                    export = true;
                }
            },
        );

        if export {
            return Some(self.include_images);
        }
        if close {
            self.modal.close(ui.ctx().time());
        }
        None
    }
}

// ─────────────────────────── 导入结果浮层 ───────────────────────────

pub struct PackReportPage {
    modal: modal::Modal,
    report: Option<ImportReport>,
}

impl Default for PackReportPage {
    fn default() -> Self {
        Self {
            modal: modal::Modal::new(),
            report: None,
        }
    }
}

impl PackReportPage {
    pub fn open(&mut self, now: f64, report: ImportReport) {
        self.modal.open(now);
        self.report = Some(report);
    }

    pub fn active(&self) -> bool {
        self.modal.active()
    }

    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.report.as_ref() else {
            return;
        };
        let Some((t, done)) = self.modal.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.modal.finish();
            return;
        }
        let live = self.modal.live();
        if self.modal.mask_clicked(ui, t) {
            return;
        }
        let ppp = ui.ctx().pixels_per_point();

        // 行 = 摘要 1 + 各段标题 / 条目（每段有内容才占行），超 8 行滚动。
        let seg = |n: usize, _head: &str| if n > 0 { n + 1 } else { 0 };
        let body_rows = (seg(report.decks.len(), "导入")
            + seg(report.skipped.len(), "跳过")
            + seg(report.errors.len(), "错误")) as f32;
        let visible = body_rows.clamp(1.0, MAX_ROWS);
        let panel_h = HEAD_H + ROW_H * (1.0 + visible) + FOOT_H + PAD * 2.0;

        let mut close = false;
        modal::panel(
            ui,
            "pack_report_panel",
            Vec2::new(PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                // ── 头部：标题居中 + × 右上 ──
                let head_cy = panel.top() + PAD + HEAD_H * 0.5;
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "导入卡组库",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x = ui.interact(
                    pixel::snap_rect(
                        Rect::from_center_size(
                            Pos2::new(panel.right() - PAD - 12.0, head_cy),
                            Vec2::splat(28.0),
                        ),
                        ppp,
                    ),
                    Id::unique("pack_report_close"),
                    Sense::click(),
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "关闭导入结果")
                });
                p.text(
                    x.rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::DIM,
                );
                if live && x.clicked() {
                    close = true;
                }

                // ── 摘要行 ──
                let summary_top = panel.top() + PAD + HEAD_H;
                p.text(
                    Pos2::new(panel.left() + PAD, summary_top + ROW_H * 0.5),
                    Align2::LEFT_CENTER,
                    format!(
                        "导入 {} 套 · 跳过 {} · 错误 {}",
                        report.imported,
                        report.skipped.len(),
                        report.errors.len()
                    ),
                    FontId::proportional(12.0),
                    style::INK,
                );

                // ── 分段列表（滚动区）──
                let list_top = summary_top + ROW_H;
                let list_h = ROW_H * visible;
                let mut list_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        Pos2::new(panel.left() + PAD, list_top),
                        Vec2::new(panel.width() - PAD * 2.0, list_h),
                    )));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(list_h)
                    .show(&mut list_ui, |ui| {
                        let head = |ui: &mut egui::Ui, text: &str| {
                            ui.add_sized(
                                [ui.available_width(), ROW_H],
                                egui::Label::new(
                                    egui::RichText::new(text)
                                        .font(FontId::proportional(12.0))
                                        .strong()
                                        .color(style::INK),
                                ),
                            );
                        };
                        let row = |ui: &mut egui::Ui, left: &str, right: &str| {
                            ui.horizontal(|ui| {
                                ui.set_min_height(ROW_H);
                                ui.label(
                                    egui::RichText::new(left)
                                        .font(FontId::proportional(12.0))
                                        .color(style::INK),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(right)
                                                .font(FontId::proportional(11.0))
                                                .color(style::DIM),
                                        );
                                    },
                                );
                            });
                        };
                        if !report.decks.is_empty() {
                            head(ui, "已导入");
                            for d in &report.decks {
                                row(ui, &d.name, &format!("{} 张", d.card_count));
                            }
                        }
                        if !report.skipped.is_empty() {
                            head(ui, "已跳过");
                            for s in &report.skipped {
                                row(ui, s.name.as_deref().unwrap_or("（无名条目）"), &s.reason);
                            }
                        }
                        if !report.errors.is_empty() {
                            head(ui, "错误");
                            for s in &report.errors {
                                row(ui, s.name.as_deref().unwrap_or("（无名条目）"), &s.reason);
                            }
                        }
                    });

                // ── 底部：关闭 ──
                let foot_cy = panel.bottom() - PAD - FOOT_H * 0.5;
                let ok_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - PAD - 44.0, foot_cy),
                        Vec2::new(88.0, 30.0),
                    ),
                    ppp,
                );
                let ok = ui.put(
                    ok_rect,
                    egui::Button::new(
                        egui::RichText::new("关闭")
                            .font(FontId::proportional(12.0))
                            .color(style::ON_INK),
                    )
                    .fill(style::INK)
                    .corner_radius(0.0),
                );
                if live && ok.clicked() {
                    close = true;
                }
            },
        );

        if close {
            self.modal.close(ui.ctx().time());
        }
    }
}
