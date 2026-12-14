//! T45 卡组图取证：宇 宙 苏（官方版式）/ Leo·中跳（与旧版同卡组并排）/ DIY 分支 /
//! 长代码换行。产物落 `docs/07-验收/M5-导入导出与卡组图/shots/`（已 gitignore，决策 #51）。
//!
//! Leo·中跳 的卡表来自旧库 `05_KARDS 工作台/data/user.db`（只读查询，2026-12-14）。

use std::path::{Path, PathBuf};

use kz_app::widgets::nation_grid::icon_stem;
use kz_core::deck_image::{deck_image_slots, DeckImageSlot};
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    parse_text, Deck, Nation, OfficialData,
};
use kz_media::deck_image::{
    image_file_name, image_width, render_png, resolve_fonts, DeckImageSpec, FontBytes, ImageSlot,
    CELL_H, CELL_W, COLS, MARGIN, ROWS,
};

const BG: [u8; 3] = [244, 241, 234];

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn shots_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-验收/M5-导入导出与卡组图/shots")
}

fn load_all() -> OfficialData {
    let root = data_dir();
    let cards = load_official_from_reader(
        std::fs::File::open(root.join("官方导出_official/cards.jsonl")).expect("cards"),
    )
    .expect("解析 cards");
    let relations = load_relations_from_reader(
        std::fs::File::open(root.join("官方导出_official/relations.jsonl")).expect("relations"),
    )
    .expect("解析 relations");
    let hqs = load_hq_placeholders_from_reader(
        std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs"),
    )
    .expect("解析 hqs");
    OfficialData::build(cards, relations, hqs).expect("索引")
}

/// 实样「宇 宙 苏」→ Deck。
fn sample_deck(data: &OfficialData) -> Deck {
    let text = std::fs::read_to_string(data_dir().join("../资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt"))
        .expect("实样文本");
    let parsed = parse_text(&text, data);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    deck_of(
        parsed.name.unwrap_or_default(),
        parsed.main_nation.unwrap(),
        parsed.ally_nation.unwrap(),
        parsed.hq_name,
        parsed.cards,
    )
}

fn deck_of(
    name: String,
    main: Nation,
    ally: Nation,
    hq: Option<String>,
    cards: Vec<(String, u8)>,
) -> Deck {
    Deck {
        id: "d".into(),
        name,
        mode: kz_core::MODE_OFFICIAL.into(),
        main_nation: main,
        ally_nation: ally,
        hq_name: hq,
        cards: cards.into_iter().collect(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-14T00:00:00Z".into(),
        updated_at: "2026-12-14T00:00:00Z".into(),
    }
}

/// 旧库读出的 Leo·中跳（主 05美国 / 盟 10澳新 / HQ 瑟堡，39 张）。
fn leo_deck() -> Deck {
    let rows = [
        ("task_force_44", 4u8),
        ("the_war_machine", 4),
        ("5th_rangers", 3),
        ("nzans", 3),
        ("war_bonds", 3),
        ("alamo_scouts", 2),
        ("aztec_eagles", 2),
        ("repel_the_attack", 2),
        ("the_anzac_spirit", 2),
        ("b29_superfortress", 1),
        ("counter_strike", 1),
        ("duress", 1),
        ("fifth_ohio", 1),
        ("napalm", 1),
        ("naval_battle", 1),
        ("rock_of_the_marne", 1),
        ("seaborne_invasion", 1),
        ("strategic_bombing", 1),
        ("thunderbolt", 1),
        ("tigercat", 1),
        ("tropic_lightning", 1),
        ("us_military_research", 1),
        ("uss_missouri", 1),
    ];
    deck_of(
        "Leo·中跳".into(),
        Nation::UnitedStates,
        Nation::Anzac,
        Some("瑟堡".into()),
        rows.iter().map(|(id, n)| ((*id).to_owned(), *n)).collect(),
    )
}

fn icon_path(n: Nation) -> Option<PathBuf> {
    let dir = kz_app::app::icon_dir();
    let stem = icon_stem(n)?;
    ["_k", "_w", ""]
        .iter()
        .map(|s| dir.join(format!("{stem}{s}.png")))
        .find(|p| p.is_file())
}

fn render(deck: &Deck, data: &OfficialData, code: &str, out_name: &str) -> image::RgbImage {
    let core_slots = deck_image_slots(deck, data);
    assert_eq!(core_slots.len(), (COLS * ROWS) as usize, "恒 40 格");
    let cards = kz_media::CardSource::open(
        data_dir().join("卡牌图片_images"),
        Some(data_dir().join("cards.zip")),
    );
    let assets: Vec<(Option<Vec<u8>>, Option<PathBuf>)> = core_slots
        .iter()
        .map(|s| match s {
            DeckImageSlot::Card(id) => {
                let card = data.card(id);
                // 未知卡码（DIY / 脏数据）没有卡图与国籍：图标回落到主国（M9 接 DIY 库后换）。
                let nation = card.map(|c| c.nation).unwrap_or(deck.main_nation);
                (
                    card.and_then(|c| cards.read(&c.image_rel)),
                    icon_path(nation),
                )
            }
            DeckImageSlot::Hq { nation, .. } | DeckImageSlot::Blank { nation } => {
                (None, icon_path(*nation))
            }
        })
        .collect();
    let slots: Vec<ImageSlot<'_>> = core_slots
        .iter()
        .zip(&assets)
        .map(|(s, (img, icon))| match s {
            DeckImageSlot::Card(_) => ImageSlot::Card {
                image: img.as_deref(),
                icon: icon.as_deref(),
            },
            DeckImageSlot::Hq { label, .. } => ImageSlot::Frame {
                icon: icon.as_deref(),
                label,
            },
            DeckImageSlot::Blank { .. } => ImageSlot::Frame {
                icon: icon.as_deref(),
                label: "",
            },
        })
        .collect();

    let fonts_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let regular =
        std::fs::read(fonts_dir.join("SourceHanSansSC-Regular.subset.ttf")).expect("字体");
    let bold = std::fs::read(fonts_dir.join("SourceHanSansSC-Medium.subset.ttf")).expect("字体");
    let fonts = resolve_fonts(None, &regular, &bold);
    let spec = DeckImageSpec {
        title: &deck.name,
        subtitle: &kz_core::nation_line(deck.main_nation, deck.ally_nation, false),
        code,
        slots: &slots,
    };
    let png = render_png(
        &spec,
        &FontBytes {
            regular: &fonts.regular,
            bold: &fonts.bold,
        },
    )
    .expect("渲染成功");

    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path: &Path = &dir.join(out_name);
    std::fs::write(path, &png).unwrap();
    image::load_from_memory(&png).expect("PNG 可解码").to_rgb8()
}

/// 区域平均色。
fn mean(img: &image::RgbImage, x: u32, y: u32, w: u32, h: u32) -> [f32; 3] {
    let mut acc = [0.0f32; 3];
    let mut n = 0.0;
    for py in y..(y + h).min(img.height()) {
        for px in x..(x + w).min(img.width()) {
            let p = img.get_pixel(px, py);
            for k in 0..3 {
                acc[k] += p.0[k] as f32;
            }
            n += 1.0;
        }
    }
    [acc[0] / n, acc[1] / n, acc[2] / n]
}

fn is_bg(c: [f32; 3]) -> bool {
    (0..3).all(|k| (c[k] - BG[k] as f32).abs() < 6.0)
}

/// 第 idx 格的左上角（官方版式，标题区只有一行小字）。
fn cell_origin(img: &image::RgbImage, idx: u32, header_h: u32) -> (u32, u32) {
    assert_eq!(img.width(), image_width());
    let x = MARGIN + idx % COLS * (CELL_W + 8);
    let y = MARGIN + header_h + idx / COLS * (CELL_H + 8);
    (x, y)
}

#[test]
#[ignore = "取证生成器（debug 约 30s、重 CPU：并行会挤抖快照测试）；手动跑：cargo nextest run -p kz-app --test deck_image_export -- --ignored"]
fn renders_sample_and_leo_with_style_facts() {
    let data = load_all();

    // ① 宇 宙 苏：官方版式，40 格满载（39 卡 + HQ 末格）。
    let sample = sample_deck(&data);
    let code = kz_core::build_code(
        sample.main_nation,
        sample.ally_nation,
        &sample
            .cards
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect::<Vec<_>>(),
        &data,
    )
    .expect("实样码");
    let img = render(
        &sample,
        &data,
        &code,
        &image_file_name(&sample.name, "2026-12-14"),
    );
    assert_eq!(img.width(), 1620, "旧版图宽");
    assert_eq!(img.height(), 974, "单行小字 → 旧版图高");
    // 首格有卡图（非底色），末格是 HQ 线框（有黑边像素）。
    assert!(
        !is_bg(mean(&img, MARGIN + 8, MARGIN + 58 + 8, 40, 40)),
        "首格卡图"
    );
    let (hx, hy) = cell_origin(&img, 39, 58);
    assert!(
        !is_bg(mean(&img, hx + 20, hy + CELL_H / 2 - 20, 40, 40)),
        "HQ 格图标/线框"
    );
    // 空位格（无）时整格仍应只有线框——本卡组 40 格全满，无空位，检查一次边框像素。
    assert!(!is_bg(mean(&img, hx, hy, 3, 30)), "HQ 格左边线");

    // ② Leo·中跳：与旧版同卡组（旧图另存作并排基准）。
    let leo = leo_deck();
    let leo_code = kz_core::build_code(
        leo.main_nation,
        leo.ally_nation,
        &leo.cards
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect::<Vec<_>>(),
        &data,
    )
    .expect("Leo 码");
    let leo_img = render(
        &leo,
        &data,
        &leo_code,
        &image_file_name(&leo.name, "2026-12-14"),
    );
    assert_eq!(leo_img.height(), 974);

    // ③ DIY 分支：HQ 第 1 格、卡从第 2 格起。
    let mut diy = leo.clone();
    diy.mode = kz_core::MODE_DIY.into();
    let diy_img = render(&diy, &data, &leo_code, "T45-Leo·中跳-diy分支.png");
    let (hx, hy) = cell_origin(&diy_img, 0, 58);
    assert!(
        !is_bg(mean(&diy_img, hx + 20, hy + CELL_H / 2 - 20, 40, 40)),
        "DIY HQ 首格"
    );
    let (cx, cy) = cell_origin(&diy_img, 1, 58);
    assert!(
        !is_bg(mean(&diy_img, cx + 8, cy + 8, 40, 40)),
        "DIY 第 2 格是卡图"
    );

    // ④ 空位线框 + 国家图标（产品 61）：2 张卡的短卡组 → 中间 37 格空位。
    let short = deck_of(
        "短卡组".into(),
        Nation::SovietUnion,
        Nation::UnitedStates,
        None,
        vec![
            (data.by_import_code["7Z"].clone(), 1),
            (data.by_import_code["bP"].clone(), 1),
        ],
    );
    let short_img = render(&short, &data, "", "T45-空位线框.png");
    let (bx, by) = cell_origin(&short_img, 10, 58);
    assert!(!is_bg(mean(&short_img, bx, by + 20, 3, 40)), "空位左边线");
    assert!(
        !is_bg(mean(
            &short_img,
            bx + CELL_W / 2 - 20,
            by + CELL_H / 2 - 25,
            40,
            40
        )),
        "空位中心国家图标"
    );
    assert!(
        is_bg(mean(&short_img, bx + 30, by + 20, 30, 30)),
        "空位其余是底色"
    );

    // ⑤ 长代码换行：标题区加高一行、卡图整体下移。
    let long_code = format!("%%45|{}", "AB".repeat(200));
    let wrapped = render(&sample, &data, &long_code, "T45-长代码换行.png");
    assert!(wrapped.height() > 974, "换行后标题区加高");
    assert_eq!(wrapped.width(), 1620, "宽不变");
}
