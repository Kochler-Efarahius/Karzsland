//! 第 5 册（T61）：测评白板端点——增删改查 / 加卡 / 图片资产 / 导出。
//! 与界面同一份 store 出口（kz-store `board_insert` / `board_update` / `board_delete`
//! 软删进回收站 / `board_add_card` 产品 66 / `board_asset_put` 图片落盘）。
//! 导出：`format=json` 给画布数据（缺省）；`format=png` 与实机同一份 kz-sw 白板
//! 离屏渲染实现（决策 #136——渲染链下沉 kz-sw 后放开，资源装配与第 3 册卡组图
//! 同构：没接卡图资源 = 503 `image_unavailable`）。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::{rejection::JsonRejection, Path as AxPath, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

use crate::dto::*;
use crate::error::{ApiError, ApiResult, ApiStatusResult, ErrorBody};
use crate::state::{json_body, with_store, ApiState, ImageAssets};

/// 白板图片资产请求体上限（T59 口径：单张图片不能超过 6MB；超限 = axum 路由层
/// 413，packs 导入同口径）。
pub(crate) const BOARD_ASSET_BODY_LIMIT: usize = 6 * 1024 * 1024;

/// 板标题：去掉首尾空白后不能为空（第二册卡组名同口径）。
fn clean_title(raw: &str) -> Result<String, ApiError> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(ApiError::BadRequest("title 不能为空".into()));
    }
    Ok(title.to_owned())
}

#[utoipa::path(
    get, path = "/api/v1/boards", tag = "boards",
    responses((status = 200, body = BoardListResponse), (status = 503, body = ErrorBody))
)]
pub(crate) async fn boards_list(State(st): State<ApiState>) -> ApiResult<BoardListResponse> {
    let boards = with_store(&st, |store| store.board_list().map_err(ApiError::from))?;
    let items: Vec<BoardDto> = boards.iter().map(board_dto).collect();
    Ok(Json(BoardListResponse {
        total: items.len(),
        items,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/boards", tag = "boards",
    request_body = CreateBoardRequest,
    responses(
        (status = 201, body = BoardDto),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_create(
    State(st): State<ApiState>,
    body: Result<Json<CreateBoardRequest>, JsonRejection>,
) -> ApiStatusResult<BoardDto> {
    let req = json_body(body)?;
    let board = with_store(&st, |store| {
        let title = match req.title.as_deref() {
            Some(raw) => clean_title(raw)?,
            // 取号 + 插入在同一把锁里：默认标题「测评白板 N」不重号。
            None => store.board_next_default_title()?,
        };
        // 标签序 = 尾接（最后一板的 sort_order + 1；界面新建标签同规则）。
        let sort_order = store.board_list()?.last().map_or(0, |b| b.sort_order + 1);
        let now = kz_store::now_iso();
        let board = kz_core::Board {
            id: kz_store::new_board_id(),
            title,
            data: kz_core::BoardData::default(),
            sort_order,
            created_at: now.clone(),
            updated_at: now,
        };
        store.board_insert(&board)?;
        Ok(board)
    })?;
    Ok((StatusCode::CREATED, Json(board_dto(&board))))
}

#[utoipa::path(
    get, path = "/api/v1/boards/{id}", tag = "boards",
    params(("id" = String, Path, description = "白板 id")),
    responses(
        (status = 200, body = BoardDto),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_detail(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> ApiResult<BoardDto> {
    let board = with_store(&st, |store| {
        store
            .board_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("白板 {id}")))
    })?;
    Ok(Json(board_dto(&board)))
}

#[utoipa::path(
    put, path = "/api/v1/boards/{id}", tag = "boards",
    params(("id" = String, Path, description = "白板 id")),
    request_body = PutBoardRequest,
    responses(
        (status = 200, body = BoardDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_update(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<PutBoardRequest>, JsonRejection>,
) -> ApiResult<BoardDto> {
    let req = json_body(body)?;
    let board = with_store(&st, |store| {
        let mut b = store
            .board_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("白板 {id}")))?;
        b.title = clean_title(&req.title)?;
        // data_json 整存整取：形状在 kz-core `BoardData` 把关（version 缺失等 = 400）。
        b.data = serde_json::from_value(req.data)
            .map_err(|e| ApiError::BadRequest(format!("data 不是合法白板数据：{e}")))?;
        store.board_update(&b, &kz_store::now_iso())?;
        Ok(b)
    })?;
    Ok(Json(board_dto(&board)))
}

#[utoipa::path(
    delete, path = "/api/v1/boards/{id}", tag = "boards",
    params(("id" = String, Path, description = "白板 id")),
    responses(
        (status = 204, description = "已软删进回收站，无正文"),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_delete(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
) -> Result<StatusCode, ApiError> {
    with_store(&st, |store| {
        store.board_delete(&id, &kz_store::now_iso())?;
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/boards/{id}/cards", tag = "boards",
    params(("id" = String, Path, description = "白板 id")),
    request_body = AddBoardCardRequest,
    responses(
        (status = 200, body = BoardDto),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_add_card(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Result<Json<AddBoardCardRequest>, JsonRejection>,
) -> ApiResult<BoardDto> {
    let req = json_body(body)?;
    let pos = req
        .pos
        .map_or(kz_core::board::Pt::default(), |p| kz_core::board::Pt {
            x: p.x,
            y: p.y,
        });
    let board = with_store(&st, |store| {
        // 卡必须存在（官方数据只读索引）。
        st.data
            .card(&req.card_id)
            .ok_or_else(|| ApiError::NotFound(format!("卡 {}", req.card_id)))?;
        // 同一块板同一张卡不重复（产品 66）：store 层把关，被拒 = 409 不写库。
        store
            .board_add_card(
                &id,
                &req.card_id,
                pos,
                req.rotation.unwrap_or(0.0),
                &kz_store::now_iso(),
            )
            .map_err(ApiError::from)
    })?;
    Ok(Json(board_dto(&board)))
}

#[utoipa::path(
    post, path = "/api/v1/boards/{id}/assets", tag = "boards",
    params(("id" = String, Path, description = "白板 id")),
    request_body = String,
    responses(
        (status = 200, body = BoardAssetDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 413, description = "超过 6MB 上限"),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_put_asset(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    body: Bytes,
) -> ApiResult<BoardAssetDto> {
    // 请求体口径照第 4 册 packs 的 raw bytes 先例：原始字节直收（内容嗅探在
    // kz-media，不认扩展名——坑 #70 同纪律）。
    let asset = with_store(&st, |store| {
        // 板必须在（软删视同不存在）。
        store
            .board_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("白板 {id}")))?;
        // 格式校验 = 解码头 + 内容嗅探双关（界面导入同管线；gif 解码器不在构建里）。
        let (Some(_dim), Some(ext)) = (
            kz_render::image_dimensions(&body),
            kz_render::image_ext(&body),
        ) else {
            return Err(ApiError::BadRequest(
                "图片格式不支持或内容损坏（仅收 png/jpg/webp，按内容嗅探）".into(),
            ));
        };
        let sha = kz_core::sha256_hex(&body);
        let new_entry = store
            .board_asset_put(&id, &sha, ext, &body)
            .map_err(ApiError::from)?;
        Ok(BoardAssetDto {
            sha256: sha,
            ext: ext.to_owned(),
            byte_len: body.len() as i64,
            new_entry,
        })
    })?;
    Ok(Json(asset))
}

/// `?format=` 查询参数（缺省 `json`——当前唯一可用的导出格式）。
#[derive(Debug, Deserialize)]
pub(crate) struct BoardExportQuery {
    format: Option<String>,
}

#[utoipa::path(
    get, path = "/api/v1/boards/{id}/export", tag = "boards",
    params(
        ("id" = String, Path, description = "白板 id"),
        ("format" = Option<String>, Query, description = "json（缺省）/ png"),
    ),
    responses(
        (status = 200, description = "json = ExportDto（content = BoardData JSON）；png = image/png 字节", body = ExportDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn boards_export(
    State(st): State<ApiState>,
    AxPath(id): AxPath<String>,
    Query(q): Query<BoardExportQuery>,
) -> Result<Response, ApiError> {
    let board = with_store(&st, |store| {
        store
            .board_get(&id)?
            .ok_or_else(|| ApiError::NotFound(format!("白板 {id}")))
    })?;
    match q.format.as_deref().unwrap_or("json") {
        "json" => {
            let content = serde_json::to_string(&board.data)
                .map_err(|e| ApiError::Data(format!("白板数据序列化失败：{e}")))?;
            Ok(Json(ExportDto {
                format: "json".into(),
                content,
            })
            .into_response())
        }
        // 白板 PNG（决策 #136）：渲染链下沉 kz-sw 后与实机同一份 render_board_png。
        // 装配与第 3 册卡组图同构：没接卡图资源 = 503；空白板 = 409（文案 =
        // kz-sw 同一判定的原文案，起渲染线程前先拒）；渲染在阻塞线程池里跑。
        "png" => {
            let assets = st.images.clone().ok_or(ApiError::ImageUnavailable)?;
            if kz_sw::board::export::export_bbox(&board.data.objects).is_none() {
                return Err(ApiError::Rule("白板为空，无法导出".into()));
            }
            // 板图片资产快照在锁内取（sha → ext），渲染在锁外（卡组图同纪律：
            // 锁内只做查表装配，不持锁算）。
            let (root, exts) = with_store(&st, |store| {
                let root = store.images_root().to_path_buf();
                let exts: HashMap<String, String> = store
                    .board_asset_list(&id)?
                    .into_iter()
                    .map(|a| (a.sha256, a.ext))
                    .collect();
                Ok((root, exts))
            })?;
            let data = st.data.clone();
            let title = board.title.clone();
            let png = tokio::task::spawn_blocking(move || {
                render_board_png_bytes(&board, &data, &assets, &root, &exts)
            })
            .await
            .map_err(|e| ApiError::Data(format!("白板渲染线程失败：{e}")))??;
            // 文件名与实机同口径：{标题}-{UTC 日期}.png（title 在 store 层保证非空）。
            let date = kz_store::now_iso();
            let title = title.trim();
            let title = if title.is_empty() { "白板" } else { title };
            let file = format!("{title}-{}.png", &date[..10.min(date.len())]);
            Ok(super::export::png_response(png, &file, "board.png"))
        }
        other => Err(ApiError::BadRequest(format!(
            "format 只支持 json / png（收到「{other}」）"
        ))),
    }
}

/// 白板 → PNG 字节（决策 #136）：无头装配与实机同一份 kz-sw 渲染实现。
/// 纹理装配照 canvas 取纹键手工注入 `TexMap`（kz-app kittest 导出测试同构——
/// 跨 Context 的纹理像素 egui 不回读，本表是唯一像素来源）：
/// 卡对象 = kz-media grid 通道（card_id → image_rel），图片对象 = icon 通道
/// （键 `boardimg:{board}:{sha}`、文件 `{root}/{board}/{sha}.{ext}`）。
/// 后台解码用 poll 循环等就绪（只读接口 `grid_pending` / `icon_loaded`，
/// 坑 #53/#72 纪律；上限 8 秒，未就绪对象按灰块口径渲染——与实机纹理未就绪时
/// 屏显同语义）。
fn render_board_png_bytes(
    board: &kz_core::Board,
    data: &Arc<kz_core::index::OfficialData>,
    assets: &ImageAssets,
    root: &Path,
    exts: &HashMap<String, String>,
) -> Result<Vec<u8>, ApiError> {
    use kz_sw::board::export::{
        fonts_from_ttf, headless_media, render_board_png, rgba_from_bytes, ImagePaths,
    };
    use kz_sw::TexMap;

    let mut media = headless_media(Arc::clone(&assets.cards), None);
    let mut icons: Vec<(String, std::path::PathBuf)> = Vec::new();
    // 预登记板内全部纹理请求（键与 canvas 逐字一致，TexMap 的 id 才对得上）。
    for obj in &board.data.objects {
        match obj {
            kz_core::BoardObject::Card(c) => {
                let rel = data.card(&c.card_id).map_or("", |x| x.image_rel.as_str());
                media.grid_texture(&c.card_id, rel);
            }
            kz_core::BoardObject::Image(o) => {
                if let Some(ext) = exts.get(&o.sha256) {
                    let key = format!("boardimg:{}:{}", board.id, o.sha256);
                    let path = root.join(&board.id).join(format!("{}.{}", o.sha256, ext));
                    media.icon_texture(&key, &path);
                    icons.push((key, path));
                }
            }
            _ => {}
        }
    }
    // 等后台解码（grid in-flight 上限 64：每轮重新触发登记，名额滚动覆盖全部卡）。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    loop {
        media.poll();
        for obj in &board.data.objects {
            if let kz_core::BoardObject::Card(c) = obj {
                let rel = data.card(&c.card_id).map_or("", |x| x.image_rel.as_str());
                media.grid_texture(&c.card_id, rel);
            }
        }
        let icons_ready = icons.iter().all(|(k, _)| media.icon_loaded(k));
        if (media.grid_pending() == 0 && icons_ready) || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // 手工纹理表：id → 解码像素（就绪的才插表；未就绪 = canvas 灰块 mesh，同屏显）。
    let mut tex = TexMap::new();
    for obj in &board.data.objects {
        if let kz_core::BoardObject::Card(c) = obj {
            let rel = data.card(&c.card_id).map_or("", |x| x.image_rel.as_str());
            if let Some(handle) = media.grid_texture(&c.card_id, rel) {
                if let Some(bytes) = assets.cards.read(rel) {
                    if let Some((rgba, w, h)) = rgba_from_bytes(&bytes) {
                        tex.insert(handle.id(), (rgba, w, h));
                    }
                }
            }
        }
    }
    for (key, path) in &icons {
        if let Some(handle) = media.icon_texture(key, path) {
            if let Ok(bytes) = std::fs::read(path) {
                if let Some((rgba, w, h)) = rgba_from_bytes(&bytes) {
                    tex.insert(handle.id(), (rgba, w, h));
                }
            }
        }
    }
    let fonts = fonts_from_ttf(&assets.fonts.regular, &assets.fonts.bold);
    let images = ImagePaths {
        root,
        board_id: &board.id,
        exts,
    };
    render_board_png(
        &board.data,
        Some(&mut media),
        data,
        Some(images),
        &tex,
        fonts,
    )
    .map_err(ApiError::Data)
}
