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
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

/// 卡组图 PNG 合成（T45）：纯像素层，输入 = 槽位描述 + 字体字节（路径与字体由调用方给）。
pub mod deck_image;

/// 内存 FIFO 缓存上限。
/// grid 瓦片池上界（T23 内存拆账口径：160 × 瓦片纹理 ~244KB ≈ 39MB 上界）。
pub const CACHE_MAX: usize = 160;

/// blurw:* 高斯模糊 sigma（首页卡牌墙模糊层，#60；半尺寸像素）。
const BLUR_SIGMA: f32 = 2.5;

/// 纯卡图缩略（T39）：旧库 `cards.py::art_crop` 裁切框 横向 7%–93%、纵向 14.5%–57.5%，
/// 再取居中正方形、不拉伸；缓存 40×40（1.25 缩放下清单行显示 28×28）。
pub const ART_W: u32 = 40;
pub const ART_H: u32 = 40;
/// art 纹理 FIFO 上限（每张 40×40×4 ≈ 6.4KB；清单行只用到当前卡组的几十张）。
const ART_MAX: usize = 128;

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
    /// 小图标（国家旗等，T19）：常驻缓存不逐出、不进卡图 zip/FIFO；key = 文件名词干+变体。
    /// 失败集防缺文件每帧重发刷盘；T21 放大浮层全尺寸纹理同通道（key = full:{id}，单槽：换卡清旧）。
    icons: HashMap<String, TextureHandle>,
    icons_pending: HashSet<String>,
    icons_failed: HashSet<String>,
    icon_txs: Vec<Sender<(String, PathBuf)>>,
    icon_next: usize,
    rx_icons: Receiver<(String, Option<TextureHandle>)>,
    /// art:* 缩略的 FIFO 顺序（存于 icons 通道；超上限逐出最旧）。
    art_order: Vec<String>,
}

impl CardMedia {
    /// `root` = 卡图根目录；`cache_zip_path` = 缩略图 zip 缓存（单文件，可不存在——预热后生成）。
    pub fn new(ctx: Context, root: PathBuf, cache_zip_path: PathBuf) -> Self {
        let (tx_done, rx) = channel::<(String, Option<TextureHandle>)>();
        // worker 池：线程数 = 逻辑核数（不写死）；每 worker 私有 job 队列，round-robin 分发。
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .max(2);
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
        // 小图标通道：条目 ≤ 32 张、单文件几十 KB，单 worker 足够（容量选择，非常量写死）。
        let (tx_icons_done, rx_icons) = channel::<(String, Option<TextureHandle>)>();
        let icon_ctx = ctx.clone();
        let (icon_tx, icon_rx_job) = channel::<(String, PathBuf)>();
        let icon_cache_zip = cache_zip.clone();
        std::thread::spawn(move || {
            while let Ok((key, path)) = icon_rx_job.recv() {
                // key 前缀承载语义（"full:" 先例）：homeg:* = 首页宣传侧图（T22）落灰度
                //（草图 grayscale(1) 口径）；home:* 同文件彩色版供中图；blurw:* =
                // 首页卡牌墙高斯模糊版（#60：半尺寸+高斯——真模糊替代重影）；
                // art:* = 清单行纯卡图缩略（T39，优先读 thumbs.zip 免逐文件刷盘）。
                let grayscale = key.starts_with("homeg:");
                let blur = key.starts_with("blurw:");
                let art = key.starts_with("art:");
                let loaded = if art {
                    art_source(&icon_cache_zip, &key, &path)
                } else {
                    image::open(&path)
                        .map_err(|e| eprintln!("[kz-media] 图标解码失败 {key}: {e}"))
                        .ok()
                };
                let tex = loaded.map(|img| {
                    let img = if art {
                        art_of(&img)
                    } else if grayscale {
                        img.grayscale()
                    } else {
                        img
                    };
                    // blurw:*：先半尺寸到瓦片同口径（208×293）再高斯——与墙卡显示尺寸一致。
                    let img = if blur {
                        let w = (img.width() / 2).max(1);
                        let h = (img.height() / 2).max(1);
                        let half = img.resize_exact(w, h, image::imageops::FilterType::Triangle);
                        image::DynamicImage::from(image::imageops::blur(&half, BLUR_SIGMA))
                    } else {
                        img
                    };
                    let color = egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.to_rgba8().as_raw(),
                    );
                    icon_ctx.load_texture(key.clone(), color, TextureOptions::default())
                });
                let _ = tx_icons_done.send((key, tex));
            }
        });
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
            icons: HashMap::new(),
            icons_pending: HashSet::new(),
            icons_failed: HashSet::new(),
            icon_txs: vec![icon_tx],
            icon_next: 0,
            rx_icons,
            art_order: Vec::new(),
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

    /// 放大浮层全尺寸纹理（T21）：单槽——换卡即清旧（key = full:{id}），原图 416×585 解码
    /// 走图标通道（无缩放、不进 zip/FIFO）。命中返回 Some；未命中后台解码返回 None
    /// （浮层先以半尺寸瓦片纹理放大显示，就绪后无缝替换）。
    pub fn full_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        let key = format!("full:{id}");
        let old: Vec<String> = self
            .icons
            .keys()
            .filter(|k| k.starts_with("full:") && k.as_str() != key)
            .cloned()
            .collect();
        for k in old {
            // 评审 M-1：逐出同样判死（否则旧 key 在途 job 完成后回插常驻残留）。
            self.icons.remove(&k);
            self.icons_failed.insert(k);
        }
        self.icons_pending
            .retain(|k| !(k.starts_with("full:") && k.as_str() != key));
        self.icons_failed.remove(&key); // 换卡重试同一张也不受阻——单槽语义
        if let Some(t) = self.icons.get(&key) {
            return Some(t);
        }
        if !self.icons_pending.contains(&key) {
            let path = self.root.join(image_rel);
            self.icons_pending.insert(key.clone());
            let res = self.icon_txs[self.icon_next % self.icon_txs.len()].send((key, path));
            if res.is_err() {
                eprintln!("[kz-media] 全尺寸 job 发送失败: full:{id}");
            }
            self.icon_next = self.icon_next.wrapping_add(1);
        }
        None
    }

    /// 全尺寸纹理是否解码失败（T21：浮层据此以半尺寸放大兜底）。
    pub fn full_failed(&self, id: &str) -> bool {
        self.icons_failed.contains(&format!("full:{id}"))
    }

    /// 小图标纹理（T19）：`key` 必须唯一（文件名词干 + 变体，如 ger_k）；命中返回 Some，
    /// 未命中触发后台解码并返回 None（下一帧就绪）。常驻缓存（条目少、体积小，不逐出）；
    /// 换图标文件 = 重启生效（启动时读盘，验收口径「临时换图不改代码」）。
    pub fn icon_texture(&mut self, key: &str, path: &Path) -> Option<&TextureHandle> {
        if let Some(t) = self.icons.get(key) {
            return Some(t);
        }
        if !self.icons_pending.contains(key) && !self.icons_failed.contains(key) {
            self.icons_pending.insert(key.to_owned());
            let res = self.icon_txs[self.icon_next % self.icon_txs.len()]
                .send((key.to_owned(), path.to_path_buf()));
            if res.is_err() {
                eprintln!("[kz-media] 图标 job 发送失败: {key}");
            }
            self.icon_next = self.icon_next.wrapping_add(1);
        }
        None
    }

    /// 纯卡图缩略（T39）：裁卡面中段插画（7%–93% × 14.5%–57.5%，原比例）→ 48×34 纹理。
    /// 走图标通道（key = `art:{id}`，单 worker）；命中返回 Some，未命中触发加载返回 None。
    /// FIFO 上限 [`ART_MAX`]：超限逐出最旧（清单行只用到当前卡组的几十张）。
    pub fn art_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        let key = format!("art:{id}");
        if self.icons.contains_key(&key) {
            return self.icons.get(&key);
        }
        if !self.icons_pending.contains(&key) && !self.icons_failed.contains(&key) {
            while self.art_order.len() >= ART_MAX {
                let old = self.art_order.remove(0);
                self.icons.remove(&old);
            }
            self.art_order.push(key.clone());
            self.icons_pending.insert(key.clone());
            let path = self.root.join(image_rel);
            if self.icon_txs[self.icon_next % self.icon_txs.len()]
                .send((key, path))
                .is_err()
            {
                eprintln!("[kz-media] art job 发送失败: {id}");
            }
            self.icon_next = self.icon_next.wrapping_add(1);
        }
        None
    }

    /// art 通道已就绪的张数（测试 / 取证用）。
    pub fn art_len(&self) -> usize {
        self.icons.keys().filter(|k| k.starts_with("art:")).count()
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
        while let Ok((key, tex)) = self.rx_icons.try_recv() {
            self.icons_pending.remove(&key);
            if self.icons_failed.contains(&key) {
                continue; // 已驱逐/已判死：本轮会话不再进缓存（重启后 failed 清零自然重载）
            }
            match tex {
                Some(t) => {
                    self.icons.insert(key, t);
                }
                None => {
                    // 解码失败入失败集：不重试（防每帧刷盘）；重启后重试。
                    self.icons_failed.insert(key);
                }
            }
        }
    }

    /// 按 key 前缀驱逐 icons 通道纹理（TextureHandle 全部引用消失时 egui/glow 回收显存）。
    /// 语义 =「本轮会话不再进缓存」：命中项同时入 icons_failed——in-flight job 完成后被
    /// poll 的 guard 丢弃。带冒号前缀调用（如 "home:" / "homeg:" = 首页轮播 6 图）与其他
    /// key（国家图标 `{stem}{variant}` 等）天然隔离；卡牌库图片在 grid 池不受影响。
    /// 重启后 failed 集清零，重新进入首页自然重载。
    pub fn evict_icons_prefixed(&mut self, prefix: &str) {
        let keys: Vec<String> = self
            .icons
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        for k in keys {
            self.icons.remove(&k);
            self.icons_failed.insert(k);
        }
        // pending 里的在途 key 同样判死（否则 worker 完成后 poll 回插——首测实证残留 1）。
        for k in self.icons_pending.iter().filter(|k| k.starts_with(prefix)) {
            self.icons_failed.insert(k.clone());
        }
        self.icons_pending.retain(|k| !k.starts_with(prefix));
    }

    /// 池占用查询（T23 内存拆账打印用）。
    /// 内嵌图片字节 → egui 纹理（决策 #69⑦ 适配：彩蛋金锤镰★等 assets 小图；
    /// kz-app 不直依赖 image——解码能力集中在 kz-media，正式依赖树零新增）。
    pub fn texture_from_bytes(
        ctx: &egui::Context,
        id: &str,
        bytes: &[u8],
    ) -> Option<egui::TextureHandle> {
        let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
        Some(ctx.load_texture(
            id,
            egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            ),
            egui::TextureOptions::default(),
        ))
    }

    pub fn grid_len(&self) -> usize {
        self.grid.len()
    }
    pub fn icon_len(&self) -> usize {
        self.icons.len()
    }

    /// icons 通道中命中前缀的残留 key 数（含缓存与 pending；测试断言驱逐干净用）。
    pub fn icon_keys_with_prefix(&self, prefix: &str) -> usize {
        self.icons
            .keys()
            .chain(self.icons_pending.iter())
            .filter(|k| k.starts_with(prefix))
            .count()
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
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .max(2);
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
    #[cfg(debug_assertions)]
    let t0 = std::time::Instant::now(); // 仅诊断日志用（审计 finding 3）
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
                _ => (std::fs::read(root.join(path)).ok()?, false),
            },
            // 缓存未打开（预热期不应有 job；防御走源图）。
            None => (std::fs::read(root.join(path)).ok()?, false),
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

/// 缩略源图：优先 thumbs.zip（半尺寸 JPEG，避免逐文件读盘——审计 finding 2），
/// 未命中 / 缓存未打开回落源图。
fn art_source(
    cache_zip: &Arc<Mutex<Option<ZipArchive<std::fs::File>>>>,
    key: &str,
    path: &Path,
) -> Option<image::DynamicImage> {
    let id = key.strip_prefix("art:")?;
    let bytes = {
        let mut guard = cache_zip.lock().ok()?;
        guard.as_mut().and_then(|z| {
            let mut f = z.by_name(&format!("{id}.jpg")).ok()?;
            let mut buf = Vec::with_capacity(32 * 1024);
            f.read_to_end(&mut buf).ok()?;
            Some(buf)
        })
    };
    match bytes {
        Some(b) => image::load_from_memory(&b).ok(),
        None => image::open(path)
            .map_err(|e| eprintln!("[kz-media] art 源图解码失败 {key}: {e}"))
            .ok(),
    }
}

/// 源图 → 半尺寸图（瓦片纹理口径 208×293）。
fn half_rgba(path: &Path) -> Option<image::DynamicImage> {
    let img = image::open(path).ok()?;
    let w = (img.width() / 2).max(1);
    let h = (img.height() / 2).max(1);
    Some(img.resize_exact(w, h, image::imageops::FilterType::Triangle))
}

/// 纯卡图裁切（旧库 `cards.py::art_crop` 数值）：横向 7%–93%、纵向 14.5%–57.5%，
/// 保持原比例缩到 [`ART_W`]×[`ART_H`]（1.417 vs 1.412，肉眼无变形——旧库 152×160 的压扁不再沿袭）。
fn art_of(img: &image::DynamicImage) -> image::DynamicImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let x0 = (w * 0.07) as u32;
    let y0 = (h * 0.145) as u32;
    let x1 = ((w * 0.93) as u32).min(img.width());
    let y1 = ((h * 0.575) as u32).min(img.height());
    let crop = img.crop_imm(
        x0,
        y0,
        x1.saturating_sub(x0).max(1),
        y1.saturating_sub(y0).max(1),
    );
    // 居中正方形（需求方 2026-12-14：清单缩略用方图，避免过宽挤掉后面的信息）。
    let side = crop.width().min(crop.height());
    let square = crop.crop_imm(
        (crop.width() - side) / 2,
        (crop.height() - side) / 2,
        side.max(1),
        side.max(1),
    );
    square.resize_exact(ART_W, ART_H, image::imageops::FilterType::Lanczos3)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T39：裁切框 = 7%–93% × 14.5%–57.5% 后取居中正方形 → 40×40（方图、不拉伸）。
    #[test]
    fn art_crop_is_centered_square() {
        let src = image::DynamicImage::new_rgb8(416, 585);
        let art = art_of(&src);
        assert_eq!((art.width(), art.height()), (ART_W, ART_H));
        assert_eq!(ART_W, ART_H, "清单缩略 = 正方形");
        // 横长 / 竖长源图都出方图（取短边居中裁）。
        for (w, h) in [(400, 100), (100, 400)] {
            let art = art_of(&image::DynamicImage::new_rgb8(w, h));
            assert_eq!((art.width(), art.height()), (ART_W, ART_H));
        }
        // 小图/空图不 panic（脏数据防线）。
        let tiny = art_of(&image::DynamicImage::new_rgb8(1, 1));
        assert_eq!((tiny.width(), tiny.height()), (ART_W, ART_H));
    }

    /// T39：缩略优先读 thumbs.zip（生产路径 = 免逐文件刷盘），未命中回落源图。
    #[test]
    fn art_source_prefers_zip_then_file() {
        let dir = std::env::temp_dir().join(format!("kz-media-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(208, 293)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let zip_path = dir.join("thumbs.zip");
        {
            let mut zw = ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            zw.start_file("demo.jpg", zip_options()).unwrap();
            zw.write_all(&png).unwrap();
            zw.finish().unwrap();
        }
        let zip = Arc::new(Mutex::new(Some(
            ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap(),
        )));
        let hit = art_source(&zip, "art:demo", &dir.join("missing.jpg")).expect("zip 命中");
        assert_eq!((hit.width(), hit.height()), (208, 293));
        // 未命中 → 源图；两者都没有 → None（不 panic）。
        let src = dir.join("plain.png");
        std::fs::write(&src, &png).unwrap();
        assert!(art_source(&zip, "art:plain", &src).is_some());
        assert!(art_source(&zip, "art:none", &dir.join("none.png")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T40 选型验证：zip 压含中文文件名的条目再解开，名字与内容原样（M6 卡组库 zip 前置）。
    #[test]
    fn zip_roundtrips_chinese_names() {
        let mut buf = std::io::Cursor::new(Vec::new());
        let mut zw = ZipWriter::new(&mut buf);
        zw.start_file("卡组/苏联卡组 1.json", zip_options())
            .unwrap();
        zw.write_all(b"{}").unwrap();
        zw.finish().unwrap();

        let mut zip = ZipArchive::new(std::io::Cursor::new(buf.into_inner())).unwrap();
        assert_eq!(zip.len(), 1);
        let mut f = zip
            .by_name("卡组/苏联卡组 1.json")
            .expect("中文名按 UTF-8 原样读回");
        let mut s = String::new();
        std::io::Read::read_to_string(&mut f, &mut s).unwrap();
        assert_eq!(s, "{}");
    }
}
