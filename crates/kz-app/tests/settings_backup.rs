//! 设置页备份与恢复 UI 链路（T83 / 产品 92；kittest 全真交互，坑 #21 纪律：点击走
//! 无障碍节点）。带库路径一律 CARGO_TARGET_TMPDIR 临时库（红线：不碰活库）。
//! 覆盖：手动备份直达、满 7 先确认（草图态样「手动备份已满 7 份」）、恢复二次
//! 确认（草图态样「恢复备份」）→ 数据回到备份时点 + 恢复前安全副本在列。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::Page;
use kz_app::state::AppState;
use kz_core::{Deck, Nation, MODE_OFFICIAL};

type HeldApp = Arc<Mutex<Option<App>>>;

fn deck(id: &str, name: &str, created_at: &str) -> Deck {
    Deck {
        id: id.to_string(),
        name: name.to_string(),
        mode: MODE_OFFICIAL.to_string(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: None,
        cards: Default::default(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: created_at.to_string(),
        updated_at: created_at.to_string(),
    }
}

/// 临时库目录（db 同级 backups/ —— backups_dir_of 推导口径）。
fn temp_dir(tag: &str) -> PathBuf {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-bk-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("建临时目录");
    temp
}

fn harness(store: kz_store::Store) -> Harness<'static, HeldApp> {
    // 高窗（1440×1400）：数据与备份块与底部备份列表都在视口内——egui ScrollArea
    // 会剔除视口外 widget，794 标准高下点不到底部区（kittest 实测裁剪）。
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1400.0))
        .with_max_steps(64)
        .with_context_setup(move |ctx| {
            let app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                Some(store),
            );
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            move |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Settings, 1.0);
    h
}

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
}

/// 启动直落指定页（决策 #56：`state.last_page` → `Route::starting_at`，不 switch_to
/// ——`switched_at = 0.0` 正是 A8 F1 的复现口：设置页 `loaded_at` 缺省 0.0 相等，
/// 首次 `ensure_loaded` 永不触发）。
fn harness_landing(state: AppState, store: kz_store::Store) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1400.0))
        .with_max_steps(64)
        .with_context_setup(move |ctx| {
            let app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                state,
                Some(store),
            );
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            move |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    h
}

/// 上次退出停在设置页 → 本次启动直落设置页（A8 F1）：备份列表必须首帧载入，
/// 信息行计数与磁盘一致、每行「恢复」钮在场。
#[test]
fn startup_on_settings_page_loads_backup_list() {
    let temp = temp_dir("startup-settings");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    // 预置今日每日备份：启动后台判重即退，避免每日线程竞写列表（restore 用例同口径）。
    kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    let manual =
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual).unwrap();
    drop(store);

    let state = AppState {
        last_page: Some("settings".to_owned()),
        ..Default::default()
    };
    let mut h = harness_landing(state, kz_store::Store::open(&db).unwrap());
    h.run();
    assert_eq!(
        with_app(&h, |a| a.settings_page.backups().len()),
        2,
        "启动直落设置页应首帧载入备份列表（每日+手动）"
    );
    assert!(
        h.query_by_label_contains(&format!("恢复{}", manual.name))
            .is_some(),
        "备份行的恢复按钮应出现"
    );
    assert_eq!(
        with_app(&h, |a| a.settings_page.backups().len()),
        kz_store::list_backups(&backups).len(),
        "页内计数应与磁盘一致"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 同上落点 + 手动备份已满 7：直点「立即备份」必须先出确认浮层（草图态样
/// 「手动备份已满 7 份」），不得因页缓存为空绕过、静默轮换最旧一份。
#[test]
fn startup_on_settings_page_full_backup_still_confirms() {
    let temp = temp_dir("startup-full7");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    for _ in 0..7 {
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual).unwrap();
    }
    drop(store);
    let manuals = || -> usize {
        kz_store::list_backups(&backups)
            .into_iter()
            .filter(|b| b.kind == kz_store::BackupKind::Manual)
            .count()
    };
    assert_eq!(manuals(), 7);

    let state = AppState {
        last_page: Some("settings".to_owned()),
        ..Default::default()
    };
    let mut h = harness_landing(state, kz_store::Store::open(&db).unwrap());
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .settings_page
            .backups()
            .iter()
            .filter(|b| b.kind == kz_store::BackupKind::Manual)
            .count()),
        7,
        "页缓存应载入 7 份手动备份（满 7 判定的输入）"
    );
    h.get_by_label_contains("立即备份").click();
    h.run();
    // 浮层标题是画布文本不进树（坑 #36 同口径），按钮才是节点。
    assert!(with_app(&h, |a| a.confirm.active()), "满 7 应出确认浮层");
    assert!(h.query_by_label("继续备份").is_some(), "确认钮应可见");
    assert_eq!(manuals(), 7, "确认前不应创建/轮换");
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 恢复后重开库失败（A8 挂账，fix-B5 任务 2）：坏备份（meta 表在、schema_version
/// 行被删）能过 `backup_valid` 并被 restore 换库成功，但 `open_user_db` 迁移必败；
/// 目录里无 safe-* 可自愈（测试不经 open_user_db 开库）——恰命中 app.rs 的失败分支。
/// 修前：store 停 None、路由不切、设置页缓存陈旧且 `ensure_loaded` 不触发；修后：
/// 设置页回到「尚未加载」，下一帧按 None 重读（值回默认、备份列表清空）。
#[test]
fn restore_reopen_failure_resets_settings_page_cache() {
    let temp = temp_dir("restore-reopen-fail");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    let mut store = kz_store::Store::open(&db).expect("打开临时用户库");
    // 今日每日份：启动后台判重即退，不与恢复链路竞写。
    kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    let broken =
        kz_store::Store::open(&backups.join("manual-20990101-010101.db")).expect("建坏备份底库");
    broken
        .conn()
        .execute_batch("DELETE FROM meta WHERE key='schema_version';")
        .expect("删版本标记");
    drop(broken); // 关连接：WAL 落主文件，坏备份定形
                  // 页缓存一个非默认真值：恢复失败后不得残留。
    store
        .setting_set(kz_core::settings::keys::REDUCE_MOTION, "true")
        .expect("写减少动效");
    drop(store);

    let state = AppState {
        last_page: Some("settings".to_owned()),
        ..Default::default()
    };
    let mut h = harness_landing(state, kz_store::Store::open(&db).unwrap());
    h.run();
    assert!(
        with_app(&h, |a| a.settings_page.reduce_motion()),
        "前置：页缓存应已载入 reduce_motion=true"
    );
    assert_eq!(
        with_app(&h, |a| a.settings_page.backups().len()),
        2,
        "前置：备份列表应已载入（每日+坏份）"
    );
    // 走 UI 恢复坏备份：换库成功、重开失败。
    h.get_by_label("恢复manual-20990101-010101.db").click();
    h.run();
    assert!(h.query_by_label("确认恢复").is_some(), "恢复确认浮层应出现");
    h.get_by_label("确认恢复").click();
    h.run();
    assert!(
        with_app(&h, |a| a.store.is_none()),
        "重开失败后 store 应停为 None（分支命中的证据）"
    );
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert!(
        toast
            .as_deref()
            .is_some_and(|t| t.contains("恢复后重开用户库失败")),
        "应有重开失败提示：{toast:?}"
    );
    assert_eq!(
        with_app(&h, |a| a.route.current),
        Page::Settings,
        "失败分支不切路由（现状口径）"
    );
    assert!(
        !with_app(&h, |a| a.settings_page.reduce_motion()),
        "设置页值缓存应按 None 重读回默认，不得残留旧库值"
    );
    assert!(
        with_app(&h, |a| a.settings_page.backups().is_empty()),
        "备份列表不得残留旧库数据"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 恢复后重开库失败 → 卡组页 / DIY 页缓存同口径标未加载（fix-B7 补 fix-B5 任务 2
/// 备注）：失败分支 store 停 None 后 `refresh_decks` / `refresh_diy_index` 早退，
/// 旧库卡组列表 / DIY 索引 / DIY 编辑器库视图缓存会一直挂在页上；全部清空回落
/// 无库空态（与启动无库一致）。坏备份构造同上一条（meta 版本行被删）。
#[test]
fn restore_reopen_failure_resets_decks_and_diy_caches() {
    let temp = temp_dir("restore-reopen-caches");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    let mut store = kz_store::Store::open(&db).expect("打开临时用户库");
    kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    let broken =
        kz_store::Store::open(&backups.join("manual-20990101-010101.db")).expect("建坏备份底库");
    broken
        .conn()
        .execute_batch("DELETE FROM meta WHERE key='schema_version';")
        .expect("删版本标记");
    drop(broken);
    // 旧库数据：卡组两套 + DIY 卡一张（SQL 直插最小行——diy_cards 除 id / 时间全默认）。
    store
        .deck_insert(&deck("d0", "恢复前卡组", "2026-12-18T00:00:00Z"))
        .unwrap();
    store
        .deck_insert(&deck("d1", "恢复前卡组二", "2026-12-18T00:00:00Z"))
        .unwrap();
    store
        .conn()
        .execute_batch(
            "INSERT INTO diy_cards (id, name, created_at, updated_at) \
             VALUES ('diy-a', '恢复前DIY卡', '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z');",
        )
        .expect("插 DIY 样例");
    drop(store);

    let state = AppState {
        last_page: Some("settings".to_owned()),
        ..Default::default()
    };
    let mut h = harness_landing(state, kz_store::Store::open(&db).unwrap());
    h.run();
    // 前置：启动缓存已载入旧库数据；再灌 DIY 编辑器库视图缓存 + 页面选中态
    // （页面态注入先例 = decks_continue_card_opens_last_edited 直设 last_edited_deck）。
    with_app(&h, |a| {
        assert_eq!(a.decks.len(), 2, "前置：卡组缓存应已载入旧库数据");
        assert_eq!(a.diy.len(), 1, "前置：DIY 索引应已载入旧库数据");
    });
    with_app_mut(&h, |a| {
        a.decks_page.selected = Some("d0".to_owned());
        a.diy_editor
            .refresh_library(a.store.as_ref().expect("前置：库应已开"));
    });
    h.run();
    with_app(&h, |a| {
        assert!(
            !a.diy_editor.st.cards_cache.is_empty(),
            "前置：DIY 编辑器库缓存应已灌入"
        );
    });
    // 走 UI 恢复坏备份：换库成功、重开失败。
    h.get_by_label("恢复manual-20990101-010101.db").click();
    h.run();
    assert!(h.query_by_label("确认恢复").is_some(), "恢复确认浮层应出现");
    h.get_by_label("确认恢复").click();
    h.run();
    assert!(
        with_app(&h, |a| a.store.is_none()),
        "重开失败后 store 应停为 None（分支命中的证据）"
    );
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert!(
        toast
            .as_deref()
            .is_some_and(|t| t.contains("恢复后重开用户库失败")),
        "应有重开失败提示：{toast:?}"
    );
    // 卡组页 / DIY 页缓存全部回落「未加载」空态，不残留旧库数据。
    with_app(&h, |a| {
        assert!(a.decks.is_empty(), "卡组缓存不得残留旧库数据");
        assert!(
            a.decks_page.selected.is_none(),
            "选中卡组指向旧库 id，应随缓存清除"
        );
        assert!(a.diy.is_empty(), "DIY 索引不得残留旧库数据");
        assert!(
            a.diy_editor.st.cards_cache.is_empty(),
            "DIY 编辑器库缓存不得残留旧库数据"
        );
        assert!(
            a.diy_editor.st.presets.is_empty(),
            "DIY 模板缓存不得残留旧库数据"
        );
    });
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 库在但 `trash_list` 读失败（fix-B5 任务 5，A8 挂账对齐项）：Warn、不开空浮层
/// （修前 `unwrap_or_default()` 静默开浮层，用户误读为「回收站为空」）。
#[test]
fn open_trash_read_failure_warns_and_stays_closed() {
    let temp = temp_dir("trash-read-fail");
    let db = temp.join("user.db");
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    // 库在、回收站表缺失：trash_list 必败（模拟读失败，无需另开写连接）。
    store
        .conn()
        .execute_batch("DROP TABLE trash;")
        .expect("删回收站表");
    let mut h = harness(store);
    h.run();
    h.get_by_label_contains("打开回收站").click();
    h.run();
    assert!(
        !with_app(&h, |a| a.deck_trash.active()),
        "读失败不应打开回收站浮层"
    );
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert!(
        toast
            .as_deref()
            .is_some_and(|t| t.contains("回收站读取失败")),
        "读失败应给 Warn 提示：{toast:?}"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 手动备份（产品 92 前半）：不满 7 直接建（列表多一份）；满 7 先弹确认浮层
/// （说明移除最早一份），确认后才建 + 轮换（8 建 7 留，最早的消失）。
#[test]
fn manual_backup_direct_then_full_seven_confirms() {
    let temp = temp_dir("manual-full");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    // 预置 6 份手动备份（下一次点击直达建第 7 份）。
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    for _ in 0..6 {
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual).unwrap();
    }
    drop(store);

    let mut h = harness(kz_store::Store::open(&db).unwrap());
    h.run();
    let manuals = || -> Vec<String> {
        kz_store::list_backups(&backups)
            .into_iter()
            .filter(|b| b.kind == kz_store::BackupKind::Manual)
            .map(|b| b.name)
            .collect()
    };
    assert_eq!(manuals().len(), 6);
    // 第 7 份：未满，直接建（无确认浮层）。
    h.get_by_label_contains("立即备份").click();
    h.run();
    assert_eq!(manuals().len(), 7, "未满 7 应直接创建");
    assert!(
        h.query_by_label_contains("手动备份已满 7 份").is_none(),
        "未满 7 不应出确认浮层"
    );
    // 第 8 份：已满 7，先弹确认（草图态样文案），不建。
    let oldest = manuals().last().cloned().expect("应有一份最旧");
    h.get_by_label_contains("立即备份").click();
    h.run();
    // 浮层标题「手动备份已满 7 份」是画布文本不进树（坑 #36 同口径），按钮才是节点。
    assert!(with_app(&h, |a| a.confirm.active()), "满 7 应出确认浮层");
    assert!(h.query_by_label("继续备份").is_some(), "确认钮应可见");
    assert_eq!(manuals().len(), 7, "确认前不应创建");
    // 继续备份：建第 8 份 + 轮换移除最早一份。
    h.get_by_label("继续备份").click();
    h.run();
    let after = manuals();
    assert_eq!(after.len(), 7, "轮换后仍应 7 份");
    assert!(!after.contains(&oldest), "最早一份应被移除：{oldest}");
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// 恢复 roundtrip 走 UI（产品 92 后半 / 草图态样「恢复备份」）：建库 → 写数据 →
/// 备份 → 改数据 → 设置页点「恢复」→ 二次确认 → 数据回备份时点 + 恢复前安全副本
/// 在列 + 回落首页（拍板）。
#[test]
fn restore_via_ui_returns_data_to_backup_point() {
    let temp = temp_dir("restore-ui");
    let db = temp.join("user.db");
    let backups = temp.join("backups");
    let images = temp.join("images");
    std::fs::create_dir_all(&images).unwrap();
    let mut store = kz_store::Store::open(&db).expect("打开临时用户库");
    // T84：预置今日每日备份——启动后台线程判重即退，避免每日事件竞写
    // recents["backup"] 干扰恢复事件断言。
    kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    let survivor = deck("deck-a", "要回来的套", "2026-12-12T00:00:00Z");
    store.deck_insert(&survivor).unwrap();
    let item =
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual).unwrap();
    store
        .deck_insert(&deck("deck-b", "备份后才建的套", "2026-12-13T00:00:00Z"))
        .unwrap();
    drop(store);

    let mut h = harness(kz_store::Store::open(&db).unwrap());
    h.run();
    assert_eq!(with_app(&h, |a| a.decks.len()), 2, "恢复前应有两套");
    // 点该份的「恢复」钮（a11y 带备份名）→ 确认浮层出现。
    h.get_by_label(&format!("恢复{}", item.name)).click();
    h.run();
    // 浮层标题「恢复备份」是画布文本不进树（坑 #36 同口径），按钮才是节点。
    assert!(h.query_by_label("确认恢复").is_some(), "确认恢复钮应可见");
    assert_eq!(with_app(&h, |a| a.decks.len()), 2, "确认前不应换库");
    // 确认恢复：数据回备份时点 + 回落首页 + 库已重开。
    h.get_by_label("确认恢复").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .decks
            .iter()
            .map(|d| d.name.clone())
            .collect::<Vec<_>>()),
        vec!["要回来的套".to_owned()],
        "数据应回到备份时点"
    );
    assert!(with_app(&h, |a| a.store.is_some()), "恢复后应重开库");
    assert_eq!(
        with_app(&h, |a| a.route.current),
        Page::Home,
        "恢复后应回落首页（拍板）"
    );
    // 恢复前安全副本在列：manual 类 = 原份 + 安全副本 = 2。
    let manuals = kz_store::list_backups(&backups)
        .into_iter()
        .filter(|b| b.kind == kz_store::BackupKind::Manual)
        .count();
    assert_eq!(manuals, 2, "恢复前应自动生成安全副本");
    // 最近动态备份事件（T84）：恢复完成记一条（kind 恢复，对象 = 恢复到的份）。
    let entry = with_app(&h, |a| a.state.recents.get("backup").cloned())
        .expect("恢复完成应写 recents 备份事件");
    assert_eq!(entry.kind, "恢复");
    assert_eq!(entry.object.as_deref(), Some(item.name.as_str()));
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}
