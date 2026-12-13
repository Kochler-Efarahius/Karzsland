//! 公共组件。动效件见 [`anim`]；遮罩浮层外壳见 [`overlay`]；国家格见 [`nation_grid`]；快捷键见 [`hotkeys`]；试验页仅开发期编译。

pub mod anim;
#[cfg(debug_assertions)]
pub mod anim_lab;
pub mod card_tile;
pub mod confirm;
pub mod hotkeys;
pub mod invert_mask;
pub mod nation_grid;
pub mod overlay;
pub mod pixel;
pub mod toast;
pub mod top_bar;
