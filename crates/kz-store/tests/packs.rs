//! T51 验收：zip 导出 → 空库导入全还原（产品 62）、DIY 跳过并报告（产品 63）、
//! 同名 (2)、坏条目不阻断、导入前备份 5 份滚动、坏 zip 拒绝。

mod common;

use std::io::{Cursor, Read as _, Write as _};

use common::{deck, temp_dir};
use kz_core::deckcode::{build_code, parse_code};
use kz_core::{Deck, OfficialData};
use kz_store::{new_deck_id, Store};

const SAMPLE_CODE: &str = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;";

fn load_all() -> OfficialData {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let open = |rel: &str| std::fs::File::open(root.join(rel)).expect("打开数据文件");
    OfficialData::build(
        kz_core::load_official_from_reader(open("官方导出_official/cards.jsonl"))
            .expect("解析 cards"),
        kz_core::load_relations_from_reader(open("官方导出_official/relations.jsonl"))
            .expect("解析 relations"),
        kz_core::load_hq_placeholders_from_reader(open("AI索引_ai-index/hqs.json"))
            .expect("解析 hqs"),
    )
    .expect("构建索引")
}

/// 实样「宇 宙 苏」→ 官方合规 Deck（苏联主 / 美国盟，39 张）。
fn sample_deck(id: &str, name: &str) -> Deck {
    let p = parse_code(SAMPLE_CODE, &load_all());
    Deck {
        id: id.to_owned(),
        name: name.to_owned(),
        mode: kz_core::MODE_OFFICIAL.to_owned(),
        main_nation: p.main_nation.expect("主国"),
        ally_nation: p.ally_nation.expect("盟国"),
        hq_name: None,
        cards: p.cards.into_iter().collect(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-15T00:00:00+00:00".to_owned(),
        updated_at: "2026-12-15T00:00:00+00:00".to_owned(),
    }
}

/// 手造 zip（decks.json 等条目内容直接给字符串）。
fn make_zip(files: &[(&str, String)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        for (name, content) in files {
            zw.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("start_file");
            zw.write_all(content.as_bytes()).expect("write");
        }
        zw.finish().expect("finish");
    }
    buf.into_inner()
}

#[test]
fn export_then_import_restores_everything() {
    let data = load_all();
    let dir = temp_dir("pack-roundtrip");
    let mut a = Store::open(&dir.join("a.db")).expect("库 A");
    let mut d1 = sample_deck(&new_deck_id(), "宇 宙 苏");
    d1.highlighted = true;
    let d2 = deck(&new_deck_id(), "苏美卡组 2", "2026-12-15T01:00:00+00:00");
    a.deck_insert(&d1).expect("插入 1");
    a.deck_insert(&d2).expect("插入 2");

    let zip = a.pack_export(&data, false, |_| None).expect("导出 zip");
    assert_eq!(a.deck_list().unwrap().len(), 2);

    // 空库 B：整包还原（产品 62）。
    let mut b = Store::open(&dir.join("b.db")).expect("库 B");
    let report = b
        .pack_import(
            &data,
            &zip,
            "2026-12-15T02:00:00+00:00",
            &dir.join("backups"),
        )
        .expect("导入 zip");
    assert_eq!(report.imported, 2, "两套全还原");
    assert!(report.skipped.is_empty() && report.errors.is_empty());

    let restored = b.deck_list().unwrap();
    let d1r = restored
        .iter()
        .find(|d| d.name == "宇 宙 苏")
        .expect("还原 1");
    assert!(d1r.highlighted, "高亮 patch 还原");
    assert_eq!(d1r.total_count(), 39);
    let cards: Vec<(String, u8)> = d1r.cards.iter().map(|(k, &n)| (k.clone(), n)).collect();
    let code = build_code(d1r.main_nation, d1r.ally_nation, &cards, &data).expect("还原后再生成码");
    assert_eq!(code, SAMPLE_CODE, "码逐字节往返");
    assert!(restored.iter().any(|d| d.name == "苏美卡组 2"));
    assert!(report.backup.is_some(), "导入前备份已生成");
}

#[test]
fn diy_decks_skipped_and_reported() {
    let data = load_all();
    let dir = temp_dir("pack-diy");
    let mut a = Store::open(&dir.join("a.db")).expect("库");
    a.deck_insert(&sample_deck(&new_deck_id(), "官方一套"))
        .expect("插入官方");
    let mut diy = sample_deck(&new_deck_id(), "DIY 一套");
    diy.mode = kz_core::MODE_DIY.to_owned();
    a.deck_insert(&diy).expect("插入 DIY");

    let zip = a.pack_export(&data, false, |_| None).expect("导出");
    // manifest 的 skipped 报 DIY（产品 63：跳过并在结果里报告）。
    let mut ar = zip::ZipArchive::new(Cursor::new(&zip)).expect("解包");
    let mut manifest = String::new();
    ar.by_name("manifest.json")
        .expect("manifest.json")
        .read_to_string(&mut manifest)
        .unwrap();
    assert!(
        manifest.contains("DIY 卡组"),
        "manifest.skipped 应记 DIY 原因：{manifest}"
    );

    let mut b = Store::open(&dir.join("b.db")).expect("空库");
    let report = b
        .pack_import(
            &data,
            &zip,
            "2026-12-15T02:00:00+00:00",
            &dir.join("backups"),
        )
        .expect("导入");
    assert_eq!(report.imported, 1, "DIY 不进包，只还原官方一套");
    assert_eq!(b.deck_list().unwrap()[0].name, "官方一套");
}

#[test]
fn import_into_existing_renames_duplicates() {
    let data = load_all();
    let dir = temp_dir("pack-rename");
    let mut a = Store::open(&dir.join("a.db")).expect("库");
    a.deck_insert(&sample_deck(&new_deck_id(), "宇 宙 苏"))
        .expect("插入");
    let zip = a.pack_export(&data, false, |_| None).expect("导出");

    let mut b = Store::open(&dir.join("b.db")).expect("空库");
    b.pack_import(
        &data,
        &zip,
        "2026-12-15T02:00:00+00:00",
        &dir.join("backups"),
    )
    .expect("第一次导入");
    let report = b
        .pack_import(
            &data,
            &zip,
            "2026-12-15T03:00:00+00:00",
            &dir.join("backups"),
        )
        .expect("第二次导入");
    assert_eq!(report.imported, 1);
    assert_eq!(report.decks[0].name, "宇 宙 苏 (2)", "同名自动改 (2)");
    let names: Vec<String> = b
        .deck_list()
        .unwrap()
        .iter()
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names.len(), 2);
}

#[test]
fn bad_entry_does_not_block_good_ones() {
    let data = load_all();
    let dir = temp_dir("pack-partial");
    let entries = format!(
        "[{{\"name\":\"好条目\",\"code\":\"{SAMPLE_CODE}\"}},{{\"name\":\"坏码\",\"code\":\"%%99|zzzz\"}}]"
    );
    let zip = make_zip(&[
        ("manifest.json", "{\"schema_version\":1}".to_owned()),
        ("decks.json", entries),
        ("README.md", "# t".to_owned()),
    ]);
    let mut s = Store::open(&dir.join("a.db")).expect("库");
    let report = s
        .pack_import(
            &data,
            &zip,
            "2026-12-15T02:00:00+00:00",
            &dir.join("backups"),
        )
        .expect("导入（部分失败也返回报告）");
    assert_eq!(report.imported, 1, "好条目照常入库");
    assert_eq!(report.errors.len(), 1, "坏码进 errors");
    assert!(report.errors[0].reason.contains("无法解析"));
    assert_eq!(s.deck_list().unwrap().len(), 1);
}

#[test]
fn backup_created_and_pruned_to_five() {
    let data = load_all();
    let dir = temp_dir("pack-backup");
    let mut a = Store::open(&dir.join("a.db")).expect("库");
    a.deck_insert(&sample_deck(&new_deck_id(), "源套"))
        .expect("插入");
    let zip = a.pack_export(&data, false, |_| None).expect("导出");
    let backups = dir.join("backups");
    let mut s = Store::open(&dir.join("b.db")).expect("库");
    for _ in 0..6 {
        s.pack_import(&data, &zip, "2026-12-15T02:00:00+00:00", &backups)
            .expect("第 N 次导入");
    }
    let n = std::fs::read_dir(&backups)
        .expect("backups 目录")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("before-pack-"))
        .count();
    assert_eq!(n, 5, "滚动保留 5 份");
}

/// F6 后半句回归（A1 审计）：轮换过滤只认 `before-pack-*.db`——用户自留的同前缀
/// 其他文件（如 `before-pack-0笔记.txt`）不得被当轮换对象删掉。
#[test]
fn prune_pack_leaves_non_db_files_alone() {
    let data = load_all();
    let dir = temp_dir("pack-prune-userfile");
    let mut a = Store::open(&dir.join("a.db")).expect("库");
    a.deck_insert(&sample_deck(&new_deck_id(), "源套"))
        .expect("插入");
    let zip = a.pack_export(&data, false, |_| None).expect("导出");
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups).expect("backups 目录");
    // 用户自留文件：字典序排在 millis 名之前（'0' < '1'），轮换时最先进入删除区。
    let user_file = backups.join("before-pack-0用户笔记.txt");
    std::fs::write(&user_file, b"my notes").unwrap();

    let mut s = Store::open(&dir.join("b.db")).expect("库");
    for _ in 0..6 {
        s.pack_import(&data, &zip, "2026-12-15T02:00:00+00:00", &backups)
            .expect("第 N 次导入");
    }
    assert!(user_file.exists(), "用户自留文件不得被轮换删掉");
    let n = std::fs::read_dir(&backups)
        .expect("backups 目录")
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("before-pack-") && n.ends_with(".db")
        })
        .count();
    assert_eq!(n, 5, "滚动保留 5 份照常");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn garbage_bytes_rejected() {
    let data = load_all();
    let dir = temp_dir("pack-garbage");
    let mut s = Store::open(&dir.join("a.db")).expect("库");
    let err = s
        .pack_import(
            &data,
            b"not a zip",
            "2026-12-15T02:00:00+00:00",
            &dir.join("backups"),
        )
        .expect_err("坏 zip 必须报错");
    assert!(err.to_string().contains("zip"), "错误信息可读：{err}");
}

/// fix-B6a 任务 5：pack_probe 只读中央目录清点——正常包 / 缺 decks.json /
/// decks.json 损坏 / 非 zip 文件四种形态。
#[test]
fn pack_probe_counts_decks_and_reports_manifest_problems() {
    let dir = temp_dir("pack-probe");
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let good = make_zip(&[
        ("manifest.json", "{\"schema_version\":1}".to_owned()),
        (
            "decks.json",
            "[{\"name\":\"a\"},{\"name\":\"b\"}]".to_owned(),
        ),
        ("README.md", "# t".to_owned()),
    ]);
    let p = dir.join("good.zip");
    std::fs::write(&p, &good).expect("写 good.zip");
    let probe = kz_store::pack_probe(&p).expect("探测正常包");
    assert_eq!(probe.deck_count, Some(2), "正常包数出 2 套");
    assert_eq!(probe.deck_note, None);
    // 总字节数 = 各条目解压后大小之和（与 zip crate 中央目录声明值对账）。
    let mut ar = zip::ZipArchive::new(Cursor::new(&good)).expect("解包对账");
    let expect_total: u64 = (0..ar.len())
        .map(|i| ar.by_index_raw(i).expect("条目").size())
        .sum();
    assert_eq!(probe.total_bytes, expect_total);

    // 缺 decks.json：套数 None + 原因；总体积照常。
    let p2 = dir.join("missing.zip");
    std::fs::write(&p2, make_zip(&[("README.md", "# t".to_owned())])).expect("写 missing.zip");
    let probe2 = kz_store::pack_probe(&p2).expect("探测缺清单包");
    assert_eq!(probe2.deck_count, None);
    assert!(
        probe2
            .deck_note
            .as_deref()
            .expect("缺清单要给原因")
            .contains("缺少"),
        "原因可读：{:?}",
        probe2.deck_note
    );
    assert!(probe2.total_bytes > 0);

    // decks.json 损坏：套数 None + 原因。
    let p3 = dir.join("corrupt.zip");
    std::fs::write(&p3, make_zip(&[("decks.json", "{not json".to_owned())]))
        .expect("写 corrupt.zip");
    let probe3 = kz_store::pack_probe(&p3).expect("探测坏清单包");
    assert_eq!(probe3.deck_count, None);
    assert!(
        probe3
            .deck_note
            .as_deref()
            .expect("坏清单要给原因")
            .contains("decks.json"),
        "原因可读：{:?}",
        probe3.deck_note
    );

    // 非 zip 文件：Err。
    let p4 = dir.join("garbage.bin");
    std::fs::write(&p4, b"not a zip").expect("写 garbage.bin");
    assert!(kz_store::pack_probe(&p4).is_err(), "非 zip 报错");

    std::fs::remove_dir_all(&dir).ok();
}

/// fix-B6a 任务 5：确认阈值纯函数——恰好 1 GiB 不确认，多 1 字节即确认。
#[test]
fn import_confirm_threshold_boundaries() {
    const ONE_GIB: u64 = 1 << 30;
    assert_eq!(kz_store::IMPORT_CONFIRM_BYTES, ONE_GIB, "阈值 = 1 GiB");
    assert!(!kz_store::import_needs_confirm(0));
    assert!(
        !kz_store::import_needs_confirm(ONE_GIB),
        "恰好 1 GiB 不确认"
    );
    assert!(
        kz_store::import_needs_confirm(ONE_GIB + 1),
        "多 1 字节即确认"
    );
}
