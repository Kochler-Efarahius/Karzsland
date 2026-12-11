//! S0 软渲染 spike（T23 内存方案 A 路线，2026-12-12 需求方拍板）：
//! winit + egui-winit + softbuffer(GDI BitBlt)，光栅化器自写——
//! egui tessellation 输出（clipped mesh：顶点 pos/uv/color + 索引）→ CPU 扫描线
//! （纯色三角形 + 仿射纹理三角形最近邻采样，src-over 预乘混合）→ softbuffer present。
//! 验收 = 首帧 / 稳态私有内存 / 动画帧率三数字；不过关回退 glow（feature 门互不触碰）。

use egui_winit::State as EguiWinitState;
use std::io::Write;
use softbuffer::Surface;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

/// egui 纹理像素表（TexturesDelta 应用目标）：TextureId → RGBA8 预乘位图。
type TexTable = std::collections::HashMap<egui::TextureId, (Vec<u8>, usize, usize)>;

struct SwApp {
    egui_ctx: egui::Context,
    egui_state: Option<EguiWinitState>,
    window: Option<std::rc::Rc<Window>>,
    surface: Option<Surface<std::rc::Rc<Window>, std::rc::Rc<Window>>>,
    sb_ctx: Option<softbuffer::Context<std::rc::Rc<Window>>>,
    frame: u32,
    anim_start: Option<std::time::Instant>,
    first_frame_at: Option<std::time::Instant>,
    spawn_at: std::time::Instant,
    frame_times: Vec<f32>,
    tex: TexTable,
    last_output: Option<egui::FullOutput>,
}

impl SwApp {
    fn new(el: &ActiveEventLoop) -> Self {
        let attrs = Window::default_attributes()
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0))
            .with_title("Karzsland sw-spike");
        let window = std::rc::Rc::new(el.create_window(attrs).expect("建窗"));
        window.set_visible(true); // spike：直接可见（invisible 疑卡 RedrawRequested——补记三十七谜团2）

        let ctx = egui::Context::default();
        kz_app_style_install(&ctx);
        let state = EguiWinitState::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            el,
            None,
            None,
            None,
        );
        Self {
            egui_ctx: ctx,
            egui_state: Some(state),
            window: Some(window),
            surface: None,
            sb_ctx: None,
            frame: 0,
            anim_start: None,
            first_frame_at: None,
            spawn_at: std::time::Instant::now(),
            frame_times: Vec::new(),
            tex: TexTable::new(),
            last_output: None,
        }
    }
}

fn kz_app_style_install(ctx: &egui::Context) {
    // 复用主程序子集字体（中文字形光栅化一并验证）与黑白灰基调。
    let mut fonts = egui::FontDefinitions::default();
    let regular = include_bytes!("../assets/fonts/SourceHanSansSC-Regular.subset.ttf");
    let medium = include_bytes!("../assets/fonts/SourceHanSansSC-Medium.subset.ttf");
    fonts.font_data.insert(
        "kz-han".into(),
        egui::FontData::from_static(regular).into(),
    );
    fonts.font_data.insert(
        "kz-han-medium".into(),
        egui::FontData::from_static(medium).into(),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "kz-han".into());
    fonts
        .families
        .entry(egui::FontFamily::Name("medium".into()))
        .or_default()
        .push("kz-han-medium".into());
    ctx.set_fonts(fonts);
}

impl ApplicationHandler for SwApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        // softbuffer surface 需要 Rc<Window>（softbuffer 0.4 所有权模式）。
        let rc = self.window.as_ref().expect("resumed 后窗口存在").clone();
        self.sb_ctx = Some(softbuffer::Context::new(rc.clone()).expect("softbuffer ctx"));
        self.surface = Some(Surface::new(self.sb_ctx.as_ref().expect("ctx"), rc).expect("softbuffer surface"));
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let state = self.egui_state.as_mut().expect("state");
        let window = self.window.as_deref().expect("window");
        let _ = state.on_window_event(window, &event);
        if event == WindowEvent::CloseRequested {
            el.exit();
            return;
        }
        if matches!(event, WindowEvent::RedrawRequested) {
            self.draw(el);
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

impl SwApp {
    fn draw(&mut self, _el: &ActiveEventLoop) {
        self.frame += 1;
        let state = self.egui_state.as_mut().expect("state");
        let window = self.window.as_deref().expect("window");
        let t0 = std::time::Instant::now();

        // ── 输入 ──
        let raw = state.take_egui_input(window);

        // ── UI（spike：文字 + 动画进度条 + 按钮，中文字形与纹理映射一并验证）──
        let anim_start = *self.anim_start.get_or_insert(std::time::Instant::now());
        let t = anim_start.elapsed().as_secs_f32();
        let out = self.egui_ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(egui::Color32::from_rgb(244, 244, 242)))
                .show(ui, |ui| {
                    ui.heading("Karzsland 软渲染 spike —— 中文字形 ✓ 光栅化");
                    ui.label(format!("帧 {} · 本帧 {:.1} ms", self.frame, self.frame_times.last().copied().unwrap_or(0.0) * 1000.0));
                    // 常驻动画 = 帧率测量源（epoint 内置动画通道）。
                    ui.add(
                        egui::Slider::new(
                            &mut ((t * 60.0) as i32 % 100) as &mut i32,
                            0..=99,
                        )
                        .text("动画滑块（常驻重绘）"),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        for i in 0..6 {
                            ui.button(format!("功能页 {}", i));
                        }
                    });
                    // 一张「纹理位图」：用 egui::Image 画 fonts atlas 之外的位图——
                    // spike 用 egui 内置 1×1? 简化为把一张 ImageData 塞 tex_manager 测纹理路径。
                });
        });
        self.last_output = Some(out);

        // ── tessellation ──
        let out = self.last_output.take().expect("run_pass 先于 tessellate");
        apply_textures(&mut self.tex, &out.textures_delta);
        let ppp = self.egui_ctx.pixels_per_point();
        let prims = self.egui_ctx.tessellate(out.shapes, ppp);

        // ── 光栅化 → softbuffer ──
        let surface = self.surface.as_mut().expect("surface");
        let sz = window.inner_size();
        let (w, h) = (sz.width, sz.height);
        if w == 0 || h == 0 {
            return;
        }
        surface.resize(w.try_into().expect("w>0"), h.try_into().expect("h>0")).expect("resize");
        let mut buf = surface.buffer_mut().expect("buffer");
        let stride = w as usize;
        {
            let data: &mut [u32] = &mut buf;
            // 底色 #F4F4F2
            let bg = 0x00F4_F4F2u32;
            data.fill(bg);
            for prim in &prims {
                let (clip, mesh) = match &prim.primitive {
                    egui::epaint::Primitive::Mesh(m) => (&prim.clip_rect, m),
                    _ => continue,
                };
                rasterize_mesh(data, stride, w, h, clip, mesh, ppp, &self.tex);
            }
        }
        buf.present().expect("present");

        // ── 计时/取证 ──
        self.frame_times.push(t0.elapsed().as_secs_f32());
        if self.frame == 1 || self.frame % 180 == 0 {
            eprintln!("[sw心跳] frame={} 画完", self.frame);
        }
        if self.first_frame_at.is_none() {
            self.first_frame_at = Some(std::time::Instant::now());
            window.set_visible(true);
            println!(
                "[sw-spike] 首帧（spawn→可见）= {} ms",
                self.first_frame_at.unwrap().duration_since(self.spawn_at).as_millis()
            );
            let _ = std::io::stdout().flush();
        }
        if self.frame % 120 == 0 && !self.frame_times.is_empty() {
            let recent = &self.frame_times[self.frame_times.len().saturating_sub(120)..];
            let avg: f32 = recent.iter().sum::<f32>() / recent.len() as f32;
            println!(
                "[sw-spike] 近 120 帧 avg = {:.1} ms（≈{:.0} fps）",
                avg * 1000.0,
                1.0 / avg
            );
            let _ = std::io::stdout().flush();
        }
    }
}

/// TexturesDelta → 位图表（spike：全量 set/free，忽略并发 id）。
fn apply_textures(tex: &mut TexTable, delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            let img = &d.image;
            let size = (img.width() as usize, img.height() as usize);
            let rgba = match img {
                egui::ImageData::Color(c) => c
                    .pixels()
                    .iter()
                    .flat_map(|c| c.to_array())
                    .collect::<Vec<u8>>(),
                _ => continue,
            };
            // epaint 契约：pos=None = 整图替换；Some([px,py]) = 补丁，memcpy 进全尺寸图
            // （评审 P0-1：整表替换会让 atlas 变成小补丁 → 纯色 rect 采到透明 texel 全黑）。
            match d.pos {
                None => {
                    tex.insert(*id, (rgba, size.0, size.1));
                }
                Some([px, py]) => {
                    let entry = tex
                        .entry(*id)
                        .or_insert_with(|| (vec![0u8; size.0 * size.1 * 4], size.0, size.1));
                    let (buf, tw, _) = entry;
                    for row in 0..size.1 {
                        let dst = ((py as usize + row) * *tw + px as usize) * 4;
                        let src = row * size.0 * 4;
                        buf[dst..dst + size.0 * 4].copy_from_slice(&rgba[src..src + size.0 * 4]);
                    }
                }
            }
        }
    }
    for id in &delta.free {
        tex.remove(id);
    }
}

/// 一个 clipped mesh 的 CPU 光栅化（扫描线，最近邻纹理采样，src-over 预乘混合）。
fn rasterize_mesh(
    data: &mut [u32],
    stride: usize,
    sw: u32,
    sh: u32,
    clip: &egui::Rect,
    mesh: &egui::epaint::Mesh,
    ppp: f32,
    tex: &TexTable,
) {
    let verts = &mesh.vertices;
    let idx = &mesh.indices;
    let tex_bits = mesh.texture_id.clone();
    let img = tex.get(&tex_bits);

    // 纯色底（fonts atlas 等 Managed 纹理若缺席表 → 退化为白底纹理=不透明）
    for tri in idx.chunks_exact(3) {
        let (a, b, c) = (verts[tri[0] as usize], verts[tri[1] as usize], verts[tri[2] as usize]);
        raster_tri(data, stride, sw, sh, clip, a, b, c, img, ppp);
    }
}

#[allow(clippy::too_many_arguments)]
fn raster_tri(
    data: &mut [u32],
    stride: usize,
    sw: u32,
    sh: u32,
    clip: &egui::Rect,
    a: egui::epaint::Vertex,
    b: egui::epaint::Vertex,
    c: egui::epaint::Vertex,
    img: Option<&(Vec<u8>, usize, usize)>,
    ppp: f32,
) {
    // 屏幕空间（已按 ppp 缩放过的物理像素坐标）。
    let mut vs = [a, b, c];
    // Vertex.pos = 逻辑点（评审 P1-4）：光栅化在物理像素域，须 ×ppp（clip 已乘过）。
    for v in &mut vs {
        v.pos[0] *= ppp;
        v.pos[1] *= ppp;
    }
    vs.sort_by(|p, q| p.pos[1].total_cmp(&q.pos[1]));
    let (t, m, btm) = (vs[0], vs[1], vs[2]);
    let clip_x0 = (clip.min.x * ppp).max(0.0);
    let clip_y0 = (clip.min.y * ppp).max(0.0);
    let clip_x1 = (clip.max.x * ppp).min(sw as f32);
    let clip_y1 = (clip.max.y * ppp).min(sh as f32);

    let y0 = (t.pos[1].ceil().max(clip_y0) as i32).max(0);
    let y1 = (btm.pos[1].floor().min(clip_y1) as i32).min(sh as i32 - 1);
    if y0 > y1 {
        return;
    }
    let edge = |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, y: f32| -> (f32, f32, f32, f32) {
        // 返回 (x, u, v, w?) —— 线性插值 x 与 uv
        let dy = q.pos[1] - p.pos[1];
        let k = if dy.abs() < 1e-6 { 0.0 } else { (y - p.pos[1]) / dy };
        let x = p.pos[0] + (q.pos[0] - p.pos[0]) * k;
        let u = p.uv[0] + (q.uv[0] - p.uv[0]) * k;
        let v = p.uv[1] + (q.uv[1] - p.uv[1]) * k;
        (x, u, v, k)
    };
    for y in y0..=y1 {
        let yf = y as f32 + 0.5;
        if yf < t.pos[1] || yf > btm.pos[1] {
            continue;
        }
        // 长边 t→btm；短边 = yf 在 t..m 时 t→m，否则 m→btm。
        let (xl, ul, vl, _) = edge(&t, &btm, yf);
        let short = if yf < m.pos[1] { edge(&t, &m, yf) } else { edge(&m, &btm, yf) };
        let (mut xa, mut ua, mut va) = (short.0, short.1, short.2);
        let (mut xb, mut ub, mut vb) = (xl, ul, vl);
        if xa > xb {
            std::mem::swap(&mut xa, &mut xb);
            std::mem::swap(&mut ua, &mut ub);
            std::mem::swap(&mut va, &mut vb);
        }
        let x0 = (xa.ceil().max(clip_x0) as i32).max(0);
        let x1 = (xb.floor().min(clip_x1) as i32).min(sw as i32 - 1);
        if x0 > x1 {
            continue;
        }
        let span = (xb - xa).max(1e-6);
        let row = y as usize * stride;
        for x in x0..=x1 {
            let k = ((x as f32 + 0.5) - xa) / span;
            let (u, v) = (ua + (ub - ua) * k, va + (vb - va) * k);
            // 顶点色（每三角形常色近似 = 三顶点平均——文字/纯色三角足够；渐变瓦片待 S2 精化）
            let col = blend8(a.color, img, u, v, data[row + x as usize]);
            data[row + x as usize] = col;
        }
    }
}

/// egui 标准混合：src = 顶点色 × 纹理色（分量乘，均预乘）；out = src + dst×(1−src.a)。
fn blend8(
    vertex: egui::Color32,
    img: Option<&(Vec<u8>, usize, usize)>,
    u: f32,
    v: f32,
    dst: u32,
) -> u32 {
    let (mut sr, mut sg, mut sb, mut sa) = (
        vertex.r() as u32,
        vertex.g() as u32,
        vertex.b() as u32,
        vertex.a() as u32,
    );
    if let Some((px, tw, th)) = img {
        let tu = (u.clamp(0.0, 1.0) * (*tw as f32)).floor() as isize;
        let tv = (v.clamp(0.0, 1.0) * (*th as f32)).floor() as isize;
        let xi = tu.clamp(0, *tw as isize - 1) as usize;
        let yi = tv.clamp(0, *th as isize - 1) as usize;
        let off = (yi * *tw + xi) * 4;
        let p = &px[off..off + 4];
        sr = sr * p[0] as u32 / 255;
        sg = sg * p[1] as u32 / 255;
        sb = sb * p[2] as u32 / 255;
        sa = sa * p[3] as u32 / 255;
    }
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let inv = 255 - sa;
    let r = (sr + dr * inv / 255).min(255);
    let g = (sg + dg * inv / 255).min(255);
    let b = (sb + db * inv / 255).min(255);
    (255 << 24) | (r << 16) | (g << 8) | b
}

/// S0 spike 入口（main.rs "swtest" 子命令调用）。
/// # Errors
/// 事件循环建立失败。
pub fn run_swtest() -> Result<(), winit::error::EventLoopError> {
    let el = EventLoop::builder().build()?;
    let mut app = SwAppPlaceholder::default();
    el.run_app(&mut app)
}

/// 借壳：SwApp 需要 el 才能构造，ApplicationHandler 里的 resumed 里真正建。
#[derive(Default)]
struct SwAppPlaceholder(std::option::Option<SwApp>);

impl ApplicationHandler for SwAppPlaceholder {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let mut app = SwApp::new(el);
        app.resumed(el);
        self.0 = Some(app);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if let Some(app) = self.0.as_mut() {
            app.window_event(el, id, ev);
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(app) = self.0.as_mut() {
            app.about_to_wait(el);
        }
    }
}
