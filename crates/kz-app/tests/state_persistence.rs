//! T84 · 数据信息与状态持久化测试（产品 2 / 10；坑 #21 纪律：点击走 kittest
//! 无障碍节点，不模拟键盘）。
//!
//! 覆盖：顶栏四统计勾选联动（TOPBAR_STATS）、收起状态键（TOPBAR_COLLAPSED 启动
//! 读 + 切换落库）、窗口尺寸 roundtrip（WINDOW_SIZE）、卡牌列表默认形式
//! （CARDS_LIST_FORM）、最近动态备份事件（手动 / 每日信道）。
//! 库路径一律 CARGO_TARGET_TMPDIR 临时目录（settings_page.rs 同惯例，不碰活库）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::Page;
use kz_app::state::AppState;

type HeldApp = Arc<Mutex<Option<App>>>;

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
}

/// 临时库目录（pid + 纳秒命名，测试尾部尽力清；残留由 cargo clean 收）。
fn temp_store(tag: &str) -> (kz_store::Store, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-t84-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let store = kz_store::Store::open(&dir.join("user.db")).expect("打开临时用户库");
    (store, dir)
}

/// kittest harness（1440×794；真数据；卡图空路径灰底）。
fn harness(store: Option<kz_store::Store>) -> Harness<'static, HeldApp> {
    harness_at(1440.0, 794.0, store)
}

/// 同上可调尺寸（T83 教训：数据与备份块在 794 视口外，egui ScrollArea 剔除
/// 视口外 widget 点不到——点「立即备份」须 1400 高窗）。
fn harness_at(w: f32, hgt: f32, store: Option<kz_store::Store>) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(w, hgt))
        .with_max_steps(64)
        .with_step_dt(1.0 / 4.0)
        .with_context_setup(move |ctx| {
            let app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                store,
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
    h.run();
    h
}

/// 纯 Rust 构造（无 kittest；窗口尺寸 / 列表形式初始值断言用）。
fn build(store: Option<kz_store::Store>) -> App {
    let ctx = egui::Context::default();
    build_app_ctx(
        &ctx,
        load_official().expect("官方数据加载失败"),
        false,
        Some(PathBuf::from(".kittest-no-media")),
        AppState::default(),
        store,
    )
}

// ── 顶栏四统计（TOPBAR_STATS 勾选联动） ──

/// 设置页勾「白板数」→ 键即时落库 + App 缓存同帧翻转 → 顶栏统计区出现白板数
/// （产品 90 即时生效）；取消「总卡牌数」→ 键更新且默认项不再渲染。
#[test]
fn topbar_stats_toggle_writes_key_and_updates_bar() {
    let (store, dir) = temp_store("stats");
    let mut h = harness(Some(store));
    // 缺行 = 默认只勾 cards/diy。
    assert_eq!(
        with_app(&h, |a| a.topbar_stats_shown),
        [true, true, false, false]
    );
    with_app_mut(&h, |a| a.route.switch_to(Page::Settings, 1.0));
    h.run();
    // 勾「白板数」（exact 匹配勾选框——顶栏统计区 a11y 也含同词，contains 会撞）。
    h.get_by_label("白板数：未勾选").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_STATS)
            .unwrap()),
        Some(r#"["cards","diy","boards"]"#.to_owned()),
        "TOPBAR_STATS 应即时落库"
    );
    assert_eq!(
        with_app(&h, |a| a.topbar_stats_shown),
        [true, true, false, true]
    );
    // 回功能页：顶栏统计区 a11y 出现「白板数」节点（boar count 默认 0 库临时 = 0）。
    with_app_mut(&h, |a| a.route.switch_to(Page::Decks, 2.0));
    h.run();
    assert!(
        h.query_by_label_contains("白板数").is_some(),
        "顶栏统计区应渲染白板数节点"
    );
    // 取消「总卡牌数」→ 键三选一更新，顶栏不再渲染总卡牌数。
    with_app_mut(&h, |a| a.route.switch_to(Page::Settings, 3.0));
    h.run();
    h.get_by_label("总卡牌数：已勾选").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_STATS)
            .unwrap()),
        Some(r#"["diy","boards"]"#.to_owned())
    );
    with_app_mut(&h, |a| a.route.switch_to(Page::Decks, 4.0));
    h.run();
    assert!(
        h.query_by_label_contains("总卡牌数").is_none(),
        "取消勾选后顶栏不应再渲染总卡牌数"
    );
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

// ── 顶栏收起状态（TOPBAR_COLLAPSED） ──

/// 键 true → 启动初始收起（top_bar.expanded = false）；点「展开顶栏」→ 落库 false。
#[test]
fn topbar_collapsed_initial_and_toggle_persists() {
    let (mut store, dir) = temp_store("collapsed");
    store
        .setting_set(kz_core::settings::keys::TOPBAR_COLLAPSED, "true")
        .unwrap();
    let mut h = harness(Some(store));
    assert!(
        !with_app(&h, |a| a.top_bar.expanded),
        "TOPBAR_COLLAPSED=true 应以收起态启动"
    );
    // 点「展开顶栏」→ 切换即时落键（旧版 live.js「切换即 save」口径）。
    h.get_by_label("展开顶栏").click();
    h.run();
    assert!(with_app(&h, |a| a.top_bar.expanded));
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_COLLAPSED)
            .unwrap()),
        Some("false".to_owned())
    );
    // 再收起 → 落回 true。
    h.get_by_label("收起").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_COLLAPSED)
            .unwrap()),
        Some("true".to_owned())
    );
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

// ── 窗口尺寸记忆（WINDOW_SIZE roundtrip） ──

/// roundtrip：键预置 → 启动读得；退出保存 → 键更新 → 重启再读得；幂等闸只落一次。
#[test]
fn window_size_roundtrip_via_store() {
    let (mut store, dir) = temp_store("win-size");
    store
        .setting_set(kz_core::settings::keys::WINDOW_SIZE, "[1280, 824]")
        .unwrap();
    let mut app = build(Some(store));
    assert_eq!(
        app.start_window_size,
        Some([1280, 824]),
        "启动应读到保存的窗口尺寸"
    );
    // 退出保存（sw 正常退出路径传入逻辑像素）。
    app.save_window_size_on_exit(1024.0, 700.0);
    assert_eq!(
        app.store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::WINDOW_SIZE)
            .unwrap(),
        Some("[1024, 700]".to_owned())
    );
    // 幂等闸：同一次退出流程重复调用不覆盖。
    app.save_window_size_on_exit(1.0, 1.0);
    assert_eq!(
        app.store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::WINDOW_SIZE)
            .unwrap(),
        Some("[1024, 700]".to_owned())
    );
    // 重启：读到上次保存值。
    let reopened = build(app.store.take());
    assert_eq!(reopened.start_window_size, Some([1024, 700]));
    drop(reopened);
    // 缺行 = None（程序默认）。
    let (fresh, dir2) = temp_store("win-size-fresh");
    let app_default = build(Some(fresh));
    assert_eq!(app_default.start_window_size, None);
    drop(app_default);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&dir2).ok();
}

// ── 卡牌列表默认形式（CARDS_LIST_FORM） ──

/// 键 compact → 卡牌库列表视图初始紧凑；缺行 → 默认舒展（产品 13）。
#[test]
fn cards_list_form_key_sets_initial_value() {
    let (mut store, dir) = temp_store("list-form");
    store
        .setting_set(kz_core::settings::keys::CARDS_LIST_FORM, "\"compact\"")
        .unwrap();
    let app = build(Some(store));
    assert_eq!(
        app.cards.list_form(),
        kz_core::settings::CardsListForm::Compact,
        "键 compact 应定列表初始紧凑"
    );
    drop(app);
    std::fs::remove_dir_all(&dir).ok();

    let (fresh, dir2) = temp_store("list-form-fresh");
    let app = build(Some(fresh));
    assert_eq!(
        app.cards.list_form(),
        kz_core::settings::CardsListForm::Spread,
        "缺行默认舒展"
    );
    drop(app);
    std::fs::remove_dir_all(&dir2).ok();
}

// ── 最近动态备份事件（recents["backup"]） ──

/// 手动备份成功 → recents 记事件（对象 = 最新备份名，kind 备份）；每日备份经
/// 信道回传同键落事件（线程安全路径）。
#[test]
fn backup_events_reach_recents() {
    // 手动：设置页点「立即备份」。先预置今日每日备份——启动后台线程判重后静默
    // 退出，避免与手动事件竞写同键（recents["backup"] = 最新事件）。
    let (store, dir) = temp_store("backup-recents");
    {
        let db = store.db_path().to_path_buf();
        let backups = db.parent().unwrap().join("backups");
        let images = db.parent().unwrap().join("images");
        std::fs::create_dir_all(&images).unwrap();
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily).unwrap();
    }
    // 1400 高窗（数据与备份块在 794 视口外点不到，T83 同款教训）。
    let mut h = harness_at(1440.0, 1400.0, Some(store));
    with_app_mut(&h, |a| a.route.switch_to(Page::Settings, 1.0));
    h.run();
    h.get_by_label_contains("立即备份").click();
    h.run();
    let (entry, manuals) = with_app(&h, |a| {
        let db = a.store.as_ref().unwrap().db_path().to_path_buf();
        let backups = db.parent().unwrap().join("backups");
        (
            a.state.recents.get("backup").cloned(),
            kz_store::list_backups(&backups)
                .into_iter()
                .filter(|b| b.kind == kz_store::BackupKind::Manual)
                .map(|b| b.name)
                .collect::<Vec<_>>(),
        )
    });
    let entry = entry.expect("手动备份应写 recents 备份事件");
    assert_eq!(entry.kind, "备份");
    assert_eq!(
        entry.object.as_deref(),
        manuals.first().map(String::as_str),
        "对象 = 最新手动备份名"
    );
    drop(h);
    std::fs::remove_dir_all(&dir).ok();

    // 每日：全新库启动 → 后台线程建份 + 信道回传 → 主线程写 recents。
    let (store, dir) = temp_store("daily-recents");
    let mut h = harness(Some(store));
    let mut got = false;
    for _ in 0..50 {
        h.run();
        if with_app(&h, |a| a.state.recents.contains_key("backup")) {
            got = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(got, "每日备份事件应经信道写入 recents（50 帧内）");
    let kind = with_app(&h, |a| {
        a.state
            .recents
            .get("backup")
            .map(|e| e.kind.clone())
            .unwrap_or_default()
    });
    assert_eq!(kind, "备份");
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}
