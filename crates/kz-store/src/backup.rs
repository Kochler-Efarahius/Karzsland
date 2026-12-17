//! 备份与恢复（T83 / 产品 §3.11 / 产品 92-93）。
//!
//! 口径（决策 #114⑤ 与任务卡已拍板）：
//! - 每天第一次启动自动备份（每日类）+ 手动「立即备份」另计，**各滚动保留 7 份**
//!   （[`BACKUP_KEEP`]）；与决策 #22 启动安全副本（`safe-*`，[`crate::db`]）并存
//!   ——安全副本静默无界面，本模块两类有界面（设置页备份列表只显示 daily-/manual-）。
//! - 文件名：`daily-{YYYYMMDD}.db` / `manual-{YYYYMMDD}-{HHMMSS}.db`（同秒撞名加
//!   `-n` 序号；时间戳 UTC——`now_iso` 同纪律），图片包 = 同名 `.db` → `.images.zip`
//!   （旧库 `_images_zip_path` maintenance.py:17 同法）。
//! - 数据库快照 = `VACUUM INTO`（独立连接读一致快照，含 WAL 未 checkpoint 内容；
//!   先写 `.tmp` 校验后原子换名——旧库 `_backup_to` store.py:448 口径）。
//! - 恢复 = 名字校验 → 坏包拒绝（库与图片 zip 都在换库前验）→ 自动安全副本
//!   （manual 类入列表，旧库 restore_backup store.py:73 同口径）→ 覆盖主文件
//!   （整拷同目录临时文件 + 原子换名——fix-B2，中途失败主库不动）→ 清
//!   `-wal`/`-shm` 残留（[`crate::db`] 自愈同款纪律）→ 图片**加性解包**（只覆盖
//!   同名、不删现有文件；越界名字跳过）。
//! - 图片包范围 = [`images_root`] 整目录（白板 `images/<boardId>/` + DIY 插画
//!   `images/diy/`——DIY 插画是用户上传内容不可再生，随库一起走；可再生缓存
//!   在 `cache/` 不在 images_root 下，天然不入包）。zip 用 Stored（T40「zip 零增量」
//!   口径，与 packs.rs 同款 features），旧版 Python zipfile 可读。
//!
//! 本模块零 GUI 依赖、不持有 [`crate::Store`]（全部路径入参）——调用方（kz-app）
//! 负责换库前释放自己的连接（Connection 单写者约定 §2.3）。

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::{Error, Result};

/// 每日 / 手动各保留份数（产品 93「最多保留 7 份」；手动满 7 由调用方先确认再建）。
pub const BACKUP_KEEP: usize = 7;

/// 打开库后等待锁的最长时间（与 [`crate::db::Store::open`] 同值；备份与业务并发
/// 时 VACUUM INTO 等读锁不至于立即失败）。
const BUSY_TIMEOUT_MS: u64 = 5000;

/// 备份类别（列表两类；`safe-*` 启动安全副本不归本模块管）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupKind {
    /// 每天第一次启动自动建（文件名 `daily-` 前缀，按天判重）。
    Daily,
    /// 「立即备份」手动建（`manual-` 前缀，带时分秒）。
    Manual,
}

impl BackupKind {
    /// 文件名前缀（含 `-`）。
    fn prefix(self) -> &'static str {
        match self {
            BackupKind::Daily => "daily-",
            BackupKind::Manual => "manual-",
        }
    }
}

/// 一份备份的列表行（设置页备份列表 / 信息行数据源）。
#[derive(Clone, Debug)]
pub struct BackupItem {
    /// 备份主文件名（`daily-….db` / `manual-….db`；恢复入口用）。
    pub name: String,
    pub kind: BackupKind,
    /// 备份文件修改时间（UTC ISO8601 秒级，`2026-12-17T09:30:11Z`；显示层转写）。
    pub modified: String,
    /// 主文件字节数（不含图片包；图片包大小不单列——列表口径只显「含图片」）。
    pub size: u64,
    /// 图片包（同名 `.images.zip`）是否在。
    pub has_images: bool,
}

/// [`restore`] 的回报：安全副本名 + 图片写回情况。
#[derive(Clone, Debug)]
pub struct RestoreReport {
    /// 恢复前自动做的安全副本（manual 类，已在备份列表里）。None = 当前库已损坏
    /// 备不出安全副本——恢复是坏库救援路径，此处失败不阻断恢复（拍板：偏离旧库
    /// store.py:73 的「安全副本失败即中止」——那会堵死坏库自救；db.rs 自愈同精神）。
    pub safety: Option<String>,
    pub images_included: bool,
    /// 加性写回的图片文件数。
    pub images_restored: usize,
    /// 图片写回失败原因（库已换成功，不阻断恢复——旧库 restore_backup
    /// maintenance.py:115「已恢复 DB，图片失败要显式报告」同口径）。
    pub image_error: Option<String>,
}

// ─────────────────────────── 判重 / 列表 ───────────────────────────

/// 今天（UTC `YYYYMMDD`）是否还没有每日备份（照旧库 `backup_daily` store.py:509
/// 判重机制：当日文件存在**且校验通过**才算已备——半成品当没备过，重建）。
pub fn daily_backup_needed(backups_dir: &Path, today: &str) -> bool {
    let target = backups_dir.join(format!("daily-{today}.db"));
    !target.exists() || !backup_valid(&target)
}

/// 今天（UTC `YYYYMMDD`）是否还没有每日备份（完整口径，A1 审计 F5）：库份不存在
/// 或无效 = 未备；库份有效且 `images_root` 非空时还要求同名 `.images.zip` 在——
/// 图片包当天打包失败过则判「未备」，下次启动自动补做（旧 [`daily_backup_needed`]
/// 只看库份，zip 失败当天零图片备份）。
///
/// 调用方应优先用本函数；`kz-app` 启动线程接线本函数属白名单外改动（fix-B1 在案）。
pub fn daily_backup_needed_full(backups_dir: &Path, today: &str, images_root: &Path) -> bool {
    let target = backups_dir.join(format!("daily-{today}.db"));
    if !target.exists() || !backup_valid(&target) {
        return true;
    }
    images_root_non_empty(images_root) && !images_zip_path(&target).exists()
}

/// 目录是否存在且至少有一个条目（顶层一眼判定；images_root 的图片都在子目录下）。
fn images_root_non_empty(root: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(root) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).next().is_some()
}

/// 今天（UTC `YYYYMMDD`）——每日判重入参（时间戳统一 store 层产生，同 [`crate::now_iso`] 纪律）。
pub fn today_utc() -> String {
    let (day, _) = stamp_from_secs(unix_secs_now());
    day
}

/// 备份列表：只认 `daily-` / `manual-` 前缀；坏文件（截断 / 非 SQLite / meta 表
/// 打不开）剔除并日志（旧库 `list_backups` maintenance.py:46 同口径，校验式
/// `_backup_valid` 换成本仓 meta 表）。按内嵌时间戳新→旧（[`name_sort_key`]）。
pub fn list_backups(backups_dir: &Path) -> Vec<BackupItem> {
    let Ok(rd) = std::fs::read_dir(backups_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(kind) = kind_of_name(&name) else {
            continue;
        };
        let path = backups_dir.join(&name);
        if !backup_valid(&path) {
            tracing::warn!(name = %name, "备份文件校验失败，已从列表剔除");
            continue;
        }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        items.push(BackupItem {
            kind,
            name,
            modified: mtime_iso(&path),
            size,
            has_images: images_zip_path(&path).exists(),
        });
    }
    items.sort_by_key(|i| std::cmp::Reverse(name_sort_key(&i.name)));
    items
}

// ─────────────────────────── 创建 ───────────────────────────

/// 创建一份备份（数据库 `VACUUM INTO` 快照 + [`images_root`] 整目录 zip），随后
/// 按 [`BACKUP_KEEP`] 轮换该类别。库源损坏时 `VACUUM INTO` 直接报错（坏库备不出
/// 好份，现有备份不受影响）。
pub fn create_backup(
    db_path: &Path,
    images_root: &Path,
    backups_dir: &Path,
    kind: BackupKind,
) -> Result<BackupItem> {
    std::fs::create_dir_all(backups_dir)?;
    let (day, hms) = stamp_from_secs(unix_secs_now());
    let name = match kind {
        BackupKind::Daily => format!("daily-{day}.db"),
        BackupKind::Manual => {
            let mut n = format!("manual-{day}-{hms}.db");
            let mut seq = 1;
            while backups_dir.join(&n).exists() {
                n = format!("manual-{day}-{hms}-{seq}.db");
                seq += 1;
            }
            n
        }
    };
    let target = backups_dir.join(&name);
    // 一致快照落 .tmp → 校验 → 原子换名（旧库 `_backup_to` store.py:448-478 口径：
    // 半成品绝不落在正式名上被当成有效备份）。VACUUM INTO 目标必须不存在。
    let tmp = backups_dir.join(format!("{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    {
        let conn = Connection::open(db_path)?;
        conn.busy_timeout(std::time::Duration::from_millis(BUSY_TIMEOUT_MS))?;
        conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])?;
    }
    if !backup_valid(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::BadData("备份快照校验失败".to_owned()));
    }
    std::fs::rename(&tmp, &target)?;
    // 图片包：images_root 不存在 = 仅数据库（旧库 `_zip_images` maintenance.py:36
    // 同口径）；打包失败只告警不阻断（库份已落，备份是保险不是门槛）。
    let zip_path = images_zip_path(&target);
    let has_images = images_root.exists() && zip_images(images_root, &zip_path).is_ok();
    if images_root.exists() && !has_images {
        tracing::warn!(zip = %zip_path.display(), "图片打包失败，本份仅数据库");
    }
    prune_backups(backups_dir, kind, BACKUP_KEEP, Some(&name));
    Ok(BackupItem {
        kind,
        modified: mtime_iso(&target),
        size: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0),
        has_images,
        name,
    })
}

/// 滚动轮换：`kind` 类超过 `keep` 份时从最旧开始删（主文件 + 图片包成对删）。
/// 时间序 = [`name_sort_key`]（内嵌时间戳，同秒 `-n` 序号保持创建序）。
/// 损坏文件不占保留名额也不参与轮换（`create_backup` 刚落的一份经 `exclude`
/// 豁免——同秒撞名复用被轮换腾空的 plain 名时，否则新份会在序上最旧被本轮自删）。
pub fn prune_backups(backups_dir: &Path, kind: BackupKind, keep: usize, exclude: Option<&str>) {
    let prefix = kind.prefix();
    let Ok(rd) = std::fs::read_dir(backups_dir) else {
        return;
    };
    let mut names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && n.ends_with(".db"))
        .filter(|n| backup_valid(&backups_dir.join(n)))
        .collect();
    names.retain(|n| Some(n.as_str()) != exclude);
    let cap = keep.saturating_sub(usize::from(exclude.is_some()));
    names.sort_by_key(|n| name_sort_key(n));
    while names.len() > cap {
        let oldest = names.remove(0);
        let db = backups_dir.join(&oldest);
        let _ = std::fs::remove_file(&db);
        let _ = std::fs::remove_file(images_zip_path(&db));
    }
}

// ─────────────────────────── 恢复 ───────────────────────────

/// 恢复一份备份到 `db_path`（调用方必须先释放自己的库连接——单写者约定）。
/// 任何失败都发生在换库之前（坏包拒绝），或换库本身以同目录临时文件 + 原子
/// 换名完成（fix-B2：拷贝 / 换名失败删临时文件，`db_path` 与 `-wal`/`-shm`
/// 原样不动——中途失败不留半截主库）。
pub fn restore(
    db_path: &Path,
    images_root: &Path,
    backups_dir: &Path,
    name: &str,
) -> Result<RestoreReport> {
    // 名字闸（旧库 restore_backup maintenance.py:64 同口径，路径拼接天然安全）。
    if kind_of_name(name).is_none() {
        return Err(Error::BadData("备份文件名非法".to_owned()));
    }
    let target = backups_dir.join(name);
    if !backup_valid(&target) {
        return Err(Error::BadData("备份不存在或已损坏".to_owned()));
    }
    // 图片包换库前整包预读（zip 读侧随读验 CRC——坏包在动库之前就拒绝）。
    let zip_path = images_zip_path(&target);
    let images_included = zip_path.exists();
    if images_included {
        precheck_images_zip(&zip_path)?;
    }
    // 恢复前安全副本（manual 类，静默入列表；旧库 store.py:73 口径）——尽力而为：
    // 当前库坏到备不出来时照常恢复（恢复正是救援动作），安全副本记 None。
    let safety = match create_backup(db_path, images_root, backups_dir, BackupKind::Manual) {
        Ok(item) => Some(item.name),
        Err(e) => {
            tracing::warn!(error = %e, "恢复前安全副本失败（继续恢复）");
            None
        }
    };
    // 换库（fix-B2 原子覆盖）：先把备份整拷到**同目录临时文件**（同卷 rename 才
    // 原子），拷贝 / 换名任一步失败 → 删临时文件、主库与其 `-wal`/`-shm` 原样
    // 不动——中途失败（磁盘满 / 文件锁）不再留半截主库，docstring 与界面
    // 「当前库未受影响」在换库这一步也成立。换名成功后再清旧库 `-wal`/`-shm`
    // 残留（旧日志会污染新库，db.rs 自愈同款纪律；单写者约定下调用方在 restore
    // 返回前不会重开库，时机后移不引入并发打开）。
    let tmp = db_path.with_extension("db.restore-tmp");
    let swapped = std::fs::copy(&target, &tmp).and_then(|_| std::fs::rename(&tmp, db_path));
    if let Err(e) = swapped {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    for suffix in ["-wal", "-shm"] {
        let mut p = db_path.as_os_str().to_owned();
        p.push(suffix);
        if let Err(e) = std::fs::remove_file(PathBuf::from(p)) {
            tracing::warn!(error = %e, file = %db_path.display(), "旧库 -wal/-shm 残留清理失败");
        }
    }
    // 图片加性写回（只覆盖同名 / 新增，不删现有文件；失败已换库，显式回报）。
    let (images_restored, image_error) = if images_included {
        match restore_images(&zip_path, images_root) {
            Ok(n) => (n, None),
            Err(e) => (0, Some(e.to_string())),
        }
    } else {
        (0, None)
    };
    Ok(RestoreReport {
        safety,
        images_included,
        images_restored,
        image_error,
    })
}

/// 备份主文件可否当恢复源：SQLite 能打开且 `meta` 表可查（schema 行存在性
/// 由 [`crate::db`] 迁移链负责——旧版本份恢复时自动迁移到最新）。
pub fn backup_valid(path: &Path) -> bool {
    // 不存在先短路：`Connection::open` 对缺失路径会自动建 0 字节新档
    // （T85 取证踩到：restore 到不存在的名字会在备份目录留 stray 文件）。
    if !path.is_file() {
        return false;
    }
    let Ok(conn) = Connection::open(path) else {
        return false;
    };
    let ok = conn
        .busy_timeout(std::time::Duration::from_millis(BUSY_TIMEOUT_MS))
        .is_ok()
        && conn
            .query_row("SELECT COUNT(*) FROM meta", [], |r| r.get::<_, i64>(0))
            .is_ok();
    drop(conn); // 显式关：读侧不留 -wal/-shm 现场
    ok
}

/// 备份库对应的图片包路径（`{name}.db` → `{name}.images.zip`；旧库
/// `_images_zip_path` maintenance.py:17 同法）。
pub fn images_zip_path(db_path: &Path) -> PathBuf {
    let mut s = db_path.as_os_str().to_owned();
    s.push(".images.zip");
    PathBuf::from(s)
}

// ─────────────────────────── 内部 ───────────────────────────

/// 名字 → 类别（仅 `daily-…​.db` / `manual-….db`，主体限字母数字与 `-`——
/// 非法名在列表与恢复两个入口都被拒）。
fn kind_of_name(name: &str) -> Option<BackupKind> {
    for (prefix, kind) in [
        ("daily-", BackupKind::Daily),
        ("manual-", BackupKind::Manual),
    ] {
        let Some(rest) = name.strip_prefix(prefix) else {
            continue;
        };
        let Some(stem) = rest.strip_suffix(".db") else {
            continue;
        };
        if !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Some(kind);
        }
    }
    None
}

/// [`images_root`] 整目录打包（Stored；相对路径正斜杠，zip 惯例）。
fn zip_images(root: &Path, target: &Path) -> Result<()> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let tmp = target.with_extension("zip.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let f = std::fs::File::create(&tmp)?;
        let mut zw = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default();
        for (rel, abs) in &files {
            zw.start_file(rel.as_str(), opt).map_err(zip_err)?;
            let mut src = std::fs::File::open(abs)?;
            std::io::copy(&mut src, &mut zw)
                .map_err(|e| Error::BadData(format!("zip 写入失败：{e}")))?;
        }
        zw.finish().map_err(zip_err)?;
    }
    std::fs::rename(&tmp, target)?;
    Ok(())
}

fn collect_files(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_files(&p, root, out);
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let Ok(rel) = p.strip_prefix(root) else {
            continue;
        };
        out.push((rel.to_string_lossy().replace('\\', "/"), p));
    }
}

/// 换库前的图片包预读：逐条目整读（zip 读侧随读验 CRC），坏包在这里报错。
fn precheck_images_zip(zip_path: &Path) -> Result<()> {
    let f = std::fs::File::open(zip_path)?;
    let mut ar =
        zip::ZipArchive::new(f).map_err(|_| Error::BadData("备份图片 zip 已损坏".to_owned()))?;
    for i in 0..ar.len() {
        let mut e = ar
            .by_index(i)
            .map_err(|_| Error::BadData("备份图片 zip 已损坏".to_owned()))?;
        if e.is_dir() {
            continue;
        }
        let mut sink = Vec::new();
        e.read_to_end(&mut sink)
            .map_err(|_| Error::BadData("备份图片 zip 已损坏".to_owned()))?;
    }
    Ok(())
}

/// 加性解包：只写同名覆盖 / 新增文件，不删现有内容（产品口径「加性写回」）。
/// 越界名（绝对路径 / `..`）跳过——旧库 maintenance.py:107-110 的 relative_to
/// 同防线，这里用 zip crate 的 `enclosed_name`。
fn restore_images(zip_path: &Path, root: &Path) -> Result<usize> {
    std::fs::create_dir_all(root)?;
    let f = std::fs::File::open(zip_path)?;
    let mut ar =
        zip::ZipArchive::new(f).map_err(|_| Error::BadData("备份图片 zip 已损坏".to_owned()))?;
    let mut n = 0;
    for i in 0..ar.len() {
        let mut e = ar
            .by_index(i)
            .map_err(|_| Error::BadData("备份图片 zip 已损坏".to_owned()))?;
        if e.is_dir() {
            continue;
        }
        // 越界名（绝对路径 / `..` / 空名）跳过。
        let Some(rel) = e.enclosed_name() else {
            continue;
        };
        let dest = root.join(rel);
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut e, &mut out)?;
        n += 1;
    }
    Ok(n)
}

fn zip_err(e: zip::result::ZipError) -> Error {
    Error::BadData(format!("zip 操作失败：{e}"))
}

/// 文件名内嵌时间戳 → 排序键（日期, 时分秒, 同秒序号），值升序 = 创建时间升序。
/// 不用文件名字典序的原因：同秒撞名的 `-n` 序号在 ASCII 里排在 `.db` 的 `.` 之前
/// （`X-1.db` < `X.db`），字典序会把创建序倒过来。
fn name_sort_key(name: &str) -> (i64, i64, i64) {
    let stem = name.trim_end_matches(".db");
    let stem = stem.split_once('-').map(|(_, rest)| rest).unwrap_or(stem);
    let mut it = stem.split('-');
    let date = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let time = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let seq = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (date, time, seq)
}

fn unix_secs_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// epoch 秒 →（UTC `YYYYMMDD`，`HHMMSS`）。civil_from_days（Hinnant）算法，
/// 与 [`crate::db::now_iso`] 同源口径（不引 chrono）。
fn stamp_from_secs(secs: u64) -> (String, String) {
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
    (
        format!("{year:04}{month:02}{day:02}"),
        format!("{:02}{:02}{:02}", rem / 3600, rem % 3600 / 60, rem % 60),
    )
}

/// 文件 mtime → UTC ISO8601（秒级，`2026-12-17T09:30:11Z`；取不到 = epoch）。
fn mtime_iso(path: &Path) -> String {
    let secs = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    crate::db::iso_from_secs(secs)
}

// ─────────────────────────── 测试（临时目录） ───────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_name_gate() {
        assert_eq!(kind_of_name("daily-20261217.db"), Some(BackupKind::Daily));
        assert_eq!(
            kind_of_name("manual-20261217-093011.db"),
            Some(BackupKind::Manual)
        );
        assert_eq!(
            kind_of_name("manual-20261217-093011-2.db"),
            Some(BackupKind::Manual)
        );
        assert_eq!(kind_of_name("safe-123-0000.db"), None);
        assert_eq!(kind_of_name("daily-20261217.db.tmp"), None);
        assert_eq!(kind_of_name("../user.db"), None);
        assert_eq!(kind_of_name("daily-.db"), None);
    }

    #[test]
    fn stamp_matches_now_iso_shape() {
        // 与 db::iso_from_secs 同一天（同源算法口径，双向可拼）。
        let secs = 1_797_483_600u64; // 2026-12-17T05:00:00Z
        let iso = crate::db::iso_from_secs(secs);
        assert_eq!(iso, "2026-12-17T05:00:00Z");
        let (day, hms) = stamp_from_secs(secs);
        assert_eq!(day, "20261217");
        assert_eq!(hms, "050000");
    }
}
