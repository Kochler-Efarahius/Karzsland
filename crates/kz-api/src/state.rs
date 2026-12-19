//! 共享 API 状态（官方数据只读索引 + 可选用户库 + 卡组图资源 + 分析任务表）与库访问小件。

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::extract::{rejection::JsonRejection, Json};
use serde::de::DeserializeOwned;
use serde_json::Value;

use kz_core::index::OfficialData;
use kz_render::deck_image as deck_img;

use crate::error::ApiError;

/// 用户库句柄（axum 多线程共享）：`Store` 是单连接句柄，一把互斥锁把接口线程的访问
/// 串行化；界面进程另开的连接由 SQLite（WAL + busy_timeout）串行。
///
/// 锁内是 `Option`（第 8 册恢复专用，T85）：`kz_store::restore` 换库前要先清
/// `-wal`/`-shm` 并整文件覆盖——本进程的连接还开着时清不掉（Windows 句柄在），
/// 陈旧 WAL 会在重开后污染新库。恢复端点因此在锁内 `take()` 出连接关闭（drop =
/// sqlite3_close），换完库再 `open_user_db` 放回一个新句柄（kz-app 恢复重开同构，
/// T83 口径）；全程持锁，普通请求只是多等一把锁。`None` 仅存在于恢复中已被取出 /
/// 重开失败的瞬间——[`with_store`] 兜底 503。
pub type SharedStore = Arc<Mutex<Option<kz_store::Store>>>;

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
    /// 分析计算任务表（第 6 册；进程内，不落库）。永远在（Default）。
    pub jobs: AnalysisJobs,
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
        self.store = Some(Arc::new(Mutex::new(Some(report.store))));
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

// ── 分析计算任务表（第 6 册，T71） ─────────────────────────────────

/// 单个分析计算任务的状态。Done 的载荷 = compute 输出的契约 JSON（任务线程里
/// 一次成型；轮询端点原样带回）。
#[derive(Debug, Clone)]
pub enum JobStatus {
    /// `spawn_blocking` 在跑（纯 CPU，无法安全硬中断——取消 = 标记，跑完丢弃）。
    Running,
    /// 算完（含耗时 ms）。
    Done(Value, f64),
    /// 引擎拒算（如无目标牌；内文 = kz-core `AnalysisError` 的中文消息）。
    Failed(String),
    /// 已取消：结果**永不**采纳/写入（T70「任务 id 失配丢弃」同语义——在途线程
    /// 跑完自然消亡，回包因状态已取消被丢弃）。
    Cancelled,
}

impl JobStatus {
    /// 状态字（契约面）：running / done / failed / cancelled。
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Running => "running",
            JobStatus::Done(..) => "done",
            JobStatus::Failed(_) => "failed",
            JobStatus::Cancelled => "cancelled",
        }
    }
}

/// 进程内分析任务表：任务 id 单调递增 + 状态行。容量上限 64（滚动淘汰最早的
/// 已终结任务，Running 不淘汰）——HTTP 客户端算完即取，长期驻留没有意义。
#[derive(Clone, Default)]
pub struct AnalysisJobs {
    inner: Arc<JobsInner>,
}

#[derive(Default)]
struct JobsInner {
    seq: std::sync::atomic::AtomicU64,
    map: Mutex<JobsMap>,
}

#[derive(Default)]
struct JobsMap {
    statuses: HashMap<u64, JobStatus>,
    order: VecDeque<u64>,
}

/// 状态表容量上限（滚动淘汰已终结任务）。
const JOBS_CAP: usize = 64;

impl AnalysisJobs {
    /// 取下一个任务 id（从 1 起，单调递增）。
    pub fn next_id(&self) -> u64 {
        self.inner
            .seq
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    }

    /// 登记新任务（Running）。
    pub fn insert_running(&self, id: u64) {
        let mut m = self.lock();
        m.statuses.insert(id, JobStatus::Running);
        m.order.push_back(id);
        // 滚动淘汰：超容量时从队首找最老的**已终结**任务，就地出队删除
        //（fix-B6b-2 任务 1，A4 F2：Running 不淘汰也**不弹出**——旧版先 pop_front
        // 再对 Running continue，条目成了 order 外的孤儿；64 条并发全 Running 时
        // order 被弹空，此后淘汰永久失效、任务表只增不减）。
        while m.statuses.len() > JOBS_CAP {
            let Some(idx) = m
                .order
                .iter()
                .position(|id| !matches!(m.statuses.get(id), Some(JobStatus::Running)))
            else {
                break; // 全在途：一条都不能丢（超容量到此为止，任务终结后恢复滚动）
            };
            let Some(oldest) = m.order.remove(idx) else {
                break; // 不可达（idx 来自上面的扫描），防御式兜底
            };
            m.statuses.remove(&oldest);
        }
    }

    /// 任务收尾（工作线程跑完调用）：`f` 只在状态仍是 Running 时被调（已取消 /
    /// 已被顶替 = 返回 None → 丢弃，T70 id 失配同语义）。
    pub fn finish(&self, id: u64, f: impl FnOnce() -> Option<JobStatus>) {
        let mut m = self.lock();
        if matches!(m.statuses.get(&id), Some(JobStatus::Running)) {
            if let Some(next) = f() {
                m.statuses.insert(id, next);
            }
        }
    }

    /// 取消（Running → Cancelled；已终结不动）。返回取消后的状态字。
    pub fn cancel(&self, id: u64) -> Option<&'static str> {
        let mut m = self.lock();
        let st = m.statuses.get_mut(&id)?;
        if matches!(st, JobStatus::Running) {
            *st = JobStatus::Cancelled;
        }
        Some(st.as_str())
    }

    /// 状态快照（轮询端点读）。
    pub fn status(&self, id: u64) -> Option<JobStatus> {
        self.lock().statuses.get(&id).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, JobsMap> {
        self.inner.map.lock().unwrap_or_else(|p| p.into_inner())
    }
}

// ── 用户库访问小件（第二册起共用） ─────────────────────────────

const LOCK_POISONED: &str = "用户库互斥锁中毒（曾有处理线程持锁 panic）";

/// 在用户库锁内执行一段读写（没接库 = 503；锁中毒 = 500；连接被恢复端点暂时
/// 取出且重开失败 = 503——恢复中请求只是排队等锁，取不走说明重开失败过）。
pub(crate) fn with_store<T>(
    st: &ApiState,
    f: impl FnOnce(&mut kz_store::Store) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    let store = st.store.clone().ok_or(ApiError::StoreUnavailable)?;
    let mut guard = store
        .lock()
        .map_err(|_| ApiError::Store(LOCK_POISONED.into()))?;
    let conn = guard.as_mut().ok_or(ApiError::StoreUnavailable)?;
    f(conn)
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

/// 恢复专用（第 8 册 T85）：锁内取出库连接并关闭（drop = sqlite3_close），把
/// `(db_path, images_root, backups_dir)` 交给 `f` 跑换库（[`kz_store::restore`] 的
/// 前置：本进程句柄不在，`-wal`/`-shm` 才清得干净），**无论成败**都重开库放回
/// （kz-app T83 同款：失败路径库文件未动，重开即恢复现场；成功路径旧版本份由
/// `open_user_db` 自动迁移）。全程持锁——并发请求只是排队等锁。
///
/// `f` 的错误按恢复口径映射：坏备份名 / 备份不存在或损坏（换库前的拒绝）= 400；
/// 其余（IO / SQLite）走统一 `From`（500）。
///
/// # Errors
/// 没接用户库 / 锁中毒 / 连接被并发恢复取走 / 恢复后重开失败（此时库句柄不再放回，
/// 后续 [`with_store`] 兜底 503）。
pub(crate) fn with_store_released<T>(
    st: &ApiState,
    f: impl FnOnce(&Path, &Path, &Path) -> Result<T, kz_store::Error>,
) -> Result<T, ApiError> {
    let arc = st.store.clone().ok_or(ApiError::StoreUnavailable)?;
    let backups_dir = st.backups_dir.clone().ok_or(ApiError::StoreUnavailable)?;
    let mut guard = arc
        .lock()
        .map_err(|_| ApiError::Store(LOCK_POISONED.into()))?;
    let taken = guard.take().ok_or(ApiError::StoreUnavailable)?;
    let db = taken.db_path().to_path_buf();
    let images = taken.images_root().to_path_buf();
    drop(taken);
    let result = f(&db, &images, &backups_dir).map_err(|e| match e {
        kz_store::Error::BadData(why) => ApiError::BadRequest(why),
        other => ApiError::from(other),
    });
    let reopened = kz_store::open_user_db(&db, &backups_dir);
    match reopened {
        Ok(report) => {
            *guard = Some(report.store);
            result
        }
        Err(e) => Err(ApiError::Store(format!("恢复后重开用户库失败：{e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fix-B6b-2 任务 1（A4 F2）：超容量滚动淘汰后，表大小回到上限以内、
    /// 运行中的任务一个不丢、order 与 statuses 保持一致（无孤儿）。
    #[test]
    fn eviction_reclaims_cap_and_keeps_running() {
        let jobs = AnalysisJobs::default();
        // 塞满容量上限。
        for id in 1..=(JOBS_CAP as u64) {
            jobs.insert_running(id);
        }
        // 其中 62 个跑完（留 2 个 Running）。
        for id in 1..=(JOBS_CAP as u64 - 2) {
            jobs.finish(id, || Some(JobStatus::Done(Value::Null, 0.0)));
        }
        // 再提交 4 个 → 超容量 4 条 → 淘汰最老的 4 个已终结任务。
        for id in (JOBS_CAP as u64 + 1)..=(JOBS_CAP as u64 + 4) {
            jobs.insert_running(id);
        }
        let m = jobs.lock();
        assert!(
            m.statuses.len() <= JOBS_CAP,
            "表大小 {} 应回到上限 {JOBS_CAP} 以内",
            m.statuses.len()
        );
        // 运行中的任务不丢：旧表末尾 2 个 + 新提交 4 个都在。
        for id in [63, 64, 65, 66, 67, 68] {
            assert!(
                matches!(m.statuses.get(&id), Some(JobStatus::Running)),
                "Running 任务 {id} 不该被淘汰"
            );
        }
        // 被淘汰的是最老的已终结任务（1–4）。
        for id in 1..=4 {
            assert!(
                !m.statuses.contains_key(&id),
                "最老的 Done 任务 {id} 应被淘汰"
            );
        }
        // 不变量：order 与 statuses 一一对应（A4 F2 的病征 = Running 被弹出
        // order 却留在 statuses，成孤儿后 order 耗尽、淘汰永久失效）。
        assert_eq!(m.order.len(), m.statuses.len(), "order 与 statuses 失配");
        for id in &m.order {
            assert!(m.statuses.contains_key(id), "order 里的 {id} 不在 statuses");
        }
    }

    /// fix-B6b-2 任务 1（A4 F2 极端版）：64 条全 Running 时超容量，不弹空 order、
    /// 不出孤儿；待它们跑完后淘汰照常工作。
    #[test]
    fn all_running_overflow_does_not_drain_order() {
        let jobs = AnalysisJobs::default();
        for id in 1..=(JOBS_CAP as u64 + 1) {
            jobs.insert_running(id);
        }
        {
            let m = jobs.lock();
            assert_eq!(m.statuses.len(), JOBS_CAP + 1, "全 Running 一条不能淘汰");
            assert_eq!(
                m.order.len(),
                m.statuses.len(),
                "order 被弹空 = 淘汰永久失效（A4 F2）"
            );
        }
        // 全部跑完后再提交 1 个：最老的 2 条被淘汰，表回到上限。
        for id in 1..=(JOBS_CAP as u64 + 1) {
            jobs.finish(id, || Some(JobStatus::Cancelled));
        }
        let next = JOBS_CAP as u64 + 2;
        jobs.insert_running(next);
        let m = jobs.lock();
        assert!(
            m.statuses.len() <= JOBS_CAP,
            "表大小 {} 应回到上限 {JOBS_CAP} 以内",
            m.statuses.len()
        );
        assert!(
            matches!(m.statuses.get(&next), Some(JobStatus::Running)),
            "最新任务在表"
        );
        assert_eq!(m.order.len(), m.statuses.len(), "order 与 statuses 失配");
    }
}
