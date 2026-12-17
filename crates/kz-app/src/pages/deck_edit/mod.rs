//! 卡组编辑器（T35 骨架 → T36 可用）：左筛选栏 = 卡牌库同款（复用 [`CardsPage`]），
//! 中候选区 = 同款网格/列表 + 加卡角标/置灰，右 = 卡组清单（−/＋、违规置灰、M-13）。
//!
//! 决策 #80–#84：入口 = 新建浮层 / 卡组库双击 / 「继续编辑」卡；左右栏同宽 253；
//! 中栏 2–7 列自适应；候选宇宙官方＝主/盟且可构筑（中立剔除），DIY＝任意国家；
//! 主/盟切换 = 转 DIY 开关（确认后只改 mode，表头保持原值）。
//! 数据流（T36）：工作副本 `draft` + 每次加/减立即请求落库（App 写库后回填缓存）；
//! 撤销/自动保存状态行随 T38，拖拽随 T37（T34 结论：帧首 Context 投放判定）。

mod curve;
mod list;

use curve::CurvePopup;
use list::{right_panel, sorted_rows};

use std::collections::{BTreeMap, HashMap};

use egui::{Align2, Pos2, Rect, Sense, Stroke, Vec2};

use std::rc::Rc;

use kz_core::{card_kind_rank, nation_label, Card, Deck, DiyCard, OfficialData, Rarity};
use kz_media::CardMedia;

use crate::pages::cards::CardsPage;
use crate::pages::Page;
use crate::style;
use crate::widgets::browse::{elided, scroll_region, side_layout, DeckAddCtx};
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
    /// 工作副本（D3：Rc 共享给候选区——每帧不再整份 clone；写入走 `Rc::make_mut`）。
    draft: Option<Rc<Deck>>,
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

    /// 工作副本可变借用（Rc::make_mut 只在有共享读者时才复制，稳态零开销）。
    fn draft_mut(&mut self) -> Option<&mut Deck> {
        self.draft.as_mut().map(Rc::make_mut)
    }

    /// App 每帧取：800ms 防抖到点才给工作副本（失败不清 dirty，离页 / 关窗再 flush）。
    pub fn take_save_request(&mut self, now: f64) -> Option<Deck> {
        if self.dirty && self.save_due.is_some_and(|due| now >= due) {
            self.save_due = None;
            return self.draft.as_ref().map(|d| (**d).clone());
        }
        None
    }

    /// 落库成功。
    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.save_due = None;
    }

    /// 落库失败：把 800ms 防抖重新排上。`take_save_request` 已把 `save_due` 清空——
    /// 不重排的话 dirty 还在、计时却没了，页面开着就一直等不到下一次自动保存。
    pub fn retry_save_later(&mut self, now: f64) {
        if self.dirty {
            self.save_due = Some(now + AUTOSAVE_DELAY);
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// 离页 / 关窗 flush：未提交的名称先落进工作副本，再返回需保存的副本。
    pub fn draft_for_exit(&mut self) -> Option<Deck> {
        let name = self.name_buf.trim().to_owned();
        let d = self.draft.as_mut().map(Rc::make_mut)?;
        if !name.is_empty() && name != d.name {
            d.name = name;
            self.dirty = true;
        }
        self.dirty.then(|| d.clone())
    }

    /// 用户确认「转为 DIY」后调用：只改 mode（#82；不进撤销栈——不允许切回官方）。
    /// `default_diy_name` = App 侧算好的 DIY 默认名（官方默认名形态才传；自定义名 None 保留）。
    pub fn convert_to_diy(&mut self, now: f64, default_diy_name: Option<String>) {
        if let Some(d) = self.draft_mut() {
            d.mode = kz_core::MODE_DIY.into();
            if let Some(name) = default_diy_name {
                d.name = name;
            }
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
        let Some(d) = self.draft_mut() else {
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
        let Some(d) = self.draft_mut() else {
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
        let name = self.name_buf.trim().to_owned();
        let Some(d) = self.draft.as_mut().map(Rc::make_mut) else {
            return;
        };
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

    /// 取证钩子（T39 测试）：清单行顺序（卡码 + 张数，按当前排序）。T80：测试环境
    /// DIY 库为空（快照 harness 无库）——缺 DIY 码行按缺卡排末尾。
    pub fn debug_rows(&self, data: &OfficialData, diy: &[DiyCard]) -> Vec<(String, u8)> {
        self.draft.as_ref().map_or_else(Vec::new, |d| {
            sorted_rows(d, data, diy, self.sort)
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
        let Some(d) = self.draft_mut() else {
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
        let Some(d) = self.draft_mut() else {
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
            self.draft = Some(Rc::new(source.clone()));
        }
        // 库被删（极端）：工作副本还在也回库。
        if self.draft.is_none() {
            self.requested_back = true;
            return;
        }

        // 候选锁随 mode 变（#82 转 DIY 后放开国家）。键先取出——下面要可变借 self。
        let key = {
            let d = self.draft.as_ref().expect("draft");
            (d.id.clone(), d.mode.clone())
        };
        if self.loaded_key.as_ref() != Some(&key) {
            self.browser = browser_for(data, self.draft.as_ref().expect("draft"));
            self.loaded_key = Some(key);
        }

        // 右栏先切走，剩余区域交给浏览区（它再切左栏 + 中栏）。两栏宽由 [`side_layout`]
        // 一次算好传给浏览区（左右等宽）；窄到下限时右栏收起（需求方 2026-12-14）。
        let ctx = ui.ctx().clone();
        let now = ctx.time();
        self.handle_drag(&ctx, now);
        self.handle_undo_redo(&ctx, now);
        // D3：只借用工作副本（原先每帧整份 clone 两次）；后续只用其他字段的 &mut。
        let draft = self.draft.as_ref().expect("draft");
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
                        draft,
                        data,
                        diy,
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
            deck: Rc::clone(draft),
            add: None,
            drag: true,
        });
        self.browser.show_limit_toggle = true;
        self.browser.limit_mode = self.limit_mode;
        self.browser.side_w = Some(side_w);
        let browser = &mut self.browser;
        browser.show_with_header(ui, data, diy, icon_dir, media, |ui| {
            let out = header(ui, draft, &mut name_buf);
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
/// 国家组只留主/盟两个按键，模式锁官方（DIY 卡不进官方卡组，产品 88）；
/// DIY 卡组（#82 / T80）：候选完全放开国家 = 官方（任意国）+ DIY 库（混合态，
/// 产品 88「DIY 卡进入卡组」），国家组回到卡牌库全量。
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
    } else {
        // T80 / 决策 #81：编辑器候选 = 卡牌库同款数据源——DIY 卡组走混合态
        //（官方 + DIY；筛选域 / 排序与卡牌库同口径）。
        browser.set_mode(crate::pages::cards::CardMode::Mixed);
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

#[cfg(test)]
mod tests {
    use super::list::{drop_line_alpha, row_alpha};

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
