//! 第 4 册（T52）：卡组库压缩包——导出 zip（可选附带卡组图，T51 同一份 store 逻辑）
//! 与导入（备份 + 整包事务，报告回 JSON）。

use axum::{
    body::Bytes,
    extract::{Query, State},
    http::header,
    response::Response,
    Json,
};
use serde::Deserialize;

use crate::dto::*;
use crate::error::{ApiError, ApiError as E, ApiResult, ErrorBody};
use crate::routes::export::render_deck_png;
use crate::state::{with_store, ApiState};

/// `?images=` 查询参数（缺省 false——图片可选，与界面勾选浮层同语义）。
#[derive(Debug, Deserialize)]
pub(crate) struct PackExportQuery {
    images: Option<String>,
}

#[utoipa::path(
    get, path = "/api/v1/packs/export", tag = "packs",
    params(("images" = Option<String>, Query, description = "true = 附带每套一张卡组图 PNG")),
    responses(
        (status = 200, description = "application/zip 字节"),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn packs_export(
    State(st): State<ApiState>,
    Query(q): Query<PackExportQuery>,
) -> Result<Response, ApiError> {
    let include_images = match q.images.as_deref() {
        None | Some("false") | Some("0") => false,
        Some("true") | Some("1") => true,
        Some(other) => {
            return Err(E::BadRequest(format!(
                "images 只支持 true / false（收到「{other}」）"
            )))
        }
    };
    let assets = if include_images {
        Some(st.images.clone().ok_or(ApiError::ImageUnavailable)?)
    } else {
        None
    };
    let zip = with_store(&st, |store| {
        let image_of = |deck: &kz_core::Deck| {
            assets
                .as_ref()
                .and_then(|a| render_deck_png(deck, &st.data, a).ok())
        };
        store
            .pack_export(&st.data, include_images, image_of)
            .map_err(ApiError::from)
    })?;
    let mut resp = Response::new(axum::body::Body::from(zip));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        "application/zip".parse().expect("zip content type"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"karzsland-decks.zip\""
            .parse()
            .expect("静态头"),
    );
    Ok(resp)
}

/// 包导入请求体上限：导入忽略图片，但自产含图包（50 套 × ~2.4MB）也要收得进来。
pub(crate) const PACK_BODY_LIMIT: usize = 64 * 1024 * 1024;

#[utoipa::path(
    post, path = "/api/v1/packs/import", tag = "packs",
    request_body = String,
    responses(
        (status = 200, body = ImportReportDto),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn packs_import(
    State(st): State<ApiState>,
    body: Bytes,
) -> ApiResult<ImportReportDto> {
    if body.len() > PACK_BODY_LIMIT {
        return Err(E::BadRequest(format!(
            "zip 超过 {}MB 上限",
            PACK_BODY_LIMIT / 1024 / 1024
        )));
    }
    let backups = st.backups_dir.clone().ok_or(ApiError::StoreUnavailable)?;
    let report = with_store(&st, |store| {
        store
            .pack_import(&st.data, &body, &kz_store::now_iso(), &backups)
            .map_err(|e| match e {
                // 坏 zip / 缺 decks.json 是调用方的输入问题 → 400（其余库错仍 500）。
                kz_store::Error::BadData(why) => ApiError::BadRequest(why),
                other => ApiError::from(other),
            })
    })?;
    Ok(Json(ImportReportDto {
        imported: report.imported,
        decks: report
            .decks
            .into_iter()
            .map(|d| ImportedDeckDto {
                id: d.id,
                name: d.name,
                card_count: d.card_count,
            })
            .collect(),
        skipped: report
            .skipped
            .into_iter()
            .map(|s| PackSkippedDto {
                name: s.name,
                reason: s.reason,
            })
            .collect(),
        errors: report
            .errors
            .into_iter()
            .map(|s| PackSkippedDto {
                name: s.name,
                reason: s.reason,
            })
            .collect(),
        backup: report.backup.map(|p| p.to_string_lossy().into_owned()),
    }))
}
