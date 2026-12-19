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

/// 发布时关闭 image 默认格式后，四种插画都要能通过真实导入链路。
#[test]
fn diy_import_decodes_supported_formats() {
    use image::ImageFormat::{Gif, Jpeg, Png, WebP};

    let mut page = kz_app::pages::diy::DiyPage::default();
    for format in [Png, Jpeg, WebP, Gif] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2)
            .write_to(&mut bytes, format)
            .unwrap();
        let bytes = bytes.into_inner();
        if format == Gif {
            assert_eq!(kz_render::image_ext(&bytes), None, "白板不收 GIF");
        }
        page.set_art(bytes, format!("{format:?}"), 0.0).unwrap();
        assert_eq!(page.st.art.as_ref().unwrap().dimensions(), (3, 2));
    }
}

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

/// 可变状态直驱（坑 #21：编辑工作副本不经键盘输入）。
fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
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
    // 骨架金样使用国家图标占位框，固定资源状态，避免与后台解码竞速（坑 #51）。
    with_app_mut(&h, |a| a.icon_dir = PathBuf::from(".kittest-no-media"));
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
    // 总部可点（批次 b）：单 state 切模板（setMode 语义）。
    h.get_by_label("总部").click();
    h.run();
    with_app(&h, |a| {
        assert!(
            matches!(
                a.diy_editor.st.mode,
                kz_app::pages::diy::state::Mode::Location
            ),
            "总部模式应切换"
        );
        assert_eq!(
            a.diy_editor.st.card.template.as_str(),
            "location",
            "切总部即改 template"
        );
    });
    // 回单位 / 指令：从总部回 common 恒单位（旧版判据「template 是否 order」）。
    h.get_by_label("单位 / 指令").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(
            a.diy_editor.st.card.template.as_str(),
            "unit",
            "从总部回 common 恒单位"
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
    scroll_left_col(&mut h, 740.0); // 680→740：2026-12-17 修订批（三）左栏新增「插画高度」行后内容下移，实测 740 可点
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
    scroll_left_col(&mut h, 740.0); // 同上（680→740）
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

/// 禁用态：导出 PNG / 打包 DIY zip / 导入 / 导出预设 a11y 标记 disabled（T79）。
#[test]
fn diy_disabled_placeholders() {
    let mut h = diy_harness();
    wait_render(&mut h);
    // T79 起 PNG / zip 导出已接通（可点；headless 下 rfd 请求被吞）。
    assert!(
        !h.get_by_label("导出 PNG（1000×1404）")
            .accesskit_node()
            .is_disabled(),
        "导出 PNG 应为可用（T79 接通）"
    );
    assert!(
        !h.get_by_label("打包 DIY zip")
            .accesskit_node()
            .is_disabled(),
        "打包 zip 应为可用（T79 接通）"
    );
    // 模板预设页导入 / 导出预设（T79 zip 通道）。
    h.get_by_label("模板预设").click();
    h.run();
    assert!(
        h.get_by_label("导入预设").accesskit_node().is_disabled(),
        "导入预设应为 T79 占位禁用"
    );
    assert!(
        h.get_by_label("导出预设").accesskit_node().is_disabled(),
        "导出预设应为 T79 占位禁用"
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

// ============================================================================
// 批次 b（T77b / T78）：三模式快照 + 版本历史 / DIY 库 / 模板预设真库链
// ============================================================================

/// 临时库目录守卫（analysis_page.rs TempDb 同款）。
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

/// 带临时用户库的 DIY harness（步长 1/60——防抖 / 保存链走真实时间推进）。
fn diy_store_harness(tag: &str) -> (Harness<'static, HeldApp>, Arc<TempDb>) {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = temp.join(format!("kz-app-diy-{}-{tag}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let guard = Arc::new(TempDb(dir));
    let store = kz_store::Store::open(&guard.0.join("user.db")).expect("打开临时用户库");
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(1.0 / 60.0)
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
    goto_diy(&h);
    (h, guard)
}

/// 右栏滚动（自绘 scroll_region：悬停消费 smooth_scroll_delta，当帧钳制）。
fn scroll_right_col(h: &mut Harness<'static, HeldApp>, down_px: f32) {
    h.hover_at(egui::Pos2::new(1250.0, 400.0));
    h.run_steps(1);
    wheel(h, -down_px, 1);
    h.run();
}

/// 等保存链落库完成（Saved 且渲染静默）。
fn wait_saved(h: &mut Harness<'static, HeldApp>) {
    wait_settled(h);
    for _ in 0..200 {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let saved = with_app(h, |a| {
            a.diy_editor.st.save == kz_app::pages::diy::state::SaveState::Saved
                && !a.diy_editor.st.render_pending()
                && a.diy_editor.persisted
        });
        if saved {
            return;
        }
    }
    panic!("保存未在限定时间（10s）内落库");
}

/// 总部模式快照（T77b）：五国芯片 + 自定义 / 英文名 / 总部血量 / 启用遮罩；
/// 渲染真跑（总部模板 1000×1404）。
#[test]
fn diy_location_mode_snapshot() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.get_by_label("总部").click();
    wait_settled(&mut h);
    h.run();
    h.snapshot_options("diy_location_mode", &opts());
    for label in [
        "英文名 输入",
        "数值 总部血量 加",
        "莫斯科",
        "华盛顿",
        "伦敦",
        "阿登",
        "仰光",
        "自定义",
    ] {
        h.get_by_label(label);
    }
    // 芯片点击 = 套国家 + 英文名占位（setMode 单 state 语义照旧版）。
    h.get_by_label("莫斯科").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert_eq!(
            st.card.nation,
            kz_core::Nation::SovietUnion,
            "莫斯科芯片 = 04苏联"
        );
        assert_eq!(st.card.english_name, "MOSCOW", "英文名占位预填");
        assert_eq!(st.loc_chip, 1);
    });
    let tex_size = with_app(&h, |a| {
        a.diy_editor
            .texture_handle()
            .map(|t| t.resolution())
            .expect("总部渲染应已上传纹理")
    });
    assert_eq!(tex_size, [1000, 1404]);
}

/// 闪卡模式快照（T77b）：6 色圆点 + 分支段钮 + 字色段钮；色点选中 → flash_color。
#[test]
fn diy_flash_mode_snapshot() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.get_by_label("闪卡").click();
    wait_settled(&mut h);
    // 点红色圆点（a11y 名 = 闪卡颜色 红色）。
    h.get_by_label("闪卡颜色 红色").click();
    wait_settled(&mut h);
    h.run();
    h.snapshot_options("diy_flash_mode", &opts());
    for label in [
        "闪卡颜色 金色",
        "闪卡颜色 红色",
        "闪卡颜色 黑色",
        "闪卡颜色 青色",
        "白字",
        "黑字",
        "陆军",
        "空军",
        "指令",
    ] {
        h.get_by_label(label);
    }
    with_app(&h, |a| {
        assert_eq!(
            a.diy_editor.st.card.flash_color,
            kz_core::diy::FlashColor::Red
        );
        assert_eq!(a.diy_editor.st.card.template.as_str(), "flash");
    });
}

/// 模板预设模式快照（T78）：左栏四节 + 右栏本地模板库（空态）。
#[test]
fn diy_preset_mode_snapshot() {
    let mut h = diy_harness();
    wait_render(&mut h);
    h.get_by_label("模板预设").click();
    h.run();
    h.snapshot_options("diy_preset_mode", &opts());
    for label in [
        "上传底色图",
        "上传种类图标",
        "上传词条图标",
        "上传角标",
        "保存当前模板",
        "导入预设",
        "导出预设",
    ] {
        h.get_by_label(label);
    }
}

/// 保存两次 → 两条版本；回滚 V1 → 画布内容回 V1 + 版本 +1（产品 87）。
#[test]
fn diy_save_twice_then_revert() {
    let (mut h, _guard) = diy_store_harness("revert");
    wait_render(&mut h);
    // 保存 #1（默认卡名「新制卡」）→ v1。
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    let code = with_app(&h, |a| a.diy_editor.st.card.code.clone());
    assert!(!code.is_empty());
    // 保存 #2（改名「钢铁前线」）→ v2。
    with_app_mut(&h, |a| {
        a.diy_editor.st.card.name = "钢铁前线".to_owned();
        a.diy_editor.st.mark_dirty(0.0);
    });
    wait_settled(&mut h);
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    with_app(&h, |a| {
        let vs = &a.diy_editor.st.versions;
        assert_eq!(vs.len(), 2, "保存两次 = 两条版本");
        assert_eq!(vs[0].version, 2, "版本降序");
    });
    // 回滚 v1（confirm 链）→ 卡名回「新制卡」+ 版本 v3（回滚生成新版本）。
    h.get_by_label("回滚版本 v1").click();
    h.run();
    assert!(
        with_app(&h, |a| a.diy_editor.confirm_active()),
        "回滚应有二次确认"
    );
    h.get_by_label("回滚").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert_eq!(st.card.name, "新制卡", "画布内容应回 v1");
        assert_eq!(st.card.code, code, "回滚码不变");
        assert_eq!(st.versions.len(), 3, "回滚生成新版本（历史不删）");
        assert_eq!(st.versions[0].version, 3);
    });
}

/// DIY 库：保存两张 → 列表两行（名称 + 模板标签）；载入全字段回填；删非当前卡；
/// ＋新卡清空 + 新码。
#[test]
fn diy_library_load_delete_newcard() {
    let (mut h, _guard) = diy_store_harness("lib");
    wait_render(&mut h);
    // 卡 1：默认名「新制卡」→ 保存。
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    let code1 = with_app(&h, |a| a.diy_editor.st.card.code.clone());
    // ＋新卡 → 改名 + 改国家 → 保存卡 2。
    h.get_by_label("＋新卡").click();
    wait_settled(&mut h);
    with_app_mut(&h, |a| {
        let st = &mut a.diy_editor.st;
        assert_eq!(st.card.name, "新制卡", "新卡清空回默认");
        assert!(st.card.code != code1, "新卡应发新码");
        st.card.name = "高原雄狮".to_owned();
        st.mark_dirty(0.0);
    });
    wait_settled(&mut h);
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    let code2 = with_app(&h, |a| a.diy_editor.st.card.code.clone());
    with_app(&h, |a| {
        assert_eq!(a.diy_editor.st.cards_cache.len(), 2, "库内两张");
    });
    // 载入卡 1（点行；右栏滚到底部露出库列表行）→ 全字段回填 + 码切换。
    scroll_right_col(&mut h, 900.0);
    h.get_by_label("载入 新制卡").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert_eq!(st.card.code, code1, "载入卡 1");
        assert_eq!(st.card.name, "新制卡");
        assert!(a.diy_editor.persisted, "载入卡已持久化");
    });
    // 删卡 2「高原雄狮」（行尾「删」→ confirm）→ 软删出列表；当前卡不受影响。
    h.get_by_label("删 高原雄狮").click();
    h.run();
    h.get_by_label("确认").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert_eq!(a.diy_editor.st.cards_cache.len(), 1, "删后剩一张");
        assert_eq!(a.diy_editor.st.card.code, code1, "删非当前卡不切卡");
    });
    // ＋新卡（载入态被打断）→ 默认 + 新码。
    h.get_by_label("＋新卡").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert_eq!(st.card.name, "新制卡");
        assert!(st.card.code != code1 && st.card.code != code2, "再发新码");
        assert!(!a.diy_editor.persisted);
    });
    // 删当前卡（先载入卡 1，再删）→ 自动 ＋新卡（旧版 deleteCard 口径）。
    h.get_by_label("载入 新制卡").click();
    wait_settled(&mut h);
    scroll_right_col(&mut h, 900.0);
    h.get_by_label("删 新制卡").click();
    h.run();
    h.get_by_label("确认").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert!(st.cards_cache.is_empty(), "库里唯一一张已删");
        assert_eq!(st.card.name, "新制卡", "删当前卡 = 自动新卡（默认态）");
        assert!(!a.diy_editor.persisted);
        assert!(st.card.code != code1, "自动补发新码");
    });
}

/// 模板预设链（T78）：命名浮层保存国标预设（bar 型取当前 RGB）→ 应用 =
/// bar_show + RGB；词条预设保存 + 应用 = 追加词条去重；删除预设 confirm。
#[test]
fn diy_preset_save_apply_chain() {
    let (mut h, _guard) = diy_store_harness("preset");
    wait_render(&mut h);
    // 当前 RGB 改红（bar 型取「当前 RGB」）。
    with_app_mut(&h, |a| {
        a.diy_editor.st.card.layout.bar_rgb = [178, 45, 63];
    });
    h.get_by_label("模板预设").click();
    h.run();
    // 打开命名浮层 → 输名称 → 确认（默认类型 = 国标底色）。
    h.get_by_label("保存当前模板").click();
    h.run();
    assert!(
        with_app(&h, |a| a.diy_editor.name_modal_active()),
        "命名浮层应打开"
    );
    h.get_by_label("预设名 输入").click();
    h.get_by_label("预设名 输入").type_text("赤红底色");
    h.run();
    h.get_by_label("保存预设").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert_eq!(a.diy_editor.st.presets.len(), 1, "预设已入库");
        let p = &a.diy_editor.st.presets[0];
        assert_eq!(p.name, "赤红底色");
        assert_eq!(p.color_rgb, Some([178, 45, 63]));
    });
    // 应用 bar 预设 → 卡开底色条 + 取色。
    h.get_by_label("应用 赤红底色").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let st = &a.diy_editor.st;
        assert!(st.card.layout.bar_show, "应用 bar = bar_show");
        assert_eq!(st.card.layout.bar_rgb, [178, 45, 63], "应用 bar = 取色");
    });
    // 词条预设：先填词条名 → 命名浮层切「词条」类型 → 保存 → 应用。
    with_app_mut(&h, |a| {
        a.diy_editor.st.preset.kw_text = "坚守".to_owned();
    });
    h.get_by_label("保存当前模板").click();
    h.run();
    h.get_by_label("预设名 输入").click();
    h.get_by_label("预设名 输入").type_text("坚守词条");
    h.run();
    h.get_by_label("类型 词条").click();
    h.run();
    h.get_by_label("保存预设").click();
    wait_settled(&mut h);
    h.get_by_label("应用 坚守词条").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        let kws = &a.diy_editor.st.card.keywords;
        assert!(kws.iter().any(|k| k == "坚守"), "应用词条 = 追加");
    });
    // 再次应用 = 去重（仍 1 条）。
    h.get_by_label("应用 坚守词条").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert_eq!(
            a.diy_editor
                .st
                .card
                .keywords
                .iter()
                .filter(|k| *k == "坚守")
                .count(),
            1,
            "应用词条去重"
        );
    });
    // 删除国标预设（confirm）→ 列表剩 1。
    h.get_by_label("删除 赤红底色").click();
    h.run();
    h.get_by_label("确认").click();
    wait_settled(&mut h);
    with_app(&h, |a| {
        assert_eq!(a.diy_editor.st.presets.len(), 1);
        assert_eq!(a.diy_editor.st.presets[0].name, "坚守词条");
    });
}

// ============================================================================
// T79：PNG 导出 + DIY zip 导出/导入全链
// ============================================================================

/// T79 临时文件落点（CARGO_TARGET_TMPDIR + 纳秒防撞）。
fn t79_tmp(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("t79-{tag}-{nanos}"))
}

/// PNG 导出链（产品 84）：右栏钮 headless 吞 rfd（不挂死）→ 直调
/// begin_png_export（rfd 后半链）→ 等最新帧 → 1000×1404 PNG 落盘。
#[test]
fn diy_png_export_chain() {
    let mut h = diy_harness();
    wait_render(&mut h);
    // 右栏钮在树 + 点击（headless 吞 rfd 请求——验证不挂死）。
    scroll_right_col(&mut h, 900.0);
    h.get_by_label("导出 PNG（1000×1404）").click();
    h.run();
    let out = t79_tmp("png");
    std::fs::create_dir_all(&out).unwrap();
    let file = out.join("试作_1000x1404_20261217120000.png");
    with_app_mut(&h, |a| a.diy_editor.begin_png_export(file.clone()));
    // 等落盘（渲染静默后下一帧编码写出）。
    let mut written = false;
    for _ in 0..200 {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(50));
        if file.exists() {
            written = true;
            break;
        }
    }
    assert!(written, "PNG 未在限定时间内落盘");
    assert!(
        !with_app(&h, |a| a.diy_editor.png_export_pending()),
        "门应清位"
    );
    // 尺寸断言 = 1000×1404（产品 84）。
    let bytes = std::fs::read(&file).unwrap();
    let (w, hgt) =
        image::GenericImageView::dimensions(&image::load_from_memory(&bytes).expect("PNG 解码"));
    assert_eq!((w, hgt), (1000, 1404));
}

/// DIY zip 导出 → 导入往返 + 冲突改号（产品 89 / T79 全链）：
/// UI 保存 → store 导出 zip（真国家图标目录）→ 软删清库 → 后台线程导入 →
/// 报告浮层 + 库恢复；同包再导 → 冲突自动改号（原卡不动）。
#[test]
fn diy_zip_export_import_roundtrip_and_conflict() {
    let (mut h, guard) = diy_store_harness("zip");
    wait_render(&mut h);
    // 保存当前卡（默认名「新制卡」）。
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    let code = with_app(&h, |a| a.diy_editor.st.card.code.clone());
    // 导出 zip（App 装配的真实国家图标目录 → icons/ 有图）。
    let zip_path = guard.0.join("t79-roundtrip.zip");
    let zip_len = with_app_mut(&h, |a| {
        let bytes = a
            .store
            .as_ref()
            .expect("store")
            .diy_zip_export(&a.icon_dir)
            .expect("整包导出");
        std::fs::write(&zip_path, &bytes).unwrap();
        bytes.len()
    });
    assert!(zip_len > 0, "导出非空");
    // 清库（直驱 SQL——软删占码永不复用，占码会让往返变成改号；回收站 /
    // purge 随 T81，此处用连接层清 diy_cards + diy_codes 让码位回到空闲）。
    with_app_mut(&h, |a| {
        let store = a.store.as_mut().expect("store");
        store.conn().execute("DELETE FROM diy_cards", []).unwrap();
        store.conn().execute("DELETE FROM diy_codes", []).unwrap();
        store
            .conn()
            .execute("DELETE FROM diy_versions", [])
            .unwrap();
        assert!(store.diy_card_list().unwrap().is_empty());
    });
    // 后台线程导入（测试直调 begin 绕 rfd；默认 Context 仅取时间）。
    let ctx = egui::Context::default();
    with_app_mut(&h, |a| a.begin_diy_zip_import(&ctx, zip_path.clone()));
    // 等完成（线程归还 Store）。
    let mut done = false;
    for _ in 0..200 {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(50));
        if !with_app(&h, |a| a.diy_import_in_flight()) {
            done = true;
            break;
        }
    }
    assert!(done, "导入未在限定时间内完成");
    with_app(&h, |a| {
        assert!(a.store.is_some(), "Store 已归还");
        let report = a.diy_editor.last_zip_report().expect("结果浮层应有报告");
        assert_eq!(report.imported, 1, "往返导入 1 张");
        assert_eq!(
            report.mapping.get(&code).map(String::as_str),
            Some(code.as_str()),
            "码未占用 → 原样保留"
        );
        assert!(report.reasons.is_empty());
        assert!(!report.partial);
        assert!(a.diy_editor.zip_report.active(), "结果浮层应打开");
        assert_eq!(a.diy_editor.st.cards_cache.len(), 1, "页缓存已刷新");
    });
    // 冲突改号：同包再导（往返已把该码占回）→ 自动改号，现库卡不动。
    with_app_mut(&h, |a| a.begin_diy_zip_import(&ctx, zip_path.clone()));
    let mut done2 = false;
    for _ in 0..200 {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(50));
        if !with_app(&h, |a| a.diy_import_in_flight()) {
            done2 = true;
            break;
        }
    }
    assert!(done2, "二次导入未完成");
    with_app(&h, |a| {
        let report = a.diy_editor.last_zip_report().expect("二次报告");
        assert_eq!(report.imported, 1);
        let new_code = report.mapping.get(&code).cloned().expect("映射");
        assert_ne!(new_code, code, "冲突 → 改号");
        assert_eq!(
            report.reasons.get(&code).map(String::as_str),
            Some("码已被占用（本库或包内重复）")
        );
        let owner = a
            .store
            .as_ref()
            .expect("store")
            .diy_card_get(&code)
            .unwrap()
            .expect("现库卡仍在");
        assert_eq!(owner.name, "新制卡", "现库卡不动（码保留）");
        let imported = a
            .store
            .as_ref()
            .expect("store")
            .diy_card_get(&new_code)
            .unwrap()
            .expect("改号卡入库");
        assert_eq!(imported.name, "新制卡", "字段随包");
        assert_eq!(a.diy_editor.st.cards_cache.len(), 2, "库内两张");
    });
    // 左栏压缩包块两钮在树（样机 11 布局）。
    h.get_by_label("导入 DIY 压缩包");
    h.get_by_label("导出 DIY 压缩包");
}

/// T80 / 产品 88 前半：DIY 页保存 → 库变更标记 → App.diy 索引缓存重建（卡牌库
/// DIY 模式命中保存的卡；混合模式 = 官方 + DIY；删除后再保存链同钩子）。直驱
/// 页面保存按钮（与 T78 revert 测试同链路），不模拟键盘。
#[test]
fn t80_diy_save_refreshes_cards_library_index() {
    let (mut h, _guard) = diy_store_harness("t80index");
    wait_render(&mut h);
    // 保存一张（默认名「新制卡」）→ do_save 成功置 library_changed。
    h.get_by_label("保存到 DIY 库").click();
    wait_saved(&mut h);
    let code = with_app(&h, |a| a.diy_editor.st.card.code.clone());
    assert_eq!(code.len(), 16, "16 位导入码");
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.diy.len(), 1, "App.diy 索引缓存已重建");
        assert_eq!(a.diy[0].code, code);
        // 保存链已落 416×585 成品缩略 → thumb_rel 绝对路径化（读链 = CardSource
        // 目录回落 join 对绝对路径整体替换，验收文档偏差记录）。
        assert!(
            std::path::Path::new(&a.diy[0].thumb_rel).is_absolute(),
            "thumb_rel 绝对路径：{}",
            a.diy[0].thumb_rel
        );
        assert!(
            std::path::Path::new(&a.diy[0].thumb_rel).is_file(),
            "缩略文件在：{}",
            a.diy[0].thumb_rel
        );
    });
    // 卡牌库三态命中（产品 88）：DIY 模式 = 1、混合 = 官方 1745 + 1（hit_count 走
    // 缓存需要 &mut——with_app_mut 直驱）。
    with_app_mut(&h, |a| {
        a.cards.set_mode(kz_app::pages::cards::CardMode::Diy);
        assert_eq!(a.cards.hit_count(&a.data, &a.diy), 1, "DIY 模式命中 1 张");
        a.cards.set_mode(kz_app::pages::cards::CardMode::Mixed);
        assert_eq!(
            a.cards.hit_count(&a.data, &a.diy),
            1746,
            "混合 = 官方 1745 + DIY 1"
        );
        a.cards.set_mode(kz_app::pages::cards::CardMode::Official);
        assert_eq!(a.cards.hit_count(&a.data, &a.diy), 1745, "官方不含 DIY");
    });
    // 删除 → 标记 → 索引清空（行尾「删」→ confirm，T78 lib 测试同口径）。
    scroll_right_col(&mut h, 900.0);
    h.get_by_label("删 新制卡").click();
    h.run();
    h.get_by_label("确认").click();
    wait_settled(&mut h);
    let mut gone = false;
    for _ in 0..100 {
        h.run();
        if with_app(&h, |a| {
            a.diy.is_empty() && a.diy_editor.st.cards_cache.is_empty()
        }) {
            gone = true;
            break;
        }
    }
    assert!(gone, "删除后 App.diy 索引应清空（刷新钩子同链）");
}
