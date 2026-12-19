//! kz-media · 卡图纹理池：后台 worker 池解码 → egui 纹理 + 内存 LRU + 单文件 zip 缓存。
//!
//! 源 = [`CardSource`]：容器 `data/cards.zip`（WebP 内容、条目 = imageRel）优先，
//! 目录 `data/卡牌图片_images/` 回落（迁移期 / 容器缺失）；解码按内容嗅探
//!（JPEG / WebP 均可，源图文件名保留 `.jpg` 后缀——卡 ID 禁改名，imageRel 零改动）。
//! 缓存 = `userdata/cache/thumbs.zip`（旧名 `用户数据_user` 存在则沿用；
//! 条目 q85 JPEG 半尺寸，Stored 无压缩）：
//! 预热一次性流式写（worker 并行解码、串行落包）；运行时打开一次常驻，每张图内存解压——
//! **零逐文件磁盘操作**（杀软 per-file 拦截免疫，2026-12-09 审计 finding 2）。
//! 缓存带版本条目 [`THUMBS_VERSION_ENTRY`]：源图换代（如 JPEG→WebP）或缓存口径变更时
//! 改版本号，旧缓存下一次预热自动删除重建——不需要人删 thumbs.zip。
//! 平台无关：路径由调用方注入，解码在本地线程，不碰平台 API。

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};

use egui::{Context, TextureHandle, TextureOptions};
use image::ImageEncoder;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

/// 卡组图 PNG 合成（T45）：纯像素层，输入 = 槽位描述 + 字体字节（路径与字体由调用方给）。
pub mod deck_image;

/// DIY 卡面 1000×1404 渲染（T74 起步：默认空状态单位卡可行性验证路径）。
pub mod diy_render;

/// grid 瓦片池上界（T23 内存拆账口径：160 × 瓦片纹理 ~244KB ≈ 39MB 上界）。
pub const CACHE_MAX: usize = 160;
/// 含排队、解码、已完成待收取。满时让后续帧按当前视口重试。
const GRID_IN_FLIGHT: usize = 64;
/// 合并一批解码完成通知，避免立即重绘让每张图多触发一帧。
const UPLOAD_DELAY: std::time::Duration = std::time::Duration::from_millis(3);

/// 纯卡图缩略（T39）：旧库 `cards.py::art_crop` 裁切框 横向 7%–93%、纵向 14.5%–57.5%，
/// 再取居中正方形、不拉伸；缓存 40×40（1.25 缩放下清单行显示 28×28）。
pub const ART_W: u32 = 40;
pub const ART_H: u32 = 40;
/// art 纹理 FIFO 上限（每张 40×40×4 ≈ 6.4KB；清单行只用到当前卡组的几十张）。
const ART_MAX: usize = 128;

/// zip 条目压缩方法：Stored——图已压缩，二次压缩白费 CPU。
fn zip_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
}

/// 卡图容器（data/cards.zip）的版本条目名：打开时校验，缺失/不符 = 不信任该容器，回落目录。
pub const CONTAINER_VERSION_ENTRY: &str = "_kz_cards_v1";
/// 缩略缓存（thumbs.zip）的版本条目名：源图内容或缓存口径变更时 bump，旧缓存自动重建。
const THUMBS_VERSION_ENTRY: &str = "_kz_thumbs_v2";

type Archive = ZipArchive<BufReader<File>>;
type Cache = Mutex<Option<Archive>>;

fn open_archive(path: &Path, version: &str) -> Option<Archive> {
    // 文件缺失是常态（首启缓存未建 / 无容器的目录回落布局，调用方一律传 Some）——静默。
    let file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return None,
    };
    // 文件在但中央目录不可读 = 拷贝中断 / 磁盘坏块（A5 F1）：留痕后不信任容器，回落目录。
    let mut zip = match ZipArchive::new(BufReader::new(file)) {
        Ok(zip) => zip,
        Err(e) => {
            eprintln!("[kz-media] 容器损坏（{path:?}）：{e}");
            return None;
        }
    };
    if zip.by_name(version).is_err() {
        eprintln!("[kz-media] 容器版本不符（{path:?}），缺少 {version}");
        return None;
    }
    Some(zip)
}

/// 卡图资产源：容器优先（[`CONTAINER_VERSION_ENTRY`] 校验通过才信任），目录回落。
/// `read` 按相对 imageRel 路径取原始字节，解码由调用方按内容嗅探（JPEG/WebP 同一入口）。
pub struct CardSource {
    root: PathBuf,
    zip: Cache,
}

impl CardSource {
    /// `root` = 卡图目录；`zip_path` = 容器路径（None = 不用容器）。
    pub fn open(root: PathBuf, zip_path: Option<PathBuf>) -> Self {
        let zip = zip_path.and_then(|p| open_archive(&p, CONTAINER_VERSION_ENTRY));
        Self {
            root,
            zip: Mutex::new(zip),
        }
    }

    /// 容器命中读字节；否则目录文件。都没有 = None。
    /// 条目读取失败（CRC 不符 / 截断，A5 F1）：留痕后穿透到目录回落，不再静默灰底。
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        if let Ok(mut g) = self.zip.lock() {
            if let Some(z) = g.as_mut() {
                if let Ok(mut f) = z.by_name(rel) {
                    let mut buf = Vec::new();
                    match f.read_to_end(&mut buf) {
                        Ok(_) => return Some(buf),
                        Err(e) => eprintln!("[kz-media] 容器条目读取失败 {rel}：{e}，回落目录"),
                    }
                }
            }
        }
        std::fs::read(self.root.join(rel)).ok()
    }

    /// 字节 → 图（内容嗅探：JPEG/WebP 同一入口；格式由容器/文件内容决定，不认扩展名）。
    pub(crate) fn decode(bytes: &[u8]) -> Option<image::DynamicImage> {
        image::load_from_memory(bytes).ok()
    }
}

/// icons 通道的 job：国家/版本图标走文件路径（crate assets，不在容器）；
/// 卡图流（full:/art:/home: 等）走 [`CardSource`]（rel = imageRel）。
#[derive(Debug)]
enum IconJob {
    File(PathBuf),
    Card(String),
}

/// 卡图纹理池：`grid_texture(id, rel)` 确保可用，`poll()` 每帧收割后台加载结果。
pub struct CardMedia {
    source: Arc<CardSource>,
    cache_zip_path: Option<PathBuf>,
    /// 预热完成后打开的只读缓存（None = 未预热 / 打开失败走源图路径）。
    cache_zip: Arc<Cache>,
    // 访问序号只在命中时原地更新，超限插入时才查找最旧的一张。
    grid: HashMap<String, (TextureHandle, u64)>,
    clock: u64,
    pending: HashSet<String>,
    failed: HashSet<String>,
    grid_tx: Sender<(String, String)>,
    rx: Receiver<(String, Option<TextureHandle>)>,
    /// 小图标（国家旗等，T19）：常驻缓存不逐出、不进卡图 zip/FIFO；key = 文件名词干+变体。
    /// 失败集防缺文件每帧重发刷盘；T21 放大浮层全尺寸纹理同通道（key = full:{id}，单槽：换卡清旧）。
    icons: HashMap<String, TextureHandle>,
    // 只有仍在 pending 的同一次请求才可落地，驱逐后允许同名重载。
    icons_pending: HashSet<Arc<str>>,
    icons_failed: HashSet<String>,
    full_key: Option<String>,
    icon_tx: Sender<(Weak<str>, IconJob)>,
    rx_icons: Receiver<(Arc<str>, Option<TextureHandle>)>,
    /// art:* 缩略的 FIFO 顺序（存于 icons 通道；超上限逐出最旧）。
    art_order: Vec<String>,
}

impl CardMedia {
    /// 指定缩略缓存时校验后复用同一份中央目录。None 表示禁用缓存，保留源图尺寸。
    pub fn new(ctx: Context, source: Arc<CardSource>, cache_zip_path: Option<PathBuf>) -> Self {
        let (tx_done, rx) = channel::<(String, Option<TextureHandle>)>();
        // 少量共享消费者，慢图不阻塞其他线程。总在途数由 pending 限制。
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        let thumbnails = cache_zip_path.is_some();
        let archive = cache_zip_path
            .as_deref()
            .and_then(|path| open_archive(path, THUMBS_VERSION_ENTRY));
        let cache_zip = Arc::new(Mutex::new(archive));
        let (grid_tx, jobs) = channel::<(String, String)>();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..workers {
            let worker_ctx = ctx.clone();
            let tx_done = tx_done.clone();
            let cache_zip = cache_zip.clone();
            let source = source.clone();
            let jobs = jobs.clone();
            std::thread::spawn(move || loop {
                // 只在取任务时持锁，解码过程中其他线程可以继续取任务。
                let job = jobs.lock().ok().and_then(|rx| rx.recv().ok());
                let Some((id, rel)) = job else { break };
                let tex = decode_or_cache(&worker_ctx, &source, &rel, &id, &cache_zip, thumbnails);
                if tx_done.send((id, tex)).is_err() {
                    break;
                }
                worker_ctx.request_repaint_after(UPLOAD_DELAY);
            });
        }
        // 小图标通道：条目 ≤ 32 张、单文件几十 KB，单 worker 足够（容量选择，非常量写死）。
        let (tx_icons_done, rx_icons) = channel::<(Arc<str>, Option<TextureHandle>)>();
        let icon_ctx = ctx.clone();
        let (icon_tx, icon_rx_job) = channel::<(Weak<str>, IconJob)>();
        let icon_cache_zip = cache_zip.clone();
        let icon_source = source.clone();
        std::thread::spawn(move || {
            while let Ok((request, job)) = icon_rx_job.recv() {
                let Some(key) = request.upgrade() else {
                    continue;
                };
                // key 前缀承载语义（"full:" 先例）：homeg:* = 首页宣传侧图（T22）落灰度
                //（草图 grayscale(1) 口径）；home:* 同文件彩色版供中图；
                // art:* = 清单行纯卡图缩略（T39，优先读 thumbs.zip 免逐文件刷盘）。
                let grayscale = key.starts_with("homeg:");
                let art = key.starts_with("art:");
                let loaded = match job {
                    IconJob::Card(rel) if art => {
                        art_source(&icon_cache_zip, &key, &icon_source, &rel)
                    }
                    IconJob::Card(rel) => {
                        icon_source.read(&rel).and_then(|b| CardSource::decode(&b))
                    }
                    IconJob::File(path) => {
                        match std::fs::read(&path)
                            .ok()
                            .and_then(|b| CardSource::decode(&b))
                        {
                            Some(img) => Some(img),
                            None => {
                                eprintln!("[kz-media] 图标解码失败 {key}");
                                None
                            }
                        }
                    }
                };
                // 换卡或离页时，跳过已取消任务的像素转换与纹理分配。
                if Arc::strong_count(&key) == 1 {
                    continue;
                }
                let tex = loaded.map(|img| {
                    let img = if art {
                        art_of(&img)
                    } else if grayscale {
                        img.grayscale()
                    } else {
                        img
                    };
                    let color = egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.into_rgba8().as_raw(),
                    );
                    icon_ctx.load_texture(key.to_string(), color, TextureOptions::default())
                });
                if tx_icons_done.send((key, tex)).is_err() {
                    break;
                }
                icon_ctx.request_repaint_after(UPLOAD_DELAY);
            }
        });
        Self {
            source,
            cache_zip_path,
            cache_zip,
            grid: HashMap::new(),
            clock: 0,
            pending: HashSet::new(),
            failed: HashSet::new(),
            grid_tx,
            rx,
            icons: HashMap::new(),
            icons_pending: HashSet::new(),
            icons_failed: HashSet::new(),
            icon_tx,
            full_key: None,
            rx_icons,
            art_order: Vec::new(),
        }
    }

    /// 确保瓦片纹理可用：命中返回 Some；未命中触发后台加载并返回 None（下一帧就绪）。
    pub fn grid_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        if let Some((tex, used)) = self.grid.get_mut(id) {
            self.clock += 1;
            *used = self.clock;
            return Some(tex);
        }
        if self.pending.len() < GRID_IN_FLIGHT
            && !self.pending.contains(id)
            && !self.failed.contains(id)
            && self
                .grid_tx
                .send((id.to_owned(), image_rel.to_owned()))
                .is_ok()
        {
            self.pending.insert(id.to_owned());
        }
        None
    }

    fn submit_icon(&mut self, key: &str, job: IconJob) {
        let token = Arc::<str>::from(key);
        let request = Arc::downgrade(&token);
        self.icons_pending.insert(token);
        if self.icon_tx.send((request, job)).is_err() {
            self.icons_pending.remove(key);
        }
    }

    fn forget_icon(&mut self, key: &str) {
        self.icons.remove(key);
        self.icons_pending.remove(key);
        self.icons_failed.remove(key);
    }

    /// 放大浮层全尺寸纹理（T21）：单槽——换卡即清旧（key = full:{id}），原图 416×585 解码
    /// 走图标通道（无缩放、不进 zip/FIFO）。命中返回 Some；未命中后台解码返回 None
    /// （浮层先以半尺寸瓦片纹理放大显示，就绪后无缝替换）。
    pub fn full_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        let key = format!("full:{id}");
        if self.full_key.as_deref() != Some(key.as_str()) {
            if let Some(old) = self.full_key.replace(key.clone()) {
                self.forget_icon(&old);
            }
        }
        if !self.icons.contains_key(&key)
            && !self.icons_pending.contains(key.as_str())
            && !self.icons_failed.contains(&key)
        {
            self.submit_icon(&key, IconJob::Card(image_rel.to_owned()));
        }
        self.icons.get(&key)
    }

    /// 小图标纹理（T19）：`key` 必须唯一（文件名词干 + 变体，如 ger_k）；命中返回 Some，
    /// 未命中触发后台解码并返回 None（下一帧就绪）。常驻缓存（条目少、体积小，不逐出）；
    /// 换图标文件 = 重启生效（启动时读盘，验收口径「临时换图不改代码」）。
    pub fn icon_texture(&mut self, key: &str, path: &Path) -> Option<&TextureHandle> {
        if !self.icons.contains_key(key)
            && !self.icons_pending.contains(key)
            && !self.icons_failed.contains(key)
        {
            self.submit_icon(key, IconJob::File(path.to_owned()));
        }
        self.icons.get(key)
    }

    /// 清单行纯卡图缩略，按请求顺序限制正在加载及已完成的总张数。
    pub fn art_texture(&mut self, id: &str, image_rel: &str) -> Option<&TextureHandle> {
        let key = format!("art:{id}");
        if !self.icons.contains_key(&key)
            && !self.icons_pending.contains(key.as_str())
            && !self.icons_failed.contains(&key)
        {
            if self.art_order.len() == ART_MAX {
                let old = self.art_order.remove(0);
                self.forget_icon(&old);
            }
            self.art_order.push(key.clone());
            self.submit_icon(&key, IconJob::Card(image_rel.to_owned()));
        }
        self.icons.get(&key)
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
                    if self.grid.len() == CACHE_MAX {
                        if let Some((old, _)) = self.grid.iter().min_by_key(|(_, (_, used))| *used)
                        {
                            let old = old.clone();
                            self.grid.remove(&old);
                        }
                    }
                    self.clock += 1;
                    self.grid.insert(id, (t, self.clock));
                }
                None => {
                    // 缺图不重试（避免每帧刷磁盘）；瓦片保持灰底。
                    self.failed.insert(id);
                }
            }
        }
        while let Ok((key, tex)) = self.rx_icons.try_recv() {
            if !self
                .icons_pending
                .get(&key)
                .is_some_and(|active| Arc::ptr_eq(active, &key))
            {
                continue;
            }
            self.icons_pending.remove(&key);
            match tex {
                Some(t) => {
                    self.icons.insert(key.to_string(), t);
                }
                None => {
                    self.icons_failed.insert(key.to_string());
                }
            }
        }
    }

    /// 取消指定前缀的在途请求并释放纹理。同名新请求拥有独立的身份。
    pub fn evict_icons_prefixed(&mut self, prefix: &str) {
        self.icons.retain(|key, _| !key.starts_with(prefix));
        self.icons_pending.retain(|key| !key.starts_with(prefix));
        self.icons_failed.retain(|key| !key.starts_with(prefix));
        self.art_order.retain(|key| !key.starts_with(prefix));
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

    /// 在途瓦片数（含待收取结果），供真图快照判断何时可以取帧。
    pub fn grid_pending(&self) -> usize {
        self.pending.len()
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
            .map(String::as_str)
            .chain(self.icons_pending.iter().map(AsRef::as_ref))
            .filter(|k| k.starts_with(prefix))
            .count()
    }

    /// 图标纹理是否已完成解码（icons 表命中；pending / failed 不算）——测试等
    /// 「真落地」用（icon_keys_with_prefix 含 pending，等落地场景会假阳性）。
    pub fn icon_loaded(&self, key: &str) -> bool {
        self.icons.contains_key(key)
    }

    /// 主界面首帧已提交。缓存命中时不遍历卡表，缺失时在后台生成并切换句柄。
    pub fn preheat<'a>(&self, cards: impl Iterator<Item = (&'a String, &'a String)>) {
        let Some(path) = &self.cache_zip_path else {
            return;
        };
        if self.cache_zip.lock().is_ok_and(|g| g.is_some()) {
            return;
        }
        let path = path.clone();
        let items: Vec<_> = cards.map(|(id, rel)| (id.clone(), rel.clone())).collect();
        let source = self.source.clone();
        let cache = self.cache_zip.clone();
        std::thread::spawn(move || {
            if let Err(e) = build_cache(&path, &source, items) {
                eprintln!("[kz-media] 缩略图缓存未建成，继续使用源图：{e}");
                return;
            }
            let zip = open_archive(&path, THUMBS_VERSION_ENTRY);
            if let Ok(mut g) = cache.lock() {
                *g = zip;
            }
        });
    }
}

// 在同目录写临时文件，进程中断只留下可复用的临时文件。拿到独占锁后才能截断。
fn build_cache(
    path: &Path,
    source: &CardSource,
    mut items: Vec<(String, String)>,
) -> zip::result::ZipResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("zip.tmp");
    let out = File::options()
        .write(true)
        .read(true)
        .create(true)
        .truncate(false)
        .open(&tmp)?;
    out.try_lock().map_err(std::io::Error::from)?;
    out.set_len(0)?;
    let mut zip = ZipWriter::new(&out);
    // 保持目录局部性，给前台解码与光栅化留出 CPU。队列有界，避免积压整包图片。
    items.sort_unstable_by(|a, b| a.1.cmp(&b.1));
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4));
    std::thread::scope(|scope| -> zip::result::ZipResult<()> {
        let (tx, rx) = std::sync::mpsc::sync_channel(workers);
        for chunk in items.chunks(items.len().div_ceil(workers).max(1)) {
            let tx = tx.clone();
            scope.spawn(move || {
                for (id, rel) in chunk {
                    let Some(img) = source
                        .read(rel)
                        .and_then(|bytes| CardSource::decode(&bytes))
                    else {
                        continue;
                    };
                    let mut jpg = Vec::with_capacity(32 * 1024);
                    let rgb = half_size(img).into_rgb8();
                    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85);
                    if enc
                        .write_image(
                            rgb.as_raw(),
                            rgb.width(),
                            rgb.height(),
                            image::ExtendedColorType::Rgb8,
                        )
                        .is_ok()
                        && tx.send((id, jpg)).is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (id, jpg) in rx {
            zip.start_file(format!("{id}.jpg"), zip_options())?;
            zip.write_all(&jpg)?;
        }
        Ok(())
    })?;
    zip.start_file(THUMBS_VERSION_ENTRY, zip_options())?;
    zip.finish()?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// 图片字节 → (宽, 高)（内容嗅探，坑 #70：不认扩展名）。失败 = None（非法/不支持格式）。
/// T59 白板外部图片导入用（解码能力集中在 kz-media，kz-app 不直依赖 image 的纪律同
/// `texture_from_bytes`）。
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// 图片字节 → 存储扩展名（旧版 `_MIME_EXT` 口径：png→png、jpeg→jpg、webp→webp）。
/// 白板只接收这三种格式。即使 DIY 开启了 GIF 解码，白板也不保存 GIF。
pub fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => Some("png"),
        image::ImageFormat::Jpeg => Some("jpg"),
        image::ImageFormat::WebP => Some("webp"),
        _ => None,
    }
}

/// RGBA8 像素 → PNG 文件字节（T60 白板导出；deck_image::render_png 同款编码出口）。
/// 输入 = 行主序 4 字节/像素，长度必须 = (w×h)×4。失败 = None（尺寸/长度不符）。
pub fn encode_png_rgba(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let buf = image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let mut out = Vec::new();
    buf.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// 只在锁内复制压缩字节，解码及源图回退都不占缓存锁。
fn cached_image(cache: &Cache, id: &str) -> Option<image::DynamicImage> {
    let mut bytes = Vec::new();
    {
        let mut guard = cache.lock().ok()?;
        let mut entry = guard.as_mut()?.by_name(&format!("{id}.jpg")).ok()?;
        bytes.reserve(32 * 1024);
        entry.read_to_end(&mut bytes).ok()?;
    }
    CardSource::decode(&bytes)
}

fn decode_or_cache(
    ctx: &Context,
    source: &CardSource,
    rel: &str,
    id: &str,
    cache_zip: &Cache,
    thumbnails: bool,
) -> Option<TextureHandle> {
    #[cfg(debug_assertions)]
    let t0 = std::time::Instant::now();
    let cached = cached_image(cache_zip, id);
    #[cfg(debug_assertions)]
    let from_zip = cached.is_some();
    // 预热中也只保留半尺寸瓦片，DIY 的绝对路径已经指向缩略图。
    let image = match cached {
        Some(img) => img,
        None => {
            let bytes = source.read(rel)?;
            let Some(img) = CardSource::decode(&bytes) else {
                eprintln!("[kz-media] 瓦片解码失败 {id}");
                return None;
            };
            if thumbnails && !Path::new(rel).is_absolute() {
                half_size(img)
            } else {
                img
            }
        }
    };
    let rgba = image.into_rgba8();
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
/// 未命中 / 缓存未打开回落 CardSource（容器/目录）。
fn art_source(
    cache_zip: &Cache,
    key: &str,
    source: &CardSource,
    rel: &str,
) -> Option<image::DynamicImage> {
    let id = key.strip_prefix("art:")?;
    let image = cached_image(cache_zip, id).or_else(|| CardSource::decode(&source.read(rel)?));
    if image.is_none() {
        eprintln!("[kz-media] art 源图解码失败 {key}");
    }
    image
}

/// 源图 → 半尺寸图（瓦片纹理口径 208×293）。
fn half_size(img: image::DynamicImage) -> image::DynamicImage {
    let w = (img.width() / 2).max(1);
    let h = (img.height() / 2).max(1);
    img.resize_exact(w, h, image::imageops::FilterType::Triangle)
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

    fn test_media() -> CardMedia {
        CardMedia::new(
            Context::default(),
            Arc::new(CardSource::open(PathBuf::from(".kz-no-media"), None)),
            None,
        )
    }

    #[test]
    fn grid_limits_in_flight_and_retries_after_poll() {
        let mut media = test_media();
        for id in 0..GRID_IN_FLIGHT + 20 {
            media.grid_texture(&id.to_string(), "missing");
        }
        assert_eq!(media.grid_pending(), GRID_IN_FLIGHT);
        let deferred = GRID_IN_FLIGHT.to_string();
        assert!(!media.pending.contains(&deferred));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while media.grid_pending() > 0 {
            assert!(std::time::Instant::now() < deadline);
            media.poll();
            std::thread::yield_now();
        }
        media.grid_texture("0", "missing");
        assert_eq!(media.grid_pending(), 0, "真实缺图不反复读取");
        media.grid_texture(&deferred, "missing");
        assert_eq!(media.grid_pending(), 1, "因限流推迟的请求下一帧可重试");
    }

    #[test]
    fn grid_evicts_least_recently_used() {
        let mut media = test_media();
        let ctx = Context::default();
        let texture = ctx.load_texture(
            "grid",
            egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
            TextureOptions::default(),
        );
        let (tx, rx) = channel();
        media.rx = rx;
        for i in 0..CACHE_MAX {
            tx.send((i.to_string(), Some(texture.clone()))).unwrap();
        }
        media.poll();
        assert!(media.grid_texture("0", "").is_some());
        tx.send(("new".into(), Some(texture))).unwrap();
        media.poll();
        assert_eq!(media.grid_len(), CACHE_MAX);
        assert!(media.grid.contains_key("0"));
        assert!(!media.grid.contains_key("1"));
    }

    #[test]
    fn stale_icon_cannot_replace_new_request_or_resurrect_old_entry() {
        let mut media = test_media();
        let (tx, rx) = channel();
        media.rx_icons = rx;
        let (jobs, _rx) = channel();
        media.icon_tx = jobs;
        let token = |m: &CardMedia, key: &str| m.icons_pending.get(key).unwrap().clone();
        media.full_texture("a", "");
        let old = token(&media, "full:a");
        media.full_texture("b", "");
        let b = token(&media, "full:b");
        media.full_texture("a", "");
        let tex = Context::default().load_texture(
            "a",
            egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
            TextureOptions::default(),
        );
        tx.send((old, None)).unwrap();
        tx.send((b, Some(tex.clone()))).unwrap();
        media.poll();
        assert_eq!(media.icon_keys_with_prefix("full:"), 1);
        assert!(!media.icons_failed.contains("full:a"));
        tx.send((token(&media, "full:a"), Some(tex.clone())))
            .unwrap();
        media.poll();
        assert!(media.icon_loaded("full:a"));
        for i in 0..=ART_MAX {
            media.art_texture(&i.to_string(), "");
            tx.send((token(&media, &format!("art:{i}")), Some(tex.clone())))
                .unwrap();
        }
        media.poll();
        assert_eq!(media.art_len(), ART_MAX);
        assert!(!media.icon_loaded("art:0"));
    }

    /// T59：图片字节按内容嗅探——尺寸/扩展名与内容一致（坑 #70：不认扩展名）。
    #[test]
    fn image_dimensions_and_ext_sniff_by_content() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(123, 45)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(image_dimensions(&png), Some((123, 45)));
        assert_eq!(image_ext(&png), Some("png"));
        // 同一段字节换存为 .jpg 后缀文件内容不变（卡图同款形态）→ 仍按内容识别为
        // png——扩展名不参与判定（坑 #70 口径）。
        assert_eq!(image_ext(&png), Some("png"));
        // 非图片字节 → None。
        assert_eq!(image_dimensions(b"not-an-image"), None);
        assert_eq!(image_ext(b"not-an-image"), None);
    }

    /// T60：RGBA → PNG 编码往返（尺寸保真、无损读回）。
    #[test]
    fn encode_png_rgba_roundtrip() {
        // 3×2 纯色块。
        let mut rgba = Vec::new();
        for y in 0..2u32 {
            for x in 0..3u32 {
                rgba.extend_from_slice(&[(10 + x) as u8, (20 + y) as u8, 66, 255]);
            }
        }
        let png = encode_png_rgba(&rgba, 3, 2).expect("编码成功");
        let back = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((back.width(), back.height()), (3, 2));
        assert_eq!(back.as_raw().as_slice(), rgba.as_slice(), "无损往返");
        // 长度不符 → None（脏输入防线）。
        assert!(encode_png_rgba(&rgba[..4], 3, 2).is_none());
    }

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

    #[test]
    fn cache_rebuild_reuses_interrupted_file_and_respects_other_writer() {
        let dir = std::env::temp_dir().join(format!("kz-cache-rebuild-{}", std::process::id()));
        let path = dir.join("cache/thumbs.zip");
        let tmp = path.with_extension("zip.tmp");
        let source = CardSource::open(dir.clone(), None);
        std::fs::create_dir_all(&dir).unwrap();
        let png = encode_png_rgba(&[255; 8 * 6 * 4], 8, 6).unwrap();
        std::fs::write(dir.join("demo.png"), png).unwrap();
        let items = || vec![("demo".to_string(), "demo.png".to_string())];
        build_cache(&path, &source, items()).unwrap();
        let zip = open_archive(&path, THUMBS_VERSION_ENTRY).expect("首次自动建目录");
        assert!(zip.index_for_name("demo.jpg").is_some());
        drop(zip);
        assert!(open_archive(&path, "_wrong_version").is_none());

        std::fs::write(&path, b"bad zip").unwrap();
        std::fs::write(&tmp, b"in progress").unwrap();
        let lock = File::options().read(true).write(true).open(&tmp).unwrap();
        lock.try_lock().unwrap();
        assert!(build_cache(&path, &source, items()).is_err());
        drop(lock);
        assert_eq!(std::fs::read(&path).unwrap(), b"bad zip");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"in progress");
        build_cache(&path, &source, items()).unwrap();
        assert!(!tmp.exists());
        let cache = Mutex::new(open_archive(&path, THUMBS_VERSION_ENTRY));
        let img = cached_image(&cache, "demo").unwrap();
        assert_eq!((img.width(), img.height()), (4, 3));
        drop(cache);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn grid_before_cache_uses_half_size_but_preserves_diy_thumbnail() {
        let dir = std::env::temp_dir().join(format!("kz-grid-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("demo.png");
        std::fs::write(&file, encode_png_rgba(&[255; 8 * 6 * 4], 8, 6).unwrap()).unwrap();
        let source = CardSource::open(dir.clone(), None);
        let ctx = Context::default();
        let cache = Mutex::new(None);
        let grid = decode_or_cache(&ctx, &source, "demo.png", "card", &cache, true).unwrap();
        let diy =
            decode_or_cache(&ctx, &source, file.to_str().unwrap(), "diy", &cache, true).unwrap();
        let raw = decode_or_cache(&ctx, &source, "demo.png", "raw", &cache, false).unwrap();
        assert_eq!(raw.resolution(), [8, 6]);
        assert_eq!(grid.resolution(), [4, 3]);
        assert_eq!(diy.resolution(), [8, 6]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// T39：缩略优先读 thumbs.zip（生产路径 = 免逐文件刷盘），未命中回落 CardSource。
    #[test]
    fn art_source_prefers_zip_then_card_source() {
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
            ZipArchive::new(BufReader::new(File::open(&zip_path).unwrap())).unwrap(),
        )));
        let source = Arc::new(CardSource::open(dir.clone(), None));
        let hit = art_source(&zip, "art:demo", &source, "missing.jpg").expect("zip 命中");
        assert_eq!((hit.width(), hit.height()), (208, 293));
        // 未命中 → CardSource（容器/目录）；两者都没有 → None（不 panic）。
        let src = dir.join("plain.png");
        std::fs::write(&src, &png).unwrap();
        assert!(art_source(&zip, "art:plain", &source, "plain.png").is_some());
        assert!(art_source(&zip, "art:none", &source, "none.png").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CardSource：容器命中优先、目录回落、版本条目不符不信任容器（回落目录）。
    #[test]
    fn card_source_container_first_then_dir() {
        let dir = std::env::temp_dir().join(format!("kz-media-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 目录文件 = PNG 字节；容器条目 = 同名 WebP 内容（解码按内容嗅探）。
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(10, 20)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(dir.join("a.jpg"), &png).unwrap();
        let zip_path = dir.join("cards.zip");
        {
            let mut zw = ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            zw.start_file(CONTAINER_VERSION_ENTRY, zip_options())
                .unwrap();
            zw.start_file("a.jpg", zip_options()).unwrap();
            zw.write_all(b"not-an-image").unwrap(); // 容器优先命中 → 解码失败（区别于目录的合法 PNG）
            zw.finish().unwrap();
        }
        let src = CardSource::open(dir.clone(), Some(zip_path.clone()));
        // 容器命中：字节与目录不同（读的是容器条目）。
        assert_eq!(src.read("a.jpg").unwrap(), b"not-an-image");
        assert!(CardSource::decode(&src.read("a.jpg").unwrap()).is_none());
        // 目录回落：容器没有的条目走目录文件。
        assert_eq!(src.read("missing-in-zip.jpg"), None);
        std::fs::write(dir.join("b.jpg"), &png).unwrap();
        assert!(CardSource::decode(&src.read("b.jpg").unwrap()).is_some());
        // 版本条目缺失 = 不信任容器 → 全走目录。
        let no_ver = dir.join("no-ver.zip");
        {
            let mut zw = ZipWriter::new(std::fs::File::create(&no_ver).unwrap());
            zw.start_file("a.jpg", zip_options()).unwrap();
            zw.write_all(b"not-an-image").unwrap();
            zw.finish().unwrap();
        }
        let fallback = CardSource::open(dir.clone(), Some(no_ver));
        assert_eq!(fallback.read("a.jpg").unwrap(), png);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A5 F1：容器条目数据区损坏（Stored 原样落盘 → 篡改一个字节 = CRC 必失败）→
    /// 记日志并回落目录同名字节，不再静默 None（灰底无痕迹）；容器整体坏（中央目录
    /// 不可读）同样不信任容器、走目录。
    #[test]
    fn card_source_corrupt_entry_or_archive_falls_back_to_dir() {
        let dir = std::env::temp_dir().join(format!("kz-media-crc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(10, 20)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(dir.join("a.jpg"), &png).unwrap();
        let zip_path = dir.join("cards.zip");
        {
            let mut zw = ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            zw.start_file(CONTAINER_VERSION_ENTRY, zip_options())
                .unwrap();
            zw.start_file("a.jpg", zip_options()).unwrap();
            zw.write_all(b"0123456789").unwrap();
            zw.finish().unwrap();
        }
        // 篡改条目数据区一个字节：版本条目不动（容器仍可打开），该条目读取必 CRC 失败。
        let mut raw = std::fs::read(&zip_path).unwrap();
        let pos = raw
            .windows(b"0123456789".len())
            .position(|w| w == b"0123456789")
            .expect("Stored 条目内容原样落盘");
        raw[pos] ^= 0xFF;
        std::fs::write(&zip_path, raw).unwrap();

        let src = CardSource::open(dir.clone(), Some(zip_path.clone()));
        // 修复前：CRC 失败 → 静默 None（不走目录）；修复后：日志 + 目录回落。
        assert_eq!(
            src.read("a.jpg").as_deref(),
            Some(png.as_slice()),
            "条目损坏回落目录同名字节"
        );
        // 容器整体坏（中央目录不可读）→ 不信任容器，同样走目录。
        let bad = dir.join("bad.zip");
        std::fs::write(&bad, b"bad zip").unwrap();
        let fallback = CardSource::open(dir.clone(), Some(bad));
        assert_eq!(
            fallback.read("a.jpg").as_deref(),
            Some(png.as_slice()),
            "坏容器回落目录同名字节"
        );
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
