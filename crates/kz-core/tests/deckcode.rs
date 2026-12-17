//! T41/T42 golden：`%%` 卡组码与文本卡表往返（基准 = 实样「宇 宙 苏」）。
//! 走真实数据（同 deck_rules.rs 口径），实样文件 = 资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt（决策 #100 迁出）。

use std::{fs::File, path::PathBuf};

use kz_core::deckcode::{
    build_code, build_code_with_diy, format_text, parse_code, parse_text, CodeError, DeckText,
    TextError,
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
    )
    .expect("实样重生成成功");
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
    assert_eq!(
        parsed.diy_cards,
        vec![("ABCD".to_owned(), 1)],
        "段内容进 diy_cards（库外码不报错——缺卡条目由调用方判）"
    );
}

/// T80：`split_entries` 官方 / DIY 分流——官方走导出规范序，DIY（含缺卡码）按码序。
#[test]
fn split_entries_splits_official_from_diy() {
    use kz_core::deck::{split_entries, Deck, MODE_DIY};
    let data = load_all();
    let code_a = data.by_import_code["7Z"].clone();
    let code_b = data.by_import_code["bP"].clone();
    let mut cards = std::collections::BTreeMap::new();
    cards.insert(code_b.clone(), 2u8);
    cards.insert("202612161200BBBB".to_owned(), 1);
    cards.insert(code_a.clone(), 1);
    cards.insert("202612161200AAAA".to_owned(), 3);
    let deck = Deck {
        id: "d".into(),
        name: "分流测试".into(),
        mode: MODE_DIY.into(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: None,
        cards,
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-16T00:00:00Z".into(),
        updated_at: "2026-12-16T00:00:00Z".into(),
    };
    let (official, diy) = split_entries(&deck, &data);
    assert_eq!(
        official,
        vec![(code_a, 1), (code_b, 2)],
        "官方部分 = 导出规范序"
    );
    assert_eq!(
        diy,
        vec![
            ("202612161200AAAA".to_owned(), 3),
            ("202612161200BBBB".to_owned(), 1),
        ],
        "DIY 部分 = 码字典序（含缺卡码）"
    );
}

/// T80：官方 + DIY 混合码「生成 → 解析 → 再生成」逐字节一致；缺 DIY 码容错
///（库中无此码不进 errors，仍原样保码——导出码不丢，产品 88 / 任务书 §4）。
#[test]
fn diy_mixed_code_roundtrip_byte_identical() {
    let data = load_all();
    let parsed = parse_code(SAMPLE_CODE, &data);
    let official = parsed.cards.clone();
    let diy = vec![
        ("202612161200AAAA".to_owned(), 3),
        ("202612161200BBBB".to_owned(), 1),
        ("ZZZZZZZZZZZZZZZZ".to_owned(), 2), // 库外码（缺卡）原样保留
    ];
    let built = build_code_with_diy(
        parsed.main_nation.unwrap(),
        parsed.ally_nation.unwrap(),
        &official,
        &diy,
        &data,
    )
    .expect("生成成功");
    let expect_suffix = "|DIY|202612161200AAAA,202612161200AAAA,202612161200AAAA,\
         202612161200BBBB,ZZZZZZZZZZZZZZZZ,ZZZZZZZZZZZZZZZZ";
    assert!(
        built.ends_with(expect_suffix),
        "码尾 = |DIY| 段（每码 n 份逗号分隔）：{built}"
    );
    let reparsed = parse_code(&built, &data);
    assert!(
        reparsed.errors.is_empty(),
        "DIY 段不进官方解析错误：{:?}",
        reparsed.errors
    );
    assert_eq!(reparsed.cards, official, "官方部分不变");
    assert_eq!(reparsed.diy_cards, diy, "DIY 段张数按出现次数还原");
    let rebuilt = build_code_with_diy(
        reparsed.main_nation.unwrap(),
        reparsed.ally_nation.unwrap(),
        &reparsed.cards,
        &reparsed.diy_cards,
        &data,
    )
    .expect("再生成成功");
    assert_eq!(rebuilt, built, "官方 + DIY 混合码往返逐字节一致");
}

/// T80 / §5-6：无 DIY 卡整段省略——`build_code_with_diy` 与 `build_code` 输出逐字节一致。
#[test]
fn no_diy_omits_segment_byte_identical() {
    let data = load_all();
    let parsed = parse_code(SAMPLE_CODE, &data);
    let official = parsed.cards.clone();
    let plain = build_code(
        parsed.main_nation.unwrap(),
        parsed.ally_nation.unwrap(),
        &official,
        &data,
    )
    .expect("纯官方码");
    let zero_n = build_code_with_diy(
        parsed.main_nation.unwrap(),
        parsed.ally_nation.unwrap(),
        &official,
        &[("202612161200AAAA".to_owned(), 0)],
        &data,
    )
    .expect("零张条目跳过");
    assert_eq!(plain, SAMPLE_CODE);
    assert_eq!(zero_n, plain, "空段 / 零张 = 整段省略，与纯官方码一致");
    assert_eq!(
        parse_code(&plain, &data).diy_cards,
        Vec::<(String, u8)>::new()
    );
}

/// T80：文本卡表 `[DIY:码]` 行与 `DIY:` 分段往返；官方部分与实样逐字节不变。
#[test]
fn diy_text_lines_roundtrip() {
    use kz_core::deckcode::{build_code_with_diy, format_text_with_diy, DiyTextLine};
    let data = load_all();
    let parsed = parse_code(SAMPLE_CODE, &data);
    let official = parsed.cards.clone();
    let (main, ally) = (parsed.main_nation.unwrap(), parsed.ally_nation.unwrap());
    let diy = vec![
        DiyTextLine {
            code: "202612161200AAAA",
            name: "试作一号战车",
            cost: Some(5),
            n: 3,
        },
        DiyTextLine {
            code: "202612161200BBBB",
            name: "试作指令",
            cost: None,
            n: 1,
        },
    ];
    let text = format_text_with_diy(
        &DeckText {
            name: "测试 DIY 卡组",
            main,
            ally,
            hq_name: Some("布良斯克"),
            cards: &official,
        },
        &diy,
        &data,
    )
    .expect("DIY 文本生成成功");
    // DIY 分段行形如 `3x (5K) 试作一号战车[DIY:202612161200AAAA]`。
    assert!(
        text.contains("3x (5K) 试作一号战车[DIY:202612161200AAAA]"),
        "DIY 行带 [DIY:码] 后缀：{text}"
    );
    assert!(
        text.contains("1x (0K) 试作指令[DIY:202612161200BBBB]"),
        "缺费用按 0"
    );
    assert!(text.contains("DIY:"), "DIY 分段头");
    let reparsed = parse_text(&text, &data);
    assert!(
        reparsed.errors.is_empty(),
        "DIY 文本解析无错：{:?}",
        reparsed.errors
    );
    // 文本解析保「文本顺序」（分段序 = 主国段 → 盟国段），与码序不同——按集合比。
    let key = |cards: &[(String, u8)]| {
        let mut v: Vec<(String, u8)> = cards.to_vec();
        v.sort();
        v
    };
    assert_eq!(key(&reparsed.cards), key(&official), "官方部分不变");
    assert_eq!(
        reparsed.diy_cards,
        vec![
            ("202612161200AAAA".to_owned(), 3),
            ("202612161200BBBB".to_owned(), 1),
        ],
        "[DIY:码] 行保序回读"
    );
    // 官方部分逐字节与纯官方文本一致（DIY 分段之外）。
    let plain = format_text(
        &DeckText {
            name: "测试 DIY 卡组",
            main,
            ally,
            hq_name: Some("布良斯克"),
            cards: &official,
        },
        &data,
    )
    .expect("纯官方文本生成成功");
    let code_line = |s: &str| {
        s.lines()
            .find(|l| l.starts_with("%%"))
            .expect("末行卡组码")
            .to_owned()
    };
    assert!(
        text.starts_with(&plain.split("%%").next().unwrap_or("").to_owned()),
        "官方段逐字节同源"
    );
    let mixed =
        build_code_with_diy(main, ally, &official, &reparsed.diy_cards, &data).expect("混合码");
    assert_eq!(
        code_line(&text),
        mixed,
        "文本末行码 = 官方段 + |DIY| 段（build_code_with_diy 同源）"
    );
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

/// B6b-1 任务 2：中立卡段——写侧补 `Neutral:` 段（解析侧 `nation_from_en("Neutral")`
/// 与旧版 parse_text 都认该段头），导出 → 再导入逐卡一致。官方数据暂无可构筑中立卡
/// （2026-12-18 实查 playable+中立 = 0 张），用合成数据驱动写读两侧；两张「双面人」
/// 同名同费异国，迫使分段国家过滤真正起作用（无段头回读会撞重名报未知卡）。
#[test]
fn neutral_section_text_roundtrip() {
    use kz_core::model::{Card, Category, Rarity};
    let mk = |id: &str, name: &str, nation: Nation, cost: u8, code: &str| Card {
        id: id.to_owned(),
        name: name.to_owned(),
        official_name: name.to_owned(),
        english: "TEST".to_owned(),
        nation,
        cost: Some(cost),
        action_cost: None,
        attack: None,
        defense: None,
        rarity: Rarity::Iron,
        card_type: "单位".to_owned(),
        series: "测试".to_owned(),
        category: Category::Official,
        variant: "无".to_owned(),
        pool: "活跃".to_owned(),
        playable: true,
        keywords: vec![],
        triggers: vec![],
        effects: vec![],
        targets: vec![],
        import_code: Some(code.to_owned()),
        text_flat: String::new(),
        from_relations: vec![],
        to_relations: vec![],
        image_rel: String::new(),
    };
    let data = OfficialData::build(
        vec![
            mk("t_sov", "红步兵", Nation::SovietUnion, 1, "Qa"),
            mk("t_sov2", "双面人", Nation::SovietUnion, 2, "Qy"),
            mk("t_usa", "蓝坦克", Nation::UnitedStates, 4, "Qb"),
            mk("t_neu", "双面人", Nation::Neutral, 2, "Qz"),
        ],
        vec![],
        vec![],
    )
    .expect("合成数据构建");
    let cards = vec![
        ("t_sov".to_owned(), 3),
        ("t_sov2".to_owned(), 1),
        ("t_usa".to_owned(), 2),
        ("t_neu".to_owned(), 1),
    ];
    let text = format_text(
        &DeckText {
            name: "中立测试卡组",
            main: Nation::SovietUnion,
            ally: Nation::UnitedStates,
            hq_name: None,
            cards: &cards,
        },
        &data,
    )
    .expect("含中立卡文本生成成功");
    assert!(
        text.contains("Neutral:\n1x (2K) 双面人\n"),
        "正文补中立段：{text}"
    );
    let reparsed = parse_text(&text, &data);
    assert!(
        reparsed.errors.is_empty(),
        "含中立段文本解析无错：{:?}",
        reparsed.errors
    );
    assert_eq!(reparsed.cards, cards, "导出 → 再导入逐卡一致（含中立卡）");
    let reformatted = format_text(
        &DeckText {
            name: "中立测试卡组",
            main: Nation::SovietUnion,
            ally: Nation::UnitedStates,
            hq_name: None,
            cards: &reparsed.cards,
        },
        &data,
    )
    .expect("再生成成功");
    assert_eq!(reformatted, text, "含中立段文本再生成逐字节一致");
}

/// B6b-1 任务 2（解析侧实证，真实数据）：`Neutral:` 段 + 真实中立卡行可逐卡回读
/// （卡由导入码定位，名字 / 费用不硬编码；中立 = 「爆破（衍生物）」Cv，0 费）。
#[test]
fn parse_text_reads_real_neutral_section() {
    let data = load_all();
    let card = |code: &str| {
        data.cards
            .iter()
            .find(|c| c.import_code.as_deref() == Some(code))
            .unwrap_or_else(|| panic!("数据缺导入码 {code} 的卡"))
    };
    let (sov, usa, neu) = (card("7Z"), card("bP"), card("Cv"));
    assert_eq!(sov.nation, Nation::SovietUnion);
    assert_eq!(usa.nation, Nation::UnitedStates);
    assert_eq!(neu.nation, Nation::Neutral);
    let text = format!(
        "中立段回读\nMajor power: Soviet\nAlly: USA\n\nSoviet:\n1x ({}K) {}\n\nUSA:\n2x ({}K) {}\n\nNeutral:\n3x ({}K) {}\n",
        sov.cost.unwrap_or(0),
        sov.name,
        usa.cost.unwrap_or(0),
        usa.name,
        neu.cost.unwrap_or(0),
        neu.name
    );
    let parsed = parse_text(&text, &data);
    assert!(
        parsed.errors.is_empty(),
        "中立段应可解析：{:?}",
        parsed.errors
    );
    assert_eq!(
        parsed.cards,
        vec![
            (sov.id.clone(), 1),
            (usa.id.clone(), 2),
            (neu.id.clone(), 3),
        ],
        "主 / 盟 / 中立三段逐卡回读"
    );
}

/// B6b-1 任务 1：卡组含不可构筑卡（老兵 / 衍生物）→ `format_text` 整体报错
/// （修复前 `if let Ok` 吞错，「成功」产出缺末行卡组码的文本且无任何提示）。
#[test]
fn format_text_unbuildable_card_errors() {
    let data = load_all();
    let bad = data
        .cards
        .iter()
        .find(|c| !c.buildable())
        .expect("官方数据含不可构筑卡（老兵 / 衍生物）")
        .clone();
    let main = data
        .cards
        .iter()
        .find(|c| c.buildable() && c.nation == Nation::SovietUnion)
        .expect("苏联可构筑卡")
        .clone();
    let out = format_text(
        &DeckText {
            name: "脏卡组",
            main: Nation::SovietUnion,
            ally: Nation::UnitedStates,
            hq_name: None,
            cards: &[(main.id.clone(), 1), (bad.id.clone(), 1)],
        },
        &data,
    );
    assert!(
        matches!(out, Err(CodeError::Unbuildable { .. })),
        "不可构筑卡必须整体报 Err：{out:?}"
    );
}
