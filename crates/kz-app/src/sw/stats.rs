//! KARZS_FPS 诊断计数器（帧 / mesh / 三角 / 像素；KARZS_FPS=1 时由 frame 报表消费）。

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
