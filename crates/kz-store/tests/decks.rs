//! T25 验收：新建、改名、改卡表、软删后不出现在列表；默认名称「苏联卡组 1」「苏联卡组 2」。

mod common;

use common::{deck, temp_dir};
use kz_core::{Nation, MODE_OFFICIAL};
use kz_store::{new_deck_id, Store};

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

    // 删除不存在的卡组 = NotFound；软删行的名号不复用（回收站里同名卡组恢复时防撞名）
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
