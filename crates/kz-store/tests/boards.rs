//! T54 验收：序列化经库往返（八类对象全走一遍）、空库 `ensure_default_board`
//! 自动建板、增删改查 + sort_order 排序、迁移 v2→v3 与全新库直建 v3。

mod common;

use common::temp_dir;
use kz_core::board::{
    BoardObject, CardObj, DrawObj, ImageObj, LineObj, LinkObj, NoteObj, Pt, ShapeKind, ShapeObj,
    Size, TextObj, COLOR_BLACK,
};
use kz_core::{Board, BoardData};
use kz_store::{new_board_id, Store};

/// 坑 #74：测试时间戳一律固定值。
const NOW: &str = "2026-12-15T08:00:00Z";

fn board(id: &str, title: &str, sort_order: i64) -> Board {
    Board {
        id: id.to_owned(),
        title: title.to_owned(),
        data: BoardData::default(),
        sort_order,
        created_at: NOW.to_owned(),
        updated_at: NOW.to_owned(),
    }
}

/// 八类对象各一，全带非默认值（与 kz-core `board::tests::sample_objects` 同一组）。
fn sample_data() -> BoardData {
    BoardData {
        version: 1,
        objects: vec![
            BoardObject::Card(CardObj {
                card_id: "K1".to_owned(),
                pos: Pt { x: 40.0, y: 40.0 },
                size: Size { w: 220.0, h: 308.0 },
                rotation: 15.0,
                color: Some(COLOR_BLACK.to_owned()),
            }),
            BoardObject::Note(NoteObj {
                note_id: "n_abc".to_owned(),
                content: "测评估注".to_owned(),
                pos: Pt { x: 300.0, y: 60.0 },
                size: Size { w: 240.0, h: 160.0 },
                fill: "#D9E6D3".to_owned(),
                frame_color: COLOR_BLACK.to_owned(),
                rotation: 0.0,
            }),
            BoardObject::Link(LinkObj {
                from_note: "n_abc".to_owned(),
                to_note: "n_def".to_owned(),
                bidirectional: true,
            }),
            BoardObject::Draw(DrawObj {
                points: vec![Pt { x: 1.5, y: 2.5 }, Pt { x: 10.0, y: 0.25 }],
                stroke_width: 4.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Text(TextObj {
                content: "结论：可构筑".to_owned(),
                pos: Pt { x: 20.0, y: 400.0 },
                width: 240.0,
                font_size: 18.0,
                color: COLOR_BLACK.to_owned(),
                rotation: -30.0,
            }),
            BoardObject::Line(LineObj {
                p1: Pt { x: 0.0, y: 0.0 },
                p2: Pt { x: 100.5, y: 60.25 },
                stroke_width: 3.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Shape(ShapeObj {
                shape: ShapeKind::Triangle,
                pos: Pt { x: 500.0, y: 300.0 },
                size: Size { w: 80.0, h: 90.0 },
                rotation: 10.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Image(ImageObj {
                sha256: "deadbeef".to_owned(),
                pos: Pt { x: 10.0, y: 10.0 },
                size: Size { w: 320.0, h: 240.0 },
                rotation: 45.0,
                color: Some("#FFFFFF".to_owned()),
            }),
        ],
    }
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

/// 验收①：整板数据（八类对象）入库再读出，逐字段无损。
#[test]
fn roundtrip_all_kinds_through_db() {
    let dir = temp_dir("board_roundtrip");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    let mut b = board("b1", "测评白板 1", 0);
    b.data = sample_data();
    store.board_insert(&b).unwrap();

    let got = store.board_get("b1").unwrap().unwrap();
    assert_eq!(got, b);

    std::fs::remove_dir_all(&dir).ok();
}

/// 验收②：空库 ensure_default_board 自动建「测评白板 1」空白板；再调不重复建；
/// 全软删后再调，新板沿用「测评白板 1」（命名只看活动标题，同 kz-core 惯例）。
#[test]
fn ensure_default_board_on_empty_store() {
    let dir = temp_dir("board_ensure");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    assert!(store.board_list().unwrap().is_empty());

    let b = store.ensure_default_board().unwrap();
    assert_eq!(b.title, "测评白板 1");
    assert_eq!(b.data, BoardData::default());
    assert_eq!(store.board_list().unwrap().len(), 1);

    // 已有板：幂等，返回标签顺序第一块，不新建
    let again = store.ensure_default_board().unwrap();
    assert_eq!(again.id, b.id);
    assert_eq!(store.board_list().unwrap().len(), 1);

    // 软删后：再进页面又有板，标题重新从 1 起
    store.board_delete(&b.id, NOW).unwrap();
    assert!(store.board_list().unwrap().is_empty());
    let third = store.ensure_default_board().unwrap();
    assert_eq!(third.title, "测评白板 1");
    assert_ne!(third.id, b.id);
    assert_eq!(store.board_list().unwrap().len(), 1);

    std::fs::remove_dir_all(&dir).ok();
}

/// 增删改查 + sort_order 排序（标签顺序）：乱序插入按 sort_order 升序出；
/// 更新全列生效；软删后列表/详情不可见；更新/删除不存在的行报 NotFound。
#[test]
fn crud_and_sort_order() {
    let dir = temp_dir("board_crud");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    store.board_insert(&board("b_a", "甲", 2)).unwrap();
    store.board_insert(&board("b_b", "乙", 0)).unwrap();
    store.board_insert(&board("b_c", "丙", 1)).unwrap();

    let titles: Vec<String> = store
        .board_list()
        .unwrap()
        .into_iter()
        .map(|b| b.title)
        .collect();
    assert_eq!(titles, ["乙", "丙", "甲"], "按 sort_order 升序");

    // 改名 + 换内容 + 改顺序（updated_at 由调用方给固定值）
    let mut b = store.board_get("b_b").unwrap().unwrap();
    b.title = "改名板".to_owned();
    b.data = sample_data();
    b.sort_order = 9;
    store.board_update(&b, NOW).unwrap();
    let got = store.board_get("b_b").unwrap().unwrap();
    assert_eq!(got.title, "改名板");
    assert_eq!(got.data, sample_data());
    assert_eq!(got.sort_order, 9);
    assert_eq!(got.updated_at, NOW);
    assert_eq!(got.created_at, NOW, "created_at 不被 update 动");

    // 软删：列表/详情不可见
    store.board_delete("b_c", NOW).unwrap();
    assert!(store.board_get("b_c").unwrap().is_none());
    assert_eq!(store.board_list().unwrap().len(), 2);

    // 不存在的行
    assert!(matches!(
        store.board_update(&board("b_x", "无", 0), NOW),
        Err(kz_store::Error::NotFound(_))
    ));
    assert!(matches!(
        store.board_delete("b_x", NOW),
        Err(kz_store::Error::NotFound(_))
    ));

    std::fs::remove_dir_all(&dir).ok();
}

/// 全新库直建 v3：版本号 = 3，boards / board_assets 两表按 §9.2 全量列存在。
#[test]
fn fresh_db_reaches_v3() {
    let dir = temp_dir("board_v3_fresh");
    let store = Store::open(&dir.join("user.db")).unwrap();

    assert_eq!(schema_version(&store), 3);
    let ts = tables(&store);
    assert!(ts.iter().any(|t| t == "boards"), "缺表 boards");
    assert!(ts.iter().any(|t| t == "board_assets"), "缺表 board_assets");

    let mut boards_cols = columns(&store, "boards");
    boards_cols.sort();
    assert_eq!(
        boards_cols,
        [
            "created_at",
            "data_json",
            "deleted_at",
            "id",
            "sort_order",
            "title",
            "updated_at"
        ]
    );
    let mut assets_cols = columns(&store, "board_assets");
    assets_cols.sort();
    assert_eq!(
        assets_cols,
        ["board_id", "byte_len", "created_at", "ext", "id", "sha256"]
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 迁移 v2→v3：手工搭一个 v2 库（meta/settings/decks/trash + 一行卡组数据），
/// Store::open 升到 v3：新两表出现，旧数据原样保留。
#[test]
fn migrate_v2_to_v3() {
    let dir = temp_dir("board_v3_upgrade");
    let db_path = dir.join("user.db");

    // 手工搭 v2（SQL = db.rs v1/v2 迁移函数的照抄，坑 #16 纪律：以本地源码为准）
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
             INSERT INTO meta VALUES('schema_version', '2');
             INSERT INTO decks(id, name, mode, main_nation, ally_nation, cards_json, created_at, updated_at)
               VALUES('deck01', '苏联卡组 1', 'official', '苏联', '美国', '{}', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');",
        )
        .unwrap();
    }

    // 打开即升 v3：新表在、版本号对、旧卡组数据无损
    let mut store = Store::open(&db_path).unwrap();
    assert_eq!(schema_version(&store), 3);
    let ts = tables(&store);
    assert!(ts.iter().any(|t| t == "boards") && ts.iter().any(|t| t == "board_assets"));
    let deck_name: String = store
        .conn()
        .query_row("SELECT name FROM decks WHERE id = 'deck01'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(deck_name, "苏联卡组 1");

    // 升级后的库立即可写白板（迁移不是摆设）
    store
        .board_insert(&board(&new_board_id(), "测评白板 1", 0))
        .unwrap();
    assert_eq!(store.board_list().unwrap().len(), 1);

    std::fs::remove_dir_all(&dir).ok();
}
