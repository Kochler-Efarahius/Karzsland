//! T41/T42 golden：`%%` 卡组码与文本卡表往返（基准 = 实样「宇 宙 苏」）。
//! 走真实数据（同 deck_rules.rs 口径），实样文件 = 资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt（决策 #100 迁出）。

use std::{fs::File, path::PathBuf};

use kz_core::deckcode::{
    build_code, format_text, parse_code, parse_text, CodeError, DeckText, TextError,
};
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    Nation, OfficialData,
};

const SAMPLE_CODE: &str = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;";

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn load_all() -> OfficialData {
    let root = data_dir();
    let cards = load_official_from_reader(
        File::open(root.join("官方导出_official/cards.jsonl")).expect("cards.jsonl"),
    )
    .expect("解析 cards");
    let relations = load_relations_from_reader(
        File::open(root.join("官方导出_official/relations.jsonl")).expect("relations.jsonl"),
    )
    .expect("解析 relations");
    let hqs = load_hq_placeholders_from_reader(
        File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs.json"),
    )
    .expect("解析 hqs");
    OfficialData::build(cards, relations, hqs).expect("构建索引")
}

fn sample_text() -> String {
    let p = data_dir().join("../资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt");
    std::fs::read_to_string(&p).expect("读实样文本卡表")
}

#[test]
fn sample_code_parse_and_roundtrip() {
    let data = load_all();
    let parsed = parse_code(SAMPLE_CODE, &data);
    assert!(
        parsed.errors.is_empty(),
        "实样码应无错: {:?}",
        parsed.errors
    );
    assert_eq!(parsed.main_nation, Some(Nation::SovietUnion));
    assert_eq!(parsed.ally_nation, Some(Nation::UnitedStates));
    let total: u16 = parsed.cards.iter().map(|(_, n)| *n as u16).sum();
    assert_eq!(total, 39, "实样 39 张");
    assert_eq!(parsed.diy_segment, None);

    let rebuilt = build_code(
        parsed.main_nation.unwrap(),
        parsed.ally_nation.unwrap(),
        &parsed.cards,
        &data,
    )
    .expect("生成成功");
    assert_eq!(rebuilt, SAMPLE_CODE, "解析再生成逐字节一致");
}

#[test]
fn sample_text_parse_and_roundtrip() {
    let data = load_all();
    let raw = sample_text();
    let parsed = parse_text(&raw, &data);
    assert!(
        parsed.errors.is_empty(),
        "实样文本应无错: {:?}",
        parsed.errors
    );
    assert_eq!(parsed.name.as_deref(), Some("宇 宙 苏"));
    assert_eq!(parsed.main_nation, Some(Nation::SovietUnion));
    assert_eq!(parsed.ally_nation, Some(Nation::UnitedStates));
    assert_eq!(parsed.hq_name.as_deref(), Some("布良斯克"));
    let total: u16 = parsed.cards.iter().map(|(_, n)| *n as u16).sum();
    assert_eq!(total, 39);
    assert_eq!(parsed.cards.len(), 29, "实样 29 行不同卡");

    let out = format_text(
        &DeckText {
            name: parsed.name.as_deref().unwrap_or_default(),
            main: parsed.main_nation.unwrap(),
            ally: parsed.ally_nation.unwrap(),
            hq_name: parsed.hq_name.as_deref(),
            cards: &parsed.cards,
        },
        &data,
    );
    assert_eq!(out, raw, "文本卡表解析再生成逐字节一致");
}

#[test]
fn code_and_text_agree() {
    let data = load_all();
    let from_code = parse_code(SAMPLE_CODE, &data);
    let from_text = parse_text(&sample_text(), &data);
    let key = |cards: &[(String, u8)]| {
        let mut v: Vec<(String, u8)> = cards.to_vec();
        v.sort();
        v
    };
    assert_eq!(
        key(&from_code.cards),
        key(&from_text.cards),
        "码与文本同内容"
    );
}

#[test]
fn bad_codes_rejected() {
    let data = load_all();
    assert_eq!(
        parse_code("没有代码", &data).errors,
        vec![CodeError::MissingCode]
    );
    assert_eq!(
        parse_code("%%x5|", &data).errors,
        vec![CodeError::BadNationCode { ch: 'x' }]
    );
    let odd = parse_code("%%45|abc", &data);
    assert!(
        odd.errors
            .contains(&CodeError::OddRegion { region: 1, len: 3 }),
        "{:?}",
        odd.errors
    );
    assert_eq!(
        parse_code("%%45|!!", &data).errors,
        vec![CodeError::UnknownCard {
            code: "!!".into(),
            region: 1,
            index: 1
        }]
    );
    let too_many = parse_code("%%45|;;;a;a", &data);
    assert!(too_many
        .errors
        .contains(&CodeError::TooManyRegions { count: 5 }));
}

#[test]
fn diy_segment_split_off() {
    let data = load_all();
    let parsed = parse_code(&format!("{SAMPLE_CODE}|DIY|ABCD"), &data);
    assert_eq!(parsed.diy_segment.as_deref(), Some("ABCD"));
    assert_eq!(parsed.cards.len(), 29, "DIY 段不进官方卡表");
}

#[test]
fn code_only_text_uses_code_cards() {
    let data = load_all();
    let parsed = parse_text(
        &format!("Major power: Soviet\nAlly: USA\nHQ: 布良斯克\n\n{SAMPLE_CODE}\n"),
        &data,
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.cards.len(), 29);
}

#[test]
fn bad_text_reported_by_line() {
    let data = load_all();
    let parsed = parse_text(
        "主国卡组\nMajor power: Soviet\nAlly: USA\n\nSoviet:\n1x (1K) 不存在的卡\n",
        &data,
    );
    assert!(matches!(
        parsed.errors.as_slice(),
        [TextError::UnknownCard {
            line: 6,
            cost: 1,
            ..
        }]
    ));
    assert_eq!(parsed.main_nation, Some(Nation::SovietUnion));

    let missing = parse_text("Major power: Soviet\n", &data);
    assert!(missing.errors.contains(&TextError::MissingNation));

    let same = parse_text("Major power: Soviet\nAlly: Soviet\n", &data);
    assert!(same.errors.contains(&TextError::SameNation));

    let bad_hq = parse_text("Major power: Soviet\nAlly: USA\nHQ: 不存在\n", &data);
    assert!(matches!(
        bad_hq.errors.as_slice(),
        [TextError::UnknownHq { line: 3, .. }]
    ));
}

/// 随机合规卡组取证生成器（需求方 2026-12-14）：程序全新生成一套合规卡组码供游戏导入验证
/// ——实样「宇 宙 苏」只证明「不破坏游戏导出的码」，本探针证明「程序产出的码游戏认」。
/// 全铁卡池（同名上限 4 内、盟国无金零风险）+ `validate_deck` 零违规 + 解码回环逐张一致后输出。
#[test]
#[ignore = "取证生成器：时间种子随机 + 打印，不进常规门禁"]
fn random_compliant_deck_probe() {
    use kz_core::deck::{validate_deck, Deck, MODE_OFFICIAL};
    use kz_core::model::{Card, Rarity};
    use kz_core::random::Rng;
    use std::collections::BTreeMap;

    let data = load_all();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut rng = Rng::new(seed);

    let iron: Vec<&Card> = data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.rarity == Rarity::Iron)
        .collect();
    let of_nation =
        |n: Nation| -> Vec<&Card> { iron.iter().copied().filter(|c| c.nation == n).collect() };
    // 主/盟国候选：铁卡池 ≥20 的国家（中立不当主国，也不进候选）。
    let mains: Vec<Nation> = [
        Nation::Germany,
        Nation::UnitedKingdom,
        Nation::Japan,
        Nation::SovietUnion,
        Nation::UnitedStates,
        Nation::France,
        Nation::Italy,
        Nation::Poland,
        Nation::Finland,
        Nation::Anzac,
    ]
    .into_iter()
    .filter(|n| of_nation(*n).len() >= 20)
    .collect();
    assert!(mains.len() >= 2, "铁卡池足够的国家不足");
    let main = mains[rng.below(mains.len())];
    let allies: Vec<Nation> = mains.iter().copied().filter(|n| *n != main).collect();
    let ally = allies[rng.below(allies.len())];

    // 卡表：先盟国 5–8 种（各 1 张，同卡重抽自然成 ×2），再主国+中立随机 1–3 张补到 39。
    let mut cards: BTreeMap<String, u8> = BTreeMap::new();
    let ally_pool = of_nation(ally);
    for _ in 0..(5 + rng.below(4)) {
        let c = ally_pool[rng.below(ally_pool.len())];
        *cards.entry(c.id.clone()).or_insert(0) += 1;
    }
    let mut main_pool = of_nation(main);
    main_pool.extend(iron.iter().copied().filter(|c| c.nation == Nation::Neutral));
    for _ in 0..10_000 {
        let total: u16 = cards.values().map(|&n| n as u16).sum();
        if total >= 39 {
            break;
        }
        let c = main_pool[rng.below(main_pool.len())];
        let cur = cards.entry(c.id.clone()).or_insert(0);
        let add = (1 + rng.below(3) as u16)
            .min(39 - total)
            .min(4 - *cur as u16) as u8;
        if add > 0 {
            *cur += add;
        }
    }

    let deck = Deck {
        id: "probe".into(),
        name: "随机验证卡组".into(),
        mode: MODE_OFFICIAL.into(),
        main_nation: main,
        ally_nation: ally,
        hq_name: None,
        cards,
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let violations = validate_deck(&deck, &data);
    assert!(violations.is_empty(), "随机卡组必须合规: {violations:?}");

    let list: Vec<(String, u8)> = deck.cards.iter().map(|(k, &v)| (k.clone(), v)).collect();
    let code = build_code(main, ally, &list, &data).expect("编码成功");
    let parsed = parse_code(&code, &data);
    assert!(parsed.errors.is_empty(), "解码无错: {:?}", parsed.errors);
    let back: BTreeMap<String, u8> = parsed.cards.iter().cloned().collect();
    assert_eq!(back, deck.cards, "解码回环逐张一致");
    assert_eq!(parsed.main_nation, Some(main));
    assert_eq!(parsed.ally_nation, Some(ally));

    println!("\n===== 随机合规卡组（种子 {seed}）=====");
    println!(
        "主国 {:?} · 盟国 {:?} · {} 种 {} 张（HQ 按国家默认）",
        main,
        ally,
        deck.cards.len(),
        deck.total_count()
    );
    for (id, n) in &deck.cards {
        println!(
            "{n}x {}",
            data.card(id).map(|c| c.name.as_str()).unwrap_or(id)
        );
    }
    println!("\n卡组码：\n{code}\n");
}
