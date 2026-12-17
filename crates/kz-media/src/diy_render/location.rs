//! DIY 总部卡渲染（T76）：旧库 `frontend/js/pages/diy-render.js`
//! `renderLocation`（L451-496）的 Rust 复刻。
//!
//! 层序（L452-495，**英文名最先画、在遮罩之下**是旧版关键顺序）：
//! 插画（[`card::draw_art`] 于分派层）→ 英文名（L455-462）→ 遮罩（L463-467，
//! showCountry 闸）→ 白徽记（L468-472，**不受 showCountry 限制**、偏移用
//! **categoryOffset**）→ 基地边框（L473，素材 1000×1402 → 画布 1404，
//! 2px 拉伸照抄 5 参 drawImage）→ HP（L475-480，180px 逐字符测宽居中）→
//! 卡名（L482-486，y=1056，无 D-DAY 分流）→ 正文（L487-494，行距恒 70、
//! 无 +1）→ 署名（L495，恒 #4e4e4e）。
//!
//! 无卡号/费用/行动费/攻防/词条/稀有度/角标（旧版此分支不画）。

use std::path::Path;

use ab_glyph::FontArc;
use image::ImageError;

use super::card::{clamp_f, load_png, pct_scale};
use super::composite::Canvas;
use super::consts::{
    self, CATEGORY_SCALE_MAX, CATEGORY_SCALE_MIN, COUNTRY_SCALE_DEFAULT, NAME_SIZE_MAX,
    NAME_SIZE_MIN, NUM_RGB, TEXT_INK_RGB, TEXT_SIZE_DEFAULT, TEXT_SIZE_MAX, TEXT_SIZE_MIN,
};
use super::fonts::{Baseline, DiyFonts};
use super::nation;
use super::text;
use super::CANVAS_W;

/// 总部分支主体（插画已由 [`super::card::render_card`] 画；圆角收尾同层）。
pub(super) fn render(
    canvas: &mut Canvas,
    card_make_dir: &Path,
    fonts: &DiyFonts,
    style: &super::card::CardStyle,
) -> Result<(), ImageError> {
    // L453 nameSize = clamp(num(s.nameSize, 62), 20, 200)——缺省 62 与 common 的 72 不同。
    let name_size = clamp_f(
        style.name_size.unwrap_or(consts::LOC_NAME_SIZE_DEFAULT),
        NAME_SIZE_MIN,
        NAME_SIZE_MAX,
    );
    let nat = nation::nation(&style.nation);

    // L455-462 英文名：字号 nameSize+120 clamp 40..300、y=58、#dbd5c8、
    // 按国家映射字体（五国 woff2 不可解码 → 思源粗体，偏差 D9）、top、latinDy=0。
    if !style.english_name.is_empty() {
        let size = clamp_f(
            name_size + consts::LOC_ENG_NAME_SIZE_ADD,
            consts::LOC_ENG_NAME_SIZE_MIN,
            consts::LOC_ENG_NAME_SIZE_MAX,
        );
        let latin = fonts.location_eng_font(nat.eng_font);
        let w = text::mixed_width(&style.english_name, size, latin, fonts.cjk_bold());
        let x = (CANVAS_W as f32 - w) / 2.0;
        text::draw_mixed(
            canvas,
            &style.english_name,
            x,
            consts::LOC_ENG_NAME_Y as f32,
            size,
            Baseline::Top,
            0.0,
            latin,
            fonts.cjk_bold(),
            consts::LOC_ENG_NAME_RGB,
        );
    }

    // L463-467 遮罩：countryScale clamp 0.2..3（缺省 1），
    // @(500 - w/2 + countryOffsetX, 100 + countryOffsetY)；showCountry 闸；
    // 素材缺失（中立无遮罩）静默跳过（loadImg null 同语义）。
    let scale = clamp_f(
        style.country_scale.unwrap_or(COUNTRY_SCALE_DEFAULT),
        CATEGORY_SCALE_MIN,
        CATEGORY_SCALE_MAX,
    );
    if style.show_country {
        if let Ok(shield) = load_png(
            card_make_dir,
            &format!("location/shields/{}_遮罩.png", nat.asset_name),
        ) {
            let w = shield.width() as f32 * scale;
            let h = shield.height() as f32 * scale;
            canvas.paste_scaled(
                &shield,
                consts::LOC_SHIELD_CENTER_X as f32 - w / 2.0 + style.country_offset.0,
                consts::LOC_SHIELD_Y as f32 + style.country_offset.1,
                w,
                h,
            );
        }
    }

    // L468-472 白徽记：**无 showCountry 闸**（旧版事实）；
    // 缩放 = pctScale(symbolHeight) × countryScale；位置
    // @(500 - w/2 + **categoryOffsetX**, 202 + **categoryOffsetY**)——偏移用
    // categoryOffset 是旧版特殊行为，照抄。
    if let Ok(emblem) = load_png(
        card_make_dir,
        &format!("location/{}_白.png", nat.asset_name),
    ) {
        let sym = pct_scale(style.symbol_height) * scale;
        let w = emblem.width() as f32 * sym;
        let h = emblem.height() as f32 * sym;
        canvas.paste_scaled(
            &emblem,
            consts::LOC_EMBLEM_CENTER_X as f32 - w / 2.0 + style.category_offset.0,
            consts::LOC_EMBLEM_Y as f32 + style.category_offset.1,
            w,
            h,
        );
    }

    // L473 边框：frame/基地边框.png（1000×1402 → 画布 1404，5 参 drawImage
    // 的 2px 拉伸照抄）；结构性素材，缺失上抛。
    let frame = load_png(card_make_dir, "frame/基地边框.png")?;
    canvas.paste_scaled(
        &frame,
        0.0,
        0.0,
        super::CANVAS_W as f32,
        super::CANVAS_H as f32,
    );

    // L475-480 HP：Math.round(num(s.hqDefense, 20))，180px Roboto-Black
    // #b9b8a0，逐字符测宽居中 y=777；无字体整块跳过（draw_string 同语义）。
    let hp = style.hq_defense.unwrap_or(consts::LOC_HP_DEFAULT);
    draw_hp(canvas, fonts.digits(), hp);

    // L482-486 卡名：恒 #4e4e4e、FRANK_DEMI 链（**不走 D-DAY**，L484 固定实参）、
    // top 居中 y=1056、latinDy=nameLatinOffset。
    if !style.name.is_empty() {
        let latin = fonts.name_latin(false);
        let cjk = fonts.cjk_bold();
        let w = text::mixed_width(&style.name, name_size, latin, cjk);
        text::draw_mixed(
            canvas,
            &style.name,
            (CANVAS_W as f32 - w) / 2.0,
            consts::LOC_NAME_Y as f32,
            name_size,
            Baseline::Top,
            style.name_latin_offset,
            latin,
            cjk,
            TEXT_INK_RGB,
        );
    }

    // L487-494 正文：行距恒 70、无 +1、latinDy=0、y=1056+nameSize+5+偏移。
    if !style.text.is_empty() {
        let text_size = clamp_f(
            style.text_size.unwrap_or(TEXT_SIZE_DEFAULT),
            TEXT_SIZE_MIN,
            TEXT_SIZE_MAX,
        );
        let first = consts::LOC_NAME_Y as f32
            + name_size
            + consts::LOC_TEXT_GAP
            + style.text_offset
            + style.overall_height;
        text::draw_text_block_leading(
            canvas,
            &style.text,
            first,
            text_size,
            style.text_custom,
            0.0,
            fonts,
            TEXT_INK_RGB,
            consts::LOC_TEXT_LINE_H,
        );
    }

    // L495 署名：恒 #4e4e4e（与闪卡随字色不同）。
    super::card::draw_footer(canvas, fonts, style, TEXT_INK_RGB);
    Ok(())
}

/// L475-480 HP 绘制：`500 - Σ(逐字符 measureText) / 2` 起笔逐字符画
/// （无 kerning）。字体缺失整块跳过。
fn draw_hp(canvas: &mut Canvas, digits: Option<&FontArc>, hp: u32) {
    let s = hp.to_string();
    let total = text::single_font_width(&s, consts::LOC_HP_SIZE, digits);
    if total <= 0.0 {
        return;
    }
    let mut x = consts::LOC_HP_CENTER_X as f32 - total / 2.0;
    for ch in s.chars() {
        x = text::draw_string(
            canvas,
            digits,
            consts::LOC_HP_SIZE,
            &ch.to_string(),
            x,
            consts::LOC_HP_Y as f32,
            Baseline::DigitTop,
            NUM_RGB,
        );
    }
}
