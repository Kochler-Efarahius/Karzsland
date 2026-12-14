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
