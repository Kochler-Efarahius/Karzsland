//! kz-media · 卡图纹理池：后台 worker 池解码 → egui 纹理 + 内存 FIFO + 单文件 zip 缓存。
//!
//! 缓存 = `用户数据_user/cache/thumbs.zip`（≈44MB，条目 Stored 无压缩——JPEG 不可再压）：
//! 预热一次性流式写（worker 并行解码、串行落包）；运行时打开一次常驻，每张图内存解压——
//! **零逐文件磁盘操作**（杀软 per-file 拦截免疫，2026-12-09 审计 finding 2）。
//! 缓存失效：data/ 卡图更新后删 thumbs.zip 重启重预热（data/README 约定）。
//! 平台无关：路径由调用方注入，解码在本地线程，不碰平台 API。

use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use egui::{Context, TextureHandle, TextureOptions};
use image::ImageEncoder;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// 内存 FIFO 缓存上限。
const CACHE_MAX: usize = 160;

/// zip 条目压缩方法：Stored——JPEG 已压缩，二次压缩白费 CPU。
fn zip_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
}

/// 预热进度：`done` 供进度条，`finished` = zip 已收尾可打开（全部 worker 退出并 finish 之后才置位）。
pub struct PreheatProgress {
    pub done: Arc<AtomicUsize>,
    pub finished: Arc<AtomicBool>,
}

/// 卡图纹理池：`grid_texture(id, rel)` 确保可用，`poll()` 每帧收割后台加载结果。
pub struct CardMedia {
    root: PathBuf,
    cache_zip_path: PathBuf,
    /// 预热完成后打开的只读缓存（None = 未预热 / 打开失败走源图路径）。
    cache_zip: Arc<Mutex<Option<ZipArchive<std::fs::File>>>>,
    grid: HashMap<String, TextureHandle>,
    order: Vec<String>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    /// 每 worker 一条私有队列，round-robin 分发（mpsc Receiver 不可 clone）。
    txs: Vec<Sender<(String, PathBuf)>>,
    next: usize,
    rx: Receiver<(String, Option<TextureHandle>)>,
}

impl CardMedia {
    /// `root` = 卡图根目录；`cache_zip_path` = 缩略图 zip 缓存（单文件，可不存在——预热后生成）。
    pub fn new(ctx: Context, root: PathBuf, cache_zip_path: PathBuf) -> Self {
        let (tx_done, rx) = channel::<(String, Option<TextureHandle>)>();
        // worker 池：线程数 = 逻辑核数（不写死）；每 worker 私有 job 队列，round-robin 分发。
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).max(2);
        let cache_zip = Arc::new(Mutex::new(None));
        let mut txs = Vec::with_capacity(workers);
        for _ in 0..workers {
            let worker_ctx = ctx.clone();
            let tx_done = tx_done.clone();
            let cache_zip = cache_zip.clone();
            let root = root.clone();
            let (tx, rx_job) = channel::<(String, PathBuf)>();
            std::thread::spawn(move || {
                while let Ok((id, path)) = rx_job.recv() {
                    let tex = decode_or_cache(&worker_ctx, &root, &path, &id, &cache_zip);
                    let _ = tx_done.send((id, tex));
                }
            });
            txs.push(tx);
        }
        Self {
            root,
            cache_zip_path,
            cache_zip,
            grid: HashMap::new(),
            order: Vec::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            txs,
            next: 0,
            rx,
        }
    }

    /// 确保瓦片纹理可用：命中返回 Some；未命中触发后台加载并返回 None（下一帧就绪）。
    pub fn grid_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        if self.grid.contains_key(id) {
            self.touch(id);
            return self.grid.get(id);
        }
        if !self.pending.contains(id) && !self.failed.contains(id) {
            let path = self.root.join(image_rel);
            self.pending.insert(id.to_owned());
            let res = self.txs[self.next % self.txs.len()].send((id.to_owned(), path));
            if res.is_err() {
                eprintln!("[kz-media] job 发送失败（worker 全部退出）: {id}");
            }
            self.next = self.next.wrapping_add(1);
        }
        None
    }

    /// 收割后台加载完成项（每帧调用一次）。
    pub fn poll(&mut self) {
        while let Ok((id, tex)) = self.rx.try_recv() {
            self.pending.remove(&id);
            match tex {
                Some(t) => {
                    self.order.push(id.clone());
                    self.grid.insert(id, t);
                }
                None => {
                    // 缺图不重试（避免每帧刷磁盘）；瓦片保持灰底。
                    self.failed.insert(id);
                }
            }
        }
        while self.order.len() > CACHE_MAX {
            let evict = self.order.remove(0);
            self.grid.remove(&evict);
        }
    }

    /// 全量预热：启动时把全部卡图解码入 zip 缓存（worker 并行解码、串行流式落包）。
    /// 已有可打开的缓存 = 视为完整，进度立即满格（秒过启动屏）；损坏的缓存删除重建。
    /// 返回进度原子（done 计数），total 由调用方持有。
    pub fn preheat(
        &self,
        items: Vec<(String, String)>,
        cache_zip_path: PathBuf,
    ) -> PreheatProgress {
        let done = Arc::new(AtomicUsize::new(0));
        let finished = Arc::new(AtomicBool::new(false));
        if let Ok(f) = std::fs::File::open(&cache_zip_path) {
            if ZipArchive::new(f).is_ok() {
                // 缓存完整：进度立即满格（秒过启动屏），finished 置位（App 直接打开缓存）。
                done.fetch_add(items.len(), Ordering::Relaxed);
                finished.store(true, Ordering::Relaxed);
                return PreheatProgress { done, finished };
            }
            eprintln!("[kz-media] 缓存 zip 损坏，删除重建");
            let _ = std::fs::remove_file(&cache_zip_path);
        }
        let d = done.clone();
        let items = Arc::new(items);
        let next = Arc::new(AtomicUsize::new(0));
        let root = Arc::new(self.root.clone());
        let Ok(out) = std::fs::File::create(&cache_zip_path) else {
            // 缓存文件建不出来（盘满/权限）：跳过预热，运行时走源图路径。
            eprintln!("[kz-media] 缓存 zip 创建失败，跳过预热");
            done.fetch_add(items.len(), Ordering::Relaxed);
            finished.store(true, Ordering::Relaxed);
            return PreheatProgress { done, finished };
        };
        // ZipWriter 的 finish（写中央目录）发生在最后引用 drop 时；由监工线程在
        // join 全部 worker 后 drop，保证 App 在 finished 置位时打开必然成功。
        let zw = Arc::new(Mutex::new(ZipWriter::new(out)));
        let mut handles = Vec::new();
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).max(2);
        for _ in 0..workers {
            let d = d.clone();
            let items = items.clone();
            let next = next.clone();
            let root = root.clone();
            let zw2 = zw.clone();
            handles.push(std::thread::spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                let (id, rel) = &items[i];
                if let Some(img) = half_rgba(&root.join(rel)) {
                    // 条目 = q85 JPEG 文件字节（~25KB）——运行时按图像文件解压解码，闭环。
                    let mut jpg = Vec::with_capacity(32 * 1024);
                    let rgb = img.to_rgb8();
                    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85);
                    let _ = enc.write_image(
                        rgb.as_raw(),
                        img.width(),
                        img.height(),
                        image::ExtendedColorType::Rgb8,
                    );
                    if let Ok(mut zw) = zw2.lock() {
                        if zw.start_file(format!("{id}.jpg"), zip_options()).is_ok() {
                            let _ = zw.write_all(&jpg);
                        }
                    }
                }
                d.fetch_add(1, Ordering::Relaxed);
            }));
        }
        // 监工线程：join 全部 worker → 最后一个 zw 引用随监工结束 drop（finish 写中央目录）→ 置 finished。
        let f = finished.clone();
        std::thread::spawn(move || {
            for h in handles {
                let _ = h.join();
            }
            drop(zw);
            f.store(true, Ordering::Relaxed);
        });
        PreheatProgress { done, finished }
    }

    /// 预热完成后打开缓存句柄（供运行时按条目解压）。失败 = 缓存不可用，走源图路径。
    pub fn open_cache(&mut self) -> bool {
        if let Ok(g) = self.cache_zip.lock() {
            if g.is_some() {
                return true;
            }
        }
        if let Ok(f) = std::fs::File::open(&self.cache_zip_path) {
            if let Ok(z) = ZipArchive::new(f) {
                if let Ok(mut g) = self.cache_zip.lock() {
                    *g = Some(z);
                }
                return true;
            }
            eprintln!("[kz-media] 缓存 zip 打开失败（损坏？），走源图路径");
        }
        false
    }

    fn touch(&mut self, id: &str) {
        if let Some(pos) = self.order.iter().position(|x| x == id) {
            let v = self.order.remove(pos);
            self.order.push(v);
        }
    }
}

/// worker 侧解码：zip 缓存命中 → 解压小 JPEG（~2ms）；未命中 → 源图全解码（异常路径）。
fn decode_or_cache(
    ctx: &Context,
    root: &Path,
    path: &Path,
    id: &str,
    cache_zip: &Arc<Mutex<Option<ZipArchive<std::fs::File>>>>,
) -> Option<TextureHandle> {
    let t0 = std::time::Instant::now();
    // 锁内只拷字节（by_name + read，微秒-毫秒级）；JPEG 解码在锁外并行——
    // 否则 16 worker 被 Mutex 串行化成 1 线程（实测 271ms/张，T15 轮）。
    let (bytes, from_zip) = {
        let mut guard = cache_zip.lock().ok()?;
        match guard.as_mut() {
            Some(z) => match z.by_name(&format!("{id}.jpg")) {
                Ok(mut f) => {
                    let mut buf = Vec::with_capacity(32 * 1024);
                    f.read_to_end(&mut buf).ok()?;
                    (buf, true)
                }
                // zip 里没有（预热遗漏/新卡）→ 源图。
                _ => (std::fs::read(&root.join(path)).ok()?, false),
            },
            // 缓存未打开（预热期不应有 job；防御走源图）。
            None => (std::fs::read(&root.join(path)).ok()?, false),
        }
    };
    let rgba = image::load_from_memory(&bytes)
        .map(|img| img.to_rgba8())
        .map_err(|e| eprintln!("[kz-media] 解码失败 {id}（zip={from_zip}）: {e}"))
        .ok()?;
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    let tex = ctx.load_texture(id, color, TextureOptions::default());
    #[cfg(debug_assertions)]
    eprintln!(
        "[kz-media] {id} zip={from_zip} {:.1}ms",
        t0.elapsed().as_secs_f32() * 1000.0
    );
    Some(tex)
}

/// 源图 → 半尺寸图（瓦片纹理口径 208×293）。
fn half_rgba(path: &Path) -> Option<image::DynamicImage> {
    let img = image::open(path).ok()?;
    let w = (img.width() / 2).max(1);
    let h = (img.height() / 2).max(1);
    Some(img.resize_exact(w, h, image::imageops::FilterType::Triangle))
}
