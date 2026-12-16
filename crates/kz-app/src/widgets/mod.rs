//! 公共组件。动效件见 [`anim`]；遮罩浮层外壳见 [`overlay`]；国家格见 [`nation_grid`]；快捷键见 [`hotkeys`]；浏览区共享布局/滚动见 [`browse`]；数值控件（滑杆+输入框+± 步进）见 [`num_field`]；文本量宽等小件见 [`text`]；试验页仅开发期编译。

pub mod anim;
#[cfg(debug_assertions)]
pub mod anim_lab;
pub mod browse;
pub mod card_tile;
pub mod confirm;
pub mod hotkeys;
pub mod invert_mask;
pub mod modal;
pub mod nation_grid;
pub mod num_field;
pub mod overlay;
pub mod pixel;
pub mod text;
pub mod toast;
pub mod top_bar;
