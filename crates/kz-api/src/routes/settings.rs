//! 第二册：设置端点（键值校验与界面同一份）。

use axum::{
    extract::{rejection::JsonRejection, Path as AxPath, State},
    Json,
};
use serde_json::Value;

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::state::{json_body, with_store, ApiState};

/// value_json → 值；库里的坏行（被手改）= 500，不静默。
fn setting_value(key: &str, raw: &str) -> Result<Value, ApiError> {
    serde_json::from_str(raw)
        .map_err(|e| ApiError::Store(format!("设置「{key}」不是合法 JSON：{e}")))
}

/// 键的缺省值；不在 kz-core 键表 = 404。
fn default_setting(key: &str) -> Result<&'static str, ApiError> {
    kz_core::settings::default_value_json(key)
        .ok_or_else(|| ApiError::NotFound(format!("设置键 {key}")))
}

#[utoipa::path(
    get, path = "/api/v1/settings", tag = "settings",
    responses((status = 200, body = SettingsResponse), (status = 503, body = ErrorBody))
)]
pub(crate) async fn settings_list(State(st): State<ApiState>) -> ApiResult<SettingsResponse> {
    let mut settings = serde_json::Map::new();
    // 键表的键都在：库里没写过的给缺省值；库里多出来的键（更新版本的程序写入）原样带出。
    for key in kz_core::settings::ALL_KEYS {
        let raw = kz_core::settings::default_value_json(key)
            .ok_or_else(|| ApiError::Data(format!("设置键「{key}」没有缺省值")))?;
        settings.insert((*key).into(), setting_value(key, raw)?);
    }
    for (key, raw) in with_store(&st, |store| store.settings_all().map_err(ApiError::from))? {
        let value = setting_value(&key, &raw)?;
        settings.insert(key, value);
    }
    Ok(Json(SettingsResponse { settings }))
}

#[utoipa::path(
    get, path = "/api/v1/settings/{key}", tag = "settings",
    params(("key" = String, Path, description = "设置键")),
    responses(
        (status = 200, body = SettingDto),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn settings_get(
    State(st): State<ApiState>,
    AxPath(key): AxPath<String>,
) -> ApiResult<SettingDto> {
    // 缺行 = 缺省值。
    let raw = with_store(&st, |store| {
        Ok(match store.setting_get(&key)? {
            Some(raw) => raw,
            None => default_setting(&key)?.to_owned(),
        })
    })?;
    Ok(Json(SettingDto {
        value: setting_value(&key, &raw)?,
        key,
    }))
}

#[utoipa::path(
    put, path = "/api/v1/settings/{key}", tag = "settings",
    params(("key" = String, Path, description = "设置键")),
    request_body = SettingValueRequest,
    responses(
        (status = 200, body = SettingDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn settings_put(
    State(st): State<ApiState>,
    AxPath(key): AxPath<String>,
    body: Result<Json<SettingValueRequest>, JsonRejection>,
) -> ApiResult<SettingDto> {
    let req: SettingValueRequest = json_body(body)?;
    // 形状由存储层统一校验（kz-core `validate_value`）：不符 = 400，不写库。
    let value = with_store(&st, |store| {
        default_setting(&key)?; // 未知键 = 404（与 GET 同口径）
        store.setting_set(&key, &req.value.to_string())?;
        Ok(req.value)
    })?;
    Ok(Json(SettingDto { key, value }))
}
