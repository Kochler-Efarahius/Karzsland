//! 统一错误体与 HTTP 状态映射。

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use utoipa::ToSchema;

// ── 错误体（桩定稿口径） ──────────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
    /// 逐条明细（第三册导入失败 = 逐行问题）；空时不出现。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

/// 统一错误：库错误 thiserror（约定），HTTP 呈现走统一错误体。
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("资源不存在：{0}")]
    NotFound(String),
    #[error("参数错误：{0}")]
    BadRequest(String),
    #[error("规则拒绝：{0}")]
    Rule(String),
    #[error("数据错误：{0}")]
    Data(String),
    /// 请求体不是 application/json（415）。
    #[error("请求体必须是 application/json")]
    UnsupportedMediaType,
    /// 导入内容解析失败（400，`details` = 逐行问题）。
    #[error("导入内容有 {} 处问题", .0.len())]
    ImportRejected(Vec<String>),
    /// 本装配没接用户库（503）。
    #[error("本接口实例未接用户库，卡组与设置端点不可用")]
    StoreUnavailable,
    /// 本装配没接卡组图资源（503）。
    #[error("本接口实例未接卡组图资源（卡图 / 图标 / 字体）")]
    ImageUnavailable,
    /// 能力在无头装配不存在（保留错误码：第 5 册白板 PNG 导出已随决策 #136 放开
    /// 为 200，当前无端点使用；变体保留向后兼容，供后续无头不存在的 capability 用）。
    #[error("本能力暂不提供：{0}")]
    NotImplemented(String),
    #[error("用户库错误：{0}")]
    Store(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            ApiError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::Rule(_) => (StatusCode::CONFLICT, "rule_rejected"),
            ApiError::Data(_) => (StatusCode::INTERNAL_SERVER_ERROR, "data_error"),
            ApiError::UnsupportedMediaType => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type")
            }
            ApiError::ImportRejected(_) => (StatusCode::BAD_REQUEST, "import_rejected"),
            ApiError::StoreUnavailable => (StatusCode::SERVICE_UNAVAILABLE, "store_unavailable"),
            ApiError::ImageUnavailable => (StatusCode::SERVICE_UNAVAILABLE, "image_unavailable"),
            ApiError::NotImplemented(_) => (StatusCode::NOT_IMPLEMENTED, "not_implemented"),
            ApiError::Store(_) => (StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
        };
        let details = match &self {
            ApiError::ImportRejected(items) => items.clone(),
            _ => Vec::new(),
        };
        let body = ErrorBody {
            error: ErrorDetail {
                code: code.into(),
                message: self.to_string(),
                details,
            },
        };
        (status, Json(body)).into_response()
    }
}

/// 存储层错误 → HTTP 错误：目标不存在 404 / 规则拒绝 409（内文 = kz-core 的中文原因）/
/// 设置校验不过 400；其余（IO、SQLite、坏数据）500。
impl From<kz_store::Error> for ApiError {
    fn from(e: kz_store::Error) -> Self {
        match e {
            kz_store::Error::NotFound(what) => ApiError::NotFound(what),
            kz_store::Error::Rule(why) => ApiError::Rule(why),
            kz_store::Error::InvalidSetting(why) => ApiError::BadRequest(why),
            other => ApiError::Store(other.to_string()),
        }
    }
}

pub(crate) type ApiResult<T> = Result<Json<T>, ApiError>;
/// 带自定义成功状态码的响应（201 等）。
pub(crate) type ApiStatusResult<T> = Result<(StatusCode, Json<T>), ApiError>;
