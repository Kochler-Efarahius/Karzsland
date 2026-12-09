//! kz-core 错误类型（tech-design §3：库 crate 用 thiserror）。

/// kz-core 统一错误；定位信息（哪一行、哪个不变量）直接进消息。
#[derive(Debug, thiserror::Error)]
pub enum KzError {
    /// 读数据流失败。
    #[error("IO 读取失败: {0}")]
    Io(#[from] std::io::Error),
    /// 数据错误：JSON 解析失败（含行号）或数据不变量被破坏（重复 id/码、边端点缺失、默认总部冲突等）。
    #[error("数据错误: {0}")]
    Data(String),
}
