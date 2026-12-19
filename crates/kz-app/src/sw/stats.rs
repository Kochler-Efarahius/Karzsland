//! KARZS_FPS 诊断计数器（帧 / mesh / 三角 / 像素）：光栅热路径累加，报表打印
//! 在壳（kz-app `shell` 模块）——壳经 [`drain_frame_stats`] 一次性取样清零。

use std::sync::atomic::Ordering;

/// S3 裁剪统计（bbox 早退命中率——量化墙场景无效功削减；报表在 KARZS_FPS 下打）。
/// mesh 级在 root-clip（全屏）场景天然不触发，主力 = 三角级早退。
pub(super) static MESH_TOTAL: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static MESH_SKIPPED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static TRI_TOTAL: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static TRI_SKIPPED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
/// KARZS_FPS 诊断：每帧 mesh 数 / 三角总数（tess 输出规模——定位巨型 mesh）。
pub(super) static FRAME_MESHES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) static FRAME_TRIS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
/// 一次性 mesh 明细（第 30 帧 dump 像素贡献 top10：bbox / clip / 纹理 / 三角数）。
pub(super) static MESH_DETAIL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub(super) static MESH_DETAIL_FRAME: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
/// KARZS_FPS 诊断：每帧实际扫描像素数（覆盖率定位巨型三角形）。
pub(super) static FRAME_PIXELS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// 一次 30 帧窗口的全部诊断取样（sw 计数器 swap/take 清零后的快照）。
pub(crate) struct FrameStats {
    /// 明细闸门读数：0 = 本窗口未采明细（闸门已回置，下窗口再采）。
    pub dumped: usize,
    pub details: Vec<String>,
    pub mesh_total: usize,
    pub mesh_skipped: usize,
    pub tri_total: usize,
    pub tri_skipped: usize,
    pub frame_meshes: usize,
    pub frame_tris: usize,
    pub frame_pixels: usize,
}

/// 取样并清零全部诊断计数器。swap / take 顺序与明细闸门回置（dumped == 0 →
/// store(1)）与解耦前 frame.rs 报表段逐条一致。
pub(crate) fn drain_frame_stats() -> FrameStats {
    let dumped = MESH_DETAIL_FRAME.swap(0, Ordering::Relaxed);
    let details = std::mem::take(&mut *MESH_DETAIL.lock().unwrap());
    if dumped == 0 {
        MESH_DETAIL_FRAME.store(1, Ordering::Relaxed);
    }
    FrameStats {
        dumped,
        details,
        mesh_total: MESH_TOTAL.swap(0, Ordering::Relaxed),
        mesh_skipped: MESH_SKIPPED.swap(0, Ordering::Relaxed),
        tri_total: TRI_TOTAL.swap(0, Ordering::Relaxed),
        tri_skipped: TRI_SKIPPED.swap(0, Ordering::Relaxed),
        frame_meshes: FRAME_MESHES.swap(0, Ordering::Relaxed),
        frame_tris: FRAME_TRIS.swap(0, Ordering::Relaxed),
        frame_pixels: FRAME_PIXELS.swap(0, Ordering::Relaxed),
    }
}
