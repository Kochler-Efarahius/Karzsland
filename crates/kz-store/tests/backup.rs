//! T83 备份与恢复（产品 §3.11 / 92-93）：每日判重、7+7 独立轮换、恢复 roundtrip、
//! 坏包换库前拒绝、恢复前安全副本、图片加性写回、WAL 未 checkpoint 内容进备份。
//! 全部临时目录（红线：真实用户数据目录 `userdata/`（旧名 `用户数据_user`）绝不入测）。

mod common;

use std::path::Path;

use common::{deck, temp_dir};
use kz_store::{
    backup_valid, create_backup, daily_backup_needed, list_backups, new_deck_id, open_user_db,
    restore, today_utc, BackupKind, RestoreReport, Store, BACKUP_KEEP,
};

/// 临时库 + 备份目录 + 图片目录（路径不入 Store——backup 模块全路径入参）。
struct Bench {
    dir: std::path::PathBuf,
    db: std::path::PathBuf,
    backups: std::path::PathBuf,
    images: std::path::PathBuf,
}

impl Bench {
    fn new(tag: &str) -> Self {
        let dir = temp_dir(tag);
        let b = Self {
            db: dir.join("user.db"),
            backups: dir.join("backups"),
            images: dir.join("images"),
            dir,
        };
        std::fs::create_dir_all(&b.images).unwrap();
        b
    }

    fn manual_names(&self) -> Vec<String> {
        list_backups(&self.backups)
            .into_iter()
            .filter(|b| b.kind == BackupKind::Manual)
            .map(|b| b.name)
            .collect()
    }

    fn daily_count(&self) -> usize {
        list_backups(&self.backups)
            .into_iter()
            .filter(|b| b.kind == BackupKind::Daily)
            .count()
    }

    fn cleanup(self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// 产品 93 / 旧库 backup_daily store.py:509 判重：同日二次启动不重复建；
/// 当日文件坏了（半成品）当没备过，重建。
#[test]
fn daily_backup_dedup_same_day() {
    let b = Bench::new("daily-dedup");
    let store = Store::open(&b.db).unwrap();
    let today = today_utc();
    assert!(daily_backup_needed(&b.backups, &today), "首次应建");
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    assert!(
        !daily_backup_needed(&b.backups, &today),
        "同日二次启动不应重复建"
    );
    assert_eq!(b.daily_count(), 1);
    // 半成品（截断文件占位）：判重视为没备过。
    drop(store);
    let good = b.backups.join(format!("daily-{today}.db"));
    std::fs::write(&good, b"truncated garbage").unwrap();
    assert!(daily_backup_needed(&b.backups, &today), "坏份应重建");
    b.cleanup();
}

/// 满份轮换（产品 93「最多保留 7 份」）+ 7+7 独立：手动 8 份滚动留 7；
/// 每日与手动各自计数互不挤压。
#[test]
fn manual_rotates_seven_and_daily_independent() {
    let b = Bench::new("rotate-77");
    let store = Store::open(&b.db).unwrap();
    let mut first = String::new();
    for i in 0..BACKUP_KEEP + 1 {
        let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
        if i == 0 {
            first = item.name.clone();
        }
    }
    assert_eq!(b.manual_names().len(), BACKUP_KEEP, "手动应滚动留 7 份");
    assert!(
        !b.manual_names().contains(&first),
        "最早一份应被移除（任务卡：满了先说明会移除最早一份）"
    );
    // 每日备份不打挤手动计数：再建一份每日，手动仍 7。
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    assert_eq!(b.manual_names().len(), BACKUP_KEEP);
    assert_eq!(b.daily_count(), 1);
    drop(store);
    b.cleanup();
}

/// 每日轮换按文件名时间序：8 天的份留最新 7 天（照旧库 dailies[:-keep] 口径）。
#[test]
fn daily_rotates_oldest_by_name_order() {
    let b = Bench::new("rotate-daily");
    let store = Store::open(&b.db).unwrap();
    // 造一份有效库份，复制成 8 个「历史日期」的每日份（同内容合法库）。
    let seed = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    let seed_path = b.backups.join(&seed.name);
    for day in 1..=BACKUP_KEEP + 1 {
        let name = format!("daily-2026010{day}.db");
        std::fs::copy(&seed_path, b.backups.join(&name)).unwrap();
    }
    assert_eq!(b.daily_count(), BACKUP_KEEP + 1);
    // 再触发一次每日创建（今天），滚动应删最旧的 20260101。
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    let dailies = list_backups(&b.backups)
        .into_iter()
        .filter(|x| x.kind == BackupKind::Daily)
        .map(|x| x.name)
        .collect::<Vec<_>>();
    assert_eq!(dailies.len(), BACKUP_KEEP);
    assert!(
        dailies.iter().all(|n| !n.contains("20260101")),
        "最旧一天应被轮换掉，实存 {dailies:?}"
    );
    drop(store);
    b.cleanup();
}

/// 产品 92 字面 roundtrip：建库 → 写数据 → 备份 → 改数据 → 恢复 → 数据回备份时点；
/// 恢复前安全副本（manual 类）在列表里。
#[test]
fn restore_roundtrip_and_safety_copy() {
    let b = Bench::new("restore-roundtrip");
    let mut store = Store::open(&b.db).unwrap();
    let survivor = deck(&new_deck_id(), "要回来的套", "2026-12-12T00:00:00Z");
    store.deck_insert(&survivor).unwrap();
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    // 备份后新增的改动（恢复后应消失）。
    let later = deck(&new_deck_id(), "备份后才建的套", "2026-12-13T00:00:00Z");
    store.deck_insert(&later).unwrap();
    assert_eq!(store.deck_list().unwrap().len(), 2);
    drop(store); // 恢复前释放连接（单写者约定；GUI 侧同款）

    let report = restore(&b.db, &b.images, &b.backups, &item.name).unwrap();
    let RestoreReport { safety, .. } = &report;
    // 安全副本存在（当前库完好备得出）且是 manual 类、比被恢复份新（列表首位）。
    let manuals = b.manual_names();
    assert_eq!(manuals.first().map(String::as_str), safety.as_deref());
    // 数据回到备份时点。
    let store = Store::open(&b.db).unwrap();
    assert_eq!(store.deck_list().unwrap().len(), 1, "备份后的新增应消失");
    assert_eq!(
        store.deck_get(&survivor.id).unwrap().unwrap().name,
        "要回来的套"
    );
    assert!(store.deck_get(&later.id).unwrap().is_none());
    drop(store);
    b.cleanup();
}

/// 坏包在换库之前拒绝（产品 §3.11）：非 SQLite 假份与截断份都拒，主库字节不动。
#[test]
fn bad_backup_rejected_before_swap() {
    let b = Bench::new("bad-reject");
    let mut store = Store::open(&b.db).unwrap();
    let d = deck(&new_deck_id(), "不能丢的套", "2026-12-12T00:00:00Z");
    store.deck_insert(&d).unwrap();
    drop(store);
    let before = std::fs::read(&b.db).unwrap();
    // 假份：合法名字但内容不是 SQLite。
    let fake = b.backups.join("manual-20260101-000000.db");
    std::fs::create_dir_all(&b.backups).unwrap();
    std::fs::write(&fake, b"this is definitely not a sqlite file").unwrap();
    let err = restore(
        &b.db,
        &b.images,
        &b.backups,
        fake.file_name().unwrap().to_str().unwrap(),
    );
    assert!(err.is_err(), "假份必须被拒，实得 {err:?}");
    // 截断份：真 SQLite 头部 + 截尾。
    let store = Store::open(&b.db).unwrap();
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    drop(store);
    let good = std::fs::read(b.backups.join(&item.name)).unwrap();
    std::fs::write(b.backups.join(&item.name), &good[..good.len() / 2]).unwrap();
    let err = restore(&b.db, &b.images, &b.backups, &item.name);
    assert!(err.is_err(), "截断份必须被拒，实得 {err:?}");
    assert_eq!(std::fs::read(&b.db).unwrap(), before, "库文件必须原样未动");
    // 名字闸：路径穿越 / safe-* 一律拒。
    assert!(restore(&b.db, &b.images, &b.backups, "../user.db").is_err());
    assert!(restore(&b.db, &b.images, &b.backups, "safe-123-0000.db").is_err());
    // 好库还在。
    let store = Store::open(&b.db).unwrap();
    assert!(store.deck_get(&d.id).unwrap().is_some());
    drop(store);
    b.cleanup();
}

/// 图片包损坏在换库前拒绝（旧库 restore_backup maintenance.py:77-83 预检同口径）。
#[test]
fn corrupt_images_zip_rejected_before_swap() {
    let b = Bench::new("bad-zip");
    let mut store = Store::open(&b.db).unwrap();
    store
        .deck_insert(&deck(&new_deck_id(), "有图的套", "2026-12-12T00:00:00Z"))
        .unwrap();
    std::fs::write(b.images.join("a.png"), b"pngbytes").unwrap();
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    assert!(item.has_images);
    drop(store);
    let before = std::fs::read(&b.db).unwrap();
    let zip_path = kz_store::images_zip_path(&b.backups.join(&item.name));
    std::fs::write(&zip_path, b"not a zip at all").unwrap();
    let err = restore(&b.db, &b.images, &b.backups, &item.name);
    assert!(err.is_err(), "坏图片包必须换库前拒，实得 {err:?}");
    assert_eq!(std::fs::read(&b.db).unwrap(), before, "库文件必须原样未动");
    b.cleanup();
}

/// 图片加性写回（产品口径）：同名覆盖回备份时点，恢复期新增文件不丢。
#[test]
fn images_restore_is_additive() {
    let b = Bench::new("images-additive");
    let store = Store::open(&b.db).unwrap();
    std::fs::write(b.images.join("a.txt"), b"backup-time-a").unwrap();
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    assert!(item.has_images);
    drop(store);
    // 备份后：改 a、增 b。
    std::fs::write(b.images.join("a.txt"), b"modified-after-backup").unwrap();
    std::fs::write(b.images.join("b.txt"), b"added-after-backup").unwrap();
    restore(&b.db, &b.images, &b.backups, &item.name).unwrap();
    assert_eq!(
        std::fs::read(b.images.join("a.txt")).unwrap(),
        b"backup-time-a",
        "同名应覆盖回备份时点"
    );
    assert_eq!(
        std::fs::read(b.images.join("b.txt")).unwrap(),
        b"added-after-backup",
        "加性写回不得删现有文件"
    );
    b.cleanup();
}

/// WAL 未 checkpoint 的内容必须进备份（VACUUM INTO 独立连接读一致快照）；
/// 换库时 -wal/-shm 残留被清（db.rs 自愈同款纪律），恢复后数据完好。
#[test]
fn wal_contents_backup_and_restore_consistent() {
    let b = Bench::new("wal-swap");
    let mut store = Store::open(&b.db).unwrap();
    let d = deck(&new_deck_id(), "WAL 里的套", "2026-12-12T00:00:00Z");
    store.deck_insert(&d).unwrap();
    // 关键：不关库直接备份（写入还在 WAL 里）。
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    drop(store);
    // 模拟坏库 + 垃圾侧文件。
    std::fs::write(&b.db, b"corrupted").unwrap();
    std::fs::write(b.dir.join("user.db-wal"), b"stale wal").unwrap();
    std::fs::write(b.dir.join("user.db-shm"), b"stale shm").unwrap();
    // 恢复（当前库已坏：安全副本备不出 = None，但恢复照常完成——救援路径不堵）。
    let report = restore(&b.db, &b.images, &b.backups, &item.name).unwrap();
    assert!(
        report.safety.is_none(),
        "坏库应备不出安全副本，实得 {:?}",
        report.safety
    );
    assert!(!b.dir.join("user.db-wal").exists(), "换库必须清 -wal 残留");
    assert!(!b.dir.join("user.db-shm").exists(), "换库必须清 -shm 残留");
    let store = Store::open(&b.db).unwrap();
    assert_eq!(store.deck_get(&d.id).unwrap().unwrap().name, "WAL 里的套");
    drop(store);
    b.cleanup();
}

/// 列表口径：只认 daily-/manual- 前缀 + 完整性过滤（safe-* 不显、坏份剔除），
/// 按名时间序新→旧。
#[test]
fn list_filters_prefixes_and_bad_files() {
    let b = Bench::new("list-filter");
    let store = Store::open(&b.db).unwrap();
    let daily = create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    let manual = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    drop(store);
    // safe-* 与坏份：不进列表。
    std::fs::write(b.backups.join("safe-123-0000.db"), b"whatever").unwrap();
    std::fs::write(b.backups.join("daily-20990101.db"), b"broken").unwrap();
    let items = list_backups(&b.backups);
    let names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec![manual.name, daily.name], "应只含好份、新→旧");
    assert!(!backup_valid(Path::new(
        &b.backups.join("daily-20990101.db")
    )));
    b.cleanup();
}

/// 与 T26 启动安全副本并存：open_user_db 的 safe-* 滚动不受备份轮换影响。
#[test]
fn coexists_with_startup_safety_copies() {
    let b = Bench::new("coexist-safe");
    for i in 0..4 {
        let mut store = open_user_db(&b.db, &b.backups).unwrap().store;
        store
            .deck_insert(&deck(
                &new_deck_id(),
                &format!("套{i}"),
                "2026-12-12T00:00:00Z",
            ))
            .unwrap();
        drop(store);
    }
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    let safe_count = std::fs::read_dir(&b.backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("safe-"))
        .count();
    assert!(safe_count <= 3, "safe-* 滚动照旧 ≤3，实有 {safe_count}");
    let items = list_backups(&b.backups);
    assert_eq!(
        items.iter().filter(|i| i.kind == BackupKind::Daily).count(),
        1
    );
    assert_eq!(
        items
            .iter()
            .filter(|i| i.kind == BackupKind::Manual)
            .count(),
        1
    );
    b.cleanup();
}

/// F5 回归（A1 审计）：当日库份已备但图片 zip 缺失（打包失败过）→ 完整判重必须
/// 视为「未备」，下次启动自动补做；images_root 为空时仅库份即算已备。
/// 注：旧 [`daily_backup_needed`] 保持原签名不动（kz-app 兼容），接线本函数属
/// kz-app 白名单外改动（fix-B1 在案）。
#[test]
fn daily_backup_needed_full_requires_images_zip() {
    let b = Bench::new("daily-images-zip");
    let store = Store::open(&b.db).unwrap();
    let today = today_utc();
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Daily).unwrap();
    // 图片目录为空 → 仅库份已足够。
    assert!(
        !kz_store::daily_backup_needed_full(&b.backups, &today, &b.images),
        "images_root 空 = 仅数据库份已算已备"
    );
    // 模拟当日打包失败现场：zip 缺失（zip_images 失败不落正式名）。
    std::fs::remove_file(kz_store::images_zip_path(
        &b.backups.join(format!("daily-{today}.db")),
    ))
    .unwrap();
    // 图片出现（白板贴图 / DIY 插画落盘）但当日 zip 缺失 → 未备，需重试。
    std::fs::write(b.images.join("board1"), b"img").unwrap();
    assert!(
        kz_store::daily_backup_needed_full(&b.backups, &today, &b.images),
        "当日 zip 缺失必须重试（旧判重只看库份，zip 失败当天零图片备份）"
    );
    // zip 补上 → 已备。
    std::fs::write(
        kz_store::images_zip_path(&b.backups.join(format!("daily-{today}.db"))),
        b"zip",
    )
    .unwrap();
    assert!(!kz_store::daily_backup_needed_full(
        &b.backups, &today, &b.images
    ));
    drop(store);
    b.cleanup();
}

// ───────── T85 收口批回归：三缺陷（0 字节 stray / prune 计入损坏件 / 同秒撞名自删） ─────────

/// restore 到不存在的名字：400 拒绝且不在备份目录留 0 字节 stray
/// （`backup_valid` 曾对缺失路径 `Connection::open` 自动建档）。
#[test]
fn restore_missing_name_leaves_no_stray_file() {
    let b = Bench::new("restore-missing-stray");
    std::fs::create_dir_all(&b.backups).unwrap();
    {
        let store = Store::open(&b.db).unwrap();
        drop(store);
    }
    let before: Vec<String> = std::fs::read_dir(&b.backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let err = restore(&b.db, &b.images, &b.backups, "manual-20990101-000000.db")
        .expect_err("不存在的备份必须拒绝");
    assert!(err.to_string().contains("不存在或已损坏"));
    let after: Vec<String> = std::fs::read_dir(&b.backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(before, after, "拒绝路径不得改动备份目录（0 字节 stray）");
    assert!(
        !b.backups.join("manual-20990101-000000.db").exists(),
        "0 字节残留文件"
    );
    b.cleanup();
}

/// 轮换只数有效份：目录里的损坏 .db 不占保留名额（有效份不被提前挤掉）。
#[test]
fn prune_ignores_corrupt_files_for_keep_budget() {
    let b = Bench::new("prune-corrupt-budget");
    {
        let store = Store::open(&b.db).unwrap();
        drop(store);
    }
    for _ in 0..BACKUP_KEEP {
        create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    }
    // 注入损坏份（合法名形状，内容垃圾）。
    std::fs::write(b.backups.join("manual-20900101-000000.db"), b"garbage").unwrap();
    create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    let valid = b.manual_names();
    assert_eq!(
        valid.len(),
        BACKUP_KEEP,
        "损坏份占名额会把有效份挤到 {BACKUP_KEEP} 以下"
    );
    assert!(
        valid.iter().all(|n| n != "manual-20900101-000000.db"),
        "损坏份不出现在有效列表"
    );
    b.cleanup();
}

/// `prune_backups` 的 `exclude` 豁免：刚建的一份不在本轮被自删
/// （同秒撞名复用腾空 plain 名的时序下，新份按时间序最旧）。
#[test]
fn prune_excludes_freshly_created_name() {
    use kz_store::prune_backups;
    let b = Bench::new("prune-exclude");
    std::fs::create_dir_all(&b.backups).unwrap();
    {
        let store = Store::open(&b.db).unwrap();
        drop(store);
    }
    // 手工铺满 7 份有效旧件（时间序递增的合法名，内容用真实快照）。
    for i in 0..BACKUP_KEEP {
        let name = format!("manual-2026010{i}-000000.db");
        let tmp = b.backups.join(format!("{name}.tmp"));
        let conn = rusqlite_like_seed(&tmp);
        drop(conn);
        std::fs::rename(&tmp, b.backups.join(&name)).unwrap();
    }
    let fresh = "manual-20990101-000000.db";
    let tmp = b.backups.join(format!("{fresh}.tmp"));
    {
        let conn = rusqlite_like_seed(&tmp);
        drop(conn);
    }
    std::fs::rename(&tmp, b.backups.join(fresh)).unwrap();
    prune_backups(&b.backups, BackupKind::Manual, BACKUP_KEEP, Some(fresh));
    assert!(b.backups.join(fresh).exists(), "豁免名必须存活");
    assert_eq!(b.manual_names().len(), BACKUP_KEEP, "总量仍封顶 7");
    b.cleanup();
}

/// 最小合法库种子（meta 表存在 = backup_valid 过）。
fn rusqlite_like_seed(path: &std::path::Path) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value_json TEXT);")
        .unwrap();
    conn
}

/// fix-B2（A8 / R5 专项）：恢复覆盖必须原子——先整拷到同目录临时文件再换名，
/// 拷贝失败主库字节原样不动（此前 `fs::copy` 直盖主库，中途失败留半截库且
/// `-wal`/`-shm` 已被删）；成功路径无临时文件残留、数据回备份时点。
#[test]
fn restore_swap_is_atomic_on_copy_failure() {
    let b = Bench::new("restore-atomic");
    let mut store = Store::open(&b.db).unwrap();
    let d = deck(&new_deck_id(), "要保住的套", "2026-12-12T00:00:00Z");
    store.deck_insert(&d).unwrap();
    let item = create_backup(&b.db, &b.images, &b.backups, BackupKind::Manual).unwrap();
    // 备份后的改动（恢复成功后应消失；拷贝失败后必须原样还在）。
    let later = deck(&new_deck_id(), "备份后的套", "2026-12-13T00:00:00Z");
    store.deck_insert(&later).unwrap();
    drop(store);
    let before = std::fs::read(&b.db).unwrap();
    // 堵死临时文件落点（换名用的同目录路径上放一个目录）→ 整拷第一步失败。
    let tmp = b.db.with_extension("db.restore-tmp");
    std::fs::create_dir(&tmp).unwrap();
    let err = restore(&b.db, &b.images, &b.backups, &item.name);
    assert!(err.is_err(), "拷贝失败必须整体失败，实得 {err:?}");
    assert_eq!(
        std::fs::read(&b.db).unwrap(),
        before,
        "拷贝失败主库字节必须原样（不留半截库）"
    );
    std::fs::remove_dir(&tmp).unwrap();
    // 清障后正常恢复：数据回备份时点，且无临时文件残留。
    restore(&b.db, &b.images, &b.backups, &item.name).unwrap();
    assert!(!tmp.exists(), "成功路径不得留 .restore-tmp 残留");
    let store = Store::open(&b.db).unwrap();
    assert!(store.deck_get(&d.id).unwrap().is_some());
    assert!(
        store.deck_get(&later.id).unwrap().is_none(),
        "正常恢复回备份时点"
    );
    drop(store);
    b.cleanup();
}
