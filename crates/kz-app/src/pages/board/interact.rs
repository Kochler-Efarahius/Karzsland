//! 画布交互（T55 步骤 1、3）：帧序 = 帧首读输入 → 事件边沿（按下/松手）→ 持续态
//! （拖动 / 平移）→ 绘制（T53 探针验证过的顺序）。选择工具 = 点选（逆变换命中）、
//! 框选（相交即选中，R1-③ 旧版 Fabric `selectionFullyContained=false` 同口径）、
//! 拖动移动（屏幕 delta / zoom = 画布 delta，多选整体位移）、Delete 删选中。
//! 快捷键 Ctrl+Z / Ctrl+Y / Delete（坑 #61：consume_key 即消费点，测试必须验到
//! 真实效果）。

use egui::{Context, Event, Modifiers, PointerButton, Pos2, Rect, Vec2};

use kz_core::board::{DrawObj, LineObj, Pt, ShapeObj, TextObj};
use kz_core::{BoardObject, ShapeKind};

use super::canvas::{
    eraser_hits, hit_note, hit_object, obj_geometry, resized_pos_size, rotate_handle_screen,
    translate_object, CORNER_HANDLE_HIT, CORNER_SIGNS, ROTATE_HANDLE_HIT,
};
use super::tools::Tool;
use super::BoardPage;
use super::WHEEL_FACTOR;

/// 画笔采样最小间距（画布 px）：按移动距离堆点，不是每帧一个（任务口径；旧版
/// Fabric 逐事件采点等价于小间距）。经验值 = 缩放下平滑且点数可控。
const PEN_MIN_DIST: f32 = 3.0;
/// 直线误触阈值（画布 px，旧版 `finishShape`：拖出距离 < 8 视为误触丢弃）。
const LINE_MIN_LEN: f32 = 8.0;
/// 图形误触阈值（画布 px，旧版：矩形 / 三角形宽或高 < 8、圆半径 < 4 丢弃）。
const SHAPE_MIN_SIDE: f32 = 8.0;
const SHAPE_MIN_RADIUS: f32 = 4.0;
/// 角柄缩放的最小边（画布 px；旧版 Fabric 无下限，这里防脏数据）。
const RESIZE_MIN: f32 = 20.0;

/// 交互态（帧间延续的部分）。pub = 测试直驱口径（T95 起页面状态 pub 惯例），
/// 内部帧间字段收 pub(crate)。
#[derive(Default)]
pub struct Interaction {
    /// 框选（画布坐标：锚点，当前点）。
    pub(crate) marquee: Option<(Pos2, Pos2)>,
    /// 按住的基准对象下标（拖动中才有值）。
    pub(crate) drag: Option<usize>,
    /// 本段拖动的移动集（按下时的选中集快照）。
    pub(crate) drag_ids: Vec<usize>,
    /// 本段拖动是否已压过撤销快照——首次真实移动压一次，整段拖动 = 一条撤销。
    pub(crate) drag_pushed: bool,
    /// 画笔进行中的笔画（松手 ≥2 点成 DrawObj 入栈；预览 = 本字段直接画）。
    pub(crate) pen: Option<DrawObj>,
    /// 直线拖出中（画布坐标：起点，当前点；预览同）。
    pub(crate) line: Option<(Pos2, Pos2)>,
    /// 图形拖出中（种类，起点，当前点；预览同）。
    pub(crate) shape: Option<(ShapeKind, Pos2, Pos2)>,
    /// 本段橡皮拖动是否已压过撤销快照（一次拖动合并为一条撤销）。
    pub(crate) erase_pushed: bool,
    /// 文字就地编辑：正在编辑的对象下标（对象在创建时已入板，编辑实时改其内容）。
    pub text_edit: Option<usize>,
    /// 文字编辑浮层是否已请求过焦点（只请求一次，之后交给 egui 焦点机制）。
    pub(crate) text_focus_set: bool,
    /// 旋转中（选中卡牌的旋转柄拖动；下标）。旋转 = 度、绕对象中心（T53 探针口径）。
    pub(crate) rotating: Option<usize>,
    /// 本段旋转是否已压过撤销快照。
    pub(crate) rot_pushed: bool,
    /// 角柄缩放中（对象下标，拖动角 0..3 = TL/TR/BR/BL）。可缩放类 = 便签 / 卡牌
    /// （旧版 Fabric 角柄；Draw/Text/Line/Shape 不加）。
    pub(crate) resizing: Option<(usize, usize)>,
    /// 缩放锚点（按下时刻的对角画布坐标，整段固定）。
    pub(crate) resize_anchor: Pos2,
    /// 缩放锚角符号（canvas 坐标系，[`canvas::CORNER_SIGNS`] 口径）。
    pub(crate) resize_signs: (f32, f32),
    /// 缩放基准旋转角（按下时刻；缩放不改旋转）。
    pub(crate) resize_rot: f32,
    /// 本段缩放是否已压过撤销快照。
    pub(crate) resize_pushed: bool,
}

impl BoardPage {
    /// 删除选中（Delete 键；删除前压快照——Ctrl+Z 找得回）。**便签删除级联删链接**
    /// （旧版 pruneLinks：object:removed 后挂着该便签的 link 一并移除；删除与级联
    /// 同一条撤销快照——一撤全回）。
    pub(crate) fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.hist.push(self.data.objects.clone());
        // 从大到小删，防前删移走后面的下标。
        let mut sel = std::mem::take(&mut self.selected);
        sel.sort_unstable();
        sel.reverse();
        let mut removed_notes: Vec<String> = Vec::new();
        for i in sel {
            if i < self.data.objects.len() {
                if let Some(kz_core::BoardObject::Note(n)) = self.data.objects.get(i) {
                    removed_notes.push(n.note_id.clone());
                }
                self.data.objects.remove(i);
            }
        }
        if !removed_notes.is_empty() {
            self.data.objects.retain(|obj| match obj {
                kz_core::BoardObject::Link(l) => {
                    !removed_notes.contains(&l.from_note) && !removed_notes.contains(&l.to_note)
                }
                _ => true,
            });
        }
        self.selected = Vec::new();
        self.touch();
    }

    /// 撤销一步（Ctrl+Z）：弹快照回填；下标身份随旧表失效 → 清空选中与文字编辑。
    pub(crate) fn run_undo(&mut self) {
        let mut objects = std::mem::take(&mut self.data.objects);
        if self.hist.undo(&mut objects) {
            self.data.objects = objects;
            self.selected = Vec::new();
            self.inter.text_edit = None;
            self.touch();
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
            self.inter.text_edit = None;
            self.touch();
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
        // 工具分派（T58）：选择工具走点选 / 框选 / 拖动；画笔 / 文字 / 直线 / 图形 /
        // 橡皮按下起各自的状态机（T57 卡牌 / 便签 / 链接、T59 图片后续接）。
        let select_tool = self.tool == Tool::Select;

        // ── 双击卡牌 = 跳卡牌库并选中（旧版 mouse:dblclick kind==="card" → 卡牌库；
        //    egui 0.38 的双击判定在第二次**释放**帧（button_double_clicked 扫的是
        //    Released 事件），所以独立于按下沿处理）。app.rs 接走跳转带选中。
        if select_tool
            && selecting
            && ctx.input(|i| i.pointer.button_double_clicked(PointerButton::Primary))
        {
            if let Some(pc) = p_canvas {
                if let Some(idx) = hit_object(&self.data.objects, pc, self.view.zoom) {
                    if let kz_core::BoardObject::Card(c) = &self.data.objects[idx] {
                        self.requested_card_view = Some(c.card_id.clone());
                    }
                }
            }
        }

        // ── 边沿：按下。
        if prim_pressed && selecting {
            if let Some(pc) = p_canvas {
                match self.tool {
                    Tool::Select => {
                        // 旋转柄 / 角柄（选中对象上的柄）优先于对象命中（柄悬在对象外）。
                        if !(self.press_rotate_handle(pc) || self.press_corner_handle(pc)) {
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
                    // 画笔：按下起笔（色 = 当前着色，宽 4 = 旧版 PencilBrush 固定值）。
                    Tool::Pen => {
                        self.inter.pen = Some(DrawObj {
                            points: vec![Pt { x: pc.x, y: pc.y }],
                            ..DrawObj::default()
                        });
                    }
                    // 文字：点画布就地创建 + 进入编辑（旧版 createText：对象立即入板、
                    // 占位文案「双击编辑文字」、工具切回选择）。
                    Tool::Text => self.begin_text(pc),
                    // 橡皮：按下即擦（半径取面板值；一次拖动 = 一条撤销）。
                    Tool::Eraser => {
                        self.inter.erase_pushed = false;
                        self.erase_at(pc);
                    }
                    // 直线：按下记起点。
                    Tool::Line => self.inter.line = Some((pc, pc)),
                    // 图形：按下记起点（种类 = 图形面板当前选中）。
                    Tool::Shape => self.inter.shape = Some((self.shape_kind, pc, pc)),
                    // 链接（产品 68 / 旧版 pickLinkNote）：依次点两便签成链；起点 =
                    // 光晕提示 + toast 引导，同便签 = 警告不重置，终点 = 建链。
                    Tool::Link => {
                        if let Some((_, note_id)) = hit_note(&self.data.objects, pc) {
                            self.link_press(note_id);
                        }
                    }
                    Tool::ImportCard | Tool::Image => {}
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
            self.touch();
        }
        if select_tool && prim_down && !any_rel {
            if let (Some(m), Some(pc)) = (self.inter.marquee.as_mut(), p_canvas) {
                m.1 = pc;
            }
        }

        // ── 持续态（T57 选中柄）：旋转柄拖动 = 角度 = 指针方位 + 90°（旧版 Fabric
        //    mtr 口径，绕对象中心）；角柄拖动 = 对角锚定缩放。值真变了才压撤销快照
        //    并应用（整段 = 一条撤销，同拖动口径）。
        if select_tool && prim_down {
            if let (Some(idx), Some(pc)) = (self.inter.rotating, p_canvas) {
                let deg = self
                    .data
                    .objects
                    .get(idx)
                    .and_then(obj_geometry)
                    .map(|g| (pc - g.center).y.atan2((pc - g.center).x).to_degrees() + 90.0);
                let cur = match self.data.objects.get(idx) {
                    Some(BoardObject::Card(c)) => Some(c.rotation),
                    _ => None,
                };
                if let (Some(deg), Some(cur)) = (deg, cur) {
                    if (deg - cur).abs() > 0.05 {
                        if !self.inter.rot_pushed {
                            self.hist.push(self.data.objects.clone());
                            self.inter.rot_pushed = true;
                        }
                        if let Some(BoardObject::Card(c)) = self.data.objects.get_mut(idx) {
                            c.rotation = deg;
                            self.touch();
                        }
                    }
                }
            }
            if let Some((idx, _)) = self.inter.resizing {
                if let Some(pc) = p_canvas {
                    let (pos, size) = resized_pos_size(
                        self.inter.resize_anchor,
                        self.inter.resize_signs,
                        self.inter.resize_rot,
                        pc,
                        RESIZE_MIN,
                    );
                    let changed = match self.data.objects.get(idx) {
                        Some(BoardObject::Note(n)) => {
                            (n.pos.x - pos.x).abs() > 0.05
                                || (n.pos.y - pos.y).abs() > 0.05
                                || (n.size.w - size.w).abs() > 0.05
                                || (n.size.h - size.h).abs() > 0.05
                        }
                        Some(BoardObject::Card(c)) => {
                            (c.pos.x - pos.x).abs() > 0.05
                                || (c.pos.y - pos.y).abs() > 0.05
                                || (c.size.w - size.w).abs() > 0.05
                                || (c.size.h - size.h).abs() > 0.05
                        }
                        Some(BoardObject::Image(i)) => {
                            (i.pos.x - pos.x).abs() > 0.05
                                || (i.pos.y - pos.y).abs() > 0.05
                                || (i.size.w - size.w).abs() > 0.05
                                || (i.size.h - size.h).abs() > 0.05
                        }
                        _ => false,
                    };
                    if changed {
                        if !self.inter.resize_pushed {
                            self.hist.push(self.data.objects.clone());
                            self.inter.resize_pushed = true;
                        }
                        match self.data.objects.get_mut(idx) {
                            Some(BoardObject::Note(n)) => {
                                n.pos = pos;
                                n.size = size;
                                self.touch();
                            }
                            Some(BoardObject::Card(c)) => {
                                c.pos = pos;
                                c.size = size;
                                self.touch();
                            }
                            Some(BoardObject::Image(i)) => {
                                i.pos = pos;
                                i.size = size;
                                self.touch();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // ── 持续态（T58 工具）：画笔按移动距离采样堆点；直线 / 图形更新预览终点；
        //    橡皮随划随擦（划过画布外不擦 = 旧版只在画布上收到 move 事件同义）。
        if selecting && prim_down {
            if let (Some(pen), Some(pc)) = (self.inter.pen.as_mut(), p_canvas) {
                if let Some(last) = pen.points.last() {
                    let last = Pos2::new(last.x, last.y);
                    if (pc - last).length() >= PEN_MIN_DIST {
                        pen.points.push(Pt { x: pc.x, y: pc.y });
                    }
                }
            }
            if let Some((_, cur)) = self.inter.line.as_mut() {
                if let Some(pc) = p_canvas {
                    *cur = pc;
                }
            }
            if let Some((_, _, cur)) = self.inter.shape.as_mut() {
                if let Some(pc) = p_canvas {
                    *cur = pc;
                }
            }
            if self.tool == Tool::Eraser {
                if let Some(pc) = p_canvas {
                    self.erase_at(pc);
                }
            }
        }

        // ── 边沿：松手（框选结算 / 拖动 / T58 五工具收尾）。松手在画布外也要结算
        //    （拖出画布松开）。
        if any_rel {
            // 画笔收笔：≥2 点成笔迹入撤销栈（不足 = 误触丢弃）。
            if let Some(pen) = self.inter.pen.take() {
                if pen.points.len() >= 2 {
                    self.add_object(BoardObject::Draw(pen));
                }
            }
            // 直线收尾：<8px 误触丢弃（旧版阈值）；无论成否工具回选择（旧版
            // finishShape 末尾恒 setTool("select")——直线是一次性工具）。
            if let Some((a, b)) = self.inter.line.take() {
                if (b - a).length() >= LINE_MIN_LEN {
                    self.add_object(BoardObject::Line(LineObj {
                        p1: Pt { x: a.x, y: a.y },
                        p2: Pt { x: b.x, y: b.y },
                        stroke_width: 3.0,
                        color: self.brush_color.clone(),
                    }));
                }
                self.tool = Tool::Select;
            }
            // 图形收尾：包围盒 = min 角 + 绝对宽高；圆 = r = max(|w|,|h|)/2（旧版
            // updateShape 几何）。误触阈值：矩形 / 三角形宽高 <8、圆半径 <4 丢弃；
            // 收尾后工具回选择（旧版同）。
            if let Some((kind, a, b)) = self.inter.shape.take() {
                let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
                let pos = Pt {
                    x: a.x.min(b.x),
                    y: a.y.min(b.y),
                };
                let commit = |s: &mut Self, size| {
                    s.add_object(BoardObject::Shape(ShapeObj {
                        shape: kind,
                        pos,
                        size,
                        rotation: 0.0,
                        color: s.brush_color.clone(),
                    }));
                };
                if kind == ShapeKind::Circle {
                    let r = w.max(h) / 2.0;
                    if r >= SHAPE_MIN_RADIUS {
                        commit(
                            self,
                            kz_core::board::Size {
                                w: r * 2.0,
                                h: r * 2.0,
                            },
                        );
                    }
                } else if w >= SHAPE_MIN_SIDE && h >= SHAPE_MIN_SIDE {
                    commit(self, kz_core::board::Size { w, h });
                }
                self.tool = Tool::Select;
            }
            // 橡皮拖动段结束（快照已在首次真实擦除时压过）。
            self.inter.erase_pushed = false;
            if let Some((a, b)) = self.inter.marquee.take() {
                if selecting {
                    let r = Rect::from_two_pos(a, b);
                    // 相交即选中（R1-③，旧版 Fabric selectionFullyContained=false）：
                    // 框与对象 AABB 有交集就选中（旋转对象用含旋转外接盒）。a==b =
                    // 空点点击未拖动（按下沿已清空选中）→ 不回填，保持旧版 Fabric
                    // 零面积选区不选物的口径。
                    if a != b {
                        self.selected = self
                            .data
                            .objects
                            .iter()
                            .enumerate()
                            .filter(|(_, obj)| {
                                obj_geometry(obj).is_some_and(|g| g.aabb_canvas().intersects(r))
                            })
                            .map(|(i, _)| i)
                            .collect();
                    }
                }
            }
            self.inter.drag = None;
            self.inter.drag_ids = Vec::new();
            self.inter.drag_pushed = false;
            // 旋转 / 角柄缩放收尾（快照已按首次真实改动压过）。
            self.inter.rotating = None;
            self.inter.rot_pushed = false;
            self.inter.resizing = None;
            self.inter.resize_pushed = false;
        }
    }

    /// 按下点到选中卡牌旋转柄（顶边中点上方）的命中检测。命中 = 进入旋转态。
    fn press_rotate_handle(&mut self, pc: Pos2) -> bool {
        let zoom = self.view.zoom;
        let hit = ROTATE_HANDLE_HIT / zoom.max(1e-3);
        for &idx in self.selected.iter().rev() {
            let Some(BoardObject::Card(_)) = self.data.objects.get(idx) else {
                continue;
            };
            let Some(g) = self.data.objects.get(idx).and_then(obj_geometry) else {
                continue;
            };
            let h = self.view.to_canvas(rotate_handle_screen(&g, self.view));
            if (pc - h).length() <= hit {
                self.inter.rotating = Some(idx);
                self.inter.rot_pushed = false;
                return true;
            }
        }
        false
    }

    /// 按下点到选中便签 / 卡牌 / 图片四角角标（= 缩放柄）的命中检测。命中 = 记
    /// 锚角（对角画布坐标 + 符号 + 旋转角）并进入缩放态。T59：图片加入可缩放类
    /// （任务卡「可移动缩放」；旧版 Fabric 角柄对 image 同样生效）。
    fn press_corner_handle(&mut self, pc: Pos2) -> bool {
        let zoom = self.view.zoom;
        let hit = CORNER_HANDLE_HIT / zoom.max(1e-3);
        for &idx in self.selected.iter().rev() {
            let Some(obj) = self.data.objects.get(idx) else {
                continue;
            };
            if !matches!(
                obj,
                BoardObject::Note(_) | BoardObject::Card(_) | BoardObject::Image(_)
            ) {
                continue;
            }
            let Some(g) = obj_geometry(obj) else {
                continue;
            };
            let corners = g.corners_canvas();
            let rot = match obj {
                BoardObject::Note(n) => n.rotation,
                BoardObject::Card(c) => c.rotation,
                BoardObject::Image(i) => i.rotation,
                _ => 0.0,
            };
            for (ci, c) in corners.iter().enumerate() {
                if (pc - *c).length() <= hit {
                    let anchor_i = (ci + 2) % 4;
                    self.inter.resizing = Some((idx, ci));
                    self.inter.resize_anchor = corners[anchor_i];
                    self.inter.resize_signs = CORNER_SIGNS[anchor_i];
                    self.inter.resize_rot = rot;
                    self.inter.resize_pushed = false;
                    return true;
                }
            }
        }
        false
    }

    /// 文字工具按下：就地建 TextObj（占位文案 = 旧版「双击编辑文字」默认）并进入
    /// 编辑；旧版 createText 第一件事就是 setTool("select")——一次性工具，同落。
    fn begin_text(&mut self, p: Pos2) {
        self.add_object(BoardObject::Text(TextObj {
            pos: Pt { x: p.x, y: p.y },
            ..TextObj::default()
        }));
        self.inter.text_edit = Some(self.data.objects.len() - 1);
        self.inter.text_focus_set = false;
        self.tool = Tool::Select;
    }

    /// 橡皮划过擦除（对象级删除 = 旧版 eraseAt 口径，见 canvas::eraser_hits）。
    /// 一次拖动合并为一条撤销：首次真实擦除前压一次快照（后续擦除同段不再压）。
    fn erase_at(&mut self, p: Pos2) {
        let hits = eraser_hits(&self.data.objects, p, self.eraser_radius);
        if hits.is_empty() {
            return;
        }
        if !self.inter.erase_pushed {
            self.hist.push(self.data.objects.clone());
            self.inter.erase_pushed = true;
        }
        // 升序下标倒着删，防前删移走后面的下标。
        for i in hits.into_iter().rev() {
            if i < self.data.objects.len() {
                self.data.objects.remove(i);
            }
        }
        // 擦除令下标身份失效（同撤销口径），选中集清空。
        self.selected = Vec::new();
        self.touch();
    }
}
