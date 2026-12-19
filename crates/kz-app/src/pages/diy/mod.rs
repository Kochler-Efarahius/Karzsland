//! DIY 编辑器（T77 三栏）：344 | 自适应 | 344 三栏（样机 11 `tool.diy`）。
//!
//! 文件分工：[`state`]（纯数据状态）、[`left`]（左栏四模式表单）、
//! [`canvas`]（中栏画布 / M-17 视图）、[`right`]（右栏导出 / 版本 / DIY 库 /
//! 本地模板库）、[`render_job`]（后台渲染链 + 样式映射 + 缩略重采样）。
//!
//! 本文件：页面壳（三栏布局 / 滚动）、渲染链编排（防抖 → 发请求 → poll 采纳 →
//! 上传纹理）、保存编排（等最新帧出缩略图 → store 落库）、批次 b 编排——
//! 载入 / 新卡 / 回滚 / 删卡 / 预设应用 / 预设保存 / 命名浮层 / 二次确认浮层。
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

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{vec2, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use image::RgbaImage;
use kz_core::diy::{DiyPresetKind, DiyTemplatePreset};
use kz_core::Rng;
use kz_media::CardMedia;
use kz_store::diy::DiyImportReport;

use crate::style;
use crate::widgets::{browse, confirm::ConfirmDialog, modal, overlay::Overlay, pixel, toast::Kind};

use render_job::{ArtInput, RenderJob};
use state::{DiyEditorState, Mode, PresetSlot, SaveState};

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

/// 二次确认挂起动作（旧版 revertVersion / deleteCard / removeTemplate 的
/// confirmDialog → 动作链；确认浮层复用全局同款 ConfirmDialog）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum PendingConfirm {
    #[default]
    None,
    /// 回滚版本（版本号）。
    RevertVersion(u32),
    /// 删除 DIY 卡（码）。
    DeleteCard(String),
    /// 删除模板预设（id）。
    DeletePreset(String),
}

/// DIY 编辑器页（App 挂 `diy_editor`；状态见 [`DiyEditorState`]）。
pub struct DiyPage {
    /// 编辑器纯数据状态（工作副本 / 模式 / 视图 / 渲染记账）。
    pub st: DiyEditorState,
    /// 页内提示上报（app.rs 转 toast）。
    pub notice: Option<(Kind, String)>,
    /// 「选择插画」点击上报（app.rs rfd，页面不自持文件 IO）。
    pub requested_art_pick: bool,
    /// 预设输入图上传上报（Preset 模式左栏；app.rs rfd → set_preset_img）。
    pub requested_preset_pick: Option<PresetSlot>,
    /// 导出 PNG 上报（T79 右栏钮；app.rs rfd 保存对话框 → [`Self::begin_png_export`]）。
    pub requested_png_export: bool,
    /// 打包 DIY zip 上报（T79 右栏钮 / 左栏导出钮同函数；app.rs rfd → store 导出）。
    pub requested_zip_export: bool,
    /// 导入 DIY 压缩包上报（T79 左栏钮；app.rs rfd 选文件 → 后台线程整包导入）。
    pub requested_zip_import: bool,
    /// 卡已持久化（保存过 / 载入过）——「重新发号」只对未入库的卡放行（换码会
    /// 孤立版本历史，偏差留审）。
    pub persisted: bool,
    /// DIY 库内容有变更（T80 保存 / 删除 / zip 导入后置位）：app.rs 取走后重建
    /// 卡牌库 DIY 索引缓存（App.diy）。置位点 = [`DiyPage::refresh_library`] /
    /// do_save 成功 / do_delete_card 成功。
    pub library_changed: bool,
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
    /// 二次确认浮层（回滚 / 删卡 / 删预设共用）。
    confirm: ConfirmDialog,
    pending_confirm: PendingConfirm,
    /// 预设命名浮层（右栏「保存当前模板」）+ 类型选择 + 名称输入。
    name_modal: modal::Modal,
    name_buf: String,
    name_kind: DiyPresetKind,
    /// PNG 导出挂起目标（T79；begin_png_export 置位 → 最新帧渲染完编码落盘）。
    png_export_path: Option<PathBuf>,
    /// DIY zip 导入结果浮层（T79；三段 = 摘要 / 改号映射 / 跳过与原因）。
    pub zip_report: DiyImportReportPage,
    /// DIY 库缩略纹理缓存（码 → 纹理；占位图不缓存）。
    thumb_tex: BTreeMap<String, egui::TextureHandle>,
    /// 预设图预览纹理缓存（id → 纹理）。
    preset_tex: BTreeMap<String, egui::TextureHandle>,
    /// 各卡最新版本号缓存（DIY 库行「单位 · v3」标签；刷新列表时重建）。
    versions_of: BTreeMap<String, u32>,
    /// DIY 文件根（store.db 父目录 / diy；无库 = None——缩略 / 预设图读盘用）。
    diy_root: Option<PathBuf>,
    /// 占位图（data/diy-assets/placeholder.jpg；装配注入推算）。
    placeholder: PathBuf,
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
        let placeholder = assets
            .card_make_dir
            .parent()
            .map(|p| p.join("placeholder.jpg"))
            .unwrap_or_else(|| PathBuf::from("data/diy-assets/placeholder.jpg"));
        Self {
            st: DiyEditorState::default(),
            notice: None,
            requested_art_pick: false,
            requested_preset_pick: None,
            requested_png_export: false,
            requested_zip_export: false,
            requested_zip_import: false,
            persisted: false,
            library_changed: false,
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
            confirm: ConfirmDialog::default(),
            pending_confirm: PendingConfirm::None,
            name_modal: modal::Modal::new(),
            name_buf: String::new(),
            name_kind: DiyPresetKind::Bar,
            png_export_path: None,
            zip_report: DiyImportReportPage::default(),
            thumb_tex: BTreeMap::new(),
            preset_tex: BTreeMap::new(),
            versions_of: BTreeMap::new(),
            diy_root: None,
            placeholder,
        }
    }

    /// 插画入栈（app.rs rfd 选件后调用）：8MB + 魔数校验走
    /// [`kz_core::diy::decode_image`]，解码 → RGBA，超长边限幅 4096（防 8MB 图
    /// 爆出百 MB 级位图，偏差留审），置脏排渲染。
    pub fn set_art(&mut self, bytes: Vec<u8>, file_name: String, now: f64) -> Result<(), String> {
        let url = format!("data:;base64,{}", render_job::base64_encode(&bytes));
        let (raw, _ext) = kz_core::diy::decode_image(&url).map_err(|e| e.to_string())?;
        let img = decode_rgba(&raw)?;
        self.st.art = Some(Arc::new(img));
        self.st.art_name = file_name;
        self.st.art_data_url = Some(url);
        self.st.mark_dirty(now);
        Ok(())
    }

    /// 预设输入图入栈（Preset 模式左栏上传钮；app.rs rfd 选件后调用）。
    pub fn set_preset_img(&mut self, slot: PresetSlot, bytes: Vec<u8>, file_name: String) {
        let url = format!("data:;base64,{}", render_job::base64_encode(&bytes));
        let rgba = kz_core::diy::decode_image(&url)
            .ok()
            .and_then(|(raw, _)| decode_rgba(&raw).ok());
        self.st.preset.set_img(
            slot,
            state::UploadedImg::new(file_name, url, rgba.map(Arc::new)),
        );
    }

    // ===== 测试 / 取证只读通道 =====

    /// 画布纹理句柄（快照 / 探针用）。
    pub fn texture_handle(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }

    /// PNG 导出挂起目标（T79 测试探针：落盘是否在途）。
    pub fn png_export_pending(&self) -> bool {
        self.png_export_path.is_some()
    }

    /// 最近一次 zip 导入报告（T79 测试 / app.rs 摘要用）。
    pub fn last_zip_report(&self) -> Option<&DiyImportReport> {
        self.zip_report.report()
    }

    /// 开启 PNG 导出（app.rs rfd 保存后调用）：挂起目标路径，等最新帧渲染完
    /// 编码落盘；在途重复调用忽略（幂等）。
    pub fn begin_png_export(&mut self, path: PathBuf) {
        if self.png_export_path.is_some() {
            return;
        }
        self.png_export_path = Some(path);
    }

    /// 导入完成后刷新 DIY 库 / 预设缓存（app.rs 调用；卡牌库索引刷新钩子
    /// T80 接——App.diy 缓存在 app.rs 侧重建）。
    pub fn refresh_library(&mut self, store: &kz_store::Store) {
        self.refresh_cards(store);
        self.refresh_presets(store);
        self.library_changed = true;
    }

    /// 回到「库未加载」空缓存态（fix-B7 补 fix-B5 任务 2 备注：恢复后重开库失败
    /// 分支用——store 停 None 后 refresh_cards / refresh_presets 不会再跑，右栏
    /// DIY 库 / 模板列表会一直挂旧库数据；清空 = 与无库启动同款空态，不另起刷新链）。
    pub fn mark_library_unloaded(&mut self) {
        self.versions_of.clear();
        self.st.cards_cache = Vec::new();
        self.st.presets = Vec::new();
        self.library_changed = false;
    }

    /// T80 刷新钩子：取走「DIY 库内容有变更」标记（保存 / 删除 / zip 导入置位）。
    pub fn take_library_changed(&mut self) -> bool {
        std::mem::take(&mut self.library_changed)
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

    /// 命名浮层可见（含动画期）。
    pub fn name_modal_active(&self) -> bool {
        self.name_modal.active()
    }

    /// 确认浮层可见（含动画期）。
    pub fn confirm_active(&self) -> bool {
        self.confirm.active()
    }

    /// 一帧。`store` = 用户库句柄（发号 / 保存 / 版本 / 预设；kittest 无库 = None）。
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

        // 首帧：发号 + 列表 / 预设缓存 + 首渲染 + M-17 动画 id 预热（坑 #19）。
        if !self.booted {
            self.booted = true;
            if let Some(s) = store.as_deref_mut() {
                self.diy_root = Some(diy_root_of(s));
                if self.st.card.code.is_empty() {
                    if let Ok(code) = s.diy_card_next_code(&mut time_rng()) {
                        self.st.card.code = code;
                    }
                }
                self.refresh_cards(s);
                self.refresh_presets(s);
                self.refresh_versions(s);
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

        // PNG 导出挂起（T79）：等最新帧渲染完 → 1000×1404 RGBA 编码 PNG 落盘
        //（旧版 exportPng 口径；渲染失败 toast 报错不落盘）。
        if self.png_export_path.is_some() && !self.st.render_pending() {
            let path = self.png_export_path.take().expect("刚判过 Some");
            match (&self.last_rgba, self.last_size) {
                (Some(rgba), (w, h)) if w == state::CANVAS_W && h == state::CANVAS_H => {
                    match kz_render::encode_png_rgba(rgba.as_raw(), w, h) {
                        Some(png) => match std::fs::write(&path, &png) {
                            Ok(()) => {
                                self.notice =
                                    Some((Kind::Success, format!("已导出 PNG {}", path.display())))
                            }
                            Err(e) => {
                                self.notice = Some((Kind::Error, format!("PNG 写入失败：{e}")))
                            }
                        },
                        None => self.notice = Some((Kind::Error, "PNG 编码失败".to_owned())),
                    }
                }
                _ => self.notice = Some((Kind::Error, "渲染失败，未导出 PNG".to_owned())),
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
        match action {
            left::LeftAction::None => {}
            left::LeftAction::PickArt => self.requested_art_pick = true,
            left::LeftAction::PickPresetImg(slot) => self.requested_preset_pick = Some(slot),
            left::LeftAction::ZipImport => self.requested_zip_import = true,
            left::LeftAction::ZipExport => self.requested_zip_export = true,
        }

        // 中栏（bar + 画布 + foot）。
        let mut mui = ui.new_child(egui::UiBuilder::new().max_rect(mid));
        canvas::show(&mut mui, &mut self.st, self.texture.as_ref());

        // 右栏（滚动 + 导出 / 版本 / DIY 库 / 模板库）。
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right));
        let mut raction = right::RightAction::None;
        {
            let rctx = right::RightCtx {
                thumb_tex: &mut self.thumb_tex,
                preset_tex: &mut self.preset_tex,
                versions_of: &self.versions_of,
                diy_root: self.diy_root.as_deref(),
                placeholder: &self.placeholder,
                ctx: &ctx,
            };
            browse::scroll_region(
                &mut rui,
                egui::Id::unique("diy_right_scroll"),
                &mut self.right_scroll,
                false,
                false,
                |sc| {
                    raction = right::show(sc, &mut self.st, media, icon_dir, rctx);
                },
            );
        }
        self.handle_right(raction, &ctx, store.as_deref_mut());

        // 预览浮层（M-06 外壳；全屏显示当前纹理）。
        self.show_preview(ui);

        // 预设命名浮层（T78：保存当前模板 → 类型 + 名称）。
        self.show_name_modal(ui, store.as_deref_mut());

        // DIY zip 导入结果浮层（T79；导入线程回传后由 app.rs open）。
        self.zip_report.show(ui);

        // 二次确认浮层（回滚 / 删卡 / 删预设）。
        if self.confirm.active() && self.confirm.show(ui) {
            let p = std::mem::take(&mut self.pending_confirm);
            match p {
                PendingConfirm::RevertVersion(v) => self.do_revert(store.as_deref_mut(), v),
                PendingConfirm::DeleteCard(code) => {
                    self.do_delete_card(store.as_deref_mut(), &code)
                }
                PendingConfirm::DeletePreset(id) => self.do_delete_preset(store, &id),
                PendingConfirm::None => {}
            }
        }
    }

    /// 右栏动作编排（批次 b：版本 / DIY 库 / 模板库全链）。
    fn handle_right(
        &mut self,
        action: right::RightAction,
        ctx: &egui::Context,
        mut store: Option<&mut kz_store::Store>,
    ) {
        match action {
            right::RightAction::None => {}
            right::RightAction::Save => self.request_save(ctx, store.as_deref_mut()),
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
                } else if let Some(s) = store.as_deref_mut() {
                    match s.diy_card_next_code(&mut time_rng()) {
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
            right::RightAction::NewCard => self.do_new_card(store.as_deref_mut(), ctx),
            right::RightAction::LoadCard(code) => self.do_load_card(store, &code, ctx),
            right::RightAction::AskDeleteCard(code) => {
                self.pending_confirm = PendingConfirm::DeleteCard(code);
                self.confirm.ask(ctx.time(), "确定从 DIY 库删除这张卡？");
            }
            right::RightAction::AskRevert(version) => {
                self.pending_confirm = PendingConfirm::RevertVersion(version);
                self.confirm.ask_detail(
                    ctx.time(),
                    "回滚版本",
                    format!("回滚到 v{version}？当前未保存修改会丢失。"),
                    Vec::new(),
                    "回滚",
                );
            }
            right::RightAction::ApplyPreset(id) => self.do_apply_preset(&id, ctx),
            right::RightAction::AskDeletePreset(id) => {
                self.pending_confirm = PendingConfirm::DeletePreset(id);
                self.confirm
                    .ask(ctx.time(), "确定删除该预设？已应用的卡不受影响。");
            }
            right::RightAction::SavePresetOpen => {
                self.name_buf.clear();
                self.name_kind = DiyPresetKind::Bar;
                self.name_modal.open(ctx.time());
            }
            right::RightAction::ExportPng => self.requested_png_export = true,
            right::RightAction::ExportZip => self.requested_zip_export = true,
        }
    }

    /// Ctrl+S 入口（app.rs hotkeys DIY 分支；同保存钮链路，保存中幂等）。
    pub fn request_save_public(
        &mut self,
        ctx: &egui::Context,
        store: Option<&mut kz_store::Store>,
    ) {
        self.request_save(ctx, store);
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
            type_image: self.st.type_image.clone(),
        };
        self.renderer.send(job);
    }

    // ===== 保存编排 =====

    /// 点保存：有在途渲染 / 防抖未到 → 挂起等最新帧；否则立即落库。
    /// 保存中（Saving）阻塞重复点（批次 b 补口径）。
    fn request_save(&mut self, ctx: &egui::Context, store: Option<&mut kz_store::Store>) {
        if self.st.save == SaveState::Saving || self.st.save_requested {
            return; // 保存链已在途——重复点无效（「保存中」态）。
        }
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

    /// 落库：diy_card_save（新卡发号 / 旧卡 version+1）→ 插画 / 种类图 / 角标图
    /// 落盘 → 416×585 缩略落盘 → 列表 / 版本缓存刷新。失败保留 dirty（不丢改动）。
    fn do_save(&mut self, store: &mut kz_store::Store) {
        self.st.save_requested = false;
        self.st.save = SaveState::Saving;
        let mut card = self.st.card.clone().normalized();
        // 新卡：boot 预发的码不在库——清空卡体码、走 store「码收编」通道
        // （card.code 空 + client_code=Some(预发码)）；批 a 无库测试漏网，
        // T78 真库 harness 实测抓出。
        let client_code = if self.persisted {
            if card.code.is_empty() {
                None
            } else {
                Some(card.code.clone())
            }
        } else {
            let cc = if card.code.is_empty() {
                None
            } else {
                Some(card.code.clone())
            };
            card.code = String::new();
            cc
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        match store.diy_card_save(
            &card,
            client_code.as_deref(),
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
                // 种类图 / 角标图落盘（预设应用或上传后置 data URL 时；旧版
                // payload typeImage / cornerImage 同口径）。
                if let Some(url) = self.st.type_image_data_url.clone() {
                    match store.diy_side_image_put(&code, kz_core::diy::DiySideImage::Type, &url) {
                        Ok(rel) => self.st.card.type_image_rel = Some(rel),
                        Err(e) => self.notice = Some((Kind::Error, format!("种类图落盘失败：{e}"))),
                    }
                }
                if let Some(url) = self.st.corner_image_data_url.clone() {
                    match store.diy_side_image_put(&code, kz_core::diy::DiySideImage::Corner, &url)
                    {
                        Ok(rel) => self.st.card.corner_image_rel = Some(rel),
                        Err(e) => self.notice = Some((Kind::Error, format!("角标图落盘失败：{e}"))),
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
                self.refresh_cards(store);
                self.refresh_versions(store);
                self.library_changed = true; // T80：卡牌库 DIY 索引刷新钩子（app.rs 消费）
            }
            Err(e) => {
                self.st.save = SaveState::Dirty;
                self.notice = Some((Kind::Error, format!("保存失败：{e}")));
            }
        }
    }

    // ===== 缓存刷新 =====

    /// 卡列表 + 每卡最新版本号（DIY 库行标签用；读失败静默保留旧缓存）。
    fn refresh_cards(&mut self, store: &kz_store::Store) {
        if let Ok(list) = store.diy_card_list() {
            self.versions_of.clear();
            for c in &list {
                if let Ok(vs) = store.diy_card_versions(&c.code) {
                    if let Some(v) = vs.first() {
                        self.versions_of.insert(c.code.clone(), v.version);
                    }
                }
            }
            self.st.cards_cache = list;
        }
    }

    /// 预设列表缓存。
    fn refresh_presets(&mut self, store: &kz_store::Store) {
        if let Ok(list) = store.diy_template_list() {
            self.st.presets = list;
        }
    }

    /// 当前卡版本历史缓存（码为空 = 清空）。
    fn refresh_versions(&mut self, store: &kz_store::Store) {
        if self.st.card.code.is_empty() {
            self.st.versions.clear();
            return;
        }
        if let Ok(vs) = store.diy_card_versions(&self.st.card.code) {
            self.st.versions = vs;
        }
    }

    // ===== DIY 库：载入 / 新卡 / 删除 =====

    /// 载入卡（旧版 loadCard L411-456 全字段回填 + fit 缩放 + 触发渲染）。
    /// 插画 / 种类图从盘读位图进渲染（data URL 不回填——旧版载入后保存不重传，
    /// 服务端文件保持）。
    fn do_load_card(
        &mut self,
        store: Option<&mut kz_store::Store>,
        code: &str,
        ctx: &egui::Context,
    ) {
        let Some(s) = store else {
            self.notice = Some((Kind::Warn, "用户库未打开，无法载入".to_owned()));
            return;
        };
        let Some(card) = s.diy_card_get(code).ok().flatten() else {
            self.notice = Some((Kind::Warn, format!("载入失败：未找到 {code}")));
            return;
        };
        self.st.card = card;
        // 模式随模板（旧版 L438：location/flash → 对应模式，否则 common）。
        self.st.mode = match self.st.card.template {
            kz_core::diy::DiyTemplateKind::Location => Mode::Location,
            kz_core::diy::DiyTemplateKind::Flash => Mode::Flash,
            k => Mode::Common(k),
        };
        self.st.loc_chip = 0;
        // 插画位图（渲染用；data URL 不回填——保存不重传，旧版同口径）。
        self.st.art = self
            .st
            .card
            .image_rel
            .as_deref()
            .and_then(|rel| self.read_diy_image(rel))
            .map(Arc::new);
        self.st.art_name = if self.st.card.image_rel.is_some() {
            "已保存插画".to_owned()
        } else {
            String::new()
        };
        self.st.art_data_url = None;
        // 种类图位图（渲染用）+ 角标 data URL（不画，落盘链用）。
        self.st.type_image = self
            .st
            .card
            .type_image_rel
            .as_deref()
            .and_then(|rel| self.read_diy_image(rel))
            .map(Arc::new);
        self.st.type_image_data_url = None;
        self.st.type_image_name = String::new();
        self.st.corner_image_data_url = None;
        self.st.corner_image_name = String::new();
        self.persisted = true;
        self.st.save = SaveState::Saved;
        self.st.dirty = false;
        self.refresh_versions(s);
        canvas::switch_gear(ctx, &mut self.st, state::ZoomMode::Fit);
        self.st.mark_dirty(ctx.time());
        self.notice = Some((Kind::Success, format!("已载入 {}", self.st.card.name)));
    }

    /// ＋新卡（旧版 newCard / clearState：清空全部默认 + 发新码 + fit）。
    fn do_new_card(&mut self, store: Option<&mut kz_store::Store>, ctx: &egui::Context) {
        let mut card = DiyEditorState::default().card;
        // 编辑器初值口径与 state.rs 默认一致（footer_size 40 怪癖同批 a）。
        card.layout.footer_size = 40.0;
        let has_store = store.is_some();
        if let Some(s) = store {
            if let Ok(code) = s.diy_card_next_code(&mut time_rng()) {
                card.code = code;
            }
        }
        self.st.card = card;
        self.st.mode = Mode::default();
        self.st.loc_chip = 0;
        self.st.art = None;
        self.st.art_name.clear();
        self.st.art_data_url = None;
        self.st.type_image = None;
        self.st.type_image_data_url = None;
        self.st.type_image_name.clear();
        self.st.corner_image_data_url = None;
        self.st.corner_image_name.clear();
        self.st.versions.clear();
        self.persisted = false;
        self.st.save = SaveState::Saved;
        self.st.dirty = false;
        canvas::switch_gear(ctx, &mut self.st, state::ZoomMode::Fit);
        self.st.mark_dirty(ctx.time());
        if !has_store {
            self.notice = Some((Kind::Warn, "用户库未打开，新卡暂无导入码".to_owned()));
        }
    }

    /// 删卡（软删；删当前载入卡 → 自动 ＋新卡，旧版 deleteCard L458-471 口径）。
    fn do_delete_card(&mut self, store: Option<&mut kz_store::Store>, code: &str) {
        let Some(s) = store else {
            self.notice = Some((Kind::Warn, "用户库未打开，无法删除".to_owned()));
            return;
        };
        match s.diy_card_soft_delete(code, &kz_store::now_iso()) {
            Ok(()) => {
                let was_current = self.st.card.code == code;
                self.refresh_cards(s);
                self.library_changed = true; // T80：卡牌库 DIY 索引刷新钩子（app.rs 消费）
                self.notice = Some((Kind::Success, "已删除".to_owned()));
                if was_current {
                    // 旧版口径：删当前卡 = 清空回新卡 + refreshCode（发新码）。
                    self.reset_to_new_local();
                    if let Ok(c) = s.diy_card_next_code(&mut time_rng()) {
                        self.st.card.code = c;
                    }
                }
            }
            Err(e) => self.notice = Some((Kind::Error, format!("删除失败：{e}"))),
        }
    }

    /// 删卡后的新卡复位（无码态；码由下一帧 boot 分支补发）。
    fn reset_to_new_local(&mut self) {
        let card = DiyEditorState::default().card;
        self.st.card = card;
        self.st.mode = Mode::default();
        self.st.loc_chip = 0;
        self.st.art = None;
        self.st.art_name.clear();
        self.st.art_data_url = None;
        self.st.type_image = None;
        self.st.type_image_data_url = None;
        self.st.corner_image_data_url = None;
        self.st.versions.clear();
        self.persisted = false;
        self.st.save = SaveState::Saved;
        self.st.dirty = false;
        self.st.render_due = Some(0.0); // 下一帧立即排渲染。
    }

    // ===== 版本历史 =====

    /// 回滚（confirm 通过后）：diy_card_revert → 工作副本替换 + 状态刷新
    /// （画布重渲染 + 码不变 + 版本 +1 新版本；历史不删）。
    fn do_revert(&mut self, store: Option<&mut kz_store::Store>, version: u32) {
        let Some(s) = store else {
            self.notice = Some((Kind::Warn, "用户库未打开，无法回滚".to_owned()));
            return;
        };
        let code = self.st.card.code.clone();
        match s.diy_card_revert(&code, version, &kz_store::now_iso()) {
            Ok(card) => {
                self.st.card = card;
                self.persisted = true;
                self.st.save = SaveState::Saved;
                self.st.dirty = false;
                self.refresh_versions(s);
                self.st.render_due = Some(0.0); // 立即排渲染（画布重渲染）。
                self.notice = Some((Kind::Success, format!("已回滚到 v{version}")));
            }
            Err(e) => self.notice = Some((Kind::Error, format!("回滚失败：{e}"))),
        }
    }

    // ===== 模板预设（T78） =====

    /// 应用预设（旧版 applyTemplate L847-875 语义）：
    /// bar → barShow=true + barRgb；keyword → 追加词条去重；
    /// type/corner → 图复制进卡（data URL 置位，保存时落盘）+ 覆盖偏移 / 缩放。
    /// 应用后立即触发渲染请求。
    fn do_apply_preset(&mut self, id: &str, ctx: &egui::Context) {
        let Some(tpl) = self.st.presets.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        let now = ctx.time();
        match tpl.kind {
            DiyPresetKind::Bar => {
                self.st.card.layout.bar_show = true;
                if let Some(rgb) = tpl.color_rgb {
                    self.st.card.layout.bar_rgb = rgb;
                }
            }
            DiyPresetKind::Keyword => {
                let text = tpl
                    .text
                    .clone()
                    .or_else(|| Some(tpl.name.clone()))
                    .unwrap_or_default();
                if !text.is_empty() && !self.st.card.keywords.contains(&text) {
                    self.st.card.keywords.push(text);
                }
            }
            DiyPresetKind::Type | DiyPresetKind::Corner => {
                let Some(rel) = tpl.image_rel.clone() else {
                    self.notice = Some((Kind::Warn, "预设缺图，未应用".to_owned()));
                    return;
                };
                let Some(bytes) = self.read_diy_file(&rel) else {
                    self.notice = Some((Kind::Warn, "预设图文件缺失，未应用".to_owned()));
                    return;
                };
                let url = format!("data:;base64,{}", render_job::base64_encode(&bytes));
                let scale = if tpl.scale != 0.0 { tpl.scale } else { 1.0 };
                if tpl.kind == DiyPresetKind::Type {
                    if let Ok(img) = decode_rgba(&bytes) {
                        self.st.type_image = Some(Arc::new(img));
                    } else {
                        self.st.type_image = None;
                    }
                    self.st.type_image_data_url = Some(url);
                    self.st.type_image_name = tpl.name.clone();
                    self.st.card.layout.category_offset_x = tpl.offset_x;
                    self.st.card.layout.category_offset_y = tpl.offset_y;
                    self.st.card.layout.category_scale = scale;
                } else {
                    // 角标：kz-media 渲染器无自定义角标入口——图落盘不画
                    // （官方 12 套角标仍按 set_icon 渲染），偏移 / 缩放生效。
                    self.st.corner_image_data_url = Some(url);
                    self.st.corner_image_name = tpl.name.clone();
                    self.st.card.layout.set_icon_offset_x = tpl.offset_x;
                    self.st.card.layout.set_icon_offset_y = tpl.offset_y;
                    self.st.card.layout.set_icon_scale = scale;
                }
            }
        }
        self.st.mark_dirty(now);
        self.notice = Some((Kind::Success, format!("已应用预设：{}", tpl.name)));
    }

    /// 保存预设（命名浮层确认后）：校验 → 图落盘 → diy_template_save → 刷新。
    /// 校验失败 toast 拒（浮层保持）。
    fn do_save_preset(&mut self, store: Option<&mut kz_store::Store>) -> bool {
        let Some(s) = store else {
            self.notice = Some((Kind::Warn, "用户库未打开，无法保存预设".to_owned()));
            return false;
        };
        let name = self.name_buf.trim().to_owned();
        if name.is_empty() {
            self.notice = Some((Kind::Warn, "先填预设名".to_owned()));
            return false;
        }
        let kind = self.name_kind;
        let (color_rgb, image, text) = match kind {
            DiyPresetKind::Bar => (
                Some(self.st.card.layout.bar_rgb),
                self.st.preset.bar_img.clone(),
                None,
            ),
            DiyPresetKind::Type => {
                let Some(img) = self.st.preset.type_img.clone() else {
                    self.notice = Some((Kind::Warn, "种类预设需要一张图片".to_owned()));
                    return false;
                };
                (None, Some(img), None)
            }
            DiyPresetKind::Keyword => {
                let text = self.st.preset.kw_text.trim().to_owned();
                if text.is_empty() {
                    self.notice = Some((Kind::Warn, "词条预设需要词条名".to_owned()));
                    return false;
                }
                (None, self.st.preset.kw_img.clone(), Some(text))
            }
            DiyPresetKind::Corner => {
                let Some(img) = self.st.preset.corner_img.clone() else {
                    self.notice = Some((Kind::Warn, "角标预设需要一张图片".to_owned()));
                    return false;
                };
                (None, Some(img), None)
            }
        };
        let (offset_x, offset_y, scale) = match kind {
            DiyPresetKind::Type => (
                self.st.preset.type_h,
                self.st.preset.type_v,
                self.st.preset.type_scale,
            ),
            DiyPresetKind::Corner => (
                self.st.preset.corner_h,
                self.st.preset.corner_v,
                self.st.preset.corner_scale,
            ),
            _ => (0.0, 0.0, 1.0),
        };
        let id = kz_store::diy::new_diy_template_id(&mut time_rng());
        let mut image_rel = None;
        if let Some(img) = &image {
            match s.diy_template_image_put(&id, &img.data_url) {
                Ok(rel) => image_rel = Some(rel),
                Err(e) => {
                    self.notice = Some((Kind::Error, format!("预设图落盘失败：{e}")));
                    return false;
                }
            }
        }
        let tpl = DiyTemplatePreset {
            id: id.clone(),
            kind,
            name: name.clone(),
            image_rel,
            color_rgb,
            offset_x,
            offset_y,
            scale,
            text,
            created_at: String::new(),
            updated_at: String::new(),
        };
        match s.diy_template_save(&tpl, &kz_store::now_iso()) {
            Ok(()) => {
                // 用过的输入清空（旧版 savePreset 同款）。
                match kind {
                    DiyPresetKind::Type => self.st.preset.type_img = None,
                    DiyPresetKind::Corner => self.st.preset.corner_img = None,
                    DiyPresetKind::Keyword => {
                        self.st.preset.kw_img = None;
                        self.st.preset.kw_text.clear();
                        self.st.preset.kw_abbr.clear();
                    }
                    DiyPresetKind::Bar => self.st.preset.bar_img = None,
                }
                self.refresh_presets(s);
                self.notice = Some((Kind::Success, format!("已保存预设：{name}")));
                true
            }
            Err(e) => {
                self.notice = Some((Kind::Error, format!("保存预设失败：{e}")));
                false
            }
        }
    }

    /// 删除预设（硬删 + 清预设图文件，store 侧同款）。
    fn do_delete_preset(&mut self, store: Option<&mut kz_store::Store>, id: &str) {
        let Some(s) = store else {
            return;
        };
        match s.diy_template_delete(id) {
            Ok(()) => {
                self.preset_tex.remove(id);
                self.refresh_presets(s);
                self.notice = Some((Kind::Success, "已删除预设".to_owned()));
            }
            Err(e) => self.notice = Some((Kind::Error, format!("删除预设失败：{e}"))),
        }
    }

    // ===== 文件读 =====

    /// DIY 文件根下的相对路径读字节（rel = `diy/xxx` 形）。
    fn read_diy_file(&self, rel: &str) -> Option<Vec<u8>> {
        let root = self.diy_root.as_ref()?;
        let sub = rel.strip_prefix("diy/")?;
        std::fs::read(root.join(sub)).ok()
    }

    /// 读 + 解码 DIY 图（缩略 / 插画 / 预设图；占位图路径不在此）。
    fn read_diy_image(&self, rel: &str) -> Option<RgbaImage> {
        let bytes = self.read_diy_file(rel)?;
        decode_rgba(&bytes).ok()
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
                // 减少动效（产品 106）：闸在 rise_offset 单点（位移直接到位，透明度照常）。
                Pos2::new(
                    avail.center().x,
                    avail.center().y + Overlay::rise_offset(ui.ctx(), t),
                ),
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
                            Stroke::new(1.0, style::INK),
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

    // ===== 预设命名浮层 =====

    /// 保存当前模板命名浮层：类型段钮（bar/type/keyword/corner）+ 名称输入 +
    /// 确认 / 取消。确认 → 校验不过 toast 拒（浮层保持），过 → 落库 + 关闭。
    fn show_name_modal(&mut self, ui: &mut egui::Ui, store: Option<&mut kz_store::Store>) {
        if !self.name_modal.active() {
            return;
        }
        let Some((t, done)) = self.name_modal.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.name_modal.finish();
            return;
        }
        if self.name_modal.mask_clicked(ui, t) {
            return;
        }
        let mut confirmed = false;
        let mut cancelled = false;
        modal::panel(
            ui,
            "diy_name_modal",
            vec2(360.0, 210.0),
            t,
            |ui, panel, p| {
                p.text(
                    Pos2::new(panel.center().x, panel.top() + 24.0),
                    Align2::CENTER_CENTER,
                    "保存当前模板",
                    egui::FontId::proportional(14.0),
                    style::INK,
                );
                // 类型段钮（四枚等宽）。
                let mut y = panel.top() + 56.0;
                ui.allocate_rect(
                    Rect::from_min_size(Pos2::new(panel.left() + 24.0, y), vec2(0.0, 0.0)),
                    Sense::hover(),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    let w = (ui.available_width() - 3.0 * 8.0) / 4.0;
                    for (k, label) in [
                        (DiyPresetKind::Bar, "国标底色"),
                        (DiyPresetKind::Type, "种类"),
                        (DiyPresetKind::Keyword, "词条"),
                        (DiyPresetKind::Corner, "角标"),
                    ] {
                        let on = self.name_kind == k;
                        if seg_pick(ui, w, label, &format!("类型 {label}"), on) && !on {
                            self.name_kind = k;
                        }
                    }
                });
                y += 40.0;
                ui.allocate_rect(
                    Rect::from_min_size(Pos2::new(panel.left() + 24.0, y), vec2(0.0, 0.0)),
                    Sense::hover(),
                );
                let before = self.name_buf.clone();
                let name_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.name_buf)
                        .hint_text("预设名（1–40 字）")
                        .desired_width(panel.width() - 48.0)
                        .font(style::label())
                        .frame(egui::Frame::NONE),
                );
                name_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::TextInput,
                        true,
                        "预设名 输入".to_owned(),
                    )
                });
                if self.name_buf.chars().count() > 40 {
                    self.name_buf = self.name_buf.chars().take(40).collect();
                }
                let _ = before;
                y += 36.0;
                // 钮行（取消 / 保存）。
                let bw = 108.0;
                let cancel_r = pixel::snap_rect(
                    Rect::from_min_size(Pos2::new(panel.center().x - bw - 12.0, y), vec2(bw, 28.0)),
                    ui.ctx().pixels_per_point(),
                );
                let ok_r = pixel::snap_rect(
                    Rect::from_min_size(Pos2::new(panel.center().x + 12.0, y), vec2(bw, 28.0)),
                    ui.ctx().pixels_per_point(),
                );
                let no = ui.interact(cancel_r, egui::Id::unique("diy_nm_no"), Sense::click());
                no.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消")
                });
                if no.clicked() {
                    cancelled = true;
                }
                pixel::stroke_rect(
                    p,
                    cancel_r,
                    egui::Stroke::new(1.0, style::INK),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    cancel_r.center(),
                    Align2::CENTER_CENTER,
                    "取消",
                    egui::FontId::proportional(12.0),
                    style::INK,
                );
                let yes = ui.interact(ok_r, egui::Id::unique("diy_nm_yes"), Sense::click());
                yes.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "保存预设")
                });
                if yes.clicked() {
                    confirmed = true;
                }
                p.rect_filled(ok_r, 0.0, style::INK);
                p.text(
                    ok_r.center(),
                    Align2::CENTER_CENTER,
                    "保存预设",
                    egui::FontId::proportional(12.0),
                    style::ON_INK,
                );
            },
        );
        if confirmed {
            if self.do_save_preset(store) {
                self.name_modal.close(ui.ctx().time());
            }
        } else if cancelled {
            self.name_modal.close(ui.ctx().time());
        }
    }
}

// 结果浮层几何（pack_io.rs M6 三段样式同款值；面板略宽容纳 16 位码对）。
const REPORT_PANEL_W: f32 = 460.0;
const REPORT_PAD: f32 = 20.0;
const REPORT_HEAD_H: f32 = 48.0;
const REPORT_FOOT_H: f32 = 56.0;
const REPORT_ROW_H: f32 = 26.0;

// ===== DIY zip 导入结果浮层（T79） =====

/// 导入结果浮层（M6 [`crate::pages::pack_io::PackReportPage`] 三段样式同款：
/// 摘要行 / 改号映射 / 跳过与原因；modal.rs 外壳）。仅展示，无 IO。
pub struct DiyImportReportPage {
    modal: modal::Modal,
    report: Option<DiyImportReport>,
}

impl Default for DiyImportReportPage {
    fn default() -> Self {
        Self {
            modal: modal::Modal::new(),
            report: None,
        }
    }
}

impl DiyImportReportPage {
    pub fn open(&mut self, now: f64, report: DiyImportReport) {
        self.modal.open(now);
        self.report = Some(report);
    }

    pub fn active(&self) -> bool {
        self.modal.active()
    }

    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    pub fn report(&self) -> Option<&DiyImportReport> {
        self.report.as_ref()
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.report.as_ref() else {
            return;
        };
        let Some((t, done)) = self.modal.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.modal.finish();
            return;
        }
        let live = self.modal.live();
        if self.modal.mask_clicked(ui, t) {
            return;
        }
        let ppp = ui.ctx().pixels_per_point();
        // 改号行 = 仅真的改了号的（mapping 里旧≠新）；跳过行含预设失败。
        let remapped: Vec<(&String, &String)> = report
            .mapping
            .iter()
            .filter(|(old, new)| old != new)
            .collect();
        let seg = |n: usize| if n > 0 { n + 1 } else { 0 };
        let body_rows = (seg(remapped.len()) + seg(report.skipped.len())).clamp(1, 8) as f32;
        let panel_h =
            REPORT_HEAD_H + REPORT_ROW_H * (1.0 + body_rows) + REPORT_FOOT_H + REPORT_PAD * 2.0;

        let mut close = false;
        modal::panel(
            ui,
            "diy_zip_report_panel",
            Vec2::new(REPORT_PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                let head_cy = panel.top() + REPORT_PAD + REPORT_HEAD_H * 0.5;
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "导入 DIY 压缩包",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x = ui.interact(
                    pixel::snap_rect(
                        Rect::from_center_size(
                            Pos2::new(panel.right() - REPORT_PAD - 12.0, head_cy),
                            Vec2::splat(28.0),
                        ),
                        ppp,
                    ),
                    egui::Id::unique("diy_zip_report_close"),
                    Sense::click(),
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "关闭导入结果")
                });
                p.text(
                    x.rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::DIM,
                );
                if live && x.clicked() {
                    close = true;
                }

                // 摘要行。
                let summary_top = panel.top() + REPORT_PAD + REPORT_HEAD_H;
                p.text(
                    Pos2::new(panel.left() + REPORT_PAD, summary_top + REPORT_ROW_H * 0.5),
                    Align2::LEFT_CENTER,
                    format!(
                        "导入 {} 张 · 预设 {} 条（失败 {}） · 跳过 {}",
                        report.imported,
                        report.templates_imported,
                        report.template_failures,
                        report.skipped.len()
                    ),
                    FontId::proportional(12.0),
                    style::INK,
                );

                // 分段列表（滚动区）。
                let list_top = summary_top + REPORT_ROW_H;
                let list_h = REPORT_ROW_H * body_rows;
                let mut list_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        Pos2::new(panel.left() + REPORT_PAD, list_top),
                        Vec2::new(panel.width() - REPORT_PAD * 2.0, list_h),
                    )));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(list_h)
                    .show(&mut list_ui, |ui| {
                        let head = |ui: &mut egui::Ui, text: &str| {
                            ui.add_sized(
                                [ui.available_width(), REPORT_ROW_H],
                                egui::Label::new(
                                    egui::RichText::new(text)
                                        .font(FontId::proportional(12.0))
                                        .strong()
                                        .color(style::INK),
                                ),
                            );
                        };
                        let row = |ui: &mut egui::Ui, left: &str, right: &str| {
                            ui.horizontal(|ui| {
                                ui.set_min_height(REPORT_ROW_H);
                                ui.label(
                                    egui::RichText::new(left)
                                        .font(FontId::proportional(12.0))
                                        .color(style::INK),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(right)
                                                .font(FontId::proportional(11.0))
                                                .color(style::DIM),
                                        );
                                    },
                                );
                            });
                        };
                        if !remapped.is_empty() {
                            head(ui, "改号映射");
                            for (old, new) in &remapped {
                                row(ui, old, &format!("→ {new}"));
                            }
                        }
                        if !report.skipped.is_empty() {
                            head(ui, "跳过与原因");
                            for s in &report.skipped {
                                row(
                                    ui,
                                    if s.code.is_empty() {
                                        "（无码条目）"
                                    } else {
                                        &s.code
                                    },
                                    &s.reason,
                                );
                            }
                        }
                    });

                // 底部：关闭。
                let foot_cy = panel.bottom() - REPORT_PAD - REPORT_FOOT_H * 0.5;
                let ok_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - REPORT_PAD - 44.0, foot_cy),
                        Vec2::new(88.0, 30.0),
                    ),
                    ppp,
                );
                let ok = ui.put(
                    ok_rect,
                    egui::Button::new(
                        egui::RichText::new("关闭")
                            .font(FontId::proportional(12.0))
                            .color(style::ON_INK),
                    )
                    .fill(style::INK)
                    .corner_radius(0.0),
                );
                if live && ok.clicked() {
                    close = true;
                }
            },
        );

        if close {
            self.modal.close(ui.ctx().time());
        }
    }
}

// ===== 自由函数 =====

/// 时间种 RNG（页面内发号 / 预设 id 统一入口）。
fn time_rng() -> Rng {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Rng::new(seed)
}

/// store 的 DIY 文件根（db 父目录 / `diy`；kz-store diy_root 私有——同源推算，
/// 仅读）。
fn diy_root_of(store: &kz_store::Store) -> PathBuf {
    store
        .db_path()
        .parent()
        .map(|p| p.join("diy"))
        .unwrap_or_else(|| PathBuf::from("diy"))
}

/// 字节 → RGBA 位图（魔数校验走 kz-core decode_image 的调用方前置——本层入口
/// 已全部过 data URL 校验，此处纯 image 解码）。
fn decode_rgba(raw: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory(raw)
        .map(|d| d.to_rgba8())
        .map_err(|e| format!("图片解码失败：{e}"))
}

/// 命名浮层类型段钮（回调式取选中；与 left::seg_fixed 同款视觉。a11y 名 =
/// 「类型 X」——与左栏节题「词条 / 种类 / 角标」文本节点区分，kittest 唯一定位）。
fn seg_pick(ui: &mut egui::Ui, w: f32, label: &str, a11y: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(30.0), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, a11y.to_owned())
    });
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 0.0, style::INK);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    p.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, if on { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if on { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}

/// 保持比例适配（contain）。
fn fit_rect(avail: Rect, w: f32, h: f32) -> Rect {
    let k = (avail.width() / w).min(avail.height() / h);
    let size = Vec2::new(w * k, h * k);
    Rect::from_center_size(avail.center(), size)
}
