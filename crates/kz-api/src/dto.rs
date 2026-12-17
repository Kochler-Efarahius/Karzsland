//! 契约 DTO（与领域模型解耦——模型演进不破契约）与领域 → DTO 转换。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use kz_core::{
    filter::{nation_label, rarity_label},
    index::OfficialData,
    model::Card,
};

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

pub(crate) fn deck_dto(deck: &kz_core::Deck, data: &OfficialData) -> DeckDto {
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
    /// 卡组名；缺省 = 自动编号（官方「{主国}卡组 N」/ DIY「{主国}DIY卡组 N」，与
    /// 界面新建同一套 store 规则）。
    pub name: Option<String>,
    /// `official`（缺省）/ `diy`（T82b 对齐，旧库 `create_deck` 同参数）；其他值 = 400。
    pub mode: Option<String>,
    /// 自定义主国上限（仅 `mode=diy` 生效，缺省 = kz-core 规则默认 28）；官方模式
    /// 恒忽略存 None（#30 固定规则）。0..=40 之外夹取（旧库 decks.py:321 同口径）。
    pub main_cap: Option<u16>,
    /// 自定义盟国上限（仅 `mode=diy` 生效，缺省 = 规则默认 12）；官方模式忽略。
    pub ally_cap: Option<u16>,
    /// 盟国金卡放行（仅 `mode=diy` 生效，缺省 = 禁）；官方模式忽略。
    pub ally_gold_allowed: Option<bool>,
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

// ── 第 4 册（T52）：克隆 / 封面 / 回收站 / 包 / 卡组统计 ─────────────────

/// PUT /decks/{id}/cover 请求体（#102：直接覆盖，无确认分支）。
#[derive(Deserialize, ToSchema)]
pub struct CoverRequest {
    pub card_id: String,
}

/// 回收站条目（T50 `TrashEntry` 的契约面；T61 起含白板、T81 起 DIY 卡——统一回收站）。
#[derive(Serialize, ToSchema)]
pub struct TrashEntryDto {
    pub id: String,
    /// `deck`（卡组）/ `board`（白板）/ `diy`（DIY 卡，第 7 册起）。
    pub kind: String,
    pub name: String,
    pub deleted_at: String,
}

#[derive(Serialize, ToSchema)]
pub struct TrashListResponse {
    pub total: usize,
    pub items: Vec<TrashEntryDto>,
}

/// 恢复 / 彻底删除的共同回体（动作语义由端点区分，形状一致）。
#[derive(Serialize, ToSchema)]
pub struct TrashActionResponse {
    pub id: String,
    pub name: String,
}

/// 包导入报告（`kz_store::ImportReport` 的契约面，不含库句柄细节）。
#[derive(Serialize, ToSchema)]
pub struct ImportReportDto {
    pub imported: usize,
    pub decks: Vec<ImportedDeckDto>,
    pub skipped: Vec<PackSkippedDto>,
    pub errors: Vec<PackSkippedDto>,
    /// 本次导入前安全副本的路径；null = 备份失败（不阻断导入）。
    pub backup: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ImportedDeckDto {
    pub id: String,
    pub name: String,
    pub card_count: u16,
}

#[derive(Serialize, ToSchema)]
pub struct PackSkippedDto {
    pub name: Option<String>,
    pub reason: String,
}

/// 卡组库统计（GET /decks/stats）：mode 字面口径（official / diy——与 DeckDto.mode
/// 同源；内容违规但 mode=official 的卡组计入 official，#91 分类是视图层概念）。
#[derive(Serialize, ToSchema)]
pub struct DeckStatsResponse {
    pub total: usize,
    pub official: usize,
    pub diy: usize,
    pub highlighted: usize,
    pub by_main_nation: BTreeMap<String, usize>,
}

// ── 第 5 册（T61）：测评白板 ─────────────────────────────────────────────

/// 白板对象（第 5 册：列表项 = 详情，只有这一种形状——第二册卡组同惯例）。
#[derive(Serialize, ToSchema)]
pub struct BoardDto {
    pub id: String,
    pub title: String,
    /// 标签栏顺序（升序）。
    pub sort_order: i64,
    /// 画布对象数（`data.objects` 长度）。
    pub object_count: usize,
    /// 画布内容原样（kz-core `BoardData`：`version` 必填 + `objects` 八类对象，
    /// 内部 tag `kind`；字段演进随 kz-core 版本迁移，契约面不锁定内部字段）。
    #[schema(value_type = Object)]
    pub data: Value,
    pub created_at: String,
    pub updated_at: String,
}

pub(crate) fn board_dto(b: &kz_core::Board) -> BoardDto {
    BoardDto {
        id: b.id.clone(),
        title: b.title.clone(),
        sort_order: b.sort_order,
        object_count: b.data.objects.len(),
        // BoardData 序列化无失败路径（无非字符串键映射）；防御式回落 Null 不 panic。
        data: serde_json::to_value(&b.data).unwrap_or(Value::Null),
        created_at: b.created_at.clone(),
        updated_at: b.updated_at.clone(),
    }
}

#[derive(Serialize, ToSchema)]
pub struct BoardListResponse {
    pub total: usize,
    pub items: Vec<BoardDto>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBoardRequest {
    /// 板标题；缺省 = 自动编号「测评白板 N」（与界面新建同一规则）。
    pub title: Option<String>,
}

/// PUT /boards/{id} 请求体 = 全量保存（界面自动保存 / 改名的同一出口 kz-store
/// `board_update`）：标题 + 画布内容整存整取。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PutBoardRequest {
    /// 板标题（去掉首尾空白后不能为空）。
    pub title: String,
    /// 画布内容全量（`BoardData` 形状：`version` 缺失 = 400）。
    #[schema(value_type = Object)]
    pub data: Value,
}

/// 画布坐标点（画布逻辑像素，原点 = 画布左上）。
#[derive(Serialize, Deserialize, ToSchema)]
pub struct PtDto {
    pub x: f32,
    pub y: f32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddBoardCardRequest {
    /// 官方卡 id（= 卡图文件名去扩展名）。
    pub card_id: String,
    /// 落点；缺省 = 原点 (0,0)。
    pub pos: Option<PtDto>,
    /// 旋转角（度）；缺省 0。
    pub rotation: Option<f32>,
}

/// 白板图片资产登记回体（POST /boards/{id}/assets）。
#[derive(Serialize, ToSchema)]
pub struct BoardAssetDto {
    /// 内容 sha256（hex 小写；文件 = `images/<boardId>/<sha256>.<ext>`）。
    pub sha256: String,
    /// 内容嗅探出的扩展名（png / jpg / webp）。
    pub ext: String,
    pub byte_len: i64,
    /// true = 本次新登记 board_assets 行；false = 板内已有同内容（幂等落盘，旧版
    /// `upload_asset` 去重同口径）。
    pub new_entry: bool,
}

// ── 第 6 册（T71）：数据分析 compute / cancel / state ─────────────────────

/// 分析参数（第 6 册契约面 = kz-core `ComputeParams` 的可选面；全部可省，
/// 省略 = 引擎缺省）。`strategy` ∈ `none|old|new`、`primary` ∈ `first|second`
/// （kz-core 键名）；未知字段 = 400。**与界面存档同一形状**（`analysis_states.
/// params_json` 的 `params` 段字段名同表——GUI 与 HTTP 写同一份 JSON）。
/// 序列化跳过 None（state 存档里不出 null 键——界面 `serde(default)` 读侧即
/// 缺省补齐）。未知字段 = 400（第二册「字段名打错不静默」同纪律）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisParamsDto {
    /// 牌组总张数覆盖（缺省 = 卡表张数 + 总部 1）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m: Option<u32>,
    /// 先手手牌数（缺省 4）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x_s: Option<u32>,
    /// 后手手牌数（缺省 5）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h_s: Option<u32>,
    /// 每回合抽牌 k（缺省 1）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k: Option<u32>,
    /// 调度后额外抽 b（缺省 0）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<u32>,
    /// 分位点 q（缺省 0.9）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<f64>,
    /// 关键回合 t*（缺省 4）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tstar: Option<u32>,
    /// 回合游标 t（缺省 1）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<u32>,
    /// 窗口起 t1（缺省 2）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t1: Option<u32>,
    /// 窗口止 t2（缺省 5）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t2: Option<u32>,
    /// 调度策略：`none` / `old` / `new`（缺省 new）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
    /// 主口径先后手：`first` / `second`（缺省 first；两手恒全算）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    /// 启用检索（缺省 false）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retrieval_enabled: Option<bool>,
    /// 检索回合 t_s（缺省 3）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<u32>,
    /// 检索种类 j（目标下标，缺省 0）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub j: Option<u32>,
    /// 启用多路线（缺省 false）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes_enabled: Option<bool>,
    /// 路线配额（每条 = 各目标种的 c 向量；硬上限 6 条）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes: Option<Vec<Vec<u32>>>,
}

/// 单个目标卡牌（compute 请求 / state 存档共用形状）。`card_id` = 卡表键
/// （= `DeckDto.cards[].card_id` 同域，即卡组码）；y / c 可省——缺省 = 卡组内
/// 张数 / 1（与界面播种同口径；state 存档里落的是补齐后的具体值，不出 null）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisTargetDto {
    pub card_id: String,
    /// 卡组内张数 y（缺省 = 卡表张数）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<u32>,
    /// 阈值 c（缺省 1；引擎按 [1, y] 钳制并写 warnings）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c: Option<u32>,
}

/// POST /analysis/compute 请求体：卡组 + 目标牌 + 可选参数。
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ComputeRequest {
    /// 卡组 id（必须存在且未删除）。
    pub deck_id: String,
    /// 目标卡牌（可为空——引擎返回 `请先点选目标卡牌`，任务落 failed）。
    pub targets: Vec<AnalysisTargetDto>,
    /// 引擎参数（省略 = 全缺省）。
    pub params: Option<AnalysisParamsDto>,
}

/// 任务受理回体（compute 202 / cancel 200）。
#[derive(Debug, Serialize, ToSchema)]
pub struct TaskDto {
    pub task_id: u64,
    /// `running`（compute 受理）/ `cancelled` / `done` / `failed`（cancel 回
    /// 当前实况——已终结的任务不可取消）。
    pub status: String,
}

/// GET /analysis/tasks/{task_id} 回体：轮询任务状态；done 时带结果与耗时。
#[derive(Debug, Serialize, ToSchema)]
pub struct TaskStatusDto {
    pub task_id: u64,
    /// `running` / `done` / `failed` / `cancelled`。
    pub status: String,
    /// 算完才有：工作线程计时（毫秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<f64>,
    /// done 才有：compute 输出（`params` 钳制回显 / `kpi` / `series` 双口径全量 +
    /// `warnings`；键名见接口契约第 6 册）。
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Object)]
    pub result: Option<Value>,
    /// failed 才有：引擎拒算原因（中文）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// POST /analysis/cancel 请求体。
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelRequest {
    pub task_id: u64,
}

/// PUT /analysis/state/{deck_id} 请求体 = 界面存档同形（`analysis_states.
/// params_json` 原样）：params 必填（形状 = [`AnalysisParamsDto`]），targets /
/// routes_n / version 可省（与界面默认播种等价的最小存档）。version 只收 1。
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PutStateRequest {
    pub version: Option<u32>,
    pub params: AnalysisParamsDto,
    #[serde(default)]
    pub targets: Vec<AnalysisTargetDto>,
    /// 路线数（1–6；缺省 1）。
    pub routes_n: Option<u32>,
}

/// 分析状态（GET/PUT /analysis/state/{deck_id} 回体）：`state` = 存档 JSON 原样
/// （契约面不锁内部字段——boards `data` 同口径），`updated_at` = 最后保存时刻。
#[derive(Debug, Serialize, ToSchema)]
pub struct AnalysisStateDto {
    pub deck_id: String,
    #[schema(value_type = Object)]
    pub state: Value,
    pub updated_at: String,
}

// ── 第 7 册（T81）：DIY 卡 / 发号 / 版本 / 模板 / 包 / meta ───────────────

/// DIY 卡对象（第 7 册契约面 = kz-core `DiyCardFull` 的 serde 序列化原样：camelCase、
/// `type` 显式命名、`imagePath`/`typeImagePath`/`cornerImagePath` 三个路径字段、
/// 版式字段 flatten 平铺；字段演进随 kz-core 版本迁移，契约面不锁内部字段——
/// boards `data` 同口径）。`version` / `created_at` / `updated_at` / 缩略图为
/// store 管理字段（serde skip），不在契约面——时间戳走版本历史端点。
#[derive(Serialize, ToSchema)]
pub struct DiyCardResponse {
    #[schema(value_type = Object)]
    pub card: Value,
}

/// DIY 卡列表回体：`items` = 卡 JSON 数组（形状 = [`DiyCardResponse`] 的 `card`）。
#[derive(Serialize, ToSchema)]
pub struct DiyCardListResponse {
    pub total: usize,
    #[schema(value_type = Vec<Object>)]
    pub items: Vec<Value>,
}

/// POST /diy/cards 请求体：`card` = 界面保存 payload 同形（kz-core `DiyCardFull`
/// serde 面，缺省字段全补齐；**必填集 = `name` + `template`**，缺 = 400——
/// fix-B6b-2 任务 3 推定最小集）；`code` 非空 = 400（新卡语义，覆盖走 PUT）。
/// `client_code` = 16 位大写字母数字客户端码收编（可省 = 自动发号；被占用 = 409）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveDiyCardRequest {
    #[schema(value_type = Object)]
    pub card: Value,
    pub client_code: Option<String>,
}

/// PUT /diy/cards/{id} 请求体：全量保存（界面 do_save 同一出口 kz-store
/// `diy_card_save` PUT 语义；必填集同 POST）；body `card.code` 若给则必须与路径一致。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PutDiyCardRequest {
    #[schema(value_type = Object)]
    pub card: Value,
}

/// DIY 版本历史条目（diy_versions 行轻量面；快照内容按需另走 revert 回写）。
#[derive(Serialize, ToSchema)]
pub struct DiyVersionDto {
    pub id: String,
    pub card_id: String,
    pub version: u32,
    pub created_at: String,
}

#[derive(Serialize, ToSchema)]
pub struct DiyVersionListResponse {
    pub total: usize,
    pub items: Vec<DiyVersionDto>,
}

/// POST /diy/cards/{id}/revert 请求体：回滚到哪个版本（产生更高新版本，历史不删）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RevertDiyCardRequest {
    pub version: u32,
}

/// GET /diy/codes/next 回体（预占号给表单——调用方保存时以 client_code 提回；
/// 未提回也不冲突：发号判重含 diy_codes 占用表）。
#[derive(Serialize, ToSchema)]
pub struct DiyNextCodeResponse {
    pub code: String,
}

/// 模板预设对象（第 7 册契约面 = kz-core `DiyTemplatePreset` 序列化原样；
/// `colorRgb` = `[r,g,b]` 数组、`kind` ∈ corner/nation/keyword/bar）。
#[derive(Serialize, ToSchema)]
pub struct DiyTemplateDto {
    #[schema(value_type = Object)]
    pub template: Value,
}

#[derive(Serialize, ToSchema)]
pub struct DiyTemplateListResponse {
    pub total: usize,
    #[schema(value_type = Vec<Object>)]
    pub items: Vec<Value>,
}

/// POST /diy/templates 请求体：预设 JSON（kz-core `DiyTemplatePreset` serde 面
/// snake_case，与 GET 列表同形；缺省字段补齐——`id` 空 = 自动生成 `t` 前缀 id，
/// 已有 id = upsert 覆盖；未知字段 = 400 逐字段点名——fix-B6b-2 任务 4，写端点
/// 专用闸，读侧不加严）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PutDiyTemplateRequest {
    #[schema(value_type = Object)]
    pub template: Value,
}

/// POST /diy/import 请求体：整包 zip 的 base64（严格标准字母表；图片字段在包内
/// `images/`，与界面导入同一出口 kz-store `diy_zip_import`）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiyImportRequest {
    pub zip_base64: String,
}

/// zip 导入跳过条目（`kz_store::diy::DiySkipped` 契约面：码 + 中文原因）。
#[derive(Serialize, ToSchema)]
pub struct DiySkippedDto {
    pub code: String,
    pub reason: String,
}

/// zip 导入七字段报告（`kz_store::diy::DiyImportReport` 契约面；旧版 import_zip
/// 返回形状同构——`mapping`{旧:新}、`reasons`{旧码:原因}、`partial` = 有跳过/失败）。
#[derive(Serialize, ToSchema)]
pub struct DiyImportReportDto {
    pub imported: usize,
    pub mapping: BTreeMap<String, String>,
    pub reasons: BTreeMap<String, String>,
    pub skipped: Vec<DiySkippedDto>,
    pub templates_imported: usize,
    pub template_failures: usize,
    pub partial: bool,
}

/// GET /diy/meta 回体：国家表（旧库 `NATIONS` 11 行原样）+ 词条表
/// （kz-core `DIY_KEYWORDS` 15 条——界面左栏同源词表）。
#[derive(Serialize, ToSchema)]
pub struct DiyMetaResponse {
    #[schema(value_type = Object)]
    pub nations: Value,
    pub keywords: Vec<String>,
}

// ── 第 8 册（T85）：备份 / 恢复 / 数据信息 ─────────────────────────────

/// 一份备份的列表行（`kz_store::BackupItem` 的契约面；设置页备份列表同源）。
#[derive(Serialize, ToSchema)]
pub struct BackupItemDto {
    /// 备份主文件名（`daily-….db` / `manual-….db`；恢复入口用）。
    pub name: String,
    /// `daily`（每日自动）/ `manual`（手动 / 恢复前安全副本）。
    pub kind: String,
    /// 备份文件修改时间（ISO8601 UTC 秒级，同第二册时间口径）。
    pub modified: String,
    /// 主文件字节数（不含图片包——列表口径只显「含图片」）。
    pub size: u64,
    /// 图片包（同名 `.images.zip`）是否在。
    pub has_images: bool,
}

#[derive(Serialize, ToSchema)]
pub struct BackupListResponse {
    pub total: usize,
    pub items: Vec<BackupItemDto>,
}

/// POST /backups 请求体：无字段（可选体——不带正文或 `{}` 都行，字段表留作扩展）。
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBackupRequest {}

/// POST /backups 回体：新建的那份 + 本次轮换移除的旧份（满 [`kz_store::BACKUP_KEEP`]
/// 从最旧开始删；接口层不做「先说明会移除」交互——HTTP 调用方从 `removed` 自行知晓，
/// 任务卡 T85 拍板）。
#[derive(Serialize, ToSchema)]
pub struct CreateBackupResponse {
    pub created: BackupItemDto,
    /// 本次创建连带移除的旧份主文件名（没到保留上限 = 空数组）。
    pub removed: Vec<String>,
}

/// 恢复回报（`kz_store::RestoreReport` 的契约面）。
#[derive(Serialize, ToSchema)]
pub struct RestoreReportDto {
    /// 恢复前自动做的安全副本（manual 类，已在备份列表里）；null = 当前库已损坏
    /// 备不出安全副本（恢复是救援路径，不阻断）。
    pub safety: Option<String>,
    pub images_included: bool,
    /// 加性写回的图片文件数。
    pub images_restored: usize,
    /// 图片写回失败原因（库已换成功，不阻断恢复）；null = 无失败。
    pub image_error: Option<String>,
}

/// GET /data-info 回体（T84 数据信息三行的接口面）。
#[derive(Serialize, ToSchema)]
pub struct DataInfoResponse {
    /// user.db 主文件字节数（不含 -wal）。
    pub db_size: u64,
    /// 备份份数（daily + manual，坏文件已被列表校验剔除）。
    pub backup_count: usize,
    /// 最新一份备份的文件名（列表新→旧第一份）；空 = 还没有任何备份。
    pub latest_backup: Option<String>,
    /// 回收站条数（卡组 / 白板 / DIY 卡合计）。
    pub trash_count: usize,
}
