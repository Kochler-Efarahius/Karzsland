//! 公共组件。动效件见 [`anim`]；快捷键见 [`hotkeys`]；试验页仅开发期编译。

pub mod anim;
#[cfg(debug_assertions)]
pub mod anim_lab;
pub mod hotkeys;
pub mod toast;
pub mod top_bar;
