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
