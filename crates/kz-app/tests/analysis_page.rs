//! T67 · 数据分析页三栏骨架测试（快照 + 直驱交互，坑 #21 纪律：不走模拟输入）。
//!
//! 快照基线口径 = tests/snapshots/harness.rs 同款（1440×794、真数据、卡图空路径
//! 灰底、UPDATE_SNAPSHOTS=1 重建黄金文件——决策 #105④）；黄金图落
//! `tests/snapshots/analysis_*.png`（与既有 91 张同目录）。
//! 无用户库路径（store = None → decks 注入内存样例）；交互断言读 App 状态。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::Page;
use kz_app::state::AppState;

type HeldApp = Arc<Mutex<Option<App>>>;

/// 快照落点锚死 crate 内 tests/snapshots（与快照 harness.rs `opts()` 同口径）。
fn opts() -> SnapshotOptions {
    SnapshotOptions::new()
        .output_path(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"))
}

/// 分析页 harness：1440×794 标准、无库、卡组缓存注入；落点直切数据分析页。
fn analysis_harness(decks: Vec<kz_core::Deck>) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_context_setup(move |ctx| {
            let mut app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                None,
            );
            app.decks = decks;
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
    goto_analysis(&h);
    h
}

/// 切数据分析页（state 直驱——坑 #21；`at = 1.0` 与快照 goto_decks 同口径）。
fn goto_analysis(h: &Harness<'static, HeldApp>) {
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Analysis, 1.0);
}

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

/// 内存样例卡组（快照 harness `deck_sample` 精简版：3 套、张数各异）。
fn deck_sample() -> Vec<kz_core::Deck> {
    (0..3)
        .map(|i| {
            let mut d = kz_core::Deck {
                id: format!("d{i}"),
                name: format!("测试卡组 {}", i + 1),
                mode: kz_core::MODE_OFFICIAL.into(),
                main_nation: kz_core::Nation::SovietUnion,
                ally_nation: kz_core::Nation::UnitedStates,
                hq_name: None,
                cards: Default::default(),
                cover_card_id: None,
                highlighted: false,
                main_cap: None,
                ally_cap: None,
                ally_gold_allowed: None,
                created_at: "2026-12-16T00:00:00Z".into(),
                updated_at: "2026-12-16T00:00:00Z".into(),
            };
            for _ in 0..(12 + i * 9) {
                d.add_card("7Z", 1);
            }
            d
        })
        .collect()
}

/// 三栏骨架快照（A1/A2 左栏 + A4–A8 题行容器 + A11 两列网格占位）。
/// 进页兜底选首套（样机首行 on）；五节全开。
#[test]
fn analysis_skeleton() {
    let mut h = analysis_harness(deck_sample());
    h.run(); // settle：M-01 淡入播完
    with_app(&h, |a| {
        assert_eq!(
            a.analysis.selected.as_deref(),
            Some("d0"),
            "进页应兜底选中首套"
        );
        assert!(
            a.analysis.open.iter().all(|o| *o),
            "五节默认全开（样机形态）"
        );
    });
    h.snapshot_options("analysis_skeleton", &opts());
}

/// 空态（产品 82）：无卡组 = 整区「从卡组库导入」入口；点击跳卡组库。
#[test]
fn analysis_empty_import() {
    let mut h = analysis_harness(Vec::new());
    h.run();
    h.get_by_label("从卡组库导入").click();
    h.run();
    let (route, decks) = with_app(&h, |a| (a.route.current, a.decks.len()));
    assert_eq!(decks, 0, "前置：空库");
    assert_eq!(route, Page::Decks, "「从卡组库导入」应跳卡组库");
    // 快照取点击前的空态（回读状态后重拍同帧形态即可——重跑一次稳态帧）。
    let mut h = analysis_harness(Vec::new());
    h.run();
    h.snapshot_options("analysis_empty_import", &opts());
}

/// 左栏点选切换（A1 交互面）：点「卡组 测试卡组 2」→ 选中换行。
#[test]
fn analysis_row_click_switches_selection() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    h.get_by_label("卡组 测试卡组 2").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.selected.as_deref(), Some("d1"), "点行应切换选中");
    });
}

/// 中栏分节折叠（产品 3.8「分节可折叠」）：点题行 → 该节收起，其余不动。
#[test]
fn analysis_section_toggle() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    h.get_by_label("参数 2 起手与调度").click();
    h.run();
    with_app(&h, |a| {
        let open = a.analysis.open;
        assert!(!open[1], "第二节应被点收");
        assert!(open[0] && open[2] && open[3] && open[4], "其余节不受影响");
    });
}

/// 「选择其他卡组」（A2）：点击跳卡组库（真实带卡组链路随 T71）。
#[test]
fn analysis_choose_other_deck_jumps_to_decks() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    h.get_by_label("选择其他卡组").click();
    h.run();
    let route = with_app(&h, |a| a.route.current);
    assert_eq!(route, Page::Decks, "「选择其他卡组」应跳卡组库");
}
