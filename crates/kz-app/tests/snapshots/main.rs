//! T95 · kittest 快照测试（决策 #50 通道 A）。
//!
//! 基线口径：
//! - 数据 = 官方数据快照（data/，决策 #5 冻结）：更新 data/ 后基线随之更新；
//! - 字体 = dev_fonts 本机思源黑体（KARZS_FONT_DIR 可覆盖）：T08 子集落地后基线一并更新；
//! - 黄金文件入库 = 测试资产（决策 #55②）；diff/new 临时产物 gitignore；
//! - 改布局 → `UPDATE_SNAPSHOTS=true cargo nextest run -p kz-app` 重新生成后逐张过目。
//!
//! 渲染：kittest wgpu renderer（仅测试构建）。C8 起按页面分文件：
//! `harness`（统一构造 + 工具 + 样例）/ `cards` / `home` / `decks` / `editor`。

mod board;
mod cards;
mod decks;
mod editor;
mod harness;
mod home;
