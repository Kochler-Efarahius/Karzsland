//! T54 验收：序列化经库往返（八类对象全走一遍）、空库 `ensure_default_board`
//! 自动建板、增删改查 + sort_order 排序、迁移 v2→v3 与全新库直建 v3。

mod common;

use common::{deck, temp_dir};
use kz_core::board::{
    BoardObject, CardObj, DrawObj, ImageObj, LineObj, LinkObj, NoteObj, Pt, ShapeKind, ShapeObj,
    Size, TextObj, COLOR_BLACK,
};
use kz_core::{Board, BoardData};
use kz_store::{new_board_id, Store};
use rusqlite::OptionalExtension;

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

    // board_count（T84 顶栏「白板数」）：与 list 同口径——软删不计、活动行计数。
    assert_eq!(store.board_count().unwrap(), 1);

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

/// 全新库直建最新版（T54 引入时 = v3；T71 起 v4 是最新，此处只关心 boards /
/// board_assets 两表按 §9.2 全量列存在）。
#[test]
fn fresh_db_reaches_v3() {
    let dir = temp_dir("board_v3_fresh");
    let store = Store::open(&dir.join("user.db")).unwrap();

    assert!(schema_version(&store) >= 3);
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

    // 打开即升过 v3（现停最新版）：新表在、旧卡组数据无损
    let mut store = Store::open(&db_path).unwrap();
    assert!(schema_version(&store) >= 3);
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

// ===== T59：外部图片资产（board_assets 落盘 + 板内去重 + 删板清理）=====

/// T59 验收：同图（同 sha256）落两次 = 文件一份 + 登记行一条（板内去重，旧版
/// upload_asset 同口径）；不同内容各自落盘各自登记。
#[test]
fn board_asset_put_dedups_within_board() {
    let dir = temp_dir("board_asset_dedup");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let id = new_board_id();
    store.board_insert(&board(&id, "测评白板 1", 0)).unwrap();

    let bytes_a: &[u8] = b"png-bytes-A";
    let sha_a = kz_core::sha256_hex(bytes_a);
    assert!(
        store.board_asset_put(&id, &sha_a, "png", bytes_a).unwrap(),
        "首次应登记新行"
    );
    assert!(
        !store.board_asset_put(&id, &sha_a, "png", bytes_a).unwrap(),
        "同内容再落 = 去重不登记新行"
    );
    let rows = store.board_asset_list(&id).unwrap();
    assert_eq!(rows.len(), 1, "同图两次只应一行 board_assets");
    assert_eq!(rows[0].sha256, sha_a);
    assert_eq!(rows[0].ext, "png");
    assert_eq!(rows[0].byte_len, bytes_a.len() as i64);

    // 文件 = images/<boardId>/<sha>.<ext>，字节原样。
    let file = store.images_root().join(&id).join(format!("{sha_a}.png"));
    assert!(file.exists(), "图片文件应落盘");
    assert_eq!(std::fs::read(&file).unwrap(), bytes_a);

    // 不同内容 = 另一份文件另一行（跨内容不去重）。
    let bytes_b: &[u8] = b"png-bytes-B";
    assert!(store
        .board_asset_put(&id, &kz_core::sha256_hex(bytes_b), "png", bytes_b)
        .unwrap());
    assert_eq!(store.board_asset_list(&id).unwrap().len(), 2);

    std::fs::remove_dir_all(&dir).ok();
}

/// 行在文件被外部清掉 → 再落补写文件不重复登记（幂等修复路径）。
#[test]
fn board_asset_put_rewrites_missing_file() {
    let dir = temp_dir("board_asset_repair");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let id = new_board_id();
    store.board_insert(&board(&id, "测评白板 1", 0)).unwrap();
    let bytes: &[u8] = b"webp-bytes";
    let sha = kz_core::sha256_hex(bytes);
    store.board_asset_put(&id, &sha, "webp", bytes).unwrap();
    let file = store.images_root().join(&id).join(format!("{sha}.webp"));
    std::fs::remove_file(&file).unwrap();
    assert!(
        !store.board_asset_put(&id, &sha, "webp", bytes).unwrap(),
        "行已存在 → 不新增行"
    );
    assert!(file.exists(), "缺失文件应补写");
    std::fs::remove_dir_all(&dir).ok();
}

/// F3 回归（A1 审计）：半写文件冒充内容寻址名（写一半断电）→ 再落同内容图必须
/// 补写完整字节（旧逻辑「存在即跳过」永不修复，裂图随备份扩散）。
#[test]
fn board_asset_put_repairs_truncated_file() {
    let dir = temp_dir("board_asset_truncated");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let id = new_board_id();
    store.board_insert(&board(&id, "测评白板 1", 0)).unwrap();
    let bytes: &[u8] = b"complete-png-bytes";
    let sha = kz_core::sha256_hex(bytes);
    store.board_asset_put(&id, &sha, "png", bytes).unwrap();
    let file = store.images_root().join(&id).join(format!("{sha}.png"));

    // 模拟写一半：正式名只剩前半截。
    std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();

    assert!(
        !store.board_asset_put(&id, &sha, "png", bytes).unwrap(),
        "行已存在 → 不新增行"
    );
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "半截文件必须补写完整");
    assert!(
        !store
            .images_root()
            .join(&id)
            .join(format!("{sha}.png.tmp"))
            .exists(),
        "原子换名后不得残留 .tmp"
    );

    std::fs::remove_dir_all(&dir).ok();
}

// ===== T61：软删写回收站 + 恢复 / 彻底删除（图片清理随 purge，不随软删）=====

/// 修正口径（主智能体 2026-12-16，覆盖 T59 拍板）：软删只翻 deleted_at + 写 trash
/// 快照——图片文件与 board_assets 行**原样保留**（回收站可恢复，恢复后图片不丢；
/// 旧版 `soft_delete` 同样不清文件）。
#[test]
fn board_delete_keeps_assets_and_snapshots_to_trash() {
    let dir = temp_dir("board_softdel_assets");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let (id_a, id_b) = (new_board_id(), new_board_id());
    store.board_insert(&board(&id_a, "测评白板 1", 0)).unwrap();
    store.board_insert(&board(&id_b, "测评白板 2", 1)).unwrap();
    let bytes_a: &[u8] = b"img-A";
    let bytes_b: &[u8] = b"img-B";
    store
        .board_asset_put(&id_a, &kz_core::sha256_hex(bytes_a), "png", bytes_a)
        .unwrap();
    store
        .board_asset_put(&id_b, &kz_core::sha256_hex(bytes_b), "png", bytes_b)
        .unwrap();

    store.board_delete(&id_a, NOW).unwrap();
    // 软删后：列表/详情不见，但图片目录与登记行原样在（他板也不受影响）。
    assert!(store.board_get(&id_a).unwrap().is_none());
    assert_eq!(store.board_list().unwrap().len(), 1);
    assert!(
        store.images_root().join(&id_a).exists(),
        "软删不该清图片目录（修正口径；文件留给恢复）"
    );
    assert_eq!(
        store.board_asset_list(&id_a).unwrap().len(),
        1,
        "软删不该清 board_assets 行"
    );
    assert!(store.images_root().join(&id_b).exists());
    assert_eq!(store.board_asset_list(&id_b).unwrap().len(), 1);

    // trash 快照：kind = board，name = 板标题。
    let trash = store.trash_list().unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].id, id_a);
    assert_eq!(trash[0].kind, "board");
    assert_eq!(trash[0].name, "测评白板 1");
    assert_eq!(trash[0].deleted_at, NOW, "删除时间 = 传入时刻（固定值）");

    std::fs::remove_dir_all(&dir).ok();
}

/// T61 验收主线：软删 → 回收站恢复回原处——title / data / **sort_order 保持快照值**、
/// created_at 不动；图片文件与登记行全程无损。
#[test]
fn board_trash_restore_returns_in_place() {
    let dir = temp_dir("board_trash_restore");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let id = new_board_id();
    let mut b = board(&id, "测评白板 9", 7);
    b.data = sample_data();
    b.updated_at = "2026-12-15T09:30:00Z".to_owned();
    store.board_insert(&b).unwrap();
    let bytes: &[u8] = b"img-restore";
    store
        .board_asset_put(&id, &kz_core::sha256_hex(bytes), "png", bytes)
        .unwrap();

    store.board_delete(&id, NOW).unwrap();
    assert_eq!(store.board_list().unwrap().len(), 0);
    store.trash_restore(&id).expect("回收站恢复白板");

    // 回原处：全字段与软删前一致（sort_order = 快照值 7，updated_at = 删除前的值）。
    let got = store.board_get(&id).unwrap().expect("恢复后应回活");
    assert_eq!(got, b);
    assert_eq!(got.sort_order, 7);
    assert_eq!(got.data, sample_data());
    // 图片文件与登记行从未动。
    assert!(store
        .images_root()
        .join(&id)
        .join(format!("{}.png", kz_core::sha256_hex(bytes)))
        .exists());
    assert_eq!(store.board_asset_list(&id).unwrap().len(), 1);
    // trash 行清了。
    assert!(store.trash_list().unwrap().is_empty());

    std::fs::remove_dir_all(&dir).ok();
}

/// 彻底删除（trash purge 白板）才清图片：boards 行 + board_assets 行 + 图片目录
/// 三清；他板资产不受影响。恢复用的快照行随 purge 消失。
#[test]
fn board_trash_purge_clears_rows_and_images() {
    let dir = temp_dir("board_trash_purge");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let (id_a, id_b) = (new_board_id(), new_board_id());
    store.board_insert(&board(&id_a, "测评白板 1", 0)).unwrap();
    store.board_insert(&board(&id_b, "测评白板 2", 1)).unwrap();
    let bytes_a: &[u8] = b"img-purge-A";
    let bytes_b: &[u8] = b"img-purge-B";
    store
        .board_asset_put(&id_a, &kz_core::sha256_hex(bytes_a), "png", bytes_a)
        .unwrap();
    store
        .board_asset_put(&id_b, &kz_core::sha256_hex(bytes_b), "png", bytes_b)
        .unwrap();
    store.board_delete(&id_a, NOW).unwrap();
    assert_eq!(store.trash_list().unwrap().len(), 1);

    store.trash_purge(&id_a).expect("彻底删除白板");
    // 三清：boards 行（软删行也删，raw SQL 验证）、board_assets 行、图片目录。
    let row: Option<String> = store
        .conn()
        .query_row("SELECT id FROM boards WHERE id = ?1", [&id_a], |r| r.get(0))
        .optional()
        .unwrap();
    assert!(row.is_none(), "彻底删除后 boards 行应消失（含软删行）");
    assert!(store.board_asset_list(&id_a).unwrap().is_empty());
    assert!(
        !store.images_root().join(&id_a).exists(),
        "purge 应整删该板图片目录"
    );
    // 他板与 trash 不受影响。
    assert!(store.board_get(&id_b).unwrap().is_some());
    assert!(store.images_root().join(&id_b).exists());
    assert_eq!(store.board_asset_list(&id_b).unwrap().len(), 1);
    assert!(store.trash_list().unwrap().is_empty());

    // 对不存在条目 purge = NotFound。
    assert!(matches!(
        store.trash_purge(&id_a),
        Err(kz_store::Error::NotFound(_))
    ));

    std::fs::remove_dir_all(&dir).ok();
}

/// 混合回收站（卡组 + 白板）：列表带各自 kind；全部恢复两类都回原表；全部彻底
/// 删除两类行都清（白板连图片目录）。
#[test]
fn trash_all_actions_span_decks_and_boards() {
    let dir = temp_dir("trash_mixed");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    store
        .deck_insert(&deck("d-mix", "苏联卡组 1", "2026-12-15T00:00:00Z"))
        .unwrap();
    let id_b = new_board_id();
    store.board_insert(&board(&id_b, "测评白板 3", 2)).unwrap();
    let bytes: &[u8] = b"img-mixed";
    store
        .board_asset_put(&id_b, &kz_core::sha256_hex(bytes), "png", bytes)
        .unwrap();

    store.deck_delete("d-mix", NOW).unwrap();
    store.board_delete(&id_b, NOW).unwrap();
    let trash = store.trash_list().unwrap();
    assert_eq!(trash.len(), 2);
    assert!(trash.iter().any(|e| e.id == "d-mix" && e.kind == "deck"));
    assert!(trash.iter().any(|e| e.id == id_b && e.kind == "board"));

    // 全部恢复：卡组回 decks、白板回 boards，trash 清空。
    assert_eq!(store.trash_restore_all().unwrap(), 2);
    assert!(store.deck_get("d-mix").unwrap().is_some());
    assert!(store.board_get(&id_b).unwrap().is_some());
    assert!(store.trash_list().unwrap().is_empty());

    // 再全删 → 全部彻底删除：卡组行消失，白板三清（行 / 资产行 / 图片目录）。
    store.deck_delete("d-mix", NOW).unwrap();
    store.board_delete(&id_b, NOW).unwrap();
    assert_eq!(store.trash_purge_all().unwrap(), 2);
    assert!(store.deck_get("d-mix").unwrap().is_none());
    assert!(store.board_get(&id_b).unwrap().is_none());
    assert!(store.board_asset_list(&id_b).unwrap().is_empty());
    assert!(!store.images_root().join(&id_b).exists());
    assert!(store.trash_list().unwrap().is_empty());

    std::fs::remove_dir_all(&dir).ok();
}
