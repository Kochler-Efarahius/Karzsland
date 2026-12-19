//! T74 可行性验证入口：默认空状态单位卡（美国 + 单位模板 + 步兵）。
//!
//! T75 起 [`render_default_unit_card`] 是 [`super::card::render_card`] 缺省样式的
//! 薄包装（图层顺序 / 坐标 / 合成链全部走同一管线），输出与 T74 独立实现逐像素
//! 一致——`probe_default_unit_matches_reference` 取证测试守门，T75 文字层改动
//! 不许破坏这条空卡路径。

use std::path::Path;

use image::{ImageError, RgbaImage};

use super::card::{render_card, CardStyle};
use super::fonts::DiyFonts;

/// 渲染默认空状态单位卡。
///
/// `card_make_dir` = `data/diy-assets/CardMake/` 目录（含 frame / country /
/// cardNumber / category / rarity 子目录）。空卡不含文字层，字体根传空（无字体
/// 也不影响输出）。结构性素材缺失/解码失败原样上抛，不静默兜底。
pub fn render_default_unit_card(card_make_dir: &Path) -> Result<RgbaImage, ImageError> {
    let fonts = DiyFonts::load(&[]);
    render_card(card_make_dir, &fonts, &CardStyle::default())
}
