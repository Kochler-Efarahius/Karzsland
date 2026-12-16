//! DIY 卡面渲染（T74 起步）：1000×1404 RGBA 纯位图合成。
//!
//! T74 只做「默认空状态单位卡」一条路径的可行性验证：画布 alpha=0 起、
//! PNG 图层按坐标贴上（**8-bit 预乘域合成，canvas 同构量化链**）、圆角裁剪，
//! 输出与官方样张逐像素对比（样张 `Kards-DIY\_shots\exported_card.png`）。
//! 零插值零缩放——任何重采样都会破坏逐像素等值对比。
//!
//! 坐标常量集中在 [`consts`]（T75 渲染器复用），像素原语在 [`composite`]。
//!
//! 出处缩写：§6.1 = `D:\桌面\破解实验室\Kards-DIY\docs\diykard-apk-analysis.md`
//! §6.1 图层表（12 层）；样张实测修正见
//! `docs/07-验收/M9-DIY编辑器_diy/T74-可行性.md`。

pub mod composite;
pub mod consts;
pub mod unit_card;

pub use composite::Canvas;
pub use consts::{
    CANVAS_H, CANVAS_W, CARD_NUM_X, CARD_NUM_Y, CATEGORY_X, CATEGORY_Y, CORNER_RADIUS,
    COUNTRY_BAR_RECT, COUNTRY_BAR_RGB, COUNTRY_X, COUNTRY_Y, RARITY_CENTER_X, RARITY_Y,
};
pub use unit_card::render_default_unit_card;
