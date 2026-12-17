//! 通用遮罩浮层外壳（T21，动效规范 M-06 / M-07）：后续各页弹窗直接复用。
//!
//! - `Overlay::open(from, now)`：`from = Some(起点 rect)` → M-07 焦点动效（从网格瓦片
//!   长大到目标位，320/200 焦点档）；`from = None` → M-06 通用浮层（中心淡入 + 上移
//!   8px，300/180 中档）。时长一律由调用方传 style tokens，本模块不写死。
//! - 关闭 = `close(now, t_now)` 从**当前可见进度**原路缩回（可打断：开到一半关也算数）。
//! - 进度 = 纯时间函数 `progress_at`（可测试）；帧封装 `progress` 负责未到位时重绘。

use egui::{emath::easing, Context, Rect, Sense, Vec2};

use super::anim;
use crate::style;

/// 浮层动效状态。`from: None` = M-06 通用浮层；`Some(rect)` = M-07 从 rect 长大。
pub struct Overlay {
    pub opened_at: f64,
    /// Some((关闭起点时刻, 关闭起点进度))——从当时画面原路缩回。
    pub closing: Option<(f64, f32)>,
    pub from: Option<Rect>,
}

impl Overlay {
    pub fn open(from: Option<Rect>, now: f64) -> Self {
        Self {
            opened_at: now,
            closing: None,
            from,
        }
    }

    /// 开始关闭（从当前进度原路缩回）。重复调用幂等。`t_now` = 此刻的可见进度——
    /// 调用方一般走 [`Self::begin_close`]，自己算；传时长常量进来面板会先掉到那个数再淡出。
    pub fn close(&mut self, now: f64, t_now: f32) {
        if self.closing.is_none() {
            self.closing = Some((now, t_now));
        }
    }

    /// 开始关闭：从**当前**进度原路缩回（M-06「关闭反向、更快」）。关闭入口统一走这里。
    pub fn begin_close(&mut self, now: f64, in_dur: f32, out_dur: f32) {
        let (t, _) = self.progress_at(now, in_dur, out_dur);
        self.close(now, t);
    }

    /// 纯时间函数：当前可见进度 0→1；`done` = 关闭动画已走完（调用方可移除浮层）。
    pub fn progress_at(&self, now: f64, in_dur: f32, out_dur: f32) -> (f32, bool) {
        if let Some((t0, t_close)) = self.closing {
            let k = (((now - t0) as f32) / out_dur).clamp(0.0, 1.0);
            // 原路缩回：起点进度 × (1 − cubic_in(k))
            let t = t_close * (1.0 - easing::cubic_in(k));
            return (t, k >= 1.0);
        }
        let t = (((now - self.opened_at) as f32) / in_dur).clamp(0.0, 1.0);
        (easing::cubic_out(t), false)
    }

    /// 帧封装：动画进行中自动 `request_repaint`，结束回静止零重绘。
    pub fn progress(&self, ctx: &Context, in_dur: f32, out_dur: f32) -> (f32, bool) {
        let (t, done) = self.progress_at(ctx.time(), in_dur, out_dur);
        if t < 1.0 && !done {
            ctx.request_repaint();
        }
        (t, done)
    }

    /// M-06 面板上移量（t=0 时 8px 就位为 0）；M-07 兜底同用。M-06 全浮层（modal /
    /// diy 预览 / 放大兜底）共用此单点闸：减少动效开启时位移直接归零到位
    /// （产品 106——透明度由调用方的 `t` 照常过渡）。
    pub fn rise_offset(ctx: &Context, t: f32) -> f32 {
        if anim::reduce_motion(ctx) {
            return 0.0; // 减少动效（产品 106）：位移直接到位
        }
        (1.0 - t) * style::SHIFT_MAX
    }

    /// 整页遮罩：黑 α = 0.55 × t，覆盖 ui 全域（调用方须在**顶层 ui** 上画——panels 之后的
    /// `available_size` 是剩余零区，遮罩会不可见/不可点，实测踩过）；点击遮罩 → true。
    pub fn mask(ui: &mut egui::Ui, t: f32) -> bool {
        let rect = ui.max_rect();
        let resp = ui.allocate_rect(rect, Sense::click());
        let a = (255.0 * 0.55 * t.clamp(0.0, 1.0)) as u8;
        ui.painter_at(rect)
            .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(a));
        resp.clicked()
    }
}

/// 居中目标位（大卡带白边）：按可用区推导（留上下 160 / 左右 240 遮罩余量），不写死尺寸；
/// 返回**含白边**的总矩形（图内容 = 本矩形 shrink(border)）。
pub fn centered_target(avail: Rect, ratio: f32, border: f32) -> Rect {
    let avail_w = (avail.width() - 240.0).max(160.0);
    let avail_h = (avail.height() - 160.0).max(200.0);
    let img_h = (avail_h - 2.0 * border)
        .min((avail_w - 2.0 * border) / ratio)
        .max(120.0);
    let img_w = img_h / ratio; // ratio = 高 ÷ 宽（IMG_RATIO 口径）
    Rect::from_center_size(
        avail.center(),
        Vec2::new(img_w + 2.0 * border, img_h + 2.0 * border),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_progress_open_close_interrupt() {
        let o = Overlay::open(None, 0.0);
        // 打开完成后进度 = 1，非 done。
        let (t, done) = o.progress_at(10.0, 0.32, 0.20);
        assert!((t - 1.0).abs() < 1e-6 && !done, "满时长打开 → t=1 未 done");
        // 关闭半程：t 应落在起点 1.0 与 0.0 之间，且未 done。
        let closing = Overlay {
            closing: Some((10.0, 1.0)),
            ..o
        };
        let (t_half, done_half) = closing.progress_at(10.1, 0.32, 0.20);
        assert!(
            (0.0..1.0).contains(&t_half) && !done_half,
            "关闭半程 t∈(0,1)"
        );
        // 关闭走完：t = 0 且 done（浮层可移除）。
        let (t_end, done_end) = closing.progress_at(10.3, 0.32, 0.20);
        assert!(t_end.abs() < 1e-6 && done_end, "关闭结束 t=0 done");
        // 可打断：开到一半（进度未满）即关闭 → 从当前进度原路缩回，走完 done。
        let mut mid = Overlay::open(None, 0.0);
        mid.close(0.16, 0.5); // 开到一半打断
        let (t_mid, done_mid) = mid.progress_at(0.24, 0.32, 0.20);
        assert!(
            (0.0..0.5).contains(&t_mid) && !done_mid,
            "打断后 t 从 0.5 向 0 回落"
        );
        let (t_done, done_done) = mid.progress_at(0.4, 0.32, 0.20);
        assert!(t_done.abs() < 1e-6 && done_done, "打断关闭走完 done");
        assert!(closing.closing.is_some() && mid.closing.is_some());
    }

    #[test]
    fn centered_target_keeps_ratio_and_fits() {
        let avail = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(1440.0, 900.0));
        let ratio = 585.0 / 416.0;
        let t = centered_target(avail, ratio, 10.0);
        let inner = t.width() - 20.0;
        assert!(
            ((inner * ratio) - (t.height() - 20.0)).abs() < 1.0,
            "目标位保持卡图比例"
        );
        assert!(t.width() <= 1440.0 && t.height() <= 900.0, "不超可用区");
    }
}
