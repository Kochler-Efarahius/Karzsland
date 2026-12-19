//! 第三册：导入 / 导出（卡组码、文本卡表、卡组图 PNG）。

use std::path::PathBuf;

use axum::{
    extract::{rejection::JsonRejection, Path as AxPath, Query, State},
    http::{
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
        StatusCode,
    },
    response::{IntoResponse, Response},
    Json,
};
use kz_core::{
    deckcode::{build_code, format_text, parse_text, DeckText},
    index::OfficialData,
    model::Nation,
};
use kz_render::deck_image::{self as deck_img, DeckImageSpec, FontBytes, ImageSlot};

use crate::dto::*;
use crate::error::{ApiError, ApiStatusResult, ErrorBody};
use crate::routes::decks::fresh_deck;
use crate::state::{json_body, with_store, ApiState, ImageAssets};

// ── 第三册（T46）：导入 / 导出（码 / 文本 / 图片） ─────────────────────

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
pub(crate) async fn decks_import(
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
pub(crate) async fn decks_export(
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
            // B6b-1 任务 1：文本卡表编不出末行卡组码 = 与 code 分支同一错误响应
            // （409 rule_rejected，状态码与错误体全等——契约测试逐字段比对）。
            let text = format_text(
                &DeckText {
                    name: &deck.name,
                    main: deck.main_nation,
                    ally: deck.ally_nation,
                    hq_name: hq.as_deref(),
                    cards: &entries,
                },
                &st.data,
            )
            .map_err(|e| ApiError::Rule(format!("卡组码生成失败：{e}")))?;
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
            Ok(png_response(png, &file, "deck.png"))
        }
        other => Err(ApiError::BadRequest(format!(
            "format 只支持 code / text / image（收到「{other}」）"
        ))),
    }
}

/// 卡组 → PNG 字节：core 规划 40 格，这里拼图片/图标路径并交给 kz-media 合成。
pub(crate) fn render_deck_png(
    deck: &kz_core::Deck,
    data: &OfficialData,
    assets: &ImageAssets,
) -> Result<Vec<u8>, ApiError> {
    let core_slots = kz_core::deck_image::deck_image_slots(deck, data);
    let owned: Vec<(Option<Vec<u8>>, Option<PathBuf>)> = core_slots
        .iter()
        .map(|s| match s {
            kz_core::DeckImageSlot::Card(id) => {
                let card = data.card(id);
                // 未知卡码（DIY / 脏数据）：图标回落主国（M9 接 DIY 库后换）。
                let nation = card.map(|c| c.nation).unwrap_or(deck.main_nation);
                (
                    card.and_then(|c| assets.cards.read(&c.image_rel)),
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
/// 第 3 册卡组图与第 5 册白板 PNG（决策 #136）共用同一响应形状；`ascii_fallback`
/// = 文件名非 ASCII 时的兜底名（卡组 deck.png / 白板 board.png）。
pub(crate) fn png_response(bytes: Vec<u8>, file_name: &str, ascii_fallback: &str) -> Response {
    let mut res = Response::new(axum::body::Body::from(bytes));
    res.headers_mut()
        .insert(CONTENT_TYPE, "image/png".parse().expect("静态头"));
    // ASCII 兜底名 + RFC 5987 百分号编码的 UTF-8 名（中文卡组名）。
    let ascii: String = if file_name.is_ascii() {
        file_name.to_owned()
    } else {
        ascii_fallback.to_owned()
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
pub(crate) fn percent_encode(s: &str) -> String {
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
