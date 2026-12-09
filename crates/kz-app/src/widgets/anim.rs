//! 动效公共件（T90）：全程序动效统一入口。时长、缓动、位移一律取 `style` tokens，禁止写死。
//!
//! 底层 = egui `animate_value_with_time`：值未到位时内部自动 `request_repaint`，
//! 到位自动停——静止零重绘由 egui 原生保证（动画管理器源码核对见动效规范 §2 回填）。
//!
//! T90 只落基建：多数入口要 T15 起（M-01–M-07）才接入正式页面，先豁免 dead_code。
#![allow(dead_code)]

use egui::{Color32, Context, Id, Rect};

use crate::style::{self, Motion};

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
pub fn rise(ctx: &Context, id: Id, on: bool, motion: Motion) -> f32 {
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
