//! 第一册：基础与卡牌（只读）。

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Path as AxPath, Query, State},
    Json,
};
use kz_core::{
    filter::{
        nation_from_label, nation_label, rarity_from_label, rarity_label, sort_hits,
        CategoryFilter, FilterState, SortKey,
    },
    random::{random_buildable_sample, Rng},
};

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ErrorBody};
use crate::state::ApiState;

// ── handlers ─────────────────────────────────────────────────────────

#[utoipa::path(get, path = "/api/v1/health", responses((status = 200, body = HealthResponse)))]
pub(crate) async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".into(),
    })
}

#[utoipa::path(get, path = "/api/v1/meta", responses((status = 200, body = MetaResponse)))]
pub(crate) async fn meta(State(st): State<ApiState>) -> Json<MetaResponse> {
    Json(MetaResponse {
        official_version: st.official_version,
        counts: CountsSchema {
            cards: st.data.cards.len(),
            relations: st.data.relations.len(),
            buildable: st.data.cards.iter().filter(|c| c.buildable()).count(),
        },
        hq_defaults: st
            .data
            .hq_defaults
            .iter()
            .map(|(n, name)| (nation_label(*n).to_owned(), name.clone()))
            .collect(),
    })
}

#[utoipa::path(get, path = "/api/v1/stats", responses((status = 200, body = StatsResponse)))]
pub(crate) async fn stats(State(st): State<ApiState>) -> Json<StatsResponse> {
    let mut by_nation: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_rarity: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_pool: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_cost: BTreeMap<u8, usize> = BTreeMap::new();
    for c in &st.data.cards {
        *by_nation.entry(nation_label(c.nation).into()).or_default() += 1;
        *by_rarity.entry(rarity_label(c.rarity).into()).or_default() += 1;
        *by_pool.entry(c.pool.clone()).or_default() += 1;
        if let Some(bucket) = kz_core::filter::cost_bucket(c.cost) {
            *by_cost.entry(bucket).or_default() += 1;
        }
    }
    Json(StatsResponse {
        by_nation,
        by_rarity,
        by_pool,
        by_cost_bucket: by_cost
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    })
}

/// 查询参数 → [`FilterState`]（词表与 UI 同源：中文标签；未知值 = 400 不静默）。
fn parse_filter(q: &HashMap<String, String>) -> Result<FilterState, ApiError> {
    let bad = |what: &str, v: &str| ApiError::BadRequest(format!("{what} 未知值「{v}」"));
    let csv = |key: &str| -> Vec<&str> {
        q.get(key)
            .map(|s| {
                s.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut st = FilterState {
        search: q.get("search").cloned().unwrap_or_default(),
        invert: flag(q, "invert"),
        ..FilterState::default()
    };
    if let Some(v) = q.get("category") {
        st.category = CategoryFilter::ALL
            .into_iter()
            .find(|c| c.label() == v)
            .ok_or_else(|| bad("category", v))?;
    }
    for v in csv("branches") {
        st.branches.insert(v.to_owned());
    }
    for v in csv("costs") {
        st.costs
            .insert(v.parse::<u8>().map_err(|_| bad("costs", v))?);
    }
    for v in csv("nations") {
        st.nations
            .insert(nation_from_label(v).ok_or_else(|| bad("nations", v))?);
    }
    for v in csv("rarities") {
        st.rarities
            .insert(rarity_from_label(v).ok_or_else(|| bad("rarities", v))?);
    }
    for v in csv("series") {
        st.series.insert(v.to_owned());
    }
    for v in csv("status") {
        st.status.insert(v.to_owned());
    }
    for v in csv("pools") {
        st.pools.insert(v.to_owned());
    }
    for v in csv("relations") {
        st.relations.insert(v.to_owned());
    }
    Ok(st)
}

fn flag(q: &HashMap<String, String>, key: &str) -> bool {
    matches!(q.get(key).map(String::as_str), Some("1") | Some("true"))
}

fn parse_u64(q: &HashMap<String, String>, key: &str, default: u64) -> Result<u64, ApiError> {
    match q.get(key) {
        None => Ok(default),
        Some(v) => v
            .parse::<u64>()
            .map_err(|_| ApiError::BadRequest(format!("{key} 不是非负整数：「{v}」"))),
    }
}

#[utoipa::path(
    get, path = "/api/v1/cards", tag = "cards",
    params(
        ("search" = Option<String>, Query, description = "卡名/英文名/正文，大小写不敏感"),
        ("invert" = Option<String>, Query, description = "反选：1/true = 整组变排除"),
        ("category" = Option<String>, Query, description = "全部|单位|指令|反制"),
        ("branches" = Option<String>, Query, description = "英文兵种类型，逗号分隔"),
        ("costs" = Option<String>, Query, description = "费用桶（12+ 并桶），逗号分隔"),
        ("nations" = Option<String>, Query, description = "中文国名，逗号分隔"),
        ("rarities" = Option<String>, Query, description = "中文稀有度，逗号分隔"),
        ("series" = Option<String>, Query, description = "系列名，逗号分隔"),
        ("status" = Option<String>, Query, description = "现役状态（数据原样），逗号分隔"),
        ("pools" = Option<String>, Query, description = "可构筑|老兵|衍生物，逗号分隔"),
        ("relations" = Option<String>, Query, description = "从属|老兵|衍生物，逗号分隔"),
        ("sort" = Option<String>, Query, description = "cost|name|release（默认 cost）"),
        ("limit" = Option<u64>, Query, description = "页大小（默认 100，上限 1000）"),
        ("offset" = Option<u64>, Query, description = "页偏移（默认 0）"),
    ),
    responses((status = 200, body = CardListResponse), (status = 400, body = ErrorBody))
)]
pub(crate) async fn cards(
    State(st): State<ApiState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<CardListResponse> {
    let filter = parse_filter(&q)?;
    let sort = match q.get("sort").map(String::as_str) {
        None => SortKey::Cost,
        Some("cost") => SortKey::Cost,
        Some("name") => SortKey::Name,
        Some("release") => SortKey::Release,
        Some(v) => {
            return Err(ApiError::BadRequest(format!(
                "sort 未知值「{v}」（cost|name|release）"
            )))
        }
    };
    let limit = parse_u64(&q, "limit", 100)?.min(1000) as usize;
    let offset = parse_u64(&q, "offset", 0)? as usize;

    let mut hits: Vec<usize> = st
        .data
        .cards
        .iter()
        .enumerate()
        .filter(|(_, c)| filter.matches(c))
        .map(|(i, _)| i)
        .collect();
    let total = hits.len();
    sort_hits(&st.data, &mut hits, sort);
    let items: Vec<CardDto> = hits
        .iter()
        .skip(offset)
        .take(limit)
        .map(|&i| CardDto::from(&st.data.cards[i]))
        .collect();
    Ok(Json(CardListResponse {
        total,
        offset,
        count: items.len(),
        items,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/cards/random", tag = "cards",
    params(("n" = Option<u64>, Query, description = "张数（默认 1，上限 100）；不重复、仅可构筑官方卡")),
    responses((status = 200, body = RandomResponse))
)]
pub(crate) async fn random_cards(
    State(st): State<ApiState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<RandomResponse> {
    let n = parse_u64(&q, "n", 1)?.min(100) as usize;
    // 熵源在 app 层（kz-core 零时钟纪律）：时刻纳秒 ⊕ 进程 id。
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut rng = Rng::new(seed);
    Ok(Json(RandomResponse {
        items: random_buildable_sample(&st.data, &mut rng, n)
            .iter()
            .map(|c| CardDto::from(*c))
            .collect(),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/cards/{id}", tag = "cards",
    params(("id" = String, Path, description = "卡 id（= 卡图文件名去扩展名）")),
    responses((status = 200, body = CardDetailResponse), (status = 404, body = ErrorBody))
)]
pub(crate) async fn card_detail(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<CardDetailResponse> {
    let card = &st.data.cards[*st
        .data
        .by_id
        .get(&id)
        .ok_or_else(|| ApiError::NotFound(format!("卡 {id}")))?];
    // 入边（来源）+ 出边（去向），端点缺失在建索引时已拒绝（OfficialData::build）。
    let mut relations = Vec::new();
    let resolve = |rid: &str, ty: &str, direction: &str| -> Option<RelationDto> {
        st.data.by_id.get(rid).map(|&i| RelationDto {
            relation_type: ty.to_owned(),
            direction: direction.to_owned(),
            card: CardDto::from(&st.data.cards[i]),
        })
    };
    for (rid, ty) in &card.from_relations {
        relations.extend(resolve(rid, ty, "来源"));
    }
    for (rid, ty) in &card.to_relations {
        relations.extend(resolve(rid, ty, "去向"));
    }
    Ok(Json(CardDetailResponse {
        card: CardDto::from(card),
        relations,
    }))
}
