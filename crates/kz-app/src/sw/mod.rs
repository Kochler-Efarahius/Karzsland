//! 软渲染主路径（唯一渲染后端，决策 #66：S0 spike 三数字通过 → S1 真机迁移 →
//! 删 glow/eframe 执行）：winit + egui-winit + softbuffer（GDI BitBlt）驱动
//! **真实 App**——构造走 `app::build_app`，与 kittest 同一份渲染路径；
//! 光栅化器自写（egui tessellation 输出 → CPU 扫描线 → present）。
//!
//! 事件驱动：egui `set_request_repaint_callback` → EventLoopProxy → 立即
//! request_redraw 或 ControlFlow::WaitUntil——无输入无动画时事件循环睡眠（省电，
//! 实测静置 5s 帧数 = 1）。IME / 光标 / 剪贴板 = `handle_platform_output` 出口。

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

mod export;
mod frame;
mod raster;
mod stats;
mod window;

pub use export::{rasterize_prims_rgba, TexMap};

use raster::TexTable;
use window::{clamp_initial_height, window_hwnd};

/// egui 重绘请求 → 事件循环唤醒（set_request_repaint_callback 的线程侧出口）。
#[derive(Debug)]
enum SwEvent {
    /// delay = 0 立即重绘；> 0 到点再画（about_to_wait 转 WaitUntil）。
    Repaint(Instant),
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
    previous: Option<frame::PreviousFrame>,
    painted_once: bool,
    trace_draw: bool,
    exited: bool,
    /// request_repaint_after 的到点时刻（>0 delay 走 WaitUntil 而非忙等）。
    next_repaint: Option<std::time::Instant>,
    main_start: Instant,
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
        main_start: Instant,
        startup: Startup<'_>,
    ) -> Self {
        // 渲染器就绪前窗口不显示（决策 #48 黑屏纪律）：App 首帧 Visible(true) 命令弹出。
        let attrs = Window::default_attributes()
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0))
            .with_title("Karzsland")
            .with_visible(false);
        #[cfg(windows)]
        let attrs = {
            use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
            let icon = winit::window::Icon::from_resource(1, None).ok();
            attrs
                .with_class_name(crate::runtime::window_class(std::process::id()))
                .with_taskbar_icon(icon.clone())
                .with_window_icon(icon)
        };
        let window = std::rc::Rc::new(el.create_window(attrs).expect("建窗"));

        let egui_ctx = egui::Context::default();
        // egui 重绘请求 → 事件循环（动画 / request_repaint_after / 页面纹理加载全走
        // 这条）；egui 只在「delay 变小」时回调，不会重复唤醒。
        // proxy 由 run_swtest 从 EventLoop 侧建好传入（ActiveEventLoop 无 create_proxy）。
        egui_ctx.set_request_repaint_callback(move |info| {
            if let Some(t) = Instant::now().checked_add(info.delay) {
                let _ = proxy.send_event(SwEvent::Repaint(t));
            }
        });

        // 真实 App：bin 同款构造（state.json 启动落点）。
        let st = crate::state::AppState::load(&crate::state::AppState::state_path());
        let resources = crate::app::prepare_resources(&egui_ctx, true, None);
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

        // T26：用户库句柄进 App（T27 卡组页起用）；坏库自愈提示首帧转 toast。
        let (data, report) = startup
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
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
        let mut app = crate::app::build_app(&egui_ctx, resources, data, st, store);
        app.startup_recovery = recovery;
        app.window_hwnd = window_hwnd(&window);
        // T84 窗口尺寸记忆：启动应用保存的尺寸（逻辑像素；缺键 = 程序默认不动），
        // 仍过 #55④ 钳制（外框 ≤ 工作区）。建窗后、显示前改尺寸无闪烁。
        if let Some([w, h]) = app.start_window_size {
            println!("[kz] 应用保存的窗口尺寸 {w}×{h}（逻辑像素）");
            let _ =
                window.request_inner_size(winit::dpi::LogicalSize::new(f64::from(w), f64::from(h)));
        }
        clamp_initial_height(&window);

        Self {
            app,
            egui_ctx,
            egui_state,
            window,
            surface,
            viewport_info: Default::default(),
            tex: TexTable::new(),
            previous: None,
            painted_once: false,
            trace_draw: std::env::var_os("KARZS_TRACE_DRAW").is_some(),
            fps_log: std::env::var_os("KARZS_FPS").is_some(),
            frame_ms_sum: 0.0,
            frame_ms_n: 0,
            seg: FrameSeg::default(),
            exited: false,
            next_repaint: None,
            main_start,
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
        self.save_window_size();
        self.app.save_on_exit();
        el.exit();
    }

    /// 退出保存窗口尺寸（T84 / WINDOW_SIZE 键）：仅正常退出路径（CloseRequested /
    /// exiting 兜底都过这里）；逻辑像素 + 最大化不写，口径见 App::save_window_size_on_exit。
    fn save_window_size(&mut self) {
        if self.window.is_maximized() {
            return;
        }
        let scale = self.window.scale_factor();
        let logical = self.window.inner_size().to_logical(scale);
        self.app
            .save_window_size_on_exit(logical.width, logical.height);
    }
}

/// ApplicationHandler 壳：SwApp 需要 ActiveEventLoop 才能建窗（resumed 时真正构造）。
struct SwHost<'a> {
    app: Option<SwApp>,
    proxy: winit::event_loop::EventLoopProxy<SwEvent>,
    main_start: Instant,
    startup: Option<Startup<'a>>,
}

impl ApplicationHandler<SwEvent> for SwHost<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let Some(startup) = self.startup.take() else {
            return;
        };
        let app = SwApp::new(el, self.proxy.clone(), self.main_start, startup);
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
            WindowEvent::Resized(_)
            | WindowEvent::Moved(_)
            | WindowEvent::Occluded(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Focused(_) => a.previous = None,
            _ => {}
        }
        if resp.repaint && !matches!(event, WindowEvent::RedrawRequested) {
            a.window.request_redraw();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: SwEvent) {
        let Some(a) = self.app.as_mut() else { return };
        let SwEvent::Repaint(t) = ev;
        if t <= Instant::now() {
            a.window.request_redraw();
        } else if a.next_repaint.is_none_or(|pending| t < pending) {
            // 后到的长延迟不得推迟先前的短动画。
            a.next_repaint = Some(t);
            el.set_control_flow(ControlFlow::WaitUntil(t));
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
        // 这里只防事件循环被外部打断时漏存 state.json（窗口尺寸键 T84 同护）。
        if let Some(a) = self.app.as_mut() {
            if !a.exited {
                a.exited = true;
                a.save_window_size();
                a.app.save_on_exit();
            }
        }
    }
}

// 作用域线程保证建窗失败时也会等开库和安全副本操作结束。
type Startup<'a> =
    std::thread::ScopedJoinHandle<'a, (kz_core::OfficialData, Option<kz_store::OpenReport>)>;

/// sw 主路径入口（唯一渲染后端，决策 #66；main.rs 直接调用）。
/// # Errors
/// 事件循环建立失败。
pub fn run(main_start: Instant, startup: Startup<'_>) -> Result<(), winit::error::EventLoopError> {
    let el = EventLoop::<SwEvent>::with_user_event().build()?;
    let proxy = el.create_proxy();
    let mut host = SwHost {
        app: None,
        proxy,
        main_start,
        startup: Some(startup),
    };
    el.run_app(&mut host)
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
