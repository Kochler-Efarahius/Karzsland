//! 第 8 册（T85）：备份 / 恢复 / 数据信息端点——kz-store `backup` 模块（T83）的
//! 接口面。语义与设置页同一份出口（创建 = `VACUUM INTO` 快照 + 图片整目录 zip，
//! 满 [`kz_store::BACKUP_KEEP`] 自动轮换；恢复 = 坏包先拒 → 安全副本 → 换库 →
//! 图片加性写回）；恢复换库前的连接处理见 [`crate::state::with_store_released`]。

use axum::{
    extract::{Path as AxPath, State},
    http::StatusCode,
    Json,
};

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ApiStatusResult, ErrorBody};
use crate::state::{with_store, with_store_released, ApiState};

/// `kz_store::BackupKind` → 契约字面量（`safe-*` 启动安全副本不归本册管，列表不含）。
fn kind_str(kind: kz_store::BackupKind) -> &'static str {
    match kind {
        kz_store::BackupKind::Daily => "daily",
        kz_store::BackupKind::Manual => "manual",
    }
}

fn item_dto(b: &kz_store::BackupItem) -> BackupItemDto {
    BackupItemDto {
        name: b.name.clone(),
        kind: kind_str(b.kind).into(),
        modified: b.modified.clone(),
        size: b.size,
        has_images: b.has_images,
    }
}

#[utoipa::path(
    get, path = "/api/v1/backups", tag = "backups",
    responses(
        (status = 200, body = BackupListResponse),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn backups_list(State(st): State<ApiState>) -> ApiResult<BackupListResponse> {
    let dir = st.backups_dir.clone().ok_or(ApiError::StoreUnavailable)?;
    let items = kz_store::list_backups(&dir);
    let total = items.len();
    Ok(Json(BackupListResponse {
        total,
        items: items.iter().map(item_dto).collect(),
    }))
}

#[utoipa::path(
    post, path = "/api/v1/backups", tag = "backups",
    request_body = CreateBackupRequest,
    responses(
        (status = 201, body = CreateBackupResponse),
        (status = 400, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn backups_create(
    State(st): State<ApiState>,
    req: axum::extract::Request,
) -> ApiStatusResult<CreateBackupResponse> {
    // 体可选（按字节判空，不走 Json 提取器——那会把「text/plain 带体」和「无体」
    // 混成同一个拒绝，悄悄放过跨站表单正文）：空体 = 无字段请求放行；非空体必须是
    // application/json 且形状 = `{}`（字段表留作扩展），否则 415 / 400。
    let (upper, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, 64 * 1024)
        .await
        .map_err(|e| ApiError::BadRequest(format!("请求体读取失败（{e}）")))?;
    if bytes.is_empty() {
        // 无正文：Content-Type 不问（curl 裸 POST / fetch 无体都落这里）。
    } else {
        let is_json = upper
            .headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            });
        if !is_json {
            return Err(ApiError::UnsupportedMediaType);
        }
        let parsed: Result<CreateBackupRequest, _> = serde_json::from_slice(&bytes);
        parsed.map_err(|e| ApiError::BadRequest(format!("请求体不符合接口形状（{e}）")))?;
    }
    let backups_dir = st.backups_dir.clone().ok_or(ApiError::StoreUnavailable)?;
    // 路径从锁内取（db / images 根与界面恢复链路同源），建份在锁外跑——
    // create_backup 用独立连接（VACUUM INTO），不搬 Store（T83 口径）。
    let (db, images, manual_before) = with_store(&st, |store| {
        let names = manual_names(&backups_dir);
        Ok((
            store.db_path().to_path_buf(),
            store.images_root().to_path_buf(),
            names,
        ))
    })?;
    let created = kz_store::create_backup(&db, &images, &backups_dir, kz_store::BackupKind::Manual)
        .map_err(ApiError::from)?;
    // 轮换差额：建份后消失的旧份（建份前的名单 − 建份后的名单；超 [`BACKUP_KEEP`]
    // 从最旧删）。
    let after: std::collections::HashSet<String> = manual_names(&backups_dir).into_iter().collect();
    let removed: Vec<String> = manual_before
        .into_iter()
        .filter(|n| !after.contains(n))
        .collect();
    Ok((
        StatusCode::CREATED,
        Json(CreateBackupResponse {
            created: item_dto(&created),
            removed,
        }),
    ))
}

#[utoipa::path(
    post, path = "/api/v1/backups/{name}/restore", tag = "backups",
    params(("name" = String, Path, description = "备份主文件名（daily-….db / manual-….db）")),
    responses(
        (status = 200, body = RestoreReportDto),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn backups_restore(
    State(st): State<ApiState>,
    AxPath(name): AxPath<String>,
) -> ApiResult<RestoreReportDto> {
    let report = with_store_released(&st, |db, images, backups| {
        kz_store::restore(db, images, backups, &name)
    })?;
    Ok(Json(RestoreReportDto {
        safety: report.safety,
        images_included: report.images_included,
        images_restored: report.images_restored,
        image_error: report.image_error,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/data-info", tag = "backups",
    responses(
        (status = 200, body = DataInfoResponse),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn data_info(State(st): State<ApiState>) -> ApiResult<DataInfoResponse> {
    let backups_dir = st.backups_dir.clone().ok_or(ApiError::StoreUnavailable)?;
    let items = kz_store::list_backups(&backups_dir);
    let (db_size, trash_count) = with_store(&st, |store| {
        let db_size = std::fs::metadata(store.db_path())
            .map(|m| m.len())
            .unwrap_or(0);
        let trash_count = store.trash_list()?.len();
        Ok((db_size, trash_count))
    })?;
    Ok(Json(DataInfoResponse {
        db_size,
        backup_count: items.len(),
        latest_backup: items.first().map(|b| b.name.clone()),
        trash_count,
    }))
}

/// 备份目录里的 manual 类主文件名（建份轮换差额用；列表校验同口径）。
fn manual_names(backups_dir: &std::path::Path) -> Vec<String> {
    kz_store::list_backups(backups_dir)
        .into_iter()
        .filter(|b| b.kind == kz_store::BackupKind::Manual)
        .map(|b| b.name)
        .collect()
}
