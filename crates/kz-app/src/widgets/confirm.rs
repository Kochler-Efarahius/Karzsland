//! 通用二次确认浮层（T29；动效 M-06 同款：遮罩淡入 + 中央小面板）。
//! 删除卡组 / 后续各处危险操作共用；确认结果 = [`ConfirmDialog::show`] 的返回值。

use super::pixel;
use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Vec2};

use crate::style;
use crate::widgets::overlay::Overlay;

/// 面板尺寸（小面板：一行消息 + 两钮）。
const PANEL_W: f32 = 360.0;
const PANEL_H: f32 = 150.0;

#[derive(Default)]
pub struct ConfirmDialog {
    pub open: bool,
    overlay: Option<Overlay>,
    pub message: String,
}

impl ConfirmDialog {
    /// 弹出询问（重复调用 = 替换消息，不重启动画——幂等）。
    pub fn ask(&mut self, now: f64, message: impl Into<String>) {
        self.message = message.into();
        if !self.open {
            self.overlay = Some(Overlay::open(None, now));
            self.open = true;
        }
    }

    pub fn close(&mut self, now: f64) {
        if self.open {
            if let Some(o) = self.overlay.as_mut() {
                o.begin_close(now, style::MOTION_MID.open_dur, style::MOTION_MID.close_dur);
            }
            self.open = false;
        }
    }

    /// 浮层可见（含关闭动画中）。
    pub fn active(&self) -> bool {
        self.overlay.is_some()
    }

    /// 返回 true = 用户点了确认（调用方执行动作后 close）。
    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(ov) = self.overlay.as_ref() else {
            return false;
        };
        let (t, done) = ov.progress(
            ui.ctx(),
            style::MOTION_MID.open_dur,
            style::MOTION_MID.close_dur,
        );
        if done {
            self.overlay = None;
            return false;
        }
        if Overlay::mask(ui, t) {
            self.close(ui.ctx().time());
            return false;
        }
        let avail = ui.max_rect();
        let dy = Overlay::rise_offset(t);
        let panel = Rect::from_center_size(
            Pos2::new(avail.center().x, avail.center().y + dy),
            Vec2::new(PANEL_W, PANEL_H),
        );
        let alpha = t.clamp(0.0, 1.0);
        let mut confirm = false;
        egui::Area::new(Id::unique("kz_confirm"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.left_top())
            .show(ui.ctx(), |ui| {
                ui.set_max_size(panel.size());
                ui.scope(|ui| {
                    ui.set_opacity(alpha);
                    let p = ui.painter().clone();
                    p.rect_filled(panel, 0.0, style::BG);
                    pixel::stroke_rect(
                        &p,
                        panel,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        Pos2::new(panel.center().x, panel.top() + 44.0),
                        Align2::CENTER_CENTER,
                        &self.message,
                        FontId::proportional(13.0),
                        style::INK,
                    );
                    let bw = 108.0;
                    let cancel = Rect::from_min_size(
                        Pos2::new(panel.center().x - bw - 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    );
                    let ok = Rect::from_min_size(
                        Pos2::new(panel.center().x + 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    );
                    // 两个钮是自绘的，无障碍树里没有名字——补标签（读屏 + kittest 按
                    // 名字找得到；坑 #36：纯 painter 文本不进树）。
                    let no = ui.interact(cancel, Id::unique("cf_no"), Sense::click());
                    no.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消")
                    });
                    if no.clicked() {
                        self.close(ui.ctx().time());
                    }
                    pixel::stroke_rect(
                        &p,
                        cancel,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        cancel.center(),
                        Align2::CENTER_CENTER,
                        "取消",
                        FontId::proportional(12.0),
                        style::INK,
                    );
                    let yes = ui.interact(ok, Id::unique("cf_yes"), Sense::click());
                    yes.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "确认")
                    });
                    if yes.clicked() {
                        confirm = true;
                        self.close(ui.ctx().time());
                    }
                    p.rect_filled(ok, 0.0, style::INK);
                    p.text(
                        ok.center(),
                        Align2::CENTER_CENTER,
                        "确认",
                        FontId::proportional(12.0),
                        style::ON_INK,
                    );
                });
            });
        confirm
    }
}
