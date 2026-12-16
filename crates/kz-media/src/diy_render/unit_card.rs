//! 默认空状态单位卡（美国 + 单位模板 + 步兵）的合成：T74 可行性验证入口。
//!
//! 图层 = 样张 `exported_card.png` 的默认状态：无插画、无卡名、无费用、无正文；
//! 只有卡框 + 国标条（含底色条）+ 卡号底图 + 兵种合图 + 稀有度水印 + 圆角裁剪。
//! 图层顺序按 §6.1 自底向上；坐标出处见 [`super::consts`]。
//! 合成在 8-bit 预乘域完成（canvas 同构，见 [`composite::Canvas`]），导出前还原
//! 直通 alpha。

use std::path::Path;

use image::{ImageError, RgbaImage};

use super::composite::Canvas;
use super::consts::{
    CARD_NUM_X, CARD_NUM_Y, CATEGORY_X, CATEGORY_Y, CORNER_RADIUS, COUNTRY_BAR_RECT,
    COUNTRY_BAR_RGB, COUNTRY_X, COUNTRY_Y, RARITY_CENTER_X, RARITY_Y,
};

/// 渲染默认空状态单位卡。
///
/// `card_make_dir` = `data/diy-assets/CardMake/` 目录（含 frame / country /
/// cardNumber / category / rarity 子目录）。输入路径由调用方注入，本层不触碰
/// 固定盘符。任何素材缺失/解码失败都原样上抛，不静默兜底——可行性验证要的是
/// 失败时看得见。
pub fn render_default_unit_card(card_make_dir: &Path) -> Result<RgbaImage, ImageError> {
    let mut canvas = Canvas::new(super::consts::CANVAS_W, super::consts::CANVAS_H);

    // §6.1 #2 卡框：全幅 1000×1404。
    let frame = load_png(card_make_dir, "frame/单位边框.png")?;
    canvas.paste(&frame, 0, 0);

    // §6.1 #3 国标底色条 + 国标条（样张 = country/美国陆军.png @(192,25)）。
    canvas.fill_rect(COUNTRY_BAR_RECT, COUNTRY_BAR_RGB);
    let country = load_png(card_make_dir, "country/美国陆军.png")?;
    canvas.paste(&country, COUNTRY_X, COUNTRY_Y);

    // 卡号底图（样张实测 @(131,56)，§6.1 #5 原表坐标与样张不符，见验收文档修正表）。
    let card_num = load_png(card_make_dir, "cardNumber/K_0_9.png")?;
    canvas.paste(&card_num, CARD_NUM_X, CARD_NUM_Y);

    // §6.1 #5/#6 兵种合图：category/步兵.png 整张 660×179 @(163,937)（含底板与槽位）。
    let category = load_png(card_make_dir, "category/步兵.png")?;
    canvas.paste(&category, CATEGORY_X, CATEGORY_Y);

    // §6.1 #12 稀有度水印 @(500−w/2, 1348)。样张底部橙色翼徽 = 精英.png
    // （100×42）——APK JS 里单位卡页默认稀有度 `Ne=b("精英")`（index-CTw2cKeY.js
    // 实证），非任务初判的普通.png（126×39，灰翼）；实测见 T74-可行性.md 修正表。
    let rarity = load_png(card_make_dir, "rarity/精英.png")?;
    let rarity_x = RARITY_CENTER_X - rarity.width() as i64 / 2;
    canvas.paste(&rarity, rarity_x, RARITY_Y);

    // 圆角裁剪：半径 29（§6.1 末行），圆弧外 alpha=0。
    canvas.apply_rounded_corners(CORNER_RADIUS);
    Ok(canvas.to_rgba8())
}

/// 解码 PNG 为 RGBA（素材全是 PNG，按内容嗅探只是保险）。
fn load_png(dir: &Path, rel: &str) -> Result<RgbaImage, ImageError> {
    let img = image::ImageReader::open(dir.join(rel))?
        .with_guessed_format()?
        .decode()?;
    Ok(img.to_rgba8())
}
