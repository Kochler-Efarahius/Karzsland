//! 用户库打开 / 迁移 / 事务（T24）
//!
//! 表结构依据 `docs/03-技术/技术设计_tech-design.md` §9.2（M3 三表全量列）：
//! - `meta(key, value)` —— schema_version 等内部键值
//! - `settings(key, value_json)` —— 用户设置，整键覆盖
//! - `decks(...)` —— 卡组行；内容 cards_json 整存整取（决策 #19），ally_nation 非空（决策 #30）
//!
//! 迁移机制：版本号存 `meta.schema_version`；全新库无 meta 表视为 v0，
//! 逐版本在各自事务里执行迁移函数并推进版本号，任何一步失败即回滚。

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};

/// 打开库后等待锁的最长时间（单写者约定 §2.3，跨进程残留写句柄时不至于立即失败）
const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);

/// 最新 schema 版本。新增迁移：加 `v{n}` 函数、在 [`migrate`] 的 match 补分支、把此值 +1。
const LATEST_VERSION: u32 = 5;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("用户库文件 IO：{0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite：{0}")]
    Sqlite(#[from] rusqlite::Error),
    /// 库文件存在但内容不符合任何已知版本（被手改/截断）——T26 的坏库自愈按此换安全副本
    #[error("用户库状态异常，无法识别 schema 版本")]
    UnrecognizedSchema,
    /// 行内容超出模型可解释范围（未知国家标签 / 坏 json 等）
    #[error("用户库数据异常：{0}")]
    BadData(String),
    /// 目标行不存在（update/delete 零命中）
    #[error("未找到：{0}")]
    NotFound(String),
    /// 卡组规则拒绝（加卡违规；内文 = kz-core `can_add` 的中文原因）
    #[error("{0}")]
    Rule(String),
    /// 设置键被 kz-core 校验拒绝（未知键 / 类型不符 / 键位冲突）
    #[error("设置不合法：{0}")]
    InvalidSetting(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// 用户库句柄。单写者约定（§2.3）：同一时刻只有一个 `Store` 持有同一 db 文件的写权。
#[derive(Debug)]
pub struct Store {
    conn: Connection,
    /// db 文件路径（打开时记录；`db_path` 查询用——重启等价读侧测试要重开同一文件）。
    path: std::path::PathBuf,
    /// 外部图片目录根（T59）：= db 父目录 / `images`（§9.2 口径
    /// `用户数据_user/images/<boardId>/<sha256>.<ext>`，与 user.db 同源定位）。
    images_root: std::path::PathBuf,
}

impl Store {
    /// 打开或新建用户库：父目录不存在则建 → 连接 → WAL + busy_timeout → 迁移到最新版本。
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&conn)?;
        let images_root = path
            .parent()
            .map(|d| d.join("images"))
            .unwrap_or_else(|| std::path::PathBuf::from("images"));
        Ok(Self {
            conn,
            path: path.to_path_buf(),
            images_root,
        })
    }

    /// db 文件路径（打开时的路径原样）。
    pub fn db_path(&self) -> &Path {
        &self.path
    }

    /// 外部图片目录根（`用户数据_user/images`；页面渲染 / 导入落点共用）。
    pub fn images_root(&self) -> &Path {
        &self.images_root
    }

    /// 只读查询入口。
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// 写入事务：闭包内全部语句要么一起提交、要么一起回滚。
    pub fn write_tx<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let tx = self.conn.transaction()?;
        match f(&tx) {
            Ok(v) => {
                tx.commit()?;
                Ok(v)
            }
            Err(e) => {
                // commit 之外的错误路径统一回滚；回滚本身失败时保留原始错误
                let _ = tx.rollback();
                Err(e)
            }
        }
    }
}

/// 当前 schema 版本：meta 表不存在 = 0（全新库）；存在则读 `schema_version` 键。
fn current_version(conn: &Connection) -> Result<u32> {
    let has_meta: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='meta')",
        [],
        |r| r.get(0),
    )?;
    if !has_meta {
        return Ok(0);
    }
    let row: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    row.and_then(|v| v.parse().ok())
        .ok_or(Error::UnrecognizedSchema)
}

/// 把库迁移到 [`LATEST_VERSION`]。每个版本一个事务：迁移失败整体回滚，版本号不动。
fn migrate(conn: &Connection) -> Result<()> {
    let mut version = current_version(conn)?;
    while version < LATEST_VERSION {
        let next = version + 1;
        let tx = conn.unchecked_transaction()?;
        match next {
            1 => v1_create_core_tables(&tx)?,
            2 => v2_create_trash(&tx)?,
            3 => v3_create_boards(&tx)?,
            4 => v4_create_analysis_states(&tx)?,
            5 => v5_create_diy(&tx)?,
            _ => unreachable!("迁移函数缺失：v{next}"),
        }
        tx.execute(
            "INSERT INTO meta(key, value) VALUES('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [next.to_string()],
        )?;
        tx.commit()?;
        version = next;
    }
    Ok(())
}

/// v1：建 meta / settings / decks 三表（tech-design §9.2 M3 行全量列，后续里程碑不再改这三表）。
/// 全部 IF NOT EXISTS：迁移是追加式建表，「表已在、版本标记落后」重跑即无操作、只推
/// 版本号——坏标记自愈，不再误送副本恢复路径（A1 审计 F1）。
fn v1_create_core_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key        TEXT PRIMARY KEY,
            value_json TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS decks (
            id               TEXT PRIMARY KEY,
            name             TEXT NOT NULL,
            mode             TEXT NOT NULL,
            main_nation      TEXT NOT NULL,
            ally_nation      TEXT NOT NULL,
            hq_name          TEXT,
            cards_json       TEXT NOT NULL,
            cover_card_id    TEXT,
            highlighted      INTEGER NOT NULL DEFAULT 0,
            main_cap         INTEGER,
            ally_cap         INTEGER,
            ally_gold_allowed INTEGER,
            created_at       TEXT NOT NULL,
            updated_at       TEXT NOT NULL,
            deleted_at       TEXT
        );",
    )?;
    Ok(())
}

/// v2：统一回收站表（T50）。软删时把条目快照（JSON）写进 trash；恢复 = 按类型写回
/// 原表 + 删 trash 行；彻底删除 = 删 trash 行 + 原表行。`kind` 现只有 'deck'——
/// 白板 / DIY 随 T61 / T81 接入（M7 / M9），不为本轮写死。
fn v2_create_trash(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS trash (
            id         TEXT PRIMARY KEY,
            kind       TEXT NOT NULL,
            name       TEXT NOT NULL,
            payload    TEXT NOT NULL,
            deleted_at TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// v3：测评白板两表（T54；tech-design §9.2 M7 行全量列）。链接存 boards.data_json，
/// 不单设表；board_assets = 外部图片按内容去重的登记行（文件落
/// `用户数据_user/images/<boardId>/`，T59 才写入，表先建）。
fn v3_create_boards(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS boards (
            id         TEXT PRIMARY KEY,
            title      TEXT NOT NULL,
            data_json  TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            deleted_at TEXT
        );

        CREATE TABLE IF NOT EXISTS board_assets (
            id         TEXT PRIMARY KEY,
            board_id   TEXT NOT NULL,
            sha256     TEXT NOT NULL,
            ext        TEXT NOT NULL,
            byte_len   INTEGER NOT NULL,
            created_at TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// v4：数据分析状态表（T71；tech-design §9.2 M8 行全量列）。每卡组一行
/// （deck_id 主键），params_json = 界面参数面原样 JSON（内部字段 store 不解释，
/// boards.data_json 同口径）；「清空导入」= 删行。卡组彻底删除（回收站 purge）
/// 时连带删行（[`crate::decks`] trash 出口），软删/恢复不动它（恢复后参数还在）。
fn v4_create_analysis_states(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS analysis_states (
            deck_id     TEXT PRIMARY KEY,
            params_json TEXT NOT NULL,
            updated_at  TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// v5：DIY 五表（T73；tech-design §9.2 M9 行）。diy_cards 全字段 snake_case 列
/// （旧库 diy_cards 同构，列级对齐便于对照排查；决策 #19 的 JSON 整存口径不适用
/// ——只有版本快照整存 fields_json）。diy_codes = 发号占用表（upsert，双表判重的
/// 另一半）；diy_versions = 全字段快照（revert 回写、历史不删）；diy_templates =
/// 模板预设；diy_packs = 导入包历史。软删只置 deleted_at（回收站快照随 T81 接入；
/// purge 本轮不做，任务书口径）。缩略图不落列——按码派生存盘文件，读侧判存在性。
fn v5_create_diy(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS diy_cards (
            id                TEXT PRIMARY KEY,
            name              TEXT NOT NULL,
            english_name      TEXT NOT NULL DEFAULT '',
            template          TEXT NOT NULL DEFAULT 'unit',
            card_type         TEXT NOT NULL DEFAULT '步兵单位',
            nation            TEXT NOT NULL DEFAULT '04苏联',
            cost              INTEGER,
            action_cost       INTEGER,
            attack            INTEGER,
            defense           INTEGER,
            hq_defense        INTEGER NOT NULL DEFAULT 20,
            rarity            TEXT NOT NULL DEFAULT '普通',
            series            TEXT NOT NULL DEFAULT '基础',
            set_icon          TEXT NOT NULL DEFAULT '基础',
            text              TEXT NOT NULL DEFAULT '',
            keywords_json     TEXT NOT NULL DEFAULT '[]',
            triggers_json     TEXT NOT NULL DEFAULT '[]',
            effects_json      TEXT NOT NULL DEFAULT '[]',
            targets_json      TEXT NOT NULL DEFAULT '[]',
            playable          INTEGER NOT NULL DEFAULT 1,
            image_rel         TEXT,
            type_image_rel    TEXT,
            corner_image_rel  TEXT,
            flash_color       TEXT NOT NULL DEFAULT '金色',
            flash_branch      TEXT NOT NULL DEFAULT '陆军',
            flash_text        TEXT NOT NULL DEFAULT 'white',
            show_number       INTEGER NOT NULL DEFAULT 1,
            symbol_height     REAL NOT NULL DEFAULT 0,
            overall_height    REAL NOT NULL DEFAULT 0,
            art_scale         REAL NOT NULL DEFAULT 1,
            art_height        REAL NOT NULL DEFAULT 1,
            offset_x          REAL NOT NULL DEFAULT 0,
            offset_y          REAL NOT NULL DEFAULT 0,
            name_size         REAL NOT NULL DEFAULT 90,
            name_color_deep   INTEGER NOT NULL DEFAULT 0,
            name_dday         INTEGER NOT NULL DEFAULT 0,
            name_latin_offset REAL NOT NULL DEFAULT 0,
            text_size         REAL NOT NULL DEFAULT 65,
            text_custom       INTEGER NOT NULL DEFAULT 0,
            text_offset       REAL NOT NULL DEFAULT 0,
            text_latin_offset REAL NOT NULL DEFAULT 4,
            keyword_height    REAL NOT NULL DEFAULT 0,
            cost_offset       REAL NOT NULL DEFAULT 0,
            action_offset     REAL NOT NULL DEFAULT 0,
            stat_offset       REAL NOT NULL DEFAULT 0,
            show_country      INTEGER NOT NULL DEFAULT 1,
            country_scale     REAL NOT NULL DEFAULT 1,
            country_offset_x  REAL NOT NULL DEFAULT 0,
            country_offset_y  REAL NOT NULL DEFAULT 0,
            show_category     INTEGER NOT NULL DEFAULT 1,
            category_scale    REAL NOT NULL DEFAULT 1,
            category_offset_x REAL NOT NULL DEFAULT 0,
            category_offset_y REAL NOT NULL DEFAULT 0,
            set_icon_scale    REAL NOT NULL DEFAULT 1,
            set_icon_offset_x REAL NOT NULL DEFAULT 0,
            set_icon_offset_y REAL NOT NULL DEFAULT 0,
            bar_show          INTEGER NOT NULL DEFAULT 0,
            bar_rgb           TEXT NOT NULL DEFAULT '0,0,0',
            show_footer       INTEGER NOT NULL DEFAULT 0,
            footer_text       TEXT NOT NULL DEFAULT '',
            footer_size       REAL NOT NULL DEFAULT 60,
            footer_offset_x   REAL NOT NULL DEFAULT 0,
            footer_offset_y   REAL NOT NULL DEFAULT 0,
            layout_version    INTEGER NOT NULL DEFAULT 2,
            version           INTEGER NOT NULL DEFAULT 1,
            created_at        TEXT NOT NULL,
            updated_at        TEXT NOT NULL,
            deleted_at        TEXT
        );

        CREATE TABLE IF NOT EXISTS diy_codes (
            code      TEXT PRIMARY KEY,
            card_id   TEXT NOT NULL,
            issued_at TEXT NOT NULL,
            note      TEXT
        );

        CREATE TABLE IF NOT EXISTS diy_versions (
            id          TEXT PRIMARY KEY,
            card_id     TEXT NOT NULL,
            version     INTEGER NOT NULL,
            fields_json TEXT NOT NULL,
            created_at  TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_diy_versions_card ON diy_versions(card_id, version);

        CREATE TABLE IF NOT EXISTS diy_templates (
            id         TEXT PRIMARY KEY,
            kind       TEXT NOT NULL DEFAULT 'corner',
            name       TEXT NOT NULL,
            image_rel  TEXT,
            color_rgb  TEXT,
            offset_x   REAL NOT NULL DEFAULT 0,
            offset_y   REAL NOT NULL DEFAULT 0,
            scale      REAL NOT NULL DEFAULT 1,
            text       TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS diy_packs (
            id             TEXT PRIMARY KEY,
            count          INTEGER NOT NULL,
            template_count INTEGER NOT NULL DEFAULT 0,
            created_at     TEXT NOT NULL,
            note           TEXT
        );",
    )?;
    Ok(())
}

/// UTC ISO8601（秒级，`2026-12-12T07:15:30Z`）。civil_from_days（Hinnant）算法，
/// 不引 chrono——kz-core 零时钟纪律下时间戳统一在 store 层产生。
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    iso_from_secs(secs)
}

/// epoch 秒 → UTC ISO8601（同 [`now_iso`] 算法；T83 备份列表显 mtime 用）。
pub fn iso_from_secs(secs: u64) -> String {
    let (days, rem) = (secs / 86400, secs % 86400);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100 + yoe / 400);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// [`Store::open_user_db`] 的返回：句柄 + 自愈信息（None = 本次未触发恢复）。
#[derive(Debug)]
pub struct OpenReport {
    pub store: Store,
    /// 恢复所用安全副本的路径；弹提示由调用方（kz-app toast）做。
    pub recovered_from: Option<std::path::PathBuf>,
}

/// 滚动安全副本保留份数（决策 #22）。
const BACKUP_KEEP: usize = 3;

/// 打开用户库 + 数据安全基线（T26 步骤 3/4）：
/// - 正常打开 → `VACUUM INTO` 一致快照落 `backups_dir/safe-*.db`，滚动留最近 3 份
///   （副本失败只记日志不阻断使用——备份是保险，不是门槛）；
/// - 打开失败（坏库）→ 取最新安全副本覆盖回来（先清 `-wal`/`-shm` 残留，防旧日志污染新库）
///   重开并回报来源；无副本可救时返回原错误。
pub fn open_user_db(db_path: &Path, backups_dir: &Path) -> Result<OpenReport> {
    match Store::open(db_path) {
        Ok(store) => {
            if let Err(e) = make_safety_copy(&store, backups_dir) {
                tracing::warn!(error = %e, "启动安全副本失败（不影响本次使用）");
            }
            prune_backups(backups_dir);
            Ok(OpenReport {
                store,
                recovered_from: None,
            })
        }
        Err(open_err) => {
            let Some(src) = latest_backup(backups_dir) else {
                return Err(open_err);
            };
            // 坏库的 WAL 侧文件会把恢复后的好库再带坏——先清场
            for suffix in ["-wal", "-shm"] {
                let mut p = db_path.as_os_str().to_owned();
                p.push(suffix);
                let _ = std::fs::remove_file(std::path::PathBuf::from(p));
            }
            // 覆盖前把坏库原件改名保留（`{stem}-broken-{millis}.db`，同目录）：
            // 最新坏数据永久可手工抢救（A1 审计 F1）；保留失败只记日志，恢复照常。
            let millis = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let stem = db_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "user".to_owned());
            let broken = db_path.with_file_name(format!("{stem}-broken-{millis}.db"));
            if let Err(e) = std::fs::rename(db_path, &broken) {
                tracing::warn!(error = %e, "坏库原件保留失败（恢复继续）");
            }
            std::fs::copy(&src, db_path)?;
            match Store::open(db_path) {
                Ok(store) => {
                    tracing::warn!(from = %src.display(), "用户库已从安全副本恢复");
                    Ok(OpenReport {
                        store,
                        recovered_from: Some(src),
                    })
                }
                // 副本也救不回来：如实上报副本错误（原错误已无意义）
                Err(e) => Err(e),
            }
        }
    }
}

/// 一致性快照（`VACUUM INTO`，SQLite ≥3.27；bundled 0.40 远新于该版本）。
/// 文件名带毫秒 + 进程内序号：同毫秒多次启动也不冲突（VACUUM INTO 目标必须不存在）。
/// 落盘走 `.tmp` → 校验 → 原子换名（backup.rs 同款纪律，坑 #110；A1 审计 F2）：
/// 半截副本绝不占正式名，永远不会被自愈选中去覆盖主库。
fn make_safety_copy(store: &Store, backups_dir: &Path) -> Result<std::path::PathBuf> {
    std::fs::create_dir_all(backups_dir)?;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("safe-{millis}-{seq:04}.db");
    let dest = backups_dir.join(&name);
    let tmp = backups_dir.join(format!("{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    store
        .conn()
        .execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])?;
    if !crate::backup::backup_valid(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::BadData("安全副本校验失败".to_owned()));
    }
    std::fs::rename(&tmp, &dest)?;
    Ok(dest)
}

/// 最新安全副本 = 文件名字典序最大（`safe-{millis}-{seq}` 天然时间有序）；
/// 选中前过 [`crate::backup::backup_valid`]，无效（半截/损坏）取次新（A1 审计 F2）。
fn latest_backup(backups_dir: &Path) -> Option<std::path::PathBuf> {
    let mut names: Vec<String> = list_backup_names(backups_dir);
    while let Some(n) = names.pop() {
        let p = backups_dir.join(n);
        if crate::backup::backup_valid(&p) {
            return Some(p);
        }
    }
    None
}

/// 滚动保留最近 [`BACKUP_KEEP`] 份；顺带忽略非 `safe-*` 文件（用户自留文件不碰）。
/// 坏份不占保留名额也不参与轮换（backup.rs 同款纪律，坑 #110；A1 审计 F2）。
fn prune_backups(backups_dir: &Path) {
    let mut names = list_backup_names(backups_dir);
    // 新副本在发布前已校验。连坏份一起数也没超限时，无须再逐个打开 SQLite。
    if names.len() <= BACKUP_KEEP {
        return;
    }
    names.retain(|n| crate::backup::backup_valid(&backups_dir.join(n)));
    while names.len() > BACKUP_KEEP {
        let oldest = names.remove(0);
        let _ = std::fs::remove_file(backups_dir.join(oldest));
    }
}

/// 已排序（升序）的 `safe-*.db` 文件名。
fn list_backup_names(backups_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(backups_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("safe-") && n.ends_with(".db"))
        .collect();
    names.sort();
    names
}
