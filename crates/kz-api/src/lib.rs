//! kz-api · 可选接口适配层（T06）
//!
//! 定位（决策 #21）：**HTTP 是可选适配器，不是系统骨架**。默认（GUI 模式）不启动任何
//! 网络监听；kz-app `serve` feature（决策 #58①，cargo feature 门控）+ `karzsland serve`
//! 子命令显式无头模式才起 axum（端口 `KARZS_PORT`，默认 8787，只绑 127.0.0.1）。
//!
//! - `/api/v1` REST：health / meta / stats / cards 列表·详情·随机（第一册，T06）；
//!   decks 列表·新建·详情·改名·高亮·软删·加卡 + settings 读·写（第二册，T32——
//!   经 kz-store 读写用户库，加卡规则 / 设置校验 / 默认名称与界面同一份出口）；
//! - utoipa 派生 OpenAPI（`/api/v1/openapi.json`）+ 本地 Swagger 页（`/swagger-ui`，离线资产）；
//! - 错误体统一 `{"error":{"code","message"}}`；Host 校验 + 8MB 请求体上限（桩定稿口径）；
//! - 线格式字段名 = 领域模型 snake_case（`card_type` 显式命名，不走 jsonl 的 `type`）；
//!   国家/稀有度/类别用中文标签（与 UI、筛选参数同词表）。
//!
//! 纪律：`run_serve` 永不弹窗（决策 #28），失败只走 stderr + 退出码；官方数据 `data/` 只读，
//! 用户库只经 kz-store 的出口写。

mod dto;
mod error;
mod openapi;
mod routes;
mod serve;
mod state;

pub use dto::*;
pub use error::{ApiError, ErrorBody, ErrorDetail};
pub use serve::{load_data, router, run_serve, ServeAssets};
pub use state::{ApiState, ImageAssets, SharedStore};
