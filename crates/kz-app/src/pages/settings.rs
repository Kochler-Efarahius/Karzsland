//! 设置页（T82 / 产品 §3.10 / 样机 12 + 草图 v2
//! `archive/2026-12-19-restructure/lab/userdata-dev/settings-sketch/`）。
//!
//! 六块统一栅格（决策 #115）：两列等宽、块间距一致、块内「标签列｜控件列」行式
//! 左右对齐、同类控件同行同高。数值层 = 样机交互源实值（坑 #30）：内容宽 1180、
//! 列距 46、行高 30、块题 14px/题距 4/留白 14、行标签 13px、页题 20px、页脚 11px。
//!
//! 读写链：控件改动 = 本页缓存即时更新 + `(key, value_json)` 入 `pending_writes`，
//! app.rs 每帧取走并落 `setting_set`（产品 90「改动即时保存并生效」）。读取侧容错
//! = kz-core `*_or` 助手（旧行形状不符回落默认，无迁移）。本页零直接 IO：备份 /
//! 回收站 / zip 导入导出只上报请求，动作在 app.rs 复用既有链路（T51/T79/T50）。

use std::collections::BTreeMap;

use egui::{Align2, Color32, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::settings::{
    bool_or, cards_list_form_or, default_shortcuts, default_value_json, export_default_or, keys,
    shortcuts_or, topbar_stats_or, u8_or, CardsListForm, ExportDefault, RESERVED_SHORTCUT_KEYS,
    TOPBAR_STAT_KEYS,
};

use crate::style;
use crate::widgets::{anim, hotkeys, pixel, text};

/// 内容区宽（草图 `.wrap` 1180 居中；超出留白，不足按可用宽收缩）。
const CONTENT_W: f32 = 1180.0;
/// 两列列距（草图 `grid2` gap 46）。
const COL_GAP: f32 = 46.0;
/// 块间垂直距（草图 `grid2` gap 34）。
const BLOCK_GAP: f32 = 34.0;
/// 行高（草图 `.row` 30）。
const ROW_H: f32 = 30.0;
/// 勾选框边长（草图 `.chk i` 13）。
const CHK: f32 = 13.0;
/// 行右缘留白（控件贴右的统一退距）。
const ROW_PAD_R: f32 = 8.0;
/// 分段控件高（草图 `.seg span` 12px 字 + 4px 上下内距 ≈ 24 含描边）。
const SEG_H: f32 = 24.0;
const SEG_PAD_X: f32 = 12.0;
/// 按钮：高 28（草图 `.btn` 12px 字 + 5px 上下内距取整）、水平内距 14。
const BTN_H: f32 = 28.0;
const BTN_PAD_X: f32 = 14.0;
/// 导入导出卡片内距（草图 `.io` padding 14px 16px）。
const CARD_PAD_Y: f32 = 14.0;
const CARD_PAD_X: f32 = 16.0;
/// 数值输入宽 / 高（草图 `.uline.num` min-width 90）。
const NUM_W: f32 = 90.0;
const NUM_H: f32 = 28.0;
/// 快捷键块表头行高（草图 `.hk th` 11px + 3px 上下距）。
const HK_HEAD_H: f32 = 22.0;
/// 快捷键「修改」小钮高（草图 `.hk .edit` 11px 字 + 2px 上下内距）。
const HK_BTN_H: f32 = 22.0;
const HK_BTN_PAD_X: f32 = 12.0;
/// 录制态行高亮峰值透明度（草图 `.hk-rec td` rgba(0,0,0,.06)；M-18 过渡可打断）。
const HK_REC_HIGHLIGHT: f32 = 0.06;
/// 录制中该行快捷键列淡出的谷值（草图 `opacity:.35`）。
const HK_REC_DIM: f32 = 0.35;
/// 按钮字号（草图 `.btn` 12px）。
fn btn_font() -> FontId {
    FontId::proportional(12.0)
}

/// 页面缓存值（reload 时从 store / 默认值装配；控件改动即时更新）。
#[derive(Clone, Debug)]
struct Values {
    /// 顶栏四统计显示与否（顺序 = [`TOPBAR_STAT_KEYS`]：cards/diy/decks/boards）。
    stats: [bool; 4],
    topbar_collapsed: bool,
    precise_input: bool,
    reduce_motion: bool,
    cards_list_form: CardsListForm,
    export_default: ExportDefault,
    confirm_delete_deck: bool,
    confirm_delete_board: bool,
    diy_main_cap: u8,
    diy_ally_cap: u8,
    diy_ally_gold: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            stats: [true, true, false, false],
            topbar_collapsed: false,
            precise_input: true,
            reduce_motion: false,
            cards_list_form: CardsListForm::Spread,
            export_default: ExportDefault::Code,
            confirm_delete_deck: true,
            confirm_delete_board: true,
            diy_main_cap: 28,
            diy_ally_cap: 12,
            diy_ally_gold: false,
        }
    }
}

/// 上报 app.rs 的状态提示（M-03 toast；快捷键改键成功用，失败提示走表下内联冲突行）。
#[derive(Clone, Debug)]
pub struct Notice {
    pub warn: bool,
    pub msg: String,
}

/// 设置页（T82 / T83）。无库路径（store = None，快照）按默认值渲染。
#[derive(Default)]
pub struct SettingsPage {
    pub focus_shortcuts: bool,
    help_open: [bool; 2],
    values: Values,
    /// 数据库文件字节数（None = 库未开，显示「—」）。
    db_size: Option<u64>,
    /// 回收站条数（None = 库未开，显示「—」）。
    trash_count: Option<usize>,
    /// 备份列表缓存（T83 / 决策 #114⑤ 底部整宽区）：进页 `reload_backups` 读一次，
    /// 创建 / 恢复后由 app.rs 再刷。无库 = 空（空态文案「还没有备份」）。
    backups: Vec<kz_store::BackupItem>,
    /// 进页 reload 锚（`Route::switched_at`；值变 = 切过页，重读一次）。
    /// None = 尚未加载（A8 F1：启动直落本页时 `Route::starting_at` 的
    /// `switched_at = 0.0` 与 f64 缺省 0.0 相等，首次 `ensure_loaded` 永不触发——
    /// 显式「未加载」态保证首进必载一次）。
    loaded_at: Option<f64>,
    /// 本帧累计的待落库键值（app.rs 取走落 `setting_set`，失败 toast）。
    pending_writes: Vec<(String, String)>,
    /// 键位表 UI 缓存（T92：动作 id → 键位串列表）。reload 从 store 容错读；
    /// 录制接受 / 恢复默认时整表更新 + `(SHORTCUTS, json)` 入 pending_writes
    /// （app.rs 落库后重建分发表，产品 103「旧键不再触发、新键触发」）。
    shortcuts: BTreeMap<String, Vec<String>>,
    /// 录制中的动作 id（决策 #43）。再点「修改」/ 切页（reload）/ 接受 / 恢复默认都会清；
    /// 录制期间鼠标点击不产生任何设置（#43），只吃键盘（app.rs 全局分发让路）。
    recording: Option<&'static str>,
    /// 录制中的内联提示（保留键 / 已占用；草图「冲突」行，显示在表下）。
    conflict: Option<String>,
    /// 上报 app.rs 的 toast（改键成功 / 恢复默认）。
    notice: Option<Notice>,
    // ── 请求上报（动作在 app.rs 复用既有链路）──
    /// 「导出卡组 ZIP」：app.rs 按 EXPORT_DEFAULT 分流（image/both 直接打包，code 开勾选浮层）。
    pub deck_zip_export_request: bool,
    /// 「导入卡组 ZIP」：app.rs `import_zip`（T51 同链路）。
    pub deck_zip_import_request: bool,
    /// 「导出 DIY ZIP」：app.rs `export_diy_zip`（T79 同链路）。
    pub diy_zip_export_request: bool,
    /// 「导入 DIY ZIP」：app.rs `import_diy_zip_from_dialog`（T79 同链路）。
    pub diy_zip_import_request: bool,
    /// 「立即备份」：app.rs 满 7 先确认浮层（草图态样「手动备份已满 7 份」）否则直接建。
    pub backup_request: bool,
    /// 「恢复」请求位（Some(备份文件名)）：app.rs 开恢复确认浮层（草图态样「恢复备份」）。
    pub restore_request: Option<String>,
    /// 「打开回收站」：app.rs 拉条目开 `deck_trash` 浮层（T50 同链路）。
    pub open_trash_request: bool,
}

impl SettingsPage {
    /// 从 store 读全部键（读取侧容错：坏行 / 缺行回落 kz-core 默认）+ 真实信息值。
    pub fn reload(&mut self, store: Option<&kz_store::Store>) {
        let raw =
            |key: &str| -> Option<String> { store.and_then(|s| s.setting_get(key).ok().flatten()) };
        let stats = topbar_stats_or(raw(keys::TOPBAR_STATS).as_deref());
        let stat_of = |k: &str| stats.contains(&k);
        self.values = Values {
            stats: [
                stat_of("cards"),
                stat_of("diy"),
                stat_of("decks"),
                stat_of("boards"),
            ],
            topbar_collapsed: bool_or(raw(keys::TOPBAR_COLLAPSED).as_deref(), false),
            precise_input: bool_or(raw(keys::PRECISE_INPUT).as_deref(), true),
            reduce_motion: bool_or(raw(keys::REDUCE_MOTION).as_deref(), false),
            cards_list_form: cards_list_form_or(raw(keys::CARDS_LIST_FORM).as_deref()),
            export_default: export_default_or(raw(keys::EXPORT_DEFAULT).as_deref()),
            confirm_delete_deck: bool_or(raw(keys::CONFIRM_DELETE_DECK).as_deref(), true),
            confirm_delete_board: bool_or(raw(keys::CONFIRM_DELETE_BOARD).as_deref(), true),
            diy_main_cap: u8_or(raw(keys::DIY_MAIN_CAP).as_deref(), 28),
            diy_ally_cap: u8_or(raw(keys::DIY_ALLY_CAP).as_deref(), 12),
            diy_ally_gold: bool_or(raw(keys::DIY_ALLY_GOLD).as_deref(), false),
        };
        // 键位表（T92）：容错读（坏行 / 缺行回落 kz-core 默认表）。
        // 进页 = 重新从库读：录制中切页放弃（决策 #43）在这里自然回滚——
        // 录制只动 UI 缓存、不落库，未接受的新键位随 reload 丢弃。
        self.shortcuts = shortcuts_or(raw(keys::SHORTCUTS).as_deref());
        self.recording = None;
        self.conflict = None;
        // 数据与备份（产品 §3.10 / T83）：库大小从 Store 路径算；回收站条数查
        // trash 表；备份数在 ensure_loaded 里随 reload_backups 读（需备份目录）。
        self.db_size = store.and_then(|s| std::fs::metadata(s.db_path()).ok().map(|m| m.len()));
        self.trash_count = store.and_then(|s| s.trash_list().ok().map(|l| l.len()));
    }

    /// 进页首帧 reload 一次（`switched_at` 变 = 刚切进本页；尚未加载 = 必载）。
    pub fn ensure_loaded(&mut self, store: Option<&kz_store::Store>, switched_at: f64) {
        if self.loaded_at != Some(switched_at) {
            self.loaded_at = Some(switched_at);
            self.reload(store);
            // 备份列表（T83）：与页面值同拍重读（读目录 + 每份校验，≤14+3 份毫秒级）。
            self.reload_backups(store.map(|s| backups_dir_of(s.db_path())).as_deref());
        }
    }

    /// 回到「尚未加载」态（A8 挂账 / fix-B5 任务 2：恢复后重开库失败分支用——
    /// store 已 None、路由未切，锚相等会让 `ensure_loaded` 永不触发；置 None 后
    /// 下一帧按当前 store 重读一次，复用上面单一机制，不另起第二套刷新链）。
    pub fn mark_unloaded(&mut self) {
        self.loaded_at = None;
    }

    /// 重读备份列表（T83）。`None` = 无库，清空（快照确定性空态）。
    pub fn reload_backups(&mut self, backups_dir: Option<&std::path::Path>) {
        self.backups = backups_dir.map(kz_store::list_backups).unwrap_or_default();
    }

    /// 数据信息行真值重读（T84：回收站条数随恢复 / 彻底删除即时刷新，产品 §3.10
    /// 「随数据变化」口径）——不动其他控件缓存（键值 reload 是换库级事件）。
    pub fn refresh_data_info(&mut self, store: Option<&kz_store::Store>) {
        self.db_size = store.and_then(|s| std::fs::metadata(s.db_path()).ok().map(|m| m.len()));
        self.trash_count = store.and_then(|s| s.trash_list().ok().map(|l| l.len()));
    }

    /// 备份列表只读视图（app.rs 满 7 判定 / 恢复确认文案取行用）。
    pub fn backups(&self) -> &[kz_store::BackupItem] {
        &self.backups
    }

    /// 减少动效当前值（app.rs 构造时读一次作 ctx 旗标初值）。
    pub fn reduce_motion(&self) -> bool {
        self.values.reduce_motion
    }

    /// 取走待落库键值（app.rs 每帧调用）。
    pub fn take_writes(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.pending_writes)
    }

    /// 是否有动作在录制中（app.rs 据此给全局快捷键分发让路——T92 录制期间
    /// 按下的键归录制器，不触发动作本身）。
    pub fn recording_active(&self) -> bool {
        self.recording.is_some()
    }

    /// 放弃录制（切离设置页时 app.rs 调——决策 #43「切页 = 放弃」；录制不落库，
    /// 回滚 = 什么都不做，行显示本来就是修改前的值）。
    pub fn cancel_recording(&mut self) {
        if self.recording.take().is_some() {
            self.conflict = None;
        }
    }

    /// 取走上报 toast（app.rs 每帧调用）。
    pub fn take_notice(&mut self) -> Option<Notice> {
        self.notice.take()
    }

    /// 绘制整页。改动即时进 `pending_writes`（缓存同步更新，界面零延迟）。
    /// 六块纵向超出视口（草图为整页画布），整页走 ScrollArea（滚轮语义 = egui 原生；
    /// 坑 #29① 只禁程序化设 `scroll_offset`，这里不设）。
    pub fn show(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.page_body(ui));
    }

    fn page_body(&mut self, ui: &mut egui::Ui) {
        page_header(ui);
        let full = ui.max_rect();
        let w = full.width().min(CONTENT_W);
        let left_x = full.left() + (full.width() - w) * 0.5;
        let col_w = ((w - COL_GAP) / 2.0).max(240.0);
        let top = ui.cursor().top();
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            Pos2::new(left_x, top),
            Vec2::new(col_w, f32::INFINITY),
        )));
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            Pos2::new(left_x + col_w + COL_GAP, top),
            Vec2::new(col_w, f32::INFINITY),
        )));
        left_column(&mut left, self);
        right_column(&mut right, self);
        let bottom = left.min_rect().bottom().max(right.min_rect().bottom());
        // 把两列占的高度记回主流（ScrollArea 内容高才含栅格），再接底部整宽
        // 备份列表（T83 / 决策 #114⑤：照样机 12 页面内嵌，非浮层）与页脚。
        ui.add_space((bottom - top).max(0.0) + BLOCK_GAP);
        backup_list(ui, self);
        ui.add_space(BLOCK_GAP);
        super::help::guides(ui, &mut self.help_open[0..]);
        ui.add_space(26.0);
        about_footer(ui);
    }
}

// ─────────────────────────── 列装配（草图 v2 位次） ───────────────────────────

fn left_column(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_topbar(ui, &mut page.values, &mut page.pending_writes);
    ui.add_space(BLOCK_GAP);
    block_io(ui, page);
    ui.add_space(BLOCK_GAP);
    block_diy_caps(ui, &mut page.values, &mut page.pending_writes);
}

fn right_column(ui: &mut egui::Ui, page: &mut SettingsPage) {
    if std::mem::take(&mut page.focus_shortcuts) {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    block_shortcuts(ui, page);
    ui.add_space(BLOCK_GAP);
    block_export_delete(ui, page);
    ui.add_space(BLOCK_GAP);
    block_data(ui, page);
}

// ─────────────────────────── 块 1：顶栏 ───────────────────────────

fn block_topbar(ui: &mut egui::Ui, v: &mut Values, writes: &mut Vec<(String, String)>) {
    block_title(ui, "顶 栏", "统计显示在顶栏收起前的计数区");
    let labels = [
        ("总卡牌数", "cards"),
        ("DIY 卡牌数", "diy"),
        ("卡组数", "decks"),
        ("白板数", "boards"),
    ];
    for i in 0..labels.len() {
        let (label, key) = labels[i];
        let mut on = v.stats[i];
        if check_row(ui, key, label, &mut on) {
            v.stats[i] = on;
            let chosen: Vec<&str> = TOPBAR_STAT_KEYS
                .iter()
                .enumerate()
                .filter(|(j, _)| v.stats[*j])
                .map(|(_, k)| *k)
                .collect();
            let json =
                serde_json::to_string(&chosen).unwrap_or_else(|_| r#"["cards","diy"]"#.to_owned());
            writes.push((keys::TOPBAR_STATS.to_owned(), json));
        }
    }
    bool_ctrl_row(
        ui,
        keys::TOPBAR_COLLAPSED,
        "顶栏默认收起",
        &mut v.topbar_collapsed,
        writes,
    );
    bool_ctrl_row(
        ui,
        keys::PRECISE_INPUT,
        "精确数值输入",
        &mut v.precise_input,
        writes,
    );
    bool_ctrl_row(
        ui,
        keys::REDUCE_MOTION,
        "减少动效",
        &mut v.reduce_motion,
        writes,
    );
    // 卡牌排列 · 列表形式：舒展 / 紧凑（需求方 2026-12-10，默认舒展；消费端挂账 T84+）。
    let opts = ["舒展", "紧凑"];
    let (rect, _) = row_rect(ui);
    row_label(ui, rect, "卡牌排列 · 列表形式");
    let seg_w = seg_width(ui, &opts);
    if let Some(idx) = segment(
        ui,
        "cards_list_form",
        right_seg_rect(rect, seg_w),
        &opts,
        match v.cards_list_form {
            CardsListForm::Spread => 0,
            CardsListForm::Compact => 1,
        },
    ) {
        let form = if idx == 0 {
            CardsListForm::Spread
        } else {
            CardsListForm::Compact
        };
        if form != v.cards_list_form {
            v.cards_list_form = form;
            writes.push((
                keys::CARDS_LIST_FORM.to_owned(),
                format!("\"{}\"", form.as_str()),
            ));
        }
    }
}

fn bool_ctrl_row(
    ui: &mut egui::Ui,
    key: &str,
    label: &str,
    value: &mut bool,
    writes: &mut Vec<(String, String)>,
) {
    if check_row(ui, key, label, value) {
        writes.push((key.to_owned(), value.to_string()));
    }
}

// ─────────────────────────── 块 2：快捷键（T92 / G10 / 决策 #43·#45） ───────────────────────────

/// 快捷键块：三栏表格「中文操作名称｜修改｜快捷键」+ 录制态（M-18）+ 恢复默认。
/// 列宽按本列最宽内容统一（G10 同列对齐），行高 ROW_H、行标签 13px 同页栅格。
fn block_shortcuts(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_title(
        ui,
        "快 捷 键",
        "点「修改」后按键盘录入 · 鼠标不算 · 切页自动放弃",
    );
    // 录制中先吃键盘（本帧第一个非修饰键/组合键成为新键位候选；校验在
    // `apply_capture`：保留键 / 已占用拒绝续录，其余接受落库）。全局分发已让路
    // （app.rs 闸），这里吃掉的键不会再触发动作本身。
    let recording = page.recording;
    if let Some(action_id) = recording {
        if let Some((key, mods)) = capture_key(ui.ctx()) {
            page.apply_capture(action_id, key, mods);
        }
    }
    let full_w = ui.available_width();
    // 列宽 = 本列最宽内容（操作名 13px / 修改钮与录制提示取大者），快捷键列吃剩余。
    let name_w = hotkeys::ALL_ACTIONS
        .iter()
        .map(|a| text::text_w(ui, a.zh_name(), &style::row_font()))
        .max_by(|a, b| a.total_cmp(b))
        .unwrap_or(0.0)
        + 18.0;
    let rec_w = text::text_w(ui, "请按下新的快捷键…", &style::row_font_strong());
    let edit_w =
        (rec_w + 18.0).max(text::text_w(ui, "修改", &btn_font()) + HK_BTN_PAD_X * 2.0 + 18.0);
    let key_x = full_w.min(name_w + edit_w);
    let head_rect = Rect::from_min_size(ui.cursor().left_top(), Vec2::new(full_w, HK_HEAD_H));
    ui.allocate_exact_size(Vec2::new(full_w, HK_HEAD_H), Sense::hover());
    let head_font = style::label_xs();
    for (x, label) in [(2.0, "操作"), (name_w, "修改"), (key_x, "快捷键")] {
        ui.painter().text(
            Pos2::new(head_rect.left() + x, head_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            head_font.clone(),
            style::DIM,
        );
    }
    pixel::line(
        ui.painter(),
        [
            Pos2::new(head_rect.left(), head_rect.bottom()),
            Pos2::new(head_rect.right(), head_rect.bottom()),
        ],
        Stroke::new(1.0, style::LINE),
    );
    for action in hotkeys::ALL_ACTIONS {
        hk_row(ui, page, action, name_w, key_x);
    }
    // 冲突 / 保留键内联提示（草图「冲突」行；黑白灰语言下用 INK，× 非 ✕ 同 toast 口径）。
    if let Some(msg) = page.conflict.clone() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(full_w, 20.0), Sense::hover());
        let id = Id::unique("hk_conflict");
        ui.interact(rect, id, Sense::hover()).widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, format!("× {msg}"))
        });
        ui.painter().text(
            Pos2::new(rect.left() + 2.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("× {msg}"),
            style::label_xs().clone(),
            style::INK,
        );
    }
    // 底部「恢复默认」（G10：整表回 kz-core 默认 + 即时生效）。
    ui.add_space(12.0);
    let w = text::text_w(ui, "恢复默认", &btn_font()) + BTN_PAD_X * 2.0;
    let row_left = ui.cursor().left();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(full_w, BTN_H), Sense::hover());
    let btn_rect = Rect::from_min_size(
        Pos2::new(row_left + full_w - w, rect.top()),
        Vec2::new(w, BTN_H),
    );
    if push_button(
        ui,
        Id::unique("hk_restore"),
        btn_rect,
        "恢复默认",
        false,
        "恢复默认",
    ) {
        page.shortcuts = default_shortcuts();
        page.recording = None;
        page.conflict = None;
        page.pending_writes.push((
            keys::SHORTCUTS.to_owned(),
            default_value_json(keys::SHORTCUTS)
                .expect("内置键位表字面量必合法")
                .to_owned(),
        ));
        page.notice = Some(Notice {
            warn: false,
            msg: "快捷键已恢复默认".to_owned(),
        });
    }
}

/// 表格一行（决策 #43「中文操作名称｜修改｜快捷键」）。
fn hk_row(
    ui: &mut egui::Ui,
    page: &mut SettingsPage,
    action: hotkeys::Action,
    name_w: f32,
    key_x: f32,
) {
    let full_w = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(full_w, ROW_H), Sense::hover());
    let is_recording = page.recording == Some(action.id());
    // M-18：录制行高亮透明度过渡（可打断），快捷键列同步淡出。
    let t = anim::toggle(
        ui.ctx(),
        Id::unique(("hk_rec_anim", action.id())),
        is_recording,
        style::MOTION_MICRO,
    );
    if t > 0.0 {
        ui.painter().rect_filled(
            row,
            0.0,
            Color32::from_black_alpha((HK_REC_HIGHLIGHT * t * 255.0) as u8),
        );
    }
    // 栏 1：中文操作名称（注册成 Label 节点——行名可查 + 无障碍可读）。
    let name_id = Id::unique(("hk_name", action.id()));
    ui.interact(row, name_id, Sense::hover()).widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Label,
            true,
            action.zh_name().to_owned(),
        )
    });
    ui.painter().text(
        Pos2::new(row.left() + 2.0, row.center().y),
        Align2::LEFT_CENTER,
        action.zh_name(),
        style::row_font().clone(),
        style::INK,
    );
    // 栏 2：修改钮 / 录制提示（录制中钮让位给「请按下新的快捷键…」淡入；
    // 整行可点 = 取消——决策 #45「再点『修改』= 取消」的录制态落法：钮已被
    // 录制提示顶掉，取消手势落在本行原钮区域，点到行别处不算取消）。
    if is_recording {
        let id = Id::unique(("hk_rec", action.id()));
        let cancel = ui.interact(
            Rect::from_min_max(
                Pos2::new(row.left() + name_w, row.top()),
                row.right_bottom(),
            ),
            id,
            Sense::click(),
        );
        cancel.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                "请按下新的快捷键…".to_owned(),
            )
        });
        ui.painter().text(
            Pos2::new(row.left() + name_w, row.center().y),
            Align2::LEFT_CENTER,
            "请按下新的快捷键…",
            style::row_font_strong().clone(),
            anim::fade(style::INK, t),
        );
        if cancel.clicked() {
            page.recording = None;
            page.conflict = None;
        }
    } else {
        let btn_w = text::text_w(ui, "修改", &btn_font()) + HK_BTN_PAD_X * 2.0;
        let btn_rect = Rect::from_center_size(
            Pos2::new(row.left() + name_w + btn_w * 0.5, row.center().y),
            Vec2::new(btn_w, HK_BTN_H),
        );
        let a11y = format!("修改{}快捷键", action.zh_name());
        if push_button(
            ui,
            Id::unique(("hk_edit", action.id())),
            btn_rect,
            "修改",
            false,
            &a11y,
        ) {
            if page.recording == Some(action.id()) {
                // 再点「修改」= 取消（决策 #45），行保持修改前值。
                page.recording = None;
                page.conflict = None;
            } else {
                page.recording = Some(action.id());
                page.conflict = None;
            }
        }
    }
    // 栏 3：当前键位（首键位 13px ink，其余键位 11px dim 续接——send_to_board 双键位
    // 「B / Ctrl+B」草图口径）。录制中整列淡到 HK_REC_DIM（M-18）。
    let labels = page.shortcuts.get(action.id()).cloned().unwrap_or_default();
    let shown: Vec<String> = labels.iter().map(|l| hotkeys::display_label(l)).collect();
    let full = shown.join(" / ");
    let id = Id::unique(("hk_key", action.id()));
    ui.interact(row, id, Sense::hover()).widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, full.clone())
    });
    let mut x = row.left() + key_x;
    let alpha = 1.0 - (1.0 - HK_REC_DIM) * t;
    for (i, s) in shown.iter().enumerate() {
        let (font, color) = if i == 0 {
            (style::row_font().clone(), anim::fade(style::INK, alpha))
        } else {
            (style::label_xs().clone(), anim::fade(style::DIM, alpha))
        };
        ui.painter().text(
            Pos2::new(x, row.center().y),
            Align2::LEFT_CENTER,
            s,
            font,
            color,
        );
        x += text::text_w(ui, s, &style::row_font()) + 8.0;
    }
    // 行分隔线（草图 `.hk td` border-bottom 12% 黑 ≈ HAIR）。
    pixel::line(
        ui.painter(),
        [
            Pos2::new(row.left(), row.bottom()),
            Pos2::new(row.right(), row.bottom()),
        ],
        Stroke::new(1.0, style::HAIR),
    );
}

/// 录制吃键：本帧第一个按下的非修饰键/组合键（重复帧忽略；文本框聚焦时不吃——
/// 打字场景的键归输入框，录制继续等）。鼠标事件天然不进这里（决策 #43）。
/// 闸用 `text_edit_focused` 而非 `egui_wants_keyboard_input`：后者「任意 widget 有焦点」
/// 都算——Tab 本身会触发 egui 焦点遍历（无焦点时聚焦首个可聚焦件），录制「Tab 是
/// 保留键」这条路径会被自己的焦点副作用堵死（kittest 实测抓到）。
fn capture_key(ctx: &egui::Context) -> Option<(Key, Modifiers)> {
    if ctx.text_edit_focused() {
        return None;
    }
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if !hotkeys::is_modifier_key(*key) => Some((*key, *modifiers)),
            _ => None,
        })
    })
}

impl SettingsPage {
    /// 录制态消费一个按键候选（T92 步骤 4 校验，#45）：拒绝不落值、保持修改前
    /// 不变、提示后继续录制；通过则整键覆盖 + 待落库 + toast（产品 103）。
    fn apply_capture(&mut self, action_id: &'static str, key: Key, mods: Modifiers) {
        let Some(label) = hotkeys::format_label(mods.ctrl, mods.shift, mods.alt, key) else {
            // 键名表外的键（F13+ / 多媒体键等）：不产生设置，继续等。
            return;
        };
        let display = hotkeys::display_label(&label);
        // 保留键（决策 #45：Tab / Enter / 方向键 / 空格）。
        if RESERVED_SHORTCUT_KEYS.contains(&label.as_str()) {
            self.conflict = Some(format!("「{display}」是保留键，换一个试试"));
            return;
        }
        // 已被其他动作占用（自身现有键位除外；比较大小写不敏感，kz-core 同口径）。
        for (other_id, labels) in &self.shortcuts {
            if other_id == action_id {
                continue;
            }
            if labels.iter().any(|l| l.eq_ignore_ascii_case(&label)) {
                let name = hotkeys::Action::from_id(other_id)
                    .map(|a| a.zh_name())
                    .unwrap_or("未知操作");
                self.conflict = Some(format!("「{display}」已用于：{name} —— 继续录制"));
                return;
            }
        }
        // 接受：整键覆盖（该动作键位表收敛为这一条；多键位如 B/Ctrl+B 由此改单键位）。
        let new_list = vec![label.clone()];
        if self.shortcuts.get(action_id) == Some(&new_list) {
            // 与现状相同：无变化，静默收卷。
            self.recording = None;
            self.conflict = None;
            return;
        }
        self.shortcuts.insert(action_id.to_owned(), new_list);
        let json = serde_json::to_string(&self.shortcuts).unwrap_or_else(|_| {
            kz_core::settings::default_value_json(keys::SHORTCUTS)
                .expect("内置字面量必合法")
                .to_owned()
        });
        self.pending_writes.push((keys::SHORTCUTS.to_owned(), json));
        let zh = hotkeys::Action::from_id(action_id)
            .map(|a| a.zh_name())
            .unwrap_or("快捷键");
        self.notice = Some(Notice {
            warn: false,
            msg: format!("「{zh}」已改为 {display}"),
        });
        self.recording = None;
        self.conflict = None;
    }
}

// ─────────────────────────── 块 3：导入与导出 ───────────────────────────

fn block_io(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_title(ui, "导入与导出", "卡组、DIY 的导入导出都集中在这里");
    io_card(ui, |ui| {
        io_head(ui, "卡组", "ZIP 包 · 含卡表、封面与代码");
        io_desc(
            ui,
            "按电脑或备份时整包迁移；导出范围在下方「导出与删除」里设置。",
        );
        ui.add_space(10.0);
        buttons_row(
            ui,
            &[
                ("deck_zip_import", "导入卡组 ZIP", false),
                ("deck_zip_export", "导出卡组 ZIP", false),
            ],
            page,
        );
    });
    ui.add_space(12.0);
    io_card(ui, |ui| {
        io_head(ui, "DIY 卡", "ZIP 包 · 卡面与模板");
        io_desc(
            ui,
            "DIY 压缩包可以整包导入另一台电脑的 DIY 库，编号重复的卡会跳过。",
        );
        ui.add_space(10.0);
        buttons_row(
            ui,
            &[
                ("diy_zip_import", "导入 DIY ZIP", false),
                ("diy_zip_export", "导出 DIY ZIP", false),
            ],
            page,
        );
    });
}

/// 按钮行（点击直接置位页请求；salt ↔ 请求位一一对应）。
fn buttons_row(
    ui: &mut egui::Ui,
    defs: &[(&'static str, &'static str, bool)],
    page: &mut SettingsPage,
) {
    ui.horizontal(|ui| {
        for (salt, label, dark) in defs {
            let w = text::text_w(ui, label, &btn_font()) + BTN_PAD_X * 2.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, BTN_H), Sense::hover());
            if push_button(ui, Id::unique(*salt), rect, label, *dark, label) {
                match *salt {
                    "deck_zip_import" => page.deck_zip_import_request = true,
                    "deck_zip_export" => page.deck_zip_export_request = true,
                    "diy_zip_import" => page.diy_zip_import_request = true,
                    "diy_zip_export" => page.diy_zip_export_request = true,
                    "backup_now" => page.backup_request = true,
                    "open_trash" => page.open_trash_request = true,
                    _ => {}
                }
            }
        }
    });
}

// ─────────────────────────── 块 4：导出与删除 ───────────────────────────

fn block_export_delete(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_title(ui, "导出与删除", "导出内容档位与危险操作确认");
    let v = &mut page.values;
    let writes = &mut page.pending_writes;
    // 卡组导出默认：三档分段「仅代码 / 仅图片 / 代码+图片」（旧版 exportDefault 现行）。
    let opts = ["仅代码", "仅图片", "代码+图片"];
    let (rect, _) = row_rect(ui);
    row_label(ui, rect, "卡组导出默认");
    let seg_w = seg_width(ui, &opts);
    let sel = match v.export_default {
        ExportDefault::Code => 0,
        ExportDefault::Image => 1,
        ExportDefault::Both => 2,
    };
    if let Some(idx) = segment(
        ui,
        "export_default",
        right_seg_rect(rect, seg_w),
        &opts,
        sel,
    ) {
        let ed = match idx {
            1 => ExportDefault::Image,
            2 => ExportDefault::Both,
            _ => ExportDefault::Code,
        };
        if ed != v.export_default {
            v.export_default = ed;
            writes.push((
                keys::EXPORT_DEFAULT.to_owned(),
                format!("\"{}\"", ed.as_str()),
            ));
        }
    }
    bool_ctrl_row(
        ui,
        keys::CONFIRM_DELETE_DECK,
        "删除卡组前二次确认",
        &mut v.confirm_delete_deck,
        writes,
    );
    bool_ctrl_row(
        ui,
        keys::CONFIRM_DELETE_BOARD,
        "删除白板前二次确认",
        &mut v.confirm_delete_board,
        writes,
    );
}

// ─────────────────────────── 块 5：DIY 上限 ───────────────────────────

fn block_diy_caps(ui: &mut egui::Ui, v: &mut Values, writes: &mut Vec<(String, String)>) {
    block_title(ui, "DIY 上限", "新建 DIY 卡组时");
    // 上限域 = 0..=40（旧版 settings.py 口径；键校验层仍是 u8 形状）。
    if num_row(ui, "diy_main_cap", "主国上限", &mut v.diy_main_cap, 0, 40) {
        writes.push((keys::DIY_MAIN_CAP.to_owned(), v.diy_main_cap.to_string()));
    }
    if num_row(ui, "diy_ally_cap", "盟国上限", &mut v.diy_ally_cap, 0, 40) {
        writes.push((keys::DIY_ALLY_CAP.to_owned(), v.diy_ally_cap.to_string()));
    }
    bool_ctrl_row(
        ui,
        keys::DIY_ALLY_GOLD,
        "盟国允许金卡",
        &mut v.diy_ally_gold,
        writes,
    );
}

// ─────────────────────────── 块 6：数据与备份 ───────────────────────────

fn block_data(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_title(ui, "数据与备份", "本机 user.db");
    let size = page
        .db_size
        .map(|b| format!("{:.2} MB", b as f64 / 1_048_576.0))
        .unwrap_or_else(|| "—".to_owned());
    info_row(ui, "数据库大小", &size, "自动核算");
    // 备份数（T83 / G7「备份 · 最新备份名」）：「N 份 · 名字」+ 小注「最新」；
    // 无库「—」（快照确定性）。名字带 `.db` 后缀原样显（草图口径）。
    let has_store = page.db_size.is_some();
    let bk = if has_store {
        match page.backups.first() {
            Some(b) => format!("{} 份 · {}", page.backups.len(), b.name),
            None => "0 份".to_owned(),
        }
    } else {
        "—".to_owned()
    };
    let bk_note = if has_store && !page.backups.is_empty() {
        "最新"
    } else {
        ""
    };
    info_row(ui, "备份", &bk, bk_note);
    let trash = page
        .trash_count
        .map(|n| format!("{n} 项"))
        .unwrap_or_else(|| "—".to_owned());
    info_row(ui, "回收站", &trash, "");
    ui.add_space(10.0);
    buttons_row(
        ui,
        &[
            ("backup_now", "立即备份", true),
            ("open_trash", "打开回收站", false),
        ],
        page,
    );
}

// ─────────────────────────── 备份列表（T83 / G9 / 决策 #114⑤） ───────────────────────────

/// 底部整宽备份列表（照样机 12 + 草图态样；每日 / 手动两类全显，恢复钮直报请求）。
/// 空态「还没有备份」；尾行汇总「共 N 份（每日 d + 手动 m）」。
fn backup_list(ui: &mut egui::Ui, page: &mut SettingsPage) {
    block_title(
        ui,
        "备 份 列 表",
        "每天第一次启动自动备份 · 保留 7 份 · 手动另留 7 份 · 恢复前自动做安全副本",
    );
    let full_w = ui.available_width();
    if page.backups.is_empty() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(full_w, ROW_H), Sense::hover());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "还没有备份",
            style::label_small().clone(),
            style::DIM,
        );
        return;
    }
    let btn_w = text::text_w(ui, "恢复", &btn_font()) + BTN_PAD_X * 2.0;
    for i in 0..page.backups.len() {
        let b = &page.backups[i];
        let (row, _) = ui.allocate_exact_size(Vec2::new(full_w, ROW_H), Sense::hover());
        // 栏 1：备份名（13px ink 左对齐）。
        ui.painter().text(
            Pos2::new(row.left() + 2.0, row.center().y),
            Align2::LEFT_CENTER,
            &b.name,
            style::row_font().clone(),
            style::INK,
        );
        // 栏 2：元信息（11px dim 右对齐，退让恢复钮）：每日 · 时间 · 大小 · 含图片/仅数据库。
        let meta = format!(
            "{} · {} · {} · {}",
            kind_zh(b.kind),
            backup_time_short(&b.modified),
            backup_size_short(b.size),
            if b.has_images {
                "含图片"
            } else {
                "仅数据库"
            }
        );
        ui.painter().text(
            Pos2::new(row.right() - ROW_PAD_R - btn_w - 12.0, row.center().y),
            Align2::RIGHT_CENTER,
            meta,
            style::label_xs().clone(),
            style::DIM,
        );
        // 栏 3：恢复钮（a11y 带备份名——同文按钮 ×N 没法按名点，坑 #36 同款补名）。
        let btn_rect = Rect::from_min_size(
            Pos2::new(
                row.right() - ROW_PAD_R - btn_w,
                row.center().y - HK_BTN_H * 0.5,
            ),
            Vec2::new(btn_w, HK_BTN_H),
        );
        let a11y = format!("恢复{}", b.name);
        if push_button(
            ui,
            Id::unique(("bk_restore", b.name.clone())),
            btn_rect,
            "恢复",
            false,
            &a11y,
        ) {
            page.restore_request = Some(b.name.clone());
        }
        pixel::line(
            ui.painter(),
            [
                Pos2::new(row.left(), row.bottom()),
                Pos2::new(row.right(), row.bottom()),
            ],
            Stroke::new(1.0, style::HAIR),
        );
    }
    // 汇总尾行（草图「… 共 14 份（自动 7 + 手动 7）」口径，名称随新命名 = 每日/手动）。
    let dailies = page
        .backups
        .iter()
        .filter(|b| b.kind == kz_store::BackupKind::Daily)
        .count();
    let manuals = page.backups.len() - dailies;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(full_w, ROW_H), Sense::hover());
    ui.painter().text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!(
            "共 {} 份（每日 {} + 手动 {}）",
            page.backups.len(),
            dailies,
            manuals
        ),
        style::label_xs().clone(),
        style::DIM,
    );
}

/// 类别中文（列表元信息用）。
fn kind_zh(kind: kz_store::BackupKind) -> &'static str {
    match kind {
        kz_store::BackupKind::Daily => "每日",
        kz_store::BackupKind::Manual => "手动",
    }
}

/// `2026-12-17T09:30:11Z` → `2026-12-17 09:30`（分钟精度，草图口径）。
pub(crate) fn backup_time_short(iso: &str) -> String {
    let t = iso.trim_end_matches('Z');
    match (t.get(..10), t.get(11..16)) {
        (Some(d), Some(hm)) => format!("{d} {hm}"),
        _ => t.to_owned(),
    }
}

/// 大小短显：≥1 MB 一位小数，否则 KB 整数（小库备份不出「0.0 MB」）。
fn backup_size_short(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{} KB", bytes / 1024)
    }
}

/// 备份目录 = db 同级 `backups/`（bin 装配 `user_root/backups` 同构；临时库测试
/// 不经 `user_root()`，随 db 路径走保证指向同一处）。
pub(crate) fn backups_dir_of(db_path: &std::path::Path) -> std::path::PathBuf {
    db_path
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| std::path::PathBuf::from("backups"))
}

// ─────────────────────────── 页头 / 页脚 ───────────────────────────

fn page_header(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(26.0);
        ui.label(
            egui::RichText::new("设 置")
                .font(style::overlay_title_font())
                .color(style::INK),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("全部数据保存在本机，随时备份与恢复。")
                .font(style::label_small())
                .color(style::DIM),
        );
        ui.add_space(6.0);
    });
}

fn about_footer(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let line_w = w.min(CONTENT_W);
    let line_x = w * 0.5 - line_w * 0.5;
    let (line_rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    pixel::line(
        ui.painter(),
        [
            Pos2::new(line_x, line_rect.center().y),
            Pos2::new(line_x + line_w, line_rect.center().y),
        ],
        Stroke::new(1.0, style::HAIR),
    );
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        ui.label(
            egui::RichText::new(format!(
                // 「粉丝」的粉不在字体子集 cmap（坑 #73：UI 文案先查子集），同义换「同人」。
                "卡兹大陆 Karzsland v{} · 非官方粉丝项目 · 许可与版权见项目文档",
                env!("CARGO_PKG_VERSION")
            ))
            .font(style::label_small())
            .color(style::DIM),
        );
        ui.add_space(8.0);
    });
}

// ─────────────────────────── 块骨架与行控件 ───────────────────────────

fn block_title(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(style::block_title_font())
                .color(style::INK),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(sub)
                .font(style::label_small())
                .color(style::DIM),
        );
    });
    ui.add_space(14.0);
}

/// 整行命中区（贴列宽、行高 30）。
fn row_rect(ui: &mut egui::Ui) -> (Rect, egui::Response) {
    let w = ui.available_width();
    ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::hover())
}

/// 行标签（左缘 13px ink，垂直居中）。
fn row_label(ui: &egui::Ui, rect: Rect, label: &str) {
    ui.painter().text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        style::row_font().clone(),
        style::INK,
    );
}

/// 行右侧控件区（贴右退 ROW_PAD_R 的 seg 外框）。
fn right_seg_rect(row: Rect, seg_w: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            row.right() - ROW_PAD_R - seg_w,
            row.center().y - SEG_H * 0.5,
        ),
        Vec2::new(seg_w, SEG_H),
    )
}

/// 勾选行（标签左 / 勾选框右，整行可点，M-04 悬停描边 + 勾选填充透明度过渡）。
/// 返回是否被改。
fn check_row(ui: &mut egui::Ui, salt: &str, label: &str, on: &mut bool) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::CheckBox,
            true,
            format!("{label}：{}", if *on { "已勾选" } else { "未勾选" }),
        )
    });
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let ppp = ui.ctx().pixels_per_point();
    let p = ui.painter();
    p.text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        style::row_font().clone(),
        style::INK,
    );
    let box_rect = pixel::snap_rect(
        Rect::from_center_size(
            Pos2::new(rect.right() - ROW_PAD_R - CHK * 0.5, rect.center().y),
            Vec2::splat(CHK),
        ),
        ppp,
    );
    // M-04：悬停淡灰底（描边恒黑 = 草图 `.chk i` 1px solid #000）；勾选填充与
    // ✓ 角标透明度过渡（#106：透明度照常过渡）。
    let hover = anim::toggle(
        ui.ctx(),
        Id::unique(salt).with("hover"),
        resp.hovered(),
        style::MOTION_MICRO,
    );
    let fill = anim::toggle(ui.ctx(), Id::unique(salt), *on, style::MOTION_MICRO);
    if hover > 0.0 && fill < 1.0 {
        p.rect_filled(
            box_rect,
            0.0,
            anim::fade(style::SURFACE2, hover * (1.0 - fill)),
        );
    }
    if fill > 0.0 {
        p.rect_filled(box_rect, 0.0, anim::fade(style::INK, fill));
        let c = box_rect.center();
        let tick = Stroke::new(1.5, anim::fade(style::ON_INK, fill));
        p.line_segment(
            [Pos2::new(c.x - 3.5, c.y), Pos2::new(c.x - 1.0, c.y + 2.5)],
            tick,
        );
        p.line_segment(
            [
                Pos2::new(c.x - 1.0, c.y + 2.5),
                Pos2::new(c.x + 3.5, c.y - 2.5),
            ],
            tick,
        );
    }
    pixel::stroke_rect(
        p,
        box_rect,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    changed
}

/// 数字行（标签左 / 下划线输入右，草图 `.uline.num` 口径）。返回是否被改。
/// 解析失败 = 保持旧值（num_field 同纪律）；域内钳制 `[min, max]`。
fn num_row(
    ui: &mut egui::Ui,
    salt: &'static str,
    label: &str,
    value: &mut u8,
    min: u8,
    max: u8,
) -> bool {
    let (rect, _) = row_rect(ui);
    row_label(ui, rect, label);
    let id = ui.make_persistent_id(("settings_num", salt));
    let mut buf = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.to_string());
    let inp_rect = Rect::from_min_size(
        Pos2::new(
            rect.right() - ROW_PAD_R - NUM_W,
            rect.center().y - NUM_H * 0.5,
        ),
        Vec2::new(NUM_W, NUM_H),
    );
    let edit = egui::TextEdit::singleline(&mut buf)
        .id(id)
        .desired_width(NUM_W)
        .min_size(Vec2::new(NUM_W, NUM_H))
        .font(style::row_font().clone())
        .frame(egui::Frame::NONE);
    let out = ui.put(inp_rect, edit);
    out.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::TextInput,
            true,
            format!("数值 {label} 输入"),
        )
    });
    let mut changed = false;
    if out.changed() {
        if let Some(v) = buf
            .trim()
            .parse::<u64>()
            .ok()
            .map(|v| v.clamp(u64::from(min), u64::from(max)) as u8)
            .filter(|v| *v != *value)
        {
            *value = v;
            changed = true;
        }
    }
    // 焦点内保留键入文本，焦点外回显当前值（num_field 缓冲同口径）。
    let keep = if out.has_focus() {
        buf
    } else {
        value.to_string()
    };
    ui.data_mut(|d| d.insert_temp(id, keep));
    // 下划线（1px ink，pixel:: 入口半像素口径，坑 #47）。
    pixel::line(
        ui.painter(),
        [
            Pos2::new(inp_rect.left(), inp_rect.bottom()),
            Pos2::new(inp_rect.right(), inp_rect.bottom()),
        ],
        Stroke::new(1.0, style::INK),
    );
    changed
}

/// 信息行（标签左 / 值右 + 值区下划线；草图 `.stat` 的行式版）。
fn info_row(ui: &mut egui::Ui, label: &str, value: &str, note: &str) {
    let (rect, _) = row_rect(ui);
    let p = ui.painter();
    row_label(ui, rect, label);
    let value_right = rect.right() - ROW_PAD_R;
    let value_w = text::text_w(ui, value, &style::row_font());
    p.text(
        Pos2::new(value_right, rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        style::row_font().clone(),
        style::INK,
    );
    let line_left = if note.is_empty() {
        value_right - value_w
    } else {
        let note_w = text::text_w(ui, note, &style::label_xs());
        p.text(
            Pos2::new(value_right - value_w - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            note,
            style::label_xs().clone(),
            style::DIM,
        );
        value_right - value_w - note_w - 20.0
    };
    // 值区下划线（草图 `.v` border-bottom 1px）。
    pixel::line(
        p,
        [
            Pos2::new(line_left, rect.bottom() - 4.0),
            Pos2::new(value_right, rect.bottom() - 4.0),
        ],
        Stroke::new(1.0, style::INK),
    );
}

/// 分段控件（草图 `.seg`：12px、内距 12、1px 描边、选中黑底白字）。返回被点项序号。
fn segment(
    ui: &mut egui::Ui,
    salt: &'static str,
    area: Rect,
    options: &[&str],
    selected: usize,
) -> Option<usize> {
    let ppp = ui.ctx().pixels_per_point();
    let p = ui.painter();
    let font = btn_font();
    // 量宽后从右往左落位（控件贴右对齐）。
    let mut x = area.right();
    let mut rects = Vec::with_capacity(options.len());
    for (i, opt) in options.iter().enumerate().rev() {
        let w = text::text_w(ui, opt, &font) + SEG_PAD_X * 2.0;
        let r = pixel::snap_rect(
            Rect::from_min_size(Pos2::new(x - w, area.top()), Vec2::new(w, area.height())),
            ppp,
        );
        rects.push((i, r));
        x = r.left();
    }
    let mut clicked = None;
    for (i, r) in &rects {
        let resp = ui.interact(*r, Id::unique(salt).with(*i), Sense::click());
        let on = *i == selected;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::accesskit::Role::Button,
                true,
                on,
                format!("{}{}", options[*i], if on { "（当前）" } else { "" }),
            )
        });
        if on {
            p.rect_filled(*r, 0.0, style::INK);
        } else if resp.hovered() {
            p.rect_filled(*r, 0.0, style::SURFACE2);
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            options[*i],
            font.clone(),
            if on { style::ON_INK } else { style::INK },
        );
        if resp.clicked() {
            clicked = Some(*i);
        }
    }
    // 外框 + 项间分隔线（1px ink；相邻选中项的界线自然隐入黑底）。
    pixel::stroke_rect(
        p,
        area,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    for (_, r) in &rects {
        if r.left() > area.left() + 0.5 {
            pixel::line(
                p,
                [
                    Pos2::new(r.left(), area.top()),
                    Pos2::new(r.left(), area.bottom()),
                ],
                Stroke::new(1.0, style::INK),
            );
        }
    }
    clicked
}

/// 分段总宽（贴右定位用；逐项精确量宽，坑 #30 数值层口径）。
fn seg_width(ui: &egui::Ui, options: &[&str]) -> f32 {
    let font = btn_font();
    options
        .iter()
        .map(|s| text::text_w(ui, s, &font) + SEG_PAD_X * 2.0)
        .sum()
}

/// 描边按钮（草图 `.btn`：1px 边框 / dark 黑底白字；M-04 悬停底色过渡）。返回是否被点。
/// `a11y` = 无障碍名（默认与面文同文；快捷键行「修改」钮带操作名区分——同文按钮 ×7
/// 没法按名点）。
fn push_button(ui: &mut egui::Ui, id: Id, rect: Rect, label: &str, dark: bool, a11y: &str) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, a11y.to_owned())
    });
    let hover = anim::toggle(
        ui.ctx(),
        id.with("hover"),
        resp.hovered(),
        style::MOTION_MICRO,
    );
    let p = ui.painter();
    if dark {
        // 黑底钮：悬停向 INK2 微提亮（底色过渡，不位移不缩放）。
        p.rect_filled(rect, 0.0, blend(style::INK, style::INK2, hover));
    } else {
        // 描边钮：悬停淡灰底。
        p.rect_filled(rect, 0.0, blend(style::BG, style::SURFACE2, hover));
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        btn_font(),
        if dark { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}

/// 导入导出边框卡（草图 `.io`：1px ink 边框 + 内距，内容流式）。
fn io_card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) {
    let outer_left = ui.cursor().left();
    let outer_w = ui.available_width();
    let start = ui.cursor().top();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        Pos2::new(outer_left + CARD_PAD_X, start + CARD_PAD_Y),
        Vec2::new(outer_w - CARD_PAD_X * 2.0, f32::INFINITY),
    )));
    add(&mut inner);
    let bottom = inner.min_rect().bottom() + CARD_PAD_Y;
    let outer = Rect::from_min_max(
        Pos2::new(outer_left, start),
        Pos2::new(outer_left + outer_w, bottom),
    );
    ui.add_space(outer.height());
    pixel::stroke_rect(
        ui.painter(),
        outer,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
}

/// 卡片题行（主题 13px Medium + 小注 11px dim）。
fn io_head(ui: &mut egui::Ui, title: &str, small: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(style::row_font_strong())
                .color(style::INK),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(small)
                .font(style::label_small())
                .color(style::DIM),
        );
    });
    ui.add_space(6.0);
}

fn io_desc(ui: &mut egui::Ui, desc: &str) {
    ui.label(
        egui::RichText::new(desc)
            .font(style::label_small())
            .color(style::DIM),
    );
}

/// 两色线性混合（M-04 悬停过渡；decks.rs 同款 sRGB 近似）。
fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
