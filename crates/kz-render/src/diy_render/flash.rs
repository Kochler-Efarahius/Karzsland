//! DIY 闪卡渲染（T76）：旧库 `frontend/js/pages/diy-render.js`
//! `renderFlash`（L498-599）的 Rust 复刻。
//!
//! 关键口径（与 common 的差异，逐行实读）：
//! - 框架分支**按兵种推导**（diy.js frameAsset L112-124；`flash_branch` 字段
//!   仅存档不参与渲染）：[`nation::flash_branch`]；
//! - 徽记 @(900,105)（非 common 的 895）、只有 symbolHeight 系数、无偏移；
//!   空军用 `_air` 变体；中立走主 `country/中立.png`；
//! - 种类走 `flashCard/type/{兵种}.png`（反制→「反制」，非 common 的
//!   「反制指令」）；布局与 common 同款（L512-527 = L359-375）；
//! - **费用无空闸**（L529 `Math.round(num(s.cost))`：None 按 0 画）；
//!   指令型仍画费用；行动费独立于攻（!order 即画，None 按 0）；
//! - 字色（flashText white/black，L531：`rgb(255,255,255)`/`rgb(0,0,0)`——
//!   纯白黑，任务书猜测的 #afae94/#3b3a40 系**不成立**）只作用卡名/词条/
//!   正文/署名；费用/行动/攻/防恒白（L533）；**金色框架恒黑**（需求方
//!   2026-12-17 拍板偏差：金底白字不可读，不再随 flashText 开关）；
//! - 词条 y：指令型 `1010 + nameSize(**原始字段缺省 72，不经 clamp**) + kw`、
//!   单位型 `1114 + kw`（L576）；
//! - 正文首行**无 common 的 +1**（L579-581），行距恒 70（L583）、latinDy=0；
//! - 底部国家条 `flashCard/bottomCountryIcon/底部_{short}.png` 全幅 @(0,0)
//!   **素材自然尺寸（1000×1402）**，不拉伸（L588 3 参 drawImage）；中立不画；
//! - 稀有度 `flashCard/rarity/{r}_黑.png` @(x,1342)，x：精英450/特殊462/
//!   限定450/普通（含未知）437（L590）；
//! - 署名颜色随闪卡字色（L598 `drawFooter(ctx, s, color)`）。

use std::path::Path;

use image::ImageError;

use super::card::{clamp_f, load_png, pct_scale};
use super::composite::Canvas;
use super::consts::{
    self, KW_UNIT_Y, NAME_ORDER_Y, NAME_SIZE_DEFAULT, NAME_SIZE_MAX, NAME_SIZE_MIN, NAME_UNIT_POS,
    TEXT_SIZE_DEFAULT, TEXT_SIZE_MAX, TEXT_SIZE_MIN,
};
use super::fonts::{Baseline, DiyFonts};
use super::nation;
use super::text;
use super::{CANVAS_H, CANVAS_W};

/// 闪卡分支主体（插画已由 [`super::card::render_card`] 画；圆角收尾同层）。
pub(super) fn render(
    canvas: &mut Canvas,
    card_make_dir: &Path,
    fonts: &DiyFonts,
    style: &super::card::CardStyle,
) -> Result<(), ImageError> {
    let nat = nation::nation(&style.nation);
    let branch = nation::flash_branch(&style.unit_type);
    let order = branch.command;

    // L501 框架：flashCard/frame/{dir}/{色}框架-{suffix}.png（1000×1402 →
    // 画布 1404，5 参 drawImage 的 2px 拉伸照抄）；结构性素材，缺失上抛。
    let frame = load_png(
        card_make_dir,
        &nation::flash_frame_path(&branch, &style.flash_color),
    )?;
    canvas.paste_scaled(&frame, 0.0, 0.0, CANVAS_W as f32, CANVAS_H as f32);

    // L503-508 国家徽记 @(900,105)：仅 pctScale(symbolHeight)，无 countryScale、
    // 无偏移；空军型 `_air` 变体；中立走主 country/中立.png；缺失静默跳过。
    if style.show_country {
        let rel = if nat.neutral {
            "country/中立.png".to_owned()
        } else if branch.air {
            format!("flashCard/country/{}_air.png", nat.short)
        } else {
            format!("flashCard/country/{}.png", nat.short)
        };
        if let Ok(fc) = load_png(card_make_dir, &rel) {
            let sym = pct_scale(style.symbol_height);
            let w = fc.width() as f32 * sym;
            let h = fc.height() as f32 * sym;
            canvas.paste_scaled(
                &fc,
                consts::FLASH_EMBLEM_CENTER.0 as f32 - w / 2.0,
                consts::FLASH_EMBLEM_CENTER.1 as f32 - h / 2.0,
                w,
                h,
            );
        }
    }

    // L510-527 种类：flashCard/type/{兵种}.png；布局与 common 同款
    // （单位整张 @(163,937)+自定义图 / 关闭→三块底板；指令中格 @(455,909)）。
    let category = load_png(
        card_make_dir,
        &format!("flashCard/type/{}.png", branch.type_stem),
    )?;
    super::card::draw_category_base(canvas, &category, style, !order);

    // L529-546 卡号底图 + 费用：**无空费用闸**（None 按 0 画，旧版
    // `Math.round(num(s.cost))` 语义）；数字恒白（L533，非 common 的 #b9b8a0）。
    let cost = style.cost.unwrap_or(0);
    super::card::draw_number_base(canvas, card_make_dir, cost, style.show_number)?;
    super::card::draw_cost_digits(
        canvas,
        fonts.digits(),
        cost,
        style.cost_offset,
        consts::FLASH_TEXT_WHITE,
    );

    // L548-559 行动 / 攻 / 防：仅单位型；行动费独立画（None 按 0，L550），
    // 攻/防仍以 attack 非空为闸（L551）；全部恒白。
    if !order {
        super::card::draw_action_number(
            canvas,
            fonts.digits(),
            cost,
            style.action_cost.unwrap_or(0),
            style.action_offset,
            consts::FLASH_TEXT_WHITE,
        );
        if style.attack.is_some() {
            super::card::draw_atk_def(
                canvas,
                fonts.digits(),
                style.attack.unwrap_or(0),
                style.defense.unwrap_or(0),
                style.stat_offset,
                consts::FLASH_TEXT_WHITE,
            );
        }
    }

    // L531 字色：白/黑只作用卡名/词条/正文/署名（数值恒白，L532-533 注释原文）。
    // 需求方 2026-12-17 拍板偏差：**金色框架恒黑**（金底白字不可读；旧版靠
    // flashText 手动开关，忘记切就白字压金底）——数值四项（费用/行动/攻/防）
    // 仍恒白不随动。
    let ink = if style.flash_color == "金色" || style.flash_text_black {
        consts::FLASH_TEXT_BLACK
    } else {
        consts::FLASH_TEXT_WHITE
    };

    // L561-574 卡名：单位 middle @(521,105) / 指令 top 居中 y=1010；
    // D-DAY 分流与 common 同款（L564）。
    let name_size = clamp_f(
        style.name_size.unwrap_or(NAME_SIZE_DEFAULT),
        NAME_SIZE_MIN,
        NAME_SIZE_MAX,
    );
    if !style.name.is_empty() {
        let dday = style.name_dday && !text::has_cjk(&style.name);
        let latin = fonts.name_latin(dday);
        let cjk = fonts.cjk_bold();
        let w = text::mixed_width(&style.name, name_size, latin, cjk);
        if !order {
            text::draw_mixed(
                canvas,
                &style.name,
                NAME_UNIT_POS.0 as f32 - w / 2.0,
                NAME_UNIT_POS.1 as f32,
                name_size,
                Baseline::Middle,
                style.name_latin_offset,
                latin,
                cjk,
                ink,
            );
        } else {
            text::draw_mixed(
                canvas,
                &style.name,
                (CANVAS_W as f32 - w) / 2.0,
                NAME_ORDER_Y as f32,
                name_size,
                Baseline::Top,
                style.name_latin_offset,
                latin,
                cjk,
                ink,
            );
        }
    }

    // L576 词条：指令型基用**原始字段**（num(s.nameSize, 72)，不经 clamp）、
    // 单位型 1114+kw。色 = canvas fillStyle 状态机照抄：卡名空 → L533 的白，
    // 否则随字色（L565）；金色框架恒黑（需求方拍板，同上）。
    let raw_name_size = style.name_size.unwrap_or(NAME_SIZE_DEFAULT);
    let has_kw = !style.keywords.is_empty();
    if has_kw {
        let kw_y = if order {
            NAME_ORDER_Y as f32 + raw_name_size + style.keyword_height
        } else {
            KW_UNIT_Y as f32 + style.keyword_height
        };
        let kw_color = if style.name.is_empty() && style.flash_color != "金色" {
            consts::FLASH_TEXT_WHITE
        } else {
            ink
        };
        text::draw_keywords_line(canvas, &style.keywords, kw_y, fonts, kw_color);
    }

    // L577-586 正文：首行**无 +1**；指令型 1010+原始 nameSize+(kw?60:0)+5、
    // 单位型 1177/1117；行距恒 70；latinDy=0。
    if !style.text.is_empty() {
        let text_size = clamp_f(
            style.text_size.unwrap_or(TEXT_SIZE_DEFAULT),
            TEXT_SIZE_MIN,
            TEXT_SIZE_MAX,
        );
        let first = if order {
            NAME_ORDER_Y as f32 + raw_name_size + if has_kw { 60.0 } else { 0.0 } + 5.0
        } else if has_kw {
            super::consts::TEXT_UNIT_WITH_KW_Y as f32
        } else {
            super::consts::TEXT_UNIT_NO_KW_Y as f32
        } + style.text_offset
            + style.overall_height;
        text::draw_text_block_leading(
            canvas,
            &style.text,
            first,
            text_size,
            style.text_custom,
            0.0,
            fonts,
            ink,
            consts::FLASH_TEXT_LINE_H,
        );
    }

    // L588 底部国家条：全幅 @(0,0) 素材自然尺寸（3 参 drawImage，不拉伸）；
    // 中立不画（diy.js L230 映射层不给素材，此处按国家映射同样跳过加载）；
    // 素材缺失静默跳过。
    if !nat.neutral {
        if let Ok(bottom) = load_png(
            card_make_dir,
            &format!("flashCard/bottomCountryIcon/底部_{}.png", nat.short),
        ) {
            canvas.paste(&bottom, 0, 0);
        }
    }

    // L589-592 稀有度：{r}_黑.png @(x,1342)，x 按稀有度查表（可选装饰，缺失跳过）。
    if let Some(rarity) = &style.rarity {
        if let Ok(rimg) = load_png(card_make_dir, &format!("flashCard/rarity/{rarity}_黑.png")) {
            let x = flash_rarity_x(rarity);
            canvas.paste(&rimg, x, consts::FLASH_RARITY_Y);
        }
    }

    // L593-597 角标：同 common @(950,1360)。
    super::card::draw_set_icon(canvas, card_make_dir, style);

    // L598 署名：颜色随闪卡字色（非 common/总部的 #4e4e4e）。
    super::card::draw_footer(canvas, fonts, style, ink);
    Ok(())
}

/// L590 稀有度 x 查表：精英 450 / 特殊 462 / 限定 450 / 其余（含普通）437。
pub fn flash_rarity_x(rarity: &str) -> i64 {
    match rarity {
        "精英" => consts::FLASH_RARITY_X_ELITE,
        "特殊" => consts::FLASH_RARITY_X_SPECIAL,
        "限定" => consts::FLASH_RARITY_X_LIMITED,
        _ => consts::FLASH_RARITY_X_DEFAULT,
    }
}
