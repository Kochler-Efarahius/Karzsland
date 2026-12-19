//! 开发期动效试验页（T90 步骤 4）：F9 开关，把动效规范的基础效果摆出来逐条对照时长与曲线。
//! 仅 debug 编译（release 里 `widgets::anim_lab` 不存在）。参数与规范对不上时：改实现或回写规范，两者必须一致。

use egui::{Id, Key};

use crate::{style, widgets::anim};

/// App::ui 每帧调用。返回当前是否显示（供调试打印）。
pub fn show(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    // 坑（T90 实测）：input 读取必须在 data_mut 之外——两者都拿 Context 的 RwLock，
    // 嵌套即死锁（epaint DEBUG PANIC: Failed to acquire RwLock write after 10s）。
    let f9 = ui.input(|i| i.key_pressed(Key::F9));
    let open = ctx.data_mut(|d| {
        if f9 {
            let cur: bool = *d.get_temp_mut_or_insert_with(Id::unique("anim_lab_open"), || false);
            d.insert_temp(Id::unique("anim_lab_open"), !cur);
        }
        *d.get_temp_mut_or_insert_with(Id::unique("anim_lab_open"), || false)
    });
    if !open {
        return;
    }

    // 静止零重绘的实测口：界面不动时此计数不增长（T90 步骤 5）。
    let frames = ctx.data_mut(|d| {
        let c = d.get_temp_mut_or_insert_with(Id::unique("anim_lab_frames"), || 0u64);
        *c += 1;
        *c
    });

    egui::Window::new("动效试验（F9 关闭）").show(&ctx, |ui| {
        ui.label(format!("累计帧（静止时不变）：{frames}"));
        ui.separator();

        // 1. 透明度 · 微档 120ms 线性（M-04 底色/描边过渡的底座）
        ui.heading("1 透明度 · 微 120ms 线性");
        let on1 = switch(ui, "lab_alpha_on");
        let t1 = anim::toggle(
            ui.ctx(),
            Id::unique("lab_alpha_t"),
            on1,
            style::MOTION_MICRO,
        );
        ui.monospace(format!("t = {t1:.3}"));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(220.0, 24.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 0.0, anim::fade(style::INK, t1));

        // 2. 小位移 · 中档 300/180 进 cubic_out 出 cubic_in（M-06 面板淡入上移）
        ui.heading("2 小位移 · 中 300/180ms");
        let on2 = switch(ui, "lab_rise_on");
        let t2 = anim::toggle(ui.ctx(), Id::unique("lab_rise_t"), on2, style::MOTION_MID);
        let y2 = anim::rise(ui.ctx(), Id::unique("lab_rise_t"), on2, style::MOTION_MID);
        ui.monospace(format!("t = {t2:.3}  y 偏移 = {y2:.1}px"));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(220.0, 32.0), egui::Sense::hover());
        let bar = egui::Rect::from_min_size(
            rect.min + egui::vec2(0.0, y2),
            egui::vec2(rect.width(), 16.0),
        );
        ui.painter()
            .rect_filled(bar, 0.0, anim::fade(style::INK, t2));

        // 3. 矩形插值 · 焦点档 320/200（M-07 放大浮层从瓦片长大的底座）
        ui.heading("3 矩形插值 · 焦点 320/200ms");
        let on3 = switch(ui, "lab_rect_on");
        let t3 = anim::toggle(ui.ctx(), Id::unique("lab_rect_t"), on3, style::MOTION_FOCUS);
        ui.monospace(format!("t = {t3:.3}"));
        let (area, _) = ui.allocate_exact_size(egui::vec2(220.0, 64.0), egui::Sense::hover());
        let small = egui::Rect::from_center_size(area.left_center(), egui::vec2(24.0, 32.0));
        let big = egui::Rect::from_center_size(area.center(), egui::vec2(72.0, 56.0));
        ui.painter().rect_filled(
            anim::lerp_rect(small, big, t3),
            0.0,
            anim::fade(style::INK, t3.max(0.15)),
        );

        ui.separator();
        ui.label("对照：docs/design/motion-spec.md §2（进 cubic_out / 出 cubic_in / 微线性）");
    });
}

/// 演示开关（点击切换，状态存 temp data）。
fn switch(ui: &mut egui::Ui, key: &str) -> bool {
    let id = Id::unique(key);
    let ctx = ui.ctx().clone();
    let mut on = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || false));
    if ui.button(if on { "关" } else { "开" }).clicked() {
        on = !on;
        ctx.data_mut(|d| d.insert_temp(id, on));
    }
    on
}
