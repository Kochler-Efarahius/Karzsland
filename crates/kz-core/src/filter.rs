//! 筛选 / 排序 / 搜索（T16）：卡牌库、全局搜索（T91）、首页检索（T22）共用的领域逻辑。
//! 事实源 = 旧库 `05_KARDS 工作台/backend/cards.py`：
//! - 关系标签 = RELATION_TYPE_MAP（从属=「衍生」边；老兵 / 衍生物 = 边或类别命中），
//!   边类型对 source / target 两端都计入；
//! - 反选 / facet 按维度豁免 = _match(c, filters, skip=…)；
//! - SERIES_ORDER = 旧库常量原样；「推出时间」在旧库是未接线占位（cards.js data-noop），
//!   按任务卡 T16 以系列顺序实现。

use std::collections::BTreeSet;

use crate::diy::CardEntry;
use crate::index::OfficialData;
use crate::model::{Card, Category, Nation, Rarity};

/// 系列顺序表（旧库 SERIES_ORDER 原样，「推出时间」排序用）。
pub const SERIES_ORDER: [&str; 16] = [
    "基础",
    "军团",
    "冬季战争",
    "忠诚",
    "战友",
    "战区",
    "秘密行动",
    "突破",
    "血与铁",
    "海战",
    "世纪大战",
    "澳新风暴",
    "国土阵线",
    "战火号召",
    "衍生物",
    "中立",
];

/// 非常规系列（不属于正式推出时间线，套装筛选里垫底）。
pub const NON_RELEASE_SERIES: [&str; 2] = ["衍生物", "中立"];

/// 费用桶上限：≥ 12 的卡全部计入「12+」桶（数据新增更高费用自动并入，不加列）。
pub const COST_BUCKET_MAX: u8 = 12;

/// 关系组标签（旧库 RELATION_ORDER）。
pub const RELATION_LABELS: [&str; 3] = ["从属", "老兵", "衍生物"];

/// 套装筛选顺序（需求方 2026-12-10）：正式系列按推出时间**新 → 旧**，非常规系列（衍生物、中立）按原表序垫底。
pub fn sort_series_newest_first(series: &mut [String]) {
    series.sort_by_key(|s| {
        let r = series_rank(s) as i64;
        if NON_RELEASE_SERIES.contains(&s.as_str()) {
            (true, r) // 非常规：原表序（衍生物 → 中立）
        } else {
            (false, -r) // 正式：rank 降序 = 新 → 旧
        }
    });
}

/// 费用桶：≥ [`COST_BUCKET_MAX`] 并入末桶。
pub fn cost_bucket(cost: Option<u8>) -> Option<u8> {
    cost.map(|v| v.min(COST_BUCKET_MAX))
}

/// 类别筛选（含「全部」）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CategoryFilter {
    #[default]
    All,
    Unit,
    Order,
    Counter,
}

impl CategoryFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Unit, Self::Order, Self::Counter];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Unit => "单位",
            Self::Order => "指令",
            Self::Counter => "反制",
        }
    }

    pub fn matches(self, c: &Card) -> bool {
        self.matches_type(&c.card_type)
    }

    /// 按类型串判定（官方卡与 DIY 卡共用口径，T18）。
    pub fn matches_type(self, card_type: &str) -> bool {
        match self {
            Self::All => true,
            Self::Unit => card_type.ends_with("单位"),
            Self::Order => card_type == "指令",
            Self::Counter => card_type == "反制",
        }
    }
}

/// 排序键（C3：费用 / 名称 / 推出时间）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SortKey {
    #[default]
    Cost,
    Name,
    Release,
}

impl SortKey {
    pub const ALL: [Self; 3] = [Self::Cost, Self::Name, Self::Release];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cost => "费用",
            Self::Name => "名称",
            Self::Release => "推出时间",
        }
    }
}

/// 筛选维度（facet 计数时按维度豁免）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dim {
    Search,
    Category,
    Branch,
    Cost,
    Nation,
    Rarity,
    Series,
    Status,
    Pool,
    Relation,
}

/// 筛选状态（卡牌库页持有；组内多选 = OR，反选把整组变排除）。
#[derive(Clone, Debug, Default)]
pub struct FilterState {
    pub search: String,
    pub invert: bool,
    pub category: CategoryFilter,
    pub branches: BTreeSet<String>,
    pub costs: BTreeSet<u8>,
    pub nations: BTreeSet<Nation>,
    pub rarities: BTreeSet<Rarity>,
    pub series: BTreeSet<String>,
    pub status: BTreeSet<String>,
    pub pools: BTreeSet<String>,
    /// 从属 / 老兵 / 衍生物（[`RELATION_LABELS`]）。
    pub relations: BTreeSet<String>,
}

impl FilterState {
    pub fn matches(&self, c: &Card) -> bool {
        self.passes_excluding(c, None)
    }

    /// 统一入口（T18）：官方卡走既有判定，DIY 卡按同维度口径判定（没有的维度 = 不命中）。
    pub fn matches_entry(&self, e: &CardEntry<'_>) -> bool {
        self.passes_entry_excluding(e, None)
    }

    /// 条目域命中判断；`skip` 的维度豁免（facet 实时计数用）。
    pub fn passes_entry_excluding(&self, e: &CardEntry<'_>, skip: Option<Dim>) -> bool {
        match e {
            // 官方卡：relation / pool 的键都在 Card 上，走既有判定。
            CardEntry::Official(c) => self.passes_excluding(c, skip),
            CardEntry::Diy(d) => {
                let on = |dim: Dim| skip != Some(dim);
                if on(Dim::Search) && !search_matches_entry(e, &self.search) {
                    return false;
                }
                if on(Dim::Category) && !self.category.matches_type(&d.card_type) {
                    return false;
                }
                if on(Dim::Branch) && !passes_str(&self.branches, &d.card_type, self.invert) {
                    return false;
                }
                if on(Dim::Cost) && !passes_opt(&self.costs, cost_bucket(d.cost), self.invert) {
                    return false;
                }
                if on(Dim::Nation) && !passes(&self.nations, &d.nation, self.invert) {
                    return false;
                }
                if on(Dim::Rarity) && !passes(&self.rarities, &d.rarity, self.invert) {
                    return false;
                }
                if on(Dim::Series) && !passes_str(&self.series, &d.series, self.invert) {
                    return false;
                }
                // DIY 卡没有 现役状态 / 三池 / 关系：键为空串（不命中任何所选值；反选语义
                // 天然成立，与官方「键不在所选值里」同一分支）。关系 hit 恒 false，
                // 镜像官方判定 `hit == invert` 淘汰。
                if on(Dim::Status) && !passes_str(&self.status, "", self.invert) {
                    return false;
                }
                if on(Dim::Pool) && !passes_str(&self.pools, "", self.invert) {
                    return false;
                }
                if on(Dim::Relation) && !self.relations.is_empty() && !self.invert {
                    return false;
                }
                true
            }
        }
    }

    /// 命中判断；`skip` 的维度豁免（facet 实时计数用）。
    pub fn passes_excluding(&self, c: &Card, skip: Option<Dim>) -> bool {
        let on = |d: Dim| skip != Some(d);
        if on(Dim::Search) && !search_matches(c, &self.search) {
            return false;
        }
        if on(Dim::Category) && !self.category.matches(c) {
            return false;
        }
        if on(Dim::Branch) && !passes_str(&self.branches, &c.card_type, self.invert) {
            return false;
        }
        if on(Dim::Cost) && !passes_opt(&self.costs, cost_bucket(c.cost), self.invert) {
            return false;
        }
        if on(Dim::Nation) && !passes(&self.nations, &c.nation, self.invert) {
            return false;
        }
        if on(Dim::Rarity) && !passes(&self.rarities, &c.rarity, self.invert) {
            return false;
        }
        if on(Dim::Series) && !passes_str(&self.series, &c.series, self.invert) {
            return false;
        }
        if on(Dim::Status) && !passes_str(&self.status, &c.pool, self.invert) {
            return false;
        }
        if on(Dim::Pool) {
            let pool = match c.category {
                Category::Official => "可构筑",
                Category::Veteran => "老兵",
                Category::Derivative => "衍生物",
            };
            if !passes_str(&self.pools, pool, self.invert) {
                return false;
            }
        }
        if on(Dim::Relation) && !self.relations.is_empty() {
            // 组内多选 = OR（任一标签命中）；反选 = 整组变排除（mirror 旧库 hit==inverse 时淘汰）。
            let hit = self.relations.iter().any(|l| has_relation_flag(c, l));
            if hit == self.invert {
                return false;
            }
        }
        true
    }

    /// 点 chip / 组「清除」时按维度移除一个值。
    pub fn remove_value(&mut self, dim: Dim, value: &str) {
        match dim {
            Dim::Search => self.search.clear(),
            Dim::Category => self.category = CategoryFilter::All,
            Dim::Branch => {
                self.branches.remove(value);
            }
            Dim::Cost => {
                if let Ok(k) = value.parse::<u8>() {
                    self.costs.remove(&k);
                }
            }
            Dim::Nation => {
                if let Some(n) = nation_from_label(value) {
                    self.nations.remove(&n);
                }
            }
            Dim::Rarity => {
                if let Some(r) = rarity_from_label(value) {
                    self.rarities.remove(&r);
                }
            }
            Dim::Series => {
                self.series.remove(value);
            }
            Dim::Status => {
                self.status.remove(value);
            }
            Dim::Pool => {
                self.pools.remove(value);
            }
            Dim::Relation => {
                self.relations.remove(value);
            }
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// 搜索：卡名 / 英文名 / 正文；英文大小写不敏感。T91 全局搜索、T22 首页检索同调此函数。
pub fn search_matches(card: &Card, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let q = query.to_lowercase();
    card.name.contains(query)
        || card.english.to_lowercase().contains(&q)
        || card.text_flat.contains(query)
}

/// 搜索（统一入口，T18）：官方 = 卡名 / 英文名 / 正文；DIY = 名称 / 正文
/// （DIY 模型暂无英文名字段，M9 导出结构定稿后随其扩）。
pub fn search_matches_entry(entry: &CardEntry<'_>, query: &str) -> bool {
    match entry {
        CardEntry::Official(c) => search_matches(c, query),
        CardEntry::Diy(d) => query.is_empty() || d.name.contains(query) || d.text.contains(query),
    }
}

/// 卡的关系标签命中（mirror 旧库 flags 构建）：「从属」= 任一端点有「衍生」边；
/// 「老兵」/「衍生物」= 有同型边**或**类别本身就是（旧库类别兜底条款）。
pub fn has_relation_flag(card: &Card, label: &str) -> bool {
    let edge_has = |ty: &str| {
        card.from_relations
            .iter()
            .chain(card.to_relations.iter())
            .any(|(_, t)| t == ty)
    };
    match label {
        "从属" => edge_has("衍生"),
        "老兵" => edge_has("老兵") || card.category == Category::Veteran,
        "衍生物" => edge_has("衍生物") || card.category == Category::Derivative,
        _ => false,
    }
}

/// 系列名 → 顺序位（未知系列排最后，保证排序全序）。
pub fn series_rank(series: &str) -> usize {
    SERIES_ORDER
        .iter()
        .position(|s| *s == series)
        .unwrap_or(usize::MAX)
}

/// 就地排序命中下标（费用 None 排末；「推出时间」= 系列顺序，名称 / id 定 tiebreak）。
pub fn sort_hits(data: &OfficialData, hits: &mut [usize], key: SortKey) {
    match key {
        SortKey::Cost => hits.sort_by_key(|&i| {
            (
                data.cards[i].cost.unwrap_or(u8::MAX),
                data.cards[i].name.clone(),
                data.cards[i].id.clone(),
            )
        }),
        SortKey::Name => {
            hits.sort_by_key(|&i| (data.cards[i].name.clone(), data.cards[i].id.clone()))
        }
        SortKey::Release => hits.sort_by_key(|&i| {
            (
                series_rank(&data.cards[i].series),
                data.cards[i].name.clone(),
                data.cards[i].id.clone(),
            )
        }),
    }
}

/// 就地排序「官方 + DIY」合并命中的下标（T18；下标指向 `entries` 切片）。
/// 口径同 [`sort_hits`]：费用 None 末位、「推出时间」= 系列顺序、名称 / 稳定键 tiebreak。
pub fn sort_entry_hits(entries: &[CardEntry<'_>], hits: &mut [usize], key: SortKey) {
    match key {
        SortKey::Cost => hits.sort_by_key(|&i| {
            (
                entries[i].cost().unwrap_or(u8::MAX),
                entries[i].name().to_owned(),
                entries[i].id().to_owned(),
            )
        }),
        SortKey::Name => {
            hits.sort_by_key(|&i| (entries[i].name().to_owned(), entries[i].id().to_owned()))
        }
        SortKey::Release => hits.sort_by_key(|&i| {
            (
                series_rank(entries[i].series()),
                entries[i].name().to_owned(),
                entries[i].id().to_owned(),
            )
        }),
    }
}

/// 全局搜索结果（T91 顶栏 / T22 首页共用）：按查询过滤，名称序取前 `limit` 条下标。
pub fn search_hits(data: &OfficialData, query: &str, limit: usize) -> Vec<usize> {
    let mut hits: Vec<usize> = data
        .cards
        .iter()
        .enumerate()
        .filter(|(_, c)| search_matches(c, query))
        .map(|(i, _)| i)
        .collect();
    hits.sort_by_key(|&i| (data.cards[i].name.clone(), data.cards[i].id.clone()));
    hits.truncate(limit);
    hits
}

fn passes_str(sel: &BTreeSet<String>, key: &str, invert: bool) -> bool {
    sel.is_empty() || sel.contains(key) != invert
}

fn passes<T: Ord>(sel: &BTreeSet<T>, key: &T, invert: bool) -> bool {
    sel.is_empty() || sel.contains(key) != invert
}

fn passes_opt(sel: &BTreeSet<u8>, key: Option<u8>, invert: bool) -> bool {
    match key {
        Some(k) => passes(sel, &k, invert),
        None => sel.is_empty(),
    }
}

pub fn nation_label(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "德国",
        Nation::UnitedKingdom => "英国",
        Nation::Japan => "日本",
        Nation::SovietUnion => "苏联",
        Nation::UnitedStates => "美国",
        Nation::France => "法国",
        Nation::Italy => "意大利",
        Nation::Poland => "波兰",
        Nation::Finland => "芬兰",
        Nation::Anzac => "澳新",
        Nation::Neutral => "中立",
    }
}

pub fn nation_from_label(s: &str) -> Option<Nation> {
    [
        (Nation::Germany, "德国"),
        (Nation::UnitedKingdom, "英国"),
        (Nation::Japan, "日本"),
        (Nation::SovietUnion, "苏联"),
        (Nation::UnitedStates, "美国"),
        (Nation::France, "法国"),
        (Nation::Italy, "意大利"),
        (Nation::Poland, "波兰"),
        (Nation::Finland, "芬兰"),
        (Nation::Anzac, "澳新"),
        (Nation::Neutral, "中立"),
    ]
    .into_iter()
    .find(|(_, l)| *l == s)
    .map(|(n, _)| n)
}

pub fn rarity_label(r: Rarity) -> &'static str {
    match r {
        Rarity::Iron => "铁卡",
        Rarity::Bronze => "铜卡",
        Rarity::Silver => "银卡",
        Rarity::Gold => "金卡",
    }
}

pub fn rarity_from_label(s: &str) -> Option<Rarity> {
    [
        (Rarity::Iron, "铁卡"),
        (Rarity::Bronze, "铜卡"),
        (Rarity::Silver, "银卡"),
        (Rarity::Gold, "金卡"),
    ]
    .into_iter()
    .find(|(_, l)| *l == s)
    .map(|(r, _)| r)
}
