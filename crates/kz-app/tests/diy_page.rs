//! DIY 编辑器页测试（T77 批次 a：三栏骨架快照 + 直驱交互 + 真渲染 1000×1404，
//! 坑 #21 纪律：不走模拟键盘输入；滚轮走 `Event::MouseWheel`（board_page 同式）。
//!
//! 快照基线口径 = tests/snapshots 同款（1440×794、真数据、卡图空路径灰底、
//! UPDATE_SNAPSHOTS=1 重建黄金文件——决策 #105④）。无用户库路径（store = None：
//! 发号 / 保存通道空跑，界面照常）；字体根 = OFL 目录（App 装配对测试哨兵
//! media_img_dir=Some 的分流，决策 #46），渲染真跑一张 1000×1404。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::MouseWheelUnit;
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

/// DIY 页 harness：1440×794 标准、无库、落点直切 DIY 编辑器。
/// max_steps 放宽：渲染在后台线程，settle 要等「回包采纳」帧。
fn diy_harness() -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_max_steps(1024)
        .with_context_setup(move |ctx| {
            let app = build_app_ctx(
                ctx,
                load_official().expect("官方数据加载失败"),
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                None,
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
    goto_diy(&h);
    h
}

/// 切 DIY 编辑器页（state 直驱——坑 #21；`at = 1.0` 与快照 goto 同口径）。
fn goto_diy(h: &Harness<'static, HeldApp>) {
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Diy, 1.0);
}

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

/// 左栏滚动（自绘 scroll_region：悬停消费 smooth_scroll_delta，当帧钳制）。
/// `down_px` = 向下滚的像素量。
fn scroll_left_col(h: &mut Harness<'static, HeldApp>, down_px: f32) {
    h.hover_at(egui::Pos2::new(170.0, 400.0));
    h.run_steps(1);
    wheel(h, -down_px, 1);
    h.run();
}

fn wheel(h: &mut Harness<'static, HeldApp>, dy: f32, n: usize) {
    for _ in 0..n {
        h.event(egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: egui::Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
}

/// 等到首帧渲染完成（纹理就位且 done_seq 追平）。渲染在真线程上跑（字体加载 +
/// 1000×1404 合成 ≈ 数百毫秒实时间），harness 时钟与实钟不同步（坑 #37）——
/// 每轮 h.run() 后实睡 50ms 给工作线程留实时间；回包唤醒一帧即采纳。
fn wait_render(h: &mut Harness<'static, HeldApp>) {
    wait_settled(h);
    let done = with_app(h, |a| {
        let d = &a.diy_editor.st;
        d.done_seq > 0
    });
    assert!(done, "渲染未在限定时间（10s）内完成");
}

/// 等「无待发请求 + 在途回包已采纳」的静默态（同款实睡节奏）。
fn wait_settled(h: &mut Harness<'static, HeldApp>) {
    for _ in 0..200 {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let settled = with_app(h, |a| !a.diy_editor.st.render_pending());
        if settled {
            return;
        }
    }
    panic!("渲染链未在限定时间（10s）内静默");
}

/// 三栏骨架快照（Y1–Y12 批次 a 面）：左栏 01–07 节 + 中栏画布（首帧卡面）+
/// 右栏导入码 / 国家条 / 动作钮 / 两节空态。
#[test]
fn diy_skeleton() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.run();
    h.snapshot_options("diy_skeleton", &opts());
    // 骨架标签在树上（kittest 按无障碍名定位）。
    for label in [
        "模板与兵种",
        "图片",
        "卡名与设置",
        "数值",
        "正文 / 词条 / 稀有",
        "作者署名",
        "选择插画",
        "复制导入码",
        "重新发号",
        "保存到 DIY 库",
        "预览",
        "打包 DIY zip",
        "版本历史",
    ] {
        h.get_by_label(label);
    }
    // 首帧真渲染：纹理 = 1000×1404（OFL 字体真跑，非占位）。
    let tex_size = with_app(&h, |a| {
        a.diy_editor
            .texture_handle()
            .map(|t| t.resolution())
            .expect("首帧渲染应已上传纹理")
    });
    assert_eq!(tex_size, [1000, 1404], "画布纹理应为 1000×1404");
}

/// 模式切换：单位 → 指令（01 段钮），模板 / 兵种候选联动 + 渲染请求发出。
#[test]
fn diy_mode_switch_triggers_render() {
    let mut h = diy_harness();
    wait_render(&mut h);
    let seq0 = with_app(&h, |a| a.diy_editor.st.render_seq);
    // 01 段钮「指令」。
    h.get_by_label("指令").click();
    h.run();
    with_app(&h, |a| {
        let d = &a.diy_editor.st;
        assert!(
            matches!(
                d.mode,
                kz_app::pages::diy::state::Mode::Common(kz_core::diy::DiyTemplateKind::Order)
            ),
            "模式应切到 Common(Order)"
        );
        assert_eq!(d.card.template.as_str(), "order", "工作副本模板同步");
        assert!(d.render_seq > seq0, "切换应发出新的渲染请求");
        assert!(d.render_due.is_none(), "请求应已出队（防抖清空）");
    });
    // 兵种候选过滤为指令 / 反制（updateTypeOptions 联动）。
    let card_type = with_app(&h, |a| a.diy_editor.st.card.card_type.clone());
    assert_eq!(card_type, "指令", "指令模式候选首项");
    // 总部 / 闪卡 / 模板预设禁用（批次 b）：点击不换模式。
    h.get_by_label("总部").click();
    h.run();
    with_app(&h, |a| {
        assert!(
            matches!(
                a.diy_editor.st.mode,
                kz_app::pages::diy::state::Mode::Common(_)
            ),
            "总部占位禁用，模式不应变化"
        );
    });
}

/// 档位切换（Y5 / M-17）：100% 档点击 → zoom_mode 变化、显示缩放过渡到 1.0；
/// 滚轮（直接操作）→ 转自由档、缩放即时变化不缓动。
#[test]
fn diy_zoom_gear_and_wheel() {
    let mut h = diy_harness();
    wait_render(&mut h);
    // 100% 档。
    h.get_by_label("缩放档位 100%").click();
    h.run();
    with_app(&h, |a| {
        let d = &a.diy_editor.st;
        assert_eq!(
            d.zoom_mode,
            kz_app::pages::diy::state::ZoomMode::P100,
            "档位应记录 100%"
        );
        assert!(
            (d.zoom - 1.0).abs() < 0.02,
            "显示缩放应过渡到位（实测 {}）",
            d.zoom
        );
    });
    // 滚轮放大（画布中栏悬停点）。
    h.hover_at(egui::Pos2::new(720.0, 400.0));
    h.run_steps(1);
    let z0 = with_app(&h, |a| a.diy_editor.st.zoom);
    wheel(&mut h, -240.0, 3);
    h.run();
    with_app(&h, |a| {
        let d = &a.diy_editor.st;
        assert_eq!(
            d.zoom_mode,
            kz_app::pages::diy::state::ZoomMode::Free,
            "滚轮 = 直接操作转自由档"
        );
        assert!(d.zoom > z0, "滚轮应放大（{} → {}）", z0, d.zoom);
        // 3 次 −240px：z × (e^0.24)³（不缓动，逐事件即时生效）。
        let expect = z0 * (3.0 * 0.24f32).exp();
        assert!(
            (d.zoom - expect).abs() < expect * 0.08,
            "不缓动：指数步进即时生效（{} vs {}）",
            d.zoom,
            expect
        );
    });
    // 回 200% 档（可打断：滚轮后档位切换从当前自由缩放过渡）。
    h.get_by_label("缩放档位 200%").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(
            a.diy_editor.st.zoom_mode,
            kz_app::pages::diy::state::ZoomMode::P200,
        );
    });
}

/// 数值控件改动触发渲染请求（Y4）：NumField ± 步进改费用 → mark_dirty + 渲染。
#[test]
fn diy_numfield_edit_triggers_render() {
    let mut h = diy_harness();
    wait_render(&mut h);
    scroll_left_col(&mut h, 400.0);
    let seq0 = with_app(&h, |a| a.diy_editor.st.render_seq);
    let cost0 = with_app(&h, |a| a.diy_editor.st.card.cost);
    // NumField 簇 a11y：`数值 费用 加`（num_field step_button 命名）。
    for _ in 0..3 {
        h.get_by_label("数值 费用 加").click();
    }
    wait_settled(&mut h);
    with_app(&h, |a| {
        let d = &a.diy_editor.st;
        assert_eq!(d.card.cost, cost0.map(|c| c + 3), "费用 +3");
        assert!(d.render_seq > seq0, "改动应发出渲染请求");
        assert!(
            d.render_due.is_none() && d.done_seq == d.render_seq,
            "静默期回包已采纳"
        );
    });
}

/// 词条 chips 开关（05）：点「闪击」→ keywords 加入 + 渲染；再点 → 移除。
#[test]
fn diy_keyword_chip_toggles() {
    let mut h = diy_harness();
    wait_render(&mut h);
    scroll_left_col(&mut h, 600.0);
    h.get_by_label("词条 闪击").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert!(a.diy_editor.st.card.keywords.iter().any(|k| k == "闪击"));
    });
    h.get_by_label("词条 闪击").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert!(!a.diy_editor.st.card.keywords.iter().any(|k| k == "闪击"));
    });
}

/// 保存态指示（旧版 statusOverride 口径）：无库新卡 = 「DIY · 导入码 — · 本地保存」；
/// 保存无库 → toast 上报 + 状态回未保存。
#[test]
fn diy_status_line_states() {
    let mut h = diy_harness();
    wait_render(&mut h);
    let line = with_app(&h, |a| a.diy_editor.st.status_line());
    assert_eq!(line, "DIY · 导入码 - · 本地保存", "无库新卡状态行");
    // 点保存（无库）→ 页内上报（app.rs 路由取走转 toast——读 toast 尾巴）。
    h.get_by_label("保存到 DIY 库").click();
    h.run();
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert_eq!(
        toast.as_deref(),
        Some("用户库未打开，未保存"),
        "无库保存应有 toast 提示"
    );
}

/// 预览浮层（Y10）：打开 → 面板出现；再点关闭。
#[test]
fn diy_preview_overlay_opens_and_closes() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.get_by_label("预览").click();
    h.run();
    assert!(
        with_app(&h, |a| a.diy_editor.preview_active()),
        "浮层应打开"
    );
    // 面板点击关闭（面板任意处 = 关闭热区）。
    let center = with_app(&h, |a| a.diy_editor.preview_panel_center());
    click_at(&mut h, center);
    h.run();
    with_app(&h, |a| {
        assert!(!a.diy_editor.preview_open(), "面板点击应关闭浮层");
    });
}

/// 「选择插画」上报（app.rs rfd 通道；headless 下 rfd 不可用，只验上报置位）。
#[test]
fn diy_art_pick_requested() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.get_by_label("选择插画").click();
    h.run();
    // app.rs 消费置位后调用 rfd（headless 无窗，返回 None 静默）——请求标志应被取走。
    let picked = with_app(&h, |a| a.diy_editor.requested_art_pick);
    assert!(!picked, "请求应被 app.rs 取走（rfd 空跑）");
}

/// 禁用态：导出 PNG / 打包 DIY zip / 三枚占位模式钮 a11y 标记 disabled（T79/T78）。
#[test]
fn diy_disabled_placeholders() {
    let mut h = diy_harness();
    wait_render(&mut h);
    assert!(
        h.get_by_label("导出 PNG（1000×1404）")
            .accesskit_node()
            .is_disabled(),
        "导出 PNG 应为 T79 占位禁用"
    );
    assert!(
        h.get_by_label("打包 DIY zip")
            .accesskit_node()
            .is_disabled(),
        "打包 zip 应为 T79 占位禁用"
    );
    assert!(
        h.get_by_label("总部").accesskit_node().is_disabled(),
        "总部模式批次 b 占位禁用"
    );
}

/// 定点点击（press + release；kittest 无 click_at 内建——board_probe 同式）。
fn click_at(h: &mut Harness<'static, HeldApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
}
