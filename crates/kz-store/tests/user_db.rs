//! T24 集成测试：建库 → 迁移 → 写入 → 关闭 → 重开 → 再迁移（任务卡口径）。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use kz_store::Store;

/// 每个测试一个独立临时目录（cargo test 同进程并发：pid + 纳秒保证不撞）。
fn temp_db_path(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "kz-store-test-{}-{}-{}",
        std::process::id(),
        tag,
        nanos
    ))
}

/// 任务卡第 5 步全链路：建库迁移 → 写入 → 关闭 → 重开（再迁移应幂等）→ 数据还在。
#[test]
fn open_migrate_write_reopen() {
    let path = temp_db_path("reopen");

    // 建库 + 迁移
    {
        let mut store = Store::open(&path).unwrap();
        // 最新版（T54 v3 建 boards 两表；T71 v4 起 +analysis_states；T73 v5 起 +DIY 五表）
        assert_eq!(schema_version(&store), 5);
        assert_eq!(journal_mode(&store), "wal");

        // 写入：decks 一行（NOT NULL 列全给）+ settings 一键
        store
            .write_tx(|conn| {
                conn.execute(
                    "INSERT INTO decks(id, name, mode, main_nation, ally_nation, cards_json,
                                       created_at, updated_at)
                     VALUES('deck01', '苏联卡组 1', 'official', 'SOV', 'USA', '[]',
                            '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z')",
                    [],
                )?;
                conn.execute(
                    "INSERT INTO settings(key, value_json) VALUES('exportDefault', 'true')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
    }

    // 关闭后重开：迁移幂等，写入仍在
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(schema_version(&store), 5); // 重开迁移幂等，停在最新版
        let deck_name: String = store
            .conn()
            .query_row("SELECT name FROM decks WHERE id = 'deck01'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(deck_name, "苏联卡组 1");
        let setting: String = store
            .conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'exportDefault'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(setting, "true");
    }

    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// v1 表结构：meta / settings / decks 三表存在；decks 按 §9.2 全量 15 列。
#[test]
fn v1_schema_shape() {
    let path = temp_db_path("shape");
    let store = Store::open(&path).unwrap();

    let tables: Vec<String> = tables(&store);
    for expected in ["meta", "settings", "decks"] {
        assert!(tables.iter().any(|t| t == expected), "缺表 {expected}");
    }

    let mut decks_cols: Vec<String> = store
        .conn()
        .prepare("PRAGMA table_info(decks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    decks_cols.sort();
    assert_eq!(
        decks_cols,
        [
            "ally_cap",
            "ally_gold_allowed",
            "ally_nation",
            "cards_json",
            "cover_card_id",
            "created_at",
            "deleted_at",
            "highlighted",
            "hq_name",
            "id",
            "main_cap",
            "main_nation",
            "mode",
            "name",
            "updated_at",
        ]
    );

    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// 事务封装：闭包报错 → 全部回滚，库里看不到半截数据。
#[test]
fn write_tx_rolls_back_on_error() {
    let path = temp_db_path("rollback");
    let mut store = Store::open(&path).unwrap();

    let err = store
        .write_tx(|conn| {
            conn.execute("INSERT INTO settings(key, value_json) VALUES('a', '1')", [])?;
            conn.execute(
                "INSERT INTO settings(key, value_json) VALUES('a', '2')", // 主键冲突
                [],
            )?;
            Ok(())
        })
        .unwrap_err();

    assert!(matches!(err, kz_store::Error::Sqlite(_)));
    let count: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "事务失败必须回滚干净");

    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// 事务封装：闭包成功 → 落库。
#[test]
fn write_tx_commits_on_success() {
    let path = temp_db_path("commit");
    let mut store = Store::open(&path).unwrap();

    store
        .write_tx(|conn| {
            conn.execute("INSERT INTO settings(key, value_json) VALUES('a', '1')", [])?;
            Ok(())
        })
        .unwrap();

    let count: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);

    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// 父目录不存在时 open 自动创建（任务卡第 4 步）。
#[test]
fn open_creates_missing_dirs() {
    let path = temp_db_path("mkdirs").join("deep").join("user.db");
    let store = Store::open(&path).unwrap();
    assert_eq!(schema_version(&store), 5); // 最新版（T71 v4 起；T73 v5 起 +DIY 五表）
    std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).ok();
}

fn schema_version(store: &Store) -> u32 {
    store
        .conn()
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
        .parse()
        .unwrap()
}

fn journal_mode(store: &Store) -> String {
    store
        .conn()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap()
}

fn tables(store: &Store) -> Vec<String> {
    store
        .conn()
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
             AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}
