//! 卡组模型（T25）：纯数据 + 纯函数。零 IO、零时钟、零随机（#27 纪律）——
//! id 与时间戳由 kz-store 注入，本层只管数据形状与卡表运算。
//!
//! 表列依据 tech-design §9.2（decks 全量列）；卡表 = 「卡码 → 张数」
//! cards_json 整存整取（决策 #19）。规则引擎（validate_deck / can_add）在 T30，
//! 勿在本文件提前实现。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::filter::{nation_from_label, nation_label};
use crate::model::Nation;

/// 卡组模式：官方卡组（M9 增加 diy，§9.2）。
pub const MODE_OFFICIAL: &str = "official";

/// 卡组模式：DIY（决策 #82——编辑器里官方卡组确认后转 DIY；候选放开任意国家）。
pub const MODE_DIY: &str = "diy";

/// 卡组行 ↔ 数据库列的国家表示 = 中文标签（「苏联」），与 UI / 接口口径一致；
/// 双向转换走 [`nation_label`] / [`nation_from_label`]，不用官方 JSON 的「04苏联」前缀键。
pub fn nation_to_col(n: Nation) -> &'static str {
    nation_label(n)
}

pub fn nation_from_col(s: &str) -> Option<Nation> {
    nation_from_label(s)
}

/// 活动卡组（软删行在 kz-store 层被 WHERE 过滤，不进本模型）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub id: String,
    pub name: String,
    /// [`MODE_OFFICIAL`]；DIY 模式 M9 启用（§9.2 mode 列）。
    pub mode: String,
    pub main_nation: Nation,
    /// 盟国必选且 ≠ 主国（决策 #30——规则校验在 T30，模型层不设防）。
    pub ally_nation: Nation,
    /// 总部占位名；None = 用 [`crate::index::OfficialData::hq_default`] 的国家默认映射。
    pub hq_name: Option<String>,
    /// 卡码 → 张数（不含总部占位）。BTreeMap = json 输出按键稳定序。
    pub cards: BTreeMap<String, u8>,
    /// 封面卡；None = 渲染时按旧库规则从主国卡池取（T27）。
    pub cover_card_id: Option<String>,
    pub highlighted: bool,
    /// 自定义上限；None = 用 T30 规则默认（主 39 / 盟 12 / 盟国禁金）。DIY 卡组 M9 起用。
    pub main_cap: Option<u16>,
    pub ally_cap: Option<u16>,
    pub ally_gold_allowed: Option<bool>,
    /// ISO8601 UTC（kz-store 注入）。
    pub created_at: String,
    pub updated_at: String,
}

/// 卡表运算（任务卡步骤 1「增删改查纯函数」）。
impl Deck {
    /// 某卡当前张数。
    pub fn card_count(&self, code: &str) -> u8 {
        self.cards.get(code).copied().unwrap_or(0)
    }

    /// 主卡总张数（Σ 张数；总部占位不在卡表，天然不计——T30 的「39 不含总部」口径）。
    /// 饱和相加：脏数据（手改库 / 外部导入）不该让这里 debug panic、release 回绕成小数。
    pub fn total_count(&self) -> u16 {
        self.cards
            .values()
            .fold(0u16, |acc, &n| acc.saturating_add(n as u16))
    }

    /// 加 n 张（已有则累加，饱和到 u8::MAX）。
    pub fn add_card(&mut self, code: &str, n: u8) {
        let e = self.cards.entry(code.to_string()).or_insert(0);
        *e = e.saturating_add(n);
    }

    /// 减 n 张；减到 0 移除键（列表与 json 不留 0 张条目）。
    pub fn remove_card(&mut self, code: &str, n: u8) {
        if let Some(cur) = self.cards.get_mut(code) {
            *cur = cur.saturating_sub(n);
            if *cur == 0 {
                self.cards.remove(code);
            }
        }
    }

    /// 直设张数；0 = 移除。
    pub fn set_card(&mut self, code: &str, n: u8) {
        if n == 0 {
            self.cards.remove(code);
        } else {
            self.cards.insert(code.to_string(), n);
        }
    }
}

/// 下一个默认名称「苏联卡组 N」：在已有名称里找同前缀的最大 N + 1（任务卡步骤 2）。
/// 只认「{主国标签}卡组 N」整名（尾部多余的不会被 strip + parse 接受）。
pub fn next_default_name(existing: &[String], nation: Nation) -> String {
    let prefix = format!("{}卡组 ", nation_label(nation));
    let max = existing
        .iter()
        .filter_map(|n| n.strip_prefix(&prefix))
        .filter_map(|tail| tail.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", max + 1)
}

/// 卡组总上限（展示口径）= 卡表 39 张 + 总部占位 1（决策 #30；#89 修正为「39 是卡表总数，
/// 盟国 12 是它的子集」）。界面 `n / 40` 用这个；规则判定用 [`DECK_CAP_CARDS`]。
pub const DECK_CAP_TOTAL: u16 = 40;
/// 卡表张数上限（默认 39，**HQ 占位不计**——决策 #89）。卡组可设 `main_cap` 覆盖。
pub const DECK_CAP_CARDS: u16 = DECK_CAP_TOTAL - 1;
/// 盟国张数上限默认值（39 的子集；卡组可设 `ally_cap` 覆盖）。
pub const ALLY_CAP_DEFAULT: u16 = 12;

/// 该卡组的卡表张数上限（自定义优先，默认 [`DECK_CAP_CARDS`]）。
/// 规则引擎与界面页脚共用这一处，避免 39 这个字面量散落各页。
pub fn cap_cards(deck: &Deck) -> u16 {
    deck.main_cap.unwrap_or(DECK_CAP_CARDS)
}

/// 该卡组的盟国张数上限（自定义优先，默认 [`ALLY_CAP_DEFAULT`]）。
pub fn cap_ally(deck: &Deck) -> u16 {
    deck.ally_cap.unwrap_or(ALLY_CAP_DEFAULT)
}

/// 导出/展示规范顺序（决策 #95①）：费用升序 → 卡名 → id；未知卡码（DIY / 脏数据）排末尾。
/// 卡组图（T45）、文本卡表（T42/T46）共用同一排序；界面清单默认「费用升序」同口径。
pub fn ordered_entries(deck: &Deck, data: &crate::index::OfficialData) -> Vec<(String, u8)> {
    let mut v: Vec<(String, u8)> = deck.cards.iter().map(|(id, &n)| (id.clone(), n)).collect();
    v.sort_by(|a, b| entry_key(data, &a.0).cmp(&entry_key(data, &b.0)));
    v
}

/// 排序键：费用 → 卡名 → id（未知卡码费用记 `u8::MAX`、名称记 id）。
fn entry_key<'d, 'i: 'd>(
    data: &'d crate::index::OfficialData,
    id: &'i str,
) -> (u8, &'d str, &'i str) {
    match data.card(id) {
        Some(c) => (c.cost.unwrap_or(0), c.name.as_str(), id),
        None => (u8::MAX, id, id),
    }
}

/// 国家行文本。默认双名「苏联 + 美国」（样机 05 交互源 F.deckCards 口径）；`only_ally = true` 只显盟国名
/// （决策 #41 条件化，需求方 2026-12-12 拍板：筛选面板点了主国后才只显盟国，
/// 接线在 T49 筛选面板；主国图标恒保留 = #45）。盟国缺省等于主国时只显一国（防脏数据）。
pub fn nation_line(main: Nation, ally: Nation, only_ally: bool) -> String {
    if ally == main {
        nation_label(main).to_string()
    } else if only_ally {
        nation_label(ally).to_string()
    } else {
        format!("{} + {}", nation_label(main), nation_label(ally))
    }
}

/// 未设封面的卡组封面（product-spec 42；旧库规则 = 按卡组序号在主国卡池里循环取）。
/// `pool` = 主国可构筑卡 id 的稳定序列（调用方排序后传入，同序号同封面）。
/// 空池返回 None → UI 画灰底占位（坑 #35 同款确定性，不出现空图崩帧）。
pub fn deck_cover_pick(pool: &[String], deck_index: usize) -> Option<String> {
    if pool.is_empty() {
        None
    } else {
        Some(pool[deck_index % pool.len()].clone())
    }
}

/// 卡组库排序（T29 口径：高亮在前，其余按更新时间新→旧；同刻更新的保持入参序）。
/// 界面缓存与接口列表共用——两处各排各的，同一份数据在界面和接口里顺序就会不同。
pub fn sort_for_library(decks: &mut [Deck]) {
    decks.sort_by(|a, b| {
        b.highlighted
            .cmp(&a.highlighted)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
}

/// 卡组搜索（product-spec 98）：卡组名 / 主国名 / 盟国名含查询子串（大小写不敏感）。
/// 返回命中下标（保持入参序）；空查询 = 空（下拉不出，与卡牌模式口径一致）。
pub fn deck_search_hits(decks: &[Deck], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    decks
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.name.to_lowercase().contains(&q)
                || nation_label(d.main_nation).contains(&q)
                || nation_label(d.ally_nation).contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

/// 卡组库高亮彩蛋（决策 #69，需求方 2026-12-12 逐轮拍板写死，勿参数化）：被高亮的
/// 苏联主国卡组，卡表含「伟大的卫国战争」(great_patriotic_war) 或「小国成员」
/// (minority_recruits) **任意 1 张**即触发（需求方明示：无数量叠加要求）。
/// 触发后信息条整条 = 苏联国旗样式（红底 + 金色锤镰★图案，无任何文字信息）。
pub fn is_soviet_flag_egg(deck: &Deck) -> bool {
    deck.highlighted
        && deck.main_nation == Nation::SovietUnion
        && (deck.card_count("great_patriotic_war") >= 1
            || deck.card_count("minority_recruits") >= 1)
}

// ===== 规则引擎（T30；决策 #30/#33 口径；DIY 自定义上限从 Deck 三个 Option 取，None = 默认）=====

/// 同名上限：铁 4 / 铜 3 / 银 2 / 金 1。
pub fn copy_cap(rarity: crate::model::Rarity) -> u8 {
    use crate::model::Rarity::*;
    match rarity {
        Iron => 4,
        Bronze => 3,
        Silver => 2,
        Gold => 1,
    }
}

/// 违规项（UI 显示原因用；Display 中文）。
#[derive(Debug, Clone, PartialEq)]
pub enum Violation {
    MainCap { count: u16, cap: u16 },
    AllyCap { count: u16, cap: u16 },
    CopyCap { code: String, count: u8, cap: u8 },
    NationNotAllowed { code: String },
    NotBuildable { code: String },
    AllyGold { code: String },
    AllyMissing,
    AllyEqMain,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MainCap { count, cap } => write!(f, "卡组 {count} 张超过总数上限 {cap}"),
            Self::AllyCap { count, cap } => write!(f, "盟国卡 {count} 张超过上限 {cap}"),
            Self::CopyCap { code, count, cap } => write!(f, "{code} {count} 张超过同名上限 {cap}"),
            Self::NationNotAllowed { code } => write!(f, "{code} 不属于主国/盟国/中立"),
            Self::NotBuildable { code } => write!(f, "{code} 不可构筑（衍生物/老兵）"),
            Self::AllyGold { code } => write!(f, "{code} 是盟国金卡"),
            Self::AllyMissing => write!(f, "尚未选择盟国"),
            Self::AllyEqMain => write!(f, "盟国不能与主国相同"),
        }
    }
}

/// 整卡组违规列表（product-spec 39 口径基础上的 T30 实装；脏卡码跳过不崩）。
pub fn validate_deck(deck: &Deck, data: &crate::index::OfficialData) -> Vec<Violation> {
    let mut out = Vec::new();
    if deck.ally_nation == deck.main_nation {
        out.push(Violation::AllyEqMain);
    }
    // main_cap 语义 = 卡组**总卡数**上限（默认 39，HQ 不计）；ally 12 是它的子集。
    let main_cap = cap_cards(deck);
    let ally_cap = cap_ally(deck);
    let ally_gold_ok = deck.ally_gold_allowed.unwrap_or(false);
    let mut ally_n = 0u16;
    for (code, &n) in &deck.cards {
        let Some(&idx) = data.by_id.get(code) else {
            continue;
        };
        let card = &data.cards[idx];
        if !card.buildable() {
            out.push(Violation::NotBuildable { code: code.clone() });
        }
        let ally_side = card.nation == deck.ally_nation && card.nation != deck.main_nation;
        if card.nation != deck.main_nation
            && card.nation != deck.ally_nation
            && card.nation != crate::model::Nation::Neutral
        {
            out.push(Violation::NationNotAllowed { code: code.clone() });
        }
        if ally_side && card.rarity == crate::model::Rarity::Gold && !ally_gold_ok {
            out.push(Violation::AllyGold { code: code.clone() });
        }
        let cap = copy_cap(card.rarity);
        if n > cap {
            out.push(Violation::CopyCap {
                code: code.clone(),
                count: n,
                cap,
            });
        }
        if ally_side {
            ally_n += n as u16;
        }
    }
    // 总数按卡表全部张数（含未知/DIY 码，不能被脏码少算）；HQ 不在卡表。
    let total = deck.total_count();
    if total > main_cap {
        out.push(Violation::MainCap {
            count: total,
            cap: main_cap,
        });
    }
    if ally_n > ally_cap {
        out.push(Violation::AllyCap {
            count: ally_n,
            cap: ally_cap,
        });
    }
    out
}

/// 主卡 / 盟国卡张数（编辑器底部「主国 n · 盟国 n」；中立算主卡侧，与 [`can_add`]
/// 和 [`validate_deck`] 同口径）。未知卡码跳过不崩。
pub fn side_counts(deck: &Deck, data: &crate::index::OfficialData) -> (u16, u16) {
    let (mut main_n, mut ally_n) = (0u16, 0u16);
    for (code, &n) in &deck.cards {
        let Some(&idx) = data.by_id.get(code) else {
            continue;
        };
        let card = &data.cards[idx];
        if card.nation == deck.ally_nation && card.nation != deck.main_nation {
            ally_n += n as u16;
        } else {
            main_n += n as u16;
        }
    }
    (main_n, ally_n)
}

/// 费用曲线（产品 54；旧库 `deck-edit.js::costCurveData` 口径）：0–6 费各一桶、
/// 7 费及以上并入末桶；同时统计单位 / 指令 / 反制张数。未知卡码（DIY / 脏数据）跳过，
/// 总部占位不在卡表、天然不计。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostCurve {
    /// `bins[0..=6]` = 该费用张数，`bins[7]` = 7 费及以上。
    pub bins: [u16; 8],
    pub unit: u16,
    pub order: u16,
    pub counter: u16,
}

impl CostCurve {
    /// 峰值（柱高缩放用；空卡组 = 0）。
    pub fn peak(&self) -> u16 {
        self.bins.iter().copied().max().unwrap_or(0)
    }
}

/// 类型排序档：单位 0 / 反制 1 / 指令 2 / 其他 3。旧库按 `localeCompare("zh")` 拼音序
/// （单 dan < 反 fan < 指 zhi），无拼音库故取同序固定档；同档内由调用方按费用 + 卡名兜底。
pub fn card_kind_rank(card_type: &str) -> u8 {
    if card_type.ends_with("单位") {
        0
    } else if card_type == "反制" {
        1
    } else if card_type == "指令" {
        2
    } else {
        3
    }
}

pub fn cost_curve(deck: &Deck, data: &crate::index::OfficialData) -> CostCurve {
    let mut curve = CostCurve::default();
    for (code, &n) in &deck.cards {
        if n == 0 {
            continue;
        }
        let Some(card) = data.card(code) else {
            continue;
        };
        let bucket = card.cost.unwrap_or(0).min(7) as usize;
        curve.bins[bucket] = curve.bins[bucket].saturating_add(n as u16);
        let n = n as u16;
        match card_kind_rank(&card.card_type) {
            0 => curve.unit = curve.unit.saturating_add(n),
            1 => curve.counter = curve.counter.saturating_add(n),
            2 => curve.order = curve.order.saturating_add(n),
            _ => {}
        }
    }
    curve
}

/// 单张卡能否加入（can_add：加 1 张后的即时判定；Err = 中文原因）。
/// 中立卡算主卡侧（39 总量内）。DIY 模式（[`MODE_DIY`]）放开国家限制。
pub fn can_add(
    card: &crate::model::Card,
    deck: &Deck,
    data: &crate::index::OfficialData,
    current_count: u8,
) -> Result<(), String> {
    if !card.buildable() {
        return Err("不可构筑（衍生物/老兵）".into());
    }
    can_add_side(
        card.nation,
        card.rarity,
        deck,
        data,
        current_count,
        deck.mode == MODE_DIY,
    )
}

/// 卡片视图（官方 / DIY）版的 can_add：候选区两种条目共用一套规则
/// （决策 #81 编辑器 = 卡牌库同款数据源，DIY 三态保留）。
pub fn can_add_entry(
    entry: &crate::diy::CardEntry<'_>,
    deck: &Deck,
    data: &crate::index::OfficialData,
    current_count: u8,
) -> Result<(), String> {
    match entry {
        crate::diy::CardEntry::Official(c) => can_add(c, deck, data, current_count),
        crate::diy::CardEntry::Diy(d) => {
            // shortcut: DIY 卡码不在官方索引里，主/盟侧张数只统计官方卡；M9 接 DIY 库时补。
            can_add_side(
                d.nation,
                d.rarity,
                deck,
                data,
                current_count,
                deck.mode == MODE_DIY,
            )
        }
    }
}

/// 国家 / 稀有度维度规则（官方卡与 DIY 卡共用）。`unrestricted_nation` = DIY 模式。
fn can_add_side(
    nation: crate::model::Nation,
    rarity: crate::model::Rarity,
    deck: &Deck,
    data: &crate::index::OfficialData,
    current_count: u8,
    unrestricted_nation: bool,
) -> Result<(), String> {
    use crate::model::{Nation, Rarity};
    let ally_side = nation == deck.ally_nation && nation != deck.main_nation;
    if !unrestricted_nation && nation != deck.main_nation && !ally_side && nation != Nation::Neutral
    {
        return Err("不属于主国/盟国/中立".into());
    }
    if ally_side && rarity == Rarity::Gold && !deck.ally_gold_allowed.unwrap_or(false) {
        return Err("盟国金卡".into());
    }
    let cap = copy_cap(rarity);
    if current_count + 1 > cap {
        return Err(format!("同名上限 {cap} 张"));
    }
    // 盟国子上限（≤12）先判，再判卡组总数上限（39，含盟国；HQ 不占）。
    // 旧库 `deck-rules.json`：total 40 含 HQ = 39 张卡 + HQ 1；allyMax 12 是 39 的子集。
    let (_, ally_n) = side_counts(deck, data);
    if ally_side {
        let ally_cap = cap_ally(deck);
        if ally_n + 1 > ally_cap {
            return Err(format!("盟国 {ally_cap} 张上限"));
        }
    }
    let total_cap = cap_cards(deck);
    let total = deck.total_count();
    if total + 1 > total_cap {
        return Err(format!("卡组总数 {total_cap} 张上限"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> Deck {
        Deck {
            id: "d1".into(),
            name: "苏联卡组 1".into(),
            mode: MODE_OFFICIAL.into(),
            main_nation: Nation::SovietUnion,
            ally_nation: Nation::UnitedStates,
            hq_name: None,
            cards: BTreeMap::new(),
            cover_card_id: None,
            highlighted: false,
            main_cap: None,
            ally_cap: None,
            ally_gold_allowed: None,
            created_at: "2026-12-12T00:00:00Z".into(),
            updated_at: "2026-12-12T00:00:00Z".into(),
        }
    }

    #[test]
    fn card_table_ops() {
        let mut d = deck();
        d.add_card("7Z", 3);
        d.add_card("7Z", 2); // 饱和累加到 5
        assert_eq!(d.card_count("7Z"), 5);
        assert_eq!(d.total_count(), 5);
        d.remove_card("7Z", 2);
        assert_eq!(d.card_count("7Z"), 3);
        d.remove_card("7Z", 3);
        assert_eq!(d.card_count("7Z"), 0);
        assert!(!d.cards.contains_key("7Z"), "减到 0 必须移除键");
        d.remove_card("XX", 1); // 不存在的卡：无操作不 panic
        d.set_card("AB", 2);
        d.set_card("AB", 0); // set 0 = 移除
        assert!(!d.cards.contains_key("AB"));
        assert_eq!(d.total_count(), 0);
    }

    /// 脏数据（手改库 / 外部导入）不能让总数在 debug 下 panic、release 下回绕。
    #[test]
    fn total_count_saturates() {
        let mut d = deck();
        for i in 0..1000 {
            d.cards.insert(format!("c{i}"), 255);
        }
        assert_eq!(d.total_count(), u16::MAX);
    }

    #[test]
    fn default_name_sequence() {
        assert_eq!(next_default_name(&[], Nation::SovietUnion), "苏联卡组 1");
        let one = vec!["苏联卡组 1".to_string()];
        assert_eq!(next_default_name(&one, Nation::SovietUnion), "苏联卡组 2");
        let gap = vec!["苏联卡组 1".to_string(), "苏联卡组 3".to_string()];
        assert_eq!(next_default_name(&gap, Nation::SovietUnion), "苏联卡组 4");
        // 别国前缀与「卡组 」裸名不计入本前缀
        let mixed = vec!["美国卡组 9".to_string(), "我的卡组".to_string()];
        assert_eq!(next_default_name(&mixed, Nation::SovietUnion), "苏联卡组 1");
    }

    #[test]
    fn nation_col_roundtrip() {
        let n = Nation::SovietUnion;
        assert_eq!(nation_to_col(n), "苏联");
        assert_eq!(nation_from_col(nation_to_col(n)), Some(n));
        assert_eq!(nation_from_col("不是国家"), None);
    }

    #[test]
    fn nation_line_and_cover_and_search() {
        // 双名 / 条件化单名 / 脏数据防御
        assert_eq!(
            nation_line(Nation::SovietUnion, Nation::UnitedStates, false),
            "苏联 + 美国"
        );
        assert_eq!(
            nation_line(Nation::SovietUnion, Nation::UnitedStates, true),
            "美国"
        );
        assert_eq!(
            nation_line(Nation::SovietUnion, Nation::SovietUnion, false),
            "苏联"
        );
        // 封面循环取：序号越界回绕、空池 None
        let pool = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(deck_cover_pick(&pool, 0).unwrap(), "a");
        assert_eq!(deck_cover_pick(&pool, 3).unwrap(), "a");
        assert_eq!(deck_cover_pick(&pool, 4).unwrap(), "b");
        assert_eq!(deck_cover_pick(&[], 0), None);
        // 搜索：名称 / 主国 / 盟国三路命中，空查询空
        let decks = vec![deck(), {
            let mut d = deck();
            d.id = "d2".into();
            d.name = "英美防线".into();
            d.main_nation = Nation::UnitedKingdom;
            d
        }];
        assert_eq!(deck_search_hits(&decks, "苏联").len(), 1);
        assert_eq!(deck_search_hits(&decks, "英国").len(), 1);
        assert_eq!(deck_search_hits(&decks, "美国").len(), 2); // 双卡的盟国都是美国
        assert_eq!(deck_search_hits(&decks, "防线").len(), 1);
        assert!(deck_search_hits(&decks, "").is_empty());
        assert!(deck_search_hits(&decks, "法国").is_empty());
    }

    #[test]
    fn soviet_flag_egg() {
        // 触发：高亮 + 苏联主国 + 两卡任意 1 张（无数量叠加）
        let mut d = deck();
        assert!(!is_soviet_flag_egg(&d));
        d.highlighted = true;
        assert!(!is_soviet_flag_egg(&d), "无触发卡不高亮彩蛋");
        d.add_card("great_patriotic_war", 1);
        assert!(is_soviet_flag_egg(&d));
        d.remove_card("great_patriotic_war", 1);
        d.add_card("minority_recruits", 1);
        assert!(is_soviet_flag_egg(&d), "小国成员同样触发");
        // 数量叠加不改变判定（1 张与 3 张同判）
        d.add_card("minority_recruits", 2);
        assert!(is_soviet_flag_egg(&d));
        d.remove_card("minority_recruits", 3);
        assert!(!is_soviet_flag_egg(&d));
        // 非高亮 / 非苏联主国不触发
        d.add_card("great_patriotic_war", 1);
        d.highlighted = false;
        assert!(!is_soviet_flag_egg(&d));
        d.highlighted = true;
        d.main_nation = Nation::UnitedKingdom;
        assert!(!is_soviet_flag_egg(&d));
    }
}
