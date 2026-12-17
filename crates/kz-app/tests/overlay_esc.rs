//! B4b：Esc 关闭链与导出勾选复位（A6 F5 / A7 F3；kittest 全真按键，坑 #21 纪律：
//! 点击走无障碍节点）。能从界面点开的浮层（回收站 / 导出勾选）走界面链路；重数据
//! 的报告浮层（zip 导入结果 / DIY zip 导入报告）直接 `open` 置位——被测的是
//! 「按 Esc → close」这一段（M-06：遮罩 / × / Esc 同一套），open 只负责把浮层立起。
//! 带库路径一律 CARGO_TARGET_TMPDIR 临时库（红线：不碰活库）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::Page;
use kz_app::state::AppState;
use kz_core::{Deck, Nation, MODE_OFFICIAL};

type HeldApp = Arc<Mutex<Option<App>>>;

fn deck(id: &str, name: &str) -> Deck {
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
        created_at: "2026-12-18T00:00:00Z".to_string(),
        updated_at: "2026-12-18T00:00:00Z".to_string(),
    }
}

fn diy_report() -> kz_store::diy::DiyImportReport {
    kz_store::diy::DiyImportReport {
        imported: 0,
        mapping: Default::default(),
        reasons: Default::default(),
        skipped: Vec::new(),
        templates_imported: 0,
        template_failures: 0,
        partial: false,
    }
}

fn temp_store(tag: &str) -> (PathBuf, kz_store::Store) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-b4b-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("建临时目录");
    let store = kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库");
    (temp, store)
}

/// 高窗（1440×1400）：设置页导入导出 / 数据备份按钮都要在视口内（settings_backup
/// 同口径——egui ScrollArea 剔除视口外 widget，标准高下点不到）。
fn harness(store: kz_store::Store) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1400.0))
        .with_max_steps(1024)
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

fn go(h: &mut Harness<'static, HeldApp>, page: Page) {
    with_app_mut(h, |a| a.route.switch_to(page, 1.0));
    h.run();
}

/// A6 F5：回收站浮层进 Esc 链（deck_trash.rs 接口注释承诺 × / Esc / 遮罩同链）。
#[test]
fn esc_closes_deck_trash() {
    let (temp, store) = temp_store("trash");
    let mut h = harness(store);
    go(&mut h, Page::Settings);
    h.get_by_label("打开回收站").click();
    h.run();
    assert!(
        with_app(&h, |a| a.deck_trash.active()),
        "点开回收站应 active"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.deck_trash.active()),
        "Esc 应关闭回收站浮层"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// A6 F5：设置封面浮层进 Esc 链（deck_cover.rs 接口注释承诺确认 / Esc / × / 遮罩同链）。
#[test]
fn esc_closes_deck_cover() {
    let (temp, store) = temp_store("cover");
    let mut h = harness(store);
    go(&mut h, Page::Decks);
    with_app_mut(&h, |a| {
        let d = deck("d1", "封面用套");
        a.deck_cover.open(1.0, &d, &a.data, &a.diy);
    });
    h.run();
    assert!(with_app(&h, |a| a.deck_cover.active()), "封面浮层应 active");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.deck_cover.active()),
        "Esc 应关闭封面浮层"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// A6 F5（拍板「一并收」）：导出勾选浮层进 Esc 链（M-06：遮罩 / × / Esc 同一套）。
#[test]
fn esc_closes_pack_export() {
    let (temp, store) = temp_store("export");
    let mut h = harness(store);
    go(&mut h, Page::Settings);
    h.get_by_label("导出卡组 ZIP").click();
    h.run();
    assert!(
        with_app(&h, |a| a.pack_export.active()),
        "导出浮层应 active"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.pack_export.active()),
        "Esc 应关闭导出浮层"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// A6 F5（拍板「一并收」）：zip 导入结果浮层进 Esc 链。
#[test]
fn esc_closes_pack_report() {
    let (temp, store) = temp_store("report");
    let mut h = harness(store);
    h.run();
    with_app_mut(&h, |a| {
        a.pack_report.open(1.0, kz_store::ImportReport::default())
    });
    h.run();
    assert!(
        with_app(&h, |a| a.pack_report.active()),
        "导入结果浮层应 active"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.pack_report.active()),
        "Esc 应关闭导入结果浮层"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// A6 F5（拍板「一并收」）：DIY zip 导入报告浮层进 Esc 链（DIY 页内绘制，同一 M-06 壳）。
#[test]
fn esc_closes_diy_zip_report() {
    let (temp, store) = temp_store("diy-report");
    let mut h = harness(store);
    go(&mut h, Page::Diy);
    with_app_mut(&h, |a| a.diy_editor.zip_report.open(1.0, diy_report()));
    h.run();
    assert!(
        with_app(&h, |a| a.diy_editor.zip_report.active()),
        "DIY 导入报告浮层应 active"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.diy_editor.zip_report.active()),
        "Esc 应关闭 DIY 导入报告浮层"
    );
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}

/// A7 F3：「附带卡组图片」勾选随打开复位——勾上 → × 关闭 → 重开应回默认不勾
/// （修前重开仍带勾，直接导出会意外走含图同步渲染）。
#[test]
fn pack_export_include_images_resets_on_reopen() {
    let (temp, store) = temp_store("reset");
    let mut h = harness(store);
    go(&mut h, Page::Settings);
    h.get_by_label("导出卡组 ZIP").click();
    h.run();
    assert!(with_app(&h, |a| a.pack_export.active()));
    // 勾上（行 = CheckBox 无障碍节点，label 随状态换字）。
    h.get_by_label("附带卡组图片：未勾选").click();
    h.run();
    assert!(
        h.query_by_label("附带卡组图片：已勾选").is_some(),
        "点后应已勾选"
    );
    // × 关闭（与 Esc 同一条 close 链；这里用 × 让本测试不依赖 A6 F5）。
    h.get_by_label("关闭导出浮层").click();
    h.run();
    assert!(!with_app(&h, |a| a.pack_export.active()), "× 应关闭浮层");
    // 重开：应复位为默认不勾。
    h.get_by_label("导出卡组 ZIP").click();
    h.run();
    assert!(with_app(&h, |a| a.pack_export.active()), "浮层应重开");
    assert!(
        h.query_by_label("附带卡组图片：未勾选").is_some(),
        "重开后应复位为未勾选"
    );
    assert!(h.query_by_label("附带卡组图片：已勾选").is_none());
    drop(h);
    std::fs::remove_dir_all(&temp).ok();
}
