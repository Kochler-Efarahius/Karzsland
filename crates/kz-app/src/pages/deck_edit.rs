//! 卡组编辑器（T35 骨架 → T36 可用）：左筛选栏 = 卡牌库同款（复用 [`CardsPage`]），
//! 中候选区 = 同款网格/列表 + 加卡角标/置灰，右 = 卡组清单（−/＋、违规置灰、M-13）。
//!
//! 决策 #80–#84：入口 = 新建浮层 / 卡组库双击 / 「继续编辑」卡；左右栏同宽 253；
//! 中栏 2–7 列自适应；候选宇宙官方＝主/盟且可构筑（中立剔除），DIY＝任意国家；
//! 主/盟切换 = 转 DIY 开关（确认后只改 mode，表头保持原值）。
//! 数据流（T36）：工作副本 `draft` + 每次加/减立即请求落库（App 写库后回填缓存）；
//! 撤销/自动保存状态行随 T38，拖拽随 T37（T34 结论：帧首 Context 投放判定）。

use std::collections::{BTreeMap, HashMap};

use egui::{Align2, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::{
    card_kind_rank, cost_curve, nation_label, Card, Deck, DiyCard, OfficialData, Rarity,
};
use kz_media::CardMedia;

use crate::pages::cards::{elided, scroll_region, side_layout, CardsPage, DeckAddCtx};
use crate::pages::Page;
use crate::style;
use crate::widgets::card_tile::DragCard;
use crate::widgets::nation_grid::NationRow;
use crate::widgets::pixel;

/// 清单行高（样机 `.kz-line` 34px）。
const ROW_H: f32 = 34.0;
/// 清单行纯卡图缩略边长（方图；缓存 40×40 覆盖 1.25 缩放）。
const THUMB: f32 = 28.0;
/// 行内统一留白（缩略图↔费用块、费用块↔卡名、卡名↔数量区）。
const GAP: f32 = 5.0;
/// 费用槽宽：容「10K」，数字 + K 在槽内居中（两侧留白相等）。
const COST_SLOT: f32 = 22.0;
/// 清单行内左右留白 / 面板上下留白（样机 `.ew-r` 24；253 宽下收到 12 给卡名让位）。
const PAD: f32 = 12.0;

/// 清单行操作（右栏 → 工作副本，画完再改，避免借用冲突）。
enum RowAction {
    Add(String),
    Remove(String),
    SaveExit,
}

/// 自动保存防抖（产品 52：改动后 800ms 内无新操作才写库）。
const AUTOSAVE_DELAY: f64 = 0.8;
/// 撤销 / 重做栈上限（卡表快照；内存原则 #67）。
const HISTORY_MAX: usize = 50;
/// 费用曲线浮层高度（右栏内浮层：只盖清单视口，页脚「保存并退出」仍可见）。
const CURVE_H: f32 = 160.0;

/// 清单排序（产品 55 / 旧库 `ovSort` 四项）：只影响显示——卡组码与库不动。
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ListSort {
    #[default]
    CostAsc,
    CostDesc,
    Type,
    Rarity,
}

impl ListSort {
    fn label(self) -> &'static str {
        match self {
            Self::CostAsc => "费用升序",
            Self::CostDesc => "费用降序",
            Self::Type => "类型",
            Self::Rarity => "稀有度",
        }
    }

    /// 点标题下小字循环：费用升序 → 费用降序 → 类型 → 稀有度。
    fn next(self) -> Self {
        match self {
            Self::CostAsc => Self::CostDesc,
            Self::CostDesc => Self::Type,
            Self::Type => Self::Rarity,
            Self::Rarity => Self::CostAsc,
        }
    }
}

/// 费用曲线浮层状态：打开标记 + 淡入起点（关闭立即）。
#[derive(Default)]
struct CurvePopup {
    open: bool,
    at: f64,
}

/// 稀有度序（旧库 `overviewList` rarity 分支：铁 0 / 铜 1 / 银 2 / 金 3）。
fn rarity_rank(rarity: Rarity) -> u8 {
    match rarity {
        Rarity::Iron => 0,
        Rarity::Bronze => 1,
        Rarity::Silver => 2,
        Rarity::Gold => 3,
    }
}

#[derive(Default)]
pub struct DeckEditPage {
    deck_id: Option<String>,
    /// 工作副本（T36）：加/减/转 DIY 都改它，防抖后落库；退出时未落库则 App flush。
    draft: Option<Deck>,
    /// 编辑器私有的卡牌库浏览区（左筛选栏 + 中候选区；状态与主卡牌库隔离）。
    browser: CardsPage,
    /// 右清单自绘滚动偏移。
    list_scroll: f32,
    /// 浏览区已按 (卡组 id, mode) 重建；模式切换后刷新候选锁。
    loaded_key: Option<(String, String)>,
    /// 卡组不存在：App 收走并回卡组库（TOAST 由 App 给）。
    pub requested_back: bool,
    /// 候选区里的跨页请求（DIY 空态「去 DIY 编辑器」）。
    pub requested_page: Option<Page>,
    /// 800ms 防抖到点时间（None = 没有待存改动）。
    save_due: Option<f64>,
    /// 有未落库改动（自动保存失败 / 离页 flush 用）。
    dirty: bool,
    /// 卡组名称输入缓冲（表头 TextEdit；回车 / 失焦提交）。
    name_buf: String,
    /// 撤销 / 重做栈（卡表快照；名称与 mode 不参与）。
    undo: Vec<BTreeMap<String, u8>>,
    redo: Vec<BTreeMap<String, u8>>,
    /// 清单新行淡入起点（M-13；数量变化不动画）。
    row_appear: HashMap<String, f64>,
    /// 点表头主/盟 → 请求 App 弹「转为 DIY」确认。
    pub request_diy_confirm: bool,
    /// 点「保存并退出」→ App flush 成功后回卡组库（失败留在编辑器）。
    pub requested_save_exit: bool,
    /// 候选置灰模式（正常 / 限制）；默认限制（置灰）。
    limit_mode: bool,
    /// 上一帧清单视口（T37 投放判定；帧首用）。
    list_rect: Option<Rect>,
    /// 落点线淡入起点（M-14）。
    drop_line_at: Option<f64>,
    /// 清单排序（视图态，只影响显示）。
    sort: ListSort,
    /// 费用曲线浮层（右栏内）。
    curve: CurvePopup,
}

impl DeckEditPage {
    /// 打开某套卡组（入口：新建浮层 / 卡组库双击 / 继续编辑卡）。
    pub fn open(&mut self, id: &str) {
        self.deck_id = Some(id.to_owned());
        self.draft = None;
        self.loaded_key = None;
        self.list_scroll = 0.0;
        self.row_appear.clear();
        self.save_due = None;
        self.dirty = false;
        self.name_buf.clear();
        self.undo.clear();
        self.redo.clear();
        self.requested_save_exit = false;
        self.limit_mode = true;
        self.list_rect = None;
        self.drop_line_at = None;
        self.sort = ListSort::default();
        self.curve = CurvePopup::default();
    }

    pub fn deck_id(&self) -> Option<&str> {
        self.deck_id.as_deref()
    }

    /// 顶栏收起态计数（编辑器 = 清单 n / 40，用工作副本实时值）。
    pub fn total_hint(&self) -> usize {
        self.draft
            .as_ref()
            .map_or(0, |d| d.total_count() as usize + 1)
    }

    /// App 每帧取：800ms 防抖到点才给工作副本（失败不清 dirty，离页 / 关窗再 flush）。
    pub fn take_save_request(&mut self, now: f64) -> Option<Deck> {
        if self.dirty && self.save_due.is_some_and(|due| now >= due) {
            self.save_due = None;
            return self.draft.clone();
        }
        None
    }

    /// 落库成功。
    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.save_due = None;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 离页 / 关窗 flush：未提交的名称先落进工作副本，再返回需保存的副本。
    pub fn draft_for_exit(&mut self) -> Option<Deck> {
        let d = self.draft.as_mut()?;
        let name = self.name_buf.trim();
        if !name.is_empty() && name != d.name {
            d.name = name.to_owned();
            self.dirty = true;
        }
        self.dirty.then(|| d.clone())
    }

    /// 用户确认「转为 DIY」后调用：只改 mode（#82；不进撤销栈——不允许切回官方）。
    pub fn convert_to_diy(&mut self, now: f64) {
        if let Some(d) = self.draft.as_mut() {
            d.mode = kz_core::MODE_DIY.into();
            self.loaded_key = None;
            self.touch_change(now);
        }
    }

    /// 改动后重置 800ms 防抖（产品 52）。
    fn touch_change(&mut self, now: f64) {
        self.dirty = true;
        self.save_due = Some(now + AUTOSAVE_DELAY);
    }

    /// 立即落库（名称提交 / 保存并退出）。
    fn save_now(&mut self, now: f64) {
        self.dirty = true;
        self.save_due = Some(now);
    }

    /// 改动前压一条卡表快照；新操作清空 redo。
    fn push_history(&mut self) {
        let Some(d) = self.draft.as_ref() else {
            return;
        };
        if self.undo.len() >= HISTORY_MAX {
            self.undo.remove(0);
        }
        self.undo.push(d.cards.clone());
        self.redo.clear();
    }

    fn undo(&mut self, now: f64) {
        let Some(prev) = self.undo.pop() else {
            return;
        };
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        let old = std::mem::replace(&mut d.cards, prev);
        self.after_history(&old, now);
        if self.redo.len() >= HISTORY_MAX {
            self.redo.remove(0);
        }
        self.redo.push(old);
    }

    fn redo(&mut self, now: f64) {
        let Some(next) = self.redo.pop() else {
            return;
        };
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        let old = std::mem::replace(&mut d.cards, next);
        self.after_history(&old, now);
        if self.undo.len() >= HISTORY_MAX {
            self.undo.remove(0);
        }
        self.undo.push(old);
    }

    /// 撤销 / 重做后的行淡入（M-13：重新出现的行淡入；数量变化不动画）+ 防抖。
    fn after_history(&mut self, old: &BTreeMap<String, u8>, now: f64) {
        let Some(d) = self.draft.as_ref() else {
            return;
        };
        let emerging: Vec<String> = d
            .cards
            .keys()
            .filter(|c| old.get(*c).copied().unwrap_or(0) == 0)
            .cloned()
            .collect();
        let alive: Vec<String> = d.cards.keys().cloned().collect();
        for code in emerging {
            self.row_appear.insert(code, now);
        }
        self.row_appear.retain(|code, _| alive.contains(code));
        self.touch_change(now);
    }

    /// 表头名称提交（回车 / 失焦）：空名回退，改名立即落库。
    fn commit_name(&mut self, now: f64) {
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        let name = self.name_buf.trim().to_owned();
        if name.is_empty() {
            self.name_buf = d.name.clone();
            return;
        }
        if name != d.name {
            d.name = name;
            self.save_now(now);
        }
    }

    /// Ctrl+Z / Ctrl+Y（不进可改键位表，决策 #45；文本输入聚焦时不抢）。
    fn handle_undo_redo(&mut self, ctx: &egui::Context, now: f64) {
        if ctx.egui_wants_keyboard_input() || egui::DragAndDrop::payload::<DragCard>(ctx).is_some()
        {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
            self.undo(now);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)) {
            self.redo(now);
        }
    }

    /// 取证钩子（T35 快照）：左栏滚到底，看到国家组等下方组。
    pub fn debug_pin_sidebar_bottom(&mut self) {
        self.browser.debug_pin_sidebar_bottom();
    }

    /// 取证钩子（T35 快照）：左栏滚到指定偏移（看国家组）。
    pub fn debug_set_sidebar_scroll(&mut self, y: f32) {
        self.browser.debug_set_sidebar_scroll(y);
    }

    /// 取证钩子（T36 快照）：候选区视图切网格/列表（两种形态都要能加卡）。
    pub fn debug_set_view(&mut self, view: crate::pages::cards::CardView) {
        self.browser.set_view(view);
    }

    /// 取证钩子（T36 测试）：候选区搜索词（把特定卡置顶，验证置灰原因）。
    pub fn debug_search(&mut self, query: &str) {
        self.browser.filter.search = query.to_owned();
    }

    /// 取证钩子（T37 测试）：清单滚动偏移。
    pub fn debug_list_scroll(&self) -> f32 {
        self.list_scroll
    }

    /// 取证钩子（T37 测试）：落点线淡入起点（Some = 线在画）。
    pub fn debug_drop_line_start(&self) -> Option<f64> {
        self.drop_line_at
    }

    /// 取证钩子（T39 测试）：当前排序文案。
    pub fn debug_sort_label(&self) -> &'static str {
        self.sort.label()
    }

    /// 取证钩子（T39 测试）：费用曲线浮层是否打开。
    pub fn debug_curve_open(&self) -> bool {
        self.curve.open
    }

    /// 取证钩子（T39 测试）：清单行顺序（卡码 + 张数，按当前排序）。
    pub fn debug_rows(&self, data: &OfficialData) -> Vec<(String, u8)> {
        self.draft.as_ref().map_or_else(Vec::new, |d| {
            sorted_rows(d, data, self.sort)
                .into_iter()
                .map(|(code, n, _)| (code.to_owned(), n))
                .collect()
        })
    }

    fn add_card(&mut self, code: &str, now: f64) {
        if self.draft.as_ref().is_none() {
            return;
        }
        self.push_history();
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        let new_row = d.card_count(code) == 0;
        d.add_card(code, 1);
        if new_row {
            self.row_appear.insert(code.to_owned(), now);
        }
        self.touch_change(now);
    }

    fn remove_card(&mut self, code: &str, now: f64) {
        if self.draft.as_ref().is_none() {
            return;
        }
        if self.draft.as_ref().is_some_and(|d| d.card_count(code) == 0) {
            return;
        }
        self.push_history();
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        d.remove_card(code, 1);
        if d.card_count(code) == 0 {
            self.row_appear.remove(code);
        }
        self.touch_change(now);
    }

    /// 拖拽（T37 / T34 结论）：边缘自动滚动；松手帧按「指针是否在上一帧清单视口内」
    /// 判定——内 + 候选 = 加入一张，外 + 清单行 = 移除一张。payload 清理由这里统一做。
    fn handle_drag(&mut self, ctx: &egui::Context, now: f64) {
        let payload = egui::DragAndDrop::payload::<DragCard>(ctx);
        if let Some(p) = &payload {
            if !p.from_list {
                self.auto_scroll_list(ctx);
            }
        }
        if !ctx.input(|i| i.pointer.any_released()) {
            return;
        }
        let Some(item) = payload else {
            return;
        };
        // 曲线浮层占住清单视口：浮层打开时不接收投放（也把它们挡在清单行「−/＋」外）。
        if self.curve.open {
            egui::DragAndDrop::clear_payload(ctx);
            return;
        }
        let ptr = ctx.pointer_interact_pos();
        let inside = ptr.is_some_and(|pos| self.list_rect.is_some_and(|r| r.contains(pos)));
        if inside && !item.from_list {
            self.add_card(&item.card_id, now);
        } else if !inside && item.from_list {
            self.remove_card(&item.card_id, now);
        }
        egui::DragAndDrop::clear_payload(ctx);
    }

    /// 候选拖到清单上下缘 24px 内 → 每帧 ±8px（60fps ≈ 480px/s），钳到内容高。
    fn auto_scroll_list(&mut self, ctx: &egui::Context) {
        let (Some(rect), Some(ptr)) = (self.list_rect, ctx.pointer_interact_pos()) else {
            return;
        };
        if ptr.x < rect.left() || ptr.x > rect.right() {
            return;
        }
        let rows = self.draft.as_ref().map_or(0, |d| d.cards.len()).max(1);
        let max_off = (rows as f32 * ROW_H - rect.height()).max(0.0);
        let edge = 24.0;
        let mut moved = false;
        if ptr.y > rect.bottom() - edge && ptr.y <= rect.bottom() + edge {
            self.list_scroll = (self.list_scroll + 8.0).min(max_off);
            moved = true;
        } else if ptr.y < rect.top() + edge && ptr.y >= rect.top() - edge {
            self.list_scroll = (self.list_scroll - 8.0).max(0.0);
            moved = true;
        }
        if moved {
            ctx.request_repaint();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
        diy: &[DiyCard],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
        let Some(source) = self
            .deck_id
            .as_deref()
            .and_then(|id| decks.iter().find(|d| d.id == id))
        else {
            self.requested_back = true;
            return;
        };
        if self.draft.is_none() {
            self.name_buf = source.name.clone();
            self.draft = Some(source.clone());
        }
        // 库被删（极端）：工作副本还在也回库。
        let Some(draft) = self.draft.clone() else {
            self.requested_back = true;
            return;
        };

        // 候选锁随 mode 变（#82 转 DIY 后放开国家）。
        let key = (draft.id.clone(), draft.mode.clone());
        if self.loaded_key.as_ref() != Some(&key) {
            self.browser = browser_for(data, &draft);
            self.loaded_key = Some(key);
        }

        // 右栏先切走，剩余区域交给浏览区（它再切左栏 + 中栏）。两栏宽由 [`side_layout`]
        // 一次算好传给浏览区（左右等宽）；窄到下限时右栏收起（需求方 2026-12-14）。
        let ctx = ui.ctx().clone();
        let now = ctx.time();
        self.handle_drag(&ctx, now);
        self.handle_undo_redo(&ctx, now);
        let (side_w, show_list) = side_layout(ui.available_width());
        let mut list_scroll = self.list_scroll;
        let mut list_rect_now = None;
        let action = if show_list {
            let (action, list_rect) = egui::Panel::right("kz_deck_list")
                .size_range(side_w..=side_w)
                .resizable(false)
                .show(ui, |ui| {
                    right_panel(
                        ui,
                        &draft,
                        data,
                        media,
                        &mut list_scroll,
                        &self.row_appear,
                        &mut self.drop_line_at,
                        &mut self.sort,
                        &mut self.curve,
                        now,
                    )
                })
                .inner;
            list_rect_now = Some(list_rect);
            action
        } else {
            self.curve.open = false; // 右栏都没了，浮层一并收
            None
        };
        self.list_scroll = list_scroll;
        self.list_rect = list_rect_now;

        // 左栏表头（名称输入 + 一行主/盟；点 = 转 DIY）+ 卡牌库同款筛选/候选。
        let mut name_buf = std::mem::take(&mut self.name_buf);
        let mut want_diy = false;
        let mut commit_name = false;
        self.browser.deck_add = Some(DeckAddCtx {
            deck: draft.clone(),
            add: None,
            drag: true,
        });
        self.browser.show_limit_toggle = true;
        self.browser.limit_mode = self.limit_mode;
        self.browser.side_w = Some(side_w);
        let browser = &mut self.browser;
        browser.show_with_header(ui, data, diy, icon_dir, media, |ui| {
            let out = header(ui, &draft, &mut name_buf);
            want_diy = out.want_diy;
            commit_name = out.commit_name;
        });
        self.name_buf = name_buf;
        self.limit_mode = self.browser.limit_mode;
        let requested_add = self
            .browser
            .deck_add
            .as_mut()
            .and_then(|ctx| ctx.add.take());
        self.browser.deck_add = None;
        if want_diy {
            self.request_diy_confirm = true;
        }
        if commit_name {
            self.commit_name(now);
        }

        match action {
            Some(RowAction::Add(code)) => self.add_card(&code, now),
            Some(RowAction::Remove(code)) => self.remove_card(&code, now),
            Some(RowAction::SaveExit) => self.requested_save_exit = true,
            None => {}
        }
        if let Some(code) = requested_add {
            self.add_card(&code, now);
        }
        if let Some(page) = self.browser.requested_page.take() {
            self.requested_page = Some(page);
        }
        // 自动保存保活：到点前必须有一帧（静止零重绘语义下不靠输入事件碰运气）。
        if let (true, Some(due)) = (self.dirty, self.save_due) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((due - now).max(0.0)));
        }
    }
}

/// 编辑器候选浏览区配置：全量筛选组 + 官方国家锁 + 7 列上限 + 加卡角标。
/// 官方卡组（需求方 2026-12-13 选 B）：候选只出主/盟且可构筑（中立也不进候选），
/// 国家组只留主/盟两个按键；DIY 卡组（#82）：候选完全放开国家，国家组回到卡牌库全量。
fn browser_for(data: &OfficialData, deck: &Deck) -> CardsPage {
    let mut browser = CardsPage::new(data);
    browser.hide_detail = true;
    browser.hide_rows_control = true;
    browser.grid_cols_max = Some(7);
    browser.buildable_only = true;
    browser.show_limit_toggle = true;
    browser.limit_mode = true;
    if deck.mode == kz_core::MODE_OFFICIAL {
        let mut base = vec![deck.main_nation, deck.ally_nation];
        base.dedup();
        browser.base_nations = Some(base);
        let mut buttons = vec![deck.main_nation, deck.ally_nation];
        buttons.dedup();
        browser.nation_rows = Some(vec![NationRow {
            nations: buttons,
            wide: false,
            locked: false,
        }]);
    }
    browser
}

/// 表头输出：转 DIY 请求 / 名称提交（回车或失焦）。
struct HeaderOut {
    want_diy: bool,
    commit_name: bool,
}

/// 左栏表头（E1/E2）：卡组名称下划线输入 + 一行「主国 X + 盟国 Y」+（DIY 时）DIY 标。
/// 名称回车 / 失焦 → 调用方提交（T38：改名立即落库；空名回退）。
fn header(ui: &mut egui::Ui, deck: &Deck, name: &mut String) -> HeaderOut {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("卡组名称")
            .font(style::label_small())
            .color(style::DIM),
    );
    let name_resp = ui.add(
        egui::TextEdit::singleline(name)
            .font(style::label())
            .text_color(style::INK)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(f32::INFINITY),
    );
    name_resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "卡组名称")
    });
    pixel::line(
        &ui.painter_at(name_resp.rect),
        [
            Pos2::new(name_resp.rect.left(), name_resp.rect.bottom()),
            Pos2::new(name_resp.rect.right(), name_resp.rect.bottom()),
        ],
        Stroke::new(1.0, style::INK),
    );
    ui.add_space(4.0);
    let row = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                egui::RichText::new("主国")
                    .font(style::side_font())
                    .color(style::MUTED),
            );
            ui.label(
                egui::RichText::new(nation_label(deck.main_nation))
                    .font(style::side_font_strong())
                    .color(style::INK),
            );
            ui.label(
                egui::RichText::new("+")
                    .font(style::side_font())
                    .color(style::MUTED),
            );
            ui.label(
                egui::RichText::new("盟国")
                    .font(style::side_font())
                    .color(style::MUTED),
            );
            ui.label(
                egui::RichText::new(nation_label(deck.ally_nation))
                    .font(style::side_font_strong())
                    .color(style::INK),
            );
            if deck.mode == kz_core::MODE_DIY {
                ui.label(
                    egui::RichText::new("DIY")
                        .font(style::label_xs())
                        .color(style::MUTED),
                );
            }
        })
        .response;
    let mut clicked = false;
    if deck.mode == kz_core::MODE_OFFICIAL {
        // 行级热区（注册在子标签之后 = 最上层，kittest / 读屏都按它定位）。
        let hit = ui.interact(
            row.rect,
            egui::Id::unique("kz_deck_owner_row"),
            Sense::click(),
        );
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "转为 DIY 卡组")
        });
        clicked = hit.clicked();
        hit.on_hover_text("转为 DIY 后可加入任意国家的卡");
    }
    ui.add_space(2.0);
    let (rule, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter_at(rule).rect_filled(rule, 0.0, style::HAIR);
    HeaderOut {
        want_diy: clicked,
        commit_name: name_resp.lost_focus(),
    }
}

/// 右栏（E6–E10）：左费用曲线 / 右卡组清单 n/40；按费用排序的清单行；
/// 保存并退出（T38 接线）+ 主/盟/合计计数。T36：−/＋ 可点，违规行置灰可移除。
#[allow(clippy::too_many_arguments)]
fn right_panel(
    ui: &mut egui::Ui,
    deck: &Deck,
    data: &OfficialData,
    media: &mut CardMedia,
    scroll: &mut f32,
    row_appear: &HashMap<String, f64>,
    drop_line_at: &mut Option<f64>,
    sort: &mut ListSort,
    curve: &mut CurvePopup,
    now: f64,
) -> (Option<RowAction>, Rect) {
    let area = ui.available_rect_before_wrap();
    let total = deck.total_count() as usize + 1; // 总部占位（决策 #30）
    let left = area.left() + PAD;
    let right = area.right() - PAD;

    // 标题行（T35 返工：费用曲线挪左，卡组清单 n/40 挪右）+ 标题下排序循环小字（T39）。
    let head_y = area.top() + 20.0;
    let sort_y = area.top() + 38.0;
    let p = ui.painter_at(Rect::from_min_max(
        Pos2::new(left, area.top() + 8.0),
        Pos2::new(right, area.top() + 48.0),
    ));
    // 「费用曲线」= 可点链接（T39：右栏内浮层开关）。
    p.text(
        Pos2::new(left, head_y),
        Align2::LEFT_CENTER,
        "费用曲线",
        style::label(),
        style::DIM,
    );
    let curve_w = p
        .layout_no_wrap("费用曲线".to_owned(), style::label(), style::DIM)
        .size()
        .x;
    let curve_rect = Rect::from_min_size(Pos2::new(left, head_y - 11.0), Vec2::new(curve_w, 22.0));
    let curve_resp = ui.interact(
        curve_rect,
        egui::Id::unique("kz_curve_link"),
        Sense::click(),
    );
    curve_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "费用曲线"));
    if curve_resp.clicked() {
        curve.open = !curve.open;
        curve.at = now;
    }
    if curve_resp.hovered() {
        pixel::line(
            &p,
            [
                Pos2::new(curve_rect.left(), curve_rect.bottom() - 3.0),
                Pos2::new(curve_rect.right(), curve_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, style::DIM),
        );
    }
    let count = format!("{total} / 40");
    let count_w = p
        .layout_no_wrap(count.clone(), style::label(), style::DIM)
        .size()
        .x;
    // 清单行张数对齐到这个「n」列（需求方 2026-12-14：与标题的 n 同一列）。
    let num_w = p
        .layout_no_wrap(total.to_string(), style::label(), style::DIM)
        .size()
        .x;
    let qty_center = right - count_w + num_w * 0.5;
    p.text(
        Pos2::new(right, head_y),
        Align2::RIGHT_CENTER,
        count,
        style::label(),
        style::DIM,
    );
    // 窄栏（两栏按比例收窄时）放不下「卡组清单」四个字就只留 n / 40，避免与「费用曲线」相撞。
    let list_x = right - count_w - 10.0;
    let list_label_w = p
        .layout_no_wrap("卡组清单".to_owned(), style::label_strong(), style::INK)
        .size()
        .x;
    if list_x - list_label_w > left + curve_w + 12.0 {
        p.text(
            Pos2::new(list_x, head_y),
            Align2::RIGHT_CENTER,
            "卡组清单",
            style::label_strong(),
            style::INK,
        );
    }
    // 排序：标题下循环小字（需求方 2026-12-14 拍板「标题下循环小字」）。
    let sort_text = format!("排序 {}", sort.label());
    p.text(
        Pos2::new(left, sort_y),
        Align2::LEFT_CENTER,
        &sort_text,
        style::label_small(),
        style::DIM,
    );
    let sort_w = p
        .layout_no_wrap(sort_text, style::label_small(), style::DIM)
        .size()
        .x;
    let sort_rect = Rect::from_min_size(Pos2::new(left, sort_y - 8.0), Vec2::new(sort_w, 16.0));
    let sort_resp = ui.interact(sort_rect, egui::Id::unique("kz_sort_cycle"), Sense::click());
    sort_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "清单排序"));
    if sort_resp.clicked() {
        *sort = sort.next();
    }
    if sort_resp.hovered() {
        pixel::line(
            &p,
            [
                Pos2::new(sort_rect.left(), sort_rect.bottom() - 1.0),
                Pos2::new(sort_rect.right(), sort_rect.bottom() - 1.0),
            ],
            Stroke::new(1.0, style::DIM),
        );
    }

    // 清单视口（页脚固定）：自绘滚动区，Panel 内 ScrollArea 滚轮失效（坑 #29）。
    let footer_y = area.bottom() - 76.0;
    let list_rect = Rect::from_min_max(
        Pos2::new(left, area.top() + 52.0),
        Pos2::new(right, footer_y - 10.0),
    );
    let rows = sorted_rows(deck, data, *sort);
    let violations = row_violations(deck, data);
    let mut action = None;
    if rows.is_empty() {
        ui.painter_at(list_rect).text(
            list_rect.center(),
            Align2::CENTER_CENTER,
            "空卡组：从左侧搜索加卡，或把候选卡拖进来",
            style::label(),
            style::DIM,
        );
    } else {
        let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
        scroll_region(
            &mut list_ui,
            egui::Id::unique("kz_deck_rows"),
            scroll,
            false,
            true,
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (id, count, card) in &rows {
                    // M-13：新行淡入（数量变化不动画）。
                    let alpha = row_alpha(row_appear.get(*id).copied(), now);
                    if alpha < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    ui.scope(|ui| {
                        ui.set_opacity(alpha);
                        if let Some(a) = draw_row(
                            ui,
                            id,
                            *count,
                            *card,
                            deck,
                            data,
                            media,
                            qty_center,
                            violations.get(*id).map(String::as_str),
                        ) {
                            action = Some(a);
                        }
                    });
                }
            },
        );
    }

    // 拖拽落点线（M-14：淡入；清单按费用排序，线只是「会加到这套卡组」的落点提示）。
    let dragging_card =
        egui::DragAndDrop::payload::<DragCard>(ui.ctx()).is_some_and(|p| !p.from_list);
    if dragging_card {
        if let Some(ptr) = ui.ctx().pointer_interact_pos() {
            if list_rect.contains(ptr) {
                let idx = ((ptr.y - list_rect.top() + *scroll) / ROW_H)
                    .round()
                    .clamp(0.0, rows.len() as f32) as usize;
                let y = list_rect.top() + idx as f32 * ROW_H - *scroll;
                let start = *drop_line_at.get_or_insert(now);
                let alpha = drop_line_alpha(Some(start), now);
                if alpha < 1.0 {
                    ui.ctx().request_repaint();
                }
                ui.painter_at(list_rect).line_segment(
                    [Pos2::new(left, y), Pos2::new(right, y)],
                    Stroke::new(
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, (alpha * 255.0) as u8),
                    ),
                );
            } else {
                *drop_line_at = None;
            }
        }
    } else {
        *drop_line_at = None;
    }

    // 页脚：黑底「保存并退出」+ 主国/盟国计数（Y 由底部反推，不随行数走）。
    // 描边/文字用整个页脚矩形做裁剪域——原 painter_at(btn+20) 把计数文字下缘切残。
    let btn = Rect::from_min_max(Pos2::new(left, footer_y), Pos2::new(right, footer_y + 28.0));
    let foot = Rect::from_min_max(Pos2::new(left, footer_y), Pos2::new(right, area.bottom()));
    let p = ui.painter_at(foot);
    p.rect_filled(btn, 0.0, style::INK);
    p.text(
        btn.center(),
        Align2::CENTER_CENTER,
        "保存并退出",
        style::label_strong(),
        style::ON_INK,
    );
    // 「保存并退出」= 立即落库；成功才回卡组库（失败留在编辑器，T38）。
    let save = ui.interact(btn, egui::Id::unique("kz_save_exit"), Sense::click());
    save.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "保存并退出")
    });
    if save.clicked() {
        action = Some(RowAction::SaveExit);
    }
    let (main_n, ally_n) = kz_core::deck::side_counts(deck, data);
    // 总数上限写明（旧库口径：39 张卡 + 总部占位 1；HQ 不在卡表）。
    p.text(
        Pos2::new(btn.center().x, btn.bottom() + 18.0),
        Align2::CENTER_CENTER,
        format!(
            "{main_n} + {ally_n} = {} / {}",
            main_n + ally_n,
            deck.main_cap.unwrap_or(39)
        ),
        style::label(),
        style::DIM,
    );

    // 费用曲线浮层（T39）：只盖清单视口；点右侧边栏任意内容 / × / Esc 关
    //（点左栏或中间候选区不关——需求方 2026-12-14）。
    let popup_rect = Rect::from_min_max(
        list_rect.min,
        Pos2::new(
            list_rect.right(),
            (list_rect.top() + CURVE_H).min(list_rect.bottom()),
        ),
    );
    if curve.open {
        let escaped = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        // 只认「右栏内、浮层外」的点击；左栏 / 中间区的点击不影响浮层。
        let outside = ui.ctx().input(|i| i.pointer.any_pressed())
            && ui.ctx().pointer_interact_pos().is_some_and(|pos| {
                area.contains(pos) && !popup_rect.contains(pos) && !curve_rect.contains(pos)
            });
        if escaped || outside {
            curve.open = false;
        }
    }
    if curve.open {
        curve_popup(ui, deck, data, popup_rect, curve, now);
    }
    (action, list_rect)
}

/// 费用曲线浮层（右栏内浮层，需求方 2026-12-14 拍板；按旧版复刻但不带 Y 轴刻度）：
/// 卡组名 + 0–6 / 7+ 柱状 + 柱顶数值 + x 轴「费用」+ 单位 / 指令 / 反制统计 + ×。
/// 开 120ms 淡入、关立即；盖住清单行并吃掉点击（行内 −/＋ 在下一层）。
fn curve_popup(
    ui: &mut egui::Ui,
    deck: &Deck,
    data: &OfficialData,
    rect: Rect,
    curve: &mut CurvePopup,
    now: f64,
) {
    let alpha =
        (((now - curve.at) / f64::from(style::MOTION_MICRO.open_dur)) as f32).clamp(0.0, 1.0);
    if alpha < 1.0 {
        ui.ctx().request_repaint();
    }
    let a = |c: egui::Color32| c.gamma_multiply(alpha);
    let rect = pixel::snap_rect(rect, ui.ctx().pixels_per_point());
    ui.interact(
        rect,
        egui::Id::unique("kz_curve_block"),
        Sense::click_and_drag(),
    );
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, a(style::BG));
    pixel::stroke_rect(
        &p,
        rect,
        Stroke::new(1.0, a(style::INK)),
        egui::StrokeKind::Inside,
    );

    let left = rect.left() + 12.0;
    let right = rect.right() - 12.0;
    let title_y = rect.top() + 16.0;
    let galley = elided(
        ui,
        &deck.name,
        style::label_strong(),
        a(style::INK),
        right - left - 26.0,
    );
    p.galley(
        Pos2::new(left, title_y - galley.size().y * 0.5),
        galley,
        a(style::INK),
    );
    // × 关闭（注册在遮罩之后 = 最上层）。
    let x_rect = Rect::from_center_size(Pos2::new(rect.right() - 18.0, title_y), Vec2::splat(20.0));
    let xr = ui.interact(x_rect, egui::Id::unique("kz_curve_close"), Sense::click());
    xr.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭费用曲线")
    });
    if xr.clicked() {
        curve.open = false;
    }
    p.text(
        x_rect.center(),
        Align2::CENTER_CENTER,
        "×",
        style::label(),
        a(style::DIM),
    );

    // 柱状：0–6 各一柱、末柱 7+；yMax = 峰值的偶数上取整（最少 4，旧版同法）。
    // 绘图顶留给柱顶数值一行（标题下 26px 起）——峰值柱的数值不撞标题。
    let data_curve = cost_curve(deck, data);
    let y_max = data_curve.peak().max(1).div_ceil(2) * 2;
    let y_max = y_max.max(4) as f32;
    let plot = Rect::from_min_max(
        Pos2::new(left, rect.top() + 42.0),
        Pos2::new(right, rect.top() + 104.0),
    );
    let slot = plot.width() / 8.0;
    let bar_w = (slot * 0.62).min(18.0);
    pixel::line(
        &p,
        [
            Pos2::new(plot.left(), plot.bottom()),
            Pos2::new(plot.right(), plot.bottom()),
        ],
        Stroke::new(1.0, a(style::HAIR)),
    );
    for (i, v) in data_curve.bins.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = (f32::from(*v) / y_max) * plot.height();
        let bar = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5, plot.bottom() - h),
            Pos2::new(cx + bar_w * 0.5, plot.bottom()),
        );
        p.rect_filled(bar, 0.0, a(style::INK));
        p.text(
            Pos2::new(cx, bar.top() - 7.0),
            Align2::CENTER_CENTER,
            v.to_string(),
            style::label_xs(),
            a(style::DIM),
        );
        p.text(
            Pos2::new(cx, plot.bottom() + 9.0),
            Align2::CENTER_CENTER,
            if i == 7 {
                "7+".to_owned()
            } else {
                i.to_string()
            },
            style::label_xs(),
            a(style::DIM),
        );
    }
    p.text(
        Pos2::new(plot.center().x, plot.bottom() + 23.0),
        Align2::CENTER_CENTER,
        "费用",
        style::label_xs(),
        a(style::DIM),
    );
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        format!(
            "单位 {}   指令 {}   反制 {}",
            data_curve.unit, data_curve.order, data_curve.counter
        ),
        style::label_small(),
        a(style::DIM),
    );
}

/// 清单行（E8）：整卡小图 / 费用块（数字 + 小号淡字母）/ 卡名 / − n +；
/// 盟国行 = 淡灰底块；违规行置灰（可移除）；到同名上限时「+」隐藏（T35 返工）。
/// T37：整行挂拖源（拖出清单 = 移除一张）；−/＋ 点击件注册在拖源之后。
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut egui::Ui,
    id: &str,
    count: u8,
    card: Option<&Card>,
    deck: &Deck,
    data: &OfficialData,
    media: &mut CardMedia,
    qty_center: f32,
    violation: Option<&str>,
) -> Option<RowAction> {
    let size = Vec2::new(ui.available_width(), ROW_H);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let payload = DragCard {
        card_id: id.to_owned(),
        from_list: true,
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.dnd_drag_source(egui::Id::unique(("kz_deck_row_drag", id)), payload, |ui| {
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            paint_row(
                ui, r, id, count, card, deck, data, media, qty_center, violation,
            );
        });
    });
    let cy = rect.center().y;
    let name = card.map_or(id, |c| c.name.as_str());
    let at_cap = card.is_some_and(|c| count >= kz_core::deck::copy_cap(c.rarity));
    let add_ok = violation.is_none()
        && !at_cap
        && card.is_some_and(|c| kz_core::deck::can_add(c, deck, data, count).is_ok());
    // 数量列与标题的 n 同列；减号在数量左侧，加号贴右缘。
    let minus = Rect::from_center_size(Pos2::new(qty_center - 20.0, cy), Vec2::new(20.0, ROW_H));
    let m = ui.interact(
        minus,
        egui::Id::unique(("kz_row_minus", id)),
        Sense::click(),
    );
    m.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("减少 {name}"))
    });
    let mut plus_clicked = false;
    if add_ok {
        let plus =
            Rect::from_center_size(Pos2::new(rect.right() - 8.0, cy), Vec2::new(18.0, ROW_H));
        let plus_resp = ui.interact(plus, egui::Id::unique(("kz_row_plus", id)), Sense::click());
        plus_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("增加 {name}"))
        });
        plus_clicked = plus_resp.clicked();
    }
    // 违规行悬停原因（Sense::hover 不抢拖拽/点击）。
    if let Some(reason) = violation {
        ui.interact(rect, egui::Id::unique(("kz_row_hover", id)), Sense::hover())
            .on_hover_text(format!("违规：{reason}（可移除）"));
    }
    if plus_clicked {
        Some(RowAction::Add(id.to_owned()))
    } else if m.clicked() {
        Some(RowAction::Remove(id.to_owned()))
    } else {
        None
    }
}

/// 清单行本体（拖拽幽灵复用同一绘制；不含交互注册）。
#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &mut egui::Ui,
    rect: Rect,
    id: &str,
    count: u8,
    card: Option<&Card>,
    deck: &Deck,
    data: &OfficialData,
    media: &mut CardMedia,
    qty_center: f32,
    violation: Option<&str>,
) {
    let p = ui.painter_at(rect);
    let cy = rect.center().y;
    let ally = card.is_some_and(|c| c.nation == deck.ally_nation && c.nation != deck.main_nation);
    // 同名上限（铁 4 / 铜 3 / 银 2 / 金 1）：到顶后行尾「+」不再显示。
    let at_cap = card.is_some_and(|c| count >= kz_core::deck::copy_cap(c.rarity));
    let add_ok = violation.is_none()
        && !at_cap
        && card.is_some_and(|c| kz_core::deck::can_add(c, deck, data, count).is_ok());
    // 盟国行 = 淡灰底块（T35 返工：取消淡字 + 「盟」框）。
    if ally {
        p.rect_filled(rect, 0.0, style::ROW_ALLY);
    }
    // 行内容左缘 = 清单视口左缘（与标题下「排序」同一条竖线）；浮动滚动条悬停时覆盖其上。
    let x0 = rect.left();

    // 1) 纯卡图缩略（T39）：居中正方形、垂直居中；缺图灰底。
    let thumb = Rect::from_center_size(Pos2::new(x0 + THUMB * 0.5, cy), Vec2::splat(THUMB));
    p.rect_filled(thumb, 0.0, style::SURFACE2);
    if let Some(c) = card {
        if let Some(tex) = media.art_texture(id, &c.image_rel) {
            p.image(
                tex.id(),
                thumb,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                style::BG,
            );
        }
    }

    // 2) 费用块：固定槽宽（容「10K」）+ **槽内居中** —— 缩略图↔费用块、费用块↔卡名
    //    两处留白逐行相等（需求方 2026-12-14），卡名起点仍固定。
    let cost_x = thumb.right() + GAP;
    let count_block = COST_SLOT;
    if let Some(c) = card.and_then(|c| c.cost) {
        let num = c.to_string();
        let num_w = p
            .layout_no_wrap(num.clone(), style::label(), style::INK)
            .size()
            .x;
        let k_w = p
            .layout_no_wrap("K".to_owned(), style::label_xs(), style::DIM)
            .size()
            .x;
        let start = cost_x + (count_block - (num_w + 1.0 + k_w)) * 0.5;
        p.text(
            Pos2::new(start, cy),
            Align2::LEFT_CENTER,
            &num,
            style::label(),
            style::INK,
        );
        p.text(
            Pos2::new(start + num_w + 1.0, cy + 1.0),
            Align2::LEFT_CENTER,
            "K",
            style::label_xs(),
            style::DIM,
        );
    } else {
        p.text(
            Pos2::new(cost_x + count_block * 0.5, cy),
            Align2::CENTER_CENTER,
            "—",
            style::label(),
            style::DIM,
        );
    }

    // 3) 卡名（单行省略到数量区前；盟国不再淡字/角标）。
    let name_x = cost_x + count_block + GAP;
    let qty_left = qty_center - 30.0;
    let name_w = (qty_left - GAP - name_x).max(12.0);
    let name = card.map_or(id, |c| c.name.as_str());
    let galley = elided(ui, name, style::label(), style::INK, name_w);
    p.galley(
        Pos2::new(name_x, cy - galley.size().y * 0.5),
        galley,
        style::INK,
    );

    // 违规行：白纱先盖内容，−/＋ 与计数画在纱上看得到（仍可减）。
    if violation.is_some() {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 165),
        );
    }

    // − n +（T36 接线；违规行/到上限时「+」隐藏）。n 与标题的「n / 40」同列。
    p.text(
        Pos2::new(qty_center - 20.0, cy),
        Align2::CENTER_CENTER,
        "−",
        style::label(),
        style::DIM,
    );
    p.text(
        Pos2::new(qty_center, cy),
        Align2::CENTER_CENTER,
        count.to_string(),
        style::label_strong(),
        style::INK,
    );
    if add_ok {
        p.text(
            Pos2::new(rect.right() - 8.0, cy),
            Align2::CENTER_CENTER,
            "+",
            style::label(),
            style::DIM,
        );
    }
    // 行底 1px hair。
    pixel::line(
        &p,
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, style::HAIR),
    );
}

/// 清单行淡入不透明度（M-13：微档 120ms；无起点 = 老行恒 1）。
fn row_alpha(start: Option<f64>, now: f64) -> f32 {
    let Some(t0) = start else { return 1.0 };
    if now <= t0 {
        return 0.0;
    }
    (((now - t0) / f64::from(style::MOTION_MICRO.open_dur)) as f32).clamp(0.0, 1.0)
}

/// 拖拽落点线淡入（M-14：微档 120ms；无起点 = 不画）。
fn drop_line_alpha(start: Option<f64>, now: f64) -> f32 {
    row_alpha(start, now)
}

/// 清单行数据：按当前排序（产品 55 / 旧库 `overviewList` 四种键）；未知卡码排 0 费、
/// 用卡码当名。类型序 = 单位 → 反制 → 指令（旧库拼音序的固定近似，无拼音库）；
/// 同档内一律费用升序 + 卡名兜底。
fn sorted_rows<'a>(
    deck: &'a Deck,
    data: &'a OfficialData,
    sort: ListSort,
) -> Vec<(&'a str, u8, Option<&'a Card>)> {
    let mut rows: Vec<(&str, u8, Option<&Card>)> = deck
        .cards
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(id, n)| (id.as_str(), *n, data.card(id)))
        .collect();
    rows.sort_by(|a, b| {
        let ca = a.2.and_then(|c| c.cost).unwrap_or(0);
        let cb = b.2.and_then(|c| c.cost).unwrap_or(0);
        let na = a.2.map_or(a.0, |c| c.name.as_str());
        let nb = b.2.map_or(b.0, |c| c.name.as_str());
        let cost_asc = ca.cmp(&cb).then_with(|| na.cmp(nb));
        match sort {
            ListSort::CostAsc => cost_asc,
            ListSort::CostDesc => cb.cmp(&ca).then_with(|| na.cmp(nb)),
            ListSort::Type => {
                a.2.map_or(u8::MAX, |c| card_kind_rank(&c.card_type))
                    .cmp(&b.2.map_or(u8::MAX, |c| card_kind_rank(&c.card_type)))
                    .then(cost_asc)
            }
            ListSort::Rarity => {
                a.2.map_or(u8::MAX, |c| rarity_rank(c.rarity))
                    .cmp(&b.2.map_or(u8::MAX, |c| rarity_rank(c.rarity)))
                    .then(cost_asc)
            }
        }
    });
    rows
}

/// 违规行原因（导入带进的违规卡，product-spec 51）：单卡违规精确到卡；
/// 主/盟超上限时整侧行都标（这些行就是超限来源）。未知卡码跳过。
fn row_violations(deck: &Deck, data: &OfficialData) -> HashMap<String, String> {
    use kz_core::deck::Violation;
    let mut map = HashMap::new();
    for v in kz_core::deck::validate_deck(deck, data) {
        match &v {
            Violation::CopyCap { code, .. }
            | Violation::NotBuildable { code }
            | Violation::NationNotAllowed { code }
            | Violation::AllyGold { code } => {
                map.entry(code.clone()).or_insert_with(|| v.to_string());
            }
            Violation::MainCap { .. } => {
                // 总数超限 = 整册超限：所有行都标（导入 / 旧档才可能超过）。
                for (code, n) in &deck.cards {
                    if *n > 0 {
                        map.entry(code.clone()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Violation::AllyCap { .. } => {
                for (code, n) in &deck.cards {
                    if *n == 0 {
                        continue;
                    }
                    let Some(c) = data.card(code) else { continue };
                    if c.nation == deck.ally_nation && c.nation != deck.main_nation {
                        map.entry(code.clone()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Violation::AllyMissing | Violation::AllyEqMain => {}
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M-13：新行从 0 淡到 1（120ms），老行恒 1。
    #[test]
    fn row_fade_is_micro_alpha() {
        assert_eq!(row_alpha(None, 10.0), 1.0);
        assert_eq!(row_alpha(Some(10.0), 10.0), 0.0);
        assert!((row_alpha(Some(10.0), 10.06) - 0.5).abs() < 0.01);
        assert_eq!(row_alpha(Some(10.0), 10.2), 1.0);
        // 时间倒退不出现负 alpha。
        assert_eq!(row_alpha(Some(10.0), 9.0), 0.0);
    }

    /// M-14：落点线同微档淡入（起点帧 0 → 120ms 满）。
    #[test]
    fn drop_line_fades_in() {
        assert_eq!(drop_line_alpha(None, 5.0), 1.0);
        assert_eq!(drop_line_alpha(Some(5.0), 5.0), 0.0);
        assert!((drop_line_alpha(Some(5.0), 5.06) - 0.5).abs() < 0.01);
        assert_eq!(drop_line_alpha(Some(5.0), 5.2), 1.0);
    }
}
