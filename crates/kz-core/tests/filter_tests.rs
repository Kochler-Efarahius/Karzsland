//! filter 域单测（T16）：真实 `data/` 全量加载，覆盖每组筛选、反选、关系组语义、
//! 系列顺序表基线与英文搜索。数字 = 2026-12-09 迁移基线（1745/403/1612，决策 #32/#33）。

use std::collections::BTreeSet;
use std::fs::File;
use std::path::PathBuf;

use kz_core::{
    has_relation_flag, load_hq_placeholders_from_reader, load_official_from_reader,
    load_relations_from_reader, search_matches, series_rank, sort_hits, CategoryFilter, Dim,
    FilterState, Nation, OfficialData, RELATION_LABELS, SERIES_ORDER,
};

fn load_all() -> OfficialData {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let cards = load_official_from_reader(
        File::open(root.join("官方导出_official/cards.jsonl")).expect("打开 cards.jsonl"),
    )
    .expect("解析 cards");
    let relations = load_relations_from_reader(
        File::open(root.join("官方导出_official/relations.jsonl")).expect("打开 relations.jsonl"),
    )
    .expect("解析 relations");
    let hqs = load_hq_placeholders_from_reader(
        File::open(root.join("AI索引_ai-index/hqs.json")).expect("打开 hqs.json"),
    )
    .expect("解析 hqs");
    OfficialData::build(cards, relations, hqs).expect("构建索引")
}

fn hits_matching(data: &OfficialData, f: &FilterState) -> Vec<usize> {
    data.cards
        .iter()
        .enumerate()
        .filter(|(_, c)| f.matches(c))
        .map(|(i, _)| i)
        .collect()
}

/// 基线：数据里出现的系列都在 SERIES_ORDER 表里（任务卡 T16 步骤 4 明文要求）。
#[test]
fn series_order_covers_data() {
    let data = load_all();
    let missing: Vec<&str> = data
        .cards
        .iter()
        .map(|c| c.series.as_str())
        .filter(|s| !SERIES_ORDER.contains(s))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(
        missing.is_empty(),
        "系列不在 SERIES_ORDER 表内: {missing:?}"
    );
}

/// 关系组语义（mirror 旧库 backend/cards.py）：
/// 「老兵」/「衍生物」类别兜底 → 44 老兵卡 / 89 衍生物全带标签；「从属」=「衍生」边两端。
#[test]
fn relation_flags_match_old_lib_semantics() {
    let data = load_all();
    // 标签口径 = 旧库 RELATION_ORDER（从属/老兵/衍生物）。
    assert_eq!(
        RELATION_LABELS,
        ["从属", "老兵", "衍生物"],
        "关系组标签口径"
    );
    // 类别兜底：全部老兵卡带「老兵」标签、全部衍生物带「衍生物」标签。
    for c in &data.cards {
        if c.category == kz_core::Category::Veteran {
            assert!(has_relation_flag(c, "老兵"), "老兵卡缺标签: {}", c.id);
        }
        if c.category == kz_core::Category::Derivative {
            assert!(has_relation_flag(c, "衍生物"), "衍生物缺标签: {}", c.id);
        }
    }
    // 「从属」= 任一端点有「衍生」边（独立重算一遍做交叉核对）。
    let expected: usize = data
        .cards
        .iter()
        .filter(|c| {
            c.from_relations
                .iter()
                .chain(c.to_relations.iter())
                .any(|(_, t)| t == "衍生")
        })
        .count();
    let flagged: usize = data
        .cards
        .iter()
        .filter(|c| has_relation_flag(c, "从属"))
        .count();
    assert_eq!(flagged, expected, "从属标签数应=「衍生」边两端卡数");
    assert!(flagged > 0, "基线数据应存在衍生关系（403 边）");
}

/// 关系筛选：组内多选 = OR、反选 = 整组排除；facet 计数按维度豁免。
#[test]
fn relation_filter_or_and_invert() {
    let data = load_all();
    let mut f = FilterState::default();
    assert_eq!(hits_matching(&data, &f).len(), 1745, "无筛选=全部");

    f.relations.insert("老兵".into());
    let vet = hits_matching(&data, &f).len();
    let vet_expected = data
        .cards
        .iter()
        .filter(|c| has_relation_flag(c, "老兵"))
        .count();
    assert_eq!(vet, vet_expected);
    assert!(vet >= 44, "至少覆盖 44 张老兵卡（实得 {vet}）");

    f.relations.insert("衍生物".into());
    let vet_or_der = hits_matching(&data, &f).len();
    let union_expected = data
        .cards
        .iter()
        .filter(|c| has_relation_flag(c, "老兵") || has_relation_flag(c, "衍生物"))
        .count();
    assert_eq!(vet_or_der, union_expected, "组内 OR");
    assert!(vet_or_der >= vet, "并集不小于单选");

    f.invert = true;
    assert_eq!(
        hits_matching(&data, &f).len(),
        1745 - vet_or_der,
        "反选 = 整组排除"
    );

    // facet 豁免：只挂关系筛选时，按关系维度豁免计数应等于全量（其余维度不误伤）。
    f.invert = false;
    let facet = data
        .cards
        .iter()
        .filter(|c| f.passes_excluding(c, Some(Dim::Relation)))
        .count();
    assert_eq!(facet, 1745, "关系维度豁免 = 不受本组筛选影响");
}

/// 各筛选组 + 反选（移植自 kz-app cards.rs 既有断言；数字 = 决策 #32/#33 口径）。
#[test]
fn filter_groups_and_invert() {
    let data = load_all();
    let mut f = FilterState::default();
    assert_eq!(hits_matching(&data, &f).len(), 1745, "无筛选=全部");
    f.pools.insert("可构筑".into());
    assert_eq!(hits_matching(&data, &f).len(), 1612, "卡池=可构筑 → 官方卡");
    f.pools.clear();
    f.pools.insert("老兵".into());
    assert_eq!(hits_matching(&data, &f).len(), 44, "卡池=老兵");
    f.pools.clear();
    f.pools.insert("衍生物".into());
    assert_eq!(hits_matching(&data, &f).len(), 89, "卡池=衍生物");
    f.pools.clear();
    f.status.insert("预备".into());
    assert_eq!(hits_matching(&data, &f).len(), 712, "现役=预备（决策 #33）");
    f.status.clear();
    f.category = CategoryFilter::Unit;
    let units = data
        .cards
        .iter()
        .filter(|c| c.card_type.ends_with("单位"))
        .count();
    assert_eq!(hits_matching(&data, &f).len(), units, "类别=单位");
    f.category = CategoryFilter::All;
    f.branches.insert("步兵单位".into());
    let inf = data
        .cards
        .iter()
        .filter(|c| c.card_type == "步兵单位")
        .count();
    assert_eq!(hits_matching(&data, &f).len(), inf, "兵种=步兵单位");
    f.branches.clear();
    f.nations.insert(Nation::Germany);
    f.invert = true;
    assert_eq!(
        hits_matching(&data, &f).len(),
        1745 - 293,
        "反选德国 = 排除 293 张"
    );
}

/// 搜索：卡名 / 英文（大小写不敏感）/ 正文三路；空查询 = 全过。
#[test]
fn search_matches_name_english_and_text() {
    let data = load_all();
    let card = data
        .cards
        .iter()
        .find(|c| c.id == "hmas_warramunga")
        .expect("抽样卡 hmas_warramunga");
    assert!(search_matches(card, "瓦拉孟加"), "中文名命中");
    assert!(search_matches(card, "warra"), "英文小写命中");
    assert!(
        search_matches(card, "WARRA"),
        "英文大写命中（大小写不敏感）"
    );
    assert!(!search_matches(card, "绝不出现xyzq"), "无关键词不命中");
    assert!(search_matches(card, ""), "空查询=全过");
}

/// 「推出时间」排序 = 系列顺序（SERIES_ORDER 位次），且全序列非降。
#[test]
fn sort_release_follows_series_order() {
    let data = load_all();
    let mut hits: Vec<usize> = (0..data.cards.len()).collect();
    sort_hits(&data, &mut hits, kz_core::SortKey::Release);
    let mut last = 0usize;
    for &i in &hits {
        let rank = series_rank(&data.cards[i].series);
        assert!(rank >= last, "推出时间排序应按系列顺序非降");
        last = rank;
    }
    // 具体序：基础（0）全部先于军团（1）。
    let first_jun = hits
        .iter()
        .position(|&i| data.cards[i].series == "军团")
        .expect("军团系列存在");
    let last_basic = hits
        .iter()
        .rposition(|&i| data.cards[i].series == "基础")
        .expect("基础系列存在");
    assert!(
        last_basic < first_jun,
        "「基础」全部应排在「军团」之前（{last_basic} vs {first_jun}）"
    );
}

/// remove_value 各维度回程（chips 点击路径）。
#[test]
fn remove_value_round_trip() {
    let data = load_all();
    let mut f = FilterState::default();
    f.nations.insert(Nation::Germany);
    f.costs.insert(3);
    f.relations.insert("从属".into());
    f.series.insert("基础".into());
    f.remove_value(Dim::Nation, "德国");
    f.remove_value(Dim::Cost, "3");
    f.remove_value(Dim::Relation, "从属");
    f.remove_value(Dim::Series, "基础");
    assert_eq!(hits_matching(&data, &f).len(), 1745, "全部移除后回到全量");
    // BTreeSet 里已无残留（空集才等于全量口径）。
    assert!(f.nations.is_empty() && f.costs.is_empty() && f.series.is_empty());
    assert_eq!(f.relations, BTreeSet::<String>::new());
}

/// 「12+」费用桶：≥12 全并入末桶（当前数据 12 费 8 张；未来更高费用自动并入，不加列）。
#[test]
fn cost_bucket_12_plus() {
    let data = load_all();
    let mut f = FilterState::default();
    f.costs.insert(12);
    assert_eq!(hits_matching(&data, &f).len(), 8, "费用 12+ = 12 费的 8 张");
    for c in &data.cards {
        if let Some(v) = c.cost {
            if v >= 12 {
                assert!(
                    f.matches(c),
                    "≥12 费的卡应全部命中 12+ 桶: {} 费 {}",
                    v,
                    c.id
                );
            }
        }
    }
}

/// 套装筛选顺序：正式系列新 → 旧，衍生物 / 中立垫底。
#[test]
fn series_newest_first_order() {
    let mut s: Vec<String> = SERIES_ORDER.iter().map(|s| s.to_string()).collect();
    s.reverse(); // 打乱成旧→新再倒一次，证明排序结果与输入无关
    kz_core::sort_series_newest_first(&mut s);
    assert_eq!(s[0], "战火号召", "最新正式系列应排最前");
    assert_eq!(s[1], "国土阵线");
    assert_eq!(s[13], "基础", "最老正式系列排正式区末尾");
    assert_eq!(s[14], "衍生物", "非常规系列垫底");
    assert_eq!(s[15], "中立");
}

/// 全局搜索结果：限量与名称序（T91 顶栏下拉用）。
#[test]
fn search_hits_limited_and_sorted() {
    let data = load_all();
    let hits = kz_core::search_hits(&data, "T-34", 8);
    assert!(!hits.is_empty() && hits.len() <= 8, "限量 8 条");
    let ok_order = hits.windows(2).all(|w| {
        (data.cards[w[0]].name.clone(), data.cards[w[0]].id.clone())
            <= (data.cards[w[1]].name.clone(), data.cards[w[1]].id.clone())
    });
    assert!(ok_order, "结果按名称序");
    assert!(kz_core::search_hits(&data, "绝不出现xyzq", 8).is_empty());
}

/// 条目域（T18）：DIY 卡在无的维度（现役 / 三池 / 关系）不命中任何所选值；
/// 有的维度（搜索 / 类别 / 费用 / 国家 / 稀有度 / 套装）与官方同口径；反选语义成立。
#[test]
fn card_entry_diy_dims_match_official_semantics() {
    use kz_core::{CardEntry, CategoryFilter, DiyCard};

    let data = load_all();
    let mut f = FilterState::default();
    let diy = DiyCard {
        code: "2026121012000ABC".to_owned(),
        name: "试作一号战车".to_owned(),
        nation: Nation::Germany,
        cost: Some(5),
        action_cost: None,
        attack: Some(3),
        defense: Some(4),
        rarity: kz_core::Rarity::Silver,
        card_type: "坦克单位".to_owned(),
        series: "DIY".to_owned(),
        text: "只能由 DIY 编辑器做出。".to_owned(),
        keywords: vec![],
        thumb_rel: "diy/试作一号战车_thumb.png".to_owned(),
        layout: serde_json::Value::Null,
    };
    let entry = CardEntry::Diy(&diy);

    // 默认全过。
    assert!(f.matches_entry(&entry), "默认筛选下 DIY 卡命中");
    // 搜索：名称 / 正文。
    f.search = "试作".into();
    assert!(f.matches_entry(&entry), "按名称命中");
    f.search = "DIY 编辑器".into();
    assert!(f.matches_entry(&entry), "按正文命中");
    f.search.clear();
    // 类别 / 兵种 / 费用 / 国家 / 稀有度 / 套装。
    f.category = CategoryFilter::Unit;
    assert!(f.matches_entry(&entry));
    f.category = CategoryFilter::default();
    f.branches.insert("坦克单位".into());
    assert!(f.matches_entry(&entry));
    f.costs.insert(5);
    assert!(f.matches_entry(&entry));
    f.nations.insert(Nation::Germany);
    f.rarities.insert(kz_core::Rarity::Silver);
    f.series.insert("DIY".into());
    assert!(f.matches_entry(&entry), "五维同时叠加仍命中");
    // DIY 没有的维度：现役 / 三池 / 关系 → 不命中任何所选值。
    f.status.insert("活跃".into());
    assert!(!f.matches_entry(&entry), "DIY 卡无现役状态");
    f.status.clear();
    f.pools.insert("可构筑".into());
    assert!(
        !f.matches_entry(&entry),
        "DIY 卡不属于三池（决策 #32 官方口径）"
    );
    f.pools.clear();
    f.relations.insert("衍生物".into());
    assert!(!f.matches_entry(&entry), "DIY 卡无关系标签");
    // 反选：排除所选 → DIY 卡保留。先清掉上面叠加的实体维度，只留「关系 + 反选」。
    f.branches.clear();
    f.costs.clear();
    f.nations.clear();
    f.rarities.clear();
    f.series.clear();
    f.invert = true;
    assert!(f.matches_entry(&entry), "反选语义下 DIY 卡保留");
    f.clear();
    // 官方卡走 matches_entry 与 matches 等价（抽样全量核对）。
    for c in &data.cards {
        let e = CardEntry::Official(c);
        assert_eq!(f.matches_entry(&e), f.matches(c), "官方条目等价: {}", c.id);
    }
}

/// 条目域排序（T18）：官方 + DIY 合并命中按费用序，费用 None 末位，名称 / 键 tiebreak。
#[test]
fn sort_entry_hits_mixed_official_and_diy() {
    use kz_core::{CardEntry, DiyCard};

    let data = load_all();
    let diy = DiyCard {
        code: "2026121012000XYZ".to_owned(),
        name: "AAA 试作卡".to_owned(),
        nation: Nation::Neutral,
        cost: Some(1),
        action_cost: None,
        attack: None,
        defense: None,
        rarity: kz_core::Rarity::Iron,
        card_type: "指令".to_owned(),
        series: "DIY".to_owned(),
        text: String::new(),
        keywords: vec![],
        thumb_rel: String::new(),
        layout: serde_json::Value::Null,
    };
    let entries: Vec<CardEntry<'_>> = data
        .cards
        .iter()
        .map(CardEntry::Official)
        .chain(std::iter::once(CardEntry::Diy(&diy)))
        .collect();
    let mut hits: Vec<usize> = (0..entries.len()).collect();
    kz_core::sort_entry_hits(&entries, &mut hits, kz_core::SortKey::Cost);
    // DIY 卡（1 费）应排进 1 费区间：首卡费用 ≤ 1 且不是 0 费段之后乱插。
    let first = &entries[hits[0]];
    assert!(
        first.cost().unwrap_or(u8::MAX) <= 1,
        "合并排序后首条费用 ≤ 1（实得 {:?} {}）",
        first.cost(),
        first.id()
    );
    assert!(
        entries.iter().any(|e| e.id() == "2026121012000XYZ"),
        "条目表里能找到 DIY 卡"
    );
    // 名称序（相对断言——官方卡名有以数字开头的「10.5cm…」，DIY「AAA 试作卡」
    // 应排在「ABCD 包围网」之前，二者都排在以汉字开头的卡名之前）。
    let mut hits2: Vec<usize> = (0..entries.len()).collect();
    kz_core::sort_entry_hits(&entries, &mut hits2, kz_core::SortKey::Name);
    let pos = |pred: &dyn Fn(&kz_core::CardEntry<'_>) -> bool| {
        hits2
            .iter()
            .position(|&i| pred(&entries[i]))
            .expect("目标条目在列")
    };
    let diy_pos = pos(&|e| e.id() == "2026121012000XYZ");
    let abcd_pos = pos(&|e| e.name() == "ABCD 包围网");
    assert!(diy_pos < abcd_pos, "AAA 试作卡按名称序排在 ABCD 之前");
}

/// 池标记（T18 / 紧凑列表灰字）：老兵 / 衍生物带标记，官方本体与 DIY 无。
#[test]
fn pool_marker_follows_category() {
    use kz_core::CardEntry;

    let data = load_all();
    let mut vet = 0;
    let mut der = 0;
    for c in &data.cards {
        let e = CardEntry::Official(c);
        match c.category {
            kz_core::Category::Veteran => {
                assert_eq!(e.pool_marker(), Some("（老兵）"), "{}", c.id);
                vet += 1;
            }
            kz_core::Category::Derivative => {
                assert_eq!(e.pool_marker(), Some("（衍生物）"), "{}", c.id);
                der += 1;
            }
            kz_core::Category::Official => {
                assert_eq!(e.pool_marker(), None, "{}", c.id);
            }
        }
    }
    assert_eq!((vet, der), (44, 89), "基线：老兵 44 / 衍生物 89");
}
