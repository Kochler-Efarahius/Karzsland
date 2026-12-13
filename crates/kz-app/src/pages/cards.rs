//! 卡牌库页（方案 A）：左筛选栏（pill+计数 / 费用柱状图 / 国家格）+ 筛选 chips +
//! 真卡图瓦片网格 / 列表双形式（舒展 / 紧凑，T17 + 需求方 2026-12-10 返工）+ 右详情面板。
//! 数据源 = 官方 + DIY 列表按模式合成（T18；DIY 列表 M9 前为空，App 层传入）。
//! 事实源：旧库 redesign/shots/A/02-cards.png、04-cards-filter.png + schemes/A.css（决策 #34）；
//! 列表样式 = 旧库 live.css 中性表 + 需求方拍板（核心三列 + 次要列按优先级收起；舒展 / 紧凑）。
//! 筛选 / 排序 / 搜索逻辑在 kz-core::filter（T16 下沉，T91 / T22 复用）。

use crate::widgets::pixel;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Rect, ScrollArea, Sense, Stroke, Vec2};

use super::Page;
use crate::style;
use crate::widgets::anim;
/// 卡图原始比例（416×585）。首页卡牌墙 / 详情节沿用旧路径，常量本体在共享瓦片。
pub use crate::widgets::card_tile::IMG_RATIO;
use crate::widgets::card_tile::{tile, DragCard, TileAdd};
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::overlay::{centered_target, Overlay};
use kz_core::{
    cost_bucket, has_relation_flag, nation_label, rarity_label, sort_entry_hits,
    sort_series_newest_first, CardEntry, Category, CategoryFilter, Dim, DiyCard, FilterState,
    Nation, OfficialData, Rarity, SortKey, RELATION_LABELS,
};
use kz_media::CardMedia;

/// 左右侧栏等宽（需求方 2026-12-10 返工：宽 = 详情卡图 208 + 内边距 36，图满框无灰边；
/// 单一常量 = 单一事实源，左右同步）。
// 侧栏宽度 = style::SIDE_FILTER_W（左 253）/ style::SIDE_DETAIL_W（右 340）——决策 #49，
// 左右不再共用一个常量（T19 返工二曾并为单一 SIDE_W=244，与样机 .side.detail 340 冲突）。
const GAP: f32 = 8.0;
/// 列数优先模式（编辑器 `grid_cols_max`）的最小瓦片宽：1440 宽下中栏 ≈906 → 7 列，
/// 窄窗按宽度降到 2 列（决策 #83「2–7 自适应」）。卡牌库仍走行数优先公式。
const GRID_MIN_TILE_W: f32 = 112.0;
/// 露出行可见高度占整卡高的比例（第 n+1 行顶部露出 + 渐变——需求方 2026-12-10）。
const PEEK_FRACTION: f32 = 0.3;

/// 网格布局解（行数优先口径，`grid_view` 与首页卡牌墙共用——需求方 2026-12-11
/// 拍板「墙卡尺寸 = 卡牌库行数 6、全屏、无右侧边框时的绝对卡牌像素大小」，
/// 复用同一公式 = 改网格布局墙自动跟随，不写死像素）：返回 (瓦片宽, 列数)。
/// ①瓦片宽按「可视高 ÷ (n + 露出比)」估；②列数 = 宽度装得下的整数列 + 1，
/// 瓦片收窄到正好铺满（最右列贴边）；③收窄后 n 行放不下（极端窗口）加一列重算。
pub fn grid_layout(budget_h: f32, avail_w: f32, rows: f32) -> (f32, usize) {
    let target_w = ((budget_h / (rows + PEEK_FRACTION)) - GAP) / IMG_RATIO;
    let mut cols = (((avail_w + GAP) / (target_w + GAP)).floor().max(1.0) as usize) + 1;
    loop {
        let tile_w = ((avail_w - (cols as f32 + 1.0) * GAP) / cols as f32).max(40.0);
        if cols >= 60 || rows * (tile_w * IMG_RATIO + GAP) + GAP <= budget_h {
            return (tile_w, cols);
        }
        cols += 1;
    }
}

/// ===== 列表视图参数（T17；样式口径 = 旧库 live.css 中性表：列距 10、缩略图 26×37）=====
const LIST_ROW_PAD_H: f32 = 10.0;
const LIST_COL_GAP: f32 = 10.0;
const LIST_THUMB_W: f32 = 26.0;
const LIST_THUMB_H: f32 = 37.0;
/// 行间距（需求方 2026-12-10 返工：图片大小不变，行距缩到图片上下留白 ≈ 7px）。
const LIST_ROW_GAP_V: f32 = 7.0;
/// 行高 = 缩略图高 + 行距；表头与行同高（舒展表头是滚动区第一行，随内容滚动——旧版同构）。
const LIST_ROW_H: f32 = LIST_THUMB_H + LIST_ROW_GAP_V;
/// 名称列最小宽（极端窄窗允许压到 6 成，仍不收列）。
const LIST_NAME_MIN_W: f32 = 120.0;
/// 核心列数：K 费 / 缩略图 / 名称（需求方 2026-12-10 拍板，永不收起）。
const LIST_CORE_COLS: usize = 3;
/// 页面列数上限（需求方 2026-12-10 返工：列表视图 ∈[1,4]，按钮 2 行 2 列）。
const LIST_TILED_COLS_MAX: usize = 4;
/// 紧凑单元格最小宽（名称区还剩省略号兜底，极端窄窗不崩）。
const COMPACT_CELL_MIN_W: f32 = 140.0;
/// 编辑器候选项（网格瓦片 / 列表行）右侧加卡角标槽宽。
const ADD_SLOT: f32 = 20.0;

/// 视图（C1：「卡片」「列表」两枚按钮，选中黑底）。内存态（任务卡：本次运行内记住），持久化随 T26。
/// pub（T95）：kittest 快照测试经 set_view 驱动同一枚举值，基线绑定 UI 真实状态。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CardView {
    #[default]
    Grid,
    List,
}

/// 模式三态（C2 / T18）：官方 / 混合 / DIY。DIY 列表 M9 前为空（产品文档 14：空态 + 入口）。
/// pub（T95）：kittest 快照测试经 set_mode 驱动同一枚举值，基线绑定 UI 真实状态。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CardMode {
    #[default]
    Official,
    Mixed,
    Diy,
}

/// 列表形式（需求方 2026-12-10 返工）：舒展 = 现行 8 列带表头（定名「舒展」）；
/// 紧凑 = 无表头三列（图 / K / 名称 + 池标记行）。设置项随 T82（本页先内存态）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum ListForm {
    #[default]
    Spacious,
    Compact,
}

/// 列表列键（渲染分发用；加列改 `LIST_COLS` 一张表，T18 DIY 字段、T44 导出列表可复用）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListColKey {
    Cost,
    Thumb,
    Name,
    Type,
    Nation,
    Rarity,
    Series,
    AtkDef,
}

/// 列表列定义：标题、最小宽、收起优先级（越大越先收；0 = 核心列永不收）。
#[derive(Clone, Copy, Debug)]
struct ListCol {
    key: ListColKey,
    title: &'static str,
    min_w: f32,
    collapse_prio: u8,
}

/// 列表列定义表（需求方 2026-12-10 拍板）：核心 = K 费 / 缩略图 / 名称（行貌「图片 / 5K /
/// T-34 1942」）；次要列宽窗口显示、窄窗口按优先级收起（攻/防 → 套装 → 稀有度 → 国家 → 类型）。
const LIST_COLS: [ListCol; 8] = [
    ListCol {
        key: ListColKey::Cost,
        title: "K",
        min_w: 28.0,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Thumb,
        title: "",
        min_w: LIST_THUMB_W,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Name,
        title: "名称",
        min_w: LIST_NAME_MIN_W,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Type,
        title: "类型",
        min_w: 52.0,
        collapse_prio: 1,
    },
    ListCol {
        key: ListColKey::Nation,
        title: "国家",
        min_w: 44.0,
        collapse_prio: 2,
    },
    ListCol {
        key: ListColKey::Rarity,
        title: "稀有度",
        min_w: 44.0,
        collapse_prio: 3,
    },
    ListCol {
        key: ListColKey::Series,
        title: "套装",
        min_w: 64.0,
        collapse_prio: 4,
    },
    ListCol {
        key: ListColKey::AtkDef,
        title: "攻 / 防",
        min_w: 56.0,
        collapse_prio: 5,
    },
];

/// 按可用宽收起次要列：总最小宽装不下时，从 `collapse_prio` 最大的列开始收，直到只剩核心列。
fn visible_cols(avail_w: f32) -> Vec<ListCol> {
    let needed = |cols: &[ListCol]| {
        cols.iter().map(|c| c.min_w).sum::<f32>()
            + 2.0 * LIST_ROW_PAD_H
            + (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP
    };
    let mut cols: Vec<ListCol> = LIST_COLS.to_vec();
    while needed(&cols) > avail_w && cols.len() > LIST_CORE_COLS {
        let drop = cols
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| c.collapse_prio)
            .map(|(i, _)| i)
            .expect("列表列非空");
        cols.remove(drop);
    }
    cols
}

/// 列布局：返回 (列, 相对行左缘的 x, 宽)。名称列吃剩余宽度，其余列按最小宽。
fn list_layout(cols: &[ListCol], avail_w: f32) -> Vec<(ListCol, f32, f32)> {
    let fixed: f32 = cols
        .iter()
        .filter(|c| c.key != ListColKey::Name)
        .map(|c| c.min_w)
        .sum();
    let gaps = (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP;
    let name_w = (avail_w - 2.0 * LIST_ROW_PAD_H - fixed - gaps).max(LIST_NAME_MIN_W * 0.6);
    let mut x = LIST_ROW_PAD_H;
    cols.iter()
        .map(|c| {
            let w = if c.key == ListColKey::Name {
                name_w
            } else {
                c.min_w
            };
            let pos = (*c, x, w);
            x += w + LIST_COL_GAP;
            pos
        })
        .collect()
}

/// 编辑器候选区加卡上下文（T36）：卡组工作副本 + 本帧加卡请求（App/编辑器取走）。
pub struct DeckAddCtx {
    pub deck: kz_core::Deck,
    pub add: Option<String>,
    /// 候选挂拖源（T37；卡牌库不拖）。
    pub drag: bool,
}

#[derive(Default)]
pub struct CardsPage {
    pub filter: FilterState,
    sort: SortKey,
    /// 页面行数 n∈[1,6]（仅网格视图）：完全可读行数；瓦片宽按可视高反推，不写死。
    rows: usize,
    /// 页面列数 ∈[1,4]（仅列表视图，需求方 2026-12-10 返工）：并列列表份数，2 行 2 列按钮。
    list_cols: usize,
    /// 列表形式（舒展 / 紧凑，需求方 2026-12-10 返工）。
    list_form: ListForm,
    /// 模式三态（C2 / T18）。
    mode: CardMode,
    /// 视图（C1：卡片 / 列表，内存态）。
    view: CardView,
    /// 本次视图 / 模式切换时刻（M-08 内容区淡入起点；0 = 启动即满透明度）。
    content_switched_at: f64,
    selected: Option<String>,
    /// 详情面板当前卡键（打开 / 换卡 → M-05 内容淡入起点）。
    detail_key: Option<String>,
    detail_switched_at: f64,
    /// 页面 → App 提示（复制成功 / 「后续里程碑接入」）：main.rs 每帧取走并 toast。
    pub notice: Option<(crate::widgets::toast::Kind, String)>,
    /// 放大浮层（T21，M-07：从网格瓦片长到大卡；`from = None` → M-06 淡入上移）。
    zoom: Option<Overlay>,
    /// 选中卡的网格瓦片 rect（放大动效起点；网格渲染时刷新，滚出视野即 None → M-06 兜底）。
    selected_tile_rect: Option<Rect>,
    /// T91：全局搜索点选后要滚动到的卡（用后即清）。
    scroll_to_id: Option<String>,
    /// 左筛选栏自绘滚动偏移（scroll_region 用；egui 0.38 Panel 内 ScrollArea 滚轮实测
    /// 失效——坑 #29，T96 返工二改自绘确定性滚动）。
    left_scroll: f32,
    /// 右详情面板自绘滚动偏移（同上）。
    right_scroll: f32,
    /// 取证钩子（`KARZS_DEV_SHOT=bottom:<名>`）：把左栏滚动钳到底再拍，让折叠线下
    /// 组块进入视口（与 select: 同款双门；自绘滚动后为确定性两帧收敛）。
    dev_pin_sidebar_bottom: bool,
    /// 页面间跳转请求（DIY 空态「去 DIY 编辑器」等）；main.rs 每帧取走并清空。
    /// 「加入卡组」请求（T31）：App 层取走后打开加入浮层（卡组数据在 App，页面不自持）。
    pub requested_join: bool,
    pub requested_page: Option<Page>,
    // ---- 可嵌入化（T35 编辑器复用整个浏览区；卡牌库全部保持默认值）----
    /// 候选宇宙锁：只出这些国家且可构筑；None = 全量。
    pub base_nations: Option<Vec<Nation>>,
    /// 国家组行布局覆盖（编辑器 = 主/盟/中立）；None = 卡牌库 5+5+中立。
    pub nation_rows: Option<Vec<NationRow>>,
    /// 不画右侧详情面板（编辑器右栏是卡组清单）。
    pub hide_detail: bool,
    /// 左栏宽覆盖（编辑器由 [`side_layout`] 一次算好传进来，保证左右栏等宽）；
    /// None = 卡牌库自己按可用宽度算。
    pub side_w: Option<f32>,
    /// 不画「页面行数」组（编辑器网格按列数自适应）。
    pub hide_rows_control: bool,
    /// 网格列数上限（编辑器 = 7）；None = 卡牌库行数优先口径。
    pub grid_cols_max: Option<usize>,
    /// 编辑器候选区：工作副本 + 加卡请求（Some = 瓦片显示 +/张数角标并可点击加卡）。
    pub deck_add: Option<DeckAddCtx>,
    /// 只出可构筑卡（编辑器候选；卡牌库全量含老兵/衍生物）。
    pub buildable_only: bool,
    /// 显示「正常 / 限制」切换钮（编辑器；卡牌库不显示）。
    pub show_limit_toggle: bool,
    /// 限制模式 = 违规候选置灰（默认开；正常模式只取消置灰，规则仍拦点击）。
    pub limit_mode: bool,
    branch_opts: Vec<(String, String)>,
    series_opts: Vec<String>,
    cost_opts: Vec<u8>,
}

impl CardsPage {
    pub fn new(data: &OfficialData) -> Self {
        let mut types: Vec<String> = data.cards.iter().map(|c| c.card_type.clone()).collect();
        types.sort();
        types.dedup();
        let branch_opts: Vec<(String, String)> = types
            .iter()
            .filter(|t| t.ends_with("单位"))
            .map(|t| (t.trim_end_matches("单位").to_owned(), t.clone()))
            .collect();
        let mut series_opts: Vec<String> = data.cards.iter().map(|c| c.series.clone()).collect();
        series_opts.sort();
        series_opts.dedup();
        // 费用列 = 费用桶（≥12 并入「12+」，未来更高费用自动并入不加列）。
        let mut cost_opts: Vec<u8> = data
            .cards
            .iter()
            .filter_map(|c| cost_bucket(c.cost))
            .collect();
        cost_opts.sort_unstable();
        cost_opts.dedup();
        Self {
            branch_opts,
            series_opts,
            cost_opts,
            rows: 4,
            list_cols: 1,
            ..Default::default()
        }
    }

    /// 页数据源（T18 步骤 2）：官方 + DIY 列表按模式合成（零拷贝借用；DIY 列表由 App 层传入，
    /// M9 前为空）。`base_nations` = 编辑器候选宇宙锁（主/盟/中立 + 可构筑）；
    /// 卡牌库 None = 全量。不借 `self`——返回值生命周期只挂在 data / diy 上。
    fn entries<'a>(&self, data: &'a OfficialData, diy: &'a [DiyCard]) -> Vec<CardEntry<'a>> {
        let allowed = self.base_nations.as_deref();
        let official = data
            .cards
            .iter()
            .filter(|c| allowed.is_none_or(|ns| ns.contains(&c.nation)))
            .filter(|c| !self.buildable_only || c.buildable())
            .map(CardEntry::Official);
        let diy = diy
            .iter()
            .filter(|d| allowed.is_none_or(|ns| ns.contains(&d.nation)))
            .map(CardEntry::Diy);
        match self.mode {
            CardMode::Official => official.collect(),
            CardMode::Mixed => official.chain(diy).collect(),
            CardMode::Diy => diy.collect(),
        }
    }

    /// 当前筛选命中数（顶栏收起态计数用，跟随模式）。
    pub fn hit_count(&self, data: &OfficialData, diy: &[DiyCard]) -> usize {
        let entries = self.entries(data, diy);
        entries
            .iter()
            .filter(|e| self.filter.matches_entry(e))
            .count()
    }

    /// 模式切换（T95 测试驱动入口）：直赋值不记 content_switched_at——语义 =
    /// 「已在该模式很久」，M-08 淡入不进快照（快照要的是布局基线不是动画中间帧）。
    pub fn set_mode(&mut self, mode: CardMode) {
        self.mode = mode;
    }

    /// 视图切换（T95 测试驱动入口，语义同 set_mode）。
    pub fn set_view(&mut self, view: CardView) {
        self.view = view;
    }

    /// 当前选中卡 id（T22-① 动态列机制先行：App 层轮询写 state.recents——
    /// CardsPage 不反向依赖 App 状态，只暴露只读访问器）。
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// 顶栏收起态计数后缀（X4「N 张 · 官方」），跟随当前模式。
    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            CardMode::Official => "张 · 官方",
            CardMode::Mixed => "张 · 混合",
            CardMode::Diy => "张 · DIY",
        }
    }

    /// 关闭详情面板 / 浮层（Esc，快捷键 Action::CloseOverlay 分发进来）。
    /// Esc / 关闭入口（Action::CloseOverlay 分发进来）：放大浮层开着 → 原路缩回（可打断）；
    /// 否则关详情面板。
    pub fn close_overlay(&mut self, now: f64) {
        if let Some(z) = &mut self.zoom {
            z.begin_close(
                now,
                style::MOTION_FOCUS.open_dur,
                style::MOTION_FOCUS.close_dur,
            );
        } else {
            self.selected = None;
        }
    }

    /// T91：全局搜索点选一条 → 带入关键词、选中该卡并滚动到它。
    pub fn jump_to(&mut self, query: &str, card_id: &str) {
        self.filter.search = query.to_owned();
        self.selected = Some(card_id.to_owned());
        self.scroll_to_id = Some(card_id.to_owned());
    }

    /// debug 取证钩子（dev-shot 双门）：选中当前条目域第一张卡，供自动快照
    /// 拍详情面板态（`KARZS_DEV_SHOT=select:<名>`，零键盘零前台竞争）。
    #[cfg(all(debug_assertions, feature = "dev-shot"))]
    pub fn debug_select_first(&mut self, data: &OfficialData, diy: &[DiyCard]) {
        if let Some(first) = self.entries(data, diy).first() {
            self.selected = Some(first.id().to_owned());
        }
    }

    /// debug 取证钩子：把左栏滚动钳到底，供快照拍折叠线下组块（编辑器 T35 复用）。
    pub fn debug_pin_sidebar_bottom(&mut self) {
        self.dev_pin_sidebar_bottom = true;
    }

    /// debug 取证钩子：左栏滚到指定偏移（编辑器 T35 快照看国家组）。
    pub fn debug_set_sidebar_scroll(&mut self, y: f32) {
        self.left_scroll = y;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        diy: &[DiyCard],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
        self.show_with_header(ui, data, diy, icon_dir, media, |_| {});
    }

    /// 同 [`Self::show`]，但左栏滚动区顶部先画调用方给的表头（编辑器 = 卡组名称 +
    /// 主国/盟国两行）。卡牌库走无表头版本，输出不变。
    pub fn show_with_header(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        diy: &[DiyCard],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
        mut header: impl FnMut(&mut egui::Ui),
    ) {
        let entries = self.entries(data, diy);
        // 响应式侧栏（2026-12-14）：窄窗两栏一起收窄，窄到下限则右栏收起（不叠）。
        let (auto_w, show_right) = side_layout(ui.available_width());
        let side_w = self.side_w.unwrap_or(auto_w);
        egui::Panel::left("kz_filters")
            .size_range(side_w..=side_w)
            .resizable(false)
            .show(ui, |ui| {
                // 表头固定在筛选栏上方（编辑器 = 名称 + 主/盟；卡牌库空表头、零高度）。
                header(ui);
                let mut left_off = self.left_scroll;
                scroll_region(
                    ui,
                    Id::unique(("scroll", "left")),
                    &mut left_off,
                    self.dev_pin_sidebar_bottom,
                    false,
                    |ui| {
                        // 组内行距 4px（A.css .fgroup；组间 12 由 section() 前置——决策 #49）。
                        ui.spacing_mut().item_spacing = vec2(6.0, style::ROW_GAP);
                        self.sidebar(ui, &entries, icon_dir, media);
                    },
                );
                self.left_scroll = left_off;
            });
        if self.selected.is_some() && !self.hide_detail && show_right {
            // M-05：面板打开 / 换卡 → 内容淡入起点（手动时间插值，坑 #19 对策）。
            if self.selected != self.detail_key {
                self.detail_key = self.selected.clone();
                self.detail_switched_at = ui.ctx().time();
            }
            let mut close = false;
            egui::Panel::right("kz_detail")
                .size_range(side_w..=side_w)
                .resizable(false)
                .show(ui, |ui| {
                    close = self.detail_panel(ui, data, media);
                });
            if close {
                self.selected = None;
            }
        }
        egui::CentralPanel::default().show(ui, |ui| self.content(ui, data, media, &entries));

        // T21 放大浮层（M-07 焦点动效）：遮罩变暗 + 大卡白边从网格瓦片长到中央；
        // 遮罩 / × / Esc 走同一关闭链（close_overlay），关闭原路缩回、网格选中不变。
        if let Some(z) = self.zoom.as_mut() {
            let (t, done) = z.progress(
                ui.ctx(),
                style::MOTION_FOCUS.open_dur,
                style::MOTION_FOCUS.close_dur,
            );
            let mut finished = done;
            let sel = self.selected.clone();
            if let Some((id, card)) = sel.as_deref().and_then(|i| data.card(i).map(|c| (i, c))) {
                // 遮罩（点击关闭）
                let mask_clicked = Overlay::mask(ui, t);
                // 目标位（居中大卡带白边，按可用区推导）+ 当前位（从瓦片长大 / M-06 上移淡入兜底）
                let target = centered_target(ui.max_rect(), IMG_RATIO, 10.0);
                let cur = match z.from {
                    Some(f) => anim::lerp_rect(f, target, t),
                    None => {
                        let dy = Overlay::rise_offset(t);
                        egui::Rect::from_min_max(
                            egui::pos2(target.min.x, target.min.y + dy),
                            egui::pos2(target.max.x, target.max.y + dy),
                        )
                    }
                };
                let p = ui.painter_at(cur);
                p.rect_filled(cur, 0.0, style::BG); // 白边
                let img = cur.shrink(10.0);
                p.rect_filled(img, 0.0, style::SURFACE2);
                // 全尺寸优先（就绪后无缝替换）；未就绪以半尺寸放大兜底。
                let full = media.full_texture(id, &card.image_rel).cloned();
                let tex = match full {
                    Some(t) => Some(t),
                    None => media.grid_texture(id, &card.image_rel).cloned(),
                };
                if let Some(tex) = tex {
                    let ts = tex.resolution_vec2();
                    let scale = (img.width() / ts.x).min(img.height() / ts.y);
                    let draw = ts * scale;
                    let pos = img.center() - draw * 0.5;
                    p.image(
                        tex.id(),
                        egui::Rect::from_min_size(pos, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
                // 右上 ×
                let x_rect = egui::Rect::from_center_size(
                    egui::pos2(cur.right() - 4.0, cur.top() + 4.0),
                    vec2(30.0, 30.0),
                );
                let xr = ui.allocate_rect(x_rect, Sense::click());
                ui.painter_at(x_rect).text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    // ×（U+00D7）非 ✕：思源黑体无 U+2715 字形（T22-④ 子集扫描实证）。
                    "×",
                    style::label_strong(),
                    style::ON_INK,
                );
                // 底部说明行（C23：卡名 K 费 · 兵种）；黑底条增强对比（toast 同款观感）。
                let cap = format!(
                    "{}  {} · {}",
                    card.name,
                    card.cost
                        .map_or_else(|| "—".to_owned(), |c| format!("{c}K")),
                    card.card_type.trim_end_matches("单位")
                );
                let cap_galley =
                    ui.painter()
                        .layout_no_wrap(cap, style::label_strong(), style::ON_INK);
                let cap_size = cap_galley.size();
                let cap_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        cur.center().x,
                        (cur.bottom() + 24.0).min(ui.max_rect().bottom() - 14.0),
                    ),
                    vec2(cap_size.x + 36.0, cap_size.y + 14.0),
                );
                ui.painter_at(cap_rect).rect_filled(
                    cap_rect,
                    6.0,
                    egui::Color32::from_black_alpha((255.0 * 0.92 * t.clamp(0.0, 1.0)) as u8),
                );
                ui.painter_at(cap_rect).galley(
                    egui::pos2(
                        cap_rect.center().x - cap_size.x * 0.5,
                        cap_rect.center().y - cap_size.y * 0.5,
                    ),
                    cap_galley,
                    style::ON_INK,
                );
                if xr.clicked() || mask_clicked {
                    z.close(ui.ctx().time(), t);
                }
            } else {
                finished = true;
            }
            if finished {
                self.zoom = None;
            }
        }
    }

    // ---------- 筛选逻辑（facet 按维度豁免；实现 = kz-core::filter 条目域） ----------

    fn facet_count(
        &self,
        entries: &[CardEntry<'_>],
        skip: Dim,
        keep: impl Fn(&CardEntry<'_>) -> bool,
    ) -> usize {
        entries
            .iter()
            .filter(|e| self.filter.passes_entry_excluding(e, Some(skip)) && keep(e))
            .count()
    }

    // ---------- 左筛选栏 ----------

    fn sidebar(
        &mut self,
        ui: &mut egui::Ui,
        entries: &[CardEntry<'_>],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
        // bottom:/bottom2: 取证模式（debug+dev-shot 双门）：跳过前 n 组让折叠线下组块
        // 进入视口。**需求方知情的临时绕过**——egui 0.38 各滚动通道实测到不了底
        // （坑 #29 追记），本模式只服务取证截图，正式运行零影响。
        // 视图与排序组（样机 `.kz-fg.kz-fg-view` 块式：上留白 → 题 → 内容 → 组底线）。
        ui.add_space(style::GROUP_PAD_V);
        ui.label(egui::RichText::new("视图与排序").font(style::label_strong()));
        // C1 + C2（需求方 2026-12-10「两行内容对齐」）：同一 Grid 共享列 x——「列表」左缘
        // 对齐「混合」左缘、「DIY」接第 3 列（样机 02 同构）；按钮 = 自然宽，行 1 第 3 格留空。
        let mut view_clicked: Option<CardView> = None;
        let mut mode_clicked: Option<CardMode> = None;
        egui::Grid::new("kz_view_mode")
            .num_columns(3)
            .spacing([8.0, style::ROW_GAP])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for (v, label) in [(CardView::Grid, "卡片"), (CardView::List, "列表")] {
                        let selected = self.view == v;
                        if seg_btn(ui, Id::unique(("pill", "view", label)), label, selected)
                            .clicked()
                        {
                            view_clicked = Some(v);
                        }
                    }
                    // 编辑器专属：正常 / 限制（置灰）切换；同款无框钮，与下一行 DIY 同一列。
                    if self.show_limit_toggle && limit_toggle(ui, self.limit_mode).clicked() {
                        self.limit_mode = !self.limit_mode;
                    }
                });
                ui.end_row();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for (m, label) in [
                        (CardMode::Official, "官方"),
                        (CardMode::Mixed, "混合"),
                        (CardMode::Diy, "DIY"),
                    ] {
                        let selected = self.mode == m;
                        if seg_btn(ui, Id::unique(("pill", "mode", label)), label, selected)
                            .clicked()
                        {
                            mode_clicked = Some(m);
                        }
                    }
                });
                ui.end_row();
            });
        if let Some(v) = view_clicked {
            if self.view != v {
                self.view = v;
                self.content_switched_at = ui.ctx().time(); // M-08 淡入起点
            }
        }
        if let Some(m) = mode_clicked {
            if self.mode != m {
                self.mode = m;
                self.content_switched_at = ui.ctx().time();
            }
        }
        // C3：排序（费用 / 名称 / 推出时间——推出时间 = 系列顺序，kz-core SERIES_ORDER）。
        // 样机 `.kz-field.kz-sort`：灰标签 + 下划线式值文本，点击弹选单（egui Popup::menu）。
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("排序")
                    .color(style::DIM)
                    .font(style::side_font()),
            );
            let resp = ui.add(
                egui::Button::new(
                    egui::RichText::new(self.sort.label())
                        .color(style::INK)
                        .font(style::side_font()),
                )
                .frame(false),
            );
            underline(ui, &resp, style::INK);
            egui::Popup::menu(&resp).show(|ui| {
                for k in SortKey::ALL {
                    if ui.selectable_label(self.sort == k, k.label()).clicked() {
                        self.sort = k;
                        ui.close();
                    }
                }
            });
        });
        // 页面行数（网格）/ 列表形式 + 页面列数（列表）——需求方 2026-12-10 返工：
        // 列表视图不显示「页面行数」，换「页面列数」∈[1,4]。内存态，持久化随 T26。
        // T96 返工：数字钮改单行排列 + 无框（需求方；页面列数同款——拍板「同样处理」）。
        match self.view {
            CardView::Grid => {
                // 编辑器（grid_cols_max）按列数自适应，不显示「页面行数」。
                if !self.hide_rows_control {
                    // 单行 6 钮、无框；n = 完全可读行数（末行下露第 n+1 行渐变）。
                    ui.label(
                        egui::RichText::new("页面行数")
                            .color(style::MUTED)
                            .font(style::side_font()),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        for n in 1..=6usize {
                            let selected = self.rows == n;
                            if seg_btn(
                                ui,
                                Id::unique(("pill", "rows", n)),
                                &n.to_string(),
                                selected,
                            )
                            .clicked()
                            {
                                self.rows = n;
                            }
                        }
                    });
                }
            }
            CardView::List => {
                // 列表形式（舒展 = 现行 8 列带表头；紧凑 = 无表头三列 + 池标记行）。
                // 设置可选「舒展 / 紧凑」随 T82（产品文档 §3.10），本页先内存态。
                ui.label(
                    egui::RichText::new("列表形式")
                        .color(style::MUTED)
                        .font(style::side_font()),
                );
                ui.horizontal_wrapped(|ui| {
                    for (f, label) in [(ListForm::Spacious, "舒展"), (ListForm::Compact, "紧凑")]
                    {
                        let selected = self.list_form == f;
                        if seg_btn(ui, Id::unique(("pill", "form", label)), label, selected)
                            .clicked()
                        {
                            self.list_form = f;
                        }
                    }
                });
                ui.label(
                    egui::RichText::new("页面列数")
                        .color(style::MUTED)
                        .font(style::side_font()),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    for n in 1..=LIST_TILED_COLS_MAX {
                        let selected = self.list_cols == n;
                        if seg_btn(
                            ui,
                            Id::unique(("pill", "lcols", n)),
                            &n.to_string(),
                            selected,
                        )
                        .clicked()
                        {
                            self.list_cols = n;
                        }
                    }
                });
            }
        }
        // 反选（功能不动：egui checkbox → 样机分段钮同款开关视觉）。
        if seg_btn(
            ui,
            Id::unique(("toggle", "invert")),
            "反选（排除所选）",
            self.filter.invert,
        )
        .clicked()
        {
            self.filter.invert = !self.filter.invert;
        }
        ui.add_space(2.0);
        // 搜索框 11px（T96 返工「缩小整个字号」）——scope 覆写 Body 字号，不外泄。
        let resp = ui
            .scope(|ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, style::side_font());
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter.search)
                        .desired_width(style::SIDE_FILTER_W - 28.0)
                        .hint_text(
                            egui::RichText::new("搜卡名 / 英文 / 卡牌文本")
                                .color(style::MUTED2)
                                .font(style::side_font()),
                        ),
                )
            })
            .inner;
        underline(ui, &resp, style::INK);
        // 视图与排序组收线（样机视图块 border-bottom hair）。
        group_rule(ui);

        // 命中数（样机 `.kz-fcount`：13px 粗数字 + 「张命中」，块底 hair 线）。
        let total = entries
            .iter()
            .filter(|e| self.filter.matches_entry(e))
            .count();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(fmt_thousands(total)).font(style::count_font()));
            ui.label(egui::RichText::new("张命中").font(style::side_font()));
        });
        group_rule(ui);

        // 类别
        if section(ui, "类别", self.filter.category != CategoryFilter::All) {
            self.filter.category = CategoryFilter::All;
        }
        ui.horizontal_wrapped(|ui| {
            for cat in CategoryFilter::ALL {
                let selected = self.filter.category == cat;
                if seg_btn(
                    ui,
                    Id::unique(("pill", "cat", cat.label())),
                    cat.label(),
                    selected,
                )
                .clicked()
                {
                    self.filter.category = cat;
                }
            }
        });
        group_rule(ui);

        // 兵种（需求方 2026-12-10）：2 列排布——第一列 步兵 / 坦克 / 火炮，第二列 战斗机 / 轰炸机；
        // 未来新增兵种按列序接在后。
        if section(ui, "兵种", !self.filter.branches.is_empty()) {
            self.filter.branches.clear();
        }
        let opts = self.branch_opts.clone();
        const BRANCH_ORDER: [&str; 5] = [
            "步兵单位",
            "战斗机单位",
            "坦克单位",
            "轰炸机单位",
            "火炮单位",
        ];
        let mut ordered: Vec<_> = BRANCH_ORDER
            .iter()
            .filter_map(|p| opts.iter().find(|(_, f)| f == p))
            .cloned()
            .collect();
        for o in &opts {
            if !ordered.iter().any(|(_, f)| f == &o.1) {
                ordered.push(o.clone());
            }
        }
        // T96 返工：样式换套装行模样（无框文本行、计数右贴；需求方拍板），列序保持今早 2 列。
        let branch_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_branch")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, (label, full)) in ordered.iter().enumerate() {
                    let n =
                        self.facet_count(entries, Dim::Branch, |e| e.card_type() == full.as_str());
                    let selected = self.filter.branches.contains(full);
                    if series_row(
                        ui,
                        Id::unique(("pill", "branch", full)),
                        branch_cell_w,
                        label,
                        n,
                        selected,
                        None,
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.branches.remove(full);
                        } else {
                            self.filter.branches.insert(full.clone());
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 费用柱状图
        if section(ui, "费用", !self.filter.costs.is_empty()) {
            self.filter.costs.clear();
        }
        let opts = self.cost_opts.clone();
        self.histogram(ui, entries, &opts);
        group_rule(ui);

        // 国家（C11 / T19：主国 5 + 盟国 5 各一行 5 列，中立独占一行；DIY 国家随 M9 数据源
        // 从第 4 行起接—— NationGrid 行布局由调用方给，不写死）。图标走 kz-media 后台解码。
        // T35：编辑器用 `nation_rows` 覆盖成主/盟/中立一行（决策 #81）。
        if section(ui, "国家", !self.filter.nations.is_empty()) {
            self.filter.nations.clear();
        }
        // facet 计数先算进局部表、选中集克隆：count/selected 持局部借用，
        // on_toggle 才能拿到 &mut self.filter（借位互不交叠）。
        let rows = self.nation_rows.clone().unwrap_or_else(|| {
            vec![
                NationRow {
                    nations: vec![
                        Nation::Germany,
                        Nation::UnitedKingdom,
                        Nation::Japan,
                        Nation::SovietUnion,
                        Nation::UnitedStates,
                    ],
                    wide: false,
                    locked: false,
                },
                NationRow {
                    nations: vec![
                        Nation::France,
                        Nation::Italy,
                        Nation::Poland,
                        Nation::Finland,
                        Nation::Anzac,
                    ],
                    wide: false,
                    locked: false,
                },
                NationRow {
                    nations: vec![Nation::Neutral],
                    wide: true,
                    locked: false,
                },
            ]
        });
        let nations_all: Vec<Nation> = rows
            .iter()
            .flat_map(|r| r.nations.iter().copied())
            .collect();
        let counts: std::collections::HashMap<Nation, usize> = nations_all
            .iter()
            .map(|&n| {
                (
                    n,
                    self.facet_count(entries, Dim::Nation, |e| e.nation() == n),
                )
            })
            .collect();
        let selected = self.filter.nations.clone();
        NationGrid {
            cell_h: crate::widgets::nation_grid::CELL_H,
            show_count: true,
            rows,
            selected: &selected,
            count: &|n| counts.get(&n).copied().unwrap_or(0),
            tag: &|_| None,
        }
        .show(ui, media, icon_dir, &mut |n| {
            if self.filter.nations.contains(&n) {
                self.filter.nations.remove(&n);
            } else {
                self.filter.nations.insert(n);
            }
        });
        group_rule(ui);

        // 稀有度（需求方 2026-12-10）：2 行 2 列——第一列 金卡 / 银卡，第二列 铜卡 / 铁卡。
        if section(ui, "稀有度", !self.filter.rarities.is_empty()) {
            self.filter.rarities.clear();
        }
        // T96 返工：样式换套装行模样（无框行 + 色点 + 计数右贴；需求方拍板），列序保持今早 2 列。
        let rarities = [Rarity::Gold, Rarity::Iron, Rarity::Silver, Rarity::Bronze];
        let rarity_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_rarity")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, r) in rarities.into_iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Rarity, |e| e.rarity() == r);
                    let selected = self.filter.rarities.contains(&r);
                    if series_row(
                        ui,
                        Id::unique(("pill", "rarity", rarity_label(r))),
                        rarity_cell_w,
                        rarity_label(r),
                        n,
                        selected,
                        rarity_dot(r),
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.rarities.remove(&r);
                        } else {
                            self.filter.rarities.insert(r);
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 套装（需求方 2026-12-10）：2 列排布、正式系列按推出时间新 → 旧。
        // 样机口径（需求方拍板按图）：衍生物 / 中立不进套装组——它们在关系 / 国家组仍可筛。
        if section(ui, "套装", !self.filter.series.is_empty()) {
            self.filter.series.clear();
        }
        let mut opts = self.series_opts.clone();
        sort_series_newest_first(&mut opts);
        opts.retain(|s| s != "衍生物" && s != "中立");
        let cell_w = (ui.available_width() - 8.0) / 2.0; // setlist 列距 8
        egui::Grid::new("kz_series")
            .num_columns(2)
            .spacing([8.0, 2.0]) // 样机 `.kz-setlist { gap: 2px 8px }`
            .show(ui, |ui| {
                for (i, s) in opts.iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Series, |e| e.series() == s.as_str());
                    let selected = self.filter.series.contains(s);
                    if series_row(
                        ui,
                        Id::unique(("pill", "series", s)),
                        cell_w,
                        s,
                        n,
                        selected,
                        None,
                        i == 0, // 推出时间最新（排序首位）→「最新」标
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.series.remove(s);
                        } else {
                            self.filter.series.insert(s.clone());
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 现役状态（决策 #33：活跃/预备均可构筑，仅作筛选项）。组名 / 语义 / 多选逻辑不动；
        // 皮 = 样机分段钮（kz-tg，无计数——样机口径）。
        if section(ui, "现役状态", !self.filter.status.is_empty()) {
            self.filter.status.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["活跃", "预备"] {
                let selected = self.filter.status.contains(key);
                if seg_btn(ui, Id::unique(("pill", "status", key)), key, selected).clicked() {
                    if selected {
                        self.filter.status.remove(key);
                    } else {
                        self.filter.status.insert(key.to_owned());
                    }
                }
            }
        });
        group_rule(ui);

        // 卡池。同上：结构不动，皮 = 分段钮。
        if section(ui, "卡池", !self.filter.pools.is_empty()) {
            self.filter.pools.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["可构筑", "老兵", "衍生物"] {
                let selected = self.filter.pools.contains(key);
                if seg_btn(ui, Id::unique(("pill", "pool", key)), key, selected).clicked() {
                    if selected {
                        self.filter.pools.remove(key);
                    } else {
                        self.filter.pools.insert(key.to_owned());
                    }
                }
            }
        });
        group_rule(ui);

        // 关系（C10：从属 / 老兵 / 衍生物——mirror 旧库 RELATION_ORDER，T16 步骤 6）。
        // 皮 = 套装行模样（T96 返工：需求方拍板「做 A2 模样的替换」= 左侧栏第 2 条的套装模样）。
        if section(ui, "关系", !self.filter.relations.is_empty()) {
            self.filter.relations.clear();
        }
        let rel_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_relation")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, label) in RELATION_LABELS.into_iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Relation, |e| match e {
                        CardEntry::Official(c) => has_relation_flag(c, label),
                        CardEntry::Diy(_) => false,
                    });
                    let selected = self.filter.relations.contains(label);
                    if series_row(
                        ui,
                        Id::unique(("pill", "rel", label)),
                        rel_cell_w,
                        label,
                        n,
                        selected,
                        None,
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.relations.remove(label);
                        } else {
                            self.filter.relations.insert((*label).to_owned());
                        }
                    }
                    // 与兵种/稀有度/套装同款：偶数序换行（尾行由 Grid 收尾——不写 end_row
                    // 时所有格子挤进第 1 行、超出 num_columns 的格子不可见，bottom2 实拍抓到）。
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);
    }

    fn histogram(&mut self, ui: &mut egui::Ui, entries: &[CardEntry<'_>], opts: &[u8]) {
        let counts: Vec<(u8, usize)> = opts
            .iter()
            .map(|&k| {
                (
                    k,
                    self.facet_count(entries, Dim::Cost, |e| cost_bucket(e.cost()) == Some(k)),
                )
            })
            .collect();
        let max = counts.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
        const COL_W: f32 = 26.0;
        const BAR_AREA: f32 = 24.0;
        /// 柱色 rgba(0,0,0,.2)（样机 `.kz-fbar i`）。
        const BAR_COLOR: egui::Color32 = egui::Color32::from_black_alpha(51);
        // 需求方 2026-12-10：费用 = 2 行 6 列（现数据 12 桶正好；未来新桶自动落到第 3 行）。
        // 不用 Grid：其列宽吃 interact_size.x（默认 40）下限，6 列超出侧栏会裁掉末列——
        // 用 horizontal 行 + chunks(6)，间距改在行闭包内不外泄。
        for chunk in counts.chunks(6) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (cost, n) in chunk {
                    let selected = self.filter.costs.contains(cost);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(COL_W, BAR_AREA + 32.0), Sense::click());
                    let painter = ui.painter_at(rect);
                    // 柱（样机 `.kz-fbar`）：宽 18、底对齐、高度∝计数；选中 = ink。
                    let bar_h = if *n > 0 {
                        3.0 + (BAR_AREA - 3.0) * (*n as f32 / max as f32)
                    } else {
                        0.0
                    };
                    let bar = egui::Rect::from_min_size(
                        egui::pos2(rect.center().x - 9.0, rect.top() + BAR_AREA - bar_h),
                        Vec2::new(18.0, bar_h),
                    );
                    painter.rect_filled(bar, 0.0, if selected { style::INK } else { BAR_COLOR });
                    // 标注顺序 = 需求方 2026-12-10 拍板「按图」：费用在上（选中加粗 ink）、
                    // 张数在下（10px 小字）——样机 `.kz-fbar` 的 `<b>费用</b><small>张数</small>`。
                    painter.text(
                        egui::pos2(rect.center().x, rect.top() + BAR_AREA + 8.0),
                        Align2::CENTER_CENTER,
                        if *cost == kz_core::COST_BUCKET_MAX {
                            "12+".to_owned()
                        } else {
                            cost.to_string()
                        },
                        if selected {
                            style::side_font_strong()
                        } else {
                            style::side_font()
                        },
                        if selected { style::INK } else { style::DIM },
                    );
                    painter.text(
                        egui::pos2(rect.center().x, rect.top() + BAR_AREA + 24.0),
                        Align2::CENTER_CENTER,
                        n.to_string(),
                        style::label_xs(),
                        style::DIM,
                    );
                    if resp.clicked() {
                        if selected {
                            self.filter.costs.remove(cost);
                        } else {
                            self.filter.costs.insert(*cost);
                        }
                    }
                }
            });
        }
    }

    // ---------- chips + 内容区（视图分发） ----------

    fn active_chips(&self) -> Vec<(Dim, String, String)> {
        let f = &self.filter;
        let mut chips = Vec::new();
        if !f.search.is_empty() {
            let v = f.search.clone();
            chips.push((Dim::Search, format!("搜索 {v}"), v));
        }
        if f.category != CategoryFilter::All {
            chips.push((
                Dim::Category,
                format!("类别 {}", f.category.label()),
                String::new(),
            ));
        }
        for b in &f.branches {
            chips.push((
                Dim::Branch,
                format!("兵种 {}", b.trim_end_matches("单位")),
                b.clone(),
            ));
        }
        for c in &f.costs {
            let label = if *c == kz_core::COST_BUCKET_MAX {
                "12+".to_owned()
            } else {
                c.to_string()
            };
            chips.push((Dim::Cost, format!("费用 {label}"), c.to_string()));
        }
        for n in &f.nations {
            chips.push((
                Dim::Nation,
                format!("国家 {}", nation_label(*n)),
                nation_label(*n).to_owned(),
            ));
        }
        for r in &f.rarities {
            chips.push((
                Dim::Rarity,
                format!("稀有度 {}", rarity_label(*r)),
                rarity_label(*r).to_owned(),
            ));
        }
        for s in &f.series {
            chips.push((Dim::Series, format!("套装 {s}"), s.clone()));
        }
        for s in &f.status {
            chips.push((Dim::Status, format!("现役 {s}"), s.clone()));
        }
        for s in &f.pools {
            chips.push((Dim::Pool, format!("卡池 {s}"), s.clone()));
        }
        for s in &f.relations {
            chips.push((Dim::Relation, format!("关系 {s}"), s.clone()));
        }
        chips
    }

    /// 当前筛选命中（排序后，条目域）。grid / list 两个视图共用同一份结果（只换渲染）。
    fn hits(&self, entries: &[CardEntry<'_>]) -> Vec<usize> {
        let mut hits: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.filter.matches_entry(e))
            .map(|(i, _)| i)
            .collect();
        sort_entry_hits(entries, &mut hits, self.sort);
        hits
    }

    /// 中央内容：chips 行 + 空态 + 视图分发（M-08：视图 / 模式切换后内容区淡入）。
    fn content(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
        entries: &[CardEntry<'_>],
    ) {
        // M-08（T17 起）：视图 / 模式切换后内容区淡入（小档 180ms cubic_out）。手动时间插值——
        // 坑 #19：换盐动画 id 直达目标值会整段跳切；子 Ui 继承 painter opacity
        // （egui 0.38 Ui::new_child 克隆父 painter），ScrollArea 内容一并淡入。可打断：再切一次即重启。
        let ctx = ui.ctx();
        let elapsed = (ctx.time() - self.content_switched_at) as f32;
        let t = (elapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(t));

        // DIY 空态（产品文档 14 / T18 步骤 3）：DIY 模式且库为空 → 空态 + 去 DIY 编辑器入口。
        if self.mode == CardMode::Diy && entries.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("DIY 库为空").color(style::MUTED));
                ui.label(
                    egui::RichText::new("做出第一张 DIY 卡后，它会出现在这里").color(style::MUTED2),
                );
                ui.add_space(8.0);
                if ui.button("去 DIY 编辑器").clicked() {
                    self.requested_page = Some(Page::Diy);
                }
            });
            return;
        }

        let hits = self.hits(entries);

        // chips 行
        let chips = self.active_chips();
        if !chips.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (dim, label, value) in &chips {
                    if chip(ui, label).clicked() {
                        self.filter.remove_value(*dim, value);
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("清空全部")
                                .color(style::MUTED)
                                .font(style::label()),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.filter.clear();
                }
            });
            ui.add_space(2.0);
        }

        if hits.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("没有匹配的卡牌").color(style::MUTED));
                if ui.button("清空筛选与搜索").clicked() {
                    self.filter.clear();
                }
            });
            return;
        }

        match self.view {
            CardView::Grid => self.grid_view(ui, data, media, entries, &hits),
            CardView::List => self.list_view(ui, data, media, entries, &hits),
        }
    }

    /// 候选瓦片状态（编辑器；卡牌库 None = 不画角标、点击仍是选中）。
    fn entry_add(&self, data: &OfficialData, entry: &CardEntry<'_>) -> Option<TileAdd> {
        let ctx = self.deck_add.as_ref()?;
        let count = ctx.deck.card_count(entry.id());
        Some(TileAdd {
            count,
            blocked: kz_core::deck::can_add_entry(entry, &ctx.deck, data, count).err(),
            dim: self.limit_mode,
        })
    }

    fn request_add(&mut self, id: &str) {
        if let Some(ctx) = self.deck_add.as_mut() {
            ctx.add = Some(id.to_owned());
        }
    }

    /// 卡片网格视图（原有渲染；条目域，hits 由 content 传入）。
    fn grid_view(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
        entries: &[CardEntry<'_>],
        hits: &[usize],
    ) {
        // 页面行数（需求方 2026-12-10）：n = 完全可读行数。尺寸公式 = grid_layout
        // （与首页卡牌墙共用，函数注释有完整口径）。编辑器 `grid_cols_max` 走列数优先
        // 口径（2–max 列，决策 #83），行数由可视高反推（只影响末行露出渐变）。
        let budget_h = ui.available_height();
        let avail_w = ui.available_width();
        let (tile_w, cols) = if let Some(max_cols) = self.grid_cols_max {
            let cols = (((avail_w + GAP) / (GRID_MIN_TILE_W + GAP)).floor() as usize)
                .clamp(2, max_cols.max(2));
            let tile_w = ((avail_w - (cols as f32 + 1.0) * GAP) / cols as f32).max(40.0);
            (tile_w, cols)
        } else {
            grid_layout(budget_h, avail_w, self.rows.clamp(1, 6) as f32)
        };
        let row_h = tile_w * IMG_RATIO + GAP;
        let rows_n = if self.grid_cols_max.is_some() {
            (budget_h / row_h).max(1.0)
        } else {
            self.rows.clamp(1, 6) as f32
        };
        let total_rows = hits.len().div_ceil(cols);

        // T91：全局搜索点选 → 滚动到目标卡所在行（用后即清）。
        let mut scroll_row: Option<usize> = None;
        if let Some(id) = self.scroll_to_id.as_deref() {
            if let Some(pos) = hits.iter().position(|&i| entries[i].id() == id) {
                scroll_row = Some(pos / cols);
            }
            self.scroll_to_id = None;
        }

        let mut clicked: Option<String> = None;
        // T21：选中卡瓦片 rect（放大动效起点，滚出视野 = None → M-06 兜底）。
        let mut sel_rect: Option<Rect> = None;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if let Some(r) = scroll_row {
            area = area.scroll_offset(vec2(0.0, r as f32 * row_h));
        }
        let out = area.show_rows(ui, row_h, total_rows, |ui, row_range| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for row in row_range {
                // 顶对齐（horizontal 默认垂直居中，行内元素高度不同会让列间基准错位）
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    let start = row * cols;
                    let end = (start + cols).min(hits.len());
                    for &idx in &hits[start..end] {
                        let add = self.entry_add(data, &entries[idx]);
                        let draggable = self.deck_add.as_ref().is_some_and(|c| c.drag)
                            && add.as_ref().is_some_and(|a| a.blocked.is_none());
                        let payload = draggable.then(|| DragCard {
                            card_id: entries[idx].id().to_owned(),
                            from_list: false,
                        });
                        let (id, crect, was_clicked) = tile(
                            ui,
                            media,
                            &entries[idx],
                            &self.selected,
                            tile_w,
                            add.as_ref(),
                            payload.as_ref(),
                        );
                        if self.selected.as_deref() == Some(id.as_str()) {
                            sel_rect = Some(crect);
                        }
                        if was_clicked {
                            if self.deck_add.is_some() {
                                self.request_add(&id);
                            } else {
                                clicked = Some(id);
                            }
                        }
                    }
                });
            }
        });
        self.selected_tile_rect = sel_rect;

        // 末行下渐变：透明 → 纸底，盖在露出行顶部之上（提示下方还有卡）。
        let peek = (budget_h - rows_n * row_h)
            .clamp(0.0, tile_w * IMG_RATIO * 0.45)
            .min(out.inner_rect.height() * 0.5);
        if peek > 4.0 {
            let rect = out.inner_rect;
            let top = rect.bottom() - peek;
            let mut m = egui::Mesh::default();
            let fade = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 0);
            m.colored_vertex(egui::pos2(rect.left(), top), fade);
            m.colored_vertex(egui::pos2(rect.right(), top), fade);
            m.colored_vertex(egui::pos2(rect.right(), rect.bottom()), style::BG);
            m.colored_vertex(egui::pos2(rect.left(), rect.bottom()), style::BG);
            let v = m.vertices.len() as u32;
            m.add_triangle(v - 4, v - 3, v - 2);
            m.add_triangle(v - 4, v - 2, v - 1);
            ui.painter().add(egui::Shape::Mesh(m.into()));
        }

        if clicked.is_some() {
            self.selected = clicked;
        }
    }

    /// 列表视图（T17，C15；需求方 2026-12-10 返工双形式）：
    /// 舒展 = 表头（第 0 行，随内容滚动——旧版 .kz-live-rows 同构）+ 8 列可收表格；
    /// 紧凑 = 无表头三列（图 / K / 名称，池标记行置名称下方）。
    /// 「页面列数」∈[1,4] 把列表并排铺 c 份（每份独立按自身列宽收列）；只画可见行。
    fn list_view(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
        entries: &[CardEntry<'_>],
        hits: &[usize],
    ) {
        let cols_n = self.list_cols.clamp(1, LIST_TILED_COLS_MAX);
        let header_rows = usize::from(self.list_form == ListForm::Spacious);

        // T91：全局搜索点选 → 滚动到目标卡所在可视行（用后即清）。
        let mut scroll_row: Option<usize> = None;
        if let Some(id) = self.scroll_to_id.as_deref() {
            if let Some(pos) = hits.iter().position(|&i| entries[i].id() == id) {
                scroll_row = Some(header_rows + pos / cols_n);
            }
            self.scroll_to_id = None;
        }
        let total_rows = header_rows + hits.len().div_ceil(cols_n);

        let mut clicked: Option<String> = None;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if let Some(r) = scroll_row {
            area = area.scroll_offset(vec2(0.0, r as f32 * LIST_ROW_H));
        }
        area.show_rows(ui, LIST_ROW_H, total_rows, |ui, row_range| {
            // 行高已含间距（LIST_ROW_GAP_V）；egui 默认 item_spacing 会再叠加 6px，
            // 并列列也会被水平间距推开——清零，列距由 cell_w 显式分配（同网格视图做法）。
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let avail = ui.available_width();
            let cell_w =
                (avail - (cols_n - 1) as f32 * GAP).max(COMPACT_CELL_MIN_W) / cols_n as f32;
            // 编辑器：右侧让出 20px 角标槽（「+」/ 张数），列宽按让位后的宽度收列。
            let text_w = cell_w
                - if self.deck_add.is_some() {
                    ADD_SLOT
                } else {
                    0.0
                };
            for row in row_range {
                // 顶对齐（同网格：行内元素高度不同会让列间基准错位）
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    if row < header_rows {
                        // 舒展：表头（每列一份，按各自列宽收起）；紧凑无表头。
                        let layout = list_layout(&visible_cols(text_w), text_w);
                        for _ in 0..cols_n {
                            list_header_row(ui, &layout, text_w);
                        }
                        return;
                    }
                    let start = (row - header_rows) * cols_n;
                    // 舒展的列布局每可视行算一次（cell_w 恒定，收列结果一致）。
                    let spacious = match self.list_form {
                        ListForm::Spacious => Some(list_layout(&visible_cols(text_w), text_w)),
                        ListForm::Compact => None,
                    };
                    for col in 0..cols_n {
                        let Some(&hi) = hits.get(start + col) else {
                            break; // 末行不满：空位不画
                        };
                        let add = self.entry_add(data, &entries[hi]);
                        let draggable = self.deck_add.as_ref().is_some_and(|c| c.drag)
                            && add.as_ref().is_some_and(|a| a.blocked.is_none());
                        let payload = draggable.then(|| DragCard {
                            card_id: entries[hi].id().to_owned(),
                            from_list: false,
                        });
                        let clicked_id = if let Some(layout) = &spacious {
                            list_row(
                                ui,
                                media,
                                &entries[hi],
                                &self.selected,
                                layout,
                                cell_w,
                                add.as_ref(),
                                payload.as_ref(),
                            )
                        } else {
                            compact_row(
                                ui,
                                media,
                                &entries[hi],
                                &self.selected,
                                cell_w,
                                add.as_ref(),
                                payload.as_ref(),
                            )
                        };
                        if let Some(id) = clicked_id {
                            if self.deck_add.is_some() {
                                self.request_add(&id);
                            } else {
                                clicked = Some(id);
                            }
                        }
                    }
                });
            }
        });
        if clicked.is_some() {
            self.selected = clicked;
        }
    }

    // ---------- 右详情面板 ----------

    fn detail_panel(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
    ) -> bool {
        let mut close = false;
        let Some(id) = self.selected.clone() else {
            return false;
        };
        let Some(card) = data.card(&id) else {
            return false;
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("×").color(style::MUTED)).frame(false)) // × 非 ✕：字体无 U+2715
                .clicked()
            {
                close = true;
            }
        });
        // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
        // ✕ 与面板本体即时出现，关闭直接消失不淡出。
        let dctx = ui.ctx().clone();
        let delapsed = (dctx.time() - self.detail_switched_at) as f32;
        let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if dt < 1.0 {
            dctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
        // 内容超下缘可滚（T20 挂账项）：✕ 固定在滚动区外，其余（图 → 动作按钮）在
        // 自绘滚动区内（T96 返工二：egui ScrollArea Panel 内滚轮失效——坑 #29）。
        let mut right_off = self.right_scroll;
        scroll_region(
            ui,
            Id::unique(("scroll", "detail")),
            &mut right_off,
            false,
            false,
            |ui| {
                // 卡图（T96 返工：右栏收窄到 253 后图框撑满面板——需求方「放大卡图比例」；
                // 返工二修 box_h 系数：÷IMG_RATIO 写反致框 163 高、图只占灰块一半——实拍定位）：
                // 宽 = 面板宽 − 左右留白 12×2，高按卡图比例正推（229×322），图 contain 后
                // 左右上下恰满灰块；极窄窗口按可用宽收容器宽防溢出；未加载 = 灰底占位。
                let box_w = (style::SIDE_DETAIL_W - 24.0).min(ui.available_width());
                let box_h = box_w * IMG_RATIO;
                let rect = ui
                    .vertical_centered(|ui| {
                        ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover())
                            .0
                    })
                    .inner;
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, style::SURFACE2);
                if let Some(tex) = media.grid_texture(&id, &card.image_rel) {
                    let tex_size = tex.resolution_vec2();
                    let scale = (rect.width() / tex_size.x).min(rect.height() / tex_size.y);
                    let draw = tex_size * scale;
                    let pos = rect.center() - draw * 0.5;
                    painter.image(
                        tex.id(),
                        egui::Rect::from_min_size(pos, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
                // C16：右下「放大」黑底小按钮（T21 放大浮层入口；起点 = 网格瓦片 rect，滚出视野
                // 则 M-06 兜底）。必须画在图**之后**——图 fit 后盖满 rect，先画会被盖住。
                let zoom_btn = Rect::from_min_size(
                    egui::pos2(rect.right() - 64.0, rect.bottom() - 32.0),
                    vec2(58.0, 26.0),
                );
                if ui.allocate_rect(zoom_btn, Sense::click()).clicked() {
                    self.zoom = Some(Overlay::open(self.selected_tile_rect, dctx.time()));
                }
                let zpainter = ui.painter_at(zoom_btn);
                zpainter.rect_filled(zoom_btn, 0.0, style::INK);
                zpainter.text(
                    zoom_btn.center(),
                    Align2::CENTER_CENTER,
                    "放大",
                    style::label(),
                    style::ON_INK,
                );
                ui.add_space(8.0);
                // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
                // ✕ 与面板本体即时出现，关闭直接消失不淡出。
                let dctx = ui.ctx();
                let delapsed = (dctx.time() - self.detail_switched_at) as f32;
                let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
                if dt < 1.0 {
                    dctx.request_repaint();
                }
                ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} · {} · {}",
                            nation_label(card.nation),
                            card.card_type.trim_end_matches("单位"),
                            card.series,
                            rarity_label(card.rarity)
                        ))
                        .color(style::DIM),
                    );
                    // 卡名 16px 粗（样机 `.kz-detail h2`）。
                    ui.label(egui::RichText::new(&card.name).font(style::detail_name_font()));
                    // 英文名（C18 / 验收 24：中英文名齐全）。
                    ui.label(
                        egui::RichText::new(&card.english)
                            .font(style::label_small())
                            .color(style::MUTED2),
                    );
                    // 正文（样机 `.kz-text`：居中、max-width 232）。
                    let text_galley = ui.painter().layout(
                        card.text_flat.clone(),
                        style::label(),
                        style::INK2,
                        232.0,
                    );
                    let (trect, _) = ui.allocate_exact_size(text_galley.size(), Sense::hover());
                    ui.painter()
                        .galley(trect.left_top(), text_galley, style::INK2);
                });
                // 关键词行（任务卡 T20 步骤 2）。
                if !card.keywords.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(card.keywords.join(" · "))
                                .font(style::label_small())
                                .color(style::MUTED),
                        );
                    });
                }
                ui.add_space(10.0);

                // 属性两列表（费用/攻击、防御/行动、导入码/卡池），每行 1px 底线。
                let attrs: [(&str, String, &str, String); 3] = [
                    ("费用", opt_str(card.cost), "攻击", opt_str(card.attack)),
                    (
                        "防御",
                        opt_str(card.defense),
                        "行动",
                        opt_str(card.action_cost),
                    ),
                    (
                        "导入码",
                        card.import_code.clone().unwrap_or_else(|| "—".into()),
                        "卡池",
                        card.pool.clone(),
                    ),
                ];
                // 手写两列（样机 02：标签左对齐 + 值贴列右缘，行底 1px 细线）。
                // 不用 Grid：列宽吃 interact_size 下限、且旧「horizontal 嵌 RTL」写法
                // 实测值叠回长标签（「导入码 9s」重叠，R4 放大复核发现——坑 #22 同族）。
                // 列距 20 / 行高 28 紧排（样机 `.kz-stats` gap 0 20、行高 28）。
                let pair_w = (ui.available_width() - style::ATTR_GAP) / 2.0;
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (l1, v1, l2, v2) in &attrs {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::ATTR_GAP;
                            attr_pair(ui, pair_w, l1, v1);
                            attr_pair(ui, pair_w, l2, v2);
                        });
                    }
                });
                // 复制导入码（任务卡 T20 步骤 4 / 验收 26）：egui 自带剪贴板。
                if let Some(code) = &card.import_code {
                    ui.vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("复制导入码")
                                        .color(style::MUTED)
                                        .font(style::label()),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(code.clone());
                            self.notice = Some((
                                crate::widgets::toast::Kind::Success,
                                "导入码已复制".to_owned(),
                            ));
                        }
                    });
                }
                // 关联卡（任务卡 T20 步骤 3 / 验收 25）：入边 + 出边去重，角色按对方卡类别标注；
                // 点一张 → 网格选中并滚动定位（列表视图同样生效）。
                let mut related: Vec<(&str, &'static str)> = Vec::new();
                for (rid, _) in card.from_relations.iter().chain(card.to_relations.iter()) {
                    if related.iter().any(|(id, _)| *id == rid.as_str()) {
                        continue;
                    }
                    if let Some(rc) = data.card(rid) {
                        let tag = match rc.category {
                            Category::Veteran => "老兵",
                            Category::Derivative => "衍生物",
                            Category::Official => "基础",
                        };
                        related.push((rid.as_str(), tag));
                    }
                }
                if !related.is_empty() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("关联卡").font(style::label_strong()));
                    for (rid, tag) in &related {
                        if let Some(rc) = data.card(rid) {
                            // relrow（样机 `.kz-relrow`）：行高 36、缩略图 28 高 contain、名称居左
                            // 角色灰字右贴、行底 hair 线、hover 灰底。整行可点跳转 + 滚动定位。
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36.0),
                                egui::Sense::click(),
                            );
                            let p = ui.painter_at(rect);
                            if resp.hovered() {
                                p.rect_filled(rect, 0.0, style::SURFACE2);
                            }
                            pixel::line(
                                &p,
                                [rect.left_bottom(), rect.right_bottom()],
                                Stroke::new(1.0, style::HAIR),
                            );
                            let cy = rect.center().y;
                            const REL_IMG_H: f32 = 28.0;
                            if let Some(tex) = media.grid_texture(rid, &rc.image_rel) {
                                let ts = tex.resolution_vec2();
                                let scale = (REL_IMG_H / ts.y).min(1.0);
                                let draw = ts * scale;
                                let pos = pos2(rect.left() + 2.0 + draw.x * 0.5, cy) - draw * 0.5;
                                p.image(
                                    tex.id(),
                                    egui::Rect::from_min_size(pos, draw),
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    style::BG,
                                );
                            } else {
                                let r = egui::Rect::from_center_size(
                                    pos2(rect.left() + 2.0 + REL_IMG_H * IMG_RATIO * 0.5, cy),
                                    vec2(REL_IMG_H * IMG_RATIO, REL_IMG_H),
                                );
                                p.rect_filled(r, 0.0, style::SURFACE2);
                            }
                            // 名称超长由 painter_at 裁剪兜底（不越行；卡名实测均远短于可用宽）。
                            p.text(
                                pos2(rect.left() + 32.0, cy),
                                Align2::LEFT_CENTER,
                                &rc.official_name,
                                style::label(),
                                style::INK,
                            );
                            p.text(
                                pos2(rect.right() - 2.0, cy),
                                Align2::RIGHT_CENTER,
                                tag,
                                style::label(),
                                style::DIM,
                            );
                            if resp.clicked() {
                                self.selected = Some((*rid).to_owned());
                                self.scroll_to_id = Some((*rid).to_owned());
                            }
                        }
                    }
                }
                ui.add_space(12.0);
                let join = egui::Button::new(
                    egui::RichText::new("加入卡组")
                        .color(style::ON_INK)
                        .font(style::label()),
                )
                .fill(style::INK);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 28.0), join)
                    .clicked()
                {
                    self.requested_join = true; // App 层开加入浮层（T31）
                }
                // 送入白板（1px ink 描边钮；T96 返工：宽度整宽对齐「加入卡组」——需求方）。
                let send = egui::Button::new(
                    egui::RichText::new("送入白板")
                        .color(style::INK)
                        .font(style::label()),
                )
                .fill(style::BG)
                // egui 内部绘制：宽度物理像素化（决策 #79，同 top_bar 下拉框）。
                .stroke(Stroke::new(
                    pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
                    style::INK,
                ));
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 28.0), send)
                    .clicked()
                {
                    self.notice = Some((
                        crate::widgets::toast::Kind::Warn,
                        "送入白板——后续里程碑接入".to_owned(),
                    ));
                }
            },
        );
        self.right_scroll = right_off;

        close
    }
}

// ---------- 组件 ----------

/// 侧栏收窄下限 = 200：①「卡片 / 列表 / 限制」行（≈147）+ 左右内边距 24 不溢出；
/// ②编辑器右清单的卡名列还有 ~44px（缩略 28 + 费用槽 22 + 数量区 ≈60 + 留白）。
pub(crate) const SIDE_MIN_W: f32 = 200.0;
/// 中间区最小宽（编辑器 2 列候选 / 卡牌库 2 列瓦片）。
pub(crate) const CONTENT_MIN_W: f32 = 220.0;

/// 响应式侧栏布局（需求方 2026-12-14：极限窄窗两侧栏不许叠在一起）：
/// ①够放「两栏 + 中间最小」时，两栏**按可用宽一起收窄**（上限 = 标准 253，下限 171）；
/// ②窄到下限也放不下时，**右栏收起**（编辑器 = 清单、卡牌库 = 详情），左栏回到标准宽（最多占一半）。
/// 返回 `(侧栏宽, 右栏是否显示)`——两页同源，避免各算各的。
pub(crate) fn side_layout(avail_w: f32) -> (f32, bool) {
    let fitted = ((avail_w - CONTENT_MIN_W) / 2.0).floor();
    if fitted >= SIDE_MIN_W {
        (fitted.min(style::SIDE_FILTER_W), true)
    } else {
        let left = style::SIDE_FILTER_W.min((avail_w * 0.5).max(SIDE_MIN_W));
        (left, false)
    }
}

/// 自绘滚动区（T96 返工二）：egui 0.38 `ScrollArea` 在 Panel 内滚轮实测失效
/// （四路滚动通道全数落空——坑 #29：wheel 消费被指针悬停门控、滚动动画按距离计时、
/// offset 记账不进布局）。自绘 = 视口裁剪 + 滚轮/拖把直接改偏移，全确定性数学：
/// 无状态机、无动画、当帧钳制。`pin_bottom`（取证 bottom: 用）= 恒钳到底。
pub(crate) fn scroll_region(
    ui: &mut egui::Ui,
    id: Id,
    offset: &mut f32,
    pin_bottom: bool,
    bar_left: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let viewport = ui.available_rect_before_wrap();
    // 内容 Ui：原点上移 offset、垂直不封顶（同 egui ScrollArea::begin 的做法）。
    let mut content_max = viewport;
    content_max.min.y -= *offset;
    content_max.max.y = f32::INFINITY;
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .ui_stack_info(egui::UiStackInfo::new(egui::UiKind::ScrollArea))
            .max_rect(content_max),
    );
    content.set_clip_rect(viewport);
    add_contents(&mut content);
    let content_h = content.min_rect().height().max(viewport.height());
    let max_off = (content_h - viewport.height()).max(0.0);

    // 滚轮：指针悬停在视口内才生效（与系统习惯一致）；本帧钳制，零动画。
    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
    let hovered = ui
        .input(|i| i.pointer.latest_pos())
        .is_some_and(|p| viewport.contains(p));
    if pin_bottom {
        *offset = max_off;
    } else if hovered && wheel != 0.0 {
        *offset = (*offset - wheel).clamp(0.0, max_off);
    }

    // 浮动滚动条：可滚且指针悬停/拖动时显示；拖把位移按内容/视口比映射。
    // 样式 = 中间卡牌排列区同款（egui 浮动条：纯黑块、直角、悬停加浓），不画轨道。
    if max_off > 0.0 {
        let bar = if bar_left {
            // 编辑器右清单：滑块放进面板内边距（面板边框线与行内容之间，需求方 2026-12-14），
            // 不再压住缩略图；拖动热区同块。
            Rect::from_min_max(
                pos2(viewport.left() - 8.0, viewport.top() + 2.0),
                pos2(viewport.left() - 2.0, viewport.bottom() - 2.0),
            )
        } else {
            Rect::from_min_max(
                pos2(viewport.right() - 10.0, viewport.top() + 2.0),
                pos2(viewport.right() - 2.0, viewport.bottom() - 2.0),
            )
        };
        let resp = ui.interact(bar, id, egui::Sense::click_and_drag());
        if hovered || resp.dragged() {
            let shown = (viewport.height() / content_h).clamp(0.08, 1.0);
            let handle_h = bar.height() * shown;
            let travel = bar.height() - handle_h;
            let handle = Rect::from_min_size(
                pos2(bar.left(), bar.top() + travel * (*offset / max_off)),
                vec2(bar.width(), handle_h),
            );
            // bar_left 的滑块在视口左侧（面板内边距里），painter 不能按视口裁剪。
            let p = if bar_left {
                ui.painter().clone()
            } else {
                ui.painter_at(viewport)
            };
            let alpha = if resp.hovered() || resp.dragged() {
                1.0
            } else {
                0.6
            };
            p.rect_filled(handle, 0.0, style::INK.gamma_multiply(alpha));
        }
        if resp.dragged() {
            let dy = ui.input(|i| i.pointer.delta().y);
            *offset = (*offset + dy * (content_h / viewport.height())).clamp(0.0, max_off);
        }
    }
}

/// 筛选组题（样机 `.kz-fg h4`）：粗题 + 「清除」**恒显**（灰字 hover 下划线；未激活时点了
/// 是空操作）。组块结构 = 本函数（上留白 + 题行 + 题下距）→ 组内容 → `group_rule()`（组底线）。
fn section(ui: &mut egui::Ui, title: &str, active: bool) -> bool {
    let mut cleared = false;
    ui.add_space(style::GROUP_PAD_V);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(style::side_font_strong()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let clear = ui.add(
                egui::Button::new(
                    egui::RichText::new("清除")
                        .color(style::DIM)
                        .font(style::side_font()),
                )
                .frame(false),
            );
            if clear.hovered() {
                underline(ui, &clear, style::INK);
            }
            if clear.clicked() && active {
                cleared = true;
            }
        });
    });
    ui.add_space(style::GROUP_TITLE_GAP);
    cleared
}

/// 组底 1px hair 分隔线（样机 `.kz-fg { border-bottom: 1px solid var(--hair) }`）。
/// 每组内容渲染完后调用一次（命中数块同样收线）。
fn group_rule(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, style::HAIR);
}

/// 分段钮（样机 `.kz-tg`）：22px 高（T96 返工压密）、无边框、hover 内底线、选中黑底白字。
/// 视图 / 模式 / 类别 / 现役状态 / 卡池 / 反选 / 列表形式 / 页面行数 / 页面列数用。
fn seg_btn(ui: &mut egui::Ui, id: Id, label: &str, selected: bool) -> egui::Response {
    let t = anim::toggle(ui.ctx(), id, selected, style::MOTION_MICRO);
    let font = style::side_font();
    let text_color = style::INK.lerp_to_gamma(style::ON_INK, t);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text_color);
    let w = galley.size().x + 24.0; // padding 0 12（样机 .kz-tg）
    let (rect, resp) = ui.allocate_exact_size(vec2(w, style::CHIP_H), egui::Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, style::BG.lerp_to_gamma(style::INK, t));
    if resp.hovered() && t < 1.0 {
        // hover = 内底 1px ink 线（样机 `box-shadow: inset 0 -1px 0 var(--ink)`）。
        let y = rect.bottom() - 1.0;
        pixel::line(
            &p,
            [pos2(rect.left() + 6.0, y), pos2(rect.right() - 6.0, y)],
            Stroke::new(1.0, anim::fade(style::INK, 1.0 - t)),
        );
    }
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    resp
}

/// 限制钮左右内边距（= 让色块与下一行 3 字母「DIY」钮同宽；见 [`limit_toggle`]）。
const LIMIT_PAD: f32 = 8.5;

/// 「正常 / 限制」切换钮（编辑器候选区）：与所在行「卡片 / 列表」同款无框钮，
/// 只保留特殊色——限制 = 黄底白字（默认，违规置灰），正常 = 白底黑字（取消置灰）；
/// 颜色随切换微档过渡，hover 底线同款。规则仍在点击时拦截——本钮只影响显示（决策 #90）。
fn limit_toggle(ui: &mut egui::Ui, limit: bool) -> egui::Response {
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("kz_limit_toggle"),
        limit,
        style::MOTION_MICRO,
    );
    let bg = style::BG.lerp_to_gamma(style::DECK_GOLD, t);
    let fg = style::INK.lerp_to_gamma(style::ON_INK, t);
    let label = if limit { "限制" } else { "正常" };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), style::side_font(), fg);
    // 内边距 8.5（同排 seg_btn 是 12）：色块宽度与下一行「DIY」钮等宽、左右对称罩住它
    //（需求方 2026-12-14；实测 46 → 39，与 DIY 盒 39 对齐）。
    let w = galley.size().x + LIMIT_PAD * 2.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, style::CHIP_H), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, bg);
    if resp.hovered() {
        let y = rect.bottom() - 1.0;
        pixel::line(
            &p,
            [pos2(rect.left() + 6.0, y), pos2(rect.right() - 6.0, y)],
            Stroke::new(1.0, fg),
        );
    }
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("正常/限制（当前{}）", if limit { "限制" } else { "正常" }),
        )
    });
    resp
}

/// 套装行（样机 `.kz-srow` + `.kz-setlist` 2 列网格）：无边框文本行、[色点] 名称左 +
/// 「最新」黑底小标（首行）+ 计数右贴 dim；hover 1px ink 框；选中黑底白字（标反白）。
/// T96 返工：兵种 / 稀有度 / 关系统一换此模样（需求方拍板「做 A2 模样的替换」）；
/// 稀有度色点随行（`.kz-dot` 9×9 四档黑白灰）。
#[allow(clippy::too_many_arguments)]
fn series_row(
    ui: &mut egui::Ui,
    id: Id,
    cell_w: f32,
    label: &str,
    count: usize,
    selected: bool,
    dot: Option<(Color32, Option<Color32>)>,
    is_new: bool,
) -> egui::Response {
    let t = anim::toggle(ui.ctx(), id, selected, style::MOTION_MICRO);
    let name_color = style::INK.lerp_to_gamma(style::ON_INK, t);
    let count_color = style::DIM.lerp_to_gamma(style::DIMW, t);
    let name_g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), style::side_font(), name_color);
    let count_g = ui
        .painter()
        .layout_no_wrap(count.to_string(), style::label_xs(), count_color);
    let (rect, resp) = ui.allocate_exact_size(vec2(cell_w, style::CHIP_H), egui::Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, style::BG.lerp_to_gamma(style::INK, t));
    if resp.hovered() && t < 1.0 {
        pixel::stroke_rect(
            &p,
            rect,
            Stroke::new(1.0, style::INK),
            egui::StrokeKind::Inside,
        );
    }
    let cy = rect.center().y;
    let mut name_x = rect.left() + 8.0;
    if let Some((fill, ring)) = dot {
        let c = pos2(name_x + 4.5, cy);
        p.circle_filled(c, 4.5, fill);
        if let Some(ring) = ring {
            p.circle_stroke(c, 4.5, Stroke::new(1.0, ring));
        }
        name_x += 9.0 + 5.0;
    }
    p.galley(
        pos2(name_x, rect.top() + (style::CHIP_H - name_g.size().y) * 0.5),
        name_g.clone(),
        name_color,
    );
    let x = name_x + name_g.size().x + 5.0;
    if is_new {
        // 「最新」标（样机 `.kz-srow em`：10px 黑底白字 padding 1px 4px；选中行反白——
        // 底 INK→BG、字 BG→INK，两处 lerp 方向相反，T96 实拍曾写同向致黑底黑字不可见）。
        let tag_g = ui.painter().layout_no_wrap(
            "最新".to_owned(),
            style::label_xs(),
            style::BG.lerp_to_gamma(style::INK, t),
        );
        let tag_rect = Rect::from_min_size(pos2(x, cy - 8.0), vec2(tag_g.size().x + 8.0, 16.0));
        p.rect_filled(tag_rect, 0.0, style::INK.lerp_to_gamma(style::BG, t));
        p.galley(
            pos2(tag_rect.left() + 4.0, cy - tag_g.size().y * 0.5),
            tag_g,
            style::BG,
        );
    }
    p.galley(
        pos2(
            rect.right() - 8.0 - count_g.size().x,
            rect.top() + (style::CHIP_H - count_g.size().y) * 0.5,
        ),
        count_g,
        count_color,
    );
    resp
}

/// 稀有度点（样机 `.kz-dot` 四档黑白灰：铁=黑 / 铜=黑 62% / 银=黑 34% / 金=白底黑圈）。
fn rarity_dot(r: Rarity) -> Option<(Color32, Option<Color32>)> {
    match r {
        Rarity::Iron => Some((style::INK, None)),
        Rarity::Bronze => Some((Color32::from_black_alpha(158), None)),
        Rarity::Silver => Some((Color32::from_black_alpha(87), None)),
        Rarity::Gold => Some((style::BG, Some(style::INK))),
    }
}

/// 筛选 chip：「组 值 ×」，点击整颗移除（小 chip 尺寸随 live 版 .pill 规格，仅此处保留）。
fn chip(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(format!("{label} ×"))
            .color(style::INK)
            .font(style::pill_font()),
    )
    .fill(style::BG)
    // egui 内部绘制：宽度物理像素化（决策 #79）——筛选面板按键边线的根治点。
    .stroke(Stroke::new(
        pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
        style::LINE,
    ));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = style::PILL_PAD;
        ui.add(btn)
    })
    .inner
}

// ---------- 列表视图组件（T17 + 2026-12-10 返工；样式口径 = 旧库 live.css 中性表） ----------

/// 表头行（仅舒展形式）：加粗标题 + 1px 底线；空标题列（缩略图）跳过。
/// 宽度由调用方给（「页面列数」并列时每份各自一个表头）。
fn list_header_row(ui: &mut egui::Ui, layout: &[(ListCol, f32, f32)], w: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, LIST_ROW_H), Sense::hover());
    let p = ui.painter_at(rect);
    for (col, x, w) in layout {
        if col.title.is_empty() {
            continue;
        }
        let g = elided(ui, col.title, style::label_strong(), style::INK2, *w);
        p.galley(
            egui::pos2(rect.left() + x, rect.center().y - g.size().y * 0.5),
            g,
            style::INK2,
        );
    }
    pixel::line(
        &p,
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
}

/// 舒展列表行：可见列逐格绘制；选中 = 左缘 3px 黑条（旧版 inset box-shadow 同款）；
/// 悬停淡黑底（与国家格同参数）；整行可点 → 选中该卡（右详情面板复用）。
#[allow(clippy::too_many_arguments)]
fn list_row(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    layout: &[(ListCol, f32, f32)],
    w: f32,
    add: Option<&TileAdd>,
    drag: Option<&DragCard>,
) -> Option<String> {
    let size = vec2(w, LIST_ROW_H);
    let (rect, resp) = match drag {
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            paint_list_row(ui, rect, media, entry, selected, layout);
            (rect, resp)
        }
        Some(payload) => {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.dnd_drag_source(
                    egui::Id::unique(("kz_cand_row_drag", entry.id())),
                    payload.clone(),
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        paint_list_row(ui, r, media, entry, selected, layout);
                    },
                );
            });
            // 点击件在拖源之后（T34 结论：后注册命中优先）。
            let resp = ui.interact(
                rect,
                egui::Id::unique(("kz_cand_row_click", entry.id())),
                Sense::click(),
            );
            (rect, resp)
        }
    };
    let p = ui.painter_at(rect);
    let clickable = paint_blocked_row(&resp, &p, rect, entry, add);
    if let Some(add) = add {
        paint_add_slot(&p, rect, rect.center().y, add);
    }
    (resp.clicked() && clickable).then(|| entry.id().to_owned())
}

/// 舒展行本体（拖拽幽灵复用同一绘制；不含交互注册）。
fn paint_list_row(
    ui: &mut egui::Ui,
    rect: Rect,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    layout: &[(ListCol, f32, f32)],
) {
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if ui.rect_contains_pointer(rect) && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    // 行分隔线（旧版 1px currentColor 10% ≈ LINE_SOFT #E6E6E6）
    pixel::line(
        &p,
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
    if is_sel {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            0.0,
            style::INK,
        );
    }
    let cy = rect.center().y;
    for (col, x, w) in layout {
        match col.key {
            ListColKey::Cost => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                &cost_text(entry),
                style::label(),
                style::INK,
            ),
            ListColKey::Thumb => {
                let tr = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + x, cy - LIST_THUMB_H * 0.5),
                    vec2(LIST_THUMB_W, LIST_THUMB_H),
                );
                draw_thumb(ui, media, entry, tr);
            }
            ListColKey::Name => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.name(),
                style::label_strong(),
                style::INK,
            ),
            ListColKey::Type => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.card_type().trim_end_matches("单位"),
                style::label(),
                style::INK,
            ),
            ListColKey::Nation => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                nation_label(entry.nation()),
                style::label(),
                style::INK,
            ),
            ListColKey::Rarity => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                rarity_label(entry.rarity()),
                style::label(),
                style::INK,
            ),
            ListColKey::Series => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.series(),
                style::label(),
                style::INK,
            ),
            ListColKey::AtkDef => {
                let text = if entry.attack().is_none() && entry.defense().is_none() {
                    "—".to_owned()
                } else {
                    format!("{} / {}", opt_str(entry.attack()), opt_str(entry.defense()))
                };
                list_text_cell(
                    ui,
                    &p,
                    rect.left() + x,
                    cy,
                    *w,
                    &text,
                    style::label(),
                    style::INK,
                );
            }
        }
    }
}

/// 编辑器候选行右侧角标：未入组「+」/ 已入组张数（置灰且 0 张时不画）。
fn paint_add_slot(p: &egui::Painter, rect: Rect, cy: f32, add: &TileAdd) {
    if add.count == 0 && add.blocked.is_some() && add.dim {
        return;
    }
    let slot = Rect::from_center_size(
        egui::pos2(rect.right() - ADD_SLOT * 0.5, cy),
        Vec2::splat(14.0),
    );
    p.rect_filled(slot, 0.0, style::INK);
    let text = if add.count > 0 {
        add.count.to_string()
    } else {
        "+".to_owned()
    };
    p.text(
        slot.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        style::ON_INK,
    );
}

/// 置灰遮罩 + 悬停原因 + 无障碍名（T36：不可点，但读屏 / 测试能读到原因）。
/// 返回 false = 置灰（调用方据此吞掉点击）。
fn paint_blocked_row(
    resp: &egui::Response,
    p: &egui::Painter,
    rect: Rect,
    entry: &CardEntry<'_>,
    add: Option<&TileAdd>,
) -> bool {
    let Some(add) = add else {
        return true;
    };
    let Some(reason) = add.blocked.as_deref() else {
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("加入 {}", entry.name()),
            )
        });
        return true;
    };
    // 正常模式（dim=false）只取消置灰；原因与点击拦截照旧。
    if add.dim {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 165),
        );
    }
    resp.clone().on_hover_text(reason);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            false,
            format!("不可加入 {}：{reason}", entry.name()),
        )
    });
    false
}

/// 舒展行文本格：单行垂直居中，超宽「…」截断。
/// （8 参数 = 布局三元组 x/cy/w + 文本三件 + 画布两件，收拢反而加间接层——allow。）
#[allow(clippy::too_many_arguments)]
fn list_text_cell(
    ui: &egui::Ui,
    p: &egui::Painter,
    x: f32,
    cy: f32,
    w: f32,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
) {
    let g = elided(ui, text, font, color, w);
    p.galley(egui::pos2(x, cy - g.size().y * 0.5), g, color);
}

/// 紧凑行（需求方 2026-12-10 返工）：无表头三列——图片 / K 费 / 名称；池标记
/// 「（衍生物）/（老兵）」换行置名称下方，灰色小号、左对齐名称，名称左缘与上沿位置不变。
fn compact_row(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    w: f32,
    add: Option<&TileAdd>,
    drag: Option<&DragCard>,
) -> Option<String> {
    let size = vec2(w, LIST_ROW_H);
    let (rect, resp) = match drag {
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            paint_compact_row(ui, rect, media, entry, selected, add);
            (rect, resp)
        }
        Some(payload) => {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.dnd_drag_source(
                    egui::Id::unique(("kz_cand_row_drag", entry.id())),
                    payload.clone(),
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        paint_compact_row(ui, r, media, entry, selected, add);
                    },
                );
            });
            let resp = ui.interact(
                rect,
                egui::Id::unique(("kz_cand_row_click", entry.id())),
                Sense::click(),
            );
            (rect, resp)
        }
    };
    let p = ui.painter_at(rect);
    let clickable = paint_blocked_row(&resp, &p, rect, entry, add);
    if let Some(add) = add {
        paint_add_slot(&p, rect, rect.center().y, add);
    }
    (resp.clicked() && clickable).then(|| entry.id().to_owned())
}

/// 紧凑行本体（拖拽幽灵复用；不含交互注册）。
fn paint_compact_row(
    ui: &mut egui::Ui,
    rect: Rect,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    add: Option<&TileAdd>,
) {
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if ui.rect_contains_pointer(rect) && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    pixel::line(
        &p,
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
    if is_sel {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            0.0,
            style::INK,
        );
    }
    let cy = rect.center().y;
    let x0 = rect.left() + LIST_ROW_PAD_H;
    draw_thumb(
        ui,
        media,
        entry,
        egui::Rect::from_min_size(
            egui::pos2(x0, cy - LIST_THUMB_H * 0.5),
            vec2(LIST_THUMB_W, LIST_THUMB_H),
        ),
    );
    // K 费：单行垂直居中。
    let kx = x0 + LIST_THUMB_W + LIST_COL_GAP;
    let g = elided(ui, &cost_text(entry), style::label(), style::INK, 28.0);
    p.galley(egui::pos2(kx, cy - g.size().y * 0.5), g, style::INK);
    // 名称（+ 池标记两行）。
    let nx = kx + 28.0 + LIST_COL_GAP;
    let name_w =
        (rect.right() - LIST_ROW_PAD_H - nx - if add.is_some() { ADD_SLOT } else { 0.0 }).max(40.0);
    let marker = entry.pool_marker();
    let name = entry.name();
    let main = marker.and_then(|m| name.strip_suffix(m)).unwrap_or(name);
    let g1 = elided(ui, main, style::label_strong(), style::INK, name_w);
    let h1 = g1.size().y;
    match marker {
        Some(m) => {
            let g2 = elided(ui, m, style::label_small(), style::MUTED, name_w);
            let h2 = g2.size().y;
            let top = cy - (h1 + h2) * 0.5;
            p.galley(egui::pos2(nx, top), g1, style::INK);
            p.galley(egui::pos2(nx, top + h1), g2, style::MUTED);
        }
        None => {
            p.galley(egui::pos2(nx, cy - h1 * 0.5), g1, style::INK);
        }
    }
}

/// 费用文本（列表 K 列 / 紧凑行共用）：无费用 → 「—」。
fn cost_text(entry: &CardEntry<'_>) -> String {
    entry
        .cost()
        .map_or_else(|| "—".to_owned(), |c| format!("{c}K"))
}

/// 缩略图（cover 填满小框、溢出裁掉 = 旧版 object-fit: cover；未就绪 = SURFACE2 底）。
fn draw_thumb(ui: &mut egui::Ui, media: &mut CardMedia, entry: &CardEntry<'_>, tr: egui::Rect) {
    let tp = ui.painter_at(tr);
    tp.rect_filled(tr, 0.0, style::SURFACE2);
    let (id, rel) = entry.image();
    if let Some(tex) = media.grid_texture(id, rel) {
        let ts = tex.resolution_vec2();
        let scale = (LIST_THUMB_W / ts.x).max(LIST_THUMB_H / ts.y);
        let draw = ts * scale;
        tp.image(
            tex.id(),
            egui::Rect::from_min_size(tr.center() - draw * 0.5, draw),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            style::BG,
        );
    }
}

/// 单行省略 galley：宽到 `max_w` 截断加「…」（`max_rows = 1`，CJK 名称无空格、
/// break_anywhere 允许任意点截断；epaint text_layout_types.rs 实查）。
pub(crate) fn elided(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat::simple(font, color));
    job.wrap.max_width = max_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// 属性行（样机 02 口径）：标签左对齐 + 值贴列右缘，行底 1px 细线。
/// horizontal(shrink) 嵌 RTL 的旧写法会把值叠回 3 字标签上（「导入码 9s」实测重叠）——
/// 改整行 allocate 后 painter 两端定位，宽由调用方（属性表两列）分配。
fn attr_pair(ui: &mut egui::Ui, w: f32, label: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, style::ATTR_ROW_H), egui::Sense::hover());
    let cy = rect.center().y;
    ui.painter().text(
        egui::pos2(rect.left(), cy),
        egui::Align2::LEFT_CENTER,
        label,
        style::label(),
        style::DIM,
    );
    ui.painter().text(
        egui::pos2(rect.right(), cy),
        egui::Align2::RIGHT_CENTER,
        value,
        style::label(),
        style::INK,
    );
    pixel::line(
        ui.painter(),
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
}

fn underline(ui: &egui::Ui, resp: &egui::Response, color: egui::Color32) {
    let r = resp.rect;
    pixel::line(
        ui.painter(),
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0, color),
    );
}

fn opt_str(v: Option<u8>) -> String {
    v.map_or_else(|| "—".to_owned(), |k| k.to_string())
}

pub fn fmt_thousands(mut n: usize) -> String {
    let mut parts = Vec::new();
    loop {
        if n < 1000 {
            parts.push(n.to_string());
            break;
        }
        parts.push(format!("{:03}", n % 1000));
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

#[cfg(test)]
mod tests {
    //! 筛选逻辑单测：真实 data/ 全量加载，断言各条件组口径（含决策 #32/#33）。
    //! 领域侧覆盖在 kz-core/tests/filter_tests.rs；这里只保 CardsPage 装配路径。
    use super::*;
    use kz_core::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    };

    fn data() -> OfficialData {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let cards = load_official_from_reader(
            std::fs::File::open(root.join("官方导出_official/cards.jsonl")).expect("cards"),
        )
        .expect("解析 cards");
        let relations = load_relations_from_reader(
            std::fs::File::open(root.join("官方导出_official/relations.jsonl")).expect("rels"),
        )
        .expect("解析 relations");
        let hqs = load_hq_placeholders_from_reader(
            std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs"),
        )
        .expect("解析 hqs");
        OfficialData::build(cards, relations, hqs).expect("索引")
    }

    fn hit_count(page: &CardsPage, data: &OfficialData) -> usize {
        data.cards.iter().filter(|c| page.filter.matches(c)).count()
    }

    #[test]
    fn filter_counts_match_data_facts() {
        let data = data();
        let mut page = CardsPage::new(&data);
        assert_eq!(hit_count(&page, &data), 1745, "无筛选=全部");
        page.filter.pools.insert("可构筑".into());
        assert_eq!(hit_count(&page, &data), 1612, "卡池=可构筑 → 官方卡");
        page.filter.pools.clear();
        page.filter.pools.insert("老兵".into());
        assert_eq!(hit_count(&page, &data), 44, "卡池=老兵");
        page.filter.pools.clear();
        page.filter.pools.insert("衍生物".into());
        assert_eq!(hit_count(&page, &data), 89, "卡池=衍生物");
        page.filter.pools.clear();
        page.filter.status.insert("预备".into());
        assert_eq!(hit_count(&page, &data), 712, "现役=预备（决策 #33）");
        page.filter.status.clear();
        page.filter.category = CategoryFilter::Unit;
        let units = data
            .cards
            .iter()
            .filter(|c| c.card_type.ends_with("单位"))
            .count();
        assert_eq!(hit_count(&page, &data), units, "类别=单位");
        page.filter.category = CategoryFilter::All;
        page.filter.branches.insert("步兵单位".into());
        let inf = data
            .cards
            .iter()
            .filter(|c| c.card_type == "步兵单位")
            .count();
        assert_eq!(hit_count(&page, &data), inf, "兵种=步兵单位");
        page.filter.branches.clear();
        page.filter.nations.insert(Nation::Germany);
        page.filter.invert = true;
        assert_eq!(
            hit_count(&page, &data),
            1745 - 293,
            "反选德国 = 排除 293 张"
        );
        page.filter.clear();
        page.filter.relations.insert("老兵".into());
        let vet = hit_count(&page, &data);
        assert_eq!(
            vet,
            data.cards
                .iter()
                .filter(|c| has_relation_flag(c, "老兵"))
                .count(),
            "关系=老兵（含类别兜底）"
        );
    }

    #[test]
    fn search_matches_name_and_text() {
        let data = data();
        let mut page = CardsPage::new(&data);
        page.filter.search = "T-34".into();
        let n = hit_count(&page, &data);
        assert!(n > 0 && n < 1745, "搜索 T-34 应有命中且非全量（实得 {n}）");
        page.filter.search = "绝不出现这个词组xyzq".into();
        assert_eq!(hit_count(&page, &data), 0, "无结果空态前置条件");
        // 英文名三路搜索（T16 步骤 5：搜索扩到英文名）。
        page.filter.search = "warramunga".into();
        assert!(
            hit_count(&page, &data) >= 1,
            "英文名（小写）应命中瓦拉孟加号"
        );
    }

    #[test]
    fn list_columns_collapse_by_priority() {
        // T17（需求方 2026-12-10 拍板）：核心三列永不收；次要列按优先级收起。
        let needed = |cols: &[ListCol]| {
            cols.iter().map(|c| c.min_w).sum::<f32>()
                + 2.0 * LIST_ROW_PAD_H
                + (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP
        };
        // 全宽（8 列最小总宽恰好装下）：全部列可见。
        assert_eq!(
            visible_cols(needed(&LIST_COLS)).len(),
            8,
            "宽度足够时 8 列齐全"
        );
        // 前 3 列（K 费 / 缩略图 / 名称）是核心列。
        assert!(
            LIST_COLS
                .iter()
                .take(LIST_CORE_COLS)
                .all(|c| c.collapse_prio == 0),
            "核心列 collapse_prio 必须为 0"
        );
        // 收起顺序 = 攻/防 → 套装 → 稀有度 → 国家 → 类型。
        let mut dropped: Vec<ListColKey> = Vec::new();
        let mut w = needed(&LIST_COLS);
        loop {
            let cols = visible_cols(w);
            if cols.len() <= LIST_CORE_COLS {
                break;
            }
            dropped.push(cols.last().expect("可见列非空").key);
            w = needed(&cols) - 1.0; // 每收一列后把宽度压到当前最小总宽之下
        }
        assert_eq!(
            dropped,
            [
                ListColKey::AtkDef,
                ListColKey::Series,
                ListColKey::Rarity,
                ListColKey::Nation,
                ListColKey::Type
            ],
            "收起顺序 = 攻/防 → 套装 → 稀有度 → 国家 → 类型"
        );
        // 极窄：只剩核心三列，顺序稳定。
        let core = visible_cols(0.0);
        assert_eq!(core.len(), LIST_CORE_COLS, "极窄时只剩核心列");
        let core_keys: Vec<ListColKey> = core.iter().map(|c| c.key).collect();
        assert_eq!(
            core_keys,
            [ListColKey::Cost, ListColKey::Thumb, ListColKey::Name]
        );
    }

    /// 三模式命中数（T18 / 产品文档 14 / 任务卡验收）：官方 1745、混合 = 官方 + DIY、DIY = 库内数。
    /// 合成一张 DIY 卡证明数据源抽象真的合入了 DIY 列表（M9 前真实列表为空）。
    #[test]
    fn mode_hit_counts_match_product_spec() {
        let data = data();
        let mut page = CardsPage::new(&data);
        let diy_empty: Vec<DiyCard> = Vec::new();

        page.mode = CardMode::Official;
        assert_eq!(page.hit_count(&data, &diy_empty), 1745, "官方模式 = 1745");
        page.mode = CardMode::Mixed;
        assert_eq!(
            page.hit_count(&data, &diy_empty),
            1745,
            "混合模式（DIY 空）= 1745"
        );
        page.mode = CardMode::Diy;
        assert_eq!(page.hit_count(&data, &diy_empty), 0, "DIY 模式（库空）= 0");

        // 合成 DIY 卡：混合 +1、DIY = 1，且搜索 / 筛选在 DIY 域同样生效。
        let diy_card = DiyCard {
            code: "2026121012000ABC".to_owned(),
            name: "试作一号战车".to_owned(),
            nation: Nation::Germany,
            cost: Some(5),
            action_cost: None,
            attack: Some(3),
            defense: Some(4),
            rarity: Rarity::Silver,
            card_type: "坦克单位".to_owned(),
            series: "DIY".to_owned(),
            text: "测试正文".to_owned(),
            keywords: vec![],
            thumb_rel: String::new(),
            layout: serde_json::Value::Null,
        };
        let diy_one = vec![diy_card];
        page.mode = CardMode::Mixed;
        assert_eq!(page.hit_count(&data, &diy_one), 1746, "混合 = 1745 + 1");
        page.mode = CardMode::Diy;
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 模式 = 库内 1 张");
        page.filter.search = "试作".into();
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 卡按名搜索命中");
        page.filter.search.clear();
        page.filter.pools.insert("可构筑".into());
        assert_eq!(
            page.hit_count(&data, &diy_one),
            0,
            "DIY 卡不属于三池（决策 #32 口径）"
        );
    }
}
