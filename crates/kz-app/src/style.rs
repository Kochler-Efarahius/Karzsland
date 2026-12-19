//! 设计 tokens（决策 #34/#49 唯一落点）——决策 #136 起本体下沉 kz-sw（白板离屏
//! 渲染与屏显同用一份），本文件保留 re-export 垫片：全仓 `crate::style::…` 引用
//! 路径不变，改 tokens 只改 kz-sw/src/style.rs 一处。

pub use kz_sw::style::*;
