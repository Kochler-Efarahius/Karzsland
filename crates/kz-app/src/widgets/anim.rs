//! 动效公共件（T90）：全程序动效统一入口。时长、缓动、位移一律取 `style` tokens，禁止写死。
//!
//! 底层 = egui `animate_value_with_time`：值未到位时内部自动 `request_repaint`，
//! 到位自动停——静止零重绘由 egui 原生保证（动画管理器源码核对见动效规范 §2 回填）。
//!
//! T90 只落基建：多数入口要 T15 起（M-01–M-07）才接入正式页面，先豁免 dead_code。
#![allow(dead_code)]

use egui::{Color32, Context, Id, Rect};

use crate::style::{self, Motion};

// ── 减少动效旗标（T82 / 产品 106 / 决策 #45）──
// 存 egui ctx data（App 每帧写、动效件读）：作用域随 Context，多 Context 测试互不串扰。
// 闸点纪律：`toggle` 是透明度与位移共用的进度底座，**不能在此整体冻结**——
// 规范 #106 要求「位移/放大直接到位、只留透明度过渡」。因此：
// - 位移类在本模块的单点入口 [`rise`] 直接归零到位（本闸）；
// - 放大/位移进度在调用点自算 `t` 的已逐点接 [`reduce_motion`]（T82c 清账）：
//   M-06 面板 `overlay::rise_offset`（modal / diy 预览 / M-07 兜底共用）、
//   M-07 放大 `lerp_rect`（cards）、M-12 面板滑出（decks）、M-17 画布缩放
//   （diy/canvas）、M-16 描线进度（analysis）、顶栏高度（top_bar）、M-03 toast 上移。
//   透明度/颜色类（悬停渐变、蒙层、内容淡入）不落闸——#106 只杀位移/放大。
const REDUCE_MOTION_ID: &str = "kz_reduce_motion";

/// 写入减少动效旗标（App 从设置键 REDUCE_MOTION 读得后每帧喂入）。
pub fn set_reduce_motion(ctx: &Context, on: bool) {
    let id = Id::unique(REDUCE_MOTION_ID);
    ctx.data_mut(|d| d.insert_temp(id, on));
}

/// 本帧是否减少动效（缺省 false = 动效照常）。
pub fn reduce_motion(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(Id::unique(REDUCE_MOTION_ID))
            .unwrap_or(false)
    })
}

/// 0–1 开关进度（透明度/位移的通用底座）：`on=true` 从 0 → 1，`false` 回 0，
/// 时长与曲线按 `motion` 的进/出档自动选。`id` 必须按效果稳定（列表项拼索引）。
pub fn toggle(ctx: &Context, id: Id, on: bool, motion: Motion) -> f32 {
    let (dur, ease) = if on {
        (motion.open_dur, motion.open_ease)
    } else {
        (motion.close_dur, motion.close_ease)
    };
    let target = if on { 1.0 } else { 0.0 };
    ease(ctx.animate_value_with_time(id, target, dur))
}

/// 小位移过渡：`on` 后元素从下方 `SHIFT_MAX`（8px）升到位；返回 y 偏移，0 = 就位（M-06 面板/内容淡入上移）。
/// 减少动效开启时直接归零到位（透明度由调用方的 `toggle` 继续照常过渡，#106）。
pub fn rise(ctx: &Context, id: Id, on: bool, motion: Motion) -> f32 {
    if reduce_motion(ctx) {
        return 0.0;
    }
    (1.0 - toggle(ctx, id, on, motion)) * style::SHIFT_MAX
}

/// 矩形插值：`from → to` 按 0–1 进度插值（放大浮层从瓦片位置长大用，T21；进度取 `toggle`）。
pub fn lerp_rect(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_min_size(
        from.min + (to.min - from.min) * t,
        from.size() + (to.size() - from.size()) * t,
    )
}

/// 黑白灰场景的透明度混合：把颜色 alpha 乘 `t`（0–1），不做彩色渐变（规范 §1）。
pub fn fade(color: Color32, t: f32) -> Color32 {
    let a = (t.clamp(0.0, 1.0) * color.a() as f32).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 减少动效闸（产品 106）：旗标开 → [`rise`] 位移直接归零到位；
    /// 旗标关（缺省）→ on 首帧照常出满幅位移（`SHIFT_MAX`），透明度底座不受影响。
    #[test]
    fn rise_gate_zeroes_displacement_when_reduce_motion() {
        let ctx = Context::default();
        let id = Id::unique("t_rise_gate");
        // 缺省关旗标。
        assert!(!reduce_motion(&ctx));
        // 基线：先按 off 态落一次动画值（新 id 首帧直达目标值——坑 #19 同源口径），
        // 下一拍转 on 时才有「从 0 升起」的位移可测。
        assert_eq!(toggle(&ctx, id, false, style::MOTION_MID), 0.0);
        // 旗标关：on 首帧 = 位移满幅（从下方 8px 升起）。
        let dy = rise(&ctx, id, true, style::MOTION_MID);
        assert!(
            (dy - style::SHIFT_MAX).abs() < 1e-4,
            "旗标关首帧位移应为满幅 {}，实得 {dy}",
            style::SHIFT_MAX
        );
        // 旗标开：位移直接归零（透明度进度由调用方 toggle 照常过渡，闸不冻结它）。
        set_reduce_motion(&ctx, true);
        assert!(reduce_motion(&ctx));
        assert_eq!(rise(&ctx, id, true, style::MOTION_MID), 0.0);
    }

    /// 旗标读写闭环：缺省 false（动效照常），set 后同一 Context 即时可读。
    #[test]
    fn reduce_motion_flag_defaults_off_and_roundtrips() {
        let ctx = Context::default();
        assert!(!reduce_motion(&ctx));
        set_reduce_motion(&ctx, true);
        assert!(reduce_motion(&ctx));
        set_reduce_motion(&ctx, false);
        assert!(!reduce_motion(&ctx));
    }
}
