//! kz-app 库入口（T95 lib 化抽出）：bin（karzsland）与 kittest 快照测试共用同一份
//! App 渲染路径——测试跑的就是实机跑的，快照基线才有意义。
//! std::fs 只出现在 app 层：官方数据文件句柄 + 开发期字体（core/media 零 std::fs 之外的平台依赖）。

pub mod app;
pub mod logging;
pub mod pages;
pub mod runtime;
// winit 事件循环宿主（5d-1 自 sw/mod.rs 迁入）：建窗注入、App 构造与回填、退出保存、
// 每帧 present 之后的帧后处理（首帧关启动页 / 白板导出 / KARZS_FPS 报表）。
pub mod shell;
#[cfg(windows)]
pub mod splash;
pub mod state;
pub mod style;
pub mod widgets;

// T94 取证快照（决策 #50 通道 B）：仅 debug + dev-shot feature 编译，release 依赖图零新增。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
pub mod dev_shot;

// 软渲染器（决策 #66：唯一渲染后端——glow/eframe 已删）：纯帧驱动 + 光栅化，
// 零 app 符号（5d-1 解耦，5d-2 整体搬 kz-sw crate）。
pub mod sw;

// T23 内存拆账（KARZS_PERF=1 时随 5s perf 行打印）：计数分配器把「Rust 堆存活字节」
// 从进程私有字节里单独拆出——差值即 GPU 纹理/驱动私有，优化方向据此定。
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

pub static HEAP_LIVE: AtomicUsize = AtomicUsize::new(0);

struct CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            HEAP_LIVE.fetch_add(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        HEAP_LIVE.fetch_sub(l.size(), Ordering::Relaxed);
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = System.realloc(p, l, n);
        if !q.is_null() {
            HEAP_LIVE.fetch_add(n.saturating_sub(l.size()), Ordering::Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

/// 当前 Rust 堆存活字节（近似——不追踪跨 realloc 的精确差量，量级可信）。
pub fn heap_live_bytes() -> usize {
    HEAP_LIVE.load(Ordering::Relaxed)
}
