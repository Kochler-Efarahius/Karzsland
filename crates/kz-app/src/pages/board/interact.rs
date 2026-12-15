//! 画布交互（T55 步骤 1、3）：帧序 = 帧首读输入 → 事件边沿（按下/松手）→ 持续态
//! （拖动 / 平移）→ 绘制（T53 探针验证过的顺序）。选择工具 = 点选（逆变换命中）、
//! 框选（中心在矩形内）、拖动移动（屏幕 delta / zoom = 画布 delta，多选整体位移）、
//! Delete 删选中。快捷键 Ctrl+Z / Ctrl+Y / Delete（坑 #61：consume_key 即消费点，
//! 测试必须验到真实效果）。

use egui::{Context, Event, Modifiers, PointerButton, Pos2, Rect, Vec2};

use super::canvas::{hit_object, obj_geometry, translate_object};
use super::BoardPage;
use super::WHEEL_FACTOR;

/// 交互态（帧间延续的部分）。
#[derive(Default)]
pub(crate) struct Interaction {
    /// 框选（画布坐标：锚点，当前点）。
    pub(crate) marquee: Option<(Pos2, Pos2)>,
    /// 按住的基准对象下标（拖动中才有值）。
    pub(crate) drag: Option<usize>,
    /// 本段拖动的移动集（按下时的选中集快照）。
    pub(crate) drag_ids: Vec<usize>,
    /// 本段拖动是否已压过撤销快照——首次真实移动压一次，整段拖动 = 一条撤销。
    pub(crate) drag_pushed: bool,
}

impl BoardPage {
    /// 删除选中（Delete 键；删除前压快照——Ctrl+Z 找得回）。
    pub(crate) fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.hist.push(self.data.objects.clone());
        // 从大到小删，防前删移走后面的下标。
        let mut sel = std::mem::take(&mut self.selected);
        sel.sort_unstable();
        sel.reverse();
        for i in sel {
            if i < self.data.objects.len() {
                self.data.objects.remove(i);
            }
        }
        self.selected = Vec::new();
        self.dirty = true;
    }

    /// 撤销一步（Ctrl+Z）：弹快照回填；下标身份随旧表失效 → 清空选中。
    pub(crate) fn run_undo(&mut self) {
        let mut objects = std::mem::take(&mut self.data.objects);
        if self.hist.undo(&mut objects) {
            self.data.objects = objects;
            self.selected = Vec::new();
            self.dirty = true;
        } else {
            self.data.objects = objects;
        }
    }

    /// 重做一步（Ctrl+Y）。
    pub(crate) fn run_redo(&mut self) {
        let mut objects = std::mem::take(&mut self.data.objects);
        if self.hist.redo(&mut objects) {
            self.data.objects = objects;
            self.selected = Vec::new();
            self.dirty = true;
        } else {
            self.data.objects = objects;
        }
    }

    /// 快捷键：Ctrl+Z / Ctrl+Y / Delete。文本输入聚焦时不抢（编辑器同守卫）。
    pub(crate) fn handle_keys(&mut self, ctx: &Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, egui::Key::Z)) {
            self.run_undo();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, egui::Key::Y)) {
            self.run_redo();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Delete)) {
            self.delete_selected();
        }
    }

    /// 每帧交互步（帧序：输入 → 边沿 → 持续态 → 松手结算；`over_widget` = 指针
    /// 悬在画布上的小件钮上，对象命中让位给钮）。
    pub(crate) fn step(&mut self, ctx: &Context, canvas: Rect, over_widget: bool) {
        let events: Vec<Event> = ctx.input(|i| i.events.clone());
        let (ptr, delta, prim_pressed, prim_down, any_rel, mid_down, space_down) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.delta(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.any_released(),
                i.pointer.button_down(PointerButton::Middle),
                // 持续按住用 key_down（key_pressed 是按下边沿——探针实测，坑 #42 同族）。
                i.key_down(egui::Key::Space),
            )
        });
        let inside = ptr.is_some_and(|p| canvas.contains(p)) && !over_widget;

        // ── 滚轮缩放：读原始 MouseWheel（不走 smooth_scroll_delta——聚合值带平滑
        //    不可控），每事件固定倍率、绕指针锚点、钳制 20%–400%（产品 65；
        //    直接操作零缓动——动效规范 §4）。
        if inside {
            for ev in &events {
                if let Event::MouseWheel { delta, .. } = ev {
                    let f = if delta.y > 0.0 {
                        WHEEL_FACTOR
                    } else if delta.y < 0.0 {
                        1.0 / WHEEL_FACTOR
                    } else {
                        1.0
                    };
                    if let Some(p) = ptr {
                        self.view.zoom_at(p, f);
                    }
                }
            }
        }

        // ── 平移：中键拖动 或 空格按住 + 左键拖动（1:1 跟手）。
        if inside && (mid_down || (space_down && prim_down)) {
            self.view.pan += delta;
        }

        let p_canvas = ptr.map(|p| self.view.to_canvas(p));
        let selecting = inside && !mid_down && !space_down;
        // T56 工具分派骨架：只有选择工具走点选 / 框选 / 拖动；其余工具的画布行为
        // 在 T57（卡牌 / 便签 / 链接）、T58（画笔 / 橡皮 / 文字 / 直线 / 图形）接，
        // 选中后画布按下暂无对象行为（平移 / 缩放不受影响）。
        let select_tool = self.tool == super::tools::Tool::Select;

        // ── 边沿：按下（点选 / 起框）。
        if prim_pressed && selecting && select_tool {
            if let Some(pc) = p_canvas {
                match hit_object(&self.data.objects, pc, self.view.zoom) {
                    Some(idx) => {
                        // 已在多选里 → 保持多选整体拖；否则单选。
                        if !self.selected.contains(&idx) {
                            self.selected = vec![idx];
                        }
                        self.inter.drag = Some(idx);
                        self.inter.drag_ids = self.selected.clone();
                        self.inter.drag_pushed = false;
                    }
                    None => {
                        self.selected = Vec::new();
                        self.inter.marquee = Some((pc, pc));
                    }
                }
            }
        }

        // ── 持续态：拖动移动选中集 / 框选延伸。
        if select_tool && self.inter.drag.is_some() && prim_down && delta != Vec2::ZERO {
            // 首次真实移动才压撤销快照（纯点击不留无意义的一条）。
            if !self.inter.drag_pushed {
                self.hist.push(self.data.objects.clone());
                self.inter.drag_pushed = true;
            }
            let d = delta / self.view.zoom;
            let ids = &self.inter.drag_ids;
            for (i, obj) in self.data.objects.iter_mut().enumerate() {
                if ids.contains(&i) {
                    translate_object(obj, d);
                }
            }
            self.dirty = true;
        }
        if select_tool && prim_down && !any_rel {
            if let (Some(m), Some(pc)) = (self.inter.marquee.as_mut(), p_canvas) {
                m.1 = pc;
            }
        }

        // ── 边沿：松手（框选结算 / 拖动收尾）。松手在画布外也要结算（拖出画布松开）。
        if any_rel {
            if let Some((a, b)) = self.inter.marquee.take() {
                if selecting {
                    let r = Rect::from_two_pos(a, b);
                    self.selected = self
                        .data
                        .objects
                        .iter()
                        .enumerate()
                        .filter(|(_, obj)| obj_geometry(obj).is_some_and(|g| r.contains(g.center)))
                        .map(|(i, _)| i)
                        .collect();
                }
            }
            self.inter.drag = None;
            self.inter.drag_ids = Vec::new();
            self.inter.drag_pushed = false;
        }
    }
}
