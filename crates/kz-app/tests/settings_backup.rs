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
