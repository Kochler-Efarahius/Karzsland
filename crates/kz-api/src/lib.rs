//! kz-api · 可选接口适配层（占位）
//!
//! 定位（决策 #21）：**HTTP 是可选适配器，不是系统骨架**。
//! - 默认（GUI 模式）不启动任何网络监听，UI 进程内直调 kz-core/kz-store；
//! - `karzsland serve` 显式无头模式才起 axum，端口由 KARZS_PORT 配置；
//! - agent 接入首选进程内库调用（未来 FFI），HTTP 只是兼容通道。
//!
//! 规划内容：
//! - /api/v1 REST（health / cards / decks / settings），utoipa 派生 OpenAPI + 本地契约页
//! - 错误体统一 {"error":{"code","message"}}；Host 校验；8MB 请求体上限
