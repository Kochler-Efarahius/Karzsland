//! 第二册：卡组端点（经 kz-store 的出口读写；规则 / 默认名与界面同一份）。

use axum::{
    extract::{rejection::JsonRejection, Path as AxPath, State},
    http::StatusCode,
    Json,
};
use kz_core::{
    filter::{nation_from_label, nation_label},
    model::Nation,
};

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ApiStatusResult, ErrorBody};
use crate::state::{json_body, with_store, ApiState};

// ── 卡组工具 ────────────────────────────────────────────────────

/// 新建的官方卡组（与界面新建同一组初值：官方模式，无总部 / 封面 / 自定义上限）。
pub(crate) fn fresh_deck(name: String, main: Nation, ally: Nation, now: &str) -> kz_core::Deck {
    kz_core::Deck {
        id: kz_store::new_deck_id(),
        name,
        mode: kz_core::MODE_OFFICIAL.into(),
        main_nation: main,
        ally_nation: ally,
        hq_name: None,
        cards: Default::default(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: now.to_owned(),
        updated_at: now.to_owned(),
    }
}

/// 请求里的国家标签 → Nation；不认识或是「中立」= 400。
fn deck_nation(label: &str, field: &str) -> Result<Nation, ApiError> {
    nation_from_label(label.trim())
        .filter(|n| *n != Nation::Neutral)
        .ok_or_else(|| ApiError::BadRequest(format!("{field} 不是可用的国家：「{label}」")))
}

/// 卡组名：去掉首尾空白后不能为空。
fn clean_name(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(ApiError::BadRequest("name 不能为空".into()));
    }
    Ok(name.to_owned())
}

#[utoipa::path(
    get, path = "/api/v1/decks", tag = "decks",
    responses((status = 200, body = DeckListResponse), (status = 503, body = ErrorBody))
)]
pub(crate) async fn decks_list(State(st): State<ApiState>) -> ApiResult<DeckListResponse> {
    let mut decks = with_store(&st, |store| store.deck_list().map_err(ApiError::from))?;
    // 顺序与卡组库界面同一份规则（高亮在前，其余按更新时间新→旧）。
    kz_core::deck::sort_for_library(&mut decks);
    let items: Vec<DeckDto> = decks.iter().map(|d| deck_dto(d, &st.data)).collect();
    Ok(Json(DeckListResponse {
        total: items.len(),
        items,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/decks", tag = "decks",
    request_body = CreateDeckRequest,
    responses(
        (status = 201, body = DeckDto),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_create(
    State(st): State<ApiState>,
    body: Result<Json<CreateDeckRequest>, JsonRejection>,
) -> ApiStatusResult<DeckDto> {
    let req = json_body(body)?;
    // 模式（T82b 对齐旧库 create_deck）：official（缺省）/ diy；其他 = 400。
    let mode = match req.mode.as_deref() {
        None => kz_core::MODE_OFFICIAL,
        Some(m) if m == kz_core::MODE_OFFICIAL => kz_core::MODE_OFFICIAL,
        Some(m) if m == kz_core::MODE_DIY => kz_core::MODE_DIY,
        Some(other) => {
            return Err(ApiError::BadRequest(format!(
                "mode 只能是 {} / {}：「{other}」",
                kz_core::MODE_OFFICIAL,
                kz_core::MODE_DIY
            )));
        }
    };
    let is_diy = mode == kz_core::MODE_DIY;
    // caps 仅 DIY 模式生效（旧库 decks.py:316-320 口径：0..=40 夹取；缺省 = kz-core
    // 规则默认 28/12，存 None 即回落）；官方模式恒 None（#30 固定规则，给了也忽略）。
    let clamp_cap = |cap: Option<u16>| -> Option<u16> {
        if is_diy {
            cap.map(|c| c.clamp(0, 40))
        } else {
            None
        }
    };
    // 取号 + 插入在同一把锁里：两个并发新建不会拿到同一个默认名。
    let deck = with_store(&st, |store| {
        let main = deck_nation(&req.main_nation, "main_nation")?;
        let ally = deck_nation(&req.ally_nation, "ally_nation")?;
        if main == ally {
            return Err(ApiError::BadRequest(
                "ally_nation 不能与 main_nation 相同".into(),
            ));
        }
        let name = match req.name.as_deref() {
            Some(raw) => clean_name(raw)?,
            // 默认名与界面同一套 store 规则：DIY = 「{主国}DIY卡组 N」全库全局号。
            None if is_diy => store.deck_next_default_diy_name(main)?,
            None => store.deck_next_default_name(main)?,
        };
        let mut deck = fresh_deck(name, main, ally, &kz_store::now_iso());
        deck.mode = mode.into();
        deck.main_cap = clamp_cap(req.main_cap);
        deck.ally_cap = clamp_cap(req.ally_cap);
        deck.ally_gold_allowed = if is_diy { req.ally_gold_allowed } else { None };
        store.deck_insert(&deck)?;
        Ok(deck)
    })?;
    Ok((StatusCode::CREATED, Json(deck_dto(&deck, &st.data))))
}

#[utoipa::path(
    get, path = "/api/v1/decks/{id}", tag = "decks",
    params(("id" = String, Path, description = "卡组 id")),
    responses(
        (status = 200, body = DeckDto),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_detail(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<DeckDto> {
    let deck = with_store(&st, |store| {
        store
            .deck_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {id}")))
    })?;
    Ok(Json(deck_dto(&deck, &st.data)))
}

#[utoipa::path(
    patch, path = "/api/v1/decks/{id}", tag = "decks",
    params(("id" = String, Path, description = "卡组 id")),
    request_body = UpdateDeckRequest,
    responses(
        (status = 200, body = DeckDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_update(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<UpdateDeckRequest>, JsonRejection>,
) -> ApiResult<DeckDto> {
    let req = json_body(body)?;
    if req.name.is_none() && req.highlighted.is_none() {
        return Err(ApiError::BadRequest(
            "至少提供 name / highlighted 之一".into(),
        ));
    }
    let deck = with_store(&st, |store| {
        let mut deck = store
            .deck_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {id}")))?;
        if let Some(raw) = req.name.as_deref() {
            deck.name = clean_name(raw)?;
        }
        if let Some(highlighted) = req.highlighted {
            deck.highlighted = highlighted;
        }
        store.deck_update(&deck, &kz_store::now_iso())?;
        Ok(deck)
    })?;
    Ok(Json(deck_dto(&deck, &st.data)))
}

#[utoipa::path(
    delete, path = "/api/v1/decks/{id}", tag = "decks",
    params(("id" = String, Path, description = "卡组 id")),
    responses(
        (status = 204, description = "已软删，无正文"),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_delete(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> Result<StatusCode, ApiError> {
    with_store(&st, |store| {
        store.deck_delete(&id, &kz_store::now_iso())?;
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/decks/{id}/cards", tag = "decks",
    params(("id" = String, Path, description = "卡组 id")),
    request_body = AddCardRequest,
    responses(
        (status = 200, body = DeckDto),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_add_card(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<AddCardRequest>, JsonRejection>,
) -> ApiResult<DeckDto> {
    let req = json_body(body)?;
    let deck = with_store(&st, |store| {
        let card = st
            .data
            .card(&req.card_id)
            .ok_or_else(|| ApiError::NotFound(format!("卡 {}", req.card_id)))?;
        // 规则在存储层强制（kz-core `can_add`）：被拒 = 409，整次不写库。
        store.deck_add_card(&id, card, &st.data, &kz_store::now_iso())?;
        store
            .deck_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {id}")))
    })?;
    Ok(Json(deck_dto(&deck, &st.data)))
}

// ── 第 4 册（T52）：克隆 / 封面 / 卡组统计 ───────────────────────────

#[utoipa::path(
    post, path = "/api/v1/decks/{id}/clone", tag = "decks",
    params(("id" = String, Path, description = "源卡组 id")),
    responses(
        (status = 201, body = DeckDto),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_clone(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiStatusResult<DeckDto> {
    // 克隆逻辑与界面同一份（kz-store `deck_clone`）：新 id + 克隆名序号，排最前。
    let deck = with_store(&st, |store| {
        store
            .deck_clone(&id, &kz_store::now_iso())
            .map_err(ApiError::from)
    })?;
    Ok((StatusCode::CREATED, Json(deck_dto(&deck, &st.data))))
}

#[utoipa::path(
    put, path = "/api/v1/decks/{id}/cover", tag = "decks",
    params(("id" = String, Path, description = "卡组 id")),
    request_body = CoverRequest,
    responses(
        (status = 200, body = DeckDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_set_cover(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<CoverRequest>, JsonRejection>,
) -> ApiResult<DeckDto> {
    let req = json_body(body)?;
    // #102：直接覆盖（界面浮层只列组内卡；接口侧拦一次「卡不在组内」= 400）。
    let deck = with_store(&st, |store| {
        let mut d = store
            .deck_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {id}")))?;
        if !d.cards.contains_key(&req.card_id) {
            return Err(ApiError::BadRequest(format!(
                "卡 {} 不在卡组 {} 内，封面必须取自组内卡",
                req.card_id, id
            )));
        }
        d.cover_card_id = Some(req.card_id.clone());
        store.deck_update(&d, &kz_store::now_iso())?;
        Ok(d)
    })?;
    Ok(Json(deck_dto(&deck, &st.data)))
}

#[utoipa::path(
    get, path = "/api/v1/decks/stats", tag = "decks",
    responses(
        (status = 200, body = DeckStatsResponse),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn decks_stats(State(st): State<ApiState>) -> ApiResult<DeckStatsResponse> {
    let decks = with_store(&st, |store| store.deck_list().map_err(ApiError::from))?;
    let mut by_main_nation = std::collections::BTreeMap::new();
    for d in &decks {
        *by_main_nation
            .entry(nation_label(d.main_nation).to_owned())
            .or_insert(0usize) += 1;
    }
    let official = decks
        .iter()
        .filter(|d| d.mode == kz_core::MODE_OFFICIAL)
        .count();
    Ok(Json(DeckStatsResponse {
        total: decks.len(),
        official,
        diy: decks.len() - official,
        highlighted: decks.iter().filter(|d| d.highlighted).count(),
        by_main_nation,
    }))
}
