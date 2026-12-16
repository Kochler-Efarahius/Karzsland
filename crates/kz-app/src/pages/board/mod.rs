//! 测评白板：三栏布局（T56r）——左栏 = 工具面板（tools.rs，照抄旧版原版 212 全高，
//! 顶部功能区切换键）+ 中区 = 标签行（B1，贴顶）+ 错误行（页头迁移）+ 画布区
//! （细边框、平移缩放、对象渲染与命中、选择工具、撤销重做）+ 右栏 = 功能区占位
//! （253 全高，未来功能区待补）。
//! T56 = 标签行（新建/切换/重命名/删除软删/缩放比/1:1/导出 PNG）+ 工具面板；
//! T58 = 画笔 / 文字 / 直线 / 图形 / 橡皮五工具的画布行为（interact.rs 状态机）+
//! 图形三键与橡皮半径子面板（tools.rs）+ 文字就地编辑浮层（本文件）+ 拖出中实时
//! 预览；T57 = 卡牌 / 便签 / 链接；T59 = 外部图片（选文件 / 拖入 → sha256 落盘
//! board_assets → 图片对象渲染与缩放）；T56r = 页头删除（错误信息迁标签行正下方）、
//! 面板照抄旧版（撤销/前进/删除选中/对齐/＋便签/白板导出 PNG）。
//!
//! 数据流（仿编辑器 T35 工作副本模式）：改动全落工作副本 `data`；T60 自动保存 =
//! 改动后 800ms 无新操作 → `board_update` 事务落库（失败 toast 重排防抖，编辑器
//! T38 同式）；离页 / 关窗 flush 保留；标签行的切换 / 新建 / 删除在动作前先
//! flush（tabs.rs）。对象身份 = 数组下标（T54 模型无对象级唯一 id，叠放序即身份）；
//! 撤销 / 删除 / 橡皮擦除会令下标失效，此刻清空选中集（文字编辑同步收口）。

pub mod canvas;
pub mod export;
pub mod interact;
pub(crate) mod tabs;
pub mod tools;
pub(crate) mod undo;

pub(crate) use canvas::WHEEL_FACTOR;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui::{Align2, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use kz_core::board::{LinkObj, NoteObj, Pt, Size};
use kz_core::{BoardObject, Card, COLOR_BLACK};

use crate::style;
use crate::widgets::{modal, pixel, text, toast};

/// 选中角标边长（样机 09 黑角标形态，T53 探针同值）。
pub(crate) const HANDLE: f32 = 7.0;
/// 画布与左栏 / 右栏 / 标签行内缘的小 gap（T56r 三栏化：原 CANVAS_MARGIN_X 24
/// 收窄为小 gap，与标签行内缩同值视觉对齐）。
pub(crate) const CANVAS_GAP: f32 = 8.0;
/// 标签行 / 错误行与画布的间距。
const CANVAS_GAP_TOP: f32 = 8.0;
/// 画布区与页面底缘的留白。
const CANVAS_MARGIN_BOTTOM: f32 = 16.0;
/// 错误行高（标签行正下方；仅出错时占行，清空后不占位——T56r 页头迁移）。
const ERR_ROW_H: f32 = 18.0;
/// 画布右上角小钮离画布内缘的留白。
const BTN_MARGIN: f32 = 8.0;
/// 小钮高（侧栏控件同款）。
const BTN_H: f32 = style::CHIP_H;
/// 小钮水平内距。
pub(crate) const BTN_PAD_X: f32 = 10.0;
/// 自动保存防抖（T60 / 产品 72 前置：改动后 800ms 内无新操作才写库；编辑器
/// T38 `AUTOSAVE_DELAY` 同值同式）。
const AUTOSAVE_DELAY: f64 = 0.8;

/// 便签内衬色板（旧版 NOTE_COLORS 六色，弹窗默认第 2 个）。
pub(crate) const NOTE_COLORS: [&str; 6] = [
    "#F4F1EA", "#F3D9A4", "#D9E6D3", "#D6E3F0", "#F0D6D6", "#E4DCF2",
];
/// 框线色板（旧版 DRAW_COLORS 11 色同值空间 =「着色」；弹窗默认当前着色）。
pub(crate) const FRAME_COLORS: [(&str, &str); 11] = [
    ("橙色", "#E67E22"),
    ("浅红", "#E57373"),
    ("深红", "#B71C1C"),
    ("紫色", "#8E44AD"),
    ("浅蓝", "#64B5F6"),
    ("深蓝", "#1E3A8A"),
    ("青色", "#00BCD4"),
    ("浅绿", "#81C784"),
    ("深绿", "#1B5E20"),
    ("褐色", "#8D6E63"),
    ("黑色", "#1B1D19"),
];

/// 「添加便签」浮层草稿（旧版 note-modal 字段：内容文本域 / 宽高 number 输入 /
/// 内衬色 / 框线色；宽高存原文，确认时按旧版规则解析——非法回落默认、下限钳制）。
pub struct NoteDraft {
    pub content: String,
    pub w: String,
    pub h: String,
    pub fill: String,
    pub frame: String,
}

/// 便签 id（旧版 `uid("n")` 同职责：链接端点引用它）。
fn new_note_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("n_{nanos:016x}{seq:04x}")
}

/// 宽高输入解析（旧版口径：`Number(value) || 默认`，入板时 `Math.max(下限, v)`）。
fn parse_dim(s: &str, default: f32, min: f32) -> f32 {
    s.trim().parse::<f32>().map_or(default, |v| v.max(min))
}

/// 测评白板页状态。
pub struct BoardPage {
    /// 已加载板 id（None = 未加载：无用户库 / 库读失败；页面仍可用内存态画布）。
    pub loaded_id: Option<String>,
    /// 点名要载的板 id（T62「继续上次」：首页动态列跳回时由 App 经
    /// [`Self::request_load`] 置位；ensure_board 首载优先取它，板已删回默认兜底）。
    pending_load: Option<String>,
    /// 板标题（选中标签 / 页头显示；「测评白板 N」）。
    pub title: String,
    /// 标签序 + 创建时刻（board_update 全列覆盖要原样带回）。
    sort_order: i64,
    created_at: String,
    /// 工作副本（T35 编辑器同模式）：加 / 删 / 移动 / 撤销重做全改它，离页 flush。
    pub data: kz_core::BoardData,
    /// 有未落库改动。
    pub dirty: bool,
    /// 加载失败信息（页头显示一次，不逐帧重试防刷屏）。
    pub load_error: Option<String>,
    /// 标签行操作失败信息（保存 / 新建 / 重命名 / 删除；页头显示，切换板后清）。
    pub op_error: Option<String>,
    /// 板标签（id + 标题；首载 / 新建 / 改名 / 删除后 reload——tabs.rs）。
    pub(crate) tabs: Vec<tabs::BoardTab>,
    /// 当前工具（B2；默认选择。选择工具 = T55 交互；其余 T57/T58 接行为）。
    pub tool: tools::Tool,
    /// 当前着色（决策 #105：色板当前只黑一格；T58 画笔 / 文字 / 直线 / 图形取色源）。
    pub brush_color: String,
    /// 图形工具当前形状（旧版 `state.shapeType`，默认矩形；图形子面板三键切换）。
    pub shape_kind: kz_core::ShapeKind,
    /// 橡皮半径（画布 px；旧版 `eraserRadius`：默认 20，滑杆可调 5–80）。
    pub eraser_radius: f32,
    /// 着色小面板展开中（视觉态，测试可直驱）。
    pub color_open: bool,
    /// 快捷键 W 置位：请求新建便签（坑 #61 三点：App::hotkeys 置位、T57 弹窗
    /// 消费并 take 清除——本任务只置位）。
    pub want_new_note: bool,
    /// 视图（画布变换；渲染与命中共用）。
    pub view: canvas::View,
    /// 选中集（对象下标，叠放序身份）。
    pub selected: Vec<usize>,
    /// 撤销 / 重做栈（对象表快照）。
    hist: undo::History,
    /// 交互态（框选 / 拖动 / T58 五工具状态机）。
    pub inter: interact::Interaction,
    /// 重命名浮层外壳（widgets::modal）。
    pub(crate) modal: crate::widgets::modal::Modal,
    /// 删除确认浮层（widgets::confirm）。
    pub(crate) confirm: crate::widgets::confirm::ConfirmDialog,
    /// 挂起的浮层动作（PendingConfirm 模式）。
    pub(crate) pending: Option<tabs::Pending>,
    /// 重命名输入缓冲（浮层开时预填当前标题）。
    pub(crate) rename_buf: String,
    /// 链接视图开关（T57 / M-15；旧版 state.linkView——页级状态不落库，离页即复位）。
    pub link_view: bool,
    /// 链接工具双向标志（旧版 state.bidirectional，「双向链接」勾选框）。
    pub bidirectional: bool,
    /// 链接起点便签 note_id（旧版 state.linkStart；成链 / 换工具 / Esc 清除）。
    pub link_start: Option<String>,
    /// 双击卡牌请求（旧版 mouse:dblclick kind=card → 跳卡牌库；app.rs take 走
    /// route 切卡牌库 + `cards.jump_to` 带选中）。
    pub requested_card_view: Option<String>,
    /// 页内提示（toast，app.rs 接走；旧版链接流程三条 toast 同文案）。
    pub notice: Option<(toast::Kind, String)>,
    /// 「添加便签」浮层（产品 67）外壳 + 草稿 + 内容框焦点标志。
    pub(crate) note_modal: crate::widgets::modal::Modal,
    pub note_buf: NoteDraft,
    pub(crate) note_focus_set: bool,
    /// 「导入卡牌」选卡浮层外壳 + 搜索缓冲（旧版 card-picker：搜索 + 网格）。
    pub(crate) picker_modal: crate::widgets::modal::Modal,
    pub(crate) picker_search: String,
    /// 本帧时刻缓存（show 帧首置；改动标记 [`Self::touch`] 取防抖基准用——
    /// 撤销 / 拖动等改动点不经过带时钟的入口时也有值）。
    pub(crate) frame_now: f64,
    /// 800ms 防抖到点时刻（None = 没有待存改动；T60 自动保存，编辑器同式）。
    pub(crate) save_due: Option<f64>,
    /// 图片目录根（`用户数据_user/images`；ensure_board 时从 store 取；
    /// 无库 = None → 图片导入置灰、图片对象灰块）。
    pub(crate) images_root: Option<PathBuf>,
    /// 图片内容指纹 sha256 → 扩展名（载板扫目录建缓存 + 导入时增量——渲染 /
    /// 导出查这里拼文件名，不查库不读目录；pub = 测试直驱）。
    pub image_exts: HashMap<String, String>,
    /// 当前画布矩形（show 每帧更新；图片导入落点 = 视口中心 −120/−120 旧版口径）。
    pub canvas_viewport: egui::Rect,
    /// 标签行「导出 PNG」点击上报（app.rs：空板检查 + rfd 保存对话框）。
    pub requested_export: bool,
    /// 「图片」工具钮点击上报（app.rs rfd 选文件；旧版 tool=image → importPicker
    /// .click() 立即开选，工具态不变）。
    pub requested_image_pick: bool,
    /// 拖入的图片文件路径（show 每帧收集 `RawInput::dropped_files`；app.rs take
    /// 后与选文件同汇合点导入）。
    pub dropped_images: Vec<PathBuf>,
    /// 导出保存路径（app.rs rfd 定好后置位；sw 帧后处理取走渲染——卡图像素在
    /// sw TexTable，UI pass 内拿不到，见 sw/export.rs）。
    pub pending_export_path: Option<PathBuf>,
    /// 左栏矩形（工具面板全高；show 每帧更新——三栏几何断言与落点换算用）。
    pub panel_rect: egui::Rect,
    /// 右栏矩形（功能区占位全高；show 每帧更新）。
    pub side_rect: egui::Rect,
    /// 标签行矩形（中区顶部贴顶；show 每帧更新）。
    pub tab_row_rect: egui::Rect,
    /// 功能区下拉展开中（T56r 切换键；测试可直驱）。
    pub feature_open: bool,
    /// 当前功能区（tools::BOARD_FEATURES 下标；当前恒 0 = 测评白板）。
    pub feature_idx: usize,
}

impl Default for BoardPage {
    fn default() -> Self {
        Self {
            loaded_id: None,
            pending_load: None,
            title: String::new(),
            sort_order: 0,
            created_at: String::new(),
            data: kz_core::BoardData::default(),
            dirty: false,
            load_error: None,
            op_error: None,
            tabs: Vec::new(),
            tool: tools::Tool::default(),
            brush_color: COLOR_BLACK.to_owned(),
            shape_kind: kz_core::ShapeKind::Rect,
            eraser_radius: 20.0,
            color_open: false,
            want_new_note: false,
            view: canvas::View::default(),
            selected: Vec::new(),
            hist: undo::History::default(),
            inter: interact::Interaction::default(),
            modal: crate::widgets::modal::Modal::new(),
            confirm: crate::widgets::confirm::ConfirmDialog::default(),
            pending: None,
            rename_buf: String::new(),
            link_view: false,
            bidirectional: false,
            link_start: None,
            requested_card_view: None,
            notice: None,
            note_modal: crate::widgets::modal::Modal::new(),
            note_buf: NoteDraft {
                content: String::new(),
                w: String::new(),
                h: String::new(),
                fill: NOTE_COLORS[1].to_owned(),
                frame: COLOR_BLACK.to_owned(),
            },
            note_focus_set: false,
            picker_modal: crate::widgets::modal::Modal::new(),
            picker_search: String::new(),
            frame_now: 0.0,
            save_due: None,
            images_root: None,
            image_exts: HashMap::new(),
            canvas_viewport: egui::Rect::NOTHING,
            requested_export: false,
            requested_image_pick: false,
            dropped_images: Vec::new(),
            pending_export_path: None,
            panel_rect: egui::Rect::NOTHING,
            side_rect: egui::Rect::NOTHING,
            tab_row_rect: egui::Rect::NOTHING,
            feature_open: false,
            feature_idx: 0,
        }
    }
}

impl BoardPage {
    /// 进页第一步（App 在分发处调用）：无活动白板时经
    /// [`kz_store::Store::ensure_default_board`] 兜底一块（T54「空库自动有一块板」
    /// 的接线）；已有则取标签序第一块。懒加载一次；失败记 [`Self::load_error`]。
    /// T59：顺带记图片目录根（store.images_root 与 user.db 同源）。
    pub fn ensure_board(&mut self, store: &mut kz_store::Store) {
        if self.loaded_id.is_some() || self.load_error.is_some() {
            return;
        }
        self.images_root = Some(store.images_root().to_path_buf());
        // T62「继续上次」：首页点名要载的板优先；板已删（软删/彻底删）回默认兜底。
        let result = match self.pending_load.take() {
            Some(id) => match store.board_get(&id) {
                Ok(Some(b)) => Ok(b),
                Ok(None) => store.ensure_default_board(),
                Err(e) => Err(e),
            },
            None => store.ensure_default_board(),
        };
        match result {
            Ok(b) => {
                self.loaded_id = Some(b.id.clone());
                self.title = b.title;
                self.sort_order = b.sort_order;
                self.created_at = b.created_at;
                self.data = b.data;
                self.dirty = false;
                self.save_due = None;
                self.hist.clear();
                self.selected = Vec::new();
                self.scan_image_exts();
                self.reload_tabs(store);
            }
            Err(e) => self.load_error = Some(e.to_string()),
        }
    }

    /// 点名载入某块板（T62 首页「继续上次」跳回）：下一帧进页时
    /// [`Self::ensure_board`] 优先载它（板已删回默认兜底）。已在该板上 = 空操作。
    pub fn request_load(&mut self, id: String) {
        if self.loaded_id.as_deref() != Some(id.as_str()) {
            self.loaded_id = None;
            self.load_error = None;
            self.pending_load = Some(id);
        }
    }

    /// 扫当前板图片目录建 sha256→扩展名缓存（T59 载板 / 切板时调一次；导入时
    /// 增量补）。目录不存在（板上无图）= 清空缓存。
    fn scan_image_exts(&mut self) {
        self.image_exts.clear();
        let Some(root) = self.images_root.as_deref() else {
            return;
        };
        let Some(board_id) = self.loaded_id.as_deref() else {
            return;
        };
        let Ok(rd) = std::fs::read_dir(root.join(board_id)) else {
            return;
        };
        for entry in rd.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                // 文件名 = `<sha256>.<ext>`（sha 自身无点，首个点即分隔）。
                if let Some((sha, ext)) = name.split_once('.') {
                    self.image_exts.insert(sha.to_owned(), ext.to_owned());
                }
            }
        }
    }

    /// 加一个对象（撤销栈入栈一条；测试同路径）。
    pub fn add_object(&mut self, obj: BoardObject) {
        self.hist.push(self.data.objects.clone());
        self.data.objects.push(obj);
        self.touch();
    }

    /// 改动标记（T60）：置 dirty + 重排 800ms 防抖（产品 52 编辑器 T38 同式；
    /// 每次真实改动都把到点时刻后移——持续拖动期间不落库）。
    pub(crate) fn touch(&mut self) {
        self.dirty = true;
        self.save_due = Some(self.frame_now + AUTOSAVE_DELAY);
    }

    /// App 每帧取：800ms 防抖到点 = 有待落库改动（取走即清到点时刻，dirty 保留
    /// 给 `board_for_save`；失败走 [`Self::retry_save_later`] 重排）。
    pub fn take_save_request(&mut self, now: f64) -> bool {
        let due = self.dirty && self.save_due.is_some_and(|d| now >= d);
        if due {
            self.save_due = None;
        }
        due
    }

    /// 落库失败：把 800ms 防抖重新排上（编辑器 `retry_save_later` 同式——
    /// `take_save_request` 已清到点时刻，不重排则页面开着等不到下次自动保存）。
    pub fn retry_save_later(&mut self, now: f64) {
        if self.dirty {
            self.save_due = Some(now + AUTOSAVE_DELAY);
        }
    }

    /// 待落库的整板（dirty 才有值；updated_at 由落库方填 now——board_update 全列
    /// 覆盖时列值以传入时刻为准）。
    pub fn board_for_save(&self) -> Option<kz_core::Board> {
        if !self.dirty {
            return None;
        }
        Some(kz_core::Board {
            id: self.loaded_id.clone()?,
            title: self.title.clone(),
            data: self.data.clone(),
            sort_order: self.sort_order,
            created_at: self.created_at.clone(),
            updated_at: String::new(),
        })
    }

    /// 落库成功（App 调用）。
    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.save_due = None;
    }

    /// 导出 / 渲染的外部图片路径上下文（T60；`root` = store.images_root，由调用方
    /// 注入——App 持库句柄）。未载板 = None（导出走无图灰块口径）。
    pub fn image_paths<'a>(&'a self, root: &'a std::path::Path) -> Option<export::ImagePaths<'a>> {
        Some(export::ImagePaths {
            root,
            board_id: self.loaded_id.as_deref()?,
            exts: &self.image_exts,
        })
    }

    /// 选卡浮层是否开着（测试断言用）。
    pub fn picker_open(&self) -> bool {
        self.picker_modal.active()
    }

    /// 页面主入口（App 分发调用；`store` 缺失 = 无用户库：标签操作置灰；
    /// `media`/`data` = 卡牌对象渲染的纹理池与卡图 rel 源）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        mut store: Option<&mut kz_store::Store>,
        media: &mut kz_media::CardMedia,
        data: &kz_core::OfficialData,
    ) {
        let ctx = ui.ctx().clone();
        // 帧时刻缓存（防抖基准；改动点不经带时钟入口时也有值——见 [`Self::touch`]）。
        self.frame_now = ctx.time();

        // T60 自动保存到点自唤醒：事件驱动的 sw 循环无输入不醒，改动静止后须
        // request_repaint_after 到点回调一帧才能落库（M-15 同通道；到点即落库，
        // dirty 清后不再请求——非循环动效）。
        if self.dirty {
            if let Some(due) = self.save_due {
                let wait = (due - ctx.time()).max(0.001);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }

        // 页面底（kittest wgpu 清屏是透明黑——坑 #38：显式铺白底让黄金图与实机一致）。
        let avail = ui.available_rect_before_wrap();
        ui.painter().rect_filled(avail, 0.0, style::BG);

        // W 新建便签（T56 置位 → 本任务消费，坑 #61 三点收口）。
        if std::mem::take(&mut self.want_new_note) {
            self.open_note_modal(ctx.time());
        }

        // ── 三栏布局（T56r，App 顶栏下缘起全到底）：左 = 工具面板 212；右 = 功能区
        //    占位 253；中 = 标签行（贴顶）+ 错误行（仅出错占行）+ 画布。
        let side_w = style::SIDE_FILTER_W;
        let panel_rect = Rect::from_min_max(
            Pos2::new(avail.left(), avail.top()),
            Pos2::new(avail.left() + tools::TOOL_PANEL_W, avail.bottom()),
        );
        let side_rect = Rect::from_min_max(
            Pos2::new(avail.right() - side_w, avail.top()),
            Pos2::new(avail.right(), avail.bottom()),
        );
        let mid_rect = Rect::from_min_max(
            Pos2::new(panel_rect.right(), avail.top()),
            Pos2::new(side_rect.left(), avail.bottom()),
        );
        self.panel_rect = panel_rect;
        self.side_rect = side_rect;

        // 右栏（未来功能区待补）：空面板占位 = surface 底 + 左边框 hair 色，无内容。
        ui.painter().rect_filled(side_rect, 0.0, style::BG);
        pixel::line(
            ui.painter(),
            [side_rect.left_top(), side_rect.left_bottom()],
            Stroke::new(1.0, style::HAIR),
        );

        // 标签行（B1）：贴顶（顶栏下缘），横向区间 = 左栏右缘 → 右栏左缘。
        let row_rect = Rect::from_min_max(
            mid_rect.left_top(),
            Pos2::new(mid_rect.right(), mid_rect.top() + tabs::TAB_ROW_H),
        );
        self.tab_row_rect = row_rect;
        self.tab_row(ui, row_rect, store.as_deref_mut());

        // 错误行（T56r 页头迁移：load_error / op_error 不能静默——仅在出错时占行）。
        let mut content_top = row_rect.bottom();
        {
            let mut errs: Vec<String> = Vec::new();
            if let Some(e) = &self.load_error {
                errs.push(format!("加载失败：{e}"));
            }
            if let Some(e) = &self.op_error {
                errs.push(e.clone());
            }
            if !errs.is_empty() {
                let text = errs.join("　");
                ui.painter().text(
                    Pos2::new(mid_rect.left() + CANVAS_GAP, content_top + ERR_ROW_H / 2.0),
                    egui::Align2::LEFT_CENTER,
                    text.clone(),
                    style::side_font(),
                    style::MUTED,
                );
                // 无障碍标签随挂（读屏 / kittest 按文案定位；错误不能静默）。
                let resp = ui.interact(
                    Rect::from_min_size(
                        Pos2::new(mid_rect.left() + CANVAS_GAP, content_top),
                        Vec2::new(mid_rect.width() - CANVAS_GAP * 2.0, ERR_ROW_H),
                    ),
                    egui::Id::unique("board_error_line"),
                    Sense::hover(),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, text.clone())
                });
                content_top += ERR_ROW_H;
            }
        }

        // 画布矩形 = 标签行（+错误行）以下、左右栏之间整块收边。
        let canvas_rect = Rect::from_min_max(
            Pos2::new(mid_rect.left() + CANVAS_GAP, content_top + CANVAS_GAP_TOP),
            Pos2::new(
                mid_rect.right() - CANVAS_GAP,
                mid_rect.bottom() - CANVAS_MARGIN_BOTTOM,
            ),
        );
        self.canvas_viewport = canvas_rect;

        // 左栏工具面板（T56r 旧版复刻全高）+ 子面板（图形三键 / 橡皮半径 / 双向
        // 链接 / 对齐）+ 底部长钮区。
        let action = tools::tools_panel(
            ui,
            panel_rect,
            tools::PanelCtx {
                current: self.tool,
                color_open: &mut self.color_open,
                brush_color: &mut self.brush_color,
                current_shape: self.shape_kind,
                eraser_radius: &mut self.eraser_radius,
                bidirectional: &mut self.bidirectional,
                can_undo: self.hist.can_undo(),
                can_redo: self.hist.can_redo(),
                selected_count: self.selected.len(),
                feature_open: &mut self.feature_open,
                feature_idx: self.feature_idx,
                export_enabled: self.loaded_id.is_some(),
            },
        );
        match action {
            Some(tools::PanelAction::Tool(t)) => {
                if t == tools::Tool::ImportCard {
                    // 旧版 data-tool=card 点击直接开选卡浮层（工具态不变）。
                    self.open_card_picker(ctx.time());
                } else if t == tools::Tool::Image {
                    // 旧版 data-tool=image → importPicker.click() 立即开文件选择
                    //（工具态不变）；rfd 在 app.rs（页面不自持文件 IO 先例）。
                    self.requested_image_pick = true;
                } else {
                    self.tool = t;
                    // 旧版 setTool：换工具清 linkStart（成链流程只活在链接工具内）。
                    self.link_start = None;
                }
            }
            Some(tools::PanelAction::ShapeKind(k)) => self.shape_kind = k,
            // 撤销 / 前进钮 = 与 Ctrl+Z/Y 同一出口（interact.rs run_undo / run_redo）。
            Some(tools::PanelAction::Undo) => self.run_undo(),
            Some(tools::PanelAction::Redo) => self.run_redo(),
            // 删除选中钮 = Delete 键同一路径（撤销栈 + 便签级联删链接）。
            Some(tools::PanelAction::DeleteSelected) => self.delete_selected(),
            // 对齐（T56r）：一条撤销；几何 = kz-core align_selection 纯函数。
            Some(tools::PanelAction::Align(mode)) => self.apply_align(mode),
            // ＋便签长钮 = 便签工具 / W 键同入口。
            Some(tools::PanelAction::NewNote) => self.open_note_modal(ctx.time()),
            // 白板导出 PNG 长钮 = 标签行「导出 PNG」同流程（requested_export）。
            Some(tools::PanelAction::Export) => self.requested_export = true,
            Some(tools::PanelAction::SelectFeature(i)) => self.select_feature(i),
            None => {}
        }

        // 画布右上角「适应内容」（B1 未画，T55 保留；「1:1」已迁标签行右端）。
        let r_fit = self.fit_button_rect(ui, canvas_rect);
        let clicked_fit = canvas_button(ui, "board_btn_fit", "适应内容", r_fit);
        let over_widget = ctx
            .pointer_interact_pos()
            .is_some_and(|p| r_fit.contains(p));
        if clicked_fit {
            self.view.fit_content(&self.data.objects, canvas_rect);
        }

        // 浮层开着 → 画布交互与快捷键整帧让位（原始事件不看 widget 消费态，
        // 不让位会在确认钮点击帧穿透到画布命中）。文字就地编辑同口径让位
        // （编辑中点画布 = 收编辑，见 text_edit_overlay 的捕获层）。
        let modal_open = self.modal.active()
            || self.confirm.active()
            || self.note_modal.active()
            || self.picker_modal.active()
            || self.inter.text_edit.is_some();
        // Esc（旧版 modal Esc 关闭；无浮层时 setTool("select")——顺带清 linkStart）。
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc && self.note_modal.live() {
            self.note_modal.close(ctx.time());
        } else if esc && self.picker_modal.live() {
            self.picker_modal.close(ctx.time());
        } else if esc && !modal_open {
            self.tool = tools::Tool::Select;
            self.link_start = None;
        }
        if !modal_open {
            // 快捷键 → 指针交互 → 绘制（帧序 = 探针口径）。
            self.handle_keys(&ctx);
            self.step(&ctx, canvas_rect, over_widget);
        }

        // T59 拖入图片（egui RawInput::dropped_files：winit 真实窗口经 egui-winit
        // 转发；kittest harness input_mut 注入同路径）。落地 = 收集文件路径上报
        // app.rs（与「图片」工具 rfd 选文件同汇合点）；悬停预览见画布绘制段。
        let (dropped_files, hovered_files) =
            ctx.input(|i| (i.raw.dropped_files.clone(), i.raw.hovered_files.clone()));
        if !dropped_files.is_empty() {
            // egui 0.38 的 dropped_files = Arc<dyn DroppedFile>（集成层持具体句柄）；
            // 原生平台 path() 恒为绝对路径，空名（web 形态）直接略过。
            self.dropped_images = dropped_files
                .iter()
                .filter(|f| !f.path().as_os_str().is_empty())
                .map(|f| f.path().to_path_buf())
                .collect();
        }

        let painter = ui.painter_at(canvas_rect);
        // T59 拖入悬停预览：画布高亮虚线框（旧版 dragover 仅 preventDefault 无视觉
        // ——此处加一道 D8B45E 虚线 = 链接工具高亮同语言，painter 自绘零新文案）。
        if !hovered_files.is_empty() {
            let cs = [
                canvas_rect.left_top(),
                canvas_rect.right_top(),
                canvas_rect.right_bottom(),
                canvas_rect.left_bottom(),
            ];
            let mut ring = cs.to_vec();
            ring.push(cs[0]);
            canvas::dashed_polyline(
                &painter,
                &ring,
                3.0,
                canvas::LINK_NOTE_HIGHLIGHT,
                8.0,
                4.0,
                0.0,
            );
        }
        let view = self.view;
        let mut opts = canvas::PaintOpts::new(Some(media), data);
        opts.link_view = self.link_view;
        opts.dash_phase = canvas::link_dash_phase(ctx.time());
        opts.link_tool = self.tool == tools::Tool::Link;
        opts.link_start = self.link_start.clone();
        // T59：外部图片路径上下文（无库 / 未载板 = None → 图片对象灰块）。
        if let (Some(root), Some(board_id)) =
            (self.images_root.as_deref(), self.loaded_id.as_deref())
        {
            opts.images = Some(export::ImagePaths {
                root,
                board_id,
                exts: &self.image_exts,
            });
        }
        // 链接层（B6）：关 = 淡色垫底（旧版 sendToBack 同效），开 = 满色顶层。
        if !self.link_view {
            canvas::paint_links(&painter, &self.data.objects, view, &opts);
        }
        // 内容层：链接视图开 = 其它内容变淡（产品 68；层 alpha 见
        // [`canvas::LINK_VIEW_CONTENT_ALPHA`]）——乘算叠加（M-01 页淡入的 ui 级
        // opacity 是 set 语义，这里必须 multiply 才不会盖掉它）。
        let mut content = painter.clone();
        if self.link_view {
            content.multiply_opacity(canvas::LINK_VIEW_CONTENT_ALPHA);
        }
        canvas::paint_objects(&content, &self.data.objects, view, &mut opts);
        if self.link_view {
            canvas::paint_links(&painter, &self.data.objects, view, &opts);
        }
        // 选中四角角标（B4）；选中卡牌附旋转柄（旧版 Fabric mtr）。
        for &i in &self.selected {
            if let Some(obj) = self.data.objects.get(i) {
                if let Some(g) = canvas::obj_geometry(obj) {
                    let corners = g.corners_screen(view);
                    let mut ring = corners.to_vec();
                    ring.push(corners[0]);
                    painter.add(egui::Shape::line(ring, Stroke::new(1.0, style::INK)));
                    for c in corners {
                        painter.rect_filled(
                            Rect::from_center_size(c, Vec2::splat(HANDLE)),
                            0.0,
                            style::INK,
                        );
                    }
                    if matches!(obj, BoardObject::Card(_)) {
                        let top_mid = Pos2::new(
                            (corners[0].x + corners[1].x) / 2.0,
                            (corners[0].y + corners[1].y) / 2.0,
                        );
                        let h = canvas::rotate_handle_screen(&g, view);
                        painter.add(egui::Shape::line(
                            vec![top_mid, h],
                            Stroke::new(1.0, style::INK),
                        ));
                        painter.circle(h, 4.0, style::BG, Stroke::new(1.0, style::INK));
                    }
                }
            }
        }
        // 框选矩形（拖动中）。
        if let Some((a, b)) = self.inter.marquee {
            let r = Rect::from_two_pos(view.to_screen(a), view.to_screen(b));
            painter.rect_filled(r, 0.0, egui::Color32::from_black_alpha(20));
            pixel::stroke_rect(
                &painter,
                r,
                Stroke::new(1.0, style::INK),
                StrokeKind::Inside,
            );
        }
        // T58 工具拖出中的实时预览（画笔 / 直线 / 图形；按已入板对象同口径画，
        // 松手成对象后无缝衔接）。
        let view = self.view;
        if let Some(pen) = &self.inter.pen {
            if pen.points.len() >= 2 {
                let sp: Vec<Pos2> = pen
                    .points
                    .iter()
                    .map(|p| view.to_screen(Pos2::new(p.x, p.y)))
                    .collect();
                painter.add(egui::Shape::line(
                    sp,
                    Stroke::new(pen.stroke_width, canvas::parse_color(&pen.color)),
                ));
            }
        }
        if let Some((a, b)) = self.inter.line {
            painter.add(egui::Shape::line(
                vec![view.to_screen(a), view.to_screen(b)],
                Stroke::new(3.0, canvas::parse_color(&self.brush_color)),
            ));
        }
        if let Some((kind, a, b)) = self.inter.shape {
            let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
            let size = if kind == kz_core::ShapeKind::Circle {
                let r = w.max(h) / 2.0;
                kz_core::board::Size {
                    w: r * 2.0,
                    h: r * 2.0,
                }
            } else {
                kz_core::board::Size { w, h }
            };
            canvas::paint_shape_obj(
                &painter,
                &kz_core::board::ShapeObj {
                    shape: kind,
                    pos: kz_core::board::Pt {
                        x: a.x.min(b.x),
                        y: a.y.min(b.y),
                    },
                    size,
                    rotation: 0.0,
                    color: self.brush_color.clone(),
                },
                view,
            );
        }
        // 画布细边框（B3：方案 A 细线 = hair 色）。
        pixel::stroke_rect(
            &painter,
            canvas_rect,
            Stroke::new(1.0, style::HAIR),
            StrokeKind::Inside,
        );

        // 文字就地编辑浮层（T58，旧版 createText→enterEditing 同形态）。
        if self.inter.text_edit.is_some() {
            let ctx2 = ctx.clone();
            if self.text_edit_overlay(ui, &ctx2, canvas_rect) {
                self.inter.text_edit = None;
                self.inter.text_focus_set = false;
            }
        }

        // M-15（全程序唯一循环动效）：链接视图开着且有可画链接 → 每帧请求重绘
        // （虚线流动 = 虚线相位随钟推进）。视图关闭 / 切页（本函数不再被调用）=
        // 停请求，回到静止零重绘。
        if self.link_view && canvas::has_drawable_link(&self.data.objects) {
            ctx.request_repaint();
        }

        // 浮层最后画（页之上）：重命名 / 删除确认 / T57 便签与选卡（便签 / 选卡
        // 要 media·data 在作用域，故在 draw_modals 之后页内直画）。
        self.draw_modals(ui, store);
        self.draw_note_modal(ui, canvas_rect);
        self.draw_picker_modal(ui, canvas_rect, data, media);
    }

    /// 对齐面板动作（T56r）：一条撤销；几何 = kz-core [`kz_core::board::align_selection`]
    /// 纯函数（参照 = 选中集整体包围盒，旋转对象用 AABB）。对齐不动叠放序 →
    /// 下标身份有效，选中集保留。
    fn apply_align(&mut self, mode: kz_core::board::AlignMode) {
        if self.selected.len() < 2 {
            return;
        }
        let aligned = kz_core::board::align_selection(&self.data.objects, &self.selected, mode);
        if aligned != self.data.objects {
            self.hist.push(self.data.objects.clone());
            self.data.objects = aligned;
            self.touch();
        }
    }

    /// 功能区下拉点项（T56r）：当前项 = 仅收起；其余项 = 占位 toast（需求方口径；
    /// 未来功能区加入 [`tools::BOARD_FEATURES`] 后在此接路由）。pub = 占位分支
    /// 测试直驱口径（表内当前仅一项，下拉无可点的非当前项）。
    pub fn select_feature(&mut self, idx: usize) {
        if idx != self.feature_idx {
            self.notice = Some((toast::Kind::Warn, "该功能区尚未开放".to_owned()));
        }
    }

    /// 右上角「适应内容」小钮矩形（右上角；1:1 已迁标签行）。
    fn fit_button_rect(&self, ui: &mut egui::Ui, canvas: Rect) -> Rect {
        let font = style::side_font();
        let w_fit = text::text_w(ui, "适应内容", &font) + BTN_PAD_X * 2.0;
        Rect::from_min_size(
            Pos2::new(
                canvas.right() - BTN_MARGIN - w_fit,
                canvas.top() + BTN_MARGIN,
            ),
            Vec2::new(w_fit, BTN_H),
        )
    }

    /// 文字就地编辑浮层（T58 = 旧版 createText 的 Textbox enterEditing 形态）：
    /// 文字对象在创建帧已入板，浮层 TextEdit 实时改其内容（对象内容即编辑缓冲）；
    /// 点画布别处 / Enter / Esc = 收编辑（旧版点击别处退出编辑、文字留在板上同义）。
    /// 返回 true = 编辑已结束（调用方清 `inter.text_edit`）。
    fn text_edit_overlay(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, canvas: Rect) -> bool {
        let Some(idx) = self.inter.text_edit else {
            return false;
        };
        // 对象没了（撤销 / 重做清过）→ 直接收编辑。
        if !matches!(self.data.objects.get(idx), Some(BoardObject::Text(_))) {
            return true;
        }
        // 点击捕获层（先注册 = 在浮层下层）：编辑中点画布任意处收编辑。
        let catcher = ui.interact(
            canvas,
            egui::Id::unique("board_text_catcher"),
            egui::Sense::click(),
        );
        let clicked_away = catcher.clicked();
        let view = self.view;
        let BoardObject::Text(t) = &mut self.data.objects[idx] else {
            return true;
        };
        let screen_pos = view.to_screen(Pos2::new(t.pos.x, t.pos.y));
        let zoom = view.zoom;
        let width = (t.width * zoom).max(60.0);
        let font = egui::FontId::proportional(t.font_size * zoom);
        let area_rect = Rect::from_min_size(
            screen_pos,
            Vec2::new(width + 4.0, t.font_size * zoom * 1.6 + 4.0),
        );
        let id = egui::Id::unique("board_text_edit_input");
        if !self.inter.text_focus_set {
            ctx.memory_mut(|m| m.request_focus(id));
            self.inter.text_focus_set = true;
        }
        let enter_or_esc =
            ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
        // 改动标记出闭包再记（t 借着 self.data——闭包内不能整借 self.touch()）。
        let mut content_changed = false;
        egui::Area::new(egui::Id::unique("board_text_edit_area"))
            .fixed_pos(area_rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut t.content)
                        .id(id)
                        .desired_width(width)
                        .font(font),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "文字内容")
                });
                if resp.changed() {
                    content_changed = true;
                }
            });
        if content_changed {
            self.touch();
        }
        clicked_away || enter_or_esc
    }

    // ===== T57 便签（产品 67 / 旧版 openNoteModal）=====

    /// 打开「添加便签」浮层（W 键 / 便签工具点画布共用）：字段默认值照旧版——
    /// 内容空（占位「输入便签内容…」）、宽高 240/160、内衬 = 第 2 色、框线 =
    /// 当前着色（在 11 色空间内，否则黑——旧版同规则）。
    pub fn open_note_modal(&mut self, now: f64) {
        self.note_buf = NoteDraft {
            content: String::new(),
            w: "240".to_owned(),
            h: "160".to_owned(),
            fill: NOTE_COLORS[1].to_owned(),
            frame: if FRAME_COLORS.iter().any(|(_, v)| *v == self.brush_color) {
                self.brush_color.clone()
            } else {
                COLOR_BLACK.to_owned()
            },
        };
        self.note_focus_set = false;
        self.note_modal.open(now);
    }

    /// 便签浮层（旧版 note-dialog 版式：左表单 = 内容文本域 / 宽高输入 / 内衬
    /// 色板 6 选一 / 框线色板 11 选一；右侧 = 实时预览 + 说明小字；底部 取消 /
    /// 确定）。预览与入板共用同一解析规则（`Number(v) || 默认` + 下限钳制），改
    /// 字段即所见即所得。确认落点 = 视口中心 + 已有便签数错位（旧版 addNote）。
    pub(crate) fn draw_note_modal(&mut self, ui: &mut egui::Ui, canvas: Rect) {
        if !self.note_modal.active() {
            return;
        }
        let Some((t, done)) = self.note_modal.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.note_modal.finish();
            return;
        }
        if self.note_modal.mask_clicked(ui, t) {
            return;
        }
        if !self.note_modal.live() {
            return;
        }
        let need_focus = !self.note_focus_set;
        let mut draft = std::mem::replace(
            &mut self.note_buf,
            NoteDraft {
                content: String::new(),
                w: String::new(),
                h: String::new(),
                fill: NOTE_COLORS[1].to_owned(),
                frame: COLOR_BLACK.to_owned(),
            },
        );
        let mut commit = false;
        let mut close = false;
        modal::panel(
            ui,
            "board_note_modal",
            Vec2::new(780.0, 430.0),
            t,
            |ui, panel, p| {
                p.text(
                    Pos2::new(panel.center().x, panel.top() + 26.0),
                    Align2::CENTER_CENTER,
                    "添加便签",
                    style::overlay_title_font(),
                    style::INK,
                );
                let form_left = panel.left() + 24.0;
                let form_w = panel.width() - 48.0 - 320.0 - 18.0;
                let mut y = panel.top() + 56.0;
                let font = style::label();

                // ── 内容（多行文本域，旧版 textarea 高 110、占位「输入便签内容…」）。
                p.text(
                    Pos2::new(form_left, y),
                    Align2::LEFT_CENTER,
                    "便签内容",
                    style::label_small(),
                    style::MUTED,
                );
                y += 16.0;
                let content_id = egui::Id::unique("board_note_content");
                let text_rect =
                    Rect::from_min_size(Pos2::new(form_left, y), Vec2::new(form_w, 104.0));
                let resp = ui.put(
                    text_rect,
                    egui::TextEdit::multiline(&mut draft.content)
                        .id(content_id)
                        .hint_text("输入便签内容…")
                        .desired_width(form_w)
                        .font(font.clone()),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "便签内容")
                });
                if need_focus {
                    ui.ctx().memory_mut(|m| m.request_focus(content_id));
                }
                y += 104.0 + 12.0;

                // ── 宽高行（旧版 `<label>宽度 <input></label>` 同款，输入宽 72）。
                p.text(
                    Pos2::new(form_left, y + 11.0),
                    Align2::LEFT_CENTER,
                    "宽度",
                    style::label_small(),
                    style::MUTED,
                );
                let w_rect =
                    Rect::from_min_size(Pos2::new(form_left + 32.0, y), Vec2::new(72.0, 22.0));
                let wr = ui.put(
                    w_rect,
                    egui::TextEdit::singleline(&mut draft.w).font(font.clone()),
                );
                wr.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "便签宽度")
                });
                let hx = form_left + 32.0 + 72.0 + 20.0;
                p.text(
                    Pos2::new(hx, y + 11.0),
                    Align2::LEFT_CENTER,
                    "高度",
                    style::label_small(),
                    style::MUTED,
                );
                let h_rect = Rect::from_min_size(Pos2::new(hx + 32.0, y), Vec2::new(72.0, 22.0));
                let hr = ui.put(
                    h_rect,
                    egui::TextEdit::singleline(&mut draft.h).font(font.clone()),
                );
                hr.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "便签高度")
                });
                y += 34.0;

                // ── 内衬色板（旧版 NOTE_COLORS 6 选一，圆点 → 方案 A 方块）。
                p.text(
                    Pos2::new(form_left, y),
                    Align2::LEFT_CENTER,
                    "内衬颜色（字体与内衬保持不变）",
                    style::label_small(),
                    style::MUTED,
                );
                y += 18.0;
                let mut x = form_left;
                for hex in NOTE_COLORS {
                    draw_swatch(
                        ui,
                        p,
                        egui::Id::unique(("board_note_fill", hex)),
                        Pos2::new(x, y),
                        hex,
                        &mut draft.fill,
                        format!("内衬 {hex}"),
                    );
                    x += 28.0;
                }
                y += 34.0;

                // ── 框线色板（旧版 DRAW_COLORS 11 选一，title = 色名）。
                p.text(
                    Pos2::new(form_left, y),
                    Align2::LEFT_CENTER,
                    "框体颜色（与「着色」同 11 色，默认当前着色）",
                    style::label_small(),
                    style::MUTED,
                );
                y += 18.0;
                let mut x = form_left;
                for (name, hex) in FRAME_COLORS {
                    draw_swatch(
                        ui,
                        p,
                        egui::Id::unique(("board_note_frame", hex)),
                        Pos2::new(x, y),
                        hex,
                        &mut draft.frame,
                        name.to_owned(),
                    );
                    x += 28.0;
                }

                // ── 右列：预览（旧版 border-left 分隔 + 预览盒 = 内衬底 / 框线 2px 描
                //    边 / 内容文字，显示宽高钳 [150,300]×[110,220]）。
                let prev_right = panel.right() - 24.0;
                let prev_left = prev_right - 302.0;
                let sep_x = prev_left - 18.0;
                pixel::line(
                    p,
                    [
                        Pos2::new(sep_x, panel.top() + 56.0),
                        Pos2::new(sep_x, panel.bottom() - 64.0),
                    ],
                    Stroke::new(1.0, style::HAIR),
                );
                p.text(
                    Pos2::new(prev_left, panel.top() + 62.0),
                    Align2::LEFT_CENTER,
                    "预览",
                    style::label_small(),
                    style::MUTED,
                );
                let pw = parse_dim(&draft.w, 240.0, 120.0)
                    .clamp(150.0, 300.0)
                    .min(302.0);
                let ph = parse_dim(&draft.h, 160.0, 90.0).clamp(110.0, 220.0);
                let prev_rect = Rect::from_min_size(
                    Pos2::new(prev_left, panel.top() + 80.0),
                    Vec2::new(pw, ph),
                );
                p.rect_filled(prev_rect, 0.0, canvas::parse_color(&draft.fill));
                pixel::stroke_rect(
                    p,
                    prev_rect,
                    Stroke::new(2.0, canvas::parse_color(&draft.frame)),
                    StrokeKind::Inside,
                );
                let preview_text = draft.content.trim();
                let preview_text = if preview_text.is_empty() {
                    "便签"
                } else {
                    preview_text
                };
                let g = p.layout(
                    preview_text.to_owned(),
                    FontId::proportional(13.0),
                    style::INK,
                    prev_rect.width() - 20.0,
                );
                p.galley(prev_rect.min + Vec2::new(10.0, 10.0), g, style::INK);
                let g = p.layout(
                    "预览同添加便签页面连在一起，右侧显示便签文字与框体颜色。".to_owned(),
                    style::label_xs(),
                    style::DIM,
                    302.0,
                );
                p.galley(
                    Pos2::new(prev_left, prev_rect.bottom() + 12.0),
                    g,
                    style::DIM,
                );

                // ── 底部两钮（重命名浮层同版式：取消 | 确认黑底）。
                let ppp = ui.ctx().pixels_per_point();
                let bw = 108.0;
                let cancel = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(panel.center().x - bw - 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    ),
                    ppp,
                );
                let ok = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(panel.center().x + 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    ),
                    ppp,
                );
                let no = ui.interact(cancel, egui::Id::unique("bn_no"), Sense::click());
                no.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消")
                });
                if no.clicked() {
                    close = true;
                }
                pixel::stroke_rect(p, cancel, Stroke::new(1.0, style::INK), StrokeKind::Inside);
                p.text(
                    cancel.center(),
                    Align2::CENTER_CENTER,
                    "取消",
                    FontId::proportional(12.0),
                    style::INK,
                );
                let yes = ui.interact(ok, egui::Id::unique("bn_yes"), Sense::click());
                yes.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "确定")
                });
                if yes.clicked() {
                    commit = true;
                }
                p.rect_filled(ok, 0.0, style::INK);
                p.text(
                    ok.center(),
                    Align2::CENTER_CENTER,
                    "确定",
                    FontId::proportional(12.0),
                    style::ON_INK,
                );
            },
        );
        self.note_buf = draft;
        if need_focus {
            self.note_focus_set = true;
        }
        if close {
            self.note_modal.close(ui.ctx().time());
        }
        if commit {
            self.note_modal.close(ui.ctx().time());
            self.note_confirm(canvas);
        }
    }

    /// 便签确认入板（旧版确定钮：内容 trim 空 = 「便签」、宽高解析钳下限、
    /// 落点 = 视口中心 − 半宽高 + 已有便签数错位 (idx%3)×250 / (idx/3)×190）。
    fn note_confirm(&mut self, canvas: Rect) {
        let (content, w, h, fill, frame) = {
            let d = &self.note_buf;
            let t = d.content.trim();
            (
                if t.is_empty() {
                    "便签".to_owned()
                } else {
                    t.to_owned()
                },
                parse_dim(&d.w, 240.0, 120.0),
                parse_dim(&d.h, 160.0, 90.0),
                d.fill.clone(),
                d.frame.clone(),
            )
        };
        let idx = self
            .data
            .objects
            .iter()
            .filter(|o| matches!(o, BoardObject::Note(_)))
            .count();
        let c = self.view.to_canvas(canvas.center());
        let pos = Pt {
            x: c.x - w / 2.0 + (idx % 3) as f32 * 250.0,
            y: c.y - h / 2.0 + (idx / 3) as f32 * 190.0,
        };
        self.add_object(BoardObject::Note(NoteObj {
            note_id: new_note_id(),
            content,
            pos,
            size: Size { w, h },
            fill,
            frame_color: frame,
            rotation: 0.0,
        }));
    }

    /// 打开「导入卡牌」选卡浮层（旧版 card-picker：搜索框 + 网格；搜索 = 卡名
    /// 包含、列表 = playable 卡前 60，无旧版网络防抖——即时模式同帧过滤）。
    pub fn open_card_picker(&mut self, now: f64) {
        self.picker_search.clear();
        self.picker_modal.open(now);
    }

    /// 选卡浮层（标题「导入卡牌」+ 搜索框 + 6 列卡网格（整卡缩略 + 卡名，滚动
    /// 上限 460 视口）+ 底部「关闭」）。点卡 = 放上画布并关浮层（旧版：落点 =
    /// 视口中心 −110/−150 + 已有卡数错位 (idx%3)×240 / (idx/3)×340，落板宽 220）。
    pub(crate) fn draw_picker_modal(
        &mut self,
        ui: &mut egui::Ui,
        canvas: Rect,
        data: &kz_core::OfficialData,
        media: &mut kz_media::CardMedia,
    ) {
        if !self.picker_modal.active() {
            return;
        }
        let Some((t, done)) = self.picker_modal.progress(ui.ctx()) else {
            return;
        };
        if done {
            self.picker_modal.finish();
            return;
        }
        if self.picker_modal.mask_clicked(ui, t) {
            return;
        }
        if !self.picker_modal.live() {
            return;
        }
        let q = self.picker_search.trim().to_lowercase();
        let cards: Vec<&Card> = data
            .cards
            .iter()
            .filter(|c| c.playable)
            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
            .take(60)
            .collect();
        let mut search = std::mem::take(&mut self.picker_search);
        let mut close = false;
        let mut pick: Option<String> = None;
        const PICKER_COLS: usize = 6;
        modal::panel(
            ui,
            "board_card_picker",
            Vec2::new(720.0, 560.0),
            t,
            |ui, panel, p| {
                p.text(
                    Pos2::new(panel.center().x, panel.top() + 26.0),
                    Align2::CENTER_CENTER,
                    "导入卡牌",
                    style::overlay_title_font(),
                    style::INK,
                );
                let ppp = ui.ctx().pixels_per_point();
                let x_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - 24.0 - 14.0, panel.top() + 26.0),
                        Vec2::splat(28.0),
                    ),
                    ppp,
                );
                let x = ui.interact(x_rect, egui::Id::unique("bp_close"), Sense::click());
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭")
                });
                p.text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::DIM,
                );
                if x.clicked() {
                    close = true;
                }
                // 搜索框（旧版 placeholder「搜索卡牌…」）。
                let search_rect = Rect::from_min_size(
                    Pos2::new(panel.left() + 24.0, panel.top() + 54.0),
                    Vec2::new(panel.width() - 48.0, 28.0),
                );
                let sr = ui.put(
                    search_rect,
                    egui::TextEdit::singleline(&mut search)
                        .hint_text("搜索卡牌…")
                        .font(style::label()),
                );
                sr.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "搜索卡牌")
                });
                // 卡网格（6 列，滚动；旧版 max-height 460）。
                let grid_top = panel.top() + 92.0;
                let grid_h = panel.bottom() - 64.0 - grid_top;
                let cell_w =
                    (panel.width() - 48.0 - (PICKER_COLS - 1) as f32 * 7.0) / PICKER_COLS as f32;
                let cell_img_h = cell_w * crate::widgets::card_tile::IMG_RATIO;
                let cell_h = cell_img_h + 18.0;
                let mut grid_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        Pos2::new(panel.left() + 24.0, grid_top),
                        Vec2::new(panel.width() - 48.0, grid_h),
                    )));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(grid_h)
                    .show(&mut grid_ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::splat(7.0);
                        egui::Grid::new("board_pick_grid")
                            .min_col_width(cell_w)
                            .spacing([7.0, 7.0])
                            .show(ui, |ui| {
                                for row in cards.chunks(PICKER_COLS) {
                                    for card in row {
                                        let (cell, r) = ui.allocate_exact_size(
                                            Vec2::new(cell_w, cell_h),
                                            Sense::click(),
                                        );
                                        r.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::accesskit::Role::Button,
                                                true,
                                                format!("选用 {}", card.name),
                                            )
                                        });
                                        if r.clicked() {
                                            pick = Some(card.id.clone());
                                        }
                                        // 绘制走滚动区 painter（裁剪 = 滚动视口）——面板
                                        // painter 裁剪只到面板矩形，滚动内容会溢出面板外
                                        //（首版黄金图实测踩到）。
                                        let cp = ui.painter_at(cell);
                                        let img = Rect::from_min_size(
                                            cell.left_top(),
                                            Vec2::new(cell_w, cell_img_h),
                                        );
                                        match media.grid_texture(&card.id, &card.image_rel) {
                                            Some(tex) => {
                                                cp.image(
                                                    tex.id(),
                                                    img,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    egui::Color32::WHITE,
                                                );
                                            }
                                            None => {
                                                cp.rect_filled(img, 0.0, style::SURFACE2);
                                            }
                                        }
                                        pixel::stroke_rect(
                                            &cp,
                                            img,
                                            Stroke::new(1.0, style::HAIR),
                                            StrokeKind::Inside,
                                        );
                                        cp.text(
                                            Pos2::new(
                                                cell.center().x,
                                                cell.top() + cell_img_h + 9.0,
                                            ),
                                            Align2::CENTER_CENTER,
                                            truncate_name(&card.name),
                                            FontId::proportional(11.0),
                                            style::INK,
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                // 底部「关闭」（旧版 footer）。
                let foot_cy = panel.bottom() - 34.0;
                let close_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - 24.0 - 60.0, foot_cy),
                        Vec2::new(88.0, 28.0),
                    ),
                    ppp,
                );
                if ui
                    .interact(
                        close_rect,
                        egui::Id::unique("bp_foot_close"),
                        Sense::click(),
                    )
                    .clicked()
                {
                    close = true;
                }
                pixel::stroke_rect(
                    p,
                    close_rect,
                    Stroke::new(1.0, style::INK),
                    StrokeKind::Inside,
                );
                p.text(
                    close_rect.center(),
                    Align2::CENTER_CENTER,
                    "关闭",
                    FontId::proportional(12.0),
                    style::INK,
                );
            },
        );
        self.picker_search = search;
        if let Some(id) = pick {
            self.place_card(canvas, &id);
            close = true;
        }
        if close {
            self.picker_modal.close(ui.ctx().time());
        }
    }

    /// 卡牌落板（旧版 addCardImage：宽 220、高按卡面实比 416:585、落点 = 视口
    /// 中心 −110/−150 + 已有卡数错位、默认无描边）。
    fn place_card(&mut self, canvas: Rect, card_id: &str) {
        let idx = self
            .data
            .objects
            .iter()
            .filter(|o| matches!(o, BoardObject::Card(_)))
            .count();
        let c = self.view.to_canvas(canvas.center());
        let w = 220.0;
        let h = w * crate::widgets::card_tile::IMG_RATIO;
        let pos = Pt {
            x: c.x - 110.0 + (idx % 3) as f32 * 240.0,
            y: c.y - 150.0 + (idx / 3) as f32 * 340.0,
        };
        self.add_object(BoardObject::Card(kz_core::board::CardObj {
            card_id: card_id.to_owned(),
            pos,
            size: Size { w, h },
            rotation: 0.0,
            color: None,
        }));
    }

    /// 链接工具点便签（旧版 pickLinkNote 全流程）。
    fn link_press(&mut self, note_id: String) {
        match &self.link_start {
            None => {
                self.link_start = Some(note_id);
                self.notice = Some((toast::Kind::Success, "请选择终点便签".to_owned()));
            }
            Some(start) if *start == note_id => {
                self.notice = Some((toast::Kind::Warn, "起点与终点不能相同".to_owned()));
            }
            Some(start) => {
                let bidirectional = self.bidirectional;
                self.add_object(BoardObject::Link(LinkObj {
                    from_note: start.clone(),
                    to_note: note_id,
                    bidirectional,
                }));
                self.link_start = None;
                self.notice = Some((
                    toast::Kind::Success,
                    if bidirectional {
                        "已创建双向链接".to_owned()
                    } else {
                        "已创建链接".to_owned()
                    },
                ));
            }
        }
    }
}

/// 色板色块（弹窗内衬 / 框线共用：20px 方块，选中 = 1.5 ink 描边，未选 = hair）。
fn draw_swatch(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id: egui::Id,
    at: Pos2,
    hex: &str,
    target: &mut String,
    label: String,
) {
    let selected = target == hex;
    let r = Rect::from_min_size(at, Vec2::splat(20.0));
    let resp = ui.interact(r, id, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, label.clone())
    });
    if resp.clicked() {
        *target = hex.to_owned();
    }
    p.rect_filled(r, 0.0, canvas::parse_color(hex));
    pixel::stroke_rect(
        p,
        r,
        Stroke::new(
            if selected { 1.5 } else { 1.0 },
            if selected { style::INK } else { style::HAIR },
        ),
        StrokeKind::Inside,
    );
}

/// 卡名截断（16 字符上限，超出加省略号——deck_cover 封面浮层同款）。
fn truncate_name(name: &str) -> String {
    const MAX: usize = 16;
    if name.chars().count() <= MAX {
        return name.to_owned();
    }
    let mut s: String = name.chars().take(MAX).collect();
    s.push('…');
    s
}

/// 画布右上角文本小钮（自绘 = 补无障碍标签，坑 #38）。
fn canvas_button(ui: &mut egui::Ui, id: &'static str, label: &'static str, rect: Rect) -> bool {
    let resp = ui.interact(
        rect,
        egui::Id::unique(("board_page", id)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        0.0,
        if resp.hovered() {
            style::SURFACE2
        } else {
            style::BG
        },
    );
    pixel::stroke_rect(
        &painter,
        rect,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        style::side_font(),
        style::INK,
    );
    resp.clicked()
}
