//! 浮层外壳（三个模态共用）：遮罩 + 中央面板的「打开 / 关闭 / 进度 / 遮罩点击 / 面板底描边」。
//!
//! 归属理由（B 轮体检）：`confirm.rs`、`pages::deck_new`、`pages::deck_join` 各自抄了一份
//! `overlay/open/active/close` + `progress` + `Overlay::mask` + `Area + snap_rect + 底/描边`
//! 的骨架（各约 25 行），正文以外逐字相同。新增浮层（M6 的粘贴导入等）只需实现内容闭包。
//!
//! 语义与旧实现一致：`active()` 含关闭动画期；`live()` 只在完全打开时为真（关闭动画中
//! 不收点击，避免同一动作连点两次）；面板四个角对齐物理像素。

use egui::{Painter, Rect, Vec2};

use crate::style;
use crate::widgets::overlay::Overlay;
use crate::widgets::pixel;

/// 浮层状态机：一个 [`Overlay`] + 「是否打开」。
#[derive(Default)]
pub struct Modal {
    overlay: Option<Overlay>,
    open: bool,
}

impl Modal {
    pub fn new() -> Self {
        Self::default()
    }

    /// 打开（幂等：已打开不重启动画，重复调用只换内容）。
    pub fn open(&mut self, now: f64) {
        if !self.open {
            self.overlay = Some(Overlay::open(None, now));
            self.open = true;
        }
    }

    /// 关闭（从当前进度原路缩回，M-06）。
    pub fn close(&mut self, now: f64) {
        if self.open {
            if let Some(o) = self.overlay.as_mut() {
                o.begin_close(now, style::MOTION_MID.open_dur, style::MOTION_MID.close_dur);
            }
            self.open = false;
        }
    }

    /// 浮层可见（含关闭动画中）——App 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.overlay.is_some()
    }

    /// 完全打开（关闭动画中为 false）：点击类交互据此门控。
    pub fn live(&self) -> bool {
        self.open
    }

    /// 本帧进度；`None` = 没打开。`done` = 关闭动画走完，调用方复位业务状态并 [`Self::finish`]。
    pub fn progress(&self, ctx: &egui::Context) -> Option<(f32, bool)> {
        let ov = self.overlay.as_ref()?;
        Some(ov.progress(ctx, style::MOTION_MID.open_dur, style::MOTION_MID.close_dur))
    }

    /// 收尾：关闭动画走完后清掉 Overlay（下次 open 重新播入场）。
    pub fn finish(&mut self) {
        self.overlay = None;
    }

    /// 只画遮罩，返回是否被点击（**每帧都要画**，含关闭动画期）。
    /// 关闭语义留给调用方：关闭动画中不该再认点击的浮层（如加入卡组）用这个。
    pub fn mask(&self, ui: &mut egui::Ui, t: f32) -> bool {
        Overlay::mask(ui, t)
    }

    /// 遮罩（点中 = 收起，走同一 close 链）；返回 true = 本帧点了遮罩。
    pub fn mask_clicked(&mut self, ui: &mut egui::Ui, t: f32) -> bool {
        if Overlay::mask(ui, t) {
            self.close(ui.ctx().time());
            true
        } else {
            false
        }
    }
}

/// 画面板：居中（+ 上移动效）→ 物理像素对齐 → 前景 Area → 底与 1px 描边，然后交给内容闭包。
/// `content(ui, panel, painter)`：panel = 对齐后的面板矩形（内容定位基准）。
/// 自由函数而非 `Modal` 方法：内容闭包通常要 `&mut self`（关闭 / 确认），方法会与 `&self` 冲突。
pub fn panel(
    ui: &mut egui::Ui,
    id: &str,
    size: Vec2,
    t: f32,
    content: impl FnOnce(&mut egui::Ui, Rect, &Painter),
) {
    let avail = ui.max_rect();
    let panel = pixel::snap_rect(
        Rect::from_center_size(
            // 减少动效（产品 106）：闸在 rise_offset 单点（位移直接到位，透明度照常）。
            egui::Pos2::new(
                avail.center().x,
                avail.center().y + Overlay::rise_offset(ui.ctx(), t),
            ),
            size,
        ),
        ui.ctx().pixels_per_point(),
    );
    let alpha = t.clamp(0.0, 1.0);
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(panel.left_top())
        .show(ui.ctx(), |ui| {
            ui.set_max_size(panel.size());
            ui.scope(|ui| {
                ui.set_opacity(alpha);
                let p = ui.painter().clone(); // Painter 可克隆——内容里 new_child 需 &mut ui
                p.rect_filled(panel, 0.0, style::BG);
                pixel::stroke_rect(
                    &p,
                    panel,
                    egui::Stroke::new(1.0, style::INK),
                    egui::StrokeKind::Inside,
                );
                content(ui, panel, &p);
            });
        });
}
