//! T30 规则引擎矩阵测试：每条规则正例 + 反例 + 组合（任务卡验收口径）。
//! 卡样从官方数据动态取（数据更新不破测试）。

use std::{fs::File, path::PathBuf};

use kz_core::{
    deck::{
        can_add, can_add_entry, cap_cards, copy_cap, cost_curve, next_default_name, side_counts,
        validate_deck, Violation, DECK_CAP_TOTAL, DIY_MAIN_CAP_DEFAULT,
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
    // T82b：开关只在 DIY 模式生效（存档位）；官方模式恒禁（#30，任务口径
    // 「39 主 + 盟 12 无金卡只管官方卡组，diy 分支才走自定义上限」）。
    let mut d2 = d.clone();
    d2.ally_gold_allowed = Some(true);
    assert!(
        validate_deck(&d2, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyGold { .. })),
        "官方模式存档开仍禁"
    );
    d2.mode = MODE_DIY.into();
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

/// A3 F1（决策 #82）：validate_deck 与 can_add 同口径——DIY 模式不报国家违规，
/// 官方模式照旧报；其余上限（盟国金、总数 39）在 DIY 模式一律不变。
#[test]
fn diy_mode_validate_deck_allows_foreign_nation() {
    let data = load_all();
    let french = find(&data, &|c: &Card| {
        c.nation == Nation::France && c.buildable()
    });
    let us_gold = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Gold && c.buildable()
    });
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    d.add_card(&french.id, 1);
    d.add_card(&us_gold.id, 1);
    assert!(
        validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::NationNotAllowed { .. })),
        "官方模式别国卡仍报 NationNotAllowed"
    );
    d.mode = MODE_DIY.into();
    let vs = validate_deck(&d, &data);
    assert!(
        !vs.iter()
            .any(|v| matches!(v, Violation::NationNotAllowed { .. })),
        "DIY 模式别国卡不报国家违规：{vs:?}"
    );
    assert!(
        vs.iter().any(|v| matches!(v, Violation::AllyGold { .. })),
        "DIY 其余上限不变：盟国金卡缺省仍报：{vs:?}"
    );
    d.add_card(&french.id, 39);
    assert!(
        validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::MainCap { .. })),
        "DIY 其余上限不变：总数超 39 仍报 MainCap"
    );
}

/// A3 F4：脏库极大张数（u16 饱和域）必须拒绝，而不是 debug panic / release 回绕放行
///（复核确认 total=65535 时 `total + 1` 回绕会放行超限卡）。
#[test]
fn dirty_huge_counts_reject_not_overflow() {
    let data = load_all();
    let pool: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::UnitedStates && c.buildable())
        .take(300)
        .collect();
    assert!(
        pool.len() >= 258,
        "数据前提：美国可构筑卡 ≥258 张（实得 {}）",
        pool.len()
    );
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    for c in &pool {
        d.cards.insert(c.id.clone(), 255);
    }
    assert_eq!(d.total_count(), u16::MAX, "总数饱和在 u16::MAX");
    let vs = validate_deck(&d, &data);
    assert!(
        vs.iter().any(|v| matches!(
            v,
            Violation::MainCap {
                count: 65535,
                cap: 39
            }
        )),
        "总数上限拒绝：{vs:?}"
    );
    assert!(
        vs.iter().any(|v| matches!(
            v,
            Violation::AllyCap {
                count: 65535,
                cap: 12
            }
        )),
        "盟国侧计数饱和后仍拒绝：{vs:?}"
    );
    // can_add：饱和侧计数 +1 仍超上限 → Err（修复前回绕放行 / debug panic）。
    let sov = data
        .cards
        .iter()
        .find(|c| c.nation == Nation::SovietUnion && c.buildable())
        .expect("苏联可构筑卡");
    assert!(can_add(sov, &d, &data, 0).is_err(), "总数饱和 +1 拒绝");
    assert!(
        can_add(pool[0], &d, &data, 255).is_err(),
        "同名 255 +1 与盟国侧饱和都拒绝"
    );
    // side_counts 饱和：主国侧 0、盟国侧 u16::MAX。
    assert_eq!(side_counts(&d, &data), (0, u16::MAX));
}

/// R5a A7：next_default_diy_name 只认默认名形态「{合法国家标签}DIY卡组 N」——
/// 自定义名「xxxDIY卡组 99」不占号（与 migrate_deck_names 自定义名保留不占号同口径）。
#[test]
fn diy_default_name_only_default_shape_occupies() {
    // 自定义名不占号；合法他国默认名占号（全局号）。
    let names = vec!["xxxDIY卡组 99".to_string(), "美国DIY卡组 7".to_string()];
    assert_eq!(
        next_default_diy_name(&names, Nation::SovietUnion),
        "苏联DIY卡组 8",
        "自定义名不占号，合法默认名占号"
    );
    // 前缀不是合法国家标签不占号；尾号非纯数字不占号（与 is_default_name 同口径）。
    let bad = vec!["快乐DIY卡组 5".to_string(), "苏联DIY卡组 +5".to_string()];
    assert_eq!(
        next_default_diy_name(&bad, Nation::SovietUnion),
        "苏联DIY卡组 1"
    );
    assert_eq!(
        next_default_diy_name(&[], Nation::SovietUnion),
        "苏联DIY卡组 1"
    );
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

// ===== T98 分类与名称迁移（决策 #91 矩阵）=====

use kz_core::deck::{classify_deck, migrate_deck_names, next_default_diy_name};

/// #91① 九条资格逐条反例 + ② 未满 39 官方 + ③ 显式 DIY 永久 / 按内容回转。
#[test]
fn classify_deck_matrix() {
    let data = load_all();
    let iron = find(&data, &|c: &Card| {
        c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable()
    });
    let ally_iron = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Iron && c.buildable()
    });
    let other_nation = find(&data, &|c: &Card| {
        c.nation != Nation::SovietUnion
            && c.nation != Nation::UnitedStates
            && c.nation != Nation::Neutral
            && c.buildable()
    });
    let gold_ally = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Gold && c.buildable()
    });

    let put = |d: &mut Deck, c: &Card, n: u8| {
        d.cards.insert(c.id.clone(), n);
    };

    // ② 未满 39 / 空卡组 = 官方。
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    put(&mut d, iron, 3);
    assert_eq!(classify_deck(&d, &data), MODE_OFFICIAL);
    assert_eq!(
        classify_deck(&deck_of(Nation::SovietUnion, Nation::UnitedStates), &data),
        MODE_OFFICIAL
    );

    // 满额 39 官方正例（苏联铁 9 张 ×3 = 27 + 美国铁 6 张 ×2 = 12，盟国恰 12 合规）。
    let mut full = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let sov_irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable())
        .take(9)
        .collect();
    let usa_irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::UnitedStates && c.rarity == Rarity::Iron && c.buildable())
        .take(6)
        .collect();
    assert!(
        sov_irons.len() == 9 && usa_irons.len() == 6,
        "数据前提：铁卡池足够"
    );
    for c in sov_irons {
        full.cards.insert(c.id.clone(), 3);
    }
    for c in usa_irons {
        full.cards.insert(c.id.clone(), 2);
    }
    assert_eq!(full.total_count(), 39);
    assert_eq!(classify_deck(&full, &data), MODE_OFFICIAL, "满额官方卡组");

    // ① 逐条反例：总张数超 39 / 盟国超 12 / 盟金 / 别国卡 / caps 自定义。
    let mut over = full.clone();
    over.cards.insert(iron.id.clone(), 40);
    assert_eq!(classify_deck(&over, &data), MODE_DIY, "超 39");
    let mut ally13 = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    put(&mut ally13, ally_iron, 13);
    assert_eq!(classify_deck(&ally13, &data), MODE_DIY, "盟国 13");
    let mut gold = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    put(&mut gold, gold_ally, 1);
    assert_eq!(classify_deck(&gold, &data), MODE_DIY, "盟国金卡");
    let mut foreign = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    put(&mut foreign, other_nation, 1);
    assert_eq!(classify_deck(&foreign, &data), MODE_DIY, "别国卡");
    let mut capped = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    capped.main_cap = Some(30);
    assert_eq!(classify_deck(&capped, &data), MODE_DIY, "自定义 caps");
    let mut same = deck_of(Nation::SovietUnion, Nation::SovietUnion);
    put(&mut same, iron, 1);
    assert_eq!(classify_deck(&same, &data), MODE_DIY, "主 = 盟");
    let mut unknown = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    unknown.cards.insert("zz99".into(), 1);
    assert_eq!(classify_deck(&unknown, &data), MODE_DIY, "未知码");
    // 同名超上限（铁 5 张）。
    let mut over_cap = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    put(&mut over_cap, iron, 5);
    assert_eq!(classify_deck(&over_cap, &data), MODE_DIY, "铁卡 5 张");
    // 老兵 / 衍生物不可构筑（数据里找一张非官方类别卡）。
    let vet = data.cards.iter().find(|c| !c.buildable());
    if let Some(v) = vet {
        let mut nonb = deck_of(Nation::SovietUnion, Nation::UnitedStates);
        nonb.cards.insert(v.id.clone(), 1);
        assert_eq!(classify_deck(&nonb, &data), MODE_DIY, "老兵/衍生物");
    }

    // ③ 显式 DIY 永久 DIY（内容合规也不回转）；官方内容修好回官方。
    let mut explicit = full.clone();
    explicit.mode = MODE_DIY.into();
    assert_eq!(classify_deck(&explicit, &data), MODE_DIY, "显式 DIY 恒 DIY");
}

/// #91⑤ 名称迁移：DIY 默认名全局重编号（created_at 序、跨主国）、自定义名保留不占号、
/// 官方名不动、迁移幂等（再跑一次零变更）。
#[test]
fn migrate_deck_names_matrix() {
    let data = load_all();

    let make = |id: &str, name: &str, mode: &str, created: &str| -> Deck {
        let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
        d.id = id.into();
        d.name = name.into();
        d.mode = mode.into();
        d.created_at = created.into();
        d
    };

    let mut decks = vec![
        // 违规官方卡组（超盟国上限）→ 内容判 DIY，默认名换 DIY 形态、占号 1。
        make("d1", "苏联卡组 1", MODE_OFFICIAL, "2026-12-01T00:00:00Z"),
        // 自定义名 DIY：mode 显式 DIY，名字保留、不占号。
        make("d2", "我的战术板", MODE_DIY, "2026-12-02T00:00:00Z"),
        // 旧 DIY 默认名（官方形态）：占号 2。
        make("d3", "苏联卡组 2", MODE_DIY, "2026-12-03T00:00:00Z"),
        // 合规官方卡组：mode 与名都不动。
        make("d4", "苏联卡组 3", MODE_OFFICIAL, "2026-12-04T00:00:00Z"),
    ];
    decks[0].cards.insert("zz99".into(), 1); // 未知码 → DIY
    decks[0].cards.insert(
        data.cards
            .iter()
            .find(|c| c.buildable())
            .expect("有卡")
            .id
            .clone(),
        1,
    );

    let patches = migrate_deck_names(&mut decks, &data);

    assert_eq!(
        decks.iter().find(|d| d.id == "d1").unwrap().name.clone(),
        "苏联DIY卡组 1",
        "违规官方 → DIY 默认名，占号 1"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d1").unwrap().mode,
        MODE_OFFICIAL,
        "迁移不写 mode——mode 是用户显式状态，修好内容后按 #91③ 回官方"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d2").unwrap().name.clone(),
        "我的战术板",
        "自定义名保留"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d3").unwrap().name.clone(),
        "苏联DIY卡组 2",
        "显式 DIY 旧默认名重编号，占号 2"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d4").unwrap().name.clone(),
        "苏联卡组 3",
        "合规官方名不动"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d4").unwrap().mode,
        MODE_OFFICIAL
    );
    assert_eq!(patches.len(), 2, "d1 与 d3 两行变更");

    // 幂等：再跑一次零变更、名字与号不变。
    let second = migrate_deck_names(&mut decks, &data);
    assert!(second.is_empty(), "二次迁移零变更");
    assert_eq!(
        decks.iter().find(|d| d.id == "d1").unwrap().name.clone(),
        "苏联DIY卡组 1"
    );

    // 新增一套最晚的显式 DIY 默认名：号接着走（全局递增），前面两套不动。
    decks.push(make("d5", "苏联卡组 4", MODE_DIY, "2026-12-05T00:00:00Z"));
    let third = migrate_deck_names(&mut decks, &data);
    assert_eq!(
        decks.iter().find(|d| d.id == "d5").unwrap().name.clone(),
        "苏联DIY卡组 3",
        "全局号接着走"
    );
    assert_eq!(third.len(), 1);

    // ③ 修好回官方：d1 内容修好（清掉未知码）→ 分类官方 → 名字回官方默认形态；
    // d1 离开 DIY 池 → 全局号重排（重编号语义）：d3 补到 1、d5 补到 2。
    decks[0].cards.clear();
    let fourth = migrate_deck_names(&mut decks, &data);
    assert_eq!(
        decks.iter().find(|d| d.id == "d1").unwrap().name.clone(),
        "苏联卡组 4",
        "修好回官方，名字回官方默认名（官方形态号取 4）"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d3").unwrap().name.clone(),
        "苏联DIY卡组 1",
        "DIY 池缩小时全局号重排"
    );
    assert_eq!(
        decks.iter().find(|d| d.id == "d5").unwrap().name.clone(),
        "苏联DIY卡组 2"
    );
    assert_eq!(fourth.len(), 3, "d1 回官方 + d3/d5 重编号");

    // 取号：全库 DIY 号最大 +1（跨形态识别）。
    let names: Vec<String> = decks.iter().map(|d| d.name.clone()).collect();
    assert_eq!(
        next_default_diy_name(&names, Nation::UnitedStates),
        "美国DIY卡组 3",
        "全局下一个号"
    );
    assert_eq!(
        next_default_diy_name(&[], Nation::SovietUnion),
        "苏联DIY卡组 1"
    );
}

// ===== T47：粘贴导入批量解析 / 逐张把关 / 导入默认名 =====

use kz_core::deck::{import_cards_into, next_default_import_name};
use kz_core::deckcode::parse_deck_batch;

#[test]
fn parse_deck_batch_multi_codes_and_text() {
    let data = load_all();
    // 产品 110「码或文本卡表」二选一：文本含码 = 只解析码段们；纯文本 = 文本卡表。
    let text = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;\n\
                %%12|zz9z;\n";
    let batches = parse_deck_batch(text, &data);
    assert_eq!(batches.len(), 2, "两码 = 两批");
    assert!(batches[0].errors.is_empty(), "实样码段应无错");
    assert_eq!(batches[0].main, Some(Nation::SovietUnion));
    assert!(
        batches[1].errors.iter().any(|e| !e.is_empty()),
        "未知码段报错（zz9z 不在官方数据）"
    );
    // 纯文本（无 %%）= 单套文本卡表。
    let single = parse_deck_batch("Major power: Soviet\nAlly: USA\n", &data);
    assert_eq!(single.len(), 1);
}

#[test]
fn import_cards_into_reports_and_caps() {
    let data = load_all();
    let gold = data
        .cards
        .iter()
        .find(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Gold && c.buildable())
        .expect("苏联金卡");
    let iron = data
        .cards
        .iter()
        .find(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable())
        .expect("苏联铁卡");
    let mut d = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    let cards = vec![
        (iron.id.clone(), 2u8),
        (gold.id.clone(), 2u8), // 金卡同名上限 1：第 2 张报错
        ("zz99".into(), 1u8),   // 未知卡码报错
        (iron.id.clone(), 2u8), // 铁卡到 4 张正好
    ];
    let problems = import_cards_into(&mut d, &cards, &data);
    assert_eq!(problems.len(), 2, "金卡第 2 张 + 未知码");
    assert_eq!(d.card_count(&iron.id), 4, "铁卡 2+2 达上限");
    assert_eq!(d.card_count(&gold.id), 1, "金卡只进 1 张");
}

#[test]
fn import_default_name_increments() {
    let names = vec!["导入卡组 1".to_string(), "苏联卡组 3".to_string()];
    assert_eq!(next_default_import_name(&names), "导入卡组 2");
    assert_eq!(next_default_import_name(&[]), "导入卡组 1");
}

// ===== T82b：DIY 上限三分支（决策 #114③ 照旧代码 28/12/禁金；主国侧含总部占位 1）=====

/// DIY 卡组构造（mode 显式 diy，caps 由用例自行设定）。
fn diy_of(main: Nation, ally: Nation) -> Deck {
    let mut d = deck_of(main, ally);
    d.mode = MODE_DIY.into();
    d
}

/// 分支①：缺省（caps 全 None）= 28/12/禁金。主国侧 27 卡 + 总部顶格合规，
/// 第 28 张主卡 validate 报 MainSideCap {29, 28}、can_add 拒；总数口径 39 不变。
#[test]
fn diy_caps_default_branch() {
    let data = load_all();
    let sov_irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable())
        .take(2)
        .collect();
    assert_eq!(sov_irons.len(), 2, "数据前提：苏联铁卡 ≥ 2 张");
    let mut d = diy_of(Nation::SovietUnion, Nation::UnitedStates);
    assert_eq!(DIY_MAIN_CAP_DEFAULT, 28);
    // 总上限口径：28 + 12 − 总部 1 = 39（与官方同值，来源不同）。
    assert_eq!(cap_cards(&d), 39);
    // 第 27 张主卡可进（26 + 1 + 总部 1 = 28 顶格）。
    d.cards.insert(sov_irons[0].id.clone(), 26);
    assert!(can_add(sov_irons[1], &d, &data, 0).is_ok());
    d.add_card(&sov_irons[1].id, 1);
    assert_eq!(side_counts(&d, &data).0, 27, "主国侧 27 卡");
    assert!(
        !validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::MainSideCap { .. })),
        "27 卡 + 总部 = 28 顶格合规"
    );
    // 第 28 张主卡（+总部 = 29 > 28）：validate 报 {29, 28}；can_add 原因含「主国」。
    d.add_card(&sov_irons[0].id, 1);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::MainSideCap { count: 29, cap: 28 })));
    let why = can_add(sov_irons[1], &d, &data, 1).unwrap_err();
    assert!(why.contains("主国"), "原因 = {why}");
    // 总数口径不变：40 卡 > 39 报 MainCap（与官方同一违规型）。
    d.cards.insert(sov_irons[0].id.clone(), 39);
    assert_eq!(d.total_count(), 40);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::MainCap { count: 40, cap: 39 })));
}

/// 分支②：自定义存档值 Some(20)/Some(10)——上限随卡组存档生效（路线 B）；
/// 总上限 = 20 + 10 − 总部 1 = 29；盟国侧 can_add 在 10 顶格后拒绝。
#[test]
fn diy_caps_custom_stored_branch() {
    let data = load_all();
    let sov_irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::SovietUnion && c.rarity == Rarity::Iron && c.buildable())
        .take(2)
        .collect();
    let us_irons: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::UnitedStates && c.rarity == Rarity::Iron && c.buildable())
        .take(4)
        .collect();
    assert_eq!(sov_irons.len(), 2, "数据前提：苏联铁卡 ≥ 2 张");
    assert_eq!(us_irons.len(), 4, "数据前提：美国铁卡 ≥ 4 张");
    let mut d = diy_of(Nation::SovietUnion, Nation::UnitedStates);
    d.main_cap = Some(20);
    d.ally_cap = Some(10);
    assert_eq!(cap_cards(&d), 29, "20 + 10 − 总部 1");
    // 主国侧：18 卡时第 19 张可进（18+1+总部 = 20 顶格），19 卡时再进被拒。
    d.cards.insert(sov_irons[0].id.clone(), 18);
    assert!(can_add(sov_irons[1], &d, &data, 0).is_ok());
    d.add_card(&sov_irons[1].id, 1);
    assert!(
        !validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::MainSideCap { .. })),
        "主国侧 19 + 总部 = 20 顶格合规"
    );
    let why = can_add(sov_irons[1], &d, &data, 1).unwrap_err();
    assert!(why.contains("主国"), "原因 = {why}");
    // 盟国侧：3×3 + 1 = 10 顶格合规；can_add 第 11 张拒；11 张 validate 报 {11, 10}。
    d.cards.insert(us_irons[0].id.clone(), 3);
    d.cards.insert(us_irons[1].id.clone(), 3);
    d.cards.insert(us_irons[2].id.clone(), 3);
    d.cards.insert(us_irons[3].id.clone(), 1);
    assert!(
        !validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyCap { .. })),
        "盟国 10 顶格合规"
    );
    let ally_why = can_add(us_irons[0], &d, &data, 3).unwrap_err();
    assert!(ally_why.contains("盟国"), "原因 = {ally_why}");
    d.add_card(&us_irons[3].id, 1);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::AllyCap { count: 11, cap: 10 })));
    // 总数 30 卡 > 29（自定义口径）：MainCap {30, 29}。
    assert_eq!(d.total_count(), 30);
    assert!(validate_deck(&d, &data)
        .iter()
        .any(|v| matches!(v, Violation::MainCap { count: 30, cap: 29 })));
}

/// 分支③：盟国金卡开关——DIY 缺省/显式关 = 禁，存档开 = 放行（validate 与 can_add
/// 同一开关）；官方模式即便存档开也恒禁（#30）。
#[test]
fn diy_ally_gold_switch_branch() {
    let data = load_all();
    let us_gold = find(&data, &|c: &Card| {
        c.nation == Nation::UnitedStates && c.rarity == Rarity::Gold && c.buildable()
    });
    let mut d = diy_of(Nation::SovietUnion, Nation::UnitedStates);
    d.add_card(&us_gold.id, 1);
    assert!(
        validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyGold { .. })),
        "缺省（None）= 禁"
    );
    d.ally_gold_allowed = Some(false);
    assert!(
        validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyGold { .. })),
        "显式关 = 禁"
    );
    assert!(can_add(us_gold, &d, &data, 0).is_err());
    d.ally_gold_allowed = Some(true);
    assert!(
        !validate_deck(&d, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyGold { .. })),
        "存档开 = 放行"
    );
    d.cards.remove(&us_gold.id);
    assert!(
        can_add(us_gold, &d, &data, 0).is_ok(),
        "开关开 + 同名上限未触 = can_add 放行"
    );
    // 官方模式恒禁：存档开也不放行（#30）。
    let mut off = deck_of(Nation::SovietUnion, Nation::UnitedStates);
    off.ally_gold_allowed = Some(true);
    off.add_card(&us_gold.id, 1);
    assert!(
        validate_deck(&off, &data)
            .iter()
            .any(|v| matches!(v, Violation::AllyGold { .. })),
        "官方模式存档开仍禁"
    );
    assert!(can_add(us_gold, &off, &data, 0).is_err());
}
