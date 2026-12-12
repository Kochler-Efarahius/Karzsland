//! kz-api · 可选接口适配层（T06）
//!
//! 定位（决策 #21）：**HTTP 是可选适配器，不是系统骨架**。默认（GUI 模式）不启动任何
//! 网络监听；kz-app `serve` feature（决策 #58①，cargo feature 门控）+ `karzsland serve`
//! 子命令显式无头模式才起 axum（端口 `KARZS_PORT`，默认 8787，只绑 127.0.0.1）。
//!
//! - `/api/v1` REST：health / meta / stats / cards 列表·详情·随机（decks/settings 随 M3+）；
//! - utoipa 派生 OpenAPI（`/api/v1/openapi.json`）+ 本地 Swagger 页（`/swagger-ui`，离线资产）；
//! - 错误体统一 `{"error":{"code","message"}}`；Host 校验 + 8MB 请求体上限（桩定稿口径）；
//! - 线格式字段名 = 领域模型 snake_case（`card_type` 显式命名，不走 jsonl 的 `type`）；
//!   国家/稀有度/类别用中文标签（与 UI、筛选参数同词表）。
//!
//! 纪律：`run_serve` 永不弹窗（决策 #28），失败只走 stderr + 退出码；数据只读。

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    net::SocketAddr,
    path::Path,
    sync::Arc,
    time::Instant,
};

use axum::{
    extract::{DefaultBodyLimit, Path as AxPath, Query, State},
    http::{header::HOST, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_swagger_ui::SwaggerUi;

use kz_core::{
    error::KzError,
    filter::{
        nation_from_label, nation_label, rarity_from_label, rarity_label, sort_hits,
        CategoryFilter, FilterState, SortKey,
    },
    index::OfficialData,
    loader::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    },
    model::Card,
    random::{random_buildable_sample, Rng},
};

/// 共享 API 状态（`OfficialData` 不可变索引，Arc 只读共享）。
#[derive(Clone)]
pub struct ApiState {
    pub data: Arc<OfficialData>,
    /// counts.json `official_version`（数据侧维护，读失败 = "—"）。
    pub official_version: String,
}

// ── 错误体（桩定稿口径） ──────────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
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
    #[error("数据错误：{0}")]
    Data(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            ApiError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::Data(_) => (StatusCode::INTERNAL_SERVER_ERROR, "data_error"),
        };
        let body = ErrorBody {
            error: ErrorDetail {
                code: code.into(),
                message: self.to_string(),
            },
        };
        (status, Json(body)).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

// ── 响应 DTO（契约面，与领域模型解耦——模型演进不破契约） ─────────────

#[derive(Serialize, ToSchema)]
pub struct CardDto {
    pub id: String,
    pub name: String,
    pub official_name: String,
    pub english: String,
    /// 中文标签（苏联 / 德国 / …）。
    pub nation: String,
    pub cost: Option<u8>,
    pub action_cost: Option<u8>,
    pub attack: Option<u8>,
    pub defense: Option<u8>,
    /// 中文标签（金卡 / 银卡 / …）。
    pub rarity: String,
    /// 显式命名不走 jsonl 的 `type`（保留字）。
    pub card_type: String,
    pub series: String,
    /// 中文类别（官方 / 老兵 / 衍生物）。
    pub category: String,
    pub variant: String,
    /// 活跃 / 预备 / 衍生（数据原样）。
    pub pool: String,
    pub keywords: Vec<String>,
    pub triggers: Vec<String>,
    pub effects: Vec<String>,
    pub targets: Vec<String>,
    pub import_code: Option<String>,
    /// 正文平文本。
    pub text_flat: String,
    /// 卡图相对路径（data/ 内）。
    pub image_rel: String,
    /// 可构筑（仅官方卡，决策 #32/#33）。
    pub buildable: bool,
}

impl From<&Card> for CardDto {
    fn from(c: &Card) -> Self {
        Self {
            id: c.id.clone(),
            name: c.name.clone(),
            official_name: c.official_name.clone(),
            english: c.english.clone(),
            nation: nation_label(c.nation).into(),
            cost: c.cost,
            action_cost: c.action_cost,
            attack: c.attack,
            defense: c.defense,
            rarity: rarity_label(c.rarity).into(),
            card_type: c.card_type.clone(),
            series: c.series.clone(),
            category: match c.category {
                kz_core::model::Category::Official => "官方",
                kz_core::model::Category::Veteran => "老兵",
                kz_core::model::Category::Derivative => "衍生物",
            }
            .into(),
            variant: c.variant.clone(),
            pool: c.pool.clone(),
            keywords: c.keywords.clone(),
            triggers: c.triggers.clone(),
            effects: c.effects.clone(),
            targets: c.targets.clone(),
            import_code: c.import_code.clone(),
            text_flat: c.text_flat.clone(),
            image_rel: c.image_rel.clone(),
            buildable: c.buildable(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RelationDto {
    /// 老兵 / 衍生物 / 衍生（数据原样）。
    pub relation_type: String,
    /// `来源`（本卡由谁派生）/ `去向`（本卡派生出谁）。
    pub direction: String,
    pub card: CardDto,
}

#[derive(Serialize, ToSchema)]
pub struct HealthResponse {
    pub status: String,
}

#[derive(Serialize, ToSchema)]
pub struct CountsSchema {
    pub cards: usize,
    pub relations: usize,
    /// 可构筑官方卡数（决策 #32/#33）。
    pub buildable: usize,
}

#[derive(Serialize, ToSchema)]
pub struct MetaResponse {
    pub official_version: String,
    pub counts: CountsSchema,
    /// 国家 → 默认总部占位名（决策 #30：总部只是占位符，无 HQ 接口）。
    pub hq_defaults: BTreeMap<String, String>,
}

#[derive(Serialize, ToSchema)]
pub struct StatsResponse {
    pub by_nation: BTreeMap<String, usize>,
    pub by_rarity: BTreeMap<String, usize>,
    pub by_pool: BTreeMap<String, usize>,
    /// 费用桶（kz-core `cost_bucket`：12+ 并桶；衍生物无费用不计入）。
    pub by_cost_bucket: BTreeMap<String, usize>,
}

#[derive(Serialize, ToSchema)]
pub struct CardListResponse {
    /// 筛选命中总数（分页前）。
    pub total: usize,
    pub offset: usize,
    pub count: usize,
    pub items: Vec<CardDto>,
}

#[derive(Serialize, ToSchema)]
pub struct CardDetailResponse {
    pub card: CardDto,
    /// 入边 + 出边（卡牌库同源数据），无关系为空表。
    pub relations: Vec<RelationDto>,
}

#[derive(Serialize, ToSchema)]
pub struct RandomResponse {
    pub items: Vec<CardDto>,
}

// ── handlers ─────────────────────────────────────────────────────────

#[utoipa::path(get, path = "/api/v1/health", responses((status = 200, body = HealthResponse)))]
async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".into(),
    })
}

#[utoipa::path(get, path = "/api/v1/meta", responses((status = 200, body = MetaResponse)))]
async fn meta(State(st): State<ApiState>) -> Json<MetaResponse> {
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
async fn stats(State(st): State<ApiState>) -> Json<StatsResponse> {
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
async fn cards(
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
async fn random_cards(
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
async fn card_detail(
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

// ── OpenAPI / Swagger ────────────────────────────────────────────────

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Karzsland 卡兹大陆 API",
        version = "0.1",
        description = "本地只读接口。默认不监听任何端口（决策 #21）；`karzsland serve` 显式启动，仅绑 127.0.0.1。字段词表与卡牌库 UI 同源（中文标签）。"
    ),
    paths(health, meta, stats, cards, card_detail, random_cards),
    components(
        schemas(HealthResponse, MetaResponse, CountsSchema, StatsResponse, CardDto,
                RelationDto, CardListResponse, CardDetailResponse, RandomResponse,
                ErrorBody, ErrorDetail)
    ),
    tags((name = "cards", description = "官方卡查询（decks/settings 随 M3+ 各领域接入）"))
)]
struct ApiDoc;

// ── 装配 ─────────────────────────────────────────────────────────────

/// 纯 API Router（无 Host 校验、无日志——契约测试直连；`run_serve` 再包安全层）。
pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/meta", get(meta))
        .route("/api/v1/stats", get(stats))
        .route("/api/v1/cards", get(cards))
        .route("/api/v1/cards/random", get(random_cards))
        .route("/api/v1/cards/{id}", get(card_detail))
        // SwaggerUi `.url()` 同时注册 /api/v1/openapi.json 与 /swagger-ui 页（勿重复注册）。
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024)) // 桩定稿口径
        .with_state(state)
}

/// 数据加载（与 GUI 同源 `data/` 布局：官方导出_official/ 两件 + AI索引 hqs/counts）。
/// 布局即契约：打包后 `KARZS_DATA_DIR` 指向同一结构。
pub fn load_data(data_dir: &Path) -> Result<ApiState, KzError> {
    let open = |name: &str| -> Result<File, KzError> {
        File::open(data_dir.join(name)).map_err(|e| KzError::Data(format!("打开 {name}: {e}")))
    };
    let cards = load_official_from_reader(open("官方导出_official/cards.jsonl")?)?;
    let relations = load_relations_from_reader(open("官方导出_official/relations.jsonl")?)?;
    let hqs = load_hq_placeholders_from_reader(open("AI索引_ai-index/hqs.json")?)?;
    Ok(ApiState {
        data: Arc::new(OfficialData::build(cards, relations, hqs)?),
        official_version: read_official_version(data_dir),
    })
}

/// counts.json `official_version`（数据侧维护自动跟随，不写死；读失败 = "—"）。
fn read_official_version(data_dir: &Path) -> String {
    File::open(data_dir.join("AI索引_ai-index/counts.json"))
        .ok()
        .and_then(|f| serde_json::from_reader::<_, Value>(f).ok())
        .and_then(|v| {
            v.get("official_version")
                .and_then(|x| x.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "—".into())
}

/// Host 校验（防 DNS rebinding）：Host 必须是 127.0.0.1 / localhost（任意端口）。
async fn host_guard(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let ok = req
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .map(|h| h.starts_with("127.0.0.1") || h.starts_with("localhost"))
        .unwrap_or(false);
    if !ok {
        let body = ErrorBody {
            error: ErrorDetail {
                code: "forbidden".into(),
                message: "Host 不在允许列表（127.0.0.1/localhost）".into(),
            },
        };
        return (StatusCode::FORBIDDEN, Json(body)).into_response();
    }
    next.run(req).await
}

/// `karzsland serve` 入口（阻塞；自建 tokio 运行时）。永不弹窗（#28）：
/// 失败返回 Err 文本，由调用方 stderr + 退出码处理。
///
/// # Errors
/// 数据加载失败 / 端口绑定失败。
pub fn run_serve(data_dir: &Path, port: u16) -> Result<(), String> {
    let state = load_data(data_dir).map_err(|e| format!("数据加载失败：{e}"))?;
    println!(
        "[serve] 数据就绪：{} 卡 / {} 关系（官方库版本 {}）",
        state.data.cards.len(),
        state.data.relations.len(),
        state.official_version
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("tokio 运行时创建失败：{e}"))?;
    runtime.block_on(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| format!("绑定 {addr} 失败：{e}"))?;
        println!("[serve] 监听 http://{addr}/（接口 = /api/v1/*，文档 = /swagger-ui）");
        let app = router(state)
            .layer(axum::middleware::from_fn(request_log))
            .layer(axum::middleware::from_fn(host_guard));
        axum::serve(listener, app)
            .await
            .map_err(|e| format!("serve 中止：{e}"))
    })
}

/// 请求日志（stdout，serve 层专用）。
async fn request_log(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let start = Instant::now();
    let res = next.run(req).await;
    println!(
        "[serve] {} {} → {}（{:?}）",
        method,
        path,
        res.status().as_u16(),
        start.elapsed()
    );
    res
}
