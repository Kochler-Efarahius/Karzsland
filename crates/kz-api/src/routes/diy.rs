//! 第 7 册（T81）：DIY 端点——卡增删改查（软删）/ 版本与回滚 / 发号 / 模板预设 /
//! zip 导入导出 / meta。与界面同一份 store 出口（kz-store `diy_card_save` /
//! `diy_card_soft_delete` 回收站 / `diy_card_versions` / `diy_card_revert` /
//! `diy_card_next_code` / 模板 CRUD / `diy_zip_export` / `diy_zip_import`）。
//! PNG 导出不设独立端点（旧版导出走前端渲染，T81 任务书口径），记接口契约偏差。

use axum::{
    extract::{Path as AxPath, Query, State},
    http::{header, StatusCode},
    response::Response,
    Json,
};
use serde::Deserialize;
use serde_json::Value;

use kz_core::diy::{DiyCardFull, DiyTemplatePreset};

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ApiStatusResult, ErrorBody};
use crate::state::{json_body, with_store, ApiState};

/// 请求级随机源（发号 / 保存 / 模板 id / zip 导入改号）：时间纳秒播种——
/// kz-app serve/zip 导入线程同款口径（`Rng::new(nanos)`）。
fn request_rng() -> kz_core::Rng {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    kz_core::Rng::new(nanos)
}

/// HTTP 写入口卡必填集（fix-B6b-2 任务 3，需求方拍板 A；**推定最小集**——契约
/// 文档未写明必填字段，取「卡名」+「卡的形态字段」`template`（unit / order /
/// location / flash 的区分字段）；`DiyCardFull` 其余字段全有缺省值）。缺任一项 =
/// 400 并列出缺的字段名。只闸 HTTP 入口，落库结构与界面 store 出口不动。
const CARD_REQUIRED_FIELDS: [&str; 2] = ["name", "template"];

/// 请求体卡 JSON → 全模型：形状不符 = 400（boards `data` 同口径）；缺必填字段 =
/// 400 逐字段点名（旧版 `from_value` + 全字段 default 连 `{"name":"…"}` 都能建卡，
/// A4 挂账拍板 A 收口）。
fn card_model(card: Value) -> Result<DiyCardFull, ApiError> {
    if let Some(obj) = card.as_object() {
        let missing: Vec<&str> = CARD_REQUIRED_FIELDS
            .iter()
            .copied()
            .filter(|k| obj.get(*k).is_none_or(Value::is_null))
            .collect();
        if !missing.is_empty() {
            return Err(ApiError::BadRequest(format!(
                "card 缺少必填字段：{}",
                missing.join("、")
            )));
        }
    }
    serde_json::from_value(card)
        .map_err(|e| ApiError::BadRequest(format!("card 不是合法 DIY 卡：{e}")))
}

/// 卡 → 契约 JSON（序列化无失败路径——无非字符串键映射；防御式回落 Null 不 panic）。
fn card_json(card: &DiyCardFull) -> Value {
    serde_json::to_value(card).unwrap_or(Value::Null)
}

/// `?deleted=` 查询参数（缺省 false = 活动卡；true = 仅软删卡——回收站过滤视图）。
#[derive(Debug, Deserialize)]
pub(crate) struct DiyListQuery {
    deleted: Option<String>,
}

#[utoipa::path(
    get, path = "/api/v1/diy/cards", tag = "diy",
    params(("deleted" = Option<String>, Query, description = "true = 仅软删卡（回收站视图）；缺省 = 活动卡")),
    responses(
        (status = 200, body = DiyCardListResponse),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_cards_list(
    State(st): State<ApiState>,
    Query(q): Query<DiyListQuery>,
) -> ApiResult<DiyCardListResponse> {
    let deleted = match q.deleted.as_deref() {
        None | Some("false") | Some("0") => false,
        Some("true") | Some("1") => true,
        Some(other) => {
            return Err(ApiError::BadRequest(format!(
                "deleted 只支持 true / false（收到「{other}」）"
            )))
        }
    };
    let items: Vec<Value> = with_store(&st, |store| {
        let list = if deleted {
            store.diy_card_list_deleted()?
        } else {
            store.diy_card_list()?
        };
        Ok::<Vec<Value>, ApiError>(list.iter().map(card_json).collect())
    })?;
    let total = items.len();
    Ok(Json(DiyCardListResponse { total, items }))
}

#[utoipa::path(
    post, path = "/api/v1/diy/cards", tag = "diy",
    request_body = SaveDiyCardRequest,
    responses(
        (status = 201, body = DiyCardResponse),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_cards_create(
    State(st): State<ApiState>,
    body: Result<Json<SaveDiyCardRequest>, axum::extract::rejection::JsonRejection>,
) -> ApiStatusResult<DiyCardResponse> {
    let req = json_body(body)?;
    let card = card_model(req.card)?;
    // POST = 新卡语义：payload 带码 = 400（覆盖走 PUT，REST 面不双关）。
    if !card.code.is_empty() {
        return Err(ApiError::BadRequest(
            "POST 新卡的 card.code 必须为空；覆盖已有卡走 PUT /diy/cards/{id}".into(),
        ));
    }
    let saved = with_store(&st, |store| {
        let mut rng = request_rng();
        store
            .diy_card_save(
                &card,
                req.client_code.as_deref(),
                &mut rng,
                &kz_store::now_iso(),
            )
            .map_err(ApiError::from)
    })?;
    Ok((
        StatusCode::CREATED,
        Json(DiyCardResponse {
            card: card_json(&saved),
        }),
    ))
}

#[utoipa::path(
    get, path = "/api/v1/diy/cards/{id}", tag = "diy",
    params(("id" = String, Path, description = "DIY 卡 16 位码")),
    responses(
        (status = 200, body = DiyCardResponse),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_cards_detail(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<DiyCardResponse> {
    let card = with_store(&st, |store| {
        store
            .diy_card_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("DIY 卡 {id}")))
    })?;
    Ok(Json(DiyCardResponse {
        card: card_json(&card),
    }))
}

#[utoipa::path(
    put, path = "/api/v1/diy/cards/{id}", tag = "diy",
    params(("id" = String, Path, description = "DIY 卡 16 位码")),
    request_body = PutDiyCardRequest,
    responses(
        (status = 200, body = DiyCardResponse),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_cards_update(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<PutDiyCardRequest>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<DiyCardResponse> {
    let req = json_body(body)?;
    let mut card = card_model(req.card)?;
    if !card.code.is_empty() && card.code != id {
        return Err(ApiError::BadRequest(format!(
            "card.code「{}」与路径 id「{id}」不一致",
            card.code
        )));
    }
    card.code = id.clone();
    let saved = with_store(&st, |store| {
        let mut rng = request_rng();
        store
            .diy_card_save(&card, None, &mut rng, &kz_store::now_iso())
            .map_err(ApiError::from)
    })?;
    Ok(Json(DiyCardResponse {
        card: card_json(&saved),
    }))
}

#[utoipa::path(
    delete, path = "/api/v1/diy/cards/{id}", tag = "diy",
    params(("id" = String, Path, description = "DIY 卡 16 位码")),
    responses(
        (status = 204, description = "已软删进回收站，无正文"),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_cards_delete(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> Result<StatusCode, ApiError> {
    with_store(&st, |store| {
        store
            .diy_card_soft_delete(&id, &kz_store::now_iso())
            .map_err(ApiError::from)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/diy/cards/{id}/versions", tag = "diy",
    params(("id" = String, Path, description = "DIY 卡 16 位码")),
    responses(
        (status = 200, body = DiyVersionListResponse),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_card_versions(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<DiyVersionListResponse> {
    let items: Vec<DiyVersionDto> = with_store(&st, |store| {
        // 卡必须存在过（含软删——历史不随软删消失，T73 口径）；从未存在 = 404。
        if store.diy_card_get_any(&id)?.is_none() {
            return Err(ApiError::NotFound(format!("DIY 卡 {id}")));
        }
        let vs = store.diy_card_versions(&id).map_err(ApiError::from)?;
        Ok(vs
            .into_iter()
            .map(|v| DiyVersionDto {
                id: v.id,
                card_id: v.card_id,
                version: v.version,
                created_at: v.created_at,
            })
            .collect())
    })?;
    let total = items.len();
    Ok(Json(DiyVersionListResponse { total, items }))
}

#[utoipa::path(
    post, path = "/api/v1/diy/cards/{id}/revert", tag = "diy",
    params(("id" = String, Path, description = "DIY 卡 16 位码")),
    request_body = RevertDiyCardRequest,
    responses(
        (status = 200, body = DiyCardResponse),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_card_revert(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<RevertDiyCardRequest>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<DiyCardResponse> {
    let req = json_body(body)?;
    let card = with_store(&st, |store| {
        store
            .diy_card_revert(&id, req.version, &kz_store::now_iso())
            .map_err(ApiError::from)
    })?;
    Ok(Json(DiyCardResponse {
        card: card_json(&card),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/diy/codes/next", tag = "diy",
    responses(
        (status = 200, body = DiyNextCodeResponse),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_next_code(State(st): State<ApiState>) -> ApiResult<DiyNextCodeResponse> {
    let code = with_store(&st, |store| {
        let mut rng = request_rng();
        store.diy_card_next_code(&mut rng).map_err(ApiError::from)
    })?;
    Ok(Json(DiyNextCodeResponse { code }))
}

/// `DiyTemplatePreset` serde 面的合法字段（kz-core 结构体序列化名，与
/// `TPL_DEFAULTS` 同一套；结构演进时同步此表）。只作 HTTP 写端点的字段名闸——
/// 结构体本身不加 `deny_unknown_fields`（同一 serde 面还要读用户库存的 JSON /
/// zip 旧包，加严会读不了旧数据）。
const TPL_KNOWN_FIELDS: [&str; 11] = [
    "id",
    "kind",
    "name",
    "image_rel",
    "color_rgb",
    "offset_x",
    "offset_y",
    "scale",
    "text",
    "created_at",
    "updated_at",
];

/// 请求体预设 JSON → 全模型：未知字段 = 400 列出字段名（fix-B6b-2 任务 4，需求方
/// 拍板 A——写端点字段名打错不静默）；缺省字段补齐（界面「保存预设」payload 最小
/// = `{"name":"…"}`；id 空 = store 发 `t` 前缀 id——与 zip 导入同口径）。字段名 =
/// `DiyTemplatePreset` serde 原样（snake_case，与 GET 列表同形；zip 包内的旧版
/// camelCase 只在 import 端点换算）。
fn template_model(template: Value, rng: &mut kz_core::Rng) -> Result<DiyTemplatePreset, ApiError> {
    const TPL_DEFAULTS: &str = r#"{"id":"","kind":"corner","name":"","image_rel":null,
        "color_rgb":null,"offset_x":0.0,"offset_y":0.0,"scale":1.0,"text":null,
        "created_at":"","updated_at":""}"#;
    if let Some(obj) = template.as_object() {
        let unknown: Vec<String> = obj
            .keys()
            .filter(|k| !TPL_KNOWN_FIELDS.contains(&k.as_str()))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(ApiError::BadRequest(format!(
                "template 含未知字段：{}（合法字段：{}）",
                unknown.join("、"),
                TPL_KNOWN_FIELDS.join("、")
            )));
        }
    }
    let mut merged: Value = serde_json::from_str(TPL_DEFAULTS).expect("预设缺省 JSON 常量恒合法");
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), template.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    let mut tpl: DiyTemplatePreset = serde_json::from_value(merged)
        .map_err(|e| ApiError::BadRequest(format!("template 不是合法模板预设：{e}")))?;
    if tpl.id.trim().is_empty() || tpl.id.chars().count() > 40 {
        tpl.id = kz_store::diy::new_diy_template_id(rng);
    }
    Ok(tpl)
}

#[utoipa::path(
    get, path = "/api/v1/diy/templates", tag = "diy",
    responses(
        (status = 200, body = DiyTemplateListResponse),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_templates_list(
    State(st): State<ApiState>,
) -> ApiResult<DiyTemplateListResponse> {
    let items: Vec<Value> = with_store(&st, |store| {
        let ts = store.diy_template_list().map_err(ApiError::from)?;
        Ok::<Vec<Value>, ApiError>(
            ts.iter()
                .map(|t| serde_json::to_value(t).unwrap_or(Value::Null))
                .collect(),
        )
    })?;
    let total = items.len();
    Ok(Json(DiyTemplateListResponse { total, items }))
}

#[utoipa::path(
    post, path = "/api/v1/diy/templates", tag = "diy",
    request_body = PutDiyTemplateRequest,
    responses(
        (status = 200, body = DiyTemplateDto),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_templates_create(
    State(st): State<ApiState>,
    body: Result<Json<PutDiyTemplateRequest>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<DiyTemplateDto> {
    let req = json_body(body)?;
    // 入口字段闸（未知字段 400）在锁外——坏请求不排队碰库。
    let mut rng = request_rng();
    let tpl = template_model(req.template, &mut rng)?;
    let saved = with_store(&st, |store| {
        store
            .diy_template_save(&tpl, &kz_store::now_iso())
            .map_err(ApiError::from)?;
        // 回读落库行（created_at / updated_at 为库内实值）。
        store
            .diy_template_get(&tpl.id)?
            .ok_or_else(|| ApiError::Store("预设保存后读回失败".into()))
    })?;
    Ok(Json(DiyTemplateDto {
        template: serde_json::to_value(saved).unwrap_or(Value::Null),
    }))
}

#[utoipa::path(
    delete, path = "/api/v1/diy/templates/{id}", tag = "diy",
    params(("id" = String, Path, description = "模板预设 id")),
    responses(
        (status = 204, description = "预设行 + 预设图已删，无正文"),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_templates_delete(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> Result<StatusCode, ApiError> {
    with_store(&st, |store| {
        store.diy_template_delete(&id).map_err(ApiError::from)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/diy/import", tag = "diy",
    request_body = DiyImportRequest,
    responses(
        (status = 200, body = DiyImportReportDto),
        (status = 400, body = ErrorBody),
        (status = 415, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_import(
    State(st): State<ApiState>,
    body: Result<Json<DiyImportRequest>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<DiyImportReportDto> {
    let req = json_body(body)?;
    let report = with_store(&st, |store| {
        let mut rng = request_rng();
        store
            .diy_zip_import_base64(&req.zip_base64, "接口导入", &mut rng, &kz_store::now_iso())
            .map_err(|e| match e {
                // 坏 base64 / 坏 zip / 缺 cards.json 是调用方输入问题 → 400。
                kz_store::Error::BadData(why) => ApiError::BadRequest(why),
                other => ApiError::from(other),
            })
    })?;
    Ok(Json(DiyImportReportDto {
        imported: report.imported,
        mapping: report.mapping,
        reasons: report.reasons,
        skipped: report
            .skipped
            .into_iter()
            .map(|s| DiySkippedDto {
                code: s.code,
                reason: s.reason,
            })
            .collect(),
        templates_imported: report.templates_imported,
        template_failures: report.template_failures,
        partial: report.partial,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/diy/export", tag = "diy",
    responses(
        (status = 200, description = "application/zip 字节（manifest + cards/templates/nations/keywords/README + images/）"),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn diy_export(State(st): State<ApiState>) -> Result<Response, ApiError> {
    // 国家图标目录 = 卡组图资源装配里的 icons 根；未接图资源的装配（只读 / 测试）
    // 传空路径——icons/ 缺文件自动跳过（zip 导出对缺失图标不中断，store 口径）。
    let icon_dir = st
        .images
        .as_ref()
        .map(|a| a.icon_dir.clone())
        .unwrap_or_default();
    let zip = with_store(&st, |store| {
        store.diy_zip_export(&icon_dir).map_err(ApiError::from)
    })?;
    let mut resp = Response::new(axum::body::Body::from(zip));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        "application/zip".parse().expect("zip content type"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"karzsland-diy.zip\""
            .parse()
            .expect("静态头"),
    );
    Ok(resp)
}

#[utoipa::path(
    get, path = "/api/v1/diy/meta", tag = "diy",
    responses((status = 200, body = DiyMetaResponse))
)]
pub(crate) async fn diy_meta() -> ApiResult<DiyMetaResponse> {
    // 纯静态词表（无库依赖）：与界面左栏 / zip 包 nations.json 同一份来源。
    let keywords: Vec<String> = kz_core::diy::DIY_KEYWORDS
        .iter()
        .map(|s| (*s).into())
        .collect();
    Ok(Json(DiyMetaResponse {
        nations: kz_store::diy::diy_nations_table(),
        keywords,
    }))
}
