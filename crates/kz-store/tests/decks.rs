//! T25 验收：新建、改名、改卡表、软删后不出现在列表；默认名称「苏联卡组 1」「苏联卡组 2」。
//! T31：加卡走规则引擎（`deck_add_card`）。

mod common;

use common::{deck, temp_dir};
use kz_core::{Card, Nation, OfficialData, Rarity, MODE_OFFICIAL};
use kz_store::{new_deck_id, Store};

/// 官方数据（规则引擎要用；路径同 kz-core 的规则矩阵测试）。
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

/// 官方数据里第一张满足「国家 + 稀有度」的可构筑卡（数据更新不破测试）。
fn pick(data: &OfficialData, nation: Nation, rarity: Rarity) -> &Card {
    data.cards
        .iter()
        .find(|c| c.nation == nation && c.rarity == rarity && c.buildable())
        .expect("官方数据里有满足条件的卡")
}

/// T31 验收：苏联卡能加进苏美卡组，加到同名上限后被拒且不落库；英日卡组拒（国家不符）；
/// 不存在的卡组 NotFound。
#[test]
fn add_card_goes_through_rules() {
    const NOW: &str = "2026-12-13T00:00:00Z";
    let dir = temp_dir("add_card");
    let mut store = Store::open(&dir.join("user.db")).unwrap();
    let data = load_all();
    let su = new_deck_id(); // 苏 + 美
    let uk = new_deck_id();
    store
        .deck_insert(&deck(&su, "苏联卡组 1", "2026-12-12T00:00:01Z"))
        .unwrap();
    let mut d = deck(&uk, "英国卡组 1", "2026-12-12T00:00:02Z");
    d.main_nation = Nation::UnitedKingdom;
    d.ally_nation = Nation::Japan;
    store.deck_insert(&d).unwrap();
    let count =
        |store: &Store, id: &str, code: &str| store.deck_get(id).unwrap().unwrap().card_count(code);

    // 铁卡同名上限 4：前 4 次都加进去，第 5 次拒、卡表不变
    let iron = pick(&data, Nation::SovietUnion, Rarity::Iron);
    for n in 1..=4 {
        assert_eq!(
            store.deck_add_card(&su, iron, &data, NOW).unwrap(),
            "苏联卡组 1"
        );
        assert_eq!(count(&store, &su, &iron.id), n);
    }
    assert!(matches!(
        store.deck_add_card(&su, iron, &data, NOW),
        Err(kz_store::Error::Rule(_))
    ));
    assert_eq!(count(&store, &su, &iron.id), 4);

    // 金卡同名上限 1
    let gold = pick(&data, Nation::SovietUnion, Rarity::Gold);
    store.deck_add_card(&su, gold, &data, NOW).unwrap();
    assert!(matches!(
        store.deck_add_card(&su, gold, &data, NOW),
        Err(kz_store::Error::Rule(_))
    ));
    assert_eq!(count(&store, &su, &gold.id), 1);

    // 英日卡组：苏联卡不属于主国 / 盟国 / 中立 → 拒，一张都不进
    assert!(matches!(
        store.deck_add_card(&uk, iron, &data, NOW),
        Err(kz_store::Error::Rule(_))
    ));
    assert_eq!(store.deck_get(&uk).unwrap().unwrap().total_count(), 0);

    // 不存在的卡组
    assert!(matches!(
        store.deck_add_card("nope", iron, &data, NOW),
        Err(kz_store::Error::NotFound(_))
    ));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn default_name_sequence_and_crud() {
    let dir = temp_dir("decks");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    // 默认名称序列（验收原文口径）
    let n1 = store.deck_next_default_name(Nation::SovietUnion).unwrap();
    assert_eq!(n1, "苏联卡组 1");
    let mut d = deck(&new_deck_id(), &n1, "2026-12-12T00:00:01Z");
    d.add_card("7Z", 3);
    store.deck_insert(&d).unwrap();

    let n2 = store.deck_next_default_name(Nation::SovietUnion).unwrap();
    assert_eq!(n2, "苏联卡组 2");
    store
        .deck_insert(&deck(&new_deck_id(), &n2, "2026-12-12T00:00:02Z"))
        .unwrap();

    // 回读等值（含卡表）
    let got = store.deck_get(&d.id).unwrap().unwrap();
    assert_eq!(got.name, "苏联卡组 1");
    assert_eq!(got.card_count("7Z"), 3);
    assert_eq!(got.total_count(), 3);
    assert_eq!(got.main_nation, Nation::SovietUnion);
    assert_eq!(got.ally_nation, Nation::UnitedStates);

    // 改名 + 改卡表（updated_at 用固定时序——不依赖真实时钟：now_iso() 若晚于
    // 插入用的固定时间戳，排序断言就会随日期翻转，见时间炸弹坑）
    let mut d2 = got;
    d2.name = "我的第一套".into();
    d2.set_card("7Z", 2);
    d2.add_card("5K", 1);
    let now = "2026-12-12T00:00:03Z".to_string();
    store.deck_update(&d2, &now).unwrap();
    let got2 = store.deck_get(&d.id).unwrap().unwrap();
    assert_eq!(got2.name, "我的第一套");
    assert_eq!(got2.card_count("7Z"), 2);
    assert_eq!(got2.total_count(), 3); // 2 + 1
    assert_eq!(got2.updated_at, now);

    // 列表按 updated_at 新→旧：d2 最后修改（00:00:03）在前，n2（00:00:02）在后
    let list = store.deck_list().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "我的第一套");
    assert_eq!(list[1].name, "苏联卡组 2");

    // 软删后：get/list 都不见
    store.deck_delete(&d.id, &now).unwrap();
    assert!(store.deck_get(&d.id).unwrap().is_none());
    let list = store.deck_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "苏联卡组 2");

    // 删除不存在的卡组 = NotFound。注意：下面的断言没验到「软删名号是否复用」——被删的 d
    // 已改名为「我的第一套」，名号复用与否都得「苏联卡组 3」。现状（T32 实测）= 只看未删除
    // 的行、名字会被复用；要不要改成不复用待拍板。
    assert!(matches!(
        store.deck_delete(&d.id, &now),
        Err(kz_store::Error::NotFound(_))
    ));
    assert_eq!(
        store.deck_next_default_name(Nation::SovietUnion).unwrap(),
        "苏联卡组 3"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn deck_update_missing_and_id_unique() {
    let dir = temp_dir("decks2");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    // 对不存在的 id 更新 = NotFound
    let ghost = deck("ghost", "x", "2026-12-12T00:00:00Z");
    assert!(matches!(
        store.deck_update(&ghost, "2026-12-12T01:00:00Z"),
        Err(kz_store::Error::NotFound(_))
    ));

    let a = new_deck_id();
    let b = new_deck_id();
    assert_ne!(a, b, "id 生成必须唯一");

    // mode 保留字面量（diy M9 启用时另行校验规则）
    let mut d = deck(&a, "m", "2026-12-12T00:00:00Z");
    d.mode = MODE_OFFICIAL.into();
    store.deck_insert(&d).unwrap();
    assert_eq!(store.deck_get(&a).unwrap().unwrap().mode, "official");

    std::fs::remove_dir_all(&dir).ok();
}

/// T98 验收：分类迁移落库（违规官方 → DIY + 默认名重编号），幂等（二次迁移零变更、
/// 名号不变），且**不 bump updated_at**（#91⑤）。
#[test]
fn migrate_deck_classification_persists_and_idempotent() {
    let data = load_all();
    let dir = temp_dir("decks3");
    let mut store = Store::open(&dir.join("user.db")).unwrap();

    let mut bad = deck(&new_deck_id(), "苏联卡组 1", "2026-12-01T00:00:00Z");
    bad.cards.insert("zz99".into(), 1); // 未知码 → 内容判 DIY
    let mut ok = deck(&new_deck_id(), "苏联卡组 2", "2026-12-02T00:00:00Z");
    ok.mode = kz_core::MODE_DIY.into(); // 显式 DIY，默认名待重编号
    store.deck_insert(&bad).unwrap();
    store.deck_insert(&ok).unwrap();

    let n = store.migrate_deck_classification(&data).unwrap();
    assert_eq!(n, 2, "两行都该变更");
    let bad_after = store.deck_get(&bad.id).unwrap().unwrap();
    assert_eq!(bad_after.mode, "official", "迁移不写 mode（#91③ 回转链路）");
    assert_eq!(bad_after.name, "苏联DIY卡组 1");
    let ok_after = store.deck_get(&ok.id).unwrap().unwrap();
    assert_eq!(ok_after.name, "苏联DIY卡组 2", "全局递增编号");
    assert_eq!(
        ok_after.updated_at, "2026-12-02T00:00:00Z",
        "迁移不 bump updated_at"
    );

    // 幂等：二次迁移零变更，读回值不变。
    assert_eq!(store.migrate_deck_classification(&data).unwrap(), 0);
    let again = store.deck_get(&bad.id).unwrap().unwrap();
    assert_eq!(
        (again.mode.as_str(), again.name.as_str()),
        ("official", "苏联DIY卡组 1")
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// T50 回收站全链路：软删 → trash 有快照 → 恢复回活 → 再删 → 彻底删除 → 行消失；
/// 全部恢复 / 全部删除（#101④）计数正确。
#[test]
fn deck_trash_flow_restore_and_purge() {
    let dir = temp_dir("trash");
    let mut s = Store::open(&dir.join("trash.db")).expect("打开临时库");
    let now = kz_store::now_iso();
    for i in 0..3 {
        let mut d = deck(
            &format!("d{i}"),
            &format!("苏联卡组 {}", i + 1),
            "2026-12-15T00:00:00Z",
        );
        d.id = format!("d{i}");
        s.deck_insert(&d).expect("插入样例");
    }
    // 软删两套 → 列表剩 1，trash 有 2。
    s.deck_delete("d0", &now).expect("软删 d0");
    s.deck_delete("d1", &now).expect("软删 d1");
    assert_eq!(s.deck_list().expect("列表").len(), 1);
    let trash = s.trash_list().expect("trash 列表");
    assert_eq!(trash.len(), 2, "软删应进回收站");
    assert!(trash
        .iter()
        .any(|e| e.id == "d0" && e.name.contains("苏联")));

    // 恢复 d0 → 回到列表、trash 剩 1；恢复后的卡表与原样一致。
    s.trash_restore("d0").expect("恢复 d0");
    assert_eq!(s.trash_list().expect("列表").len(), 1);
    let d0 = s.deck_get("d0").expect("查询").expect("d0 应回活");
    assert_eq!(d0.id, "d0");

    // 再删 d0 → 彻底删除 → decks 无行、trash 无行。
    s.deck_delete("d0", &now).expect("再删 d0");
    s.trash_purge("d0").expect("彻底删除 d0");
    assert_eq!(s.deck_get("d0").expect("查询"), None);
    assert!(s.trash_list().expect("列表").iter().all(|e| e.id != "d0"));

    // 全部恢复（剩 d1 在 trash）→ 2 套回活；全部删除（先删两套）→ 清空。
    let n = s.trash_restore_all().expect("全部恢复");
    assert_eq!(n, 1);
    // d0 已被彻底删除，恢复后 = d1 + d2。
    assert_eq!(s.deck_list().expect("列表").len(), 2);
    s.deck_delete("d1", &now).expect("删 d1");
    s.deck_delete("d2", &now).expect("删 d2");
    let n = s.trash_purge_all().expect("全部彻底删除");
    assert_eq!(n, 2);
    assert!(s.trash_list().expect("列表").is_empty());
    assert!(s.deck_list().expect("列表").is_empty());
}

/// fix-B6a 任务 4（A7 挂账拍板 A）：恢复遇未删除同名卡组 → 走 zip 导入同款
/// `unique_name` 改「(2)」；无重名 → 原名恢复。
#[test]
fn trash_restore_renames_on_live_name_conflict() {
    let dir = temp_dir("trash-rename");
    let mut s = Store::open(&dir.join("user.db")).expect("打开临时库");
    let now = kz_store::now_iso();

    // 删掉「X」→ 新建「X」→ 恢复旧的 → 旧的变成「X (2)」。
    s.deck_insert(&deck("d0", "X", "2026-12-16T00:00:00Z"))
        .expect("插入旧 X");
    s.deck_delete("d0", &now).expect("软删旧 X");
    s.deck_insert(&deck("d1", "X", "2026-12-16T00:00:01Z"))
        .expect("插入新 X");

    s.trash_restore("d0").expect("恢复旧 X");
    assert_eq!(
        s.deck_get("d0").expect("查询").expect("旧 X 应回活").name,
        "X (2)",
        "恢复遇同名改名 (2)"
    );
    assert_eq!(
        s.deck_get("d1").expect("查询").expect("新 X 在库").name,
        "X",
        "在库同名卡组不动"
    );
    assert!(
        s.trash_list().expect("列表").iter().all(|e| e.id != "d0"),
        "trash 行已删"
    );

    // 无重名 → 原名恢复。
    s.deck_insert(&deck("d2", "Y", "2026-12-16T00:00:02Z"))
        .expect("插入 Y");
    s.deck_delete("d2", &now).expect("软删 Y");
    s.trash_restore("d2").expect("恢复 Y");
    assert_eq!(
        s.deck_get("d2").expect("查询").expect("Y 应回活").name,
        "Y",
        "无重名原名恢复"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// fix-B6b-2 任务 5（fix-B6a 任务 4 的另一半）：「全部恢复」也逐套走同一份
/// 同名改名——删「X」→ 新建「X」→ 全部恢复 → 旧的变成「X (2)」；同批多套
/// 同名一起恢复逐套错开 (2)/(3)，不并存。
#[test]
fn trash_restore_all_renames_on_live_name_conflict() {
    let dir = temp_dir("trash-rename-all");
    let mut s = Store::open(&dir.join("user.db")).expect("打开临时库");
    fn name_of(s: &Store, id: &str) -> String {
        s.deck_get(id)
            .expect("查询")
            .unwrap_or_else(|| panic!("{id} 应回活"))
            .name
    }

    // 任务书场景：删「X」→ 新建「X」→ 全部恢复 → 旧的变成「X (2)」。
    s.deck_insert(&deck("d0", "X", "2026-12-16T00:00:00Z"))
        .expect("插入旧 X");
    s.deck_delete("d0", "2026-12-16T00:01:00Z")
        .expect("软删旧 X");
    s.deck_insert(&deck("d1", "X", "2026-12-16T00:02:00Z"))
        .expect("插入新 X");

    let n = s.trash_restore_all().expect("全部恢复");
    assert_eq!(n, 1, "处理条目数");
    assert_eq!(name_of(&s, "d0"), "X (2)", "全部恢复遇同名改名 (2)");
    assert_eq!(name_of(&s, "d1"), "X", "在库同名卡组不动");
    assert!(s.trash_list().expect("列表").is_empty(), "trash 清空");

    // 同批多套同名一起恢复（两个回收站「X」+ 活动「X」；删除时刻错开——
    // trash_list 按 deleted_at 新→旧恢复，序即确定）：逐套错开 (2)/(3)，不并存。
    // 注：改名走 zip 导入同款 `unique_name`——在整名后面接序号（回收站里本名就
    // 叫「X (2)」的，恢复遇同名是「X (2) (2)」，与导入通道同口径）。
    s.deck_insert(&deck("d3", "X", "2026-12-16T00:03:00Z"))
        .expect("插入第三套 X");
    s.deck_delete("d3", "2026-12-16T00:04:00Z")
        .expect("软删第三套 X");
    s.deck_insert(&deck("d4", "X", "2026-12-16T00:05:00Z"))
        .expect("插入第四套 X");
    s.deck_delete("d4", "2026-12-16T00:06:00Z")
        .expect("软删第四套 X");

    let n = s.trash_restore_all().expect("全部恢复第二批");
    assert_eq!(n, 2, "处理条目数");
    // 活动里已有 d1「X」+ d0「X (2)」占号：新删的 d4（00:06）先恢复占「X (3)」，
    // d3（00:04）随后接「X (4)」——同批两套错开，谁也不与谁并存。
    assert_eq!(name_of(&s, "d4"), "X (3)", "先恢复的占下一个空号");
    assert_eq!(name_of(&s, "d3"), "X (4)", "后恢复的接下一个空号");
    assert_eq!(name_of(&s, "d1"), "X", "在库同名卡组始终不动");
    assert_eq!(name_of(&s, "d0"), "X (2)", "第一批恢复的占号不动");
    assert!(s.trash_list().expect("列表").is_empty(), "trash 清空");

    std::fs::remove_dir_all(&dir).ok();
}
