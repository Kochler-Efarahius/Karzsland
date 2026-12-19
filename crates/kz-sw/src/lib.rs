//! kz-sw · 软渲染层（唯一渲染后端，决策 #66）：egui tessellation → CPU 扫描线光栅 →
//! softbuffer（GDI BitBlt）present。winit 事件循环与 App 构造在应用壳（kz-app
//! `shell`，5d-1 解耦；5d-2 本目录整体搬为 kz-sw crate）——本 crate 零 app 符号。
//!
//! 职责（决策 #136 修订定位「零 kz 依赖」）：屏显帧渲染（建窗 / 帧驱动 / 光栅化 /
//! 诊断计数，零 kz 依赖）+ 设计 tokens 与样式安装（[`style`]）+ 白板离屏渲染
//! （[`board`]：画布内容层绘制与导出 PNG，依赖 kz-core / kz-media / kz-render——
//! 实机页面与 HTTP 无头装配共用这一份实现）。
//!
//! 事件驱动节奏不变：egui `set_request_repaint_callback`（壳侧接线）→
//! EventLoopProxy → request_redraw / WaitUntil——无输入无动画时事件循环睡眠。

mod export;
mod frame;
mod raster;
mod stats;
mod window;

pub mod board;
pub mod style;

pub use export::{rasterize_prims_rgba, TexMap};
pub use stats::drain_frame_stats;
pub use window::{clamp_initial_height, window_hwnd};

use std::rc::Rc;

use raster::TexTable;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

/// 建窗参数：图标与类名由壳注入（sw 不读 app / 资源侧状态）。
pub struct WindowParams {
    pub title: &'static str,
    pub inner_size: (f64, f64),
    /// Win32 窗口类名（单实例唤醒识别，壳传 `runtime::window_class(pid)`）。
    pub class_name: Option<String>,
    pub icon: Option<winit::window::Icon>,
}

/// 建窗（渲染器就绪前不可见——决策 #48 黑屏纪律，App 首帧 Visible(true) 命令弹出）。
pub fn create_window(el: &ActiveEventLoop, p: &WindowParams) -> Rc<Window> {
    let attrs = Window::default_attributes()
        .with_inner_size(winit::dpi::LogicalSize::new(p.inner_size.0, p.inner_size.1))
        .with_title(p.title)
        .with_visible(false);
    #[cfg(windows)]
    let attrs = {
        use winit::platform::windows::WindowAttributesExtWindows;
        let attrs = attrs
            .with_taskbar_icon(p.icon.clone())
            .with_window_icon(p.icon.clone());
        match p.class_name.as_deref() {
            Some(class) => attrs.with_class_name(class),
            None => attrs,
        }
    };
    Rc::new(el.create_window(attrs).expect("建窗"))
}

/// 单帧分段耗时。sw 只测单帧回报（FrameInfo.seg），壳累计成 30 帧窗口口径
/// （原 SwApp::FrameSeg——报表与全程汇总在壳侧打印）。
#[derive(Default, Clone, Copy)]
pub struct FrameSeg {
    pub ui: f32,
    pub tex: f32,
    pub tess: f32,
    pub mesh: f32,
    pub present: f32,
}

impl std::ops::AddAssign for FrameSeg {
    fn add_assign(&mut self, rhs: Self) {
        self.ui += rhs.ui;
        self.tex += rhs.tex;
        self.tess += rhs.tess;
        self.mesh += rhs.mesh;
        self.present += rhs.present;
    }
}

/// 一帧的结果报告：壳据此做首帧后续 / 白板导出 / 报表 / 退出。
pub struct FrameInfo {
    /// 本帧是否实际 present（视口 Close 或零尺寸帧 = false，壳跳过帧后处理）。
    pub presented: bool,
    /// 是否首帧提交（壳：关启动页 + 「主界面首次提交」日志 + 缩略图预热）。
    pub first_frame: bool,
    /// 视口发来 Close（egui ViewportEvent）：本帧已跳过 present，壳负责 exit。
    pub close_requested: bool,
    /// 生产路径不读（壳自持窗口）；perf 探针（perf_build 注入）取 READY 行的 ppp。
    #[allow(dead_code)]
    pub pixels_per_point: f32,
    /// 生产路径不读；perf 探针取 READY 行的 w / h。
    #[allow(dead_code)]
    pub size: (u32, u32),
    /// 单帧分段耗时（ui / tex / tess / mesh / present）。
    pub seg: FrameSeg,
}

/// 帧驱动器：softbuffer surface + 纹理表 + 差分基线 + 视口信息。
pub struct Renderer {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    tex: TexTable,
    previous: Option<frame::PreviousFrame>,
    /// 视口命令处理目标（eframe Viewport 同款自持——process_viewport_commands 写入）。
    viewport_info: egui::ViewportInfo,
    /// 曾实际 present 过（FrameInfo::first_frame 的判定基线）。
    presented_any: bool,
    /// KARZS_FPS 诊断计数开关（进程级常量，壳构造时传入；热路径原子操作归零纪律）。
    stats: bool,
}

impl Renderer {
    /// 建 softbuffer Context / Surface（窗口句柄绑定，失败 panic 同解耦前口径）。
    pub fn new(window: Rc<Window>, stats: bool) -> Self {
        let sb_ctx = softbuffer::Context::new(window.clone()).expect("softbuffer ctx");
        let surface = softbuffer::Surface::new(&sb_ctx, window).expect("softbuffer surface");
        Self {
            surface,
            tex: TexTable::new(),
            previous: None,
            viewport_info: Default::default(),
            presented_any: false,
            stats,
        }
    }

    /// 上一帧差分基线失效（resize / move / 遮挡 / 缩放 / 焦点变化时壳调用）。
    pub fn invalidate_previous(&mut self) {
        self.previous = None;
    }

    /// 只读纹理表（白板导出取卡图像素：egui 不回读纹理，本表是唯一像素来源）。
    pub fn textures(&self) -> &TexTable {
        &self.tex
    }
}
