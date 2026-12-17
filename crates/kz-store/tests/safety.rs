//! T26 数据安全基线（决策 #22）：启动滚动安全副本 ≤3 份；坏库自愈换副本并回报；
//! 恢复前清 `-wal`/`-shm` 残留；无副本可救时如实报错。

mod common;

use common::{deck, temp_dir};
use kz_store::{new_deck_id, open_user_db};

#[test]
fn rolling_backups_keep_at_most_three() {
    let dir = temp_dir("safety_roll");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    for i in 0..5 {
        let mut store = open_user_db(&db, &backups).unwrap().store;
        // 写点数据推进库内容，防全空库同快照
        store
            .deck_insert(&deck(
                &new_deck_id(),
                &format!("套{i}"),
                "2026-12-12T00:00:00Z",
            ))
            .unwrap();
        drop(store); // 关库再开 = 一次「启动」
    }

    let n = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("safe-"))
        .count();
    assert!(n <= 3, "backups/ 必须滚动保留 ≤3 份，实有 {n}");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn corrupt_db_recovers_from_backup_with_data() {
    let dir = temp_dir("safety_recover");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    // 第一轮：正常启动 + 写入（此刻的启动快照还是空库）
    let d = {
        let mut store = open_user_db(&db, &backups).unwrap().store;
        let d = deck(&new_deck_id(), "要活下来的套", "2026-12-12T00:00:00Z");
        store.deck_insert(&d).unwrap();
        d
    }; // drop = 正常关闭（wal checkpoint）

    // 第二轮：再启动一次——本轮启动快照才捕获第一轮写入的数据
    drop(open_user_db(&db, &backups).unwrap());

    // 第二轮：把库写坏（模拟手改/磁盘损坏），并埋假 -wal/-shm 垃圾
    std::fs::write(&db, b"this is definitely not a sqlite file").unwrap();
    std::fs::write(dir.join("user.db-wal"), b"stale wal garbage").unwrap();
    std::fs::write(dir.join("user.db-shm"), b"stale shm garbage").unwrap();

    let report = open_user_db(&db, &backups).unwrap();
    let src = report.recovered_from.expect("必须回报恢复来源");
    assert!(src.starts_with(&backups));
    let got = report
        .store
        .deck_get(&d.id)
        .unwrap()
        .expect("数据必须从副本回来");
    assert_eq!(got.name, "要活下来的套");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn corrupt_db_without_backup_reports_error() {
    let dir = temp_dir("safety_nobackup");
    let db = dir.join("user.db");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&db, b"corrupt from the very start").unwrap();

    let err = open_user_db(&db, &dir.join("backups")).unwrap_err();
    assert!(
        matches!(
            err,
            kz_store::Error::Sqlite(_) | kz_store::Error::UnrecognizedSchema
        ),
        "无副本可救时返回原错误，实得 {err:?}"
    );

    std::fs::remove_dir_all(&dir).ok();
}

// ===== B1 修复批（A1 审计 F1/F2）：迁移冲突不走副本恢复；坏库原件保留；副本三纪律 =====

/// F1 情形①：版本标记落后于已存在的表（手改/异常）= 数据完好，重跑迁移应自愈，
/// 绝不送副本恢复（否则快照之后的写入被旧快照整库覆盖丢掉）。
#[test]
fn migrate_marker_behind_keeps_data_without_recovery() {
    let dir = temp_dir("safety_marker_behind");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    let d = {
        let mut store = open_user_db(&db, &backups).unwrap().store;
        let d = deck(&new_deck_id(), "标记落后也该在", "2026-12-12T00:00:00Z");
        store.deck_insert(&d).unwrap();
        d
    }; // drop = 关库

    // 手改版本标记：标成 2，但 boards / analysis_states / DIY 表都已在（F1 情形）。
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute(
            "UPDATE meta SET value = '2' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    }

    let report = open_user_db(&db, &backups).unwrap();
    assert!(
        report.recovered_from.is_none(),
        "标记落后 = 数据完好，不得走副本恢复（实得 {:?}）",
        report.recovered_from
    );
    let got = report
        .store
        .deck_get(&d.id)
        .unwrap()
        .expect("快照之后的写入必须原样保住");
    assert_eq!(got.name, "标记落后也该在");
    // 标记自愈：重跑迁移后应推回最新版（与 user_db.rs 同口径，现 = 5）。
    let v: String = report
        .store
        .conn()
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(v, "5", "迁移应把落后标记推回最新");

    std::fs::remove_dir_all(&dir).ok();
}

/// F1 情形②：真坏库走副本覆盖回退时，坏库原件必须先改名保留（最新坏数据可手工
/// 抢救），不得直接覆盖销毁。
#[test]
fn recovery_preserves_broken_original() {
    let dir = temp_dir("safety_broken_keep");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    {
        let mut store = open_user_db(&db, &backups).unwrap().store;
        store
            .deck_insert(&deck(&new_deck_id(), "占位", "2026-12-12T00:00:00Z"))
            .unwrap();
    }
    drop(open_user_db(&db, &backups).unwrap()); // 再启动一轮，副本带上数据

    let corrupt = b"this is definitely not a sqlite file".to_vec();
    std::fs::write(&db, &corrupt).unwrap();

    let report = open_user_db(&db, &backups).unwrap();
    assert!(report.recovered_from.is_some(), "坏库必须从副本恢复");
    // 坏库原件 = `user-broken-*.db` 保留在库目录，字节与原坏件一致。
    let mut kept: Option<std::path::PathBuf> = None;
    for e in std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("user-broken-") && name.ends_with(".db") {
            kept = Some(e.path());
        }
    }
    let kept = kept.expect("覆盖回退前必须保留坏库原件 user-broken-*.db");
    assert_eq!(
        std::fs::read(&kept).unwrap(),
        corrupt,
        "保留的必须是坏库原件"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// F2 情形①：字典序最新的半截副本（VACUUM INTO 中途断电残留）不得被自愈选中；
/// 必须绕过它落到下一份有效副本。
#[test]
fn recovery_skips_corrupt_latest_copy() {
    let dir = temp_dir("safety_skip_bad_copy");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    let d = {
        let mut store = open_user_db(&db, &backups).unwrap().store;
        let d = deck(&new_deck_id(), "要活下来的套", "2026-12-12T00:00:00Z");
        store.deck_insert(&d).unwrap();
        d
    };
    drop(open_user_db(&db, &backups).unwrap()); // 最新有效副本已含数据

    std::fs::write(&db, b"corrupt main db").unwrap();
    // 半截副本：字典序最大（真实名形状 safe-{millis}-{seq}，垃圾份排最后）。
    std::fs::write(
        backups.join("safe-99999999999999999-9999.db"),
        b"truncated garbage",
    )
    .unwrap();

    let report = open_user_db(&db, &backups).expect("必须绕过坏份从有效副本恢复");
    let src = report.recovered_from.expect("必须回报恢复来源");
    assert_ne!(
        src.file_name().unwrap().to_string_lossy(),
        "safe-99999999999999999-9999.db",
        "垃圾份不得被选为恢复源"
    );
    assert!(
        report.store.deck_get(&d.id).unwrap().is_some(),
        "数据必须从有效副本回来"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// F2 情形②：轮换不数坏份——垃圾副本不占 3 个名额，有效副本保满。
#[test]
fn corrupt_safe_copy_does_not_consume_rotation_slot() {
    let dir = temp_dir("safety_bad_slot");
    let db = dir.join("user.db");
    let backups = dir.join("backups");

    for _ in 0..3 {
        drop(open_user_db(&db, &backups).unwrap());
    }
    // 字典序最新的垃圾份（旧轮换把它计入名额，会把有效副本挤少）。
    std::fs::write(
        backups.join("safe-99999999999999999-9999.db"),
        b"truncated garbage",
    )
    .unwrap();
    drop(open_user_db(&db, &backups).unwrap());

    let valid = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("safe-")
                && kz_store::backup_valid(p)
        })
        .count();
    assert_eq!(
        valid, 3,
        "坏份占名额会把有效副本挤到 3 以下（实有 {valid}）"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn fresh_open_makes_first_backup() {
    let dir = temp_dir("safety_first");
    let backups = dir.join("nested").join("backups");
    let report = open_user_db(&dir.join("user.db"), &backups).unwrap();
    assert!(report.recovered_from.is_none(), "首次启动无恢复");
    let n = std::fs::read_dir(&backups)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("safe-")
        })
        .count();
    assert_eq!(n, 1, "首次正常启动应有 1 份副本，实有 {n}");

    std::fs::remove_dir_all(&dir).ok();
}
