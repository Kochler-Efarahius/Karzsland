//! T53 · 无限画布可行性探针（**不进主程序**，仅测试构建；`#[ignore]` 显式运行）。
//!
//! 目的：用 egui 0.38 真实输入管线验证 M7 白板画布要的五件事（自管 pan/zoom，
//! 零新增依赖）——
//! 1. 平移（中键拖动 / 空格按住左键拖动）+ 滚轮缩放（钳制 20%–400%，绕指针锚点）；
//! 2. 缩放到 20% 与 400% 后命中测试仍准（kittest 真点击验证，T55 验收线提前过）；
//! 3. 点选 / 框选多选 / 拖动（拖动按 zoom 换算回画布坐标）；
//! 4. 旋转对象显示（`Shape::convex_polygon` 四角变换）+ 旋转命中（点逆变换回局部系）；
//! 5. 手绘笔迹（指针拖动累积画布坐标线段）。
//!
//! 离屏 PNG 两条路都在本文件实测：
//! ① tessellate → 内存缓冲：取 kittest 上一帧 `FullOutput.shapes`，`ctx.tessellate`
//!    出三角形，探针内 ~50 行扁平扫描线光栅化（预乘 src-over）写进 `Vec<u8>` 内存
//!    缓冲 → PNG。与 sw 光栅化器同构机制：sw 的 `rasterize_mesh` 本来就写
//!    `&mut [u32]` 内存行带，窗口耦合只在 present 一段。取材帧走 `export_mode`
//!    （只画几何、无文字），避开纹理四边形被扁平光栅化填成实心块。
//! ② image crate 逐对象重绘（deck_image 模式）：内容包围盒 + 40px 留白，
//!    旋转矩形 = 逐像素逆变换内点测试，笔迹 = DDA 2px 线。
//!
//! 运行（坑 #57：不要 cargo test 并行跑）：
//! `cargo nextest run -p kz-app board_probe -- --ignored`
//! 或 `cargo test -p kz-app --test board_probe -- --ignored --test-threads=1`
//! 截图落 `docs/07-验收/M7-测评白板_board/shots/`（已 gitignore）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use egui::{
    epaint, Align2, Color32, Event, FontId, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect,
    Shape, Stroke, Ui, Vec2,
};
use egui_kittest::Harness;

// ===== 常量 =====

const WIN_W: f32 = 1200.0;
const WIN_H: f32 = 760.0;
const ZOOM_MIN: f32 = 0.2;
const ZOOM_MAX: f32 = 4.0;
/// 每个滚轮事件的缩放步（delta.y>0 = 放大）。
const WHEEL_FACTOR: f32 = 1.1;
const INK: Color32 = Color32::BLACK;
const BG: Color32 = Color32::WHITE;
/// 导出留白（T60 口径：内容包围盒加 40px）。
const EXPORT_MARGIN: f32 = 40.0;

// ===== 数据模型（画布坐标；T54 白板对象的最小子集）=====

#[derive(Clone, Copy)]
struct Obj {
    id: usize,
    /// 中心（画布坐标）。
    pos: Pos2,
    size: Vec2,
    /// 弧度。
    rot: f32,
    color: Color32,
}

#[derive(Clone, Copy, Default)]
struct View {
    /// 画布原点的屏幕偏移。
    pan: Vec2,
    zoom: f32,
}

impl View {
    fn to_screen(self, p: Pos2) -> Pos2 {
        Pos2::new(p.x * self.zoom + self.pan.x, p.y * self.zoom + self.pan.y)
    }
    fn to_canvas(self, p: Pos2) -> Pos2 {
        Pos2::new(
            (p.x - self.pan.x) / self.zoom,
            (p.y - self.pan.y) / self.zoom,
        )
    }
}

#[derive(Default, Clone)]
struct BoardState {
    objs: Vec<Obj>,
    /// 每条 = 画布坐标点列。
    strokes: Vec<Vec<Pos2>>,
    current_stroke: Option<Vec<Pos2>>,
    view: View,
    selected: Vec<usize>,
    /// true = 画笔模式，false = 选择。
    draw_mode: bool,
    /// 框选（画布坐标：锚点，当前点）。
    marquee: Option<(Pos2, Pos2)>,
    drag_id: Option<usize>,
    /// 离屏路线①取材帧：只画几何（对象 + 笔迹），无任何文字。
    export_mode: bool,
    /// UI 闭包每帧存 ctx（离屏①要拿它 tessellate 上一帧 shapes）。
    ctx: Option<egui::Context>,
    /// UI 闭包自身耗时（形状构造 + 命中），fps 口径用。
    ui_us: u128,
    ui_frames: u64,
}

impl BoardState {
    fn view(&self) -> View {
        self.view
    }

    /// 旋转矩形命中：点差向量逆旋转回局部系再比半宽。
    fn obj_contains(o: &Obj, p: Pos2) -> bool {
        let d = p - o.pos;
        let (s, c) = o.rot.sin_cos();
        let lx = d.x * c + d.y * s;
        let ly = -d.x * s + d.y * c;
        lx.abs() <= o.size.x / 2.0 && ly.abs() <= o.size.y / 2.0
    }

    /// 命中测试（顶层优先 = 后画者优先）。
    fn hit(&self, p_canvas: Pos2) -> Option<usize> {
        self.objs
            .iter()
            .rev()
            .find(|o| Self::obj_contains(o, p_canvas))
            .map(|o| o.id)
    }

    /// 局部四角 → 屏幕坐标（含旋转）。
    fn obj_corners_screen(o: &Obj, view: View) -> Vec<Pos2> {
        let (hw, hh) = (o.size.x / 2.0, o.size.y / 2.0);
        let (s, c) = o.rot.sin_cos();
        [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
            .iter()
            .map(|(x, y)| {
                let lx = x * c - y * s;
                let ly = x * s + y * c;
                view.to_screen(Pos2::new(o.pos.x + lx, o.pos.y + ly))
            })
            .collect()
    }
}

/// 全部内容的画布包围盒（对象旋转余量 + 笔迹），导出②共用。
fn content_bbox(st: &BoardState) -> (Pos2, Pos2) {
    let mut min = Pos2::new(f32::MAX, f32::MAX);
    let mut max = Pos2::new(f32::MIN, f32::MIN);
    for o in &st.objs {
        let r = o.size.x.max(o.size.y) * 0.75;
        min.x = min.x.min(o.pos.x - r);
        min.y = min.y.min(o.pos.y - r);
        max.x = max.x.max(o.pos.x + r);
        max.y = max.y.max(o.pos.y + r);
    }
    for pts in &st.strokes {
        for p in pts {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
    }
    (min, max)
}

type Shared = Arc<Mutex<BoardState>>;

// ===== UI（每帧）=====

fn board_ui(ui: &mut Ui, shared: &mut Shared) {
    let t0 = Instant::now();
    let mut st = shared.lock().unwrap();
    let ctx = ui.ctx().clone();
    st.ctx = Some(ctx.clone());

    // ── 读输入（帧首统一读，坑 #18）──
    let events: Vec<Event> = ui.input(|i| i.events.clone());
    let ptr = ctx.pointer_interact_pos();
    let (delta, prim_pressed, prim_down, any_rel, mid_down, space_down) = ui.input(|i| {
        (
            i.pointer.delta(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.any_released(),
            i.pointer.button_down(PointerButton::Middle),
            // key_down = 持续按住（key_pressed 是「本帧刚按下」边沿，坑 #42 同族）。
            i.key_down(egui::Key::Space),
        )
    });

    // 工具切换（走事件边沿，一帧只切一次）。
    for ev in &events {
        if let Event::Key {
            key: egui::Key::D,
            pressed: true,
            ..
        } = ev
        {
            st.draw_mode = true;
        }
        if let Event::Key {
            key: egui::Key::V,
            pressed: true,
            ..
        } = ev
        {
            st.draw_mode = false;
        }
    }

    // ── 滚轮缩放：绕指针锚点，钳制 20%–400%（直接操作，无缓动——动效规范 §4）──
    for ev in &events {
        if let Event::MouseWheel { delta, .. } = ev {
            let f = if delta.y > 0.0 {
                WHEEL_FACTOR
            } else if delta.y < 0.0 {
                1.0 / WHEEL_FACTOR
            } else {
                1.0
            };
            let nz = (st.view.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
            if let Some(p) = ptr {
                // 锚点不动：pan' = p - (p - pan) * (nz / z0)
                st.view.pan = p.to_vec2() - (p.to_vec2() - st.view.pan) * (nz / st.view.zoom);
            }
            st.view.zoom = nz;
        }
    }

    // ── 平移：中键拖动 或 空格按住左键拖动 ──
    let space_pan = space_down && prim_down;
    if mid_down || space_pan {
        st.view.pan += delta;
    }

    let p_canvas = ptr.map(|p| st.view.to_canvas(p));

    if !st.draw_mode && !space_pan {
        // ── 选择：点选 / 框选 / 拖动 ──
        if prim_pressed {
            if let Some(pc) = p_canvas {
                match st.hit(pc) {
                    Some(id) => {
                        st.selected = vec![id];
                        st.drag_id = Some(id);
                    }
                    None => {
                        st.selected.clear();
                        st.marquee = Some((pc, pc));
                    }
                }
            }
        } else if prim_down {
            if let (Some(m), Some(pc)) = (st.marquee.as_mut(), p_canvas) {
                m.1 = pc;
            }
        }
        if any_rel {
            if let Some((a, b)) = st.marquee.take() {
                let r = Rect::from_two_pos(a, b);
                st.selected = st
                    .objs
                    .iter()
                    .filter(|o| r.contains(o.pos))
                    .map(|o| o.id)
                    .collect();
            }
            st.drag_id = None;
        }
        // 拖动：选中集合整体位移（屏幕 delta / zoom = 画布 delta）。
        if let Some(id) = st.drag_id {
            if prim_down && delta != Vec2::ZERO {
                let d = delta / st.view.zoom;
                let ids = st.selected.clone();
                for o in st.objs.iter_mut() {
                    if ids.contains(&o.id) {
                        o.pos += d;
                    }
                }
                let _ = id;
            }
        }
    } else if st.draw_mode {
        // ── 手绘笔迹：指针拖动累积画布坐标点 ──
        if prim_pressed {
            if let Some(pc) = p_canvas {
                st.current_stroke = Some(vec![pc]);
            }
        } else if prim_down {
            if let (Some(pts), Some(pc)) = (st.current_stroke.as_mut(), p_canvas) {
                if pts.last() != Some(&pc) {
                    pts.push(pc);
                }
            }
        }
        if any_rel {
            if let Some(mut pts) = st.current_stroke.take() {
                if let Some(pc) = p_canvas {
                    pts.push(pc);
                }
                if pts.len() > 1 {
                    st.strokes.push(pts);
                }
            }
        }
    } else if any_rel {
        st.marquee = None;
        st.drag_id = None;
    }

    // ── 绘制 ──
    let painter = ui.painter();
    let full = ui.max_rect();
    painter.rect_filled(full, 0.0, BG);

    let view = st.view();
    if !st.export_mode {
        painter.text(
            Pos2::new(12.0, 20.0),
            Align2::LEFT_CENTER,
            "T53 board probe",
            FontId::proportional(14.0),
            Color32::from_gray(70),
        );
        painter.text(
            Pos2::new(12.0, WIN_H - 16.0),
            Align2::LEFT_CENTER,
            format!(
                "mode={} zoom={:.0}% sel={} objs={} strokes={} pan=({:.0},{:.0})",
                if st.draw_mode { "draw" } else { "select" },
                st.view.zoom * 100.0,
                st.selected.len(),
                st.objs.len(),
                st.strokes.len(),
                st.view.pan.x,
                st.view.pan.y,
            ),
            FontId::proportional(12.0),
            Color32::from_gray(70),
        );
    }

    // 对象（选中 = 黑描边 + 四角角标）。
    for o in &st.objs {
        let corners = BoardState::obj_corners_screen(o, view);
        painter.add(Shape::convex_polygon(
            corners.clone(),
            o.color,
            Stroke::NONE,
        ));
        if st.selected.contains(&o.id) && !st.export_mode {
            let mut ring = corners.clone();
            ring.push(corners[0]);
            painter.add(Shape::line(ring, Stroke::new(2.0, INK)));
            for c in &corners {
                painter.rect_filled(Rect::from_center_size(*c, Vec2::splat(7.0)), 0.0, INK);
            }
        }
    }

    // 笔迹（画布点 → 屏幕点 → polyline）。
    let draw_stroke = |pts: &[Pos2], p: &egui::Painter| {
        if pts.len() >= 2 {
            let sp: Vec<Pos2> = pts.iter().map(|q| view.to_screen(*q)).collect();
            p.add(Shape::line(sp, Stroke::new(2.0, INK)));
        }
    };
    for pts in &st.strokes {
        draw_stroke(pts, painter);
    }
    if let Some(pts) = &st.current_stroke {
        draw_stroke(pts, painter);
    }

    // 框选矩形（画布 → 屏幕）。
    if let Some((a, b)) = st.marquee {
        let r = Rect::from_two_pos(view.to_screen(a), view.to_screen(b));
        painter.rect_filled(r, 0.0, Color32::from_black_alpha(20));
        painter.add(Shape::line(
            vec![
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ],
            Stroke::new(1.0, INK),
        ));
    }

    st.ui_us += t0.elapsed().as_micros();
    st.ui_frames += 1;
}

// ===== 离屏 PNG ①：tessellate → 内存缓冲（与 sw 光栅化器同构，扁平无 AA 简化版）=====

/// 扁平扫描线三角光栅：顶点色（预乘）插值 + 预乘 src-over 写进 RGBA8 内存缓冲。
#[allow(clippy::too_many_arguments)] // 三顶点三色 + 缓冲宽，参数本性如此（sw raster 同款豁免）
fn raster_tri_flat(
    buf: &mut [u8],
    w: usize,
    a: &[f32; 2],
    b: &[f32; 2],
    c: &[f32; 2],
    ca: Color32,
    cb: Color32,
    cc: Color32,
) {
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() < 1e-9 {
        return;
    }
    let h = buf.len() / 4 / w;
    let min_x = (a[0].min(b[0]).min(c[0]).floor().max(0.0)) as usize;
    let max_x = ((a[0].max(b[0]).max(c[0]).ceil() as usize) + 1).min(w);
    let min_y = (a[1].min(b[1]).min(c[1]).floor().max(0.0)) as usize;
    let max_y = ((a[1].max(b[1]).max(c[1]).ceil() as usize) + 1).min(h);
    for py in min_y..max_y {
        let p = py as f32 + 0.5;
        for px in min_x..max_x {
            let q = px as f32 + 0.5;
            let w0 = (b[0] - a[0]) * (p - a[1]) - (b[1] - a[1]) * (q - a[0]);
            let w1 = (c[0] - b[0]) * (p - b[1]) - (c[1] - b[1]) * (q - b[0]);
            let w2 = (a[0] - c[0]) * (p - c[1]) - (a[1] - c[1]) * (q - c[0]);
            let inside = if area > 0.0 {
                w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
            } else {
                w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
            };
            if !inside {
                continue;
            }
            let (u, v, s) = (w0 / area, w1 / area, w2 / area);
            let mix = |x: u8, y: u8, z: u8| u * x as f32 + v * y as f32 + s * z as f32;
            let (r, g, bl, al) = (
                mix(ca.r(), cb.r(), cc.r()),
                mix(ca.g(), cb.g(), cc.g()),
                mix(ca.b(), cb.b(), cc.b()),
                mix(ca.a(), cb.a(), cc.a()),
            );
            let di = (py * w + px) * 4;
            let (dr, dg, db, da) = (
                buf[di] as f32,
                buf[di + 1] as f32,
                buf[di + 2] as f32,
                buf[di + 3] as f32,
            );
            let k = 1.0 - al / 255.0;
            buf[di] = (r + dr * k).round().clamp(0.0, 255.0) as u8;
            buf[di + 1] = (g + dg * k).round().clamp(0.0, 255.0) as u8;
            buf[di + 2] = (bl + db * k).round().clamp(0.0, 255.0) as u8;
            buf[di + 3] = (al + da * k).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 预乘 → 直通 alpha（image crate 语义；不透明像素恒等）。
fn premul_to_straight(flat: &mut [u8]) {
    for px in flat.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for ch in &mut px[..3] {
                *ch = ((*ch as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// 上一帧 egui shapes → tessellate → 内存缓冲 → RgbaImage（离屏路线①机制实证）。
fn export_via_tessellate(
    ctx: &egui::Context,
    shapes: Vec<epaint::ClippedShape>,
    ppp: f32,
) -> Result<image::RgbaImage, String> {
    let prims = ctx.tessellate(shapes, ppp);
    let w = (WIN_W * ppp).round() as usize;
    let h = (WIN_H * ppp).round() as usize;
    // 白底预乘缓冲。
    let mut flat = vec![255u8; w * h * 4];
    for prim in &prims {
        if let epaint::Primitive::Mesh(mesh) = &prim.primitive {
            for tri in mesh.indices.as_chunks::<3>().0 {
                let (va, vb, vc) = (
                    &mesh.vertices[tri[0] as usize],
                    &mesh.vertices[tri[1] as usize],
                    &mesh.vertices[tri[2] as usize],
                );
                let pa = [va.pos.x * ppp, va.pos.y * ppp];
                let pb = [vb.pos.x * ppp, vb.pos.y * ppp];
                let pc = [vc.pos.x * ppp, vc.pos.y * ppp];
                raster_tri_flat(&mut flat, w, &pa, &pb, &pc, va.color, vb.color, vc.color);
            }
        }
    }
    premul_to_straight(&mut flat);
    image::RgbaImage::from_raw(w as u32, h as u32, flat).ok_or_else(|| "缓冲尺寸不符".into())
}

// ===== 离屏 PNG ②：image crate 逐对象重绘（deck_image 模式）=====

/// 内容包围盒 + 40px 留白，逐对象重绘：矩形 = 逐像素逆旋转内点测试（支持旋转），
/// 笔迹 = DDA 2px 刷。不含选中框 / 工具条（T60 口径）。
fn export_via_imagecrate(st: &BoardState) -> image::RgbaImage {
    let (min, max) = content_bbox(st);
    let size = (max - min) + Vec2::splat(EXPORT_MARGIN * 2.0);
    let (w, h) = (size.x.round() as u32, size.y.round() as u32);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
    let to_out = |p: Pos2| Pos2::new(p.x - min.x + EXPORT_MARGIN, p.y - min.y + EXPORT_MARGIN);

    // 对象：bbox 内逐像素逆旋转回局部系。
    for o in &st.objs {
        let c = to_out(o.pos);
        let (hw, hh) = (o.size.x / 2.0, o.size.y / 2.0);
        let (s, co) = o.rot.sin_cos();
        let r = hw.max(hh) * 1.5;
        let y0 = (c.y - r).floor().max(0.0) as u32;
        let y1 = ((c.y + r).ceil() as u32).min(h);
        let x0 = (c.x - r).floor().max(0.0) as u32;
        let x1 = ((c.x + r).ceil() as u32).min(w);
        for py in y0..y1 {
            for px in x0..x1 {
                let d = Pos2::new(px as f32 + 0.5, py as f32 + 0.5) - c;
                let lx = d.x * co + d.y * s;
                let ly = -d.x * s + d.y * co;
                if lx.abs() <= hw && ly.abs() <= hh {
                    img.put_pixel(
                        px,
                        py,
                        image::Rgba([o.color.r(), o.color.g(), o.color.b(), 255]),
                    );
                }
            }
        }
    }
    // 笔迹：DDA 连线 + 2px 方块刷。
    for pts in &st.strokes {
        for pair in pts.windows(2) {
            let (a, b) = (to_out(pair[0]), to_out(pair[1]));
            let steps = (b.x - a.x).abs().max((b.y - a.y).abs()).ceil() as i32;
            for k in 0..=steps {
                let t = if steps == 0 {
                    0.0
                } else {
                    k as f32 / steps as f32
                };
                let p = a + (b - a) * t;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let x = p.x as i32 + dx;
                        let y = p.y as i32 + dy;
                        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                            img.put_pixel(x as u32, y as u32, image::Rgba([20, 20, 20, 255]));
                        }
                    }
                }
            }
        }
    }
    img
}

// ===== harness 与小工具 =====

fn board_state() -> BoardState {
    BoardState {
        objs: vec![
            Obj {
                id: 0,
                pos: Pos2::new(200.0, 200.0),
                size: Vec2::new(160.0, 100.0),
                rot: 0.0,
                color: Color32::from_gray(218),
            },
            Obj {
                id: 1,
                pos: Pos2::new(400.0, 320.0),
                size: Vec2::new(140.0, 90.0),
                rot: 0.0,
                color: Color32::from_gray(186),
            },
            Obj {
                id: 2,
                pos: Pos2::new(640.0, 180.0),
                size: Vec2::new(120.0, 80.0),
                rot: 0.0,
                color: Color32::from_gray(158),
            },
            Obj {
                id: 3,
                pos: Pos2::new(520.0, 540.0),
                size: Vec2::new(180.0, 60.0),
                rot: std::f32::consts::FRAC_PI_4,
                color: Color32::from_gray(128),
            },
        ],
        view: View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        },
        ..BoardState::default()
    }
}

fn harness() -> Harness<'static, Shared> {
    Harness::builder()
        .with_size(egui::vec2(WIN_W, WIN_H))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2000)
        // kittest 默认无字体（坑 #50）：装实机同款。
        .with_context_setup(|ctx| {
            kz_app::style::install(ctx, kz_app::app::dev_fonts());
        })
        .build_ui_state(board_ui, Arc::new(Mutex::new(board_state())))
}

fn state<'a>(h: &'a Harness<'static, Shared>) -> std::sync::MutexGuard<'a, BoardState> {
    h.state().lock().unwrap()
}

fn shots_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-验收/M7-测评白板_board/shots")
}

fn save(h: &mut Harness<'static, Shared>, name: &str) {
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).expect("创建取证目录");
    let path = dir.join(name);
    let img = h.render().expect("kittest 渲染失败");
    img.save(&path).expect("PNG 落盘失败");
    eprintln!("[T53] 已保存 {}", path.display());
}

fn drag(h: &mut Harness<'static, Shared>, from: Pos2, to: Pos2, steps: usize) {
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(2);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        h.hover_at(from + (to - from) * t);
        h.run_steps(1);
    }
}

fn middle_drag(h: &mut Harness<'static, Shared>, from: Pos2, to: Pos2, steps: usize) {
    h.hover_at(from);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos: from,
        button: PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        h.hover_at(from + (to - from) * t);
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
}

fn click_at(h: &mut Harness<'static, Shared>, pos: Pos2) {
    h.hover_at(pos);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

/// 一个滚轮事件 = 一步（探针读 events 原始事件）。
fn wheel(h: &mut Harness<'static, Shared>, dy: f32, n: usize) {
    for _ in 0..n {
        h.event(egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
    }
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn assert_near(what: &str, a: f32, b: f32, tol: f32) {
    assert!(
        near(a, b, tol),
        "{what}: got {a:.4} want {b:.4} (tol {tol})"
    );
}

/// 像素点查（深色判定：任一分量 < 60）。
fn is_dark(g: [u8; 4]) -> bool {
    g[0] < 60 && g[1] < 60 && g[2] < 60
}

/// 3×3 邻域内找深色（笔迹线宽 2px + 取整误差兜底）。
fn dark_near(img: &image::RgbaImage, pos: Pos2) -> bool {
    let x = pos.x as i32;
    let y = pos.y as i32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (px, py) = (x + dx, y + dy);
            if px >= 0 && py >= 0 {
                let (px, py) = (px as u32, py as u32);
                if px < img.width() && py < img.height() && is_dark(img.get_pixel(px, py).0) {
                    return true;
                }
            }
        }
    }
    false
}

fn pixel_at(h: &mut Harness<'static, Shared>, pos: Pos2) -> [u8; 4] {
    let img = h.render().expect("渲染当前帧");
    img.get_pixel(pos.x as u32, pos.y as u32).0
}

// ===== 主探针 =====

#[test]
#[ignore = "T53 取证：显式运行（会写本地 PNG）"]
fn t53_board_probe() {
    let mut h = harness();
    h.run_steps(2);

    // ── 场景 1：平移（中键拖动）──
    middle_drag(&mut h, Pos2::new(600.0, 380.0), Pos2::new(700.0, 430.0), 5);
    {
        let st = state(&h);
        assert_near("中键平移 pan.x", st.view.pan.x, 100.0, 0.5);
        assert_near("中键平移 pan.y", st.view.pan.y, 50.0, 0.5);
    }

    // ── 场景 1b：空格按住 + 左键拖动平移 ──
    h.key_down(egui::Key::Space);
    h.run_steps(1);
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(350.0, 340.0), 5);
    h.key_up(egui::Key::Space);
    h.run_steps(1);
    {
        let st = state(&h);
        assert_near("空格平移 pan.x", st.view.pan.x, 150.0, 0.5);
        assert_near("空格平移 pan.y", st.view.pan.y, 90.0, 0.5);
    }

    // ── 场景 2：滚轮缩放（锚点 = 对象 A 中心）+ 钳制 + 极限命中 ──
    // A(0) 中心画布 (200,200) → 屏幕 (350,290)。
    let a_screen = {
        let st = state(&h);
        st.view().to_screen(st.objs[0].pos)
    };
    hover_steps(&mut h, a_screen, 1);
    wheel(&mut h, 24.0, 6); // → 1.1^6 ≈ 1.7716
    {
        let st = state(&h);
        assert_near("缩放倍率 1.1^6", st.view.zoom, 1.1f32.powi(6), 1e-3);
        let now = st.view().to_screen(st.objs[0].pos);
        assert_near("锚点不变 x", now.x, a_screen.x, 0.5);
        assert_near("锚点不变 y", now.y, a_screen.y, 0.5);
    }
    wheel(&mut h, 24.0, 9); // 累计 15 档 = 1.1^15 ≈ 4.18 → 触顶 400%
    {
        let st = state(&h);
        assert!(
            (st.view.zoom - ZOOM_MAX).abs() < 1e-4,
            "缩放应钳在 400%，实测 {}",
            st.view.zoom
        );
    }
    // 400% 命中测试（真点击）。
    let a_at = {
        let st = state(&h);
        st.view().to_screen(st.objs[0].pos)
    };
    click_at(&mut h, a_at);
    assert_eq!(state(&h).selected, vec![0], "400% 下点 A 中心应选中 A");
    save(&mut h, "t53_probe_hit_zoom_400.png");

    // 缩到 20%（触底钳制）后再命中。
    wheel(&mut h, -24.0, 40);
    {
        let st = state(&h);
        assert!(
            (st.view.zoom - ZOOM_MIN).abs() < 1e-4,
            "缩放应钳在 20%，实测 {}",
            st.view.zoom
        );
    }
    let a_at = {
        let st = state(&h);
        st.view().to_screen(st.objs[0].pos)
    };
    click_at(&mut h, a_at);
    assert_eq!(state(&h).selected, vec![0], "20% 下点 A 中心应选中 A");
    // 「平移缩放后」验收图：20% 全景。
    save(&mut h, "t53_pan_zoom.png");

    // 回到 ~100%（0.2 × 1.1^17 ≈ 1.008），锚点仍是 A 中心。
    wheel(&mut h, 24.0, 17);

    // ── 场景 3：点选 / 空点清除 ──
    let b_at = {
        let st = state(&h);
        st.view().to_screen(st.objs[1].pos)
    };
    click_at(&mut h, b_at);
    assert_eq!(state(&h).selected, vec![1], "点 B 应只选中 B");
    click_at(&mut h, Pos2::new(1100.0, 700.0));
    assert!(state(&h).selected.is_empty(), "点空白应清除选择");

    // ── 场景 3b：拖动对象（按 zoom 换算）──
    let (zoom_now, a_at) = {
        let st = state(&h);
        (st.view().zoom, st.view().to_screen(st.objs[0].pos))
    };
    let to = a_at + Vec2::new(-40.0, 30.0);
    drag(&mut h, a_at, to, 6);
    h.drop_at(to);
    h.run_steps(2);
    {
        let st = state(&h);
        assert_eq!(st.selected, vec![0], "拖后应保持选中");
        assert_near(
            "拖动 dx 画布坐标",
            st.objs[0].pos.x,
            200.0 - 40.0 / zoom_now,
            0.5,
        );
        assert_near(
            "拖动 dy 画布坐标",
            st.objs[0].pos.y,
            200.0 + 30.0 / zoom_now,
            0.5,
        );
    }

    // ── 场景 3c：框选多选（拖动中截图）──
    // 终点取屏幕 (900,430)：canvas x ≈ 706 > 640（C 中心），D 中心在框外。
    drag(&mut h, Pos2::new(80.0, 80.0), Pos2::new(900.0, 430.0), 10);
    save(&mut h, "t53_multi_select.png"); // 框还在拖动中
    h.drop_at(Pos2::new(900.0, 430.0));
    h.run_steps(2);
    {
        let st = state(&h);
        let mut sel = st.selected.clone();
        sel.sort();
        assert_eq!(sel, vec![0, 1, 2], "框选应选中 A/B/C（D 中心在框外）");
    }

    // ── 场景 4：旋转对象显示（像素级两态对照）+ 旋转命中 ──
    let d = state(&h).objs[3];
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    // q = D 中心 + (80,0)：rot=0 时局部 (80,0) 在矩形内（灰 128）；
    // rot=45° 时局部 (56.6,-56.6) 超出半高 30 → 该点变白底。
    let q_screen = {
        let st = state(&h);
        st.view().to_screen(d.pos + Vec2::new(80.0, 0.0))
    };
    {
        let mut st = state(&h);
        st.objs[3].rot = 0.0;
    }
    h.run_steps(1);
    let px_unrot = pixel_at(&mut h, q_screen);
    {
        let mut st = state(&h);
        st.objs[3].rot = std::f32::consts::FRAC_PI_4;
    }
    h.run_steps(1);
    let px_rot = pixel_at(&mut h, q_screen);
    assert!(
        near(px_unrot[0] as f32, 128.0, 6.0) && px_unrot[0] == px_unrot[1],
        "rot=0 时 q 点应在 D 内（灰 128），实测 {:?}",
        px_unrot
    );
    assert!(
        px_rot[0] > 240 && px_rot[1] > 240,
        "rot=45° 时 q 点应变白底，实测 {:?}",
        px_rot
    );

    // 旋转命中：局部 (60,-10) 旋转 45° 的画布点 → 真点击选中 D。
    let local = Vec2::new(60.0, -10.0);
    let q_in_canvas = d.pos + Vec2::new(local.x * c - local.y * s, local.x * s + local.y * c);
    let q_in = {
        let st = state(&h);
        st.view().to_screen(q_in_canvas)
    };
    click_at(&mut h, q_in);
    assert_eq!(
        state(&h).selected,
        vec![3],
        "旋转后点局部 (60,-10) 应选中 D"
    );
    // 旋转矩形外的 AABB 角点（对角距 118.8 > 角距 94.9）→ 不选中。
    let q_out = {
        let st = state(&h);
        st.view().to_screen(d.pos + Vec2::new(84.0, 84.0))
    };
    click_at(&mut h, q_out);
    assert!(
        state(&h).selected.is_empty(),
        "点旋转矩形外（AABB 角内）不应选中"
    );
    // 选中 D 拍「旋转对象」验收图。
    click_at(&mut h, q_in);
    save(&mut h, "t53_rotated.png");
    // 导出断言用：D 局部 (50,-10) 旋转后的画布点。
    let d_local = Vec2::new(50.0, -10.0);
    let d_pt = d.pos + Vec2::new(d_local.x * c - d_local.y * s, d_local.x * s + d_local.y * c);

    // ── 场景 5：手绘笔迹 ──
    h.key_press(egui::Key::D); // 画笔模式
    h.run_steps(1);
    assert!(state(&h).draw_mode, "D 键应切入画笔模式");
    drag(&mut h, Pos2::new(300.0, 600.0), Pos2::new(500.0, 700.0), 10);
    h.drop_at(Pos2::new(500.0, 700.0));
    h.run_steps(1);
    drag(&mut h, Pos2::new(600.0, 620.0), Pos2::new(700.0, 560.0), 8);
    h.drop_at(Pos2::new(700.0, 560.0));
    h.run_steps(1);
    {
        let st = state(&h);
        assert_eq!(st.strokes.len(), 2, "应有两条笔迹");
        assert!(
            st.strokes[0].len() >= 12,
            "笔迹 1 应累积 ≥12 点，实测 {}",
            st.strokes[0].len()
        );
        assert!(
            st.strokes[1].len() >= 10,
            "笔迹 2 应累积 ≥10 点，实测 {}",
            st.strokes[1].len()
        );
        let p0 = st.strokes[0][0];
        let want = st.view().to_canvas(Pos2::new(300.0, 600.0));
        assert_near("笔迹起点=画布坐标 x", p0.x, want.x, 0.5);
        assert_near("笔迹起点=画布坐标 y", p0.y, want.y, 0.5);
    }
    h.key_press(egui::Key::V); // 回选择模式
    h.run_steps(1);
    assert!(!state(&h).draw_mode, "V 键应切回选择模式");
    save(&mut h, "t53_freehand.png");

    // ── 离屏 PNG ②：image crate 逐对象重绘（deck_image 模式）──
    let st = state(&h).clone();
    let img2 = export_via_imagecrate(&st);
    {
        let (min, _) = content_bbox(&st);
        let at = |p: Pos2| -> Pos2 {
            Pos2::new(p.x - min.x + EXPORT_MARGIN, p.y - min.y + EXPORT_MARGIN)
        };
        let a_in = img2
            .get_pixel(
                at(st.objs[0].pos + Vec2::new(30.0, 20.0)).x as u32,
                at(st.objs[0].pos + Vec2::new(30.0, 20.0)).y as u32,
            )
            .0;
        assert!(
            near(a_in[0] as f32, 218.0, 4.0),
            "导出②：A 内部应为灰 218，实测 {:?}",
            a_in
        );
        let d_px_at = at(d_pt);
        let d_px = img2.get_pixel(d_px_at.x as u32, d_px_at.y as u32).0;
        assert!(
            near(d_px[0] as f32, 128.0, 4.0),
            "导出②：D 旋转内部应为灰 128，实测 {:?}",
            d_px
        );
        let sk_at = at(st.strokes[0][5]);
        assert!(
            dark_near(&img2, sk_at),
            "导出②：笔迹点应为墨色，实测 {:?}",
            img2.get_pixel(sk_at.x as u32, sk_at.y as u32).0
        );
    }
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let p2 = dir.join("t53_export_imagecrate.png");
    img2.save(&p2).unwrap();
    eprintln!(
        "[T53] 已保存 {}（{}×{}，image crate 逐对象重绘）",
        p2.display(),
        img2.width(),
        img2.height()
    );

    // ── 离屏 PNG ①：tessellate → 内存缓冲 ──
    state(&h).export_mode = true;
    h.run_steps(1);
    let (ctx_opt, shapes, ppp) = {
        let out = h.output();
        (
            state(&h).ctx.clone(),
            out.shapes.clone(),
            out.pixels_per_point,
        )
    };
    state(&h).export_mode = false;
    let img1 = export_via_tessellate(ctx_opt.as_ref().expect("UI 帧应已存 ctx"), shapes, ppp)
        .expect("离屏①渲染");
    {
        let view = {
            let st = state(&h);
            st.view()
        };
        let a_in = view.to_screen(st.objs[0].pos + Vec2::new(30.0, 20.0));
        let px = img1.get_pixel(a_in.x as u32, a_in.y as u32).0;
        assert!(
            near(px[0] as f32, 218.0, 4.0),
            "导出①：A 内部应为灰 218，实测 {:?}",
            px
        );
        let d_px = view.to_screen(d_pt);
        let px = img1.get_pixel(d_px.x as u32, d_px.y as u32).0;
        assert!(
            near(px[0] as f32, 128.0, 4.0),
            "导出①：D 旋转内部应为灰 128，实测 {:?}",
            px
        );
        let sk = view.to_screen(st.strokes[0][5]);
        assert!(dark_near(&img1, sk), "导出①：笔迹点应为墨色");
    }
    let p1 = dir.join("t53_export_tessellate.png");
    img1.save(&p1).unwrap();
    eprintln!(
        "[T53] 已保存 {}（{}×{}，tessellate → 内存缓冲）",
        p1.display(),
        img1.width(),
        img1.height()
    );

    eprintln!(
        "[T53] 主探针全部通过：平移(中键/空格) / 缩放钳制与锚点 / 20%+400% 命中 / 点选拖动框选 / 旋转显示与命中 / 手绘 / 离屏 PNG 两条路"
    );
}

fn hover_steps(h: &mut Harness<'static, Shared>, pos: Pos2, n: usize) {
    h.hover_at(pos);
    h.run_steps(n);
}

// ===== 帧率探针：200 矩形对象 + 50 条笔迹（每条 30 点）=====

#[test]
#[ignore = "T53 取证：显式运行（kittest 单帧 step 耗时口径）"]
fn t53_fps_probe() {
    let mut h = harness();
    {
        let mut st = state(&h);
        // 200 对象：20×10 网格，带少量旋转。
        for i in 0..200 {
            let (col, row) = (i % 20, i / 20);
            st.objs.push(Obj {
                id: 100 + i,
                pos: Pos2::new(60.0 + col as f32 * 58.0, 60.0 + row as f32 * 64.0),
                size: Vec2::new(48.0, 36.0),
                rot: (i % 7) as f32 * 0.25,
                color: Color32::from_gray(140 + (i % 60) as u8),
            });
        }
        // 50 条笔迹：5 行 × 10 列波浪线（30 点/条），全部落在 1200×760 视口内。
        for j in 0..50 {
            let pts: Vec<Pos2> = (0..30)
                .map(|k| {
                    let k = k as f32;
                    Pos2::new(
                        80.0 + (j % 10) as f32 * 110.0 + k * 8.0,
                        70.0 + (j / 10) as f32 * 140.0 + (k / 3.0).sin() * 30.0,
                    )
                })
                .collect();
            st.strokes.push(pts);
        }
    }
    // 指针停到角落，避免悬停命中干扰。
    hover_steps(&mut h, Pos2::new(1190.0, 748.0), 1);
    // 预热 + 丢一次测量。
    h.run_steps(20);
    h.run_steps(30);

    let n = 150;

    // 口径 A：纯 egui 步进（无逐帧渲染——接近 sw 路径的 CPU 侧形状构造 + tessellate 成本）。
    state(&h).ui_us = 0;
    state(&h).ui_frames = 0;
    let t0 = Instant::now();
    h.run_steps(n);
    let wall = t0.elapsed();
    let fps_a1 = n as f64 / wall.as_secs_f64();
    let (us, frames) = {
        let st = state(&h);
        (st.ui_us, st.ui_frames)
    };
    let ui_ms = if frames > 0 {
        us as f64 / frames as f64 / 1000.0
    } else {
        0.0
    };
    eprintln!(
        "[T53 fps] zoom=100% 纯步进: {} steps in {:.1?} -> {:.1} fps | UI 闭包均值 {:.2} ms/帧（形状构造+命中）",
        n,
        wall,
        fps_a1,
        ui_ms
    );

    // 口径 B：每步真渲染（set_render_every_step——完整帧循环的无头近似，
    // = egui 全 pass + tessellate + wgpu GPU 渲染）。
    h.set_render_every_step(true);
    h.run_steps(10); // 预热
    let t0 = Instant::now();
    h.run_steps(n);
    let wall = t0.elapsed();
    let fps_b1 = n as f64 / wall.as_secs_f64();
    eprintln!(
        "[T53 fps] zoom=100% 每步真渲染: {} steps in {:.1?} -> {:.1} fps（≈单帧 {:.2} ms）",
        n,
        wall,
        fps_b1,
        wall.as_secs_f64() * 1000.0 / n as f64
    );
    h.set_render_every_step(false);
    save(&mut h, "t53_fps_scene.png");

    // 口径 C：zoom 400% + 每步真渲染（放大视口中部，覆盖像素更多）。
    {
        let mut st = state(&h);
        st.view.zoom = 4.0;
        st.view.pan = Vec2::new(-600.0, -800.0);
        st.ui_us = 0;
        st.ui_frames = 0;
    }
    h.set_render_every_step(true);
    h.run_steps(10);
    let t0 = Instant::now();
    h.run_steps(n);
    let wall = t0.elapsed();
    let fps_c = n as f64 / wall.as_secs_f64();
    eprintln!(
        "[T53 fps] zoom=400% 每步真渲染: {} steps in {:.1?} -> {:.1} fps（≈单帧 {:.2} ms）",
        n,
        wall,
        fps_c,
        wall.as_secs_f64() * 1000.0 / n as f64
    );
    h.set_render_every_step(false);

    // 纯健全性底线（防病态挂死）；正式数字以打印为准（无头近似口径）。
    assert!(
        fps_b1 > 5.0 && fps_c > 5.0,
        "每步真渲染 sanity 底线 5fps（b={fps_b1:.1}, c={fps_c:.1}）"
    );
}
