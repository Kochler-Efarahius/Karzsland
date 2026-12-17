//! T45 版式规划：费用升序 / 同费用按卡名 / 总部位置（官方末格、DIY 首格）/ 空位补齐。
//! 走真实数据（同 deck_rules.rs 口径）。

use std::{fs::File, path::PathBuf};

use kz_core::deck_image::{deck_image_slots, DeckImageSlot, DECK_IMAGE_CELLS};
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    parse_text, Deck, Nation, OfficialData, MODE_DIY, MODE_OFFICIAL,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn load_all() -> OfficialData {
    let root = data_dir();
    let cards = load_official_from_reader(
        File::open(root.join("官方导出_official/cards.jsonl")).expect("cards"),
    )
    .expect("解析 cards");
    let relations = load_relations_from_reader(
        File::open(root.join("官方导出_official/relations.jsonl")).expect("relations"),
    )
    .expect("解析 relations");
    let hqs = load_hq_placeholders_from_reader(
        File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs"),
    )
    .expect("解析 hqs");
    OfficialData::build(cards, relations, hqs).expect("索引")
}

fn deck_of(mode: &str, hq: Option<&str>, cards: &[(&str, u8)]) -> Deck {
    Deck {
        id: "d".into(),
        name: "测试".into(),
        mode: mode.into(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: hq.map(str::to_owned),
        cards: cards.iter().map(|(id, n)| ((*id).to_owned(), *n)).collect(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-14T00:00:00Z".into(),
        updated_at: "2026-12-14T00:00:00Z".into(),
    }
}

/// 从实样文本建 Deck（29 行 39 张）。
fn sample_deck(data: &OfficialData) -> Deck {
    let text = std::fs::read_to_string(
        data_dir().join("../资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt"),
    )
    .expect("实样");
    let p = parse_text(&text, data);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let mut d = deck_of(
        MODE_OFFICIAL,
        p.hq_name.as_deref(),
        &p.cards
            .iter()
            .map(|(a, b)| (a.as_str(), *b))
            .collect::<Vec<_>>(),
    );
    d.main_nation = p.main_nation.unwrap();
    d.ally_nation = p.ally_nation.unwrap();
    d
}

#[test]
fn sample_layout_is_cost_ascending_with_hq_last() {
    let data = load_all();
    let deck = sample_deck(&data);
    let slots = deck_image_slots(&deck, &data);
    assert_eq!(slots.len(), DECK_IMAGE_CELLS);
    // 39 张卡 + HQ 末格，无空位。
    assert_eq!(
        slots[39],
        DeckImageSlot::Hq {
            nation: Nation::SovietUnion,
            label: "HQ · 布良斯克".into()
        }
    );
    assert!(
        !slots[..39]
            .iter()
            .any(|s| matches!(s, DeckImageSlot::Blank { .. })),
        "满载无空位"
    );
    // 费用单调不减；同费用按卡名。
    let keys: Vec<(u8, &str)> = slots[..39]
        .iter()
        .map(|s| {
            let id = match s {
                DeckImageSlot::Card(id) => id,
                _ => panic!("前 39 格必须是卡"),
            };
            let c = data.card(id).expect("官方卡");
            (c.cost.unwrap_or(0), c.name.as_str())
        })
        .collect();
    for w in keys.windows(2) {
        assert!(w[0] <= w[1], "排序错：{:?} 在 {:?} 前", w[0], w[1]);
    }
}

#[test]
fn diy_mode_puts_hq_first() {
    let data = load_all();
    let mut deck = sample_deck(&data);
    deck.mode = MODE_DIY.into();
    let slots = deck_image_slots(&deck, &data);
    assert_eq!(slots.len(), DECK_IMAGE_CELLS);
    assert!(
        matches!(slots[0], DeckImageSlot::Hq { .. }),
        "DIY 总部第 1 格"
    );
    assert!(matches!(slots[1], DeckImageSlot::Card(_)), "卡从第 2 格起");
    assert!(matches!(slots[39], DeckImageSlot::Card(_)), "末格是卡");
}

#[test]
fn short_deck_fills_blanks_and_uses_default_hq() {
    let data = load_all();
    // 无 hq_name → 用主国默认总部（布良斯克）；只放 2 张真卡（导入码 7Z / bP）。
    let a = data.by_import_code["7Z"].clone();
    let b = data.by_import_code["bP"].clone();
    let deck = deck_of(MODE_OFFICIAL, None, &[(&a, 1), (&b, 1)]);
    let slots = deck_image_slots(&deck, &data);
    assert_eq!(slots.len(), DECK_IMAGE_CELLS);
    assert!(matches!(slots[0], DeckImageSlot::Card(_)));
    assert!(matches!(slots[1], DeckImageSlot::Card(_)));
    assert_eq!(
        slots[39],
        DeckImageSlot::Hq {
            nation: Nation::SovietUnion,
            label: "HQ · 布良斯克".into()
        },
        "默认总部排末格"
    );
    assert!(
        slots[2..39]
            .iter()
            .all(|s| matches!(s, DeckImageSlot::Blank { .. })),
        "中间补空位"
    );
}

#[test]
fn unknown_card_codes_sort_last_without_panic() {
    let data = load_all();
    // 脏数据：一个 DIY 卡码（不在官方库）。
    let deck = deck_of(
        MODE_OFFICIAL,
        Some("布良斯克"),
        &[("diy_xxxx", 1), ("7Z", 1)],
    );
    let slots = deck_image_slots(&deck, &data);
    assert!(matches!(&slots[0], DeckImageSlot::Card(id) if id == "7Z"));
    assert!(matches!(&slots[1], DeckImageSlot::Card(id) if id == "diy_xxxx"));
}

/// T80 / 产品 100：含 DIY 卡的卡组（mode = diy）——总部第 1 格、卡牌第 2 格起、
/// 不足 10 张的行后面全部空位线框；官方 + DIY 混排卡表费用升序时 DIY 码（无官方
/// 费用）排末尾。
#[test]
fn diy_mixed_deck_hq_first_cards_then_blanks() {
    let data = load_all();
    let a = data.by_import_code["7Z"].clone();
    let b = data.by_import_code["bP"].clone();
    let deck = deck_of(
        MODE_DIY,
        None,
        &[
            (&a, 3),
            ("202612161200AAAA", 2),
            (&b, 1),
            ("ZZZZZZZZZZZZZZZZ", 1),
        ],
    );
    let slots = deck_image_slots(&deck, &data);
    assert_eq!(slots.len(), DECK_IMAGE_CELLS);
    assert!(
        matches!(
            slots[0],
            DeckImageSlot::Hq {
                nation: Nation::SovietUnion,
                ..
            }
        ),
        "总部第 1 格（主国默认总部标签）"
    );
    // 卡牌第 2 格起，共 7 张；官方 4 张费用升序在前、DIY/缺卡码在后。
    let ids: Vec<&str> = slots[1..8]
        .iter()
        .map(|s| match s {
            DeckImageSlot::Card(id) => id.as_str(),
            _ => panic!("2..8 格必须是卡"),
        })
        .collect();
    assert_eq!(ids.len(), 7);
    assert_eq!(
        &ids[..4],
        &[a.as_str(), a.as_str(), a.as_str(), b.as_str()],
        "官方部分在前（费用升序 + 同费按卡名，张数展开）"
    );
    assert!(
        ids[4..]
            .iter()
            .all(|id| id.starts_with("2026") || *id == "ZZZZZZZZZZZZZZZZ"),
        "DIY / 缺卡码排末尾"
    );
    assert_eq!(ids.last(), Some(&"ZZZZZZZZZZZZZZZZ"), "缺卡码排最末");
    assert!(
        slots[8..].iter().all(|s| matches!(
            s,
            DeckImageSlot::Blank {
                nation: Nation::SovietUnion
            }
        )),
        "不足 10 张的行后面全部空位线框（产品 100）"
    );
    assert!(
        !slots[1..]
            .iter()
            .any(|s| matches!(s, DeckImageSlot::Hq { .. })),
        "总部只占第 1 格"
    );
}
