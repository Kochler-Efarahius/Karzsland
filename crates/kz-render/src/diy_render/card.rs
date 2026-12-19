//! DIY 卡面渲染入口与单位 / 指令分支（T75/T76）：旧库
//! `frontend/js/pages/diy-render.js` `renderCard`（L305-324）四模板分派 +
//! `renderCommon`（L326-449）的 Rust 复刻。总部（location）与闪卡（flash）
//! 在 [`location`] / [`flash`] 模块（T76）；国家名映射在 [`nation`]（T76 收口
//! T75 偏差 D8）。
//!
//! common 分支矩阵（任务书对照）：
//!
//! | 项 | 单位 t=1 | 指令 t=0 |
//! |---|---|---|
//! | 边框 | frame/单位边框.png | frame/指令边框.png |
//! | 国标条 | (192,25) | (844,49)（L335）；无条时右上徽记 @(895,105) |
//! | 国标底色条 | barShow 开才画（画在横幅**之后**，L342-345） | 不画 |
//! | 卡号底图 | K_0_9 @(131,56) / K_10 @(144,68)（L352-353） | 同左 |
//! | 种类底板 | 合图整张 660×179 @(163,937)；关闭→三块几何底板 | 中格 90×90 @(455,909)；反制传「反制指令」 |
//! | 行动费/攻/防 | 画（L392-403 坐标） | 全不画 |
//! | 卡名 | middle @(521,105) 深/浅色 | top 居中 y=1010，恒 #4e4e4e |
//! | 词条/正文 y | 1114+kw_height 起 | 1010+name_size+kw_height 起 |
//!
//! 合成走 [`Canvas`] 的 8-bit 预乘链（管线铁律）；文字与底板经 `blend_solid`
//! 进同一链；缩放图层（插画/角标/自定义种类图）经 `paste_scaled`。

use std::path::Path;

use ab_glyph::FontArc;
use image::{ImageError, RgbaImage};

use super::composite::Canvas;
use super::consts::{
    self, ACT_BIG_POS, ACT_BIG_SIZE, ACT_SMALL_POS, ACT_SMALL_SIZE, ART_CENTER, ART_SCALE_MAX,
    ART_SCALE_MIN, ATK_BIG_POS, ATK_BIG_SIZE, ATK_SMALL_POS, ATK_SMALL_SIZE,
    CATEGORY_SCALE_DEFAULT, CATEGORY_SCALE_MAX, CATEGORY_SCALE_MIN, CORNER_CENTER, COST_BIG_SIZE,
    COST_BIG_TENS_POS, COST_BIG_UNITS_POS, COST_SMALL_POS, COST_SMALL_SIZE, COUNTRY_BAR_RECT,
    COUNTRY_BAR_RGB, COUNTRY_X, COUNTRY_Y, DEF_BIG_POS, DEF_BIG_SIZE, DEF_SMALL_POS,
    DEF_SMALL_SIZE, EMBLEM_CENTER, FOOTER_POS, FOOTER_SIZE_DEFAULT, FOOTER_SIZE_MAX,
    FOOTER_SIZE_MIN, KW_ORDER_BASE_Y, KW_UNIT_Y, K_BIG_POS, K_SMALL_POS, NAME_DARK_RGB,
    NAME_LATIN_OFFSET_DEFAULT, NAME_LIGHT_RGB, NAME_ORDER_Y, NAME_SIZE_DEFAULT, NAME_SIZE_MAX,
    NAME_SIZE_MIN, NAME_UNIT_POS, NUM_RGB, ORDER_BAR_POS, ORDER_CATEGORY_POS, RARITY_CENTER_X,
    RARITY_Y, SET_ICON_FALLBACK, SET_ICON_SCALE_DEFAULT, SET_ICON_SCALE_MAX, SET_ICON_SCALE_MIN,
    SYMBOL_SCALE_MAX, SYMBOL_SCALE_MIN, TEXT_FIRST_EXTRA, TEXT_INK_RGB, TEXT_LATIN_OFFSET_DEFAULT,
    TEXT_ORDER_BASE_Y, TEXT_SIZE_DEFAULT, TEXT_SIZE_MAX, TEXT_SIZE_MIN, TEXT_UNIT_NO_KW_Y,
    TEXT_UNIT_WITH_KW_Y, TYPE_CUSTOM_BOX, TYPE_CUSTOM_CENTER,
};
use super::flash;
use super::fonts::{Baseline, DiyFonts};
use super::location;
use super::plates;
use super::text;
use super::{CANVAS_H, CANVAS_W};

// ===== 输入模型 =====

/// 卡面模板（T76 起全量：单位 / 指令 / 总部 / 闪卡）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Template {
    /// 单位（t=1）。
    #[default]
    Unit,
    /// 指令（t=0）。
    Order,
    /// 总部（location，T76；renderLocation L451-496）。
    Location,
    /// 闪卡（flash，T76；renderFlash L498-599；指令型复用 order 布局）。
    Flash,
}

/// 插画层输入（drawArt 非占位分支，L256-269）。
#[derive(Clone, Debug)]
pub struct ArtLayer {
    pub image: RgbaImage,
    /// 插画缩放（`artScale`，clamp 0.2..3，缺省 1）。
    pub scale: f32,
    /// 插画高度（`artHeight`，clamp 0.2..3，缺省 1；与缩放相乘）。
    pub height: f32,
    /// 平移（`offsetX/offsetY`）。
    pub offset: (f32, f32),
}

/// 卡面样式输入（字段名对齐旧版 state；缺省值见 [`CardStyle::default`]）。
#[derive(Clone, Debug)]
pub struct CardStyle {
    /// 单位 / 指令 / 总部 / 闪卡。
    pub template: Template,
    /// 国家代码（diy.js NATIONS.code，如 "01德国"…"11中立"；未命中退德国）。
    /// 总部遮罩/白徽记素材名、闪卡短名、总部英文名字体都由 [`super::nation`]
    /// 本层映射（T76 收口 D8）。
    pub nation: String,
    /// 国标条素材名（不含目录/扩展名）：单位默认「美国陆军」，指令用「美国」；
    /// 中立 / 澳新等映射由调用方定（kz-core/app 职责）。
    pub bar_stem: String,
    /// 右上徽记素材名（如「美国」；country/{stem}.png）。
    pub emblem_stem: String,
    /// 种类素材名（单位=合图「步兵」，指令=「指令」/「反制指令」）。
    pub category_stem: String,
    /// 稀有度（如「精英」；None 不画水印）。
    pub rarity: Option<String>,
    /// 套装角标名（None 不画；未知套装退「基础」）。
    pub set_icon: Option<String>,
    /// 费用（None=空费用：数字不画，底图照画）。
    pub cost: Option<u32>,
    /// 行动费（None 按 0 画，仅单位且有攻时）。
    pub action_cost: Option<u32>,
    /// 攻（None → 整块行动/攻/防不画）。
    pub attack: Option<u32>,
    /// 防（None 按 0 画，旧版 `num(s.defense)` 语义）。
    pub defense: Option<u32>,
    /// 卡名（空串不画）。
    pub name: String,
    /// 卡名字号（None=72）。
    pub name_size: Option<f32>,
    /// 卡名浅色（nameColor==="light"）。
    pub name_light: bool,
    /// 纯非中文名用 D-DAY（nameDday）。
    pub name_dday: bool,
    /// 卡名拉丁基线偏移（缺省 0）。
    pub name_latin_offset: f32,
    /// 词条（join(", ") 后一行）。
    pub keywords: Vec<String>,
    /// 词条高度偏移（keywordHeight）。
    pub keyword_height: f32,
    /// 正文（空串不画）。
    pub text: String,
    /// 正文字号（None=62）。
    pub text_size: Option<f32>,
    /// 正文偏移（textOffset）。
    pub text_offset: f32,
    /// 整体高度（overallHeight）。
    pub overall_height: f32,
    /// 正文拉丁偏移（None=4）。
    pub text_latin_offset: Option<f32>,
    /// 符号高度系数（百分数：1+v/100；影响徽记缩放与正文拉丁偏移）。
    pub symbol_height: f32,
    /// 正文 `#` 标记开关（textCustom）。
    pub text_custom: bool,
    /// 显示国标条（false → 右上徽记）。
    pub show_country: bool,
    /// 显示卡号底图。
    pub show_number: bool,
    /// 显示种类（false → 单位卡补三块底板）。
    pub show_category: bool,
    /// 显示署名。
    pub show_footer: bool,
    /// 署名文字。
    pub footer_text: String,
    /// 署名字号（None=16，clamp 8..40）。
    pub footer_size: Option<f32>,
    /// 署名偏移。
    pub footer_offset: (f32, f32),
    /// 国标底色条开关（仅单位生效）。
    pub bar_show: bool,
    /// 国标底色条 RGB。
    pub bar_rgb: [u8; 3],
    /// 费用 y 偏移（costOffset）。
    pub cost_offset: f32,
    /// 行动费 y 偏移（actionOffset）。
    pub action_offset: f32,
    /// 攻/防 y 偏移（statOffset）。
    pub stat_offset: f32,
    /// 种类缩放（自定义种类图盒宽系数；None=1）。
    pub category_scale: Option<f32>,
    /// 种类偏移（自定义种类图）。
    pub category_offset: (f32, f32),
    /// 角标缩放（None=1.25）。
    pub set_icon_scale: Option<f32>,
    /// 角标偏移。
    pub set_icon_offset: (f32, f32),
    /// 徽记偏移（countryOffsetX/Y）。
    pub country_offset: (f32, f32),
    /// 插画层。
    pub art: Option<ArtLayer>,
    /// 自定义种类图（typeImage/typeCustom：盖在种类底板中心）。
    pub type_image: Option<RgbaImage>,
    /// 兵种（diy.js TYPES 全集；闪卡框架分支/种类素材由它推导——旧版
    /// flash_branch 字段仅存档不参与渲染，frameAsset L112-124）。
    pub unit_type: String,
    /// 闪卡框架色（金色/红色/绿色/蓝色/黑色/青色；缺省金色）。
    pub flash_color: String,
    /// 闪卡字色黑（flashText==="black"）：只作用卡名/词条/正文/署名；
    /// 费用/行动/攻/防恒白（diy-render.js L531-533）。
    pub flash_text_black: bool,
    /// 总部英文名（空串不画；L455）。
    pub english_name: String,
    /// 总部 HP（None=20，L475 `num(s.hqDefense, 20)`）。
    pub hq_defense: Option<u32>,
    /// 国家缩放（countryScale：总部遮罩/白徽记系数，clamp 0.2..3；None=1）。
    pub country_scale: Option<f32>,
}

impl Default for CardStyle {
    /// 旧版默认空状态（T74 样张口径：美国 + 单位 + 步兵 + 精英水印）。
    fn default() -> Self {
        Self {
            template: Template::Unit,
            nation: "04苏联".to_owned(),
            bar_stem: "美国陆军".to_owned(),
            emblem_stem: "美国".to_owned(),
            category_stem: "步兵".to_owned(),
            rarity: Some("精英".to_owned()),
            set_icon: None,
            cost: None,
            action_cost: None,
            attack: None,
            defense: None,
            name: String::new(),
            name_size: None,
            name_light: false,
            name_dday: false,
            name_latin_offset: NAME_LATIN_OFFSET_DEFAULT,
            keywords: Vec::new(),
            keyword_height: 0.0,
            text: String::new(),
            text_size: None,
            text_offset: 0.0,
            overall_height: 0.0,
            text_latin_offset: None,
            symbol_height: 0.0,
            text_custom: false,
            show_country: true,
            show_number: true,
            show_category: true,
            show_footer: false,
            footer_text: String::new(),
            footer_size: None,
            footer_offset: (0.0, 0.0),
            bar_show: false,
            bar_rgb: COUNTRY_BAR_RGB,
            cost_offset: 0.0,
            action_offset: 0.0,
            stat_offset: 0.0,
            category_scale: None,
            category_offset: (0.0, 0.0),
            set_icon_scale: None,
            set_icon_offset: (0.0, 0.0),
            country_offset: (0.0, 0.0),
            art: None,
            type_image: None,
            unit_type: "步兵单位".to_owned(),
            flash_color: "金色".to_owned(),
            flash_text_black: false,
            english_name: String::new(),
            hq_defense: None,
            country_scale: None,
        }
    }
}

// ===== 工具 =====

pub(crate) fn clamp_f(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

/// 符号高度系数（L78 pctScale：`clamp(1 + v/100, 0.05, 3)`）。
pub(crate) fn pct_scale(v: f32) -> f32 {
    clamp_f(1.0 + v / 100.0, SYMBOL_SCALE_MIN, SYMBOL_SCALE_MAX)
}

/// 解码 PNG 为 RGBA（素材全是 PNG）。
pub(crate) fn load_png(dir: &Path, rel: &str) -> Result<RgbaImage, ImageError> {
    let img = image::ImageReader::open(dir.join(rel))?
        .with_guessed_format()?
        .decode()?;
    Ok(img.to_rgba8())
}

// ===== 渲染 =====

/// 渲染一张 DIY 卡面（T76 起四模板全量）。
///
/// `card_make_dir` = `data/diy-assets/CardMake/`（含 frame / country /
/// cardNumber / category / rarity / playerCustomization / location /
/// flashCard 子目录）。结构性素材（边框/种类/卡号底图/国标条）缺失或解码
/// 失败原样上抛；可选装饰（稀有度 / 角标 / 徽记 / 总部遮罩与白徽记 /
/// 闪卡底部国家条与稀有度）缺失时静默跳过（编辑器预览不因装饰素材缺失崩，
/// 与旧版 `loadImg` null → 跳过同语义，见验收文档）。
pub fn render_card(
    card_make_dir: &Path,
    fonts: &DiyFonts,
    style: &CardStyle,
) -> Result<RgbaImage, ImageError> {
    let mut canvas = Canvas::new(CANVAS_W, CANVAS_H);
    draw_art(&mut canvas, style);
    match style.template {
        Template::Location => location::render(&mut canvas, card_make_dir, fonts, style)?,
        Template::Flash => flash::render(&mut canvas, card_make_dir, fonts, style)?,
        Template::Unit | Template::Order => {
            render_common(&mut canvas, card_make_dir, fonts, style)?
        }
    }
    // 圆角裁剪 + 直通 alpha 导出（T74 同款收尾）。
    canvas.apply_rounded_corners(super::consts::CORNER_RADIUS);
    Ok(canvas.to_rgba8())
}

/// L256-269 drawArt：插画中心 (500,600)，aw=w·asc、ah=h·ahs·asc（三模板共用）。
fn draw_art(canvas: &mut Canvas, style: &CardStyle) {
    let Some(art) = &style.art else { return };
    let asc = clamp_f(
        if art.scale.is_finite() {
            art.scale
        } else {
            1.0
        },
        ART_SCALE_MIN,
        ART_SCALE_MAX,
    );
    let ahs = clamp_f(
        if art.height.is_finite() {
            art.height
        } else {
            1.0
        },
        ART_SCALE_MIN,
        ART_SCALE_MAX,
    );
    let aw = art.image.width() as f32 * asc;
    let ah = art.image.height() as f32 * ahs * asc;
    canvas.paste_scaled(
        &art.image,
        ART_CENTER.0 as f32 - aw / 2.0 + art.offset.0,
        ART_CENTER.1 as f32 - ah / 2.0 + art.offset.1,
        aw,
        ah,
    );
}

/// 单位 / 指令分支主体（T75 renderCommon L326-449，逐行对照不变；插画与
/// 圆角收尾由 [`render_card`] 统一）。
fn render_common(
    canvas: &mut Canvas,
    card_make_dir: &Path,
    fonts: &DiyFonts,
    style: &CardStyle,
) -> Result<(), ImageError> {
    let unit = style.template == Template::Unit;

    // L330 卡框：全幅（单位边框 / 指令边框；素材 1000×1404 = 画布等尺寸）。
    let frame = load_png(
        card_make_dir,
        if unit {
            "frame/单位边框.png"
        } else {
            "frame/指令边框.png"
        },
    )?;
    canvas.paste(&frame, 0, 0);

    // L332-340 国标条（单位 (192,25) / 指令 (844,49)）；关闭时右上徽记 @(895,105)。
    if style.show_country {
        let bar = load_png(card_make_dir, &format!("country/{}.png", style.bar_stem))?;
        let (bx, by) = if unit {
            (COUNTRY_X, COUNTRY_Y)
        } else {
            ORDER_BAR_POS
        };
        canvas.paste(&bar, bx, by);
    } else if let Ok(emblem) =
        load_png(card_make_dir, &format!("country/{}.png", style.emblem_stem))
    {
        // 符号高度系数（pctScale(symbolHeight)）×countryScale——后者仅总部模板
        // UI 暴露（diy.js data-only="location"），common 态恒 1，不单列字段。
        let sym = pct_scale(style.symbol_height);
        let w = emblem.width() as f32 * sym;
        let h = emblem.height() as f32 * sym;
        canvas.paste_scaled(
            &emblem,
            EMBLEM_CENTER.0 as f32 - w / 2.0 + style.country_offset.0,
            EMBLEM_CENTER.1 as f32 - h / 2.0 + style.country_offset.1,
            w,
            h,
        );
    }

    // L342-345 国标底色条：画在横幅之后（原版顺序），仅单位 + barShow。
    if style.bar_show && unit {
        canvas.fill_rect(COUNTRY_BAR_RECT, style.bar_rgb);
    }

    // L347-354 卡号底图：<10 → K_0_9 @(131,56)；≥10 → K_10 @(144,68)。
    // 空费用按 0 判分支（底图照画）。
    let has_cost = style.cost.is_some();
    let cost = style.cost.unwrap_or(0);
    if style.show_number {
        let (num_file, pos) = if cost < 10 {
            ("cardNumber/K_0_9.png", K_SMALL_POS)
        } else {
            ("cardNumber/K_10.png", K_BIG_POS)
        };
        let kimg = load_png(card_make_dir, num_file)?;
        canvas.paste(&kimg, pos.0, pos.1);
    }

    // L356-375 种类底板（common 走 category/ 目录；闪卡共用同款布局逻辑，
    // 见 [`draw_category_base`]，素材目录不同）。
    let category = load_png(
        card_make_dir,
        &format!("category/{}.png", style.category_stem),
    )?;
    draw_category_base(canvas, &category, style, unit);

    // L377-389 费用数字（Roboto，#b9b8a0，top；空费用不画——闪卡无此闸且恒白）。
    if has_cost {
        draw_cost_digits(canvas, fonts.digits(), cost, style.cost_offset, NUM_RGB);
    }

    // L391-403 行动 / 攻 / 防：仅单位且 attack 非空；def 缺省按 0（num() 语义）。
    if unit && style.attack.is_some() {
        draw_action_number(
            canvas,
            fonts.digits(),
            cost,
            style.action_cost.unwrap_or(0),
            style.action_offset,
            NUM_RGB,
        );
        draw_atk_def(
            canvas,
            fonts.digits(),
            style.attack.unwrap_or(0),
            style.defense.unwrap_or(0),
            style.stat_offset,
            NUM_RGB,
        );
    }

    // L405-420 卡名：单位 middle @(521,105) 深/浅；指令 top 居中 y=1010 恒灰。
    let name_size = clamp_f(
        style.name_size.unwrap_or(NAME_SIZE_DEFAULT),
        NAME_SIZE_MIN,
        NAME_SIZE_MAX,
    );
    if !style.name.is_empty() {
        let dday_name = style.name_dday && !text::has_cjk(&style.name);
        let latin = fonts.name_latin(dday_name);
        let cjk = fonts.cjk_bold();
        let color = if !unit {
            TEXT_INK_RGB
        } else if style.name_light {
            NAME_LIGHT_RGB
        } else {
            NAME_DARK_RGB
        };
        let w = text::mixed_width(&style.name, name_size, latin, cjk);
        if unit {
            let x = NAME_UNIT_POS.0 as f32 - w / 2.0;
            text::draw_mixed(
                canvas,
                &style.name,
                x,
                NAME_UNIT_POS.1 as f32,
                name_size,
                Baseline::Middle,
                style.name_latin_offset,
                latin,
                cjk,
                color,
            );
        } else {
            let x = (CANVAS_W as f32 - w) / 2.0;
            text::draw_mixed(
                canvas,
                &style.name,
                x,
                NAME_ORDER_Y as f32,
                name_size,
                Baseline::Top,
                style.name_latin_offset,
                latin,
                cjk,
                color,
            );
        }
    }

    // L423-425 词条：单位 1114+kw；指令 1010+nameSize+kw（nameSize 用 clamp 后值）。
    let has_kw = !style.keywords.is_empty();
    if has_kw {
        let kw_y = if unit {
            KW_UNIT_Y as f32 + style.keyword_height
        } else {
            KW_ORDER_BASE_Y as f32 + name_size + style.keyword_height
        };
        text::draw_keywords_line(canvas, &style.keywords, kw_y, fonts, TEXT_INK_RGB);
    }

    // L428-438 正文：首行 y 双分支（+1 +textOffset +overallHeight）；行距 size+10。
    if !style.text.is_empty() {
        let text_size = clamp_f(
            style.text_size.unwrap_or(TEXT_SIZE_DEFAULT),
            TEXT_SIZE_MIN,
            TEXT_SIZE_MAX,
        );
        let first = if unit {
            (if has_kw {
                TEXT_UNIT_WITH_KW_Y
            } else {
                TEXT_UNIT_NO_KW_Y
            }) as f32
        } else {
            TEXT_ORDER_BASE_Y as f32 + name_size + if has_kw { 60.0 } else { 0.0 } + 5.0
        } + TEXT_FIRST_EXTRA
            + style.text_offset
            + style.overall_height;
        let latin_dy =
            style.text_latin_offset.unwrap_or(TEXT_LATIN_OFFSET_DEFAULT) + style.symbol_height;
        text::draw_text_block(
            canvas,
            &style.text,
            first,
            text_size,
            style.text_custom,
            latin_dy,
            fonts,
            TEXT_INK_RGB,
        );
    }

    // L441 稀有度水印 @(500-w/2, 1348)；素材缺失静默跳过（可选装饰）。
    if let Some(rarity) = &style.rarity {
        if let Ok(rimg) = load_png(card_make_dir, &format!("rarity/{rarity}.png")) {
            let rx = RARITY_CENTER_X - rimg.width() as i64 / 2;
            canvas.paste(&rimg, rx, RARITY_Y);
        }
    }

    // L442-446 套装角标：未知套装退「基础」；素材缺失静默跳过。
    draw_set_icon(canvas, card_make_dir, style);

    // L448 署名（FangZhengKaiTi → OFL 思源）：x=65+ox、y=1320+oy，恒 #4e4e4e。
    draw_footer(canvas, fonts, style, TEXT_INK_RGB);

    Ok(())
}

// ===== 三模板共享绘制助手（T76 从 renderCommon 抽出；行为逐字节不变）=====

/// L347-354 卡号底图：cost<10 → K_0_9 @(131,56)；≥10 → K_10 @(144,68)。
/// 空费用按 0 判分支（底图照画）。
pub(crate) fn draw_number_base(
    canvas: &mut Canvas,
    card_make_dir: &Path,
    cost: u32,
    show: bool,
) -> Result<(), ImageError> {
    if !show {
        return Ok(());
    }
    let (num_file, pos) = if cost < 10 {
        ("cardNumber/K_0_9.png", K_SMALL_POS)
    } else {
        ("cardNumber/K_10.png", K_BIG_POS)
    };
    let kimg = load_png(card_make_dir, num_file)?;
    canvas.paste(&kimg, pos.0, pos.1);
    Ok(())
}

/// L377-389 费用数字（Roboto，#b9b8a0，top；<10 单位 160px，≥10 十位+个位 109px）。
pub(crate) fn draw_cost_digits(
    canvas: &mut Canvas,
    digits: Option<&FontArc>,
    cost: u32,
    dy: f32,
    color: [u8; 3],
) {
    if cost < 10 {
        text::draw_string(
            canvas,
            digits,
            COST_SMALL_SIZE,
            &cost.to_string(),
            COST_SMALL_POS.0 as f32,
            COST_SMALL_POS.1 as f32 + dy,
            Baseline::DigitTop,
            color,
        );
    } else {
        text::draw_string(
            canvas,
            digits,
            COST_BIG_SIZE,
            &(cost / 10).to_string(),
            COST_BIG_TENS_POS.0 as f32,
            COST_BIG_TENS_POS.1 as f32 + dy,
            Baseline::DigitTop,
            color,
        );
        text::draw_string(
            canvas,
            digits,
            COST_BIG_SIZE,
            &(cost % 10).to_string(),
            COST_BIG_UNITS_POS.0 as f32,
            COST_BIG_UNITS_POS.1 as f32 + dy,
            Baseline::DigitTop,
            color,
        );
    }
}

/// L392-398 行动费（<10 65px @(128,111)；≥10 40px @(144,109)）。
pub(crate) fn draw_action_number(
    canvas: &mut Canvas,
    digits: Option<&FontArc>,
    cost: u32,
    act: u32,
    dy: f32,
    color: [u8; 3],
) {
    let (size, x, y) = if cost < 10 {
        (ACT_SMALL_SIZE, ACT_SMALL_POS.0, ACT_SMALL_POS.1)
    } else {
        (ACT_BIG_SIZE, ACT_BIG_POS.0, ACT_BIG_POS.1)
    };
    text::draw_string(
        canvas,
        digits,
        size,
        &act.to_string(),
        x as f32,
        y as f32 + dy,
        Baseline::DigitTop,
        color,
    );
}

/// L399-402 攻/防（<10 124px @(223,986)/(705,986)；≥10 84px @(208,1001)/(690,1001)）。
pub(crate) fn draw_atk_def(
    canvas: &mut Canvas,
    digits: Option<&FontArc>,
    atk: u32,
    def: u32,
    dy: f32,
    color: [u8; 3],
) {
    let (atk_size, atk_x, atk_y) = if atk < 10 {
        (ATK_SMALL_SIZE, ATK_SMALL_POS.0, ATK_SMALL_POS.1)
    } else {
        (ATK_BIG_SIZE, ATK_BIG_POS.0, ATK_BIG_POS.1)
    };
    text::draw_string(
        canvas,
        digits,
        atk_size,
        &atk.to_string(),
        atk_x as f32,
        atk_y as f32 + dy,
        Baseline::DigitTop,
        color,
    );
    let (def_size, def_x, def_y) = if def < 10 {
        (DEF_SMALL_SIZE, DEF_SMALL_POS.0, DEF_SMALL_POS.1)
    } else {
        (DEF_BIG_SIZE, DEF_BIG_POS.0, DEF_BIG_POS.1)
    };
    text::draw_string(
        canvas,
        digits,
        def_size,
        &def.to_string(),
        def_x as f32,
        def_y as f32 + dy,
        Baseline::DigitTop,
        color,
    );
}

/// L356-375 种类底板（单位整张 660×179 @(163,937) + 自定义种类图 / 关闭→三块
/// 底板；指令中格 90×90 @(455,909)）。common 与闪卡共用同款布局逻辑
/// （L512-527 与 L359-375 逐字相同），素材由调用方各自加载。
pub(crate) fn draw_category_base(
    canvas: &mut Canvas,
    category: &RgbaImage,
    style: &CardStyle,
    unit: bool,
) {
    if unit {
        if style.show_category {
            canvas.paste(
                category,
                super::consts::CATEGORY_X,
                super::consts::CATEGORY_Y,
            );
            draw_custom_type_image(canvas, style);
        } else {
            // 关掉「种类」只藏图标，底板仍要在，避免攻/防数字悬空（L367-372）。
            plates::draw_plates(canvas);
        }
    } else if style.show_category {
        // 指令：中格 90×90 @(455,909)（素材本身即中格）。
        canvas.paste(category, ORDER_CATEGORY_POS.0, ORDER_CATEGORY_POS.1);
    }
}

/// L362-366/L515-519 自定义种类图（typeCustom）120×sc 盒 @(500,1030)。
fn draw_custom_type_image(canvas: &mut Canvas, style: &CardStyle) {
    let Some(timg) = &style.type_image else {
        return;
    };
    let sc = clamp_f(
        style.category_scale(),
        CATEGORY_SCALE_MIN,
        CATEGORY_SCALE_MAX,
    );
    let w = TYPE_CUSTOM_BOX * sc;
    canvas.paste_scaled(
        timg,
        TYPE_CUSTOM_CENTER.0 as f32 - w / 2.0 + style.category_offset.0,
        TYPE_CUSTOM_CENTER.1 as f32 - w / 2.0 + style.category_offset.1,
        w,
        w,
    );
}

/// L442-446/L593-597 套装角标 @(950,1360)：未知套装退「基础」；素材缺失静默跳过。
pub(crate) fn draw_set_icon(canvas: &mut Canvas, card_make_dir: &Path, style: &CardStyle) {
    let Some(set) = &style.set_icon else { return };
    let base_w = consts::set_icon_base_w(set);
    let file = if consts::SET_ICON_BASE_W.iter().any(|(n, _)| n == set) {
        set.as_str()
    } else {
        SET_ICON_FALLBACK
    };
    let Ok(corner) = load_png(
        card_make_dir,
        &format!("playerCustomization/cornerIcon/{file}.png"),
    ) else {
        return;
    };
    let sc = clamp_f(
        style.set_icon_scale.unwrap_or(SET_ICON_SCALE_DEFAULT),
        SET_ICON_SCALE_MIN,
        SET_ICON_SCALE_MAX,
    );
    let w = base_w as f32 * sc;
    let h = w * corner.height() as f32 / corner.width() as f32;
    canvas.paste_scaled(
        &corner,
        CORNER_CENTER.0 as f32 - w / 2.0 + style.set_icon_offset.0,
        CORNER_CENTER.1 as f32 - h / 2.0 + style.set_icon_offset.1,
        w,
        h,
    );
}

/// L601-612 署名（FangZhengKaiTi → OFL 思源）：x=65+ox、y=1320+oy，逐字无
/// kerning。common/总部恒 #4e4e4e（L448/L495），闪卡随字色（L598）。
pub(crate) fn draw_footer(
    canvas: &mut Canvas,
    fonts: &DiyFonts,
    style: &CardStyle,
    color: [u8; 3],
) {
    if !style.show_footer || style.footer_text.is_empty() {
        return;
    }
    let size = clamp_f(
        style.footer_size.unwrap_or(FOOTER_SIZE_DEFAULT),
        FOOTER_SIZE_MIN,
        FOOTER_SIZE_MAX,
    );
    let kai = fonts.footer();
    // draw_mixed 以同一字体处理拉丁与非拉丁 → 等价于逐字 fillText。
    text::draw_mixed(
        canvas,
        &style.footer_text,
        FOOTER_POS.0 as f32 + style.footer_offset.0,
        FOOTER_POS.1 as f32 + style.footer_offset.1,
        size,
        Baseline::Top,
        0.0,
        kai,
        kai,
        color,
    );
}

impl CardStyle {
    /// 种类缩放（None=1，L363）。
    fn category_scale(&self) -> f32 {
        self.category_scale.unwrap_or(CATEGORY_SCALE_DEFAULT)
    }
}
