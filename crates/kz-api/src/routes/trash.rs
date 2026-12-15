//! 第 4 册（T52）：回收站端点——列表 / 恢复 / 彻底删除（T50 store 五动作的接口面；
//! 彻底删除的二次确认是界面交互，HTTP 调用方自行确认）。

use axum::{
    extract::{Path as AxPath, State},
    Json,
};

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::state::{with_store, ApiState};

#[utoipa::path(
    get, path = "/api/v1/trash", tag = "trash",
    responses(
        (status = 200, body = TrashListResponse),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn trash_list(State(st): State<ApiState>) -> ApiResult<TrashListResponse> {
    let entries = with_store(&st, |store| store.trash_list().map_err(ApiError::from))?;
    let items: Vec<TrashEntryDto> = entries
        .into_iter()
        .map(|e| TrashEntryDto {
            id: e.id,
            kind: e.kind,
            name: e.name,
            deleted_at: e.deleted_at,
        })
        .collect();
    Ok(Json(TrashListResponse {
        total: items.len(),
        items,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/trash/{id}/restore", tag = "trash",
    params(("id" = String, Path, description = "回收站条目 id")),
    responses(
        (status = 200, body = TrashActionResponse),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn trash_restore(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<TrashActionResponse> {
    let name = with_store(&st, |store| {
        // 恢复前先取名（恢复后条目已出回收站，列表查不到）。
        let name = store
            .trash_list()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| ApiError::NotFound(format!("回收站条目 {id}")))?
            .name;
        store.trash_restore(&id).map_err(ApiError::from)?;
        Ok(name)
    })?;
    Ok(Json(TrashActionResponse { id, name }))
}

#[utoipa::path(
    delete, path = "/api/v1/trash/{id}", tag = "trash",
    params(("id" = String, Path, description = "回收站条目 id")),
    responses(
        (status = 200, body = TrashActionResponse),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn trash_purge(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<TrashActionResponse> {
    let name = with_store(&st, |store| {
        let name = store
            .trash_list()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| ApiError::NotFound(format!("回收站条目 {id}")))?
            .name;
        store.trash_purge(&id).map_err(ApiError::from)?;
        Ok(name)
    })?;
    Ok(Json(TrashActionResponse { id, name }))
}
