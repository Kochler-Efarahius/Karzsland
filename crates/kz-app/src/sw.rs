//! 软渲染主路径（唯一渲染后端，决策 #66：S0 spike 三数字通过 → S1 真机迁移 →
//! 删 glow/eframe 执行）：winit + egui-winit + softbuffer（GDI BitBlt）驱动
//! **真实 App**——构造走 `app::build_app_ctx`，与 kittest 同一份渲染路径；
//! 光栅化器自写（egui tessellation 输出 → CPU 扫描线 → present）。
//!
//! 事件驱动：egui `set_request_repaint_callback` → EventLoopProxy → 立即
//! request_redraw 或 ControlFlow::WaitUntil——无输入无动画时事件循环睡眠（省电，
//! 实测静置 5s 帧数 = 1）。IME / 光标 / 剪贴板 = `handle_platform_output` 出口。
//! 四数字（release，落首页全载口径）：首帧 112ms / 私有 76MB / 静止零重绘 ✓
//! （exe 体积删 glow 后复测）。

use rayon::prelude::*;
use std::io::Write;
use std::sync::atomic::Ordering;
use std::time::Instant;

use egui_winit::State as EguiWinitState;
use softbuffer::Surface;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

/// egui 纹理像素表（TexturesDelta 应用目标）：TextureId → RGBA8 预乘位图。
type TexTable = std::collections::HashMap<egui::TextureId, (Vec<u8>, usize, usize)>;

/// S3 裁剪统计（bbox 早退命中率——量化墙场景无效功削减；报表在 KARZS_FPS 下打）。
/// mesh 级在 root-clip（全屏）场景天然不触发，主力 = 三角级早退。
static MESH_TOTAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MESH_SKIPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static TRI_TOTAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static TRI_SKIPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// KARZS_FPS 诊断：每帧 mesh 数 / 三角总数（tess 输出规模——定位巨型 mesh）。
static FRAME_MESHES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static FRAME_TRIS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// 一次性 mesh 明细（第 30 帧 dump 像素贡献 top10：bbox / clip / 纹理 / 三角数）。
static MESH_DETAIL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static MESH_DETAIL_FRAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// KARZS_FPS 诊断：每帧实际扫描像素数（覆盖率定位巨型三角形）。
static FRAME_PIXELS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// egui 重绘请求 → 事件循环唤醒（set_request_repaint_callback 的线程侧出口）。
#[derive(Debug)]
enum SwEvent {
    /// delay = 0 立即重绘；> 0 到点再画（about_to_wait 转 WaitUntil）。
    Repaint(std::time::Duration),
}

/// 单窗软渲染宿主：真实 App + egui-winit 输入桥 + 自写光栅化器。
struct SwApp {
    app: crate::app::App,
    egui_ctx: egui::Context,
    egui_state: EguiWinitState,
    window: std::rc::Rc<Window>,
    surface: Surface<std::rc::Rc<Window>, std::rc::Rc<Window>>,
    /// 视口命令处理目标（eframe Viewport 同款自持——process_viewport_commands 写入）。
    viewport_info: egui::ViewportInfo,
    tex: TexTable,
    painted_once: bool,
    exited: bool,
    /// request_repaint_after 的到点时刻（>0 delay 走 WaitUntil 而非忙等）。
    next_repaint: Option<std::time::Instant>,
    spawn_at: Instant,
    /// S3 帧耗时统计（KARZS_FPS=1 启用）：每 30 帧打印平均帧时间（M-19 动效 ~32 帧、dev-shot 70 帧均可出报）——真 App 无常驻
    /// 动画（静止零重绘），动效期帧率口径 = dev-shot 70 帧连续重绘窗口实测。
    fps_log: bool,
    frame_ms_sum: f32,
    frame_ms_n: u32,
    /// 帧分段耗时累计（KARZS_FPS 报表口径）：ui = 布局+绘制指令；tex = TexturesDelta
    /// 应用；tess = tessellation；mesh = 清屏+扫描线；present = GDI BitBlt。
    seg: FrameSeg,
}

#[derive(Default)]
struct FrameSeg {
    ui: f32,
    tex: f32,
    tess: f32,
    mesh: f32,
    present: f32,
}

impl SwApp {
    fn new(
        el: &ActiveEventLoop,
        proxy: winit::event_loop::EventLoopProxy<SwEvent>,
        data: kz_core::OfficialData,
        report: Option<kz_store::OpenReport>,
    ) -> Self {
        // 渲染器就绪前窗口不显示（决策 #48 黑屏纪律）：App 首帧 Visible(true) 命令弹出。
        let attrs = Window::default_attributes()
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0))
            .with_title("Karzsland 卡兹大陆")
            .with_visible(false);
        let window = std::rc::Rc::new(el.create_window(attrs).expect("建窗"));
        // #55④ 初始窗高钳制：建窗后、显示前改尺寸无闪烁（app.rs 首帧旧 InnerSize 块已迁来）。
        clamp_initial_height(&window);

        let egui_ctx = egui::Context::default();
        crate::style::install(&egui_ctx, crate::app::dev_fonts());
        // egui 重绘请求 → 事件循环（动画 / request_repaint_after / 页面纹理加载全走
        // 这条）；egui 只在「delay 变小」时回调，不会重复唤醒。
        // proxy 由 run_swtest 从 EventLoop 侧建好传入（ActiveEventLoop 无 create_proxy）。
        egui_ctx.set_request_repaint_callback(move |info| {
            let _ = proxy.send_event(SwEvent::Repaint(info.delay));
        });

        // 真实 App：bin 同款构造（state.json 启动落点 + 全量预热启动屏）。
        let st = crate::state::AppState::load(&crate::state::AppState::state_path());
        // T26：用户库句柄进 App（T27 卡组页起用）；坏库自愈提示首帧转 toast。
        let (store, recovery) = match report {
            Some(r) => {
                let recovery = r
                    .recovered_from
                    .is_some()
                    .then(|| "用户库损坏，已自动从安全副本恢复".to_string());
                (Some(r.store), recovery)
            }
            None => (None, None),
        };
        let mut app = crate::app::build_app_ctx(&egui_ctx, data, true, None, st, store);
        app.startup_recovery = recovery;

        let egui_state = EguiWinitState::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            el,
            None,
            None,
            None,
        );
        let sb_ctx = softbuffer::Context::new(window.clone()).expect("softbuffer ctx");
        let surface = Surface::new(&sb_ctx, window.clone()).expect("softbuffer surface");

        Self {
            app,
            egui_ctx,
            egui_state,
            window,
            surface,
            viewport_info: Default::default(),
            tex: TexTable::new(),
            painted_once: false,
            fps_log: std::env::var_os("KARZS_FPS").is_some(),
            frame_ms_sum: 0.0,
            frame_ms_n: 0,
            seg: FrameSeg::default(),
            exited: false,
            next_repaint: None,
            spawn_at: Instant::now(),
        }
    }

    /// 退出：落盘一次（幂等闸）→ 事件循环退出。
    fn exit(&mut self, el: &ActiveEventLoop) {
        if self.exited {
            return;
        }
        self.exited = true;
        // KARZS_FPS=1：退出时 flush 全程累计（动效期帧数占主导——静置零重绘不掺水），
        // 补 60 帧窗口打不满的场景（release 入场动效 ~40 帧即回静止）。
        if self.fps_log && self.frame_ms_n > 0 {
            println!(
                "[sw-fps] 全程 {} 帧平均 = {:.1} ms（≈{:.0} fps）",
                self.frame_ms_n,
                self.frame_ms_sum / self.frame_ms_n as f32,
                1000.0 * self.frame_ms_n as f32 / self.frame_ms_sum
            );
            let _ = std::io::stdout().flush();
        }
        self.app.save_on_exit();
        el.exit();
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let t0 = Instant::now();
        // 取证句柄每帧喂入（F11 / KARZS_DEV_SHOT 用；双门 cfg 与 dev_shot 模块一致）。
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        {
            self.app.window_hwnd = window_hwnd(&self.window);
        }

        // ── 输入 + UI（真实 App：与 bin/kittest 同一份渲染路径）──
        let mut raw = self.egui_state.take_egui_input(&self.window);
        // KARZS_FPS 测量钩子：每帧交替方向注入滚轮 → 首页吸附动画反向打断重定向
        // （#57 语义）永不结束 → 30 帧窗口 = 纯动画期帧率口径（自动化可测）。必须
        // 每帧注入：静止 = 无帧 = 帧内注入永不发生（首帧起爆后动画自持）。
        if self.fps_log {
            let dir = if self.frame_ms_n.is_multiple_of(2) {
                -50.0
            } else {
                50.0
            };
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dir),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Default::default(),
            });
        }
        let seg_t0 = Instant::now();
        let mut out = self.egui_ctx.run_ui(raw, |ui| self.app.ui(ui));
        self.seg.ui += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 平台输出：光标 / 剪贴板 / OpenUrl / IME（评审 P3-8：IME 中文输入出口）──
        self.egui_state.handle_platform_output_with_event_loop(
            &self.window,
            el,
            out.platform_output,
        );

        // ── 纹理（epaint 契约：绘制前应用 set / free，含 atlas 局部补丁语义）──
        let seg_t0 = Instant::now();
        apply_textures(&mut self.tex, &out.textures_delta);
        // 已应用 → 显式 clear 免 Drop 的 debug_assert 误报（release 静默、debug panic；
        // S0 未暴露是因为 spike 只跑 release——eframe 同款纪律）。
        out.textures_delta.clear();
        self.seg.tex += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 视口命令（App 用到的全集：Visible / InnerSize 钳制 / OuterPosition / Close）──
        if let Some(vo) = out.viewport_output.get(&egui::ViewportId::ROOT) {
            let mut actions = Vec::new(); // Copy/Paste/Screenshot 本 App 不发，落地即弃
            egui_winit::process_viewport_commands(
                &self.egui_ctx,
                &mut self.viewport_info,
                vo.commands.clone(),
                &self.window,
                &mut actions,
            );
        }
        if self
            .viewport_info
            .events
            .contains(&egui::ViewportEvent::Close)
        {
            self.viewport_info.events.clear();
            self.exit(el);
            return;
        }
        self.viewport_info.events.clear();

        // ── 光栅化 → softbuffer present ──
        let sz = self.window.inner_size();
        let (w, h) = (sz.width, sz.height);
        if w == 0 || h == 0 {
            return;
        }
        let ppp = out.pixels_per_point;
        let seg_t0 = Instant::now();
        let prims = self.egui_ctx.tessellate(out.shapes, ppp);
        self.seg.tess += seg_t0.elapsed().as_secs_f32() * 1000.0;
        self.surface
            .resize(w.try_into().expect("w>0"), h.try_into().expect("h>0"))
            .expect("resize");
        let mut buf = self.surface.buffer_mut().expect("buffer");
        let stride = w as usize;
        {
            let data: &mut [u32] = &mut buf;
            // 清屏色沿用原 clear_color 语义（X5 纸底）；最高字节必须 0（P1-5）。
            let bg = crate::style::BG;
            let bg_bits = ((bg.r() as u32) << 16) | ((bg.g() as u32) << 8) | bg.b() as u32;
            let seg_t0 = Instant::now();
            data.fill(bg_bits);
            // 行带并行（rayon，报备理由见 Cargo.toml）：每带独立光栅化全部 mesh——
            // src-over 逐像素独立无跨界混合，带间零同步；带外三角被 bbox 早退砍。
            let n_bands = rayon::current_num_threads().clamp(1, 16);
            let band = (h as usize).div_ceil(n_bands);
            let bands: Vec<&mut [u32]> = data.chunks_mut(band * stride).collect();
            bands
                .into_par_iter()
                .enumerate()
                .for_each(|(bi, band_slice)| {
                    let y_off = (bi * band) as i32;
                    let band_h = (band_slice.len() / stride) as u32;
                    for prim in &prims {
                        let (clip, mesh) = match &prim.primitive {
                            egui::epaint::Primitive::Mesh(m) => (&prim.clip_rect, m),
                            _ => continue,
                        };
                        FRAME_MESHES.fetch_add(1, Ordering::Relaxed);
                        FRAME_TRIS.fetch_add(mesh.indices.len() / 3, Ordering::Relaxed);
                        rasterize_mesh(
                            band_slice, stride, w, band_h, clip, mesh, ppp, &self.tex, y_off, h,
                        );
                    }
                });
            self.seg.mesh += seg_t0.elapsed().as_secs_f32() * 1000.0;
        }
        let seg_t0 = Instant::now();
        buf.present().expect("present");
        self.seg.present += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 帧耗时统计（KARZS_FPS=1：每 120 帧平均，测动效期光栅化帧率口径）──
        if self.fps_log {
            self.frame_ms_sum += t0.elapsed().as_secs_f32() * 1000.0;
            self.frame_ms_n += 1;
            if self.frame_ms_n >= 30 {
                let dumped = MESH_DETAIL_FRAME.swap(0, Ordering::Relaxed);
                let details = std::mem::take(&mut *MESH_DETAIL.lock().unwrap());
                if dumped == 0 {
                    MESH_DETAIL_FRAME.store(1, Ordering::Relaxed);
                } else {
                    let mut sorted = details;
                    sorted.sort_by_key(|d| {
                        std::cmp::Reverse(
                            d.split_once("px=")
                                .unwrap()
                                .1
                                .split(' ')
                                .next()
                                .unwrap()
                                .parse::<usize>()
                                .unwrap_or(0),
                        )
                    });
                    for (i, d) in sorted.iter().take(8).enumerate() {
                        println!("[sw-mesh{}] {d}", i + 1);
                    }
                    println!("[sw-mesh] 共 {} 个有像素 mesh，以上 top8", sorted.len());
                    let _ = std::io::stdout().flush();
                }
                let (m_total, m_skip) = (
                    MESH_TOTAL.swap(0, Ordering::Relaxed),
                    MESH_SKIPPED.swap(0, Ordering::Relaxed),
                );
                let (t_total, t_skip) = (
                    TRI_TOTAL.swap(0, Ordering::Relaxed),
                    TRI_SKIPPED.swap(0, Ordering::Relaxed),
                );
                let meshes = FRAME_MESHES.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let tris = FRAME_TRIS.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let px = FRAME_PIXELS.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let pct = |a: usize, b: usize| {
                    if b > 0 {
                        a as f64 / b as f64 * 100.0
                    } else {
                        0.0
                    }
                };
                let n = self.frame_ms_n as f32;
                let scroll = self.app.home.scroll;
                println!(
                    "[sw-fps] 近 {} 帧平均 = {:.1} ms（≈{:.0} fps，scroll={:.0}）| 分段 ui {:.1} tex {:.1} tess {:.1} mesh {:.1} present {:.1} | mesh/帧 {} 三角/帧 {} 像素/帧 {} mesh 裁剪 {:.0}% 三角裁剪 {:.0}%",
                    self.frame_ms_n,
                    self.frame_ms_sum / n,
                    1000.0 * n / self.frame_ms_sum,
                    scroll,
                    self.seg.ui / n,
                    self.seg.tex / n,
                    self.seg.tess / n,
                    self.seg.mesh / n,
                    self.seg.present / n,
                    meshes,
                    tris,
                    px,
                    pct(m_skip, m_total),
                    pct(t_skip, t_total),
                );
                let _ = std::io::stdout().flush();
                self.frame_ms_sum = 0.0;
                self.frame_ms_n = 0;
                self.seg = FrameSeg::default();
            }
        }

        // ── 首帧计时（S0 口径延续：spawn → 首绘完成）──
        if !self.painted_once {
            self.painted_once = true;
            println!(
                "[sw] 首帧（spawn→首绘完成）= {} ms",
                self.spawn_at.elapsed().as_millis()
            );
            let _ = std::io::stdout().flush();
        }
    }
}

/// ApplicationHandler 壳：SwApp 需要 ActiveEventLoop 才能建窗（resumed 时真正构造）。
struct SwHost {
    app: Option<SwApp>,
    proxy: winit::event_loop::EventLoopProxy<SwEvent>,
    /// main.rs 加载好的官方数据（resumed 时 take 给 SwApp——避免双份加载）。
    data: Option<kz_core::OfficialData>,
    /// main.rs 开好的用户库（T26；开库失败降级为 None——卡组功能缺失但界面可用）。
    report: Option<kz_store::OpenReport>,
}

impl ApplicationHandler<SwEvent> for SwHost {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let data = self
            .data
            .take()
            .expect("官方数据未传入（run 的 data 参数）");
        let report = self.report.take();
        let app = SwApp::new(el, self.proxy.clone(), data, report);
        // 隐藏窗不收 RedrawRequested（Windows，eframe #5229 同款）——首绘由
        // about_to_wait 补画；首帧 App 发 Visible(true) 弹窗后走正常事件驱动。
        app.window.request_redraw();
        self.app = Some(app);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(a) = self.app.as_mut() else { return };
        let resp = a.egui_state.on_window_event(&a.window, &event);
        match event {
            WindowEvent::CloseRequested => a.exit(el),
            WindowEvent::RedrawRequested => a.draw(el),
            _ => {}
        }
        if resp.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            a.window.request_redraw();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: SwEvent) {
        let Some(a) = self.app.as_mut() else { return };
        match ev {
            SwEvent::Repaint(d) if d.is_zero() => a.window.request_redraw(),
            SwEvent::Repaint(d) => {
                let t = std::time::Instant::now() + d;
                a.next_repaint = Some(t);
                el.set_control_flow(ControlFlow::WaitUntil(t));
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(a) = self.app.as_mut() else { return };
        // 到点的延时重绘（request_repaint_after：perf 报表 / tooltip 等）。
        if let Some(t) = a.next_repaint {
            if std::time::Instant::now() >= t {
                a.next_repaint = None;
                el.set_control_flow(ControlFlow::Wait);
                a.window.request_redraw();
            } else {
                // 显式复位（eframe #8326：WaitUntil 消费后不还原会转成忙转）。
                el.set_control_flow(ControlFlow::WaitUntil(t));
            }
            return;
        }
        // 隐藏窗首绘补画：Windows 不给隐藏窗发 RedrawRequested（eframe #5229），
        // 直接画——首帧 App 发 Visible(true)，命令处理后弹出。
        if !a.painted_once && !a.window.is_visible().unwrap_or(true) {
            a.draw(el);
        }
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        // 退出兜底：CloseRequested / ViewportCommand::Close 已过 exit() 幂等闸，
        // 这里只防事件循环被外部打断时漏存 state.json。
        if let Some(a) = self.app.as_mut() {
            if !a.exited {
                a.exited = true;
                a.app.save_on_exit();
            }
        }
    }
}

/// sw 主路径入口（唯一渲染后端，决策 #66；main.rs 直接调用）。
/// # Errors
/// 事件循环建立失败。
pub fn run(
    data: kz_core::OfficialData,
    report: Option<kz_store::OpenReport>,
) -> Result<(), winit::error::EventLoopError> {
    let el = EventLoop::<SwEvent>::with_user_event().build()?;
    let proxy = el.create_proxy();
    let mut host = SwHost {
        app: None,
        proxy,
        data: Some(data),
        report,
    };
    el.run_app(&mut host)
}

// ── #55④ 窗口初始高钳制（2026-12-13 口径修正）──
// 旧口径「首帧 InnerSize(屏逻辑高 − 40)」的缺陷：−40 只算任务栏没算标题栏/边框装饰，
// 1.25 缩放下外框 862 > 工作区 825.6，底边被任务栏盖 ≈36 逻辑像素（补记六十五真机截图
// 实证，且 release 无窗口句柄可校验）。现口径 = **窗口外框总高 ≤ 主屏工作区**：
// 建窗后、显示前用 winit 真值（outer − inner = 装饰）算目标客户区，无写死余量；
// 非 Windows 不钳（原口径同）。

/// 钳制算术（纯函数供测试）：目标客户区高 = 工作区 − 装饰，宽不动，600 逻辑下限。
fn clamp_target_inner_h(work_h: u32, frame_delta: u32, cur_w: u32, scale: f64) -> (u32, u32) {
    let min_px = (600.0 * scale) as u32;
    let target = work_h.saturating_sub(frame_delta).max(min_px);
    (cur_w.max(1), target)
}

/// 建窗后、显示前调用：外框超工作区才钳高（大屏 900 放得下的常态不动）；
/// 位置一律归位工作区内居中——OS 默认落点可能压任务栏（本机实测底缘超出 32 物理 px）。
fn clamp_initial_height(window: &Window) {
    let Some((wl, wt, wr, wb)) = work_area_px() else {
        return;
    };
    let (ww, wh) = ((wr - wl) as u32, (wb - wt) as u32);
    let outer = window.outer_size();
    let inner = window.inner_size();
    let delta = outer.height.saturating_sub(inner.height);
    if outer.height > wh {
        let (w, h) = clamp_target_inner_h(wh, delta, inner.width, window.scale_factor());
        println!(
            "[kz] 窗口初始高钳制：外框 {}px > 工作区 {}px → 客户区 {}px（#55④）",
            outer.height, wh, h
        );
        // winit 0.30：set_inner_size 更名 request_inner_size（窗口线程上同步生效）。
        let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
    }
    // 居中用最终外框尺寸（钳高生效后再读一次）。
    let outer = window.outer_size();
    let x = wl + (ww as i32 - outer.width as i32).max(0) / 2;
    let y = wt + (wh as i32 - outer.height as i32).max(0) / 2;
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}

/// 主屏工作区 rect（SPI_GETWORKAREA，任务栏已扣除，物理像素）。
/// 非 Windows / 调用失败 → None 不钳不挪。
#[cfg(target_os = "windows")]
fn work_area_px() -> Option<(i32, i32, i32, i32)> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    let mut rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut Rect as *mut core::ffi::c_void,
            0,
        )
    };
    (ok != 0 && rect.bottom > rect.top).then_some((rect.left, rect.top, rect.right, rect.bottom))
}

#[cfg(target_os = "windows")]
const SPI_GETWORKAREA: u32 = 0x0030; // SystemParametersInfoW action

#[cfg(target_os = "windows")]
extern "system" {
    fn SystemParametersInfoW(
        action: u32,
        uiparam: u32,
        pvparam: *mut core::ffi::c_void,
        finit: u32,
    ) -> i32;
}

/// winit Window → Win32 HWND（取证双后端共用，dev-shot 双门编译）。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
fn window_hwnd(w: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = w.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
        _ => None,
    }
}

/// TexturesDelta → 位图表（全量 set/free + atlas 局部补丁 memcpy，评审 P0-1 语义）。
fn apply_textures(tex: &mut TexTable, delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            let img = &d.image;
            let size = (img.width(), img.height());
            let rgba = match img {
                // ImageData 0.38 仅 Color 一个变体（epaint image.rs），穷尽匹配无 wildcard。
                egui::ImageData::Color(c) => c
                    .pixels()
                    .iter()
                    .flat_map(|c| c.to_array())
                    .collect::<Vec<u8>>(),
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
                        let dst = ((py + row) * *tw + px) * 4;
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
#[allow(clippy::too_many_arguments)]
fn rasterize_mesh(
    data: &mut [u32],
    stride: usize,
    sw: u32,
    sh: u32,
    clip: &egui::Rect,
    mesh: &egui::epaint::Mesh,
    ppp: f32,
    tex: &TexTable,
    y_off: i32,
    h_full: u32,
) {
    // 坐标域约定：clip 入参 = 逻辑屏域；sh = 带高；h_full = 全屏高。
    // 内部把 clip ∩ 带 ∩ 屏幕换算成「物理带域」传 raster_tri——bbox/clip/顶点
    // 三处同域，早退与扫描才正确（首版 clip.max.y 被误钳到带高 → 可见内容被砍）。
    let verts = &mesh.vertices;
    let idx = &mesh.indices;
    let tex_bits = mesh.texture_id;
    let img = tex.get(&tex_bits);
    MESH_TOTAL.fetch_add(1, Ordering::Relaxed);
    let dump = MESH_DETAIL_FRAME.load(Ordering::Relaxed) > 0;
    let px_before = if dump {
        FRAME_PIXELS.load(Ordering::Relaxed)
    } else {
        0
    };

    // mesh 级 bbox 早退（S3）：与 clip×屏幕交集不相交的 mesh 整个跳过——首页墙
    // 120 瓦片多数在视口外，全屏重光栅化的最大无效功（41fps 的主要去向）。
    let (mut bx0, mut by0, mut bx1, mut by1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for v in verts {
        let (x, y) = (v.pos[0] * ppp, v.pos[1] * ppp);
        bx0 = bx0.min(x);
        by0 = by0.min(y);
        bx1 = bx1.max(x);
        by1 = by1.max(y);
    }
    let cx0 = (clip.min.x * ppp).max(0.0);
    let cx1 = (clip.max.x * ppp).min(sw as f32);
    // clip ∩ 带 ∩ 屏幕（屏域物理坐标）。
    let cy0s = (clip.min.y * ppp).max(0.0).max(y_off as f32);
    let cy1s = (clip.max.y * ppp)
        .min(h_full as f32)
        .min(y_off as f32 + sh as f32);
    // 空区间（含首页固定视口墙的屏外 clip / 带外区间）→ 整 mesh 跳过。
    if cx0 > cx1 || cy0s > cy1s {
        MESH_SKIPPED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    if bx1 < cx0 || bx0 > cx1 || by1 < cy0s || by0 > cy1s {
        MESH_SKIPPED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    // 物理带域 clip（raster_tri 直接用；y 已减带顶，x 保持物理）。
    let phys_clip = egui::Rect::from_min_max(
        egui::pos2(cx0, cy0s - y_off as f32),
        egui::pos2(cx1, cy1s - y_off as f32),
    );

    // 纯色底（fonts atlas 等 Managed 纹理若缺席表 → 退化为白底纹理=不透明）
    for [i0, i1, i2] in idx.as_chunks::<3>().0 {
        let (a, b, c) = (
            verts[*i0 as usize],
            verts[*i1 as usize],
            verts[*i2 as usize],
        );
        raster_tri(data, stride, sw, sh, &phys_clip, a, b, c, img, ppp, y_off);
    }
    if dump {
        let px = FRAME_PIXELS.load(Ordering::Relaxed) - px_before;
        if px > 0 {
            let detail = format!(
                "px={:>9} tri={:>5} tex={} texsize={} clip=({:.0},{:.0})-({:.0},{:.0}) bbox=({:.0},{:.0})-({:.0},{:.0})",
                px,
                mesh.indices.len() / 3,
                img.is_some(),
                img.map_or("-".to_owned(), |(_, w, h)| format!("{w}x{h}")),
                clip.min.x, clip.min.y, clip.max.x, clip.max.y,
                bx0 / ppp, by0 / ppp, bx1 / ppp, by1 / ppp,
            );
            MESH_DETAIL.lock().unwrap().push(detail);
        }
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
    y_off: i32,
) {
    // 物理带域坐标：顶点 ×ppp 后立即减带顶（bbox/扫描全带域一致）。
    let mut vs = [a, b, c];
    // Vertex.pos = 逻辑点（评审 P1-4）：光栅化在物理像素域，须 ×ppp。
    for v in &mut vs {
        v.pos[0] *= ppp;
        v.pos[1] = v.pos[1] * ppp - y_off as f32;
    }
    // 三角级 bbox 早退：clip 已是物理带域（rasterize_mesh 换算好）。
    let cx0 = clip.min.x.max(0.0);
    let cy0 = clip.min.y.max(0.0);
    let cx1 = clip.max.x.min(sw as f32);
    let cy1 = clip.max.y.min(sh as f32);
    let (tx0, ty0, tx1, ty1) = (
        vs[0].pos[0].min(vs[1].pos[0]).min(vs[2].pos[0]),
        vs[0].pos[1].min(vs[1].pos[1]).min(vs[2].pos[1]),
        vs[0].pos[0].max(vs[1].pos[0]).max(vs[2].pos[0]),
        vs[0].pos[1].max(vs[1].pos[1]).max(vs[2].pos[1]),
    );
    if tx1 < cx0 || tx0 > cx1 || ty1 < cy0 || ty0 > cy1 {
        TRI_SKIPPED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    TRI_TOTAL.fetch_add(1, Ordering::Relaxed);
    let mut pixel_cover = 0usize;
    vs.sort_by(|p, q| p.pos[1].total_cmp(&q.pos[1]));
    let (t, m, btm) = (vs[0], vs[1], vs[2]);
    // clip 值已在 bbox 早退处算好（cx0..cy1）。

    let y0 = (t.pos[1].ceil().max(cy0) as i32).max(0);
    let y1 = (btm.pos[1].floor().min(cy1) as i32).min(sh as i32 - 1);
    if y0 > y1 {
        return;
    }
    // 轻量边插值（纯色分支专用）：只算 x。
    let edge_x = |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, y: f32| -> f32 {
        let dy = q.pos[1] - p.pos[1];
        let k = if dy.abs() < 1e-6 {
            0.0
        } else {
            (y - p.pos[1]) / dy
        };
        p.pos[0] + (q.pos[0] - p.pos[0]) * k
    };

    // ── 纯色快速路径（60fps 方案①）：三顶点同色 + 常量采样 → 跳过 uv/色插值与
    // 采样循环（过绘大头 = 全屏纯色层/罩/底，这条路径决定帧率）。
    // 常量采样判定：无纹理（=白 texel），或三顶点 uv 全同（epaint 0.38 白 texel
    // 并入 fonts atlas——纯色 rect 的 uv 恒指向同一 texel，读一次即常量；
    // 1×1 纹理任意 uv 亦然）。α=255 → 整行 fill（memset 级）；α<255 → 行内
    // 常量 src-over（blend8 None 路径 ~10 条指令 vs 全路径 40 条）。
    let const_texel: Option<[u8; 4]> = match img {
        None => Some([255, 255, 255, 255]),
        Some((px, tw, th)) if a.uv == b.uv && b.uv == c.uv => {
            let tu = ((a.uv[0].clamp(0.0, 1.0) * *tw as f32).floor() as usize).min(*tw - 1);
            let tv = ((a.uv[1].clamp(0.0, 1.0) * *th as f32).floor() as usize).min(*th - 1);
            let off = (tv * *tw + tu) * 4;
            Some([px[off], px[off + 1], px[off + 2], px[off + 3]])
        }
        Some(_) => None,
    };
    if let Some(texel) = const_texel {
        if a.color == b.color && b.color == c.color {
            let col = [
                (a.color.r() as u32 * texel[0] as u32 / 255),
                (a.color.g() as u32 * texel[1] as u32 / 255),
                (a.color.b() as u32 * texel[2] as u32 / 255),
                (a.color.a() as u32 * texel[3] as u32 / 255),
            ];
            for y in y0..=y1 {
                let yf = y as f32 + 0.5;
                if yf < t.pos[1] || yf > btm.pos[1] {
                    continue;
                }
                let xl = edge_x(&t, &btm, yf);
                let xr = if yf < m.pos[1] {
                    edge_x(&t, &m, yf)
                } else {
                    edge_x(&m, &btm, yf)
                };
                let (mut xa, mut xb) = (xl, xr);
                if xa > xb {
                    std::mem::swap(&mut xa, &mut xb);
                }
                let x0 = (xa.ceil().max(cx0) as i32).max(0);
                let x1 = (xb.floor().min(cx1) as i32).min(sw as i32 - 1);
                if x0 > x1 {
                    continue;
                }
                let row = y as usize * stride;
                pixel_cover += (x1 - x0 + 1) as usize;
                if col[3] == 255 {
                    // 不透明：整行覆盖同值。
                    let bits = (255 << 24) | (col[0] << 16) | (col[1] << 8) | col[2];
                    data[row + x0 as usize..=row + x1 as usize].fill(bits);
                } else {
                    for x in x0..=x1 {
                        let i = row + x as usize;
                        data[i] = blend8(col, None, 0.0, 0.0, data[i]);
                    }
                }
            }
            FRAME_PIXELS.fetch_add(pixel_cover, Ordering::Relaxed);
            return;
        }
    }

    // ── 渐变/纹理路径（60fps 方案②：行内增量递推替代逐像素除法与 lerp 乘法）。
    let edge =
        |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, y: f32| -> (f32, f32, f32, [f32; 4]) {
            // 返回 (x, u, v, 顶点色)——线性插值 x / uv / color（P2-6 重心插值：
            // 渐变与整页透明度不再用单顶点近似，M-01 淡入与渐变瓦片正确）。
            let dy = q.pos[1] - p.pos[1];
            let k = if dy.abs() < 1e-6 {
                0.0
            } else {
                (y - p.pos[1]) / dy
            };
            let x = p.pos[0] + (q.pos[0] - p.pos[0]) * k;
            let u = p.uv[0] + (q.uv[0] - p.uv[0]) * k;
            let v = p.uv[1] + (q.uv[1] - p.uv[1]) * k;
            let pc = [
                p.color.r() as f32,
                p.color.g() as f32,
                p.color.b() as f32,
                p.color.a() as f32,
            ];
            let qc = [
                q.color.r() as f32,
                q.color.g() as f32,
                q.color.b() as f32,
                q.color.a() as f32,
            ];
            let col = [
                pc[0] + (qc[0] - pc[0]) * k,
                pc[1] + (qc[1] - pc[1]) * k,
                pc[2] + (qc[2] - pc[2]) * k,
                pc[3] + (qc[3] - pc[3]) * k,
            ];
            (x, u, v, col)
        };
    for y in y0..=y1 {
        let yf = y as f32 + 0.5;
        if yf < t.pos[1] || yf > btm.pos[1] {
            continue;
        }
        // 长边 t→btm；短边 = yf 在 t..m 时 t→m，否则 m→btm。
        let (xl, ul, vl, cl) = edge(&t, &btm, yf);
        let short = if yf < m.pos[1] {
            edge(&t, &m, yf)
        } else {
            edge(&m, &btm, yf)
        };
        let (mut xa, mut ua, mut va, mut ca) = (short.0, short.1, short.2, short.3);
        let (mut xb, mut ub, mut vb, mut cb) = (xl, ul, vl, cl);
        if xa > xb {
            std::mem::swap(&mut xa, &mut xb);
            std::mem::swap(&mut ua, &mut ub);
            std::mem::swap(&mut va, &mut vb);
            std::mem::swap(&mut ca, &mut cb);
        }
        let x0 = (xa.ceil().max(cx0) as i32).max(0);
        let x1 = (xb.floor().min(cx1) as i32).min(sw as i32 - 1);
        if x0 > x1 {
            continue;
        }
        let span = (xb - xa).max(1e-6);
        let row = y as usize * stride;
        pixel_cover += (x1 - x0 + 1) as usize;
        // 行内增量递推：行首算一次起点值，逐像素 +d（省 k 除法与 6 次 lerp 乘法；
        // f32 累加误差 ~1e-4，颜色 ±1 不可见）。
        let inv = 1.0 / span;
        let dk = (x0 as f32 + 0.5) - xa;
        let du = (ub - ua) * inv;
        let dv = (vb - va) * inv;
        let (mut uu, mut vv) = (ua + (ub - ua) * dk * inv, va + (vb - va) * dk * inv);
        let mut c = [
            ca[0] + (cb[0] - ca[0]) * dk * inv,
            ca[1] + (cb[1] - ca[1]) * dk * inv,
            ca[2] + (cb[2] - ca[2]) * dk * inv,
            ca[3] + (cb[3] - ca[3]) * dk * inv,
        ];
        let dcl = [
            (cb[0] - ca[0]) * inv,
            (cb[1] - ca[1]) * inv,
            (cb[2] - ca[2]) * inv,
            (cb[3] - ca[3]) * inv,
        ];
        for x in x0..=x1 {
            let cc = [
                ((c[0] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[1] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[2] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[3] + 0.5).clamp(0.0, 255.0)) as u32,
            ];
            data[row + x as usize] = blend8(cc, img, uu, vv, data[row + x as usize]);
            uu += du;
            vv += dv;
            c[0] += dcl[0];
            c[1] += dcl[1];
            c[2] += dcl[2];
            c[3] += dcl[3];
        }
    }
    FRAME_PIXELS.fetch_add(pixel_cover, Ordering::Relaxed);
}

/// egui 标准混合：src = 顶点色 × 纹理色（分量乘，均预乘）；out = src + dst×(1−src.a)。
fn blend8(color: [u32; 4], img: Option<&(Vec<u8>, usize, usize)>, u: f32, v: f32, dst: u32) -> u32 {
    let (mut sr, mut sg, mut sb, mut sa) = (color[0], color[1], color[2], color[3]);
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
    // x/255 用魔数乘移精确替代（x·0x8081>>23，x ≤ 65535 域内零误差）——
    // 原整数除 idiv ~30 cycles × 每像素 3 次，是纯色路径的最大内耗。
    let div255 = |x: u32| (x * 0x8081) >> 23;
    let r = (sr + div255(dr * inv)).min(255);
    let g = (sg + div255(dg * inv)).min(255);
    let b = (sb + div255(db * inv)).min(255);
    (255 << 24) | (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod clamp_tests {
    use super::clamp_target_inner_h;

    #[test]
    fn clamps_outer_to_work_area_at_125_percent() {
        // 本机实况：inner 900 逻辑 = 1125 物理，装饰 40 物理，工作区 1032 → 客户区 992。
        let (w, h) = clamp_target_inner_h(1032, 40, 1800, 1.25);
        assert_eq!((w, h), (1800, 992));
    }

    #[test]
    fn saturates_at_min_logical_height() {
        // 极小工作区被装饰吃光余量 → 压到 600 逻辑下限。
        let (_, h) = clamp_target_inner_h(10, 40, 1800, 1.25);
        assert_eq!(h, 750);
    }
}

/// T40 选型验证（决策 #46③ 批准依赖前的事实核对）：egui 的剪贴板出口
/// = egui-winit `Clipboard`（arboard），正是本仓 `draw()` 里
/// `handle_platform_output_with_event_loop` 写剪贴板用的同一实现。
/// 默认 #[ignore]（会真的动系统剪贴板）；手动跑：
/// `cargo nextest run -p kz-app --lib clipboard -- --ignored`
#[cfg(test)]
mod clipboard_probe {
    use egui_winit::clipboard::Clipboard as EguiClipboard;

    #[test]
    #[ignore = "读写真实系统剪贴板"]
    fn chinese_roundtrip() {
        // SAFETY: 不传显示句柄（Windows 的 arboard 不需要）。
        let mut cb = unsafe { EguiClipboard::new(None) };
        let before = cb.get();
        let text = "卡兹大陆 · 中文剪贴板 %%45|7Z8C".to_owned();
        cb.set_text(text.clone());
        assert_eq!(cb.get().as_deref(), Some(text.as_str()), "中文写入再读回");
        if let Some(prev) = before {
            cb.set_text(prev); // 还原用户原有内容
        }
    }
}
