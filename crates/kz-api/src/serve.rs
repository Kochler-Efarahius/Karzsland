//! 装配：纯 Router、数据加载、Host 校验、`karzsland serve` 入口。

use std::{fs::File, net::SocketAddr, path::Path, sync::Arc, time::Instant};

use axum::{
    extract::DefaultBodyLimit,
    http::{header::HOST, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde_json::Value;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use kz_core::{
    error::KzError,
    index::OfficialData,
    loader::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    },
};

use crate::error::*;
use crate::openapi::ApiDoc;
use crate::routes::analysis::{
    analysis_cancel, analysis_compute, analysis_state_delete, analysis_state_get,
    analysis_state_put, analysis_task_status,
};
use crate::routes::backups::{backups_create, backups_list, backups_restore, data_info};
use crate::routes::boards::{
    boards_add_card, boards_create, boards_delete, boards_detail, boards_export, boards_list,
    boards_put_asset, boards_update, BOARD_ASSET_BODY_LIMIT,
};
use crate::routes::cards::{card_detail, cards, health, meta, random_cards, stats};
use crate::routes::decks::{
    decks_add_card, decks_clone, decks_create, decks_delete, decks_detail, decks_list,
    decks_set_cover, decks_stats, decks_update,
};
use crate::routes::diy::{
    diy_card_revert, diy_card_versions, diy_cards_create, diy_cards_delete, diy_cards_detail,
    diy_cards_list, diy_cards_update, diy_export, diy_import, diy_meta, diy_next_code,
    diy_templates_create, diy_templates_delete, diy_templates_list,
};
use crate::routes::export::{decks_export, decks_import};
use crate::routes::packs::{packs_export, packs_import};
use crate::routes::settings::{settings_get, settings_list, settings_put};
use crate::routes::trash::{trash_list, trash_purge, trash_restore};
use crate::state::{ApiState, ImageAssets};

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
        // 第 4 册（T52）：卡组库管理——克隆 / 封面 / 统计 / 回收站 / 压缩包。
        .route("/api/v1/decks/{id}/clone", post(decks_clone))
        .route("/api/v1/decks/{id}/cover", put(decks_set_cover))
        .route("/api/v1/decks/stats", get(decks_stats))
        .route("/api/v1/trash", get(trash_list))
        .route("/api/v1/trash/{id}/restore", post(trash_restore))
        .route("/api/v1/trash/{id}", delete(trash_purge))
        .route("/api/v1/packs/export", get(packs_export))
        // 含图包可达数十 MB：本路由单独放宽（全局 8MB 桩口径不动）。
        .route(
            "/api/v1/packs/import",
            post(packs_import).layer(DefaultBodyLimit::max(crate::routes::packs::PACK_BODY_LIMIT)),
        )
        .route("/api/v1/settings", get(settings_list))
        .route(
            "/api/v1/settings/{key}",
            get(settings_get).put(settings_put),
        )
        // 第 5 册（T61）：测评白板——增删改查 / 加卡 / 图片资产 / 导出。
        .route("/api/v1/boards", get(boards_list).post(boards_create))
        .route(
            "/api/v1/boards/{id}",
            get(boards_detail).put(boards_update).delete(boards_delete),
        )
        .route("/api/v1/boards/{id}/cards", post(boards_add_card))
        // 单张图片 6MB（T59 口径）：本路由单独放宽（全局 8MB 桩口径不动）。
        .route(
            "/api/v1/boards/{id}/assets",
            post(boards_put_asset).layer(DefaultBodyLimit::max(BOARD_ASSET_BODY_LIMIT)),
        )
        .route("/api/v1/boards/{id}/export", get(boards_export))
        // 第 6 册（T71）：数据分析——compute（任务 id）/ 轮询 / cancel / state。
        .route("/api/v1/analysis/compute", post(analysis_compute))
        .route(
            "/api/v1/analysis/tasks/{task_id}",
            get(analysis_task_status),
        )
        .route("/api/v1/analysis/cancel", post(analysis_cancel))
        .route(
            "/api/v1/analysis/state/{deck_id}",
            get(analysis_state_get)
                .put(analysis_state_put)
                .delete(analysis_state_delete),
        )
        // 第 7 册（T81）：DIY——卡增删改查（软删）/ 版本与回滚 / 发号 / 模板预设 /
        // zip 导入导出 / meta。zip base64 走全局 8MB 桩口径（膨胀后有效 zip ≈ 6MB）。
        .route(
            "/api/v1/diy/cards",
            get(diy_cards_list).post(diy_cards_create),
        )
        .route(
            "/api/v1/diy/cards/{id}",
            get(diy_cards_detail)
                .put(diy_cards_update)
                .delete(diy_cards_delete),
        )
        .route("/api/v1/diy/cards/{id}/versions", get(diy_card_versions))
        .route("/api/v1/diy/cards/{id}/revert", post(diy_card_revert))
        .route("/api/v1/diy/codes/next", get(diy_next_code))
        .route(
            "/api/v1/diy/templates",
            get(diy_templates_list).post(diy_templates_create),
        )
        .route("/api/v1/diy/templates/{id}", delete(diy_templates_delete))
        .route("/api/v1/diy/import", post(diy_import))
        .route("/api/v1/diy/export", get(diy_export))
        .route("/api/v1/diy/meta", get(diy_meta))
        // 第 8 册（T85）：运维——备份列表 / 手动创建（满 7 轮换）/ 恢复 / 数据信息。
        .route("/api/v1/backups", get(backups_list).post(backups_create))
        .route("/api/v1/backups/{name}/restore", post(backups_restore))
        .route("/api/v1/data-info", get(data_info))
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
        backups_dir: None,
        images: None,
        jobs: Default::default(),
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
