//! T74 取证测试：默认空状态单位卡渲染 vs 官方样张逐像素对比。
//!
//! 非 ignore 单测不依赖外部样张（尺寸 / 圆角 mask / 常量数值）；
//! `probe_default_unit_matches_reference` 为 `#[ignore]` 取证测试——依赖本机
//! 素材与样张，手动 `cargo test -p kz-media --test diy_render_probe -- --ignored --nocapture`
//! 运行，产出（渲染图 / 热图 / 并排图）落 `local/shots/m09/`。
//!
//! **最终阈值口径（T74 收敛轮 + 主会话拍板 2026-12-17，详见 T74-可行性.md）**：
//! 浏览器 canvas clip 走 skia *analytic* AA（覆盖度任意值），tiny-skia 只有 16 级
//! 超采样 AA（覆盖度恒为 n/16），在四角圆弧过渡带结构性不一致（21 像素 max=27）。
//! 拍板口径：**非圆弧区逐像素 max≤2 且差异像素 0；四角圆弧过渡带（quad 路径
//! ±2px）豁免，豁免区 >2 像素数 ≤100、max ≤40（防退化）**。

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use kz_render::diy_render;

// 官方导出样张（需求方指定基准；SHA-256 fa302634…3812）经 env `KARZS_DIY_REF`
// 传入；本机登记见 local/machine.md 的 paths.diy_ref_card（不入库），不再写死在本仓源码
//（用法见下方样张比对测试）。
/// 素材目录（仓库内：`data/diy-assets/CardMake/`，相对本 crate 两级向上）。
fn card_make_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/diy-assets/CardMake")
}

/// 取证产物目录（入库）。
fn shots_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local/shots/m09")
}

// ===== 不依赖样张的单测 =====

#[test]
fn blank_canvas_is_1000x1404_and_fully_transparent() {
    let c = diy_render::Canvas::new(1000, 1404);
    assert_eq!((c.width(), c.height()), (1000, 1404));
    assert!(
        c.to_rgba8().pixels().all(|p| p[3] == 0),
        "画布必须全像素 alpha=0（样张插画区/圆角外为透明）"
    );
}

#[test]
fn consts_match_t74_measured_values() {
    // 逐项锁值（出处见 consts.rs 注释）；改动必须先过样张实测并更新验收文档。
    assert_eq!(diy_render::CANVAS_W, 1000);
    assert_eq!(diy_render::CANVAS_H, 1404);
    assert!((diy_render::CORNER_RADIUS - 29.0).abs() < f32::EPSILON);
    assert_eq!((diy_render::COUNTRY_X, diy_render::COUNTRY_Y), (192, 25));
    assert_eq!(diy_render::COUNTRY_BAR_RECT, [192, 28, 784, 154]);
    assert_eq!(diy_render::COUNTRY_BAR_RGB, [32, 40, 46]);
    assert_eq!((diy_render::CARD_NUM_X, diy_render::CARD_NUM_Y), (131, 56));
    assert_eq!((diy_render::CATEGORY_X, diy_render::CATEGORY_Y), (163, 937));
    assert_eq!(diy_render::RARITY_CENTER_X, 500);
    assert_eq!(diy_render::RARITY_Y, 1348);
}

#[test]
fn rounded_mask_clears_four_corners_and_feathers_arc() {
    let mut c = diy_render::Canvas::new(1000, 1404);
    // 全幅贴不透明白，再裁圆角
    let mut white = image::RgbImage::new(1000, 1404);
    for p in white.pixels_mut() {
        *p = image::Rgb([255, 255, 255]);
    }
    c.paste(&image::DynamicImage::ImageRgb8(white).to_rgba8(), 0, 0);
    c.apply_rounded_corners(diy_render::CORNER_RADIUS);
    let img = c.to_rgba8();

    // 四角必须 alpha=0（样张圆角外透明）
    for (x, y) in [
        (0u32, 0u32),
        (999, 0),
        (0, 1403),
        (999, 1403),
        (3, 3),
        (995, 1400),
    ] {
        assert_eq!(img.get_pixel(x, y)[3], 0, "角像素 ({x},{y}) 应透明");
    }
    // 边中部与中心必须完全不透明
    for (x, y) in [
        (500u32, 0u32),
        (0u32, 700u32),
        (999u32, 700u32),
        (500u32, 500u32),
    ] {
        assert_eq!(img.get_pixel(x, y)[3], 255, "非角像素 ({x},{y}) 应不透明");
    }
    // 圆弧过渡（quad 路径）：像素 (7,7) 恰被 quad 边界穿过 → 部分覆盖
    let arc = img.get_pixel(7, 7)[3];
    assert!(
        arc > 0 && arc < 255,
        "圆弧像素 (7,7) 应有部分覆盖度，实测 alpha={arc}"
    );
    // 弧内一格应完全不透明（quad 边界 x_b(8.5)≈6.1，(8,8) 全在界内）
    assert_eq!(img.get_pixel(8, 8)[3], 255);
    assert_eq!(img.get_pixel(9, 9)[3], 255);
    // 弧外一格应全透明（quad 边界 x_b(6.5)≈8.1，(6,6) 全在界外）
    assert_eq!(img.get_pixel(6, 6)[3], 0);
}

// ===== T75 常量锁值（旧版 diy-render.js 实读；出处行号见 consts.rs 注释）=====

#[test]
fn t75_consts_match_source_readings() {
    use diy_render::consts as c;
    // 费用 / 卡号底图（L347-389；K ≥10 走 (144,68)——任务书误写同位，以源码为准）
    assert_eq!((c::COST_SMALL_POS, c::COST_SMALL_SIZE), ((32, 45), 160.0));
    assert_eq!(c::COST_BIG_TENS_POS, (28, 60));
    assert_eq!(c::COST_BIG_UNITS_POS, (79, 60));
    assert_eq!(c::COST_BIG_SIZE, 109.0);
    assert_eq!(c::K_SMALL_POS, (131, 56));
    assert_eq!(c::K_BIG_POS, (144, 68));
    // 行动 / 攻 / 防（L392-403 实读：两位 @208/690,1001，84px）
    assert_eq!(c::ACT_SMALL_POS, (128, 111));
    assert_eq!(c::ACT_SMALL_SIZE, 65.0);
    assert_eq!(c::ACT_BIG_POS, (144, 109));
    assert_eq!(c::ACT_BIG_SIZE, 40.0);
    assert_eq!(c::ATK_SMALL_POS, (223, 986));
    assert_eq!(c::ATK_SMALL_SIZE, 124.0);
    assert_eq!(c::ATK_BIG_POS, (208, 1001));
    assert_eq!(c::ATK_BIG_SIZE, 84.0);
    assert_eq!(c::DEF_SMALL_POS, (705, 986));
    assert_eq!(c::DEF_BIG_POS, (690, 1001));
    // 指令分支 / 卡名锚点
    assert_eq!(c::ORDER_BAR_POS, (844, 49));
    assert_eq!(c::ORDER_CATEGORY_POS, (455, 909));
    assert_eq!(c::EMBLEM_CENTER, (895, 105));
    assert_eq!(c::NAME_UNIT_POS, (521, 105));
    assert_eq!(c::NAME_ORDER_Y, 1010);
    assert_eq!(c::NAME_SIZE_DEFAULT, 72.0);
    // 折行 / 基线偏移（拉丁偏移缺省：名 0 / 正文 4——§6.2 的 0.6×字号在旧库
    // 即这两个可调字段，见 T75 验收文档偏差清单）
    assert_eq!(c::TEXT_WRAP_MAX, 856.0);
    assert_eq!(c::TEXT_LEFT_X, 72);
    assert_eq!(c::NAME_LATIN_OFFSET_DEFAULT, 0.0);
    assert_eq!(c::TEXT_LATIN_OFFSET_DEFAULT, 4.0);
    // 词条 / 正文首行 / 署名 / 角标
    assert_eq!(c::KW_UNIT_Y, 1114);
    assert_eq!(c::KW_ORDER_BASE_Y, 1010);
    assert_eq!(c::TEXT_UNIT_WITH_KW_Y, 1177);
    assert_eq!(c::TEXT_UNIT_NO_KW_Y, 1117);
    assert_eq!(c::FOOTER_POS, (65, 1320));
    assert_eq!(c::CORNER_CENTER, (950, 1360));
    assert_eq!(c::SET_ICON_SCALE_DEFAULT, 1.25);
}

#[test]
fn t75_set_icon_base_w_table_is_11_entries() {
    let expected = [
        ("基础", 52),
        ("军团", 54),
        ("冬季战争", 42),
        ("忠诚", 42),
        ("战区", 56),
        ("战友", 42),
        ("秘密行动", 48),
        ("突破", 54),
        ("血与铁", 47),
        ("海战", 47),
        ("世纪大战", 48),
    ];
    assert_eq!(diy_render::SET_ICON_BASE_W.len(), 11, "L279-282 实读 11 套");
    for (i, (name, w)) in expected.iter().enumerate() {
        assert_eq!(diy_render::SET_ICON_BASE_W[i], (*name, *w));
    }
    // 未知套装退「基础」基准宽（L292 语义）
    assert_eq!(diy_render::set_icon_base_w("不存在的套装"), 52);
    assert_eq!(diy_render::set_icon_base_w("海战"), 47);
}

#[test]
fn t75_keywords_table_is_26_entries() {
    // 任务书写「25 词」系笔误：旧版 diy-render.js L58-60 实读 26 条（text.rs
    // 已锁内容，此处锁条数出口口径）。
    assert_eq!(diy_render::KEYWORDS.len(), 26);
    assert!(diy_render::KEYWORDS.contains(&"闪击"));
    assert!(diy_render::KEYWORDS.contains(&"部署："));
}

// ===== T76 常量锁值（旧版 diy-render.js L451-599 实读；出处行号见 consts.rs）=====

#[test]
fn t76_consts_match_source_readings() {
    use diy_render::consts as c;
    // 总部（L451-496 renderLocation）
    assert_eq!(
        c::LOC_NAME_SIZE_DEFAULT,
        62.0,
        "L453 缺省 62（common 是 72）"
    );
    assert_eq!(c::LOC_ENG_NAME_Y, 58);
    assert_eq!(c::LOC_ENG_NAME_SIZE_ADD, 120.0, "L456 nameSize+120");
    assert_eq!(
        (c::LOC_ENG_NAME_SIZE_MIN, c::LOC_ENG_NAME_SIZE_MAX),
        (40.0, 300.0),
        "L456 clamp 40..300"
    );
    assert_eq!(c::LOC_ENG_NAME_RGB, [219, 213, 200], "L458 #dbd5c8");
    assert_eq!(
        (c::LOC_SHIELD_CENTER_X, c::LOC_SHIELD_Y),
        (500, 100),
        "L466 @(500-w/2, 100)"
    );
    assert_eq!(
        (c::LOC_EMBLEM_CENTER_X, c::LOC_EMBLEM_Y),
        (500, 202),
        "L471 @(500-w/2, 202)，偏移用 categoryOffset"
    );
    assert_eq!(
        (c::LOC_HP_SIZE, c::LOC_HP_Y, c::LOC_HP_DEFAULT),
        (180.0, 777, 20)
    );
    assert_eq!(c::LOC_NAME_Y, 1056, "L485 卡名 y");
    assert_eq!(
        (c::LOC_TEXT_GAP, c::LOC_TEXT_LINE_H),
        (5.0, 70.0),
        "L491 +5、行距恒 70"
    );
    // 闪卡（L498-599 renderFlash）
    assert_eq!(
        c::FLASH_EMBLEM_CENTER,
        (900, 105),
        "L507 @(900,105)（非 common 的 895）"
    );
    assert_eq!(
        (c::FLASH_TEXT_WHITE, c::FLASH_TEXT_BLACK),
        ([255, 255, 255], [0, 0, 0]),
        "L531 纯白/黑（任务书猜的 #afae94/#3b3a40 系不成立）"
    );
    assert_eq!(c::FLASH_TEXT_LINE_H, 70.0, "L583 行距恒 70");
    assert_eq!(c::FLASH_RARITY_Y, 1342, "L591 稀有度 y");
}

#[test]
fn t76_flash_rarity_x_table() {
    // L590 实读：精英 450 / 特殊 462 / 限定 450 / 普通（含未知）437。
    assert_eq!(diy_render::flash::flash_rarity_x("普通"), 437);
    assert_eq!(diy_render::flash::flash_rarity_x("限定"), 450);
    assert_eq!(diy_render::flash::flash_rarity_x("精英"), 450);
    assert_eq!(diy_render::flash::flash_rarity_x("特殊"), 462);
    assert_eq!(diy_render::flash::flash_rarity_x("不存在的稀有度"), 437);
}

// ===== T75 渲染单测（依赖仓库内 data/diy-assets + OFL 字体，非 ignore）=====

/// OFL 字体根（仓库内 data/diy-assets/fonts）。
fn ofl_fonts() -> diy_render::DiyFonts {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/diy-assets/fonts");
    diy_render::DiyFonts::load(&[root.as_path()])
}

/// 统计区域 `(x0..x1, y0..y1)` 内恰好等于 `rgb` 的不透明像素数
/// （覆盖度 255 处 blend_solid 直写实色，文字核心像素应精确命中）。
fn ink_count(img: &image::RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, rgb: [u8; 3]) -> u32 {
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y);
            if p[3] == 255 && [p[0], p[1], p[2]] == rgb {
                n += 1;
            }
        }
    }
    n
}

/// T75 任务书样卡：中文卡名 + 英文混排 + 正文（# 与关键词）+ 词条 + 费用 4 攻 5 防 1。
fn sample_unit_style() -> diy_render::CardStyle {
    diy_render::CardStyle {
        cost: Some(4),
        action_cost: Some(2),
        attack: Some(5),
        defense: Some(1),
        name: "空降A1连".to_owned(),
        keywords: vec!["闪击".to_owned(), "部署 2".to_owned()],
        text: "闪击。你的步兵单位#获得守护#，部署：时抽 2 张牌。".to_owned(),
        text_custom: true,
        set_icon: Some("军团".to_owned()),
        show_footer: true,
        footer_text: "空中支援".to_owned(),
        ..Default::default()
    }
}

const NAME_RGB: [u8; 3] = [59, 58, 64]; // #3b3a40
const INK_RGB: [u8; 3] = [78, 78, 78]; // #4e4e4e
const NUM_RGB: [u8; 3] = [185, 184, 160]; // #b9b8a0

#[test]
fn t75_full_unit_card_renders_all_layers() {
    let fonts = ofl_fonts();
    let rendered = diy_render::render_card(&card_make_dir(), &fonts, &sample_unit_style())
        .expect("渲染完整单位卡失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 空卡对照：文字层画在不透明卡框上（alpha 不变），按 RGB 逐像素差异计数
    let empty = diy_render::render_default_unit_card(&card_make_dir()).expect("渲染空卡失败");
    let diff_vs_empty = rendered
        .pixels()
        .zip(empty.pixels())
        .filter(|(a, b)| a.0 != b.0)
        .count();
    assert!(
        diff_vs_empty > 20000,
        "完整卡相对空卡应有大量文字/数值墨水差异（实测 {diff_vs_empty}）"
    );

    // 卡名区（middle @(521,105)，深色 #3b3a40）：中文粗黑 + 拉丁 Roboto 混排
    let name_ink = ink_count(&rendered, 300, 55, 720, 155, NAME_RGB);
    assert!(name_ink > 300, "卡名区应有大片深色墨水（实测 {name_ink}）");

    // 费用 4：160px @(32,45) #b9b8a0
    let cost_ink = ink_count(&rendered, 30, 40, 200, 215, NUM_RGB);
    assert!(cost_ink > 300, "费用数字应可见（实测 {cost_ink}）");

    // 攻 5：124px @(223,986)；防 1：124px @(705,986)
    let atk_ink = ink_count(&rendered, 210, 970, 360, 1120, NUM_RGB);
    assert!(atk_ink > 300, "攻数字应可见（实测 {atk_ink}）");
    let def_ink = ink_count(&rendered, 690, 970, 840, 1120, NUM_RGB);
    assert!(def_ink > 300, "防数字应可见（实测 {def_ink}）");

    // 词条行（y=1114 起，60px #4e4e4e）
    let kw_ink = ink_count(&rendered, 100, 1108, 900, 1180, INK_RGB);
    assert!(kw_ink > 100, "词条行应可见（实测 {kw_ink}）");

    // 正文首行（y=1178 起，62px #4e4e4e，含关键词加粗与 # 段）
    let text_ink = ink_count(&rendered, 60, 1170, 940, 1260, INK_RGB);
    assert!(text_ink > 300, "正文首行应可见（实测 {text_ink}）");

    // 词条数字段偏移 (+2,+5) 后仍落在词条带内（Frank-Demi→Roboto 回退已由
    // 字体链单测覆盖，这里只验墨水存在）
    assert!(kw_ink + text_ink > 500);

    // 套装角标「军团」：中心 (950,1360)，基准宽 54×1.25 ≈ 68px 盒——
    // 与空卡同区对比，应出现明显像素差异
    let corner_diff = (920..980u32)
        .flat_map(|x| (1330..1392u32).map(move |y| (x, y)))
        .filter(|&(x, y)| rendered.get_pixel(x, y).0 != empty.get_pixel(x, y).0)
        .count();
    assert!(
        corner_diff > 100,
        "角标区应产生像素差异（实测 {corner_diff}）"
    );

    // 署名（FangZhengKaiTi 缺失退 OFL 思源，记偏差）@(65,1320) #4e4e4e——
    // 16px 小字完全覆盖像素少，改数暗色像素
    let footer_ink = (60..400u32)
        .flat_map(|x| (1315..1360u32).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let p = rendered.get_pixel(x, y);
            p[3] == 255 && p[0] < 130 && p[1] < 130 && p[2] < 140
        })
        .count();
    assert!(footer_ink > 30, "署名应可见（实测 {footer_ink}）");
}

#[test]
fn t75_order_card_branches() {
    let fonts = ofl_fonts();
    let style = diy_render::CardStyle {
        template: diy_render::Template::Order,
        bar_stem: "美国".to_owned(),
        category_stem: "指令".to_owned(),
        cost: Some(3),
        name: "空中支援".to_owned(),
        keywords: vec!["闪击".to_owned()],
        text: "你的一个单位获得+1攻击。".to_owned(),
        ..Default::default()
    };
    let rendered =
        diy_render::render_card(&card_make_dir(), &fonts, &style).expect("渲染指令卡失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 指令卡名：top 基线整幅居中 y=1010，恒 #4e4e4e（非单位深色）
    let name_ink = ink_count(&rendered, 200, 1005, 800, 1090, INK_RGB);
    assert!(name_ink > 300, "指令卡名应可见（实测 {name_ink}）");
    let name_dark = ink_count(&rendered, 200, 1005, 800, 1090, NAME_RGB);
    assert_eq!(name_dark, 0, "指令卡名不得用单位深色");

    // 指令词条 y = 1010 + nameSize(72) = 1082 起
    let kw_ink = ink_count(&rendered, 100, 1075, 900, 1145, INK_RGB);
    assert!(kw_ink > 100, "指令词条应可见（实测 {kw_ink}）");

    // 指令正文 y = 1010+72+60+5+1 = 1148 起
    let text_ink = ink_count(&rendered, 60, 1140, 940, 1230, INK_RGB);
    assert!(text_ink > 100, "指令正文应可见（实测 {text_ink}）");

    // 费用 3：160px @(32,45)（指令也画费用）
    let cost_ink = ink_count(&rendered, 30, 40, 200, 215, NUM_RGB);
    assert!(cost_ink > 300, "指令费用数字应可见（实测 {cost_ink}）");

    // 行动/攻/防全不画：与指令空卡（同框同种类）对比，攻位 (223,986) 124px
    // 区域不得新增 #b9b8a0 数字墨水（同时规避卡框自带同色像素的误报）
    let plain = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Order,
            bar_stem: "美国".to_owned(),
            category_stem: "指令".to_owned(),
            show_number: false,
            cost: None,
            rarity: None,
            ..Default::default()
        },
    )
    .expect("渲染指令空卡失败");
    let atk_ink = ink_count(&rendered, 210, 970, 360, 1120, NUM_RGB);
    let atk_ink_plain = ink_count(&plain, 210, 970, 360, 1120, NUM_RGB);
    assert_eq!(
        atk_ink, atk_ink_plain,
        "指令卡不得画攻防数字（有卡 {atk_ink} / 空卡 {atk_ink_plain}）"
    );

    // 种类中格 @(455,909)：对「关闭显示种类」的指令卡（该分支什么都不画）对比
    let nocat = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Order,
            bar_stem: "美国".to_owned(),
            category_stem: "指令".to_owned(),
            show_number: false,
            cost: None,
            rarity: None,
            show_category: false,
            ..Default::default()
        },
    )
    .expect("渲染指令无种类卡失败");
    let diff = (455..545u32)
        .flat_map(|x| (909..999u32).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let a = rendered.get_pixel(x, y);
            let b = nocat.get_pixel(x, y);
            a.0 != b.0
        })
        .count();
    assert!(diff > 200, "指令种类中格应产生像素差异（实测 {diff}）");
}

#[test]
fn t75_unit_plates_when_category_hidden() {
    let fonts = ofl_fonts();
    let style = diy_render::CardStyle {
        show_category: false,
        attack: Some(5),
        defense: Some(1),
        ..Default::default()
    };
    let rendered =
        diy_render::render_card(&card_make_dir(), &fonts, &style).expect("渲染关种类单位卡失败");
    // 圆底板 (259,1026,r70)：取 (319,1026)（圆内、攻数字 '5'@223 右缘之外）
    let fill = rendered.get_pixel(319, 1026);
    assert_eq!([fill[0], fill[1], fill[2]], [46, 51, 47], "圆底板填充色");
    // 圆正上方描边带 (259,954)（|d−r|=2 ≤3.5）
    let stroke = rendered.get_pixel(259, 954);
    assert_eq!([stroke[0], stroke[1], stroke[2]], [217, 213, 200], "描边色");
    // 方底板中心 (500,1032)
    let sq = rendered.get_pixel(500, 1032);
    assert_eq!([sq[0], sq[1], sq[2]], [46, 51, 47], "方底板填充色");
    // 盾底板 (740,1026,r70)：取 (795,1026)（盾内、防数字 '1'@705 右缘之外）
    let sh = rendered.get_pixel(795, 1026);
    assert_eq!([sh[0], sh[1], sh[2]], [46, 51, 47], "盾底板填充色");
}

// ===== T76 渲染单测（依赖仓库内 data/diy-assets + OFL 字体，非 ignore）=====

/// T76 任务书总部样卡：波兰底图 + HP 缺省 20 + 英文名 MOSKOW（OFL 环境
/// 五国 woff2 退思源粗体，偏差 D9）+ 卡名 + 正文。
fn t76_location_style() -> diy_render::CardStyle {
    diy_render::CardStyle {
        template: diy_render::Template::Location,
        nation: "08波兰".to_owned(),
        english_name: "MOSKOW".to_owned(),
        name: "莫斯科要塞".to_owned(),
        text: "你的总部获得守护。".to_owned(),
        ..Default::default()
    }
}

const LOC_ENG_RGB: [u8; 3] = [219, 213, 200]; // #dbd5c8

#[test]
fn t76_location_default_card_renders() {
    let fonts = ofl_fonts();
    let rendered = diy_render::render_card(&card_make_dir(), &fonts, &t76_location_style())
        .expect("渲染总部卡失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // HP 缺省 20：180px @(y=777) 逐字符居中，#b9b8a0（L475-480）
    let hp_ink = ink_count(&rendered, 380, 770, 620, 960, NUM_RGB);
    assert!(hp_ink > 300, "总部 HP「20」应可见（实测 {hp_ink}）");

    // 英文名 MOSKOW：y=58 起 182px（62+120），#dbd5c8（OFL 环境 = 思源粗体 D9）
    let eng_ink = ink_count(&rendered, 100, 50, 900, 260, LOC_ENG_RGB);
    assert!(eng_ink > 300, "总部英文名应可见（实测 {eng_ink}）");

    // 卡名：恒 #4e4e4e y=1056（L482-486）
    let name_ink = ink_count(&rendered, 200, 1050, 800, 1130, INK_RGB);
    assert!(name_ink > 300, "总部卡名应可见（实测 {name_ink}）");

    // 正文：首行 y = 1056+62+5 = 1123，行距 70（L487-494）
    let text_ink = ink_count(&rendered, 60, 1115, 940, 1210, INK_RGB);
    assert!(text_ink > 100, "总部正文应可见（实测 {text_ink}）");

    // 边框拉伸后整体不透明量与「遮罩+白徽记」存在：波兰白徽记 300×324
    // @(500,202) 中心应有 #dbd5c8 系素材像素（非纯白画布）。
    let emblem_pixel = rendered.get_pixel(500, 210);
    assert!(
        emblem_pixel[3] == 255,
        "白徽记/遮罩应盖住 (500,210)（实测 {emblem_pixel:?}）"
    );
}

/// 层序实证（L452-473）：英文名画在遮罩**之前**——遮罩不透明处英文名被盖、
/// 遮罩透明处透出。
#[test]
fn t76_location_english_name_under_shield() {
    let fonts = ofl_fonts();
    // 无遮罩基线：找一枚 #dbd5c8 字形核心像素
    let base = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            show_country: false,
            ..t76_location_style()
        },
    )
    .expect("渲染无遮罩总部卡失败");
    let mut glyph = None;
    'outer: for y in 60..250u32 {
        for x in 100..900u32 {
            let p = base.get_pixel(x, y);
            if p[3] == 255 && [p[0], p[1], p[2]] == LOC_ENG_RGB {
                glyph = Some((x, y));
                break 'outer;
            }
        }
    }
    let (gx, gy) = glyph.expect("英文名应产出字形像素");

    // 有遮罩：波兰遮罩 800×560 @(100,100)。字形像素若落在遮罩不透明区 →
    // 被盖住（等于遮罩像素）；透明区 → 透出（等于基线像素）。
    let shield = image::open(card_make_dir().join("location/shields/波兰_遮罩.png"))
        .expect("读波兰遮罩失败")
        .to_rgba8();
    let with = diy_render::render_card(&card_make_dir(), &fonts, &t76_location_style())
        .expect("渲染有遮罩总部卡失败");
    let sx = gx as i64 - 100;
    let sy = gy as i64 - 100;
    let wp = with.get_pixel(gx, gy).0;
    if sx >= 0 && sy >= 0 && (sx as u32) < shield.width() && (sy as u32) < shield.height() {
        let sp = shield.get_pixel(sx as u32, sy as u32);
        if sp[3] == 255 {
            assert_ne!(
                [wp[0], wp[1], wp[2]],
                LOC_ENG_RGB,
                "遮罩不透明处英文名必须被盖住（层序：名在遮罩之下）"
            );
            return;
        }
    }
    let bp = base.get_pixel(gx, gy).0;
    assert_eq!(wp, bp, "遮罩透明处英文名应透出（与无遮罩基线一致）");
}

/// 闪卡金陆军单位卡（任务书样卡）：金框架、坦克兵种（land）、
/// 苏联徽记、费用 4 / 行动 2 / 攻 5 / 防 1、白字卡名。
#[test]
fn t76_flash_gold_land_unit_renders() {
    let fonts = ofl_fonts();
    let style = diy_render::CardStyle {
        template: diy_render::Template::Flash,
        nation: "04苏联".to_owned(),
        unit_type: "坦克单位".to_owned(),
        flash_color: "金色".to_owned(),
        cost: Some(4),
        action_cost: Some(2),
        attack: Some(5),
        defense: Some(1),
        name: "T-34 外籍兵团".to_owned(),
        keywords: vec!["闪击".to_owned()],
        text: "你的坦克单位获得+1攻击。".to_owned(),
        rarity: Some("特殊".to_owned()),
        ..Default::default()
    };
    let rendered =
        diy_render::render_card(&card_make_dir(), &fonts, &style).expect("渲染闪卡金陆军失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 费用恒白（#fff，不受字色影响）：160px @(32,45)
    let cost_ink = ink_count(&rendered, 30, 40, 200, 215, [255, 255, 255]);
    assert!(cost_ink > 300, "闪卡费用数字应为纯白（实测 {cost_ink}）");

    // 卡名黑（需求方 2026-12-17 拍板：金色框架恒黑，flashText 开关不再决定
    // 金卡字色）：middle @(521,105)
    let name_ink = ink_count(&rendered, 260, 50, 780, 160, [0, 0, 0]);
    assert!(name_ink > 300, "金闪卡卡名应为黑（实测 {name_ink}）");
    let name_white = ink_count(&rendered, 260, 50, 780, 160, [255, 255, 255]);
    assert_eq!(name_white, 0, "金闪卡卡名不得用白");

    // 攻 5 白：124px @(223,986)——数值四项恒白不随金卡黑字
    let atk_ink = ink_count(&rendered, 210, 970, 360, 1120, [255, 255, 255]);
    assert!(atk_ink > 300, "闪卡攻数字应为白（实测 {atk_ink}）");

    // 正文黑（金卡 ink 恒黑）：首行 y=1177 起（单位带词条 TEXT_UNIT_WITH_KW_Y）
    let text_ink = ink_count(&rendered, 60, 1170, 940, 1260, [0, 0, 0]);
    assert!(text_ink > 300, "金闪卡正文应为黑（实测 {text_ink}）");

    // 徽记：sov.png 133×127 pctScale(0)=1 @中心 (900,105)。旧版 drawImage 落在
    // 半像素位 (833.5,41.5)——canvas 双线性重采样与我们 paste_scaled 的整数取整
    // 逐像素必不一致（T75 偏差 D5 同类），改双断言：a) 有/无徽记两渲染在
    // 徽记盒内大量像素差异（画出且画对位置）；b) 盒内颜色命中素材不透明色集。
    let sov = image::open(card_make_dir().join("flashCard/country/sov.png"))
        .expect("读闪卡苏联徽记失败")
        .to_rgba8();
    let mut colors = std::collections::HashSet::new();
    for (_, _, sp) in sov.enumerate_pixels() {
        if sp[3] == 255 {
            colors.insert([sp[0], sp[1], sp[2]]);
        }
    }
    assert!(!colors.is_empty(), "sov.png 应有不透明像素");
    let baseline = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            show_country: false,
            ..style.clone()
        },
    )
    .expect("渲染无徽记闪卡失败");
    let (mut diff, mut hits) = (0u32, 0u32);
    for y in 42..169u32 {
        for x in 834..967u32 {
            let a = rendered.get_pixel(x, y).0;
            let b = baseline.get_pixel(x, y).0;
            if a != b {
                diff += 1;
            }
            if a[3] == 255 && colors.contains(&[a[0], a[1], a[2]]) {
                hits += 1;
            }
        }
    }
    assert!(
        diff > 2000,
        "闪卡徽记应在徽记盒内产生大量像素差异（实测 {diff}）"
    );
    assert!(
        hits > 500,
        "闪卡徽记盒应大量命中素材不透明色（实测 {hits}）"
    );

    // 底部国家条：素材是**半透明**叠加（解码实测 底部_sov.png 无 α=255 像素、
    // max α=51），无法与素材逐像素直比。取同参数对照卡（中立国无底部条 +
    // show_country=false 关徽记；闪卡其余图层与国家无关），两渲染差异 = 底部
    // 国家条本身，且差异必须全部落在素材足迹 y≥1100 内（素材 α>0 范围
    // y 1106..1401，L588 全幅 @(0,0) 自然尺寸）。
    // 主卡与对照都关徽记：苏联(有底部条) vs 中立(无底部条)，其余图层逐字节同参。
    let with_bar = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            show_country: false,
            ..style.clone()
        },
    )
    .expect("渲染有底部条对照闪卡失败");
    let no_bar = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            nation: "11中立".to_owned(),
            show_country: false,
            ..style.clone()
        },
    )
    .expect("渲染无底部条对照闪卡失败");
    let (mut bar_diff, mut bar_diff_top) = (0u32, 0u32);
    for y in 0..1404u32 {
        for x in 0..1000u32 {
            if with_bar.get_pixel(x, y).0 != no_bar.get_pixel(x, y).0 {
                bar_diff += 1;
                if y < 1100 {
                    bar_diff_top += 1;
                }
            }
        }
    }
    assert!(
        bar_diff > 20000,
        "底部国家条应产生大量像素差异（实测 {bar_diff}）"
    );
    assert_eq!(
        bar_diff_top, 0,
        "底部国家条差异必须全部在足迹 y≥1100 内（上方误差异 {bar_diff_top}）"
    );

    // 稀有度「特殊」：特殊_黑.png @(462,1342)，与素材逐像素核对。
    let rarity = image::open(card_make_dir().join("flashCard/rarity/特殊_黑.png"))
        .expect("读闪卡稀有度失败")
        .to_rgba8();
    let mut rarity_checked = false;
    for (sx, sy, sp) in rarity.enumerate_pixels() {
        if sp[3] == 255 {
            let rp = rendered.get_pixel(462 + sx, 1342 + sy).0;
            assert_eq!(
                [rp[0], rp[1], rp[2], rp[3]],
                [sp[0], sp[1], sp[2], sp[3]],
                "闪卡稀有度应与素材逐像素一致 @x=462（特殊档）"
            );
            rarity_checked = true;
            break;
        }
    }
    assert!(rarity_checked);
}

/// 闪卡黑指令卡：指令兵种（command 布局）+ flashText=black 字色作用域——
/// 卡名/词条/正文黑，费用/行动恒白，无攻防；反制框架同 command 目录。
#[test]
fn t76_flash_black_command_scope() {
    let fonts = ofl_fonts();
    let style = diy_render::CardStyle {
        template: diy_render::Template::Flash,
        nation: "04苏联".to_owned(),
        unit_type: "指令".to_owned(),
        flash_color: "黑色".to_owned(),
        flash_text_black: true,
        cost: Some(3),
        name: "空中支援".to_owned(),
        keywords: vec!["闪击".to_owned()],
        text: "你的一个单位获得+1攻击。".to_owned(),
        show_footer: true,
        footer_text: "指令卡".to_owned(),
        ..Default::default()
    };
    let rendered =
        diy_render::render_card(&card_make_dir(), &fonts, &style).expect("渲染闪卡黑指令失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 卡名：top 居中 y=1010（指令布局），黑色（flashText=black）
    let name_black = ink_count(&rendered, 200, 1005, 800, 1090, [0, 0, 0]);
    assert!(name_black > 300, "指令闪卡名应为黑（实测 {name_black}）");
    let name_white = ink_count(&rendered, 200, 1005, 800, 1090, [255, 255, 255]);
    assert_eq!(name_white, 0, "指令闪卡名不得用白（字色作用域）");

    // 词条 y = 1010 + 原始 nameSize(72) + 0 = 1082 起，黑色
    let kw_black = ink_count(&rendered, 100, 1075, 900, 1145, [0, 0, 0]);
    assert!(kw_black > 100, "指令闪卡词条应为黑（实测 {kw_black}）");

    // 正文首行 = 1010+72+60+5 = 1147（无 common 的 +1），黑色
    let text_black = ink_count(&rendered, 60, 1140, 940, 1230, [0, 0, 0]);
    assert!(text_black > 100, "指令闪卡正文应为黑（实测 {text_black}）");

    // 费用仍恒白（指令型也画；字色不影响数值）
    let cost_white = ink_count(&rendered, 30, 40, 200, 215, [255, 255, 255]);
    assert!(cost_white > 300, "指令闪卡费用应恒白（实测 {cost_white}）");

    // 无攻防数字：与「关种类+无费用+无稀有度」的指令闪卡基线对比
    let plain = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Flash,
            unit_type: "指令".to_owned(),
            flash_color: "黑色".to_owned(),
            show_number: false,
            cost: None,
            rarity: None,
            ..Default::default()
        },
    )
    .expect("渲染指令闪卡基线失败");
    let atk_now = ink_count(&rendered, 210, 970, 360, 1120, [255, 255, 255]);
    let atk_base = ink_count(&plain, 210, 970, 360, 1120, [255, 255, 255]);
    assert_eq!(
        atk_now, atk_base,
        "指令闪卡不得画攻防数字（有卡 {atk_now} / 基线 {atk_base}）"
    );

    // 反制同 command 分支（反制框架可出图 = 分支映射可渲染）
    let counter = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Flash,
            unit_type: "反制".to_owned(),
            flash_color: "黑色".to_owned(),
            ..Default::default()
        },
    )
    .expect("渲染反制闪卡失败");
    assert_eq!((counter.width(), counter.height()), (1000, 1404));
}

// ===== 圆弧豁免带（quad 路径 ±2px）=====

/// 圆角 quad 路径的四个角段（与 composite::apply_rounded_corners 同一条路径，
/// r=29；控制点在角点）。`(p0, ctrl, p1)`。
const ARC_QUADS: [([f32; 2], [f32; 2], [f32; 2]); 4] = [
    // 左上：line_to(0,29) → quad_to(0,0, 29,0)
    ([0.0, 29.0], [0.0, 0.0], [29.0, 0.0]),
    // 右上：quad_to(w,0, w,29)，起点 (971,0)
    ([971.0, 0.0], [1000.0, 0.0], [1000.0, 29.0]),
    // 右下：quad_to(w,h, 971,h)，起点 (1000,1375)
    ([1000.0, 1375.0], [1000.0, 1404.0], [971.0, 1404.0]),
    // 左下：quad_to(0,h, 0,1375)，起点 (29,1404)
    ([29.0, 1404.0], [0.0, 1404.0], [0.0, 1375.0]),
];

/// 像素中心到二次贝塞尔段的最小距离（t 128 均匀采样，误差 <0.2px）。
fn dist_to_quad(px: f32, py: f32, p0: [f32; 2], c: [f32; 2], p1: [f32; 2]) -> f32 {
    let mut best = f32::MAX;
    for i in 0..=128 {
        let t = i as f32 / 128.0;
        let u = 1.0 - t;
        let bx = u * u * p0[0] + 2.0 * t * u * c[0] + t * t * p1[0];
        let by = u * u * p0[1] + 2.0 * t * u * c[1] + t * t * p1[1];
        let dx = px - bx;
        let dy = py - by;
        best = best.min((dx * dx + dy * dy).sqrt());
    }
    best
}

/// 像素是否落在四角圆弧过渡带（quad 路径 ±2px）内。
/// 只查四角 34×34 盒（曲线端点 x/y≤29 + AA 外扩 1px，±2 带再放宽），其余直接否。
fn in_arc_band(x: u32, y: u32) -> bool {
    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
    let corner_box = |v: u32, max: u32| v < 34 || v > max.saturating_sub(34);
    if !(corner_box(x, 999) && corner_box(y, 1403)) {
        return false;
    }
    ARC_QUADS
        .iter()
        .any(|&(p0, c, p1)| dist_to_quad(cx, cy, p0, c, p1) <= 2.0)
}

// ===== 取证对比（手动运行）=====

/// T75 取证：完整单位 / 指令样卡渲染落 shots（入库）。文字层无逐像素基准
/// （T74-可行性.md ④），口径 = 常量单测 + 上面的区域墨水单测 + 目验。
#[test]
#[ignore = "T75 取证：依赖本机素材，手动 --ignored 运行"]
fn probe_t75_sample_cards_to_shots() {
    let fonts = ofl_fonts();
    let shots = shots_dir();
    std::fs::create_dir_all(&shots).expect("建 shots 目录失败");

    let unit = diy_render::render_card(&card_make_dir(), &fonts, &sample_unit_style())
        .expect("渲染完整单位卡失败");
    let unit_path = shots.join("T75_单位_完整.png");
    unit.save(&unit_path).expect("写单位样卡失败");
    println!("单位样卡 → {}", unit_path.display());

    let order = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Order,
            bar_stem: "美国".to_owned(),
            category_stem: "指令".to_owned(),
            cost: Some(3),
            name: "空中支援".to_owned(),
            keywords: vec!["闪击".to_owned()],
            text: "你的一个单位获得+1攻击。".to_owned(),
            ..Default::default()
        },
    )
    .expect("渲染指令卡失败");
    let order_path = shots.join("T75_指令_完整.png");
    order.save(&order_path).expect("写指令样卡失败");
    println!("指令样卡 → {}", order_path.display());

    let plates = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            show_category: false,
            attack: Some(5),
            defense: Some(1),
            ..Default::default()
        },
    )
    .expect("渲染关种类单位卡失败");
    let plates_path = shots.join("T75_单位_关种类_底板.png");
    plates.save(&plates_path).expect("写底板取证失败");
    println!("关种类底板 → {}", plates_path.display());

    // T74 空卡对照（与样张逐像素口径见 probe_default_unit_matches_reference）
    let empty = diy_render::render_default_unit_card(&card_make_dir()).expect("渲染空卡失败");
    let empty_path = shots.join("T75_单位_空卡对照.png");
    empty.save(&empty_path).expect("写空卡对照失败");
    println!("T74 空卡对照 → {}", empty_path.display());
}

#[test]
#[ignore = "T74 取证：依赖本机样张与素材，手动 --ignored 运行"]
fn probe_default_unit_matches_reference() {
    let rendered =
        diy_render::render_default_unit_card(&card_make_dir()).expect("渲染默认单位卡失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 渲染图落 CARGO_TARGET_TMPDIR（不入库）
    let out_png = Path::new(env!("CARGO_TARGET_TMPDIR")).join("T74_render_default_unit.png");
    rendered.save(&out_png).expect("写渲染 PNG 失败");
    println!("渲染图 → {}", out_png.display());

    // 样张：env KARZS_DIY_REF 指定（本机登记见 local/machine.md 的 paths.diy_ref_card）
    let Ok(ref_path) = std::env::var("KARZS_DIY_REF") else {
        eprintln!("跳过：未设 KARZS_DIY_REF（原版导出样张绝对路径，登记见 local/machine.md paths.diy_ref_card）");
        return;
    };
    let reference = image::open(&ref_path)
        .unwrap_or_else(|e| panic!("读样张 {} 失败: {e}", ref_path))
        .to_rgba8();
    assert_eq!(
        (reference.width(), reference.height()),
        (1000, 1404),
        "样张尺寸不是 1000×1404"
    );

    // 逐像素含 alpha 比较 + 16×16 块聚合 + 圆弧豁免带分流
    const BW: u32 = 16;
    let bx_n = rendered.width().div_ceil(BW);
    let by_n = rendered.height().div_ceil(BW);
    let mut block_max = vec![0u32; (bx_n * by_n) as usize];
    let mut max_diff = 0u32;
    let mut diff_pixels = 0u64;
    let mut gt2_pixels = 0u64;
    // 豁免带 / 非豁免区分流统计
    let mut arc_gt2 = 0u64;
    let mut arc_max = 0u32;
    let mut nonarc_gt2 = 0u64;
    let mut nonarc_gt0 = 0u64;
    let mut nonarc_max = 0u32;
    let mut diff_heat: RgbaImage = RgbaImage::new(1000, 1404);
    for y in 0..rendered.height() {
        for x in 0..rendered.width() {
            let m = rendered.get_pixel(x, y);
            let r = reference.get_pixel(x, y);
            let mut d = 0u32;
            for c in 0..4 {
                d = d.max(u32::from(m[c].abs_diff(r[c])));
            }
            let heat = u8::try_from(d * 16).unwrap_or(255);
            diff_heat.put_pixel(x, y, Rgba([heat, heat, heat, 255]));
            let band = in_arc_band(x, y);
            if band {
                if d > 2 {
                    arc_gt2 += 1;
                }
                arc_max = arc_max.max(d);
            } else {
                if d > 2 {
                    nonarc_gt2 += 1;
                }
                if d > 0 {
                    nonarc_gt0 += 1;
                }
                nonarc_max = nonarc_max.max(d);
            }
            if d > 0 {
                diff_pixels += 1;
            }
            if d > 2 {
                gt2_pixels += 1;
            }
            max_diff = max_diff.max(d);
            let bi = (y / BW * bx_n + x / BW) as usize;
            block_max[bi] = block_max[bi].max(d);
        }
    }
    let total = u64::from(rendered.width()) * u64::from(rendered.height());
    let ratio_gt2 = gt2_pixels as f64 / total as f64;

    // 热图与并排图落 shots（取证入库）
    let shots = shots_dir();
    std::fs::create_dir_all(&shots).expect("建 shots 目录失败");
    let heat_path = shots.join("T74_热图.png");
    diff_heat.save(&heat_path).expect("写热图失败");
    let mut side = image::RgbImage::new(3000, 1404);
    for y in 0..1404u32 {
        for x in 0..1000u32 {
            let m = rendered.get_pixel(x, y);
            let r = reference.get_pixel(x, y);
            let mut d = 0u32;
            for c in 0..4 {
                d = d.max(u32::from(m[c].abs_diff(r[c])));
            }
            let dv = u8::try_from(d * 16).unwrap_or(255);
            side.put_pixel(x, y, image::Rgb([m[0], m[1], m[2]]));
            side.put_pixel(x + 1000, y, image::Rgb([r[0], r[1], r[2]]));
            side.put_pixel(x + 2000, y, image::Rgb([dv, dv, dv]));
        }
    }
    let side_path = shots.join("T74_并排_渲染_样张_差异.png");
    side.save(&side_path).expect("写并排图失败");

    // 热块清单：按块行聚合（定位差异分布在哪些水平条带）
    {
        use std::collections::BTreeMap;
        let mut rows: BTreeMap<u32, (u64, u32, u32, u32)> = BTreeMap::new(); // by → (count, xmin, xmax, max)
        for (i, &v) in block_max.iter().enumerate() {
            if v <= 2 {
                continue;
            }
            let bx = (i as u32 % bx_n) * BW;
            let by = (i as u32 / bx_n) * BW;
            let e = rows.entry(by).or_insert((0, u32::MAX, 0, 0));
            e.0 += 1;
            e.1 = e.1.min(bx);
            e.2 = e.2.max(bx + BW - 1);
            e.3 = e.3.max(v);
        }
        println!("---- 差异条带 (y 起始, 块数, x 范围, 块内最大差值) ----");
        for (by, (cnt, x0, x1, mv)) in &rows {
            println!(
                "y={by:>4}..{:<4} 块数={cnt:>3} x={x0}..{x1} max={mv}",
                by + BW - 1
            );
        }
    }
    println!(
        "max_diff={max_diff}  diff_pixels(>0)={diff_pixels}  diff_pixels(>2)={gt2_pixels}  \
         ratio(>2)={:.4}%  total={total}",
        ratio_gt2 * 100.0
    );
    println!(
        "豁免带（quad ±2px）：>2 像素={arc_gt2}  max={arc_max}　|　非豁免区：>0 像素={nonarc_gt0}  \
         >2 像素={nonarc_gt2}  max={nonarc_max}"
    );
    println!("热图 → {}", heat_path.display());
    println!("并排 → {}", side_path.display());

    // 断言（主会话拍板口径 2026-12-17，见 T74-可行性.md「主会话拍板」节）：
    // 非圆弧区逐像素 max≤2 且差异像素 0；圆弧过渡带豁免——>2 像素数 ≤100、max ≤40。
    println!(
        "T74 结论行：拍板口径 {}",
        if nonarc_gt2 == 0 && nonarc_max <= 2 && arc_gt2 <= 100 && arc_max <= 40 {
            "达标"
        } else {
            "不达标"
        }
    );
    assert!(
        nonarc_gt2 == 0 && nonarc_max <= 2,
        "非圆弧区出现差值越限像素：>2 计数 {nonarc_gt2}、max {nonarc_max}（要求 0 / ≤2）"
    );
    assert!(
        arc_gt2 <= 100,
        "圆弧豁免带 >2 像素数 {arc_gt2} > 100（防退化上限）"
    );
    assert!(
        arc_max <= 40,
        "圆弧豁免带最大差值 {arc_max} > 40（防退化上限）"
    );
    assert!(
        ratio_gt2 <= 0.005,
        "差值>2 的像素占比 {:.4}% > 0.5%",
        ratio_gt2 * 100.0
    );
}

/// T76 取证：总部 / 闪卡（金陆军 + 黑指令）样卡渲染落 shots（入库）。
/// 无逐像素基准（文字层口径同 T75），与原版界面截图
/// `Kards-DIY\_shots\page_location.png` / `page_flash.png` 并排目验，
/// 结论写 `T76-总部闪卡渲染.md`。
#[test]
#[ignore = "T76 取证：依赖本机素材，手动 --ignored 运行"]
fn probe_t76_sample_cards_to_shots() {
    let fonts = ofl_fonts();
    let shots = shots_dir();
    std::fs::create_dir_all(&shots).expect("建 shots 目录失败");

    // 总部：波兰底图 + HP 20 + MOSKOW + 卡名/正文/署名
    let location = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            show_footer: true,
            footer_text: "莫斯科要塞".to_owned(),
            ..t76_location_style()
        },
    )
    .expect("渲染总部卡失败");
    let location_path = shots.join("T76_总部_完整.png");
    location.save(&location_path).expect("写总部取证失败");
    println!("总部样卡 → {}", location_path.display());

    // 闪卡金陆军单位卡
    let flash_unit = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Flash,
            nation: "04苏联".to_owned(),
            unit_type: "坦克单位".to_owned(),
            flash_color: "金色".to_owned(),
            cost: Some(4),
            action_cost: Some(2),
            attack: Some(5),
            defense: Some(1),
            name: "T-34 外籍兵团".to_owned(),
            keywords: vec!["闪击".to_owned()],
            text: "你的坦克单位#获得闪击#，攻击时抽 2 张牌。".to_owned(),
            text_custom: true,
            rarity: Some("特殊".to_owned()),
            set_icon: Some("军团".to_owned()),
            ..Default::default()
        },
    )
    .expect("渲染闪卡金陆军失败");
    let flash_unit_path = shots.join("T76_闪卡_金陆军.png");
    flash_unit
        .save(&flash_unit_path)
        .expect("写闪卡金陆军取证失败");
    println!("闪卡金陆军 → {}", flash_unit_path.display());

    // 闪卡黑指令卡
    let flash_cmd = diy_render::render_card(
        &card_make_dir(),
        &fonts,
        &diy_render::CardStyle {
            template: diy_render::Template::Flash,
            nation: "04苏联".to_owned(),
            unit_type: "指令".to_owned(),
            flash_color: "黑色".to_owned(),
            flash_text_black: true,
            cost: Some(3),
            name: "空中支援".to_owned(),
            keywords: vec!["闪击".to_owned()],
            text: "你的一个单位获得+1攻击。".to_owned(),
            ..Default::default()
        },
    )
    .expect("渲染闪卡黑指令失败");
    let flash_cmd_path = shots.join("T76_闪卡_黑指令.png");
    flash_cmd
        .save(&flash_cmd_path)
        .expect("写闪卡黑指令取证失败");
    println!("闪卡黑指令 → {}", flash_cmd_path.display());
}
