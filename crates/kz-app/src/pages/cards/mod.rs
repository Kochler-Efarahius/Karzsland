//! 卡牌库页（方案 A）：左筛选栏（pill+计数 / 费用柱状图 / 国家格）+ 筛选 chips +
//! 真卡图瓦片网格 / 列表双形式（舒展 / 紧凑，T17 + 需求方 2026-12-10 返工）+ 右详情面板。
//! 数据源 = 官方 + DIY 列表按模式合成（T18；DIY 列表 M9 前为空，App 层传入）。
//! 事实源：旧库 redesign/shots/A/02-cards.png、04-cards-filter.png + schemes/A.css（决策 #34）；
//! 列表样式 = 旧库 live.css 中性表 + 需求方拍板（核心三列 + 次要列按优先级收起；舒展 / 紧凑）。
//! 筛选 / 排序 / 搜索逻辑在 kz-core::filter（T16 下沉，T91 / T22 复用）。

use crate::widgets::pixel;
use egui::{pos2, vec2, Align2, FontId, Id, Rect, ScrollArea, Sense, Stroke, Vec2};

use super::Page;
mod detail;
mod rows;
mod sidebar;

use crate::style;
use crate::widgets::anim;
use crate::widgets::browse::{
    elided, grid_layout, scroll_region, side_layout, DeckAddCtx, GAP, GRID_MIN_TILE_W,
};
/// 卡图原始比例（416×585）。首页卡牌墙 / 详情节沿用旧路径，常量本体在共享瓦片。
pub use crate::widgets::card_tile::IMG_RATIO;
use crate::widgets::card_tile::{blocked_mask, tile, DragCard, TileAdd};

use crate::widgets::nation_grid::NationRow;
use crate::widgets::overlay::{centered_target, Overlay};
use crate::widgets::text::{fmt_thousands, underline};
use kz_core::{
    cost_bucket, nation_label, rarity_label, sort_entry_hits, CardEntry, Category, Dim, DiyCard,
    FilterState, Nation, OfficialData, SortKey,
};
use kz_core::{has_relation_flag, Rarity, RELATION_LABELS};
use kz_media::CardMedia;
use std::collections::HashMap;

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

#[derive(Default)]
struct Facets {
    branches: HashMap<String, usize>,
    costs: HashMap<u8, usize>,
    nations: HashMap<Nation, usize>,
    rarities: HashMap<Rarity, usize>,
    series: HashMap<String, usize>,
    relations: HashMap<&'static str, usize>,
}

impl Facets {
    // 命中条目计入所有分组。未命中时，只有已选维度可能因豁免自己而计入。
    fn count(&mut self, filter: &FilterState, e: &CardEntry<'_>, hit: bool) {
        let include = |dim, active| hit || (active && filter.passes_entry_excluding(e, Some(dim)));
        let inc = |map: &mut HashMap<String, usize>, key: &str| {
            if let Some(n) = map.get_mut(key) {
                *n += 1;
            } else {
                map.insert(key.to_owned(), 1);
            }
        };
        if include(Dim::Branch, !filter.branches.is_empty()) {
            inc(&mut self.branches, e.card_type());
        }
        if include(Dim::Cost, !filter.costs.is_empty()) {
            if let Some(k) = cost_bucket(e.cost()) {
                *self.costs.entry(k).or_default() += 1;
            }
        }
        if include(Dim::Nation, !filter.nations.is_empty()) {
            *self.nations.entry(e.nation()).or_default() += 1;
        }
        if include(Dim::Rarity, !filter.rarities.is_empty()) {
            *self.rarities.entry(e.rarity()).or_default() += 1;
        }
        if include(Dim::Series, !filter.series.is_empty()) {
            inc(&mut self.series, e.series());
        }
        if let CardEntry::Official(c) = e {
            if include(Dim::Relation, !filter.relations.is_empty()) {
                for label in RELATION_LABELS {
                    if has_relation_flag(c, label) {
                        *self.relations.entry(label).or_default() += 1;
                    }
                }
            }
        }
    }
}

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
    /// 「送入白板」请求（T62 / 产品 66）：App 层取走后打开送入白板浮层
    /// （板列表与落库在 App/store，页面不自持）。
    pub requested_send_board: bool,
    pub requested_page: Option<Page>,
    /// 「导出列表」点击上报（T47 / 产品 28）：App 层 rfd 选路径落 TSV（页面不自持文件 IO）。
    pub export_list_request: bool,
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
    // ---- D2 派生缓存：筛选指纹不变时每帧零重算 ----
    filter_fp: Option<u64>,
    diy_fp: u64,
    facets: Facets,
    /// 当前筛选命中（排序后）；Rc 让每帧取用只加引用计数。
    hits: std::rc::Rc<Vec<usize>>,
}

impl CardsPage {
    pub fn new(data: &OfficialData) -> Self {
        let mut types: Vec<String> = data.cards.iter().map(|c| c.card_type.clone()).collect();
        types.sort();
        types.dedup();
        let mut branch_opts: Vec<(String, String)> = types
            .iter()
            .filter(|t| t.ends_with("单位"))
            .map(|t| (t.trim_end_matches("单位").to_owned(), t.clone()))
            .collect();
        const BRANCH_ORDER: [&str; 5] = [
            "步兵单位",
            "战斗机单位",
            "坦克单位",
            "轰炸机单位",
            "火炮单位",
        ];
        branch_opts.sort_by_key(|(_, full)| {
            BRANCH_ORDER
                .iter()
                .position(|&s| s == full)
                .unwrap_or(usize::MAX)
        });
        let mut series_opts: Vec<String> = data.cards.iter().map(|c| c.series.clone()).collect();
        series_opts.sort();
        series_opts.dedup();
        kz_core::sort_series_newest_first(&mut series_opts);
        series_opts.retain(|s| s != "衍生物" && s != "中立");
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
    fn entries<'a>(&mut self, data: &'a OfficialData, diy: &'a [DiyCard]) -> Vec<CardEntry<'a>> {
        // DIY 原地编辑或恢复备份时条目数可能不变。每次构建条目域只散列一次。
        if self.mode != CardMode::Official {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for d in diy {
                (
                    &d.code,
                    &d.name,
                    d.nation,
                    d.cost,
                    d.rarity,
                    &d.card_type,
                    &d.series,
                    &d.text,
                )
                    .hash(&mut h);
            }
            self.diy_fp = h.finish();
        }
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

    /// 当前筛选命中数（顶栏收起态计数用，跟随模式）。走 D2 缓存：指纹不变时零重算。
    pub fn hit_count(&mut self, data: &OfficialData, diy: &[DiyCard]) -> usize {
        let entries = self.entries(data, diy);
        self.hits_cached(&entries).len()
    }

    /// T47 / 产品 28：当前筛选命中（所见即所得序）→ TSV 文本 + 行数（toast 报数用）。
    pub fn export_list(&mut self, data: &OfficialData, diy: &[DiyCard]) -> (String, usize) {
        let entries = self.entries(data, diy);
        let hits = self.hits_cached(&entries);
        let picked: Vec<CardEntry<'_>> = hits.iter().map(|&i| entries[i]).collect();
        let n = picked.len();
        (kz_core::export::cards_list_tsv(&picked), n)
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

    /// 列表默认形式（T84 / CARDS_LIST_FORM / 产品 13「设置可选默认形式」）：
    /// App 构造时按设置键定一次初始值；侧栏手动切换仍内存态、不回写键。
    pub fn set_default_list_form(&mut self, form: kz_core::settings::CardsListForm) {
        self.list_form = match form {
            kz_core::settings::CardsListForm::Spread => ListForm::Spacious,
            kz_core::settings::CardsListForm::Compact => ListForm::Compact,
        };
    }

    /// 当前列表形式（测试断言用；映射回 kz-core 枚举口径）。
    pub fn list_form(&self) -> kz_core::settings::CardsListForm {
        match self.list_form {
            ListForm::Spacious => kz_core::settings::CardsListForm::Spread,
            ListForm::Compact => kz_core::settings::CardsListForm::Compact,
        }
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
                    close = self.detail_panel(ui, data, diy, media);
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
                // 减少动效（产品 106）：放大类直接到位（t 仍驱动遮罩透明度照常过渡）。
                let t_move = if anim::reduce_motion(ui.ctx()) {
                    1.0
                } else {
                    t
                };
                let cur = match z.from {
                    Some(f) => anim::lerp_rect(f, target, t_move),
                    None => {
                        let dy = Overlay::rise_offset(ui.ctx(), t);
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
                // C23 与今日一卡共用文案，给黑底条留出左右内距。
                let cap_galley = ui.painter().layout_job(crate::widgets::card_tile::caption(
                    card,
                    ui.clip_rect().width() - 36.0,
                ));
                let cap_size = cap_galley.size();
                let cap_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        cur.center().x,
                        (cur.bottom() + 24.0).min(ui.max_rect().bottom() - 14.0),
                    ),
                    vec2(cap_size.x + 36.0, cap_size.y + 14.0),
                );
                let caption =
                    ui.interact(cap_rect, ui.scope_id().with("zoom_caption"), Sense::hover());
                caption.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, cap_galley.text())
                });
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

    /// 派生缓存指纹：只看会影响命中集/facet 的输入（模式 / 排序 / 全部筛选 / 条目数）。
    fn filter_fp(&self, entries_len: usize) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.mode as u8).hash(&mut h);
        (self.sort as u8).hash(&mut h);
        self.filter.hash(&mut h);
        self.diy_fp.hash(&mut h);
        self.buildable_only.hash(&mut h);
        self.base_nations.hash(&mut h);
        entries_len.hash(&mut h);
        h.finish()
    }

    /// 同一份结果供顶栏、侧栏和网格复用。筛选点击后，同帧后续分组可立即取新计数。
    fn ensure_views(&mut self, entries: &[CardEntry<'_>]) {
        let fp = self.filter_fp(entries.len());
        if self.filter_fp == Some(fp) {
            return;
        }
        let mut facets = Facets::default();
        let mut hits = Vec::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            let hit = self.filter.matches_entry(entry);
            if hit {
                hits.push(i);
            }
            facets.count(&self.filter, entry, hit);
        }
        sort_entry_hits(entries, &mut hits, self.sort);
        self.hits = std::rc::Rc::new(hits);
        self.facets = facets;
        self.filter_fp = Some(fp);
    }

    fn hits_cached(&mut self, entries: &[CardEntry<'_>]) -> std::rc::Rc<Vec<usize>> {
        self.ensure_views(entries);
        self.hits.clone()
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

        let hits = self.hits_cached(entries);

        // chips 行 + 「导出列表」（T47 / 产品 28：恒可用 = 旧版语义——导出对象 =
        // 当前筛选结果，无筛选即全量；旧版 B 方案按钮在页头副条，方案 A 无副条，
        // 落 chips 行尾，位置收尾时报告需求方）。编辑器嵌入态（hide_detail）不画
        // ——导出是卡牌库功能，编辑器布局也不该多一行。
        let chips = self.active_chips();
        if !chips.is_empty() || !self.hide_detail {
            ui.horizontal_wrapped(|ui| {
                for (dim, label, value) in &chips {
                    if chip(ui, label).clicked() {
                        self.filter.remove_value(*dim, value);
                    }
                }
                if !chips.is_empty()
                    && ui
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
                if !self.hide_detail
                    && ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("导出列表")
                                    .color(style::MUTED)
                                    .font(style::label()),
                            )
                            .frame(false),
                        )
                        .clicked()
                {
                    self.export_list_request = true;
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

        let hits = hits.as_slice();
        match self.view {
            CardView::Grid => self.grid_view(ui, data, media, entries, hits),
            CardView::List => self.list_view(ui, data, media, entries, hits),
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
}

// ---------- 组件 ----------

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

#[cfg(test)]
mod tests {
    //! 筛选逻辑单测：真实 data/ 全量加载，断言各条件组口径（含决策 #32/#33）。
    //! 领域侧覆盖在 kz-core/tests/filter_tests.rs；这里只保 CardsPage 装配路径。
    use super::*;
    use kz_core::{has_relation_flag, CategoryFilter, Rarity};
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
    fn cached_facets_match_full_scans_after_filter_changes() {
        let data = data();
        let mut page = CardsPage::new(&data);
        let entries = page.entries(&data, &[]);
        let mut filters = vec![FilterState::default()];
        let mut f = FilterState::default();
        f.costs.extend([1, 12]);
        filters.push(f.clone());
        f.nations.insert(Nation::Germany);
        filters.push(f.clone());
        f.branches.insert("步兵单位".into());
        f.series.insert(entries[0].series().to_owned());
        f.rarities.insert(Rarity::Silver);
        f.relations.insert("老兵".into());
        filters.push(f.clone());
        f.invert = true;
        filters.push(f.clone());
        f.search = "坦克".into();
        filters.push(f);
        for filter in filters {
            page.filter = filter;
            let hits = page.hits_cached(&entries);
            assert!(std::rc::Rc::ptr_eq(&hits, &page.hits_cached(&entries)));
            let f = &page.filter;
            assert_eq!(
                hits.len(),
                entries.iter().filter(|e| f.matches_entry(e)).count()
            );
            let counts = &page.facets;
            macro_rules! check {
                ($dim:ident, $map:ident, $keys:expr, $pred:expr) => {
                    for key in $keys {
                        let expected = entries
                            .iter()
                            .filter(|e| {
                                f.passes_entry_excluding(e, Some(Dim::$dim)) && ($pred)(e, &key)
                            })
                            .count();
                        assert_eq!(
                            counts.$map.get(&key).copied().unwrap_or(0),
                            expected,
                            "{key:?}"
                        );
                    }
                };
            }
            check!(Cost, costs, 0..=12, |e: &CardEntry, k: &u8| cost_bucket(
                e.cost()
            ) == Some(*k));
            check!(
                Nation,
                nations,
                [Nation::Germany, Nation::Japan],
                |e: &CardEntry, n: &Nation| e.nation() == *n
            );
            check!(
                Rarity,
                rarities,
                [Rarity::Silver],
                |e: &CardEntry, r: &Rarity| e.rarity() == *r
            );
            check!(
                Relation,
                relations,
                RELATION_LABELS,
                |e: &CardEntry, l: &&str| matches!(e, CardEntry::Official(c) if has_relation_flag(c, l))
            );
            check!(
                Branch,
                branches,
                ["步兵单位".to_owned()],
                |e: &CardEntry, k: &String| e.card_type() == k
            );
            check!(
                Series,
                series,
                page.series_opts.clone(),
                |e: &CardEntry, k: &String| e.series() == k
            );
        }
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
        let mut diy_one = vec![diy_card];
        page.mode = CardMode::Mixed;
        assert_eq!(page.hit_count(&data, &diy_one), 1746, "混合 = 1745 + 1");
        page.mode = CardMode::Diy;
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 模式 = 库内 1 张");
        page.filter.search = "试作".into();
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 卡按名搜索命中");
        diy_one[0].name = "改名".into();
        assert_eq!(page.hit_count(&data, &diy_one), 0);
        page.filter.search.clear();
        diy_one[0].cost = Some(13);
        assert_eq!(page.hit_count(&data, &diy_one), 1);
        assert_eq!(page.facets.costs.get(&12), Some(&1));
        assert!(page.facets.relations.is_empty());
        page.filter.pools.insert("可构筑".into());
        assert_eq!(
            page.hit_count(&data, &diy_one),
            0,
            "DIY 卡不属于三池（决策 #32 口径）"
        );
    }
}
