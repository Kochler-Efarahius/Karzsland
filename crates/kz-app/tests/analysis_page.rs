//! 数据分析页测试（T67 三栏骨架 + T68 参数面板；快照 + 直驱交互，坑 #21 纪律：
//! 不走模拟输入）。
//!
//! 快照基线口径 = tests/snapshots/harness.rs 同款（1440×794、真数据、卡图空路径
//! 灰底、UPDATE_SNAPSHOTS=1 重建黄金文件——决策 #105④）；黄金图落
//! `tests/snapshots/analysis_*.png`（与既有 91 张同目录）。
//! 无用户库路径（store = None → decks 注入内存样例）；交互断言读 App 状态。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::{NodeT, Queryable};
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
/// max_steps 放宽（默认 4）：T70 起计算走后台线程，`h.run()` 的 settle 循环
/// 要等「回包采纳 + M-16 过渡」完成，帧数随在途时长增长（重输入数百帧）。
fn analysis_harness(decks: Vec<kz_core::Deck>) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_max_steps(1024)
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

/// 可变状态直驱（T68：改卡组张数 / 参数后回放帧验证）。
fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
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
    // 耗时读数钉定值（真实耗时随机器漂移，快照像素要稳——T70）。
    with_app_mut(&h, |a| a.analysis.last_ms = 12.5);
    h.step();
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

// ===== T68 · 参数面板 =====

/// T68 参数面板快照（A3–A8 五节内容）：引导行 + 字段 + 目标牌行 + KPI 28 条。
/// 同时锚播种缺省（d0 = 12×「7Z」→ 目标 1 行，M = 卡表 12 + 总部 1 = 13）。
#[test]
fn analysis_params_panel() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    with_app(&h, |a| {
        let t = &a.analysis.targets;
        assert_eq!(t.len(), 1, "d0 单码卡表应播 1 行目标");
        assert_eq!(a.analysis.params.m, 13, "M 缺省 = totalWithHq");
        assert_eq!(t[0].y, 12, "y 自动带出 = 卡组内张数");
        assert_eq!(t[0].c, 1, "c 缺省 1");
        assert_eq!(a.analysis.active_target, Some(0), "首目标为主口径位");
        // 缺省参数（compute.rs 钳制缺省，样机 10 同值）。
        let p = &a.analysis.params;
        assert_eq!(p.x_s, 4);
        assert_eq!(p.h_s, 5);
        assert_eq!(p.k, 1);
        assert_eq!(p.b, 0);
        assert!((p.q - 0.9).abs() < 1e-9);
        assert_eq!(p.tstar, 4);
        assert_eq!(p.cursor, 1);
        assert_eq!(p.t1, 2);
        assert_eq!(p.t2, 5);
        assert_eq!(p.strategy, kz_core::Strategy::New);
        assert_eq!(p.primary, kz_core::HandSide::First);
        assert!(!p.retrieval_enabled);
        assert_eq!(p.ts, 3);
        assert!(!p.routes_enabled);
        assert_eq!(a.analysis.routes_n, 1);
    });
    // 耗时读数钉定值（真实耗时随机器漂移，快照像素要稳——T70）。
    with_app_mut(&h, |a| a.analysis.last_ms = 12.5);
    h.step();
    h.snapshot_options("analysis_params", &opts());
}

/// KPI 概览 28 条结构断言（A8）：逐行按无障碍名定位，缺一行即 panic。
/// T69 起标签带计算值（`KPI {记号} {名称} {数值}`），前缀匹配定位行。
#[test]
fn analysis_kpi_rows_28() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    for (name, sym) in kz_app::pages::analysis::KPI_ROWS {
        h.get_by_label_contains(&format!("KPI {sym} {name} "));
    }
}

/// 先手 / 后手切换（产品 3.8）：点 seg「后手」→ 主口径切后手，再点回先手。
#[test]
fn analysis_hand_side_switch() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    h.get_by_label("先后手 后手").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(
            a.analysis.params.primary,
            kz_core::HandSide::Second,
            "点 seg 后手应切主口径"
        );
    });
    h.get_by_label("先后手 先手").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.params.primary, kz_core::HandSide::First);
    });
}

/// 数值控件（T68）：± 步进生效 + 越界夹取（q 钳 [0.01,0.99]、M 钳 [1,60]）。
#[test]
fn analysis_num_field_step_and_clamp() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    // q = 0.9，连点 + 12 次（0.9 + 0.12 > 0.99 → 夹上限）。
    for _ in 0..12 {
        h.get_by_label("数值 分位点（q） 加").click();
        h.run();
    }
    with_app(&h, |a| {
        assert!(
            (a.analysis.params.q - 0.99).abs() < 1e-9,
            "q 应夹取上限 0.99，实际 {}",
            a.analysis.params.q
        );
    });
    // 减 3 次 → 0.96（两位小数步进精确）。
    for _ in 0..3 {
        h.get_by_label("数值 分位点（q） 减").click();
        h.run();
    }
    with_app(&h, |a| {
        assert!((a.analysis.params.q - 0.96).abs() < 1e-9);
    });
    // M = 13，连点 + 50 次（13 + 50 = 63 > 60 → 夹上限）。
    for _ in 0..50 {
        h.get_by_label("数值 卡组总数（M） 加").click();
        h.run();
    }
    with_app(&h, |a| {
        assert_eq!(a.analysis.params.m, 60, "M 应夹取上限 60");
    });
}

/// A3 引导行：点「怎么调参数 · 展开」→ 展开态（钮文转收起）。
#[test]
fn analysis_guide_toggle() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    h.get_by_label("怎么调参数 · 展开").click();
    h.run();
    h.get_by_label("先想清楚，再动参数。");
    with_app(&h, |a| assert!(a.analysis.guide_open, "引导应展开"));
    h.get_by_label("怎么调参数 · 收起").click();
    h.run();
    with_app(&h, |a| assert!(!a.analysis.guide_open, "引导应收起"));
    h.get_by_label("数据分析说明 · 展开").click();
    h.run();
    h.get_by_label("数据分析的数是怎么算的");
    h.get_by_label("数据分析说明 · 收起").click();
    h.run();
    assert!(h.query_by_label("数据分析的数是怎么算的").is_none());
}

/// 产品 79「带入」：卡组张数变了 → 点目标牌行 → y 重读卡组张数 + 主口径切该行
/// （重新计算触发随 T70 后台计算）。行在默认视口折叠线下，先滚中栏再点
/// （clip 外的控件不参与命中测试）。
#[test]
fn analysis_target_click_brings_y() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    let name = with_app(&h, |a| a.analysis.targets[0].name.clone());
    with_app_mut(&h, |a| {
        a.decks[0].add_card("7Z", 3); // 12 → 15
        a.analysis.params_scroll = 120.0;
    });
    h.run();
    h.get_by_label(&format!("目标牌 {name}")).click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.active_target, Some(0));
        assert_eq!(a.analysis.targets[0].y, 15, "点行应重读卡组张数（y 带入）");
    });
}

/// 目标牌 × 移除：行清空 + 主口径位回收（节 3 转空态提示）。
#[test]
fn analysis_target_remove() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    let name = with_app(&h, |a| a.analysis.targets[0].name.clone());
    with_app_mut(&h, |a| a.analysis.params_scroll = 120.0);
    h.run();
    let _ = &name;
    // × 钮 bbox 与行内其他叠层核实：打印后仍走 node click。
    h.get_by_label(&format!("移除目标 {name}")).click();
    h.run();
    with_app(&h, |a| {
        assert!(a.analysis.targets.is_empty(), "× 应移除目标行");
        assert_eq!(a.analysis.active_target, None, "主口径位应回收");
    });
}

/// 内存装配（T70 直取）：to_compute_params / to_deck_spec 字段面与钳制缺省对齐；
/// M 与卡组缺省一致时传 None（跟卡组），改过传 Some。
#[test]
fn analysis_assembles_compute_params() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    with_app_mut(&h, |a| {
        let m_default = 13u32;
        let p = a.analysis.to_compute_params(m_default);
        assert_eq!(p.m, None, "M 未改 = 跟卡组");
        assert_eq!(p.x_s, Some(4));
        assert_eq!(p.q, Some(0.9));
        assert_eq!(p.strategy, Some(kz_core::Strategy::New));
        assert_eq!(p.primary, Some(kz_core::HandSide::First));
        assert!(!p.retrieval_enabled);
        assert_eq!(p.ts, Some(3));
        assert!(p.routes.is_empty() || p.routes.iter().all(|r| r.len() == 1));
        let spec = a.analysis.to_deck_spec(m_default);
        assert_eq!(spec.m_default, 13);
        assert_eq!(spec.targets[0].y, 12);
        assert_eq!(spec.targets[0].raw_c, 1);
        // M 改过 → Some。
        a.analysis.params.m = 40;
        let p2 = a.analysis.to_compute_params(m_default);
        assert_eq!(p2.m, Some(40));
    });
}

/// 两位小数格式口径（num_field::fmt2）。
#[test]
fn num_field_fmt2() {
    assert_eq!(kz_app::widgets::num_field::fmt2(0.9), "0.90");
    assert_eq!(kz_app::widgets::num_field::fmt2(0.12345), "0.12");
}

// ===== T69 · 十二张图表 =====

/// 图表用富卡组（deck_sample 单目标 y=12 c=1 → Z_D=1 全程退化平线）。
/// 6×「7Z」+ 6×「8Z」+ 20×「9A」（非目标充数）：M = 32 + 总部 1 = 33
/// （totalWithHq），目标 = 阅兵(y=6, c=1) / 步兵第 95 团(y=6, c=1)，
/// Y = 12 ≤ M，T_c = 28，Z_D = 25 → S_t 渐升曲线（各图形态可辨）。
fn deck_charts_sample() -> Vec<kz_core::Deck> {
    let mut d = kz_core::Deck {
        id: "c0".into(),
        name: "图表卡组".into(),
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
    d.add_card("7Z", 6);
    d.add_card("8Z", 6);
    d.add_card("9A", 20);
    vec![d]
}

/// T69 十二张稳态快照（A10/A11）：每卡标题 + F 徽标 + 副标题读数 + 右上「＋」，
/// 回合轴图带 t* 竖虚线 + 交点圆点 + 读数；检索 / 路线未启用 = 占位读数。
/// 稳态口径：h.run() 推帧到动画结束（默认 step_dt 0.25s ≥ M-16 180ms）。
#[test]
fn analysis_charts_grid_snapshot() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.cur.tstar, 4, "首算回显 t* = 缺省 4");
        assert!(a.analysis.cur.ok, "有效卡组应出图");
        assert_eq!(
            a.analysis.cur.s.len(),
            25,
            "Z_D = 25（M=33 双目标 + 充数牌）"
        );
    });
    // 12 个「＋」钮（每卡一个）。
    assert_eq!(
        h.get_all_by_label_contains("放大 ").count(),
        12,
        "十二张各一个放大钮"
    );
    // 耗时读数钉定值（真实耗时随机器漂移，快照像素要稳——T70）。
    with_app_mut(&h, |a| a.analysis.last_ms = 12.5);
    h.step();
    h.snapshot_options("analysis_charts", &opts());
}

/// 产品 77：改 t* → 竖线和读数随之移动（签名 diff 重算 + M-16 稳态落新值）。
/// 快照与 analysis_charts（t*=4）对比即竖线 / 交点 / 读数位移的证据。
#[test]
fn analysis_charts_tstar_moves() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    with_app_mut(&h, |a| a.analysis.params.tstar = 6);
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.params.tstar, 6);
        let out = a
            .analysis
            .result
            .as_ref()
            .expect("签名变化后应已重算")
            .as_ref()
            .expect("有效卡组应 Ok");
        assert_eq!(out.params.tstar, 6, "compute 回显 t* = 6");
        assert_eq!(a.analysis.cur.tstar, 6);
    });
    // 耗时读数钉定值（真实耗时随机器漂移，快照像素要稳——T70）。
    with_app_mut(&h, |a| a.analysis.last_ms = 12.5);
    h.step();
    h.snapshot_options("analysis_charts_t6", &opts());
}

/// 产品 78：点「＋」铺满图表面板（放大态可改 t*、切先后手）；「−」复原。
#[test]
fn analysis_zoom_full_and_restore() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    h.get_by_label("放大 S_t · 累计达标概率").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.zoom, Some(0), "点＋应进入放大态")
    });
    h.snapshot_options("analysis_zoom", &opts());
    // 放大态切先后手 → 同一参数字段 → 实时重算（主口径回显后手）。
    h.get_by_label("放大 先后手 后手").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.params.primary, kz_core::HandSide::Second);
        let out = a
            .analysis
            .result
            .as_ref()
            .expect("已算")
            .as_ref()
            .expect("ok");
        assert_eq!(out.params.primary, kz_core::HandSide::Second);
    });
    // 放大态改 t*（状态直驱同通道）→ 重算。
    with_app_mut(&h, |a| a.analysis.params.tstar = 5);
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.cur.tstar, 5, "放大态改 t* 实时重算")
    });
    // 「−」复原回两列网格。
    h.get_by_label("复原 S_t · 累计达标概率").click();
    h.run();
    with_app(&h, |a| assert_eq!(a.analysis.zoom, None, "点−应复原"));
}

/// F35 / F36 启用（读数 / 图型切换通道）：检索对比与多路线并集由占位出图。
#[test]
fn analysis_retrieval_routes_enable() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    with_app(&h, |a| {
        assert!(a.analysis.cur.retrieval.is_none(), "未启用检索 = 占位");
        assert!(a.analysis.cur.union.is_none(), "未启用多路线 = 占位");
    });
    with_app_mut(&h, |a| {
        a.analysis.params.retrieval_enabled = true;
        a.analysis.params.routes_enabled = true;
    });
    h.run();
    with_app(&h, |a| {
        assert!(
            a.analysis.cur.retrieval.is_some(),
            "启用检索 → 基线 + 检索两条序列"
        );
        assert!(a.analysis.cur.union.is_some(), "启用多路线 → 容斥并集序列");
    });
    // 检索对比读数从「未启用」换成实值（t_s = 3 …）。
    h.get_by_label_contains("t_s = 3");
}

/// KPI 28 条数值（T69 接 compute）：核心行带实值读数（不再是占位 —）。
#[test]
fn analysis_kpi_values_filled() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    for (name, sym) in [
        ("关键回合达标率", "S_t*"),
        ("期望完成回合", "E[D]"),
        ("目标占比", "Y/M"),
    ] {
        let label = h
            .get_by_label_contains(&format!("KPI {sym} {name} "))
            .accesskit_node()
            .value()
            .unwrap_or_default();
        assert!(
            !label.trim_end().ends_with('—'),
            "{sym} {name} 应为计算值：{label}"
        );
    }
    // S_t* 读数带百分号（deck_charts_sample 下恒有值）。
    let label = h
        .get_by_label_contains("KPI S_t* 关键回合达标率")
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert!(label.contains('%'), "S_t* 应为百分数：{label}");
}

// ===== T70 · 后台计算与取消（产品 80）=====

/// 直推目标行（绕过播种：PanelTarget 全字段构造，card_id None = 灰底缩略格）。
/// `y` 统一张数、c=1；n 与 y 一起决定引擎计算量（探针标定：debug n=12 时
/// y=1 ≈ 0.3s、y=3 ≈ 3s——在途窗口稳定可断言）。
fn push_targets(h: &Harness<'static, HeldApp>, n: usize, y: u32) {
    with_app_mut(h, |a| {
        a.analysis.targets = (0..n)
            .map(|i| kz_app::pages::analysis::PanelTarget {
                code: format!("t{i}"),
                card_id: None,
                name: format!("重目标 {}", i + 1),
                type_name: "步兵".into(),
                image_rel: String::new(),
                y,
                c: 1,
            })
            .collect();
        a.analysis.active_target = Some(0);
    });
}

/// 产品 80「计算不卡界面」验收：12 种目标重输入（debug ≈3s）发起计算，
/// **计算在途时**右栏滚轮仍生效（charts_scroll 位移），状态行显「计算中…」
/// +「取消」钮。后台化前该帧会被 compute 同步卡死（最重例 debug 140ms+
/// 十二种目标秒级），滚动无从谈起。
#[test]
fn analysis_compute_async_ui_stays_responsive() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run(); // 首算（轻输入）落定：回包已采纳、M-16 已完成
    with_app(&h, |a| {
        assert!(!a.analysis.is_computing(), "稳态应空闲");
        assert!(a.analysis.cur.ok, "首算应有图");
    });
    push_targets(&h, 12, 3);
    h.step(); // 该帧提交后台任务（界面帧不等计算）
    with_app(&h, |a| {
        assert!(
            a.analysis.is_computing(),
            "签名变化后应转「计算中」（后台在途）"
        );
    });
    // 在途窗口内滚右栏图表：滚轮事件 → 自绘 scroll_region 偏移位移。
    let before = with_app(&h, |a| a.analysis.charts_scroll);
    h.hover_at(egui::pos2(1100.0, 400.0));
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -120.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Default::default(),
    });
    h.step();
    let (scrolled, still) = with_app(&h, |a| {
        (a.analysis.charts_scroll, a.analysis.is_computing())
    });
    assert!(still, "重输入计算仍在途（断言窗口未提前结束）");
    assert!(
        scrolled > before,
        "计算在途时滚轮仍生效：charts_scroll {before} → {scrolled}"
    );
    // 计算中态锚定：状态行「计算中…」+「取消」钮（新视觉小快照，#105④）。
    h.snapshot_options("analysis_computing", &opts());
    h.remove_cursor();
}

/// 产品 80「点取消能中断」：取消 = 任务 id 失配丢弃口径——立即回空闲、
/// 在途结果永不采纳（12 目标 y=1 跑完后旧图保持不变）；随后改参数重发，
/// 新结果正常采纳。
#[test]
fn analysis_cancel_discards_inflight() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    push_targets(&h, 12, 1); // 重输入（debug ≈0.3s，取消窗口稳定）
    h.step();
    with_app(&h, |a| {
        assert!(a.analysis.is_computing(), "前置：已转计算中")
    });
    h.get_by_label("取消计算").click();
    h.run(); // 点击事件下一帧生效
    with_app(&h, |a| {
        assert!(!a.analysis.is_computing(), "取消应立即回空闲");
    });
    // 重输入跑完（0.3s 内）：id 已失配 → 结果必须被丢弃，画面保持首算旧图
    // （Z_D=25 双目标序列；若误采纳会变成 12 目标长序列）。
    for _ in 0..100 {
        h.step();
    }
    with_app(&h, |a| {
        assert!(!a.analysis.is_computing());
        assert_eq!(
            a.analysis.cur.s.len(),
            25,
            "取消后的在途结果不得上屏（id 失配丢弃）"
        );
    });
    // 状态回空闲可改参数重发：恢复轻目标 + 改 t* → 重算并采纳。
    push_targets(&h, 2, 6);
    with_app_mut(&h, |a| a.analysis.params.tstar = 6);
    h.run();
    with_app(&h, |a| {
        assert!(!a.analysis.is_computing());
        assert_eq!(a.analysis.cur.tstar, 6, "取消后重发应采纳新结果");
        assert!(a.analysis.cur.ok);
    });
}

/// 产品 80 分级提示（两级；文案同引擎 warnings，按当前目标数即时显示）：
/// ≥9 种 = 「明显变慢」，≥13 种 = 「数分钟甚至更久」，8 种 = 无提示。
#[test]
fn analysis_tiered_hints_two_levels() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    push_targets(&h, 8, 1);
    h.run();
    assert!(
        h.query_by_label_contains("计算可能").is_none(),
        "8 种不应出提示"
    );
    push_targets(&h, 9, 1);
    h.run();
    assert!(
        h.query_by_label_contains("计算可能明显变慢").is_some(),
        "9 种应出一级提示"
    );
    assert!(
        h.query_by_label_contains("数分钟甚至更久").is_none(),
        "9 种不应出二级提示"
    );
    push_targets(&h, 13, 1);
    h.run();
    assert!(
        h.query_by_label_contains("计算可能需要数分钟甚至更久")
            .is_some(),
        "13 种应出二级提示"
    );
}

/// 耗时上 UI（T70：T69 记的 last_ms 接 A9 状态行右侧）：轻输入算完后状态行
/// 节点带「耗时 x.x ms」读数。
#[test]
fn analysis_elapsed_ms_on_status_line() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    with_app(&h, |a| {
        assert!(a.analysis.last_ms > 0.0, "后台回包应带耗时");
    });
    let label = h
        .get_by_label_contains("耗时")
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert!(label.contains("ms"), "状态行应显耗时：{label}");
}

/// 引擎 warnings 上 UI（节 1 底部灰字，T68 交接 #3）：c 超出 y 被钳制 →
/// 对应警告原文可见。
#[test]
fn analysis_warnings_shown_in_section_inputs() {
    let mut h = analysis_harness(deck_charts_sample());
    h.run();
    with_app_mut(&h, |a| {
        for t in &mut a.analysis.targets {
            t.c = 9; // y=6 < c=9 → 引擎按 [1,y] 钳制并写警告
        }
    });
    h.run();
    // 两个目标各钳一次 → 两行警告（原文逐条可见）。
    assert_eq!(
        h.query_all_by_label_contains("已按公式上限截断").count(),
        2,
        "c 钳制警告应出现在节 1 底部（每目标一行）"
    );
}

// ===== T71：状态（参数按卡组保存恢复）/ 清空导入 / 卡组库「分析」入口 =====

/// 临时库目录守卫（board_page.rs TempDb 同款：改名再删，删不掉留给 cargo clean）。
struct TempDb(PathBuf);

impl Drop for TempDb {
    fn drop(&mut self) {
        let dead = self.0.with_file_name(format!(
            "{}-dead",
            self.0.file_name().unwrap_or_default().to_string_lossy()
        ));
        if std::fs::rename(&self.0, &dead).is_ok() {
            let _ = std::fs::remove_dir_all(dead);
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// 清理上轮残留（*-dead 无活连接，跨进程可删——坑 #75 先例）。
fn sweep_dead(tag: &str) {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    if let Ok(entries) = std::fs::read_dir(temp) {
        for entry in entries.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                if name.starts_with("kz-app-analysis-") && name.ends_with("-dead") {
                    let _ = std::fs::remove_dir_all(temp.join(name));
                }
            }
        }
    }
    let _ = tag;
}

/// 带临时用户库的分析页 harness（步长 1/60——防抖落库走真实时间推进；
/// 卡组缓存照旧注入内存样例，库里只有 analysis_states 行——与界面「卡组缓存 +
/// user.db 参数行」的真实分工一致）。返回守卫：跨两个 harness 共库时由测试
/// 持有（harness drop 后目录才可能被删）。
fn analysis_store_harness_at(db: &Path, decks: Vec<kz_core::Deck>) -> Harness<'static, HeldApp> {
    let store = kz_store::Store::open(db).expect("打开临时用户库");
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(1024)
        .with_context_setup(move |ctx| {
            let mut app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                Some(store),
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

/// 新库 harness（`CARGO_TARGET_TMPDIR` + pid + tag + 纳秒防撞）。
fn analysis_store_harness(
    tag: &str,
    decks: Vec<kz_core::Deck>,
) -> (Harness<'static, HeldApp>, std::sync::Arc<TempDb>) {
    use std::sync::Arc;
    sweep_dead(tag);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let db = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-analysis-{}-{tag}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&db).expect("建临时目录");
    let guard = Arc::new(TempDb(db.clone()));
    let h = analysis_store_harness_at(&db.join("user.db"), decks);
    (h, guard)
}

/// 产品 81 前半：改参数 → 800ms 防抖落库（签名 ≠ 已存档才计时）；「重开」（同库
/// 换新 App 实例）→ 参数恢复。默认态不写库（磁盘最小——改了才落）。
#[test]
fn analysis_state_saves_and_restores() {
    let decks = deck_sample();
    let (mut h, _guard) = analysis_store_harness("persist", decks.clone());
    h.run();
    // 默认播种不写库：此刻还没有任何 analysis_states 行。
    with_app(&h, |a| {
        let rows: i64 = a
            .store
            .as_ref()
            .unwrap()
            .conn()
            .query_row("SELECT COUNT(*) FROM analysis_states", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "默认态不应落库（磁盘最小口径）");
    });
    // 改参数（state 直驱 t* 4→6）→ 防抖窗口（0.8s ≈ 48 步）走完 → 落库。
    with_app_mut(&h, |a| a.analysis.params.tstar = 6);
    h.run_steps(60);
    let saved = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .analysis_state_get("d0")
            .unwrap()
            .expect("防抖到点应写 analysis_states")
    });
    assert!(saved.contains("\"tstar\":6"), "存档应含新 t*：{saved}");
    // 「重开」：同库换新 App（新 Store 连接 + 参数面内存态归零）→ 进页恢复。
    drop(h);
    let db = _guard.0.join("user.db");
    let mut h2 = analysis_store_harness_at(&db, decks);
    h2.run();
    with_app(&h2, |a| {
        assert_eq!(
            a.analysis.params.tstar, 6,
            "重开进页应恢复存档的 t*（产品 81）"
        );
        assert_eq!(
            a.analysis.active_target,
            Some(0),
            "恢复后目标牌置第一张（产品 75 同口径）"
        );
        assert!(
            a.analysis.result.as_ref().is_some_and(|r| r.is_ok()),
            "恢复 = 写回字段，签名 diff 自动后台重算（T70 交接口径）"
        );
    });
}

/// 产品 81 后半（+82 门）：「清空导入」删该卡组参数行 + 页面回空态（整区
/// 「从卡组库导入」入口，即使还有卡组）；点入口跳卡组库。
#[test]
fn analysis_clear_import_deletes_and_gates() {
    let (mut h, _guard) = analysis_store_harness("clear", deck_sample());
    h.run();
    // 先造一份存档（改参数 + 防抖走完）。
    with_app_mut(&h, |a| a.analysis.params.tstar = 5);
    h.run_steps(60);
    with_app(&h, |a| {
        assert!(
            a.store
                .as_ref()
                .unwrap()
                .analysis_state_get("d0")
                .unwrap()
                .is_some(),
            "前置：存档已落"
        );
    });
    // 点「清空导入」：行删 + 空态门。
    h.get_by_label("清空导入").click();
    h.run();
    with_app(&h, |a| {
        assert!(
            a.store
                .as_ref()
                .unwrap()
                .analysis_state_get("d0")
                .unwrap()
                .is_none(),
            "清空导入应删该卡组的参数行"
        );
        assert_eq!(a.decks.len(), 3, "卡组本身不应被动（只清参数）");
    });
    assert!(
        h.query_by_label_contains("从卡组库导入").is_some(),
        "清空后应回空态入口（产品 81「回到空态」/82 同款门）"
    );
    // 空态入口 → 跳卡组库。
    h.get_by_label("从卡组库导入").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a.route.current),
        Page::Decks,
        "空态入口应跳卡组库"
    );
}

/// 产品 75：卡组库操作面板「分析」→ 分析页左栏选中该卡组 + 自动点第一张
/// 目标牌（置主口径第一行）+ 右侧出 12 张图（计算回包采纳）。
#[test]
fn analysis_panel_entry_brings_deck() {
    let mut h = analysis_harness(deck_sample());
    h.run();
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Decks, 1.0);
        a.decks_page.open_panel("d1", 1.0);
    });
    h.run_steps(12); // M-12 面板滑出动画走完
    h.get_by_label("分析 测试卡组 2").click();
    h.run(); // settle：切页 + 播种 + 后台计算回包采纳
    with_app(&h, |a| {
        assert_eq!(a.route.current, Page::Analysis, "应切进分析页");
        assert_eq!(
            a.analysis.selected.as_deref(),
            Some("d1"),
            "左栏应选中被点卡组（产品 75）"
        );
        assert_eq!(
            a.analysis.active_target,
            Some(0),
            "自动点第一张目标牌（置主口径第一行）"
        );
        assert_eq!(a.analysis.targets.len(), 1);
        assert_eq!(a.analysis.targets[0].code, "7Z");
        assert_eq!(a.analysis.targets[0].y, 21, "y = 卡组内张数（d1 = 21）");
        assert!(
            a.analysis.result.as_ref().is_some_and(|r| r.is_ok()),
            "右侧应出图（计算回包已采纳）"
        );
        assert!(a.analysis.cur.ok && !a.analysis.cur.s.is_empty());
    });
}

/// T71 码域修正防复发线：真实卡组的卡表键 = **官方卡 id**（deck_edit / deckcode /
/// store 加卡同口径）——入口播种必须能解析出目标行（T68 曾只查卡组码域，真实
/// 卡组会静默落零目标、右侧不出图）。
#[test]
fn analysis_entry_real_card_id_deck() {
    let mut h = analysis_harness(deck_sample());
    // 官方卡名先带出来（断言材料；苏联可构筑前两张，**按 id 升序**——播种取
    // deck.cards BTreeMap 序，与 data.cards 语料序不同）。
    let names: Vec<String> = with_app(&h, |a| {
        let mut ids: Vec<String> = a
            .data
            .cards
            .iter()
            .filter(|c| c.nation == kz_core::Nation::SovietUnion && c.buildable())
            .take(2)
            .map(|c| c.id.clone())
            .collect();
        ids.sort();
        ids.iter()
            .filter_map(|id| a.data.card(id).map(|c| c.name.clone()))
            .collect()
    });
    // 换成真实卡 id 键域的卡组（deck_edit / store 加卡同口径）。
    with_app_mut(&h, |a| {
        let mut ids: Vec<String> = a
            .data
            .cards
            .iter()
            .filter(|c| c.nation == kz_core::Nation::SovietUnion && c.buildable())
            .take(2)
            .map(|c| c.id.clone())
            .collect();
        ids.sort();
        let mut d = kz_core::Deck {
            id: "dreal".into(),
            name: "真实键域卡组".into(),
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
        for id in &ids {
            d.add_card(id, 12);
        }
        a.decks = vec![d];
    });
    // 从卡组库「分析」进该卡组。
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Decks, 1.0);
        a.decks_page.open_panel("dreal", 1.0);
    });
    h.run_steps(12);
    h.get_by_label("分析 真实键域卡组").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.selected.as_deref(), Some("dreal"));
        assert_eq!(
            a.analysis.targets.len(),
            2,
            "卡表前两码都应解析成目标行（卡 id 键域）"
        );
        assert!(
            !names.is_empty() && a.analysis.targets[0].name == names[0],
            "目标名应解析为官方卡名：{} vs {:?}",
            a.analysis.targets[0].name,
            names
        );
        assert_eq!(a.analysis.targets[0].y, 12);
        assert!(
            a.analysis.result.as_ref().is_some_and(|r| r.is_ok()),
            "右侧出图（产品 75 的「12 张图」链路）"
        );
    });
}

/// 产品 75 × 81 组合：带卡组进页时优先恢复存档（无存档才播种默认）——存档里
/// 的参数 / 目标 y·c 原样回来（接口契约第 6 册同形 JSON 的最小形状也能读）。
#[test]
fn analysis_entry_restores_saved_params() {
    let (mut h, _guard) = analysis_store_harness("entry-restore", deck_sample());
    h.run();
    // 直接落一份存档（子集字段——serde 缺省补齐，与接口 state PUT 同形）。
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .analysis_state_put(
                "d1",
                r#"{"version":1,"params":{"tstar":6,"q":0.8},
                    "targets":[{"card_id":"7Z","y":21,"c":2}],"routes_n":1}"#,
                "2026-12-16T00:00:00Z",
            )
            .unwrap();
    });
    // 从卡组库「分析」进 d1。
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Decks, 1.0);
        a.decks_page.open_panel("d1", 1.0);
    });
    h.run_steps(12);
    h.get_by_label("分析 测试卡组 2").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.selected.as_deref(), Some("d1"));
        assert_eq!(a.analysis.params.tstar, 6, "应恢复存档 t* 而非默认 4");
        assert!((a.analysis.params.q - 0.8).abs() < 1e-9, "应恢复存档 q");
        assert_eq!(a.analysis.targets[0].c, 2, "应恢复存档阈值 c");
        assert_eq!(a.analysis.active_target, Some(0), "目标牌置第一张");
        assert!(
            a.analysis.result.as_ref().is_some_and(|r| r.is_ok()),
            "恢复后签名 diff 自动重算"
        );
    });
}

/// DIY 卡组进分析页（M9 接入补测，需求方 2026-12-17 实机反馈）：此前
/// resolve_deck_card 只查官方数据，DIY 卡组目标牌全被剔除 =「点击卡组后
/// 未能正确进入卡组」。目标牌应按 DIY 16 位码解析出卡名 / 兵种。
#[test]
fn analysis_diy_deck_targets_resolve() {
    let mut decks = deck_sample();
    let mut d = decks[0].clone();
    d.id = "diy0".into();
    d.name = "DIY 测试卡组".into();
    d.mode = kz_core::MODE_DIY.into();
    d.cards = Default::default();
    for _ in 0..3 {
        d.add_card("D20261217000000A1", 1);
    }
    decks.push(d);
    let diy = vec![kz_core::DiyCard {
        code: "D20261217000000A1".into(),
        name: "测试DIY坦克".into(),
        nation: kz_core::Nation::SovietUnion,
        cost: Some(4),
        action_cost: Some(1),
        attack: Some(5),
        defense: Some(3),
        rarity: kz_core::Rarity::Gold,
        card_type: "坦克单位".into(),
        series: "基础".into(),
        text: "测试正文".into(),
        keywords: vec!["闪击".into()],
        thumb_rel: String::new(),
        layout: serde_json::Value::Null,
    }];
    // 独立 harness（diy 列表须在首帧播种前注入——ensure_seeded 只在选中
    // 变化时跑，事后补注不重播）。
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let diy_for_ctx = diy.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_max_steps(1024)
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
            app.diy = diy_for_ctx;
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
    h.run();
    h.get_by_label("卡组 DIY 测试卡组").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(
            a.analysis.selected.as_deref(),
            Some("diy0"),
            "点行应切到 DIY 卡组"
        );
        assert_eq!(
            a.analysis.targets.first().map(|t| t.name.as_str()),
            Some("测试DIY坦克"),
            "DIY 目标牌应按码解析出卡名"
        );
        assert_eq!(
            a.analysis.targets.first().map(|t| t.type_name.as_str()),
            Some("坦克单位"),
            "DIY 目标牌应带兵种灰字"
        );
        assert_eq!(
            a.analysis.targets.first().map(|t| t.card_id.clone()),
            Some(None),
            "DIY 目标行无官方卡图 → card_id None（灰占位）"
        );
    });
}

/// 从左栏进组后应能选到前两种之外的牌，按卡组张数带入，并能取消和切组。
#[test]
fn analysis_pick_from_full_deck() {
    let (mut h, _guard) = analysis_store_harness("pick", deck_sample());
    let (last, name) = with_app_mut(&h, |a| {
        let d = &mut a.decks[0];
        d.cards.clear();
        for card in a.data.cards.iter().filter(|c| c.buildable()).take(5) {
            d.add_card(&card.id, 2);
        }
        let last = d.cards.keys().next_back().unwrap().clone();
        let name = a.data.card(&last).unwrap().name.clone();
        (last, name)
    });
    h.run();
    h.get_by_label("卡组 测试卡组 1").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("组内卡牌 ").count(), 5);
    let label = format!("组内卡牌 {name}");
    h.get_by_label(&label).click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.analysis.targets.len(), 3);
        assert_eq!(a.analysis.targets[2].code, last);
        assert_eq!(a.analysis.targets[2].y, 2);
        assert_eq!(a.analysis.active_target, Some(2));
        assert!(a.analysis.result.as_ref().is_some_and(|r| r.is_ok()));
    });
    h.get_by_label(&label).click();
    h.run();
    with_app(&h, |a| assert_eq!(a.analysis.targets.len(), 2));
    h.get_by_label(&label).click();
    h.run();
    h.get_by_label("返回卡组列表").click();
    h.run();
    h.get_by_label("卡组 测试卡组 2").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("组内卡牌 ").count(), 1);
    with_app(&h, |a| assert_eq!(a.analysis.targets[0].y, 21));
    h.get_by_label("返回卡组列表").click();
    h.run();
    h.get_by_label("卡组 测试卡组 1").click();
    h.run();
    with_app(&h, |a| assert_eq!(a.analysis.targets[2].code, last));
}
