//! T30 规则引擎矩阵测试：每条规则正例 + 反例 + 组合（任务卡验收口径）。
//! 卡样从官方数据动态取（数据更新不破测试）。

use std::{fs::File, path::PathBuf};

use kz_core::{
    deck::{
        can_add, can_add_entry, copy_cap, cost_curve, next_default_name, side_counts,
        validate_deck, Violation, DECK_CAP_TOTAL,
    },
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader, Card,
    CardEntry, Deck, DiyCard, Nation, OfficialData, Rarity, MODE_DIY, MODE_OFFICIAL,
};
use std::collections::BTreeMap;

fn data_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn load_all() -> OfficialData {
    let root = data_root();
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

fn deck_of(main: Nation, ally: Nation) -> Deck {
    Deck {
        id: "d".into(),
        name: next_default_name(&[], main),
        mode: MODE_OFFICIAL.into(),
        main_nation: main,
        ally_nation: ally,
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

fn find<'a>(data: &'a OfficialData, f: &impl Fn(&Card) -> bool) -> &'a Card {
    data.cards
        .iter()
        .find(|c| f(c))
        .expect("测试前提：官方数据存在满足条件的卡")
}

#[test]
fn copy_cap_table() {
    assert_eq!(copy_cap(Rarity::Iron), 4);
    assert_eq!(copy_cap(Rarity::Bronze), 3);
    assert_eq!(copy_cap(Rarity::Silver), 2);
    assert_eq!(copy_cap(Rarity::Gold), 1);
    assert_eq!(DECK_CAP_TOTAL, 40);
}

#[test]
fn ally_eq_main_and_missing_guard() {
    let data = load_all();
    // 盟国 = 主国：validate 报 AllyEqMain（模型层不设防 = T30 设防）
    let d = deck_of(Nation::SovietUnion, Nation::SovietUnion);
    assert!(validate_deck(&d, &data).contains(&Violation::AllyEqMain));
    // 盟国缺选在模型层表示为 ally == main 同款状态——引擎只出一条，UI 文案由 Display 给
}

#[test]
fn copy_limit_per_rarity() {
    let data = load_all();
    let iron = find(&data, &|c: &Card| {
        c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable()
    });
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    for _ in 0..4 {
        d.add_card(&iron.id, 1); // 铁 4 = 顶格合规
    }
    assert!(
        !validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::CopyCap { .. })),
        "铁卡 4 张合规"
    );
    d.add_card(&iron.id, 1); // 第 5 张 = 超上限
    assert!(validate_deck(&d, &data).iter().any(|v| matches!(
        v,
        Violation::CopyCap {
            count: 5,
            cap: 4,
            ..
        }
    )));
    // 金卡 1 张顶格、2 张超
    let gold = find(&data, &|c: &Card| {
        c.nation == Nation::SovietUnion && c.rarity == Rarity::Gold && c.buildable()
    });
    let mut d2 = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    d2.add_card(&gold.id, 1);
    assert!(!validate_deck(&d2, &data)
        .iter()
        .any(|v| matches!(v, Violation::CopyCap { .. })));
    d2.add_card(&gold.id, 1);
    assert!(validate_deck(&d2, &data).iter().any(|v| matches!(
        v,
        Violation::CopyCap {
            count: 2,
            cap: 1,
            ..
        }
    )));
}

#[test]
fn nation_and_buildable_rules() {
    let data = load_all();
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    // 国家不合法（法国卡）
    let french = find(&data, &|c: &Card| {
        c.nation == Nation::France && c.buildable()
    });
    d.add_card(&french.id, 1);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::NationNotAllowed { .. })));
    // 不可构筑（老兵：playable 存在但 category 非官方——找 veteran id 特征）
    let nonbuild = find(&data, &|c: &Card| !c.buildable());
    d.add_card(&nonbuild.id, 1);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::NotBuildable { .. })));
    // 中立卡合法（若数据存在中立可构筑卡）
    if let Some(neu) = data
        .cards
        .iter()
        .find(|c| c.nation == Nation::Neutral && c.buildable())
    {
        let mut d2 = deck_of(Nation::SovietUnion, Nation::UnitedStates);
        d2.add_card(&neu.id, 1);
        assert!(!validate_deck(&d2, &data)
            .iter()
            .any(|v| matches!(v, Violation::NationNotAllowed { .. })));
    }
}

#[test]
fn ally_gold_rule() {
    let data = load_all();
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let us_gold = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Gold && c.buildable()
    });
    d.add_card(&us_gold.id, 1);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::AllyGold { .. })));
    // 开 ally_gold_allowed = 合规（DIY 参数位生效路径）
    let mut d2 = d.clone();
    d2.ally_gold_allowed = Some(true);
    assert!(!validate_deck(&d2, &data)
        .iter()
        .any(|v| matches!(v, Violation::AllyGold { .. })));
}

#[test]
fn total_caps_39_and_12() {
    let data = load_all();
    // 主卡 39 合规、+1 = MainCap（39 张铁卡同名会超 4 —— 用多张不同铁卡堆）
    let irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable())
        .take(10)
        .collect();
    assert!(irons.len() >= 10, "前提：苏联铁卡 ≥10 张");
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let mut remaining = 39u16;
    for (i, c) in irons.iter().enumerate() {
        let take = remaining.min(4);
        if take == 0 {
            break;
        }
        d.add_card(&c.id, take as u8);
        remaining -= take;
        let _ = i;
    }
    assert_eq!(remaining, 0, "前提：10 张铁卡 ×4 足够 39");
    let vs = validate_deck(&d, &data);
    assert!(
        !vs.iter().any(|v| matches!(v, Violation::MainCap { .. })),
        "39 合规"
    );
    assert!(
        !vs.iter().any(|v| matches!(v, Violation::CopyCap { .. })),
        "每码 ≤4"
    );
    // +1 → 40 = MainCap
    d.add_card(&irons[0].id, 1); // 该码会到 5 = CopyCap 也出现，MainCap 必现
    let vs = validate_deck(&d, &data);
    assert!(vs
        .iter()
        .any(|v| matches!(v, Violation::MainCap { count: 40, cap: 39 })));

    // 盟国 12 合规 / 13 = AllyCap
    let us_iron: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::UnitedStates && c.rarity == Rarity::Iron && c.buildable())
        .take(4)
        .collect();
    let mut d2 = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    d2.add_card(&us_iron[0].id, 4);
    d2.add_card(&us_iron[1].id, 4);
    d2.add_card(&us_iron[2].id, 4);
    assert!(!validate_deck(&d2, &data)
        .iter()
        .any(|v| matches!(v, Violation::AllyCap { .. })));
    d2.add_card(&us_iron[3].id, 1);
    assert!(validate_deck(&d2, &data)
        .iter()
        .any(|v| matches!(v, Violation::AllyCap { count: 13, cap: 12 })));
}

#[test]
fn can_add_matrix() {
    let data = load_all();
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let sov_iron = find(&data, &|c: &Card| {
        c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable()
    });
    let us_gold = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Gold && c.buildable()
    });
    let french = find(&data, &|c: &Card| {
        c.nation == Nation::France && c.buildable()
    });
    // 正例：苏联铁卡可入苏美卡组
    assert!(can_add(sov_iron, &d, &data, 0).is_ok());
    // 反例：第 5 张同码
    assert!(can_add(sov_iron, &d, &data, 4).is_err());
    // 反例：盟国金卡
    assert!(can_add(us_gold, &d, &data, 0).is_err());
    // 反例：法国卡
    assert!(can_add(french, &d, &data, 0).is_err());
    // 自定义上限（DIY 参数位）：main_cap Some(1) → 第 2 张拒绝
    let mut d2 = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    d2.main_cap = Some(1);
    assert!(can_add(sov_iron, &d2, &data, 0).is_ok());
    d2.add_card(&sov_iron.id, 1); // 总量顶格 = 1
    assert!(can_add(sov_iron, &d2, &data, 1).is_err());
    // 脏码不计入总量（卡表含未知码不 panic）
    d.cards.insert("not_a_card".into(), 3);
    assert!(can_add(sov_iron, &d, &data, 0).is_ok());
}

/// 决策 #82：DIY 模式放开国家限制；官方卡与 DIY 卡共用同名/上限规则。
#[test]
fn diy_mode_unrestricted_nation_and_diy_entries() {
    let data = load_all();
    let french = find(&data, &|c: &Card| {
        c.nation == Nation::France && c.buildable()
    });
    let mut ofic = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    assert!(
        can_add(french, &ofic, &data, 0).is_err(),
        "官方模式禁别国卡"
    );
    ofic.mode = MODE_DIY.into();
    assert!(can_add(french, &ofic, &data, 0).is_ok(), "DIY 放开国家");

    // DIY 卡：官方模式下仍受国家限制，DIY 模式下可入；同名上限按稀有度。
    let diy = DiyCard {
        code: "202612131200TEST".into(),
        name: "测试 DIY".into(),
        nation: Nation::France,
        cost: Some(2),
        action_cost: None,
        attack: None,
        defense: None,
        rarity: Rarity::Iron,
        card_type: "指令".into(),
        series: "DIY".into(),
        text: String::new(),
        keywords: Vec::new(),
        thumb_rel: String::new(),
        layout: serde_json::Value::Null,
    };
    let entry = CardEntry::Diy(&diy);
    assert!(
        can_add_entry(&entry, &ofic, &data, 0).is_ok(),
        "DIY 模式 DIY 卡可入"
    );
    assert!(can_add_entry(
        &entry,
        &deck_of(Nation::SovietUnion, Nation::UnitedStates),
        &data,
        0
    )
    .is_err());
    assert!(
        can_add_entry(&entry, &ofic, &data, 4).is_err(),
        "铁卡同名上限 4"
    );
}

#[test]
fn side_counts_neutral_on_main_side() {
    let data = load_all();
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let sov = find(&data, &|c| c.nation == Nation::SovietUnion).id.clone();
    let us = find(&data, &|c| c.nation == Nation::UnitedStates)
        .id
        .clone();
    let neu = find(&data, &|c| c.nation == Nation::Neutral).id.clone();
    d.add_card(&sov, 2);
    d.add_card(&us, 3);
    d.add_card(&neu, 1);
    assert_eq!(side_counts(&d, &data), (3, 3), "中立算主卡侧");
    d.cards.insert("not_a_card".into(), 5);
    assert_eq!(side_counts(&d, &data), (3, 3), "脏码跳过不崩");
}

/// T39 费用曲线：0–6 分桶 + 7 费及以上并末桶；单位 / 指令 / 反制按张数统计；
/// 未知卡码与无费用卡的处理（产品 54）。
#[test]
fn cost_curve_buckets_and_kinds() {
    let data = load_all();
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let unit = find(&data, &|c| {
        c.buildable() && c.cost == Some(2) && c.card_type.ends_with("单位")
    })
    .id
    .clone();
    let order = find(&data, &|c| c.buildable() && c.card_type == "指令")
        .id
        .clone();
    let counter = find(&data, &|c| {
        c.buildable() && c.card_type == "反制" && c.cost == Some(1)
    })
    .id
    .clone();
    let high = find(&data, &|c| c.buildable() && c.cost == Some(10))
        .id
        .clone();
    d.add_card(&unit, 2);
    d.add_card(&order, 3);
    d.add_card(&counter, 1);
    d.add_card(&high, 1);
    d.add_card("diy_unknown_code", 2); // 未知码跳过（DIY / 脏数据）

    let curve = cost_curve(&d, &data);
    // 单卡卡组验证「进自己的费用桶」与 7 费及以上并末桶；总表只验合计与类型统计。
    let order_bin = data.card(&order).unwrap().cost.unwrap_or(0).min(7) as usize;
    let mut only_order = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    only_order.add_card(&order, 3);
    assert_eq!(cost_curve(&only_order, &data).bins[order_bin], 3);
    let mut only_high = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    only_high.add_card(&high, 1);
    assert_eq!(cost_curve(&only_high, &data).bins[7], 1, "10 费进 7+ 桶");
    assert_eq!(curve.bins[2], 2, "2 费桶");
    assert_eq!(curve.bins[1], 1, "反制 1 费桶");
    assert_eq!(
        curve.bins.iter().sum::<u16>(),
        7,
        "分桶合计 = 已知卡张数（未知码不计）"
    );
    // 10 费那张可能是指令（数据事实：小国成员 = 指令），故期望值按它的实际类型加一。
    let high_order = u16::from(data.card(&high).unwrap().card_type == "指令");
    assert_eq!(
        (curve.unit, curve.order, curve.counter),
        (2, 3 + high_order, 1)
    );

    // 空卡组全零（曲线弹窗无数据分支）。
    assert_eq!(
        cost_curve(&deck_of(Nation::SovietUnion, Nation::UnitedStates), &data).peak(),
        0
    );
}
