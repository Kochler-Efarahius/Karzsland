//! OpenAPI 文档装配（`/api/v1/openapi.json` + Swagger 页由 serve 挂载）。

use utoipa::OpenApi;

use crate::dto::*;
use crate::error::{ErrorBody, ErrorDetail};
use crate::routes::cards::{
    __path_card_detail, __path_cards, __path_health, __path_meta, __path_random_cards, __path_stats,
};
use crate::routes::decks::{
    __path_decks_add_card, __path_decks_create, __path_decks_delete, __path_decks_detail,
    __path_decks_list, __path_decks_update,
};
use crate::routes::export::{__path_decks_export, __path_decks_import};
use crate::routes::settings::{__path_settings_get, __path_settings_list, __path_settings_put};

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
pub(crate) struct ApiDoc;
