//! DIY 卡面渲染（T74 起步，T75 完整单位 / 指令 + 文字层）：1000×1404 RGBA
//! 纯位图合成。
//!
//! T74 只做「默认空状态单位卡」一条路径的可行性验证：画布 alpha=0 起、
//! PNG 图层按坐标贴上（**8-bit 预乘域合成，canvas 同构量化链**）、圆角裁剪，
//! 输出与官方样张逐像素对比（样张 `Kards-DIY\_shots\exported_card.png`）。
//! 零插值零缩放——任何重采样都会破坏逐像素等值对比。
//!
//! T75 扩为完整单位（t=1）/ 指令（t=0）渲染 + 文字层（旧库
//! `frontend/js/pages/diy-render.js` L326-449 / L40-220 逐条复刻）：
//! - [`card`]：主渲染（分支矩阵见文件头）与输入模型 [`card::CardStyle`]；
//! - [`fonts`]：8 字族三级回退加载（根目录参数化，woff2 不做）；
//! - [`text`]：逐字混排 / 关键词加粗 / `#` 标记 / 856 折行 / 词条数字分流；
//! - [`plates`]：关闭「显示种类」时的三块几何底板；
//! - [`consts`]：坐标常量（T74 样张实测 + 旧版 JS 实读）；
//! - [`composite`]：预乘 over 合成、blend_solid、paste_scaled、圆角 mask。
//!
//! T76 补齐总部（[`location`]，renderLocation L451-496）与闪卡
//! （[`flash`]，renderFlash L498-599；指令型复用 order 布局）；国家名 →
//! 素材/字体映射收口在 [`nation`]（T75 偏差 D8 落点）。
//!
//! 管线铁律：所有图层（PNG 贴图 / 实色 / 文字 / 缩放）都进 [`composite::Canvas`]
//! 的同一条 8-bit 预乘链（premul=round(c·a/255)→over=round(dp·(255−sa)/255)
//! →unpremul=round(p·255/a)）；tiny-skia 仅用于圆角 mask。
//!
//! 出处缩写：§6.1 = Kards-DIY 原件下 `docs\diykard-apk-analysis.md`（根见本机路径表 `paths.kards_diy_dir`）
//! §6.1 图层表（12 层）；样张实测修正见
//! `plan/tasks/active/m09-diy-editor/t74-feasibility.md`；T75 文字层口径见同目录
//! `t75-unit-order-render.md`；T76 总部/闪卡口径见同目录 `t76-hq-flashcard-render.md`。

pub mod card;
pub mod composite;
pub mod consts;
pub mod flash;
pub mod fonts;
pub mod location;
pub mod nation;
pub mod plates;
pub mod text;
pub mod unit_card;

pub use card::{render_card, ArtLayer, CardStyle, Template};
pub use composite::Canvas;
pub use consts::{
    set_icon_base_w, ATK_BIG_POS, ATK_BIG_SIZE, ATK_SMALL_POS, ATK_SMALL_SIZE, CANVAS_H, CANVAS_W,
    CARD_NUM_X, CARD_NUM_Y, CATEGORY_X, CATEGORY_Y, CORNER_RADIUS, COST_BIG_SIZE,
    COST_BIG_TENS_POS, COST_BIG_UNITS_POS, COST_SMALL_POS, COST_SMALL_SIZE, COUNTRY_BAR_RECT,
    COUNTRY_BAR_RGB, COUNTRY_X, COUNTRY_Y, DEF_BIG_POS, DEF_BIG_SIZE, DEF_SMALL_POS,
    DEF_SMALL_SIZE, FLASH_EMBLEM_CENTER, FLASH_RARITY_X_DEFAULT, FLASH_RARITY_X_ELITE,
    FLASH_RARITY_X_LIMITED, FLASH_RARITY_X_SPECIAL, FLASH_RARITY_Y, FLASH_TEXT_BLACK,
    FLASH_TEXT_LINE_H, FLASH_TEXT_WHITE, K_BIG_POS, K_SMALL_POS, LOC_EMBLEM_CENTER_X, LOC_EMBLEM_Y,
    LOC_ENG_NAME_RGB, LOC_ENG_NAME_SIZE_ADD, LOC_ENG_NAME_SIZE_MAX, LOC_ENG_NAME_SIZE_MIN,
    LOC_ENG_NAME_Y, LOC_HP_CENTER_X, LOC_HP_DEFAULT, LOC_HP_SIZE, LOC_HP_Y, LOC_NAME_SIZE_DEFAULT,
    LOC_NAME_Y, LOC_SHIELD_CENTER_X, LOC_SHIELD_Y, LOC_TEXT_GAP, LOC_TEXT_LINE_H,
    NAME_LATIN_OFFSET_DEFAULT, NAME_ORDER_Y, NAME_SIZE_DEFAULT, NAME_UNIT_POS, ORDER_BAR_POS,
    ORDER_CATEGORY_POS, RARITY_CENTER_X, RARITY_Y, SET_ICON_BASE_W, SET_ICON_SCALE_DEFAULT,
    TEXT_LATIN_OFFSET_DEFAULT, TEXT_WRAP_MAX,
};
pub use fonts::{Baseline, DiyFonts, EngNameFont};
pub use nation::{flash_branch, nation, FlashBranch, Nation, NATIONS};
pub use text::{has_cjk, is_ascii_latin, KEYWORDS};
pub use unit_card::render_default_unit_card;
