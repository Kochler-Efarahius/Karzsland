//! kz-media · 卡图纹理最小实现（方案 A 卡牌网格所需）：后台线程解码 → egui 纹理 + FIFO 缓存。
//!
//! 网格纹理按半尺寸解码（≈208×293 RGBA ≈244KB/张，缓存上限 160 张 ≈39MB，tech-design §7 预算内）；
//! 详情面板沿用半尺寸纹理（显示宽 280px，1.35× 放大可接受，全尺寸单槽留待需要时再加）。
//! 平台无关：路径由调用方注入，解码在本地线程，不碰平台 API。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Context, TextureHandle, TextureOptions};

/// 网格纹理缓存上限。
const CACHE_MAX: usize = 160;

/// 卡图纹理池：`grid_texture(id, rel)` 确保可用，`poll()` 每帧收割后台加载结果。
pub struct CardMedia {
    root: PathBuf,
    grid: HashMap<String, TextureHandle>,
    order: Vec<String>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<(String, PathBuf)>,
    rx: Receiver<(String, Option<TextureHandle>)>,
}

impl CardMedia {
    /// `root` = 卡图根目录（data/卡牌图片_images）。
    pub fn new(ctx: Context, root: PathBuf) -> Self {
        let (tx, rx_job) = channel::<(String, PathBuf)>();
        let (tx_done, rx) = channel::<(String, Option<TextureHandle>)>();
        let worker_ctx = ctx.clone();
        std::thread::spawn(move || {
            while let Ok((id, path)) = rx_job.recv() {
                let tex = decode_half(&worker_ctx, &path, &id);
                let _ = tx_done.send((id, tex));
            }
        });
        Self {
            root,
            grid: HashMap::new(),
            order: Vec::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            tx,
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
            let _ = self.tx.send((id.to_owned(), path));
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

    fn touch(&mut self, id: &str) {
        if let Some(pos) = self.order.iter().position(|x| x == id) {
            let v = self.order.remove(pos);
            self.order.push(v);
        }
    }
}

fn decode_half(ctx: &Context, path: &PathBuf, id: &str) -> Option<TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let w = (img.width() / 2).max(1);
    let h = (img.height() / 2).max(1);
    let small = img.resize_exact(w, h, image::imageops::FilterType::Triangle);
    let rgba = small.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(id, color, TextureOptions::default()))
}
