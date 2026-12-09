//! 数据基线断言（tech-design §3 / plan T05）：真实 `data/` 全量加载。
//! 数字 = 2026-12-09 迁移基线；官方数据更新后按 data/README 更新流程同步改这里。

use std::fs::File;
use std::path::PathBuf;

use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    Category, Nation, OfficialData,
};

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

#[test]
fn baseline_counts() {
    let data = load_all();
    assert_eq!(data.cards.len(), 1745, "cards.jsonl 基线行数");
    assert_eq!(data.relations.len(), 403, "relations.jsonl 基线行数");
    // 可构筑 = 仅官方卡（决策 #32；预备 pool 也算可构筑，决策 #33）；
    // 旧文档数字 1656 = 官方 1612 + 老兵 44，按新口径废弃。
    assert_eq!(data.buildable_count(), 1612, "可构筑基线");
    assert_eq!(
        data.cards.iter().filter(|c| c.buildable()).count(),
        data.cards
            .iter()
            .filter(|c| c.category == Category::Official)
            .count(),
        "可构筑口径 = 官方卡"
    );
    assert_eq!(
        data.by_import_code.len(),
        data.cards.len(),
        "全卡带码且唯一"
    );
    assert_eq!(data.hq_defaults.len(), 5, "五大主国各一个默认总部");
}

#[test]
fn hq_placeholder_map() {
    let data = load_all();
    assert_eq!(data.hq_default(Nation::Germany), Some("但泽"));
    assert_eq!(data.hq_default(Nation::SovietUnion), Some("布良斯克"));
    assert_eq!(data.hq_default(Nation::UnitedStates), Some("瑟堡"));
    // 小国与中立无总部。
    assert_eq!(data.hq_default(Nation::France), None);
    assert_eq!(data.hq_default(Nation::Neutral), None);
}

#[test]
fn sample_card_fields_and_relations() {
    let data = load_all();
    let base = data.card("102_grenadier").expect("抽样卡存在");
    assert_eq!(base.name, "第 102 掷弹兵团");
    assert_eq!(base.nation, Nation::Germany);
    assert!(base.buildable());
    // 出边方向：基础卡 -（老兵）-> 老兵卡（2026-12-09 数据实查）。
    assert!(base
        .to_relations
        .iter()
        .any(|(id, ty)| id == "102_grenadier_vet" && ty == "老兵"));
    let vet = data.card("102_grenadier_vet").expect("老兵卡存在");
    assert_eq!(vet.category, Category::Veteran);
    assert!(!vet.buildable(), "老兵不可构筑");
    let token = data.card("v1_flying_bomb").expect("衍生物卡存在");
    assert!(!token.playable);
    assert!(!token.buildable(), "衍生物不可构筑");
}
