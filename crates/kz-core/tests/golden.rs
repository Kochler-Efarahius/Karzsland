//! 解析 golden（决策 #27）：Cursor 内联数据，不碰真实文件、不碰 std::fs。

use std::io::Cursor;

use insta::assert_json_snapshot;
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, Hq, KzError, Nation, OfficialData,
};

/// cards.jsonl 首行实样（2026-12-09）。
const SAMPLE_CARD: &str = r#"{"id": "v1_flying_bomb", "officialId": "v1_flying_bomb", "name": "V-1 飞行炸弹（衍生物）", "officialName": "V-1 飞行炸弹", "nation": "01德国", "cost": 0, "actionCost": null, "rarity": "金卡", "type": "指令", "series": "衍生物", "category": "衍生物", "variant": "无", "playable": false, "pool": "衍生", "keywords": [], "triggers": ["其他"], "effects": ["消灭"], "targets": ["其他"], "tagSource": "规则", "attack": null, "defense": null, "importCode": "f3", "english": "V-1 FLYING BOMB", "officialStatus": "新建", "baseCard": "", "aliases": [], "language": "zh-Hans", "textLines": ["消灭 1 个花费不大于 3 的单位。"], "textFlat": "消灭 1 个花费不大于 3 的单位。", "fromRelations": ["德意志帝国研发|reich_research|衍生物"], "toRelations": [], "relationSource": "karsenal canCreate/VeteranOf + 人工", "image": "[[02_卡牌图片库/01德国/0费/V-1 飞行炸弹（衍生物）/0k_衍生物_德国_金卡_指令_V-1 飞行炸弹（衍生物）.jpg]]", "imageRel": "01德国/0费/V-1 飞行炸弹（衍生物）/0k_衍生物_德国_金卡_指令_V-1 飞行炸弹（衍生物）.jpg", "sourceFile": "0k_衍生物_德国_金卡_指令_V-1 飞行炸弹（衍生物）.jpg", "mdPath": "01德国/0费/V-1 飞行炸弹（衍生物）.md", "designer": "", "diyStatus": "", "diyVersion": ""}"#;

/// 最小合法卡（必填字段齐备的精简版）。
const MINIMAL_CARD: &str = r#"{"id":"x","name":"X","officialName":"X","english":"X","nation":"11中立","cost":null,"rarity":"铁卡","type":"指令","series":"基础","category":"官方","variant":"无","playable":true,"pool":"活跃","keywords":[],"triggers":[],"effects":[],"targets":[],"importCode":"zz","textFlat":"","fromRelations":[],"toRelations":[],"imageRel":"x.jpg"}"#;

#[test]
fn sample_card_snapshot() {
    let cards = load_official_from_reader(Cursor::new(SAMPLE_CARD)).expect("解析成功");
    assert_eq!(cards.len(), 1);
    assert_json_snapshot!(cards[0]);
}

#[test]
fn unknown_fields_ignored() {
    let extra = MINIMAL_CARD.replace(
        r#""imageRel":"x.jpg""#,
        r#""imageRel":"x.jpg","futureField":123"#,
    );
    assert!(
        load_official_from_reader(Cursor::new(extra)).is_ok(),
        "未知字段应忽略"
    );
}

#[test]
fn empty_lines_skipped() {
    let input = format!("\n\n{MINIMAL_CARD}\n\n");
    let cards = load_official_from_reader(Cursor::new(input)).expect("解析成功");
    assert_eq!(cards.len(), 1);
}

#[test]
fn malformed_relation_rejected() {
    let bad = MINIMAL_CARD.replace(r#""fromRelations":[]"#, r#""fromRelations":["坏数据"]"#);
    let err = load_official_from_reader(Cursor::new(bad)).expect_err("应拒绝畸形关系串");
    assert!(matches!(err, KzError::Data(_)), "实际: {err}");
}

#[test]
fn unknown_nation_rejected() {
    let bad = MINIMAL_CARD.replace(r#""nation":"11中立""#, r#""nation":"99火星""#);
    let err = load_official_from_reader(Cursor::new(bad)).expect_err("应拒绝未知国家");
    assert!(matches!(err, KzError::Data(_)), "实际: {err}");
}

#[test]
fn duplicate_id_rejected_in_index() {
    let two = format!("{MINIMAL_CARD}\n{MINIMAL_CARD}");
    let cards = load_official_from_reader(Cursor::new(two)).expect("解析层不做去重");
    let err = OfficialData::build(cards, Vec::new(), Vec::new()).expect_err("索引层应拒绝重复 id");
    assert!(matches!(err, KzError::Data(_)), "实际: {err}");
}

const HQS_MINI: &str = r#"{"version": 1, "official_version": "v54", "hqs": [
 {"code": "HQ-X", "nation": "01德国", "name": "但泽", "is_default": true},
 {"code": "HQ-Y", "nation": "01德国", "name": "阿拉曼", "is_default": false},
 {"code": "HQ-Z", "nation": "02英国", "name": "伦敦", "is_default": true}
]}"#;

#[test]
fn hq_defaults_built() {
    let hqs = load_hq_placeholders_from_reader(Cursor::new(HQS_MINI)).expect("解析成功");
    let cards = load_official_from_reader(Cursor::new(MINIMAL_CARD)).expect("解析成功");
    let data = OfficialData::build(cards, Vec::new(), hqs).expect("构建成功");
    assert_eq!(data.hq_default(Nation::Germany), Some("但泽"));
    assert_eq!(data.hq_default(Nation::UnitedKingdom), Some("伦敦"));
    assert_eq!(data.hq_default(Nation::Japan), None);
}

#[test]
fn duplicate_default_hq_rejected() {
    let dup = vec![
        Hq {
            nation: Nation::Germany,
            name: "但泽".into(),
            is_default: true,
        },
        Hq {
            nation: Nation::Germany,
            name: "阿拉曼".into(),
            is_default: true,
        },
    ];
    let cards = load_official_from_reader(Cursor::new(MINIMAL_CARD)).expect("解析成功");
    let err = OfficialData::build(cards, Vec::new(), dup).expect_err("同国双默认总部应拒绝");
    assert!(matches!(err, KzError::Data(_)), "实际: {err}");
}
