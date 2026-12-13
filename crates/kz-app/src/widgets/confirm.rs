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
    /// 标题 / 说明行 / 确认钮文案（T36：「转为 DIY 卡组」多行确认；删除卡组仍用 ask）。
    title: String,
    lines: Vec<String>,
    ok_label: String,
}

impl ConfirmDialog {
    /// 弹出询问（重复调用 = 替换消息，不重启动画——幂等）。
    pub fn ask(&mut self, now: f64, message: impl Into<String>) {
        self.ask_detail(now, "", message, Vec::new(), "确认");
    }

    /// 带标题与说明行的确认（多行内容用；空 title 退化为 [`Self::ask`] 版式）。
    pub fn ask_detail(
        &mut self,
        now: f64,
        title: impl Into<String>,
        message: impl Into<String>,
        lines: Vec<String>,
        ok_label: impl Into<String>,
    ) {
        self.title = title.into();
        self.message = message.into();
        self.lines = lines;
        self.ok_label = ok_label.into();
        if !self.open {
            self.overlay = Some(Overlay::open(None, now));
            self.open = true;
        }
    }

    /// 官方卡组 → DIY 确认（决策 #82；样机未画，2026-12-13 需求方确认版式）。
    pub fn ask_diy(&mut self, now: f64) {
        self.ask_detail(
            now,
            "转为 DIY 卡组",
            "",
            vec![
                "切换后将转为 DIY 卡组模式：".to_owned(),
                "· 候选卡放开所有国家".to_owned(),
                "· 现有卡牌全部保留、不校验".to_owned(),
                "· 不能切回官方模式".to_owned(),
            ],
            "确认切换",
        );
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
        // P1-4：panel 与两钮先对齐物理像素（deck_new 范式）——填充、描边、命中区同网格。
        let ppp = ui.ctx().pixels_per_point();
        let panel_h = PANEL_H
            + if self.title.is_empty() { 0.0 } else { 16.0 }
            + self.lines.len() as f32 * 20.0;
        let panel = pixel::snap_rect(
            Rect::from_center_size(
                Pos2::new(avail.center().x, avail.center().y + dy),
                Vec2::new(PANEL_W, panel_h),
            ),
            ppp,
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
                    // 多行版式（T36 DIY）：标题 + 左对齐说明行；空行/空标题自动省略。
                    let mut y = panel.top() + 26.0;
                    if !self.title.is_empty() {
                        p.text(
                            Pos2::new(panel.center().x, y),
                            Align2::CENTER_CENTER,
                            &self.title,
                            FontId::proportional(14.0),
                            style::INK,
                        );
                        y += 24.0;
                    }
                    if !self.message.is_empty() {
                        p.text(
                            Pos2::new(panel.center().x, y + 10.0),
                            Align2::CENTER_CENTER,
                            &self.message,
                            FontId::proportional(13.0),
                            style::INK,
                        );
                        y += 26.0;
                    }
                    for line in &self.lines {
                        p.text(
                            Pos2::new(panel.left() + 28.0, y),
                            Align2::LEFT_CENTER,
                            line,
                            FontId::proportional(12.0),
                            style::INK2,
                        );
                        y += 20.0;
                    }
                    // × 只给多行版（删除卡组旧版没有 ×，保持原样）。
                    if !self.title.is_empty() {
                        let x_rect = pixel::snap_rect(
                            Rect::from_min_size(
                                Pos2::new(panel.right() - 30.0, panel.top() + 8.0),
                                Vec2::splat(22.0),
                            ),
                            ppp,
                        );
                        let xr = ui.interact(x_rect, Id::unique("cf_close"), Sense::click());
                        xr.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭")
                        });
                        if xr.clicked() {
                            self.close(ui.ctx().time());
                        }
                        p.text(
                            x_rect.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            FontId::proportional(16.0),
                            style::MUTED,
                        );
                    }
                    let bw = 108.0;
                    let cancel = pixel::snap_rect(
                        Rect::from_min_size(
                            Pos2::new(panel.center().x - bw - 12.0, panel.bottom() - 44.0),
                            Vec2::new(bw, 28.0),
                        ),
                        ppp,
                    );
                    let ok = pixel::snap_rect(
                        Rect::from_min_size(
                            Pos2::new(panel.center().x + 12.0, panel.bottom() - 44.0),
                            Vec2::new(bw, 28.0),
                        ),
                        ppp,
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
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::Button,
                            true,
                            &self.ok_label,
                        )
                    });
                    if yes.clicked() {
                        confirm = true;
                        self.close(ui.ctx().time());
                    }
                    p.rect_filled(ok, 0.0, style::INK);
                    p.text(
                        ok.center(),
                        Align2::CENTER_CENTER,
                        &self.ok_label,
                        FontId::proportional(12.0),
                        style::ON_INK,
                    );
                });
            });
        confirm
    }
}
