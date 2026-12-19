//! T05 验收动作（plan.md）：加载真实 `data/`，打印耗时与计数。
//! std::fs 只出现在 example（演示入口）——库本体保持零 IO（决策 #27）。
//!
//! 运行：`cargo run -p kz-core --example official_baseline`

use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::time::Instant;

use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    OfficialData,
};

fn main() -> Result<(), Box<dyn Error>> {
    let root = match std::env::var_os("KARZS_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    };
    let start = Instant::now();
    let cards = load_official_from_reader(File::open(root.join("official/cards.jsonl"))?)?;
    let relations = load_relations_from_reader(File::open(root.join("official/relations.jsonl"))?)?;
    let hqs = load_hq_placeholders_from_reader(File::open(root.join("ai-index/hqs.json"))?)?;
    let data = OfficialData::build(cards, relations, hqs)?;

    println!("加载耗时：{:?}", start.elapsed());
    println!(
        "卡 {}｜关系 {}｜可构筑 {}（口径=官方卡）",
        data.cards.len(),
        data.relations.len(),
        data.buildable_count()
    );
    println!(
        "索引：by_id {} 项｜卡组码 {} 项",
        data.by_id.len(),
        data.by_import_code.len()
    );
    let mut defaults: Vec<_> = data.hq_defaults.iter().collect();
    defaults.sort_by_key(|(nation, _)| **nation);
    for (nation, name) in defaults {
        println!("HQ 占位 {nation:?} → {name}");
    }
    match data.card("102_grenadier") {
        Some(card) => println!(
            "抽样卡 {}：{}（{:?}，{}费，{} 条出边）",
            card.id,
            card.name,
            card.nation,
            card.cost.map_or("无".to_owned(), |k| k.to_string()),
            card.to_relations.len()
        ),
        None => println!("抽样卡缺失：102_grenadier"),
    }
    Ok(())
}
