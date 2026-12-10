//! kz-app 库入口（T95 lib 化抽出）：bin（karzsland）与 kittest 快照测试共用同一份
//! App 渲染路径——测试跑的就是实机跑的，快照基线才有意义。
//! std::fs 只出现在 app 层：官方数据文件句柄 + 开发期字体（core/media 零 std::fs 之外的平台依赖）。

pub mod app;
pub mod pages;
pub mod state;
pub mod style;
pub mod widgets;

// T94 取证快照（决策 #50 通道 B）：仅 debug + dev-shot feature 编译，release 依赖图零新增。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
pub mod dev_shot;
