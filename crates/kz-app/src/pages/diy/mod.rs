//! DIY 编辑器（T77 三栏，批次 a）：344 | 自适应 | 344 三栏（样机 11 `tool.diy`）。
//!
//! 文件分工：[`state`]（纯数据状态）、[`left`]（左栏 Common 表单）、
//! [`canvas`]（中栏画布 / M-17 视图）、[`right`]（右栏导出与库）、
//! [`render_job`]（后台渲染链 + 样式映射 + 缩略重采样）。
//!
//! 本文件：页面壳（三栏布局 / 滚动）、渲染链编排（防抖 → 发请求 → poll 采纳 →
//! 上传纹理）、保存编排（等最新帧出缩略图 → store 落库）、预览浮层。
//!
//! 静止零重绘（#67/#106）：无渲染请求、无动效时不发 repaint；渲染请求待发期
//! `request_repaint_after(防抖余时)` 一次唤醒，回包到位再醒一帧——事件驱动的
//! sw 循环下编辑停手即静止。纹理上传 = `ColorImage::from_rgba_unmultiplied`
//! （kz-media diy_render 输出直通 alpha RGBA，同 kz-media::texture_from_bytes
//! 的解码终点，省一次 PNG 编解码回路）。
//!
//! App 装配：[`DiyAssets`]（CardMake 目录 + 字体根序）由 `build_app_ctx` 注入
//! （生产先 fonts-private 后 fonts；测试 harness 仅 fonts，决策 #46）。

pub mod canvas;
pub mod left;
pub mod render_job;
pub mod right;
pub mod state;

use std::path::PathBuf;
use std::sync::Arc;

use egui::{vec2, Pos2, Rect, Sense, Vec2};
use image::RgbaImage;
use kz_core::Rng;
use kz_media::CardMedia;

use crate::style;
use crate::widgets::{browse, modal, overlay::Overlay, pixel, toast::Kind};

use render_job::{ArtInput, RenderJob};
use state::{DiyEditorState, SaveState};

/// 防抖时长（旧版 scheduleRender 35ms 口径）。
pub const RENDER_DEBOUNCE: f64 = 0.035;

/// 渲染资源装配（App 注入；本层不写死路径）。
#[derive(Debug, Clone)]
pub struct DiyAssets {
    /// `data/diy-assets/CardMake/`（卡框 / 国家 / 种类 / 稀有度等素材根）。
    pub card_make_dir: PathBuf,
    /// 字体根按序（生产 = fonts-private → fonts；测试 = fonts）。
    pub font_roots: Vec<PathBuf>,
}

/// DIY 编辑器页（App 挂 `diy_editor`；状态见 [`DiyEditorState`]）。
pub struct DiyPage {
    /// 编辑器纯数据状态（工作副本 / 模式 / 视图 / 渲染记账）。
    pub st: DiyEditorState,
    /// 页内提示上报（app.rs 转 toast）。
    pub notice: Option<(Kind, String)>,
    /// 「选择插画」点击上报（app.rs rfd，页面不自持文件 IO）。
    pub requested_art_pick: bool,
    /// 卡已持久化（保存过 / 载入过）——「重新发号」只对未入库的卡放行（换码会
    /// 孤立版本历史，偏差留审）。
    pub persisted: bool,
    renderer: render_job::Renderer,
    texture: Option<egui::TextureHandle>,
    /// 最近一帧完成渲染的 RGBA（缩略重采样 / 保存用；1000×1404 ≈ 5.6MB 常驻）。
    last_rgba: Option<Arc<RgbaImage>>,
    last_size: (u32, u32),
    preview: modal::Modal,
    /// 预览面板矩形（最近一帧；kittest 取点击位用）。
    preview_rect: Option<Rect>,
    left_scroll: f32,
    right_scroll: f32,
    booted: bool,
}

impl Default for DiyPage {
    fn default() -> Self {
        Self::new(DiyAssets {
            card_make_dir: PathBuf::from("data/diy-assets/CardMake"),
            font_roots: Vec::new(),
        })
    }
}

impl DiyPage {
    pub fn new(assets: DiyAssets) -> Self {
        Self::new_with_ctx(egui::Context::default(), assets)
    }

    /// 带上下文构造（bin / harness 在 `with_context_setup` 里拿到 ctx 后调用）。
    pub fn new_with_ctx(ctx_clone: egui::Context, assets: DiyAssets) -> Self {
        Self {
            st: DiyEditorState::default(),
            notice: None,
            requested_art_pick: false,
            persisted: false,
            renderer: render_job::Renderer::spawn(
                ctx_clone,
                assets.card_make_dir,
                assets.font_roots,
            ),
            texture: None,
            last_rgba: None,
            last_size: (state::CANVAS_W, state::CANVAS_H),
            preview: modal::Modal::new(),
            preview_rect: None,
            left_scroll: 0.0,
            right_scroll: 0.0,
            booted: false,
        }
    }

    /// 插画入栈（app.rs rfd 选件后调用）：8MB + 魔数校验走
    /// [`kz_core::diy::decode_image`]，解码 → RGBA，超长边限幅 4096（防 8MB 图
    /// 爆出百 MB 级位图，偏差留审），置脏排渲染。
    pub fn set_art(&mut self, bytes: Vec<u8>, file_name: String, now: f64) -> Result<(), String> {
        let url = format!("data:;base64,{}", render_job::base64_encode(&bytes));
        let (raw, _ext) = kz_core::diy::decode_image(&url).map_err(|e| e.to_string())?;
        let mut img = image::load_from_memory(&raw)
            .map_err(|e| format!("图片解码失败：{e}"))?
            .to_rgba8();
        if img.width().max(img.height()) > 4096 {
            let (w, h) = (img.width(), img.height());
            let k = 4096.0 / w.max(h) as f32;
            let (nw, nh) = ((w as f32 * k) as u32, (h as f32 * k) as u32);
            img = RgbaImage::from_raw(
                nw.max(1),
                nh.max(1),
                render_job::downscale_rgba(img.as_raw(), w, h, nw.max(1), nh.max(1)),
            )
            .ok_or_else(|| "图片缩放失败".to_owned())?;
        }
        self.st.art = Some(Arc::new(img));
        self.st.art_name = file_name;
        self.st.art_data_url = Some(url);
        self.st.mark_dirty(now);
        Ok(())
    }

    // ===== 测试 / 取证只读通道 =====

    /// 画布纹理句柄（快照 / 探针用）。
    pub fn texture_handle(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }

    /// 预览浮层可见（含关闭动画期）。
    pub fn preview_active(&self) -> bool {
        self.preview.active()
    }

    /// 预览浮层完全打开（关闭动画中为 false）。
    pub fn preview_open(&self) -> bool {
        self.preview.live()
    }

    /// 预览面板中心（最近一帧布局）。
    pub fn preview_panel_center(&self) -> egui::Pos2 {
        self.preview_rect.unwrap_or(egui::Rect::NOTHING).center()
    }

    /// 一帧。`store` = 用户库句柄（发号 / 保存；kittest 无库 = None）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        mut store: Option<&mut kz_store::Store>,
        media: &mut CardMedia,
        icon_dir: &std::path::Path,
    ) {
        let ctx = ui.ctx().clone();
        let avail = ui.available_rect_before_wrap();
        // 页面底（坑 #38：显式铺白底）。
        ui.painter().rect_filled(avail, 0.0, style::BG);

        // 首帧：发号 + 列表缓存 + 首渲染 + M-17 动画 id 预热（坑 #19：首次出现的
        // animate id 直达目标值——不预热则首次档位切换无过渡）。
        if !self.booted {
            self.booted = true;
            if let Some(s) = store.as_deref_mut() {
                if self.st.card.code.is_empty() {
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or(0);
                    if let Ok(code) = s.diy_card_next_code(&mut Rng::new(seed)) {
                        self.st.card.code = code;
                    }
                }
                if let Ok(list) = s.diy_card_list() {
                    self.st.cards_cache = list;
                }
            }
            self.st.render_due = Some(ctx.time());
            ctx.animate_value_with_time(
                egui::Id::unique("diy_zoom_gen"),
                0.0,
                style::MOTION_CANVAS_ZOOM.open_dur,
            );
        }

        // 渲染链：回包采纳 → 防抖到点发请求 → 待发期一次唤醒（静止零重绘）。
        self.poll_render(&ctx);
        if let Some(due) = self.st.render_due {
            if ctx.time() >= due {
                self.st.render_due = None;
                self.dispatch_render();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                    (due - ctx.time()).max(0.001),
                ));
            }
        }

        // 保存挂起：最新帧到位才落库（保存前强制渲染最新帧出缩略图）。
        if self.st.save_requested && !self.st.render_pending() {
            match store.as_deref_mut() {
                Some(s) => self.do_save(s),
                None => {
                    self.st.save_requested = false;
                    self.st.save = SaveState::Dirty;
                    self.notice = Some((Kind::Warn, "用户库未打开，未保存".to_owned()));
                }
            }
        }

        // ── 三栏布局（344 | 自适应 | 344；A.css tool.diy 列宽）──
        let col_w = 344.0;
        let left = Rect::from_min_max(
            avail.left_top(),
            Pos2::new(avail.left() + col_w, avail.bottom()),
        );
        let right = Rect::from_min_max(
            Pos2::new(avail.right() - col_w, avail.top()),
            avail.right_bottom(),
        );
        let mid = Rect::from_min_max(
            Pos2::new(left.right(), avail.top()),
            Pos2::new(right.left(), avail.bottom()),
        );
        let pp = ui.ctx().pixels_per_point();
        let hair_ink = egui::Stroke::new(pixel::phys_width(1.0, pp), style::INK);
        // 栏分隔（A.css iw-l border-right / iw-m border-right = 1px ink）。
        pixel::line(
            ui.painter(),
            [left.right_top(), left.right_bottom()],
            hair_ink,
        );
        pixel::line(
            ui.painter(),
            [mid.right_top(), mid.right_bottom()],
            hair_ink,
        );

        // 左栏（滚动 + 表单）。
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left));
        let mut action = left::LeftAction::None;
        browse::scroll_region(
            &mut lui,
            egui::Id::unique("diy_left_scroll"),
            &mut self.left_scroll,
            false,
            false,
            |sc| {
                action = left::show(sc, &mut self.st);
            },
        );
        if action == left::LeftAction::PickArt {
            self.requested_art_pick = true;
        }

        // 中栏（bar + 画布 + foot）。
        let mut mui = ui.new_child(egui::UiBuilder::new().max_rect(mid));
        canvas::show(&mut mui, &mut self.st, self.texture.as_ref());

        // 右栏（滚动 + 导出与库）。
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right));
        let mut raction = right::RightAction::None;
        browse::scroll_region(
            &mut rui,
            egui::Id::unique("diy_right_scroll"),
            &mut self.right_scroll,
            false,
            false,
            |sc| {
                raction = right::show(sc, &mut self.st, media, icon_dir);
            },
        );
        match raction {
            right::RightAction::None => {}
            right::RightAction::Save => self.request_save(&ctx, store.as_deref_mut()),
            right::RightAction::CopyCode => {
                let code = self.st.card.code.clone();
                ctx.copy_text(code);
                self.notice = Some((Kind::Success, "已复制导入码".to_owned()));
            }
            right::RightAction::NewCode => {
                if self.persisted {
                    self.notice = Some((
                        Kind::Warn,
                        "已入库的卡不能换码（会孤立版本历史）".to_owned(),
                    ));
                } else if let Some(s) = store {
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or(0);
                    let mut rng = Rng::new(seed);
                    match s.diy_card_next_code(&mut rng) {
                        Ok(code) => {
                            self.notice = Some((Kind::Success, format!("已换发导入码 {code}")));
                            self.st.card.code = code;
                            self.st.mark_dirty(ctx.time());
                        }
                        Err(e) => {
                            self.notice = Some((Kind::Error, format!("发号失败：{e}")));
                        }
                    }
                } else {
                    self.notice = Some((Kind::Warn, "用户库未打开，无法发号".to_owned()));
                }
            }
            right::RightAction::Preview => self.preview.open(ctx.time()),
        }

        // 预览浮层（M-06 外壳；全屏显示当前纹理）。
        self.show_preview(ui);
    }

    // ===== 渲染链 =====

    /// 帧首排空回包：id 匹配才采纳（过期丢弃，T70 同式），上传纹理。
    fn poll_render(&mut self, ctx: &egui::Context) {
        let Some(done) = self.renderer.try_recv() else {
            return;
        };
        if done.id != self.st.render_seq {
            return; // 过期回包（已发更新的请求）——丢弃，纹理保持旧帧。
        }
        match done.result {
            Ok(img) => {
                let size = [img.width() as usize, img.height() as usize];
                let arc = Arc::new(img);
                let color = egui::ColorImage::from_rgba_unmultiplied(size, arc.as_raw());
                match &mut self.texture {
                    Some(tex) => tex.set(color, egui::TextureOptions::default()),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "diy_canvas",
                            color,
                            egui::TextureOptions::default(),
                        ));
                    }
                }
                self.last_rgba = Some(arc);
                self.last_size = (size[0] as u32, size[1] as u32);
                self.st.done_seq = done.id;
                ctx.request_repaint();
            }
            Err(e) => {
                self.st.done_seq = done.id;
                self.notice = Some((Kind::Error, e));
            }
        }
    }

    /// 防抖到点：装配渲染请求发后台（自增 id；latest-wins）。
    fn dispatch_render(&mut self) {
        self.st.render_seq += 1;
        let job = RenderJob {
            id: self.st.render_seq,
            style: render_job::build_style(&self.st.card, self.st.mode),
            art: self
                .st
                .art
                .as_ref()
                .map(|a| ArtInput::from_card(a.clone(), &self.st.card)),
        };
        self.renderer.send(job);
    }

    // ===== 保存编排 =====

    /// 点保存：有在途渲染 / 防抖未到 → 挂起等最新帧；否则立即落库。
    fn request_save(&mut self, ctx: &egui::Context, store: Option<&mut kz_store::Store>) {
        if store.is_none() {
            self.notice = Some((Kind::Warn, "用户库未打开，未保存".to_owned()));
            return;
        }
        if self.st.render_pending() {
            self.st.save = SaveState::Saving;
            self.st.save_requested = true;
            if self.st.render_due.is_none() {
                // 已在途（seq≠done）——等回包即可；无需再排请求。
            } else {
                self.st.render_due = Some(ctx.time());
            }
            ctx.request_repaint();
        } else if let Some(s) = store {
            self.do_save(s);
        }
    }

    /// 落库：diy_card_save（新卡发号 / 旧卡 version+1）→ 插画落盘 → 缩略落盘 →
    /// 列表缓存刷新。失败保留 dirty（不丢改动）。
    fn do_save(&mut self, store: &mut kz_store::Store) {
        self.st.save_requested = false;
        self.st.save = SaveState::Saving;
        let card = self.st.card.clone();
        let client_code = if card.code.is_empty() {
            None
        } else {
            Some(card.code.as_str())
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        match store.diy_card_save(
            &card,
            client_code,
            &mut Rng::new(seed),
            &kz_store::now_iso(),
        ) {
            Ok(saved) => {
                let code = saved.code.clone();
                // 插画落盘（旧版 payload image 同口径：每次保存原样重传覆盖）。
                if let Some(url) = self.st.art_data_url.clone() {
                    if let Err(e) = store.diy_image_put(&code, &url) {
                        self.notice = Some((Kind::Error, format!("插画落盘失败：{e}")));
                    }
                }
                // 成品缩略（416×585，官方卡图尺寸；thumbCanvas 口径）。
                if let (Some(rgba), (w, h)) = (&self.last_rgba, self.last_size) {
                    if w == state::CANVAS_W && h == state::CANVAS_H {
                        let thumb = render_job::downscale_rgba(rgba.as_raw(), w, h, 416, 585);
                        if let Some(url) = render_job::png_data_url(&thumb, 416, 585) {
                            if let Err(e) = store.diy_thumb_put(&code, &url) {
                                self.notice = Some((Kind::Error, format!("缩略图落盘失败：{e}")));
                            }
                        }
                    }
                }
                self.st.card = saved;
                self.st.save = SaveState::Saved;
                self.st.dirty = false;
                self.persisted = true;
                self.notice = Some((Kind::Success, format!("已保存到 DIY 库：{code}")));
                if let Ok(list) = store.diy_card_list() {
                    self.st.cards_cache = list;
                }
            }
            Err(e) => {
                self.st.save = SaveState::Dirty;
                self.notice = Some((Kind::Error, format!("保存失败：{e}")));
            }
        }
    }

    // ===== 预览浮层 =====

    /// 预览（Y10 第三钮）：遮罩 + 居中面板，全屏显示当前纹理；遮罩 / 面板点击关闭。
    /// M-06 外壳手写（modal::panel 的 content 闭包签名拿不到 self 纹理句柄）。
    fn show_preview(&mut self, ui: &mut egui::Ui) {
        if !self.preview.active() {
            return;
        }
        let Some((t, done)) = self.preview.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.preview.finish();
            return;
        }
        if self.preview.mask_clicked(ui, t) {
            return;
        }
        let avail = ui.max_rect();
        // 面板 = 纹理按 1000:1404 适配（留 12% 高余量 / 20% 宽余量）。
        let max_h = avail.height() * 0.88;
        let max_w = avail.width() * 0.8;
        let h = max_h.min(max_w * state::CANVAS_H as f32 / state::CANVAS_W as f32);
        let w = h * state::CANVAS_W as f32 / state::CANVAS_H as f32;
        let alpha = t.clamp(0.0, 1.0);
        let panel = pixel::snap_rect(
            Rect::from_center_size(
                Pos2::new(avail.center().x, avail.center().y + Overlay::rise_offset(t)),
                vec2(w + 16.0, h + 16.0),
            ),
            ui.ctx().pixels_per_point(),
        );
        self.preview_rect = Some(panel);
        let tex = self.texture.clone();
        let mut close = false;
        egui::Area::new(egui::Id::unique("diy_preview"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.left_top())
            .show(ui.ctx(), |pui| {
                pui.set_max_size(panel.size());
                pui.scope(|pui| {
                    pui.set_opacity(alpha);
                    let p = pui.painter().clone();
                    p.rect_filled(panel, 0.0, style::BG);
                    pixel::stroke_rect(
                        &p,
                        panel,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(tex) = &tex {
                        let rect = pixel::snap_rect(
                            fit_rect(
                                panel.shrink(8.0),
                                state::CANVAS_W as f32,
                                state::CANVAS_H as f32,
                            ),
                            pui.ctx().pixels_per_point(),
                        );
                        // 坑 #23：第 4 参是 tint（恒白 = 原样显示）。
                        p.image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        pixel::stroke_rect(
                            &p,
                            rect,
                            egui::Stroke::new(1.0, style::INK),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let resp = pui.allocate_rect(panel, Sense::click());
                    if resp.clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.preview.close(ui.ctx().time());
        }
    }
}

/// 保持比例适配（contain）。
fn fit_rect(avail: Rect, w: f32, h: f32) -> Rect {
    let k = (avail.width() / w).min(avail.height() / h);
    let size = Vec2::new(w * k, h * k);
    Rect::from_center_size(avail.center(), size)
}
