//! 共享 API 状态（官方数据只读索引 + 可选用户库 + 卡组图资源）与库访问小件。

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::extract::{rejection::JsonRejection, Json};
use serde::de::DeserializeOwned;

use kz_core::index::OfficialData;
use kz_media::deck_image as deck_img;

use crate::error::ApiError;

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
    /// 包导入的备份目录（T52；`with_user_db` 时与库一起注入）。`None` = packs 导入 503。
    pub backups_dir: Option<PathBuf>,
    /// 卡组图导出的静态资源（第三册）。`None` = 图片端点 503（只读装配 / 测试）。
    /// **必须 Arc**：`State<ApiState>` 每个请求 clone 一份（axum `FromRef for T: Clone`），
    /// 字体是 ~36MB 的 `Vec<u8>`，裸存会让每个请求 memcpy 一次。
    pub images: Option<Arc<ImageAssets>>,
}

/// 卡组图导出资源（T46）：卡图根 + 国家图标目录 + 字体。装配一次、请求间共享。
#[derive(Clone)]
pub struct ImageAssets {
    /// 卡图资产源：容器 `data/cards.zip` 优先、`data/卡牌图片_images` 目录回落
    ///（kz-media `CardSource`，条目 = imageRel，JPEG/WebP 按内容嗅探）。
    pub cards: Arc<kz_media::CardSource>,
    /// 国家图标目录（`{词干}_k.png`；词干映射 = kz-core [`Nation::icon_stem`]）。
    pub icon_dir: PathBuf,
    pub fonts: deck_img::FontSet,
}

impl ImageAssets {
    /// 从目录装配：字体走 kz-media 的来源链（系统微软雅黑 → 目录里的内嵌子集兜底，
    /// 决策 #95②）。`font_dir` 里需有 `SourceHanSansSC-{Regular,Medium}.subset.ttf`。
    /// 卡图容器约定与卡图目录同级：`<images_root>/../cards.zip`。
    ///
    /// # Errors
    /// 字体文件读不到。
    pub fn load(images_root: &Path, icon_dir: &Path, font_dir: &Path) -> Result<Self, String> {
        let read = |name: &str| {
            std::fs::read(font_dir.join(name)).map_err(|e| format!("读字体 {name} 失败：{e}"))
        };
        let regular = read("SourceHanSansSC-Regular.subset.ttf")?;
        let bold = read("SourceHanSansSC-Medium.subset.ttf")?;
        let cards = Arc::new(kz_media::CardSource::open(
            images_root.to_owned(),
            Some(images_root.with_file_name("cards.zip")),
        ));
        Ok(Self {
            cards,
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
        self.backups_dir = Some(backups_dir.to_path_buf());
        Ok((self, report.recovered_from))
    }

    /// 接上卡组图导出资源（第三册图片端点用）；不调 = 图片端点 503。
    #[must_use]
    pub fn with_image_assets(mut self, assets: ImageAssets) -> Self {
        self.images = Some(Arc::new(assets));
        self
    }
}

// ── 用户库访问小件（第二册起共用） ─────────────────────────────

const LOCK_POISONED: &str = "用户库互斥锁中毒（曾有处理线程持锁 panic）";

/// 在用户库锁内执行一段读写（没接库 = 503；锁中毒 = 500）。
pub(crate) fn with_store<T>(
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
pub(crate) fn json_body<T: DeserializeOwned>(
    body: Result<Json<T>, JsonRejection>,
) -> Result<T, ApiError> {
    body.map(|Json(v)| v).map_err(|e| match &e {
        JsonRejection::MissingJsonContentType(_) => ApiError::UnsupportedMediaType,
        JsonRejection::JsonSyntaxError(_) => {
            ApiError::BadRequest(format!("请求体不是合法 JSON（{}）", e.body_text()))
        }
        _ => ApiError::BadRequest(format!("请求体不符合接口形状（{}）", e.body_text())),
    })
}
