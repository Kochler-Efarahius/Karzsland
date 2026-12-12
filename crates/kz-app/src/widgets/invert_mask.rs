//! 悬停反色蒙版（M-21，决策 #56③ 可复用组件）：悬停区域蒙版渐入 + 文字反色。
//!
//! 三实例（#56）：①第二屏中图 = 灰蒙版 +「跳转至 xx」（本文件 [`gray_overlay`]）；
//! ②页底按键 = 白色自上而下填充 + 文本反色；③分类词 = 悬停字号放大——
//! ②③属 T22-③ 页底实装，届时用 [`mask_progress`] 的同一条进度驱动。
//! 微档 120ms（style::MOTION_MICRO）；可打断（悬停移开反向走同一动画）。

use egui::{Align2, Color32, Context, Id, Rect, Ui};

/// 蒙版进度 0..1（悬停渐入 / 移开渐出；egui 内置时间动画，进行中自动保活重绘）。
/// `id` 必须跨帧稳定（动画状态按 id 存——调用方用 `ui.make_persistent_id`）。
pub fn mask_progress(ctx: &Context, id: Id, hovered: bool) -> f32 {
    let target = if hovered { 1.0 } else { 0.0 };
    ctx.animate_value_with_time(id, target, style::MOTION_MICRO.open_dur)
}

/// 实例①（第二屏中图）：灰蒙版渐入（白底截图变灰）+ 居中反色说明字（「跳转至 xx」）。
pub fn gray_overlay(ui: &Ui, rect: Rect, id: Id, hovered: bool, label: &str) {
    let v = mask_progress(ui.ctx(), id, hovered);
    if v <= 0.0 {
        return;
    }
    let p = ui.painter_at(rect);
    // 黑 α0.55 → 白底截图变灰（草图「反色蒙版变灰」）；蒙版本体不拦截输入（交互归调用方）。
    p.rect_filled(
        rect,
        0.0,
        Color32::from_black_alpha((v * 140.0).round() as u8),
    );
    let a = (v * 255.0).round() as u8;
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        crate::style::label_strong(),
        Color32::from_white_alpha(a),
    );
}

/// 实例②（页底按键）：白色**自上而下**填充（移开同向复原——草图按键无边框红注）。
/// 返回进度 0..1；文字反色由调用方按进度画两遍（白字淡出 + 黑字淡入，平滑无跳变）。
pub fn top_fill(p: &egui::Painter, rect: Rect, id: Id, hovered: bool) -> f32 {
    let v = mask_progress(p.ctx(), id, hovered);
    if v > 0.0 {
        let h = rect.height() * v;
        p.rect_filled(
            Rect::from_min_size(rect.left_top(), egui::vec2(rect.width(), h)),
            0.0,
            Color32::WHITE,
        );
    }
    v
}

/// 实例②配套：文字反色两遍画（进度中间态 = 白/黑双层 alpha 叠加，无硬切）。
pub fn inverted_text(
    p: &egui::Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    v: f32,
) {
    let fade_out = ((1.0 - v) * 255.0).round() as u8;
    let fade_in = (v * 255.0).round() as u8;
    if fade_out > 0 {
        p.text(
            pos,
            anchor,
            text,
            font.clone(),
            Color32::from_white_alpha(fade_out),
        );
    }
    if fade_in > 0 {
        p.text(pos, anchor, text, font, Color32::from_black_alpha(fade_in));
    }
}

use crate::style;
use egui::{FontId, Pos2};
