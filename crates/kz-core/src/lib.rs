//! kz-core · 领域层：官方数据模型 / 加载 / 内存索引（T05）。
//!
//! 平台无关纪律（决策 #27）：本 crate 零 std::fs、零时钟、零随机——数据一律 `impl Read`
//! 进出，文件句柄由调用方（kz-store / bin / 测试）打开。
//!
//! 后续（T09 起，勿在本层提前实现）：卡组规则引擎（39 主卡 + 总部占位 1、盟国必选且
//! ≠ 主国、同名铁4铜3银2金1、盟国 ≤12 无金卡——决策 #30）与 `%%` 卡组码 / 文本卡表
//! 编解码；行为基线 = 旧库 90 项单测期望值移植为测试。

pub mod error;
pub mod index;
pub mod loader;
pub mod model;

pub use error::KzError;
pub use index::OfficialData;
pub use loader::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
};
pub use model::{Card, Category, Hq, Nation, Rarity, Relation};
