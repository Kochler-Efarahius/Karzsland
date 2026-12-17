//! OpenAPI 文档装配（`/api/v1/openapi.json` + Swagger 页由 serve 挂载）。

use utoipa::OpenApi;

use crate::dto::*;
use crate::error::{ErrorBody, ErrorDetail};
use crate::routes::analysis::{
    __path_analysis_cancel, __path_analysis_compute, __path_analysis_state_delete,
    __path_analysis_state_get, __path_analysis_state_put, __path_analysis_task_status,
};
use crate::routes::backups::{
    __path_backups_create, __path_backups_list, __path_backups_restore, __path_data_info,
};
use crate::routes::boards::{
    __path_boards_add_card, __path_boards_create, __path_boards_delete, __path_boards_detail,
    __path_boards_export, __path_boards_list, __path_boards_put_asset, __path_boards_update,
};
use crate::routes::cards::{
    __path_card_detail, __path_cards, __path_health, __path_meta, __path_random_cards, __path_stats,
};
use crate::routes::decks::{
    __path_decks_add_card, __path_decks_clone, __path_decks_create, __path_decks_delete,
    __path_decks_detail, __path_decks_list, __path_decks_set_cover, __path_decks_stats,
    __path_decks_update,
};
use crate::routes::diy::{
    __path_diy_card_revert, __path_diy_card_versions, __path_diy_cards_create,
    __path_diy_cards_delete, __path_diy_cards_detail, __path_diy_cards_list,
    __path_diy_cards_update, __path_diy_export, __path_diy_import, __path_diy_meta,
    __path_diy_next_code, __path_diy_templates_create, __path_diy_templates_delete,
    __path_diy_templates_list,
};
use crate::routes::export::{__path_decks_export, __path_decks_import};
use crate::routes::packs::{__path_packs_export, __path_packs_import};
use crate::routes::settings::{__path_settings_get, __path_settings_list, __path_settings_put};
use crate::routes::trash::{__path_trash_list, __path_trash_purge, __path_trash_restore};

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
        decks_clone, decks_set_cover, decks_stats,
        trash_list, trash_restore, trash_purge,
        packs_export, packs_import,
        settings_list, settings_get, settings_put,
        boards_list, boards_create, boards_detail, boards_update, boards_delete,
        boards_add_card, boards_put_asset, boards_export,
        analysis_compute, analysis_task_status, analysis_cancel,
        analysis_state_get, analysis_state_put, analysis_state_delete,
        diy_cards_list, diy_cards_create, diy_cards_detail, diy_cards_update,
        diy_cards_delete, diy_card_versions, diy_card_revert, diy_next_code,
        diy_templates_list, diy_templates_create, diy_templates_delete,
        diy_import, diy_export, diy_meta,
        backups_list, backups_create, backups_restore, data_info
    ),
    components(
        schemas(HealthResponse, MetaResponse, CountsSchema, StatsResponse, CardDto,
                RelationDto, CardListResponse, CardDetailResponse, RandomResponse,
                ErrorBody, ErrorDetail,
                DeckCardDto, DeckDto, DeckListResponse, CreateDeckRequest, UpdateDeckRequest,
                AddCardRequest, SettingValueRequest, SettingsResponse, SettingDto,
                ImportRequest, ExportQuery, ExportDto,
                CoverRequest, TrashEntryDto, TrashListResponse, TrashActionResponse,
                ImportReportDto, ImportedDeckDto, PackSkippedDto, DeckStatsResponse,
                BoardDto, BoardListResponse, CreateBoardRequest, PutBoardRequest, PtDto,
                AddBoardCardRequest, BoardAssetDto,
                AnalysisParamsDto, AnalysisTargetDto, ComputeRequest, TaskDto,
                TaskStatusDto, CancelRequest, PutStateRequest, AnalysisStateDto,
                DiyCardResponse, DiyCardListResponse, SaveDiyCardRequest, PutDiyCardRequest,
                DiyVersionDto, DiyVersionListResponse, RevertDiyCardRequest,
                DiyNextCodeResponse, DiyTemplateDto, DiyTemplateListResponse,
                PutDiyTemplateRequest, DiyImportRequest, DiySkippedDto, DiyImportReportDto,
                DiyMetaResponse,
                BackupItemDto, BackupListResponse, CreateBackupRequest, CreateBackupResponse,
                RestoreReportDto, DataInfoResponse)
    ),
    tags(
        (name = "cards", description = "官方卡查询（第一册，只读）"),
        (name = "decks", description = "卡组：列表 / 新建 / 详情 / 改名 / 高亮 / 软删 / 加卡（第二册）+ 克隆 / 封面 / 统计（第 4 册）"),
        (name = "settings", description = "设置：读 / 整键覆盖（第二册）"),
        (name = "export", description = "导入 / 导出：卡组码、文本卡表、卡组图 PNG（第三册）"),
        (name = "trash", description = "回收站：列表 / 恢复 / 彻底删除（第 4 册；T61 起含白板，条目带 kind）"),
        (name = "packs", description = "卡组库压缩包：zip 导出 / 导入（第 4 册）"),
        (name = "boards", description = "测评白板：列表 / 新建 / 详情 / 全量保存 / 软删 / 加卡 / 图片资产 / 导出（第 5 册）"),
        (name = "analysis", description = "数据分析：compute（任务 id）/ 轮询 / cancel（取消 = 结果丢弃）/ state 读写（第 6 册）"),
        (name = "diy", description = "DIY 卡：列表（含软删过滤）/ 新建（收编客户端码）/ 详情 / 全量保存 / 软删 / 版本 / 回滚 / 发号 / 模板预设 / zip 导入导出 / meta（第 7 册）"),
        (name = "backups", description = "运维：备份列表 / 手动创建（满 7 轮换）/ 恢复 / 数据信息（第 8 册，T85）")
    )
)]
pub(crate) struct ApiDoc;
