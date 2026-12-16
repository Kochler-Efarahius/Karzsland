//! T71 验收：analysis_states（迁移 v4 建表、CRUD、回收站彻底删除连带删行、
//! 软删/恢复不动参数行）。坑 #74 纪律：测试时间戳一律固定值。

mod common;

use common::{deck, temp_dir};
use kz_store::{new_board_id, Store};
use rusqlite::OptionalExtension;

/// 坑 #74：固定时间戳。
const NOW: &str = "2026-12-16T08:00:00Z";
const LATER: &str = "2026-12-16T09:30:00Z";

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

fn tables(store: &Store) -> Vec<String> {
    store
        .conn()
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn columns(store: &Store, table: &str) -> Vec<String> {
    let sql = format!("PRAGMA table_info({table})");
    store
        .conn()
        .prepare(&sql)
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn state_json(tstar: u32) -> String {
    format!(r#"{{"version":1,"params":{{"tstar":{tstar}}}}}"#)
}

/// 全新库直建 v4：版本号 = 4，analysis_states 按 §9.2 全量三列存在。
#[test]
fn fresh_db_reaches_v4() {
    let dir = temp_dir("an_v4_fresh");
    let store = Store::open(&dir.join("user.db")).unwrap();

    assert_eq!(schema_version(&store), 5);
    let ts = tables(&store);
    assert!(
        ts.iter().any(|t| t == "analysis_states"),
        "缺表 analysis_states"
    );
    let mut cols = columns(&store, "analysis_states");
    cols.sort();
    assert_eq!(cols, ["deck_id", "params_json", "updated_at"]);

    std::fs::remove_dir_all(&dir).ok();
}

/// 迁移 v3→v4：手工搭一个 v3 库（meta/settings/decks/trash/boards/board_assets +
/// 一行卡组），Store::open 升到 v4：analysis_states 出现，旧数据原样保留且立即可写。
#[test]
fn migrate_v3_to_v4() {
    let dir = temp_dir("an_v4_upgrade");
    let db_path = dir.join("user.db");

    // 手工搭 v3（SQL = db.rs v1/v2/v3 迁移函数的照抄，坑 #16 纪律：以本地源码为准）
    {
        std::fs::create_dir_all(&dir).unwrap(); // 裸 Connection 不像 Store::open 会建父目录
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
             CREATE TABLE decks (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, mode TEXT NOT NULL,
                main_nation TEXT NOT NULL, ally_nation TEXT NOT NULL, hq_name TEXT,
                cards_json TEXT NOT NULL, cover_card_id TEXT, highlighted INTEGER NOT NULL DEFAULT 0,
                main_cap INTEGER, ally_cap INTEGER, ally_gold_allowed INTEGER,
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT
             );
             CREATE TABLE trash (
                id TEXT PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL,
                payload TEXT NOT NULL, deleted_at TEXT NOT NULL
             );
             CREATE TABLE boards (
                id TEXT PRIMARY KEY, title TEXT NOT NULL, data_json TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL, deleted_at TEXT
             );
             CREATE TABLE board_assets (
                id TEXT PRIMARY KEY, board_id TEXT NOT NULL, sha256 TEXT NOT NULL,
                ext TEXT NOT NULL, byte_len INTEGER NOT NULL, created_at TEXT NOT NULL
             );
             INSERT INTO meta VALUES('schema_version', '3');
             INSERT INTO decks(id, name, mode, main_nation, ally_nation, cards_json, created_at, updated_at)
               VALUES('deck01', '苏联卡组 1', 'official', '苏联', '美国', '{}', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');",
        )
        .unwrap();
    }

    let mut store = Store::open(&db_path).unwrap();
    assert_eq!(schema_version(&store), 5);
    assert!(
        tables(&store).iter().any(|t| t == "analysis_states"),
        "升 v4 后应有 analysis_states"
    );
    let deck_name: String = store
        .conn()
        .query_row("SELECT name FROM decks WHERE id = 'deck01'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(deck_name, "苏联卡组 1", "旧卡组数据无损");

    // 升级后的库立即可写分析状态（迁移不是摆设）
    store
        .analysis_state_put("deck01", &state_json(4), NOW)
        .unwrap();
    assert_eq!(
        store.analysis_state_get("deck01").unwrap().as_deref(),
        Some(r#"{"version":1,"params":{"tstar":4}}"#)
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// CRUD：put → get 原样回读；重复 put = 整行覆盖（upsert 刷 updated_at）；
/// delete 幂等（无行也成功、返回 false）；多卡组互不串行。
#[test]
fn analysis_state_crud_roundtrip() {
    let dir = temp_dir("an_crud");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    assert_eq!(store.analysis_state_get("d1").unwrap(), None, "缺行 = None");

    store.analysis_state_put("d1", &state_json(4), NOW).unwrap();
    assert_eq!(
        store.analysis_state_get("d1").unwrap().as_deref(),
        Some(r#"{"version":1,"params":{"tstar":4}}"#)
    );
    let at: String = store
        .conn()
        .query_row(
            "SELECT updated_at FROM analysis_states WHERE deck_id = 'd1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(at, NOW);

    // 覆盖：同卡组再存 → params 换新 + updated_at 刷新，仍只有一行
    store
        .analysis_state_put("d1", &state_json(7), LATER)
        .unwrap();
    assert_eq!(
        store.analysis_state_get("d1").unwrap().as_deref(),
        Some(r#"{"version":1,"params":{"tstar":7}}"#)
    );
    let rows: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM analysis_states", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    let at: String = store
        .conn()
        .query_row(
            "SELECT updated_at FROM analysis_states WHERE deck_id = 'd1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(at, LATER);

    // 多卡组各一行互不影响
    store.analysis_state_put("d2", &state_json(2), NOW).unwrap();
    assert_eq!(
        store.analysis_state_get("d2").unwrap().as_deref(),
        Some(r#"{"version":1,"params":{"tstar":2}}"#)
    );

    // 删除：有行 = true；再删 = 幂等 false；只删目标行
    assert!(store.analysis_state_delete("d1").unwrap());
    assert_eq!(store.analysis_state_get("d1").unwrap(), None);
    assert!(
        !store.analysis_state_delete("d1").unwrap(),
        "幂等：无行也成功"
    );
    assert!(
        store.analysis_state_get("d2").unwrap().is_some(),
        "删除不该波及别的卡组"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 回收站链路（T71 口径）：软删卡组 → 参数行不动（恢复后还在）；彻底删除 →
/// decks 行与 analysis_states 行一起消失；purge_all 同口径。
#[test]
fn trash_purge_removes_state_restore_keeps_it() {
    let dir = temp_dir("an_trash");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    let d1 = deck("d1", "苏联卡组 1", NOW);
    let d2 = deck("d2", "苏联卡组 2", NOW);
    store.deck_insert(&d1).unwrap();
    store.deck_insert(&d2).unwrap();
    store.analysis_state_put("d1", &state_json(4), NOW).unwrap();
    store.analysis_state_put("d2", &state_json(9), NOW).unwrap();

    // 软删 d1：参数行不动（回收站可恢复，恢复后参数还在）
    store.deck_delete("d1", NOW).unwrap();
    assert!(
        store.analysis_state_get("d1").unwrap().is_some(),
        "软删不该动参数行"
    );

    // 彻底删除 d1：参数行连带消失
    store.trash_purge("d1").unwrap();
    let row: Option<String> = store
        .conn()
        .query_row(
            "SELECT deck_id FROM analysis_states WHERE deck_id = 'd1'",
            [],
            |r| r.get(0),
        )
        .optional()
        .unwrap();
    assert_eq!(row, None, "彻底删除应连带删参数行");
    assert!(store.analysis_state_get("d2").unwrap().is_some());

    // purge_all：d2 软删后全部彻底删除 → 参数行清空
    store.deck_delete("d2", NOW).unwrap();
    assert_eq!(store.trash_purge_all().unwrap(), 1);
    let rows: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM analysis_states", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "purge_all 后不应有孤儿参数行");

    std::fs::remove_dir_all(&dir).ok();
}

/// 恢复（trash_restore）后参数行原样可用：软删 → 恢复 → get 还在且值不变。
#[test]
fn trash_restore_keeps_state() {
    let dir = temp_dir("an_restore");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    let d1 = deck("d1", "苏联卡组 1", NOW);
    store.deck_insert(&d1).unwrap();
    store.analysis_state_put("d1", &state_json(4), NOW).unwrap();
    store.deck_delete("d1", NOW).unwrap();
    store.trash_restore("d1").unwrap();

    assert!(store.deck_get("d1").unwrap().is_some(), "恢复应回活卡组");
    assert_eq!(
        store.analysis_state_get("d1").unwrap().as_deref(),
        Some(r#"{"version":1,"params":{"tstar":4}}"#),
        "恢复后参数行原样可用"
    );

    // 白板路径不受影响（board purge 不碰 analysis_states，照常建删一块板）
    let b = new_board_id();
    let board = kz_core::Board {
        id: b.clone(),
        title: "测评白板 1".into(),
        data: kz_core::BoardData::default(),
        sort_order: 0,
        created_at: NOW.into(),
        updated_at: NOW.into(),
    };
    store.board_insert(&board).unwrap();
    store.board_delete(&b, NOW).unwrap();
    store.trash_purge(&b).unwrap();
    let rows: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM analysis_states", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1, "白板 purge 不应碰分析参数行");

    std::fs::remove_dir_all(&dir).ok();
}
