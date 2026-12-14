//! kz-api · 可选接口适配层（T06）
//!
//! 定位（决策 #21）：**HTTP 是可选适配器，不是系统骨架**。默认（GUI 模式）不启动任何
//! 网络监听；kz-app `serve` feature（决策 #58①，cargo feature 门控）+ `karzsland serve`
//! 子命令显式无头模式才起 axum（端口 `KARZS_PORT`，默认 8787，只绑 127.0.0.1）。
//!
//! - `/api/v1` REST：health / meta / stats / cards 列表·详情·随机（第一册，T06）；
//!   decks 列表·新建·详情·改名·高亮·软删·加卡 + settings 读·写（第二册，T32——
//!   经 kz-store 读写用户库，加卡规则 / 设置校验 / 默认名称与界面同一份出口）；
//! - utoipa 派生 OpenAPI（`/api/v1/openapi.json`）+ 本地 Swagger 页（`/swagger-ui`，离线资产）；
//! - 错误体统一 `{"error":{"code","message"}}`；Host 校验 + 8MB 请求体上限（桩定稿口径）；
//! - 线格式字段名 = 领域模型 snake_case（`card_type` 显式命名，不走 jsonl 的 `type`）；
//!   国家/稀有度/类别用中文标签（与 UI、筛选参数同词表）。
//!
//! 纪律：`run_serve` 永不弹窗（决策 #28），失败只走 stderr + 退出码；官方数据 `data/` 只读，
//! 用户库只经 kz-store 的出口写。

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

use axum::{
    extract::{rejection::JsonRejection, DefaultBodyLimit, Path as AxPath, Query, State},
    http::{
        header::{CONTENT_DISPOSITION, CONTENT_TYPE, HOST},
        StatusCode,
    },
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use utoipa::{OpenApi, ToSchema};
use utoipa_swagger_ui::SwaggerUi;

use kz_core::{
    deckcode::{build_code, format_text, parse_text, DeckText},
    error::KzError,
    filter::{
        nation_from_label, nation_label, rarity_from_label, rarity_label, sort_hits,
        CategoryFilter, FilterState, SortKey,
    },
    index::OfficialData,
    loader::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    },
    model::{Card, Nation},
    random::{random_buildable_sample, Rng},
};
use kz_media::deck_image::{self as deck_img, DeckImageSpec, FontBytes, ImageSlot};

/// 用户库句柄（axum 多线程共享）：`Store` 是单连接句柄，一把互斥锁把接口线程的访问
/// 串行化；界面进程另开的连接由 SQLite（WAL + busy_timeout）串行。
pub type SharedStore = Arc<Mutex<kz_store::Store>>;

/// 共享 API 状态（`OfficialData` 不可变索引，Arc 只读共享；用户库可缺省）。
#[derive(Clone)]
pub struct ApiState {
    pub data: Arc<OfficialData>,
    /// counts.json `official_version`（数据侧维护，读失败 = "—"）。
    pub official_version: String,
    /// 用户库（第二册 decks / settings 用）。`None` = 只读装配，这些端点一律 503。
    pub store: Option<SharedStore>,
    /// 卡组图导出的静态资源（第三册）。`None` = 图片端点 503（只读装配 / 测试）。
    /// **必须 Arc**：`State<ApiState>` 每个请求 clone 一份（axum `FromRef for T: Clone`），
    /// 字体是 ~36MB 的 `Vec<u8>`，裸存会让每个请求 memcpy 一次。
    pub images: Option<Arc<ImageAssets>>,
}

/// 卡组图导出资源（T46）：卡图根 + 国家图标目录 + 字体。装配一次、请求间共享。
#[derive(Clone)]
pub struct ImageAssets {
    /// `data/卡牌图片_images`（卡 id → `image_rel` 拼在下面）。
    pub images_root: PathBuf,
    /// 国家图标目录（`{词干}_k.png`；词干映射 = kz-core [`Nation::icon_stem`]）。
    pub icon_dir: PathBuf,
    pub fonts: deck_img::FontSet,
}

impl ImageAssets {
    /// 从目录装配：字体走 kz-media 的来源链（系统微软雅黑 → 目录里的内嵌子集兜底，
    /// 决策 #95②）。`font_dir` 里需有 `SourceHanSansSC-{Regular,Medium}.subset.ttf`。
    ///
    /// # Errors
    /// 字体文件读不到。
    pub fn load(images_root: &Path, icon_dir: &Path, font_dir: &Path) -> Result<Self, String> {
        let read = |name: &str| {
            std::fs::read(font_dir.join(name)).map_err(|e| format!("读字体 {name} 失败：{e}"))
        };
        let regular = read("SourceHanSansSC-Regular.subset.ttf")?;
        let bold = read("SourceHanSansSC-Medium.subset.ttf")?;
        Ok(Self {
            images_root: images_root.to_owned(),
            icon_dir: icon_dir.to_owned(),
            fonts: deck_img::resolve_fonts(None, &regular, &bold),
        })
    }
}

impl ApiState {
    /// 接上用户库（第二册端点用）：走 kz-store 启动入口——滚动安全副本 + 坏库自愈
    /// （决策 #22，与界面同一份纪律）。
    ///
    /// 返回 `(接好库的状态, 恢复所用安全副本的路径)`；后者为 `Some` = 这次是从副本恢复的，
    /// 由调用方负责告知（GUI 是 toast，serve 是 stdout）。
    ///
    /// # Errors
    /// 用户库打不开且没有副本可恢复。
    pub fn with_user_db(
        mut self,
        db_path: &Path,
        backups_dir: &Path,
    ) -> Result<(Self, Option<PathBuf>), String> {
        let report = kz_store::open_user_db(db_path, backups_dir)
            .map_err(|e| format!("用户库打开失败：{e}"))?;
        self.store = Some(Arc::new(Mutex::new(report.store)));
        Ok((self, report.recovered_from))
    }

    /// 接上卡组图导出资源（第三册图片端点用）；不调 = 图片端点 503。
    #[must_use]
    pub fn with_image_assets(mut self, assets: ImageAssets) -> Self {
        self.images = Some(Arc::new(assets));
        self
    }
}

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

type ApiResult<T> = Result<Json<T>, ApiError>;
/// 带自定义成功状态码的响应（201 等）。
type ApiStatusResult<T> = Result<(StatusCode, Json<T>), ApiError>;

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

// ── 第二册：卡组 / 设置（T32）────────────────────────────────────────────
// 全部经 kz-store 的出口读写（加卡规则、设置校验、默认名称、软删与界面同一份）。
// 处理函数里没有 await：锁随语句结束即放，不跨任何挂起点。

const LOCK_POISONED: &str = "用户库互斥锁中毒（曾有处理线程持锁 panic）";

/// 在用户库锁内执行一段读写（没接库 = 503；锁中毒 = 500）。
fn with_store<T>(
    st: &ApiState,
    f: impl FnOnce(&mut kz_store::Store) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    let store = st.store.clone().ok_or(ApiError::StoreUnavailable)?;
    let mut guard = store
        .lock()
        .map_err(|_| ApiError::Store(LOCK_POISONED.into()))?;
    f(&mut guard)
}

/// JSON 请求体 → 值。axum 默认的拒绝响应是纯文本，这里折成统一错误体：
/// Content-Type 不是 application/json = 415；其余（语法错 / 形状不符 / 读体失败）= 400。
fn json_body<T: DeserializeOwned>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(v)| v).map_err(|e| match &e {
        JsonRejection::MissingJsonContentType(_) => ApiError::UnsupportedMediaType,
        JsonRejection::JsonSyntaxError(_) => {
            ApiError::BadRequest(format!("请求体不是合法 JSON（{}）", e.body_text()))
        }
        _ => ApiError::BadRequest(format!("请求体不符合接口形状（{}）", e.body_text())),
    })
}

#[derive(Serialize, ToSchema)]
pub struct DeckCardDto {
    pub card_id: String,
    pub count: u8,
}

/// 卡组对象（第二册：列表项 = 详情，只有这一种形状）。
#[derive(Serialize, ToSchema)]
pub struct DeckDto {
    pub id: String,
    pub name: String,
    /// `official`；DIY 卡组随 M9。
    pub mode: String,
    pub main_nation: String,
    pub ally_nation: String,
    /// 自定义总部占位名；null = `GET /meta` 的 `hq_defaults[main_nation]`。
    pub hq_name: Option<String>,
    pub cover_card_id: Option<String>,
    pub highlighted: bool,
    /// 自定义上限；null = 规则默认（主 39 / 盟 12 / 盟国禁金）。
    pub main_cap: Option<u16>,
    pub ally_cap: Option<u16>,
    pub ally_gold_allowed: Option<bool>,
    /// 卡表总张数（不含总部占位）。
    pub total: u16,
    /// 卡 id → 张数，按卡 id 排序。
    pub cards: Vec<DeckCardDto>,
    /// kz-core `validate_deck` 的中文违规说明；空数组 = 合规。
    pub violations: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn deck_dto(deck: &kz_core::Deck, data: &OfficialData) -> DeckDto {
    DeckDto {
        id: deck.id.clone(),
        name: deck.name.clone(),
        mode: deck.mode.clone(),
        main_nation: nation_label(deck.main_nation).into(),
        ally_nation: nation_label(deck.ally_nation).into(),
        hq_name: deck.hq_name.clone(),
        cover_card_id: deck.cover_card_id.clone(),
        highlighted: deck.highlighted,
        main_cap: deck.main_cap,
        ally_cap: deck.ally_cap,
        ally_gold_allowed: deck.ally_gold_allowed,
        total: deck.total_count(),
        cards: deck
            .cards
            .iter()
            .map(|(card_id, &count)| DeckCardDto {
                card_id: card_id.clone(),
                count,
            })
            .collect(),
        violations: kz_core::deck::validate_deck(deck, data)
            .iter()
            .map(ToString::to_string)
            .collect(),
        created_at: deck.created_at.clone(),
        updated_at: deck.updated_at.clone(),
    }
}

/// 新建的官方卡组（与界面新建同一组初值：官方模式，无总部 / 封面 / 自定义上限）。
fn fresh_deck(name: String, main: Nation, ally: Nation, now: &str) -> kz_core::Deck {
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

#[derive(Serialize, ToSchema)]
pub struct DeckListResponse {
    pub total: usize,
    pub items: Vec<DeckDto>,
}

// 请求体一律 deny_unknown_fields：字段名打错 = 400，不静默当成「没给」。

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDeckRequest {
    /// 中文国名。
    pub main_nation: String,
    /// 中文国名；不能与主国相同。
    pub ally_nation: String,
    /// 卡组名；缺省 = 自动编号「{主国}卡组 N」。
    pub name: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDeckRequest {
    /// 新名字（去掉首尾空白后不能为空）；省略 = 不改。
    pub name: Option<String>,
    /// 是否高亮（置顶）；省略 = 不改。
    pub highlighted: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCardRequest {
    /// 官方卡 id（= 卡图文件名去扩展名）。
    pub card_id: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingValueRequest {
    /// 新值，形状按键而定（布尔 / 整数 / 字符串 / null / 数组 / 对象）。
    #[schema(value_type = Object)]
    pub value: Value,
}

/// 全部设置：键 → 值（kz-core 键表的键都在，缺省值补齐）。
#[derive(Serialize, ToSchema)]
pub struct SettingsResponse {
    #[schema(value_type = HashMap<String, Object>)]
    pub settings: serde_json::Map<String, Value>,
}

#[derive(Serialize, ToSchema)]
pub struct SettingDto {
    pub key: String,
    #[schema(value_type = Object)]
    pub value: Value,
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
    get, path = "/api/v1/decks", tag = "decks",
    responses((status = 200, body = DeckListResponse), (status = 503, body = ErrorBody))
)]
async fn decks_list(State(st): State<ApiState>) -> ApiResult<DeckListResponse> {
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
async fn decks_create(
    State(st): State<ApiState>,
    body: Result<Json<CreateDeckRequest>, JsonRejection>,
) -> ApiStatusResult<DeckDto> {
    let req = json_body(body)?;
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
            None => store.deck_next_default_name(main)?,
        };
        let deck = fresh_deck(name, main, ally, &kz_store::now_iso());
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
async fn decks_detail(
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
async fn decks_update(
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
async fn decks_delete(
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
async fn decks_add_card(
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

#[utoipa::path(
    get, path = "/api/v1/settings", tag = "settings",
    responses((status = 200, body = SettingsResponse), (status = 503, body = ErrorBody))
)]
async fn settings_list(State(st): State<ApiState>) -> ApiResult<SettingsResponse> {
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
async fn settings_get(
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
async fn settings_put(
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

// ── 第三册（T46）：导入 / 导出（码 / 文本 / 图片） ─────────────────────

/// 导入请求：卡组码或文本卡表（自动识别——文本里的 `%%` 行按卡组码补充）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    /// 卡组码（`%%…`）或文本卡表全文。
    pub content: String,
}

/// 导出查询：`format` ∈ `code`（缺省）/ `text` / `image`。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportQuery {
    pub format: Option<String>,
}

/// 码 / 文本导出的 JSON 形态（图片直接回 `image/png` 字节）。
#[derive(Serialize, ToSchema)]
pub struct ExportDto {
    /// `code` / `text`。
    pub format: String,
    pub content: String,
}

/// 导入内容长度上限（字符；旧版同口径 200000）。
const IMPORT_MAX_CHARS: usize = 200_000;

#[utoipa::path(
    post, path = "/api/v1/decks/import", tag = "export",
    request_body = ImportRequest,
    responses(
        (status = 201, body = DeckDto),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
async fn decks_import(
    State(st): State<ApiState>,
    body: Result<Json<ImportRequest>, JsonRejection>,
) -> ApiStatusResult<DeckDto> {
    let req = json_body(body)?;
    let content = req.content.trim();
    if content.is_empty() {
        return Err(ApiError::BadRequest("content 不能为空".into()));
    }
    if content.chars().count() > IMPORT_MAX_CHARS {
        return Err(ApiError::BadRequest(format!(
            "导入内容过长（超过 {IMPORT_MAX_CHARS} 字符）"
        )));
    }
    let parsed = parse_text(content, &st.data);
    if !parsed.errors.is_empty() {
        let details: Vec<String> = parsed.errors.iter().map(ToString::to_string).collect();
        return Err(ApiError::ImportRejected(details));
    }
    let (Some(main), Some(ally)) = (parsed.main_nation, parsed.ally_nation) else {
        // 防御：解析无错时必有主/盟国（缺 = MissingNation 错误）。
        return Err(ApiError::BadRequest("缺少主国或盟国信息".into()));
    };
    // HQ 只在文本明确写了才落库；码导入保持 `null`（= 跟随主国默认总部，与契约一致）。
    let cards: std::collections::BTreeMap<String, u8> = parsed.cards.into_iter().collect();
    let deck = with_store(&st, |store| {
        // 名称行（决策 #95① 导出会写）：1–100 字就用，否则走自动编号。
        let name = match parsed.name.as_deref().map(str::trim) {
            Some(raw) if !raw.is_empty() && raw.chars().count() <= 100 => raw.to_owned(),
            _ => store.deck_next_default_name(main)?,
        };
        let mut deck = fresh_deck(name, main, ally, &kz_store::now_iso());
        deck.hq_name = parsed.hq_name.clone();
        // 导入不是后门：逐张过 kz-core 的加卡判定（与界面加卡同一套 39/盟 12/同名/可构筑），
        // 违规整份拒绝并逐行说明。不做这步的话，一段文本能落库出几百张的卡组，
        // 再让 `total_count`（u16）溢出、导出/卡组图各走各样。
        let mut problems: Vec<String> = Vec::new();
        for (code, &n) in &cards {
            let Some(card) = st.data.card(code) else {
                problems.push(format!("{code}: 未知卡码"));
                continue;
            };
            for _ in 0..n {
                if let Err(why) =
                    kz_core::deck::can_add(card, &deck, &st.data, deck.card_count(code))
                {
                    problems.push(format!("{}（{code}）: {why}", card.name));
                    break;
                }
                deck.add_card(code, 1);
            }
        }
        if !problems.is_empty() {
            return Err(ApiError::ImportRejected(problems));
        }
        store.deck_insert(&deck)?;
        Ok(deck)
    })?;
    Ok((StatusCode::CREATED, Json(deck_dto(&deck, &st.data))))
}

#[utoipa::path(
    get, path = "/api/v1/decks/{id}/export", tag = "export",
    params(
        ("id" = String, Path, description = "卡组 id"),
        ("format" = Option<String>, Query, description = "code（缺省）/ text / image"),
    ),
    responses(
        (status = 200, description = "code/text = ExportDto；image = image/png 字节",
         body = ExportDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
async fn decks_export(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    Query(q): Query<ExportQuery>,
) -> Result<Response, ApiError> {
    let deck = with_store(&st, |store| {
        store
            .deck_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {id}")))
    })?;
    let format = q.format.as_deref().unwrap_or("code");
    let entries = kz_core::deck::ordered_entries(&deck, &st.data);
    let hq = deck
        .hq_name
        .clone()
        .or_else(|| st.data.hq_default(deck.main_nation).map(str::to_owned));
    match format {
        "code" => {
            let code = build_code(deck.main_nation, deck.ally_nation, &entries, &st.data)
                .map_err(|e| ApiError::Rule(format!("卡组码生成失败：{e}")))?;
            Ok(Json(ExportDto {
                format: "code".into(),
                content: code,
            })
            .into_response())
        }
        "text" => {
            let text = format_text(
                &DeckText {
                    name: &deck.name,
                    main: deck.main_nation,
                    ally: deck.ally_nation,
                    hq_name: hq.as_deref(),
                    cards: &entries,
                },
                &st.data,
            );
            Ok(Json(ExportDto {
                format: "text".into(),
                content: text,
            })
            .into_response())
        }
        "image" => {
            let assets = st.images.clone().ok_or(ApiError::ImageUnavailable)?;
            let data = st.data.clone();
            let name = deck.name.clone();
            let png = tokio::task::spawn_blocking(move || render_deck_png(&deck, &data, &assets))
                .await
                .map_err(|e| ApiError::Data(format!("卡组图渲染线程失败：{e}")))??;
            let date = kz_store::now_iso();
            let file = deck_img::image_file_name(&name, &date[..10.min(date.len())]);
            Ok(png_response(png, &file))
        }
        other => Err(ApiError::BadRequest(format!(
            "format 只支持 code / text / image（收到「{other}」）"
        ))),
    }
}

/// 卡组 → PNG 字节：core 规划 40 格，这里拼图片/图标路径并交给 kz-media 合成。
fn render_deck_png(
    deck: &kz_core::Deck,
    data: &OfficialData,
    assets: &ImageAssets,
) -> Result<Vec<u8>, ApiError> {
    let core_slots = kz_core::deck_image::deck_image_slots(deck, data);
    let owned: Vec<(Option<PathBuf>, Option<PathBuf>)> = core_slots
        .iter()
        .map(|s| match s {
            kz_core::DeckImageSlot::Card(id) => {
                let card = data.card(id);
                // 未知卡码（DIY / 脏数据）：图标回落主国（M9 接 DIY 库后换）。
                let nation = card.map(|c| c.nation).unwrap_or(deck.main_nation);
                (
                    card.map(|c| assets.images_root.join(&c.image_rel)),
                    icon_path(assets, nation),
                )
            }
            kz_core::DeckImageSlot::Hq { nation, .. }
            | kz_core::DeckImageSlot::Blank { nation } => (None, icon_path(assets, *nation)),
        })
        .collect();
    let slots: Vec<ImageSlot<'_>> = core_slots
        .iter()
        .zip(&owned)
        .map(|(s, (image, icon))| match s {
            kz_core::DeckImageSlot::Card(_) => ImageSlot::Card {
                image: image.as_deref(),
                icon: icon.as_deref(),
            },
            kz_core::DeckImageSlot::Hq { label, .. } => ImageSlot::Frame {
                icon: icon.as_deref(),
                label,
            },
            kz_core::DeckImageSlot::Blank { .. } => ImageSlot::Frame {
                icon: icon.as_deref(),
                label: "",
            },
        })
        .collect();
    let entries = kz_core::deck::ordered_entries(deck, data);
    let code = build_code(deck.main_nation, deck.ally_nation, &entries, data).unwrap_or_default();
    let subtitle = kz_core::nation_line(deck.main_nation, deck.ally_nation, false);
    let spec = DeckImageSpec {
        title: &deck.name,
        subtitle: &subtitle,
        code: &code,
        slots: &slots,
    };
    deck_img::render_png(
        &spec,
        &FontBytes {
            regular: &assets.fonts.regular,
            bold: &assets.fonts.bold,
        },
    )
    .map_err(|e| ApiError::Data(format!("卡组图渲染失败：{e}")))
}

/// 国家图标路径（`{词干}_k.png` → `_w` → 无后缀，旧版同序）。
fn icon_path(assets: &ImageAssets, nation: Nation) -> Option<PathBuf> {
    let stem = nation.icon_stem()?;
    ["_k", "_w", ""]
        .iter()
        .map(|s| assets.icon_dir.join(format!("{stem}{s}.png")))
        .find(|p| p.is_file())
}

/// PNG 响应：`Content-Type: image/png` + RFC 6266 文件名（中文走 `filename*`）。
fn png_response(bytes: Vec<u8>, file_name: &str) -> Response {
    let mut res = Response::new(axum::body::Body::from(bytes));
    res.headers_mut()
        .insert(CONTENT_TYPE, "image/png".parse().expect("静态头"));
    // ASCII 兜底名 + RFC 5987 百分号编码的 UTF-8 名（中文卡组名）。
    let ascii: String = if file_name.is_ascii() {
        file_name.to_owned()
    } else {
        "deck.png".to_owned()
    };
    let encoded = percent_encode(file_name);
    let cd = format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}");
    res.headers_mut().insert(
        CONTENT_DISPOSITION,
        cd.parse().expect("文件名已编码为 ASCII"),
    );
    res
}

/// RFC 5987 百分号编码（非 unreserved 字节一律 `%XX`）。
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ── OpenAPI / Swagger ────────────────────────────────────────────────

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Karzsland 卡兹大陆 API",
        version = "0.1",
        description = "本地接口（可选适配器）。第一册（基础与卡牌）只读；第二册（卡组与设置）经 kz-store 读写用户库，规则与界面同一份。默认不监听任何端口（决策 #21）；`karzsland serve` 显式启动，仅绑 127.0.0.1。字段词表与卡牌库 UI 同源（中文标签）。"
    ),
    paths(
        health, meta, stats, cards, card_detail, random_cards,
        decks_list, decks_create, decks_detail, decks_update, decks_delete, decks_add_card,
        decks_import, decks_export,
        settings_list, settings_get, settings_put
    ),
    components(
        schemas(HealthResponse, MetaResponse, CountsSchema, StatsResponse, CardDto,
                RelationDto, CardListResponse, CardDetailResponse, RandomResponse,
                ErrorBody, ErrorDetail,
                DeckCardDto, DeckDto, DeckListResponse, CreateDeckRequest, UpdateDeckRequest,
                AddCardRequest, SettingValueRequest, SettingsResponse, SettingDto,
                ImportRequest, ExportQuery, ExportDto)
    ),
    tags(
        (name = "cards", description = "官方卡查询（第一册，只读）"),
        (name = "decks", description = "卡组：列表 / 新建 / 详情 / 改名 / 高亮 / 软删 / 加卡（第二册）"),
        (name = "settings", description = "设置：读 / 整键覆盖（第二册）"),
        (name = "export", description = "导入 / 导出：卡组码、文本卡表、卡组图 PNG（第三册）")
    )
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
        // 第二册（T32）：decks / settings。
        .route("/api/v1/decks", get(decks_list).post(decks_create))
        // 第三册（T46）：导入 + 导出（code / text / image）。
        .route("/api/v1/decks/import", post(decks_import))
        .route("/api/v1/decks/{id}/export", get(decks_export))
        .route(
            "/api/v1/decks/{id}",
            get(decks_detail).patch(decks_update).delete(decks_delete),
        )
        .route("/api/v1/decks/{id}/cards", post(decks_add_card))
        .route("/api/v1/settings", get(settings_list))
        .route(
            "/api/v1/settings/{key}",
            get(settings_get).put(settings_put),
        )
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
        store: None,
        images: None,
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

/// Host 白名单判定（防 DNS rebinding）：**去端口后精确相等**。
/// `starts_with("localhost")` 会放过 `localhost.evil.com` / `127.0.0.1.attacker.net`——
/// 那正是这段校验要防的：攻击者域名解析到 127.0.0.1 后就能改 user.db。
fn host_allowed(header: &str) -> bool {
    let host = match header.rsplit_once(':') {
        // 只剥真端口：`[::1]:8080` 的 `:1` 在括号内，`[::1]` 整体是 host。
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => header,
    };
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Host 校验中间件（只挂在 `run_serve`，`router` 本体不带——接口契约测试直连）。
async fn host_guard(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let ok = req
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(host_allowed);
    if !ok {
        let body = ErrorBody {
            error: ErrorDetail {
                code: "forbidden".into(),
                message: "Host 不在允许列表（127.0.0.1/localhost）".into(),
                details: Vec::new(),
            },
        };
        return (StatusCode::FORBIDDEN, Json(body)).into_response();
    }
    next.run(req).await
}

/// `karzsland serve` 入口（阻塞；自建 tokio 运行时）。永不弹窗（#28）：
/// 失败返回 Err 文本，由调用方 stderr + 退出码处理。
///
/// serve 的静态资源目录（第三册卡组图导出用；`kz-app` 的 bin 负责给）。
pub struct ServeAssets<'a> {
    pub icon_dir: &'a Path,
    pub font_dir: &'a Path,
}

/// `data_dir` = 官方数据根（只读）；`user_dir` = 用户数据根（里面的 `user.db` / `backups/`，
/// 与界面同一个文件——第二册端点读写它，由 SQLite 串行）。
///
/// # Errors
/// 数据加载失败 / 用户库打不开且无副本可恢复 / 卡组图资源读不到 / 端口绑定失败。
pub fn run_serve(
    data_dir: &Path,
    user_dir: &Path,
    port: u16,
    assets: ServeAssets<'_>,
) -> Result<(), String> {
    let images = ImageAssets::load(
        &data_dir.join("卡牌图片_images"),
        assets.icon_dir,
        assets.font_dir,
    )?;
    let (state, recovered_from) = load_data(data_dir)
        .map_err(|e| format!("数据加载失败：{e}"))?
        .with_user_db(&user_dir.join("user.db"), &user_dir.join("backups"))?;
    let state = state.with_image_assets(images);
    println!(
        "[serve] 数据就绪：{} 卡 / {} 关系（官方库版本 {}）",
        state.data.cards.len(),
        state.data.relations.len(),
        state.official_version
    );
    println!(
        "[serve] 用户库 = {}（KARZS_USER_DIR 可改根）",
        user_dir.join("user.db").display()
    );
    if let Some(from) = &recovered_from {
        println!("[serve] 用户库已从安全副本恢复：{}", from.display());
    }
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

#[cfg(test)]
mod tests {
    use super::host_allowed;

    /// Host 校验必须是「去端口后精确相等」：前缀匹配会放过 rebinding 用的恶意域名。
    #[test]
    fn host_allowlist_is_exact_after_port() {
        for ok in [
            "127.0.0.1",
            "127.0.0.1:8080",
            "localhost",
            "localhost:3000",
            "[::1]",
            "[::1]:8080",
        ] {
            assert!(host_allowed(ok), "{ok} 应放行");
        }
        for bad in [
            "localhost.evil.com",
            "localhost.evil.com:80",
            "127.0.0.1.attacker.net",
            "127.0.0.1.attacker.net:80",
            "example.com",
            "",
        ] {
            assert!(!host_allowed(bad), "{bad} 应拒绝");
        }
    }
}
