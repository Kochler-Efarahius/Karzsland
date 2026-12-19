//! 设置页测试（T82 / 产品 §3.10；快照 + 直驱交互 + 临时库落库验证，坑 #21 纪律：
//! 不走模拟键盘输入，点击走 kittest 无障碍节点）。
//!
//! 快照基线口径 = tests/snapshots/harness.rs 同款（1440×794、真数据、卡图空路径
//! 灰底、UPDATE_SNAPSHOTS=1 重建黄金文件——决策 #105④）；黄金图落
//! `tests/snapshots/settings_*.png`。1280 宽快照 = 任务卡验收「1280 / 1920 宽下
//! 同列都对齐」的窄侧证据。无库路径（store = None）信息行显示「—」= 确定性。
//! 带库路径一律 CARGO_TARGET_TMPDIR（harness.rs TempDbGuard 同惯例，不碰活库）。

use std::collections::BTreeMap;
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

fn settings_harness(size: (f32, f32), store: Option<kz_store::Store>) -> Harness<'static, HeldApp> {
    settings_harness_dt(size, store, 1.0 / 4.0)
}

/// 同上，可调步长。kittest 缺省步长 250ms（一分钟 4 帧）——M-18 三帧证据必须
/// 60fps 步进（1/60 ≈ 16.7ms < 120ms 动效档），否则整段淡入被一步跨过。
fn settings_harness_dt(
    size: (f32, f32),
    store: Option<kz_store::Store>,
    step_dt: f32,
) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .with_max_steps(64)
        .with_step_dt(step_dt)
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
    goto_settings(&h);
    h
}

/// 切设置页（state 直驱——坑 #21；`at = 1.0` 与快照 goto 同口径）。
fn goto_settings(h: &Harness<'static, HeldApp>) {
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Settings, 1.0);
}

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

/// T89 用真实滚轮事件，从页顶找到按钮，展开后滚到末段，再回到按钮收起。
#[test]
fn settings_help_scroll_and_toggle() {
    for (width, height) in [(800.0, 480.0), (1280.0, 720.0)] {
        let mut h = settings_harness((width, height), None);
        h.run();
        let scroll_to = |h: &mut Harness<'static, HeldApp>, text: &str, delta: f32| {
            for _ in 0..24 {
                if let Some(node) = h.query_by_label_contains(text) {
                    let r = node.rect();
                    if r.top() >= 48.0 && r.bottom() <= height {
                        assert!(r.left() >= 0.0 && r.right() <= width, "{text} {r:?}");
                        return;
                    }
                }
                h.hover_at(egui::pos2(width / 2.0, height / 2.0));
                h.input_mut().events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, delta),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                });
                h.run();
            }
            panic!("{width}×{height} 未滚到 {text}");
        };
        for (title, first, last) in [
            ("怎么调参数", "先想清楚，再动参数。", "关页面前会自动保存"),
            (
                "数据分析说明",
                "数据分析的数是怎么算的",
                "两条会自动改你输入的规则",
            ),
        ] {
            let expand = format!("{title} · 展开");
            let collapse = format!("{title} · 收起");
            scroll_to(&mut h, &expand, -140.0);
            h.get_by_label(&expand).click();
            h.run();
            scroll_to(&mut h, first, -140.0);
            scroll_to(&mut h, last, -140.0);
            scroll_to(&mut h, &collapse, 140.0);
            h.get_by_label(&collapse).click();
            h.run();
            assert!(h.query_by_label(first).is_none());
            assert!(h.query_by_label_contains(last).is_none());
        }
    }
}

/// 整页快照（1440 标准）：页头 + 六块两列栅格 + 页脚关于。
#[test]
fn settings_page_snapshot() {
    let mut h = settings_harness((1440.0, 794.0), None);
    h.run(); // settle：M-01 淡入播完（goto at=1.0 即满透明度，run 保首帧稳定）
    h.snapshot_options("settings_page", &opts());
}

/// 1280 宽快照：两列等宽收缩、同列对齐（任务卡验收窄侧证据）。
#[test]
fn settings_page_1280_snapshot() {
    let mut h = settings_harness((1280.0, 794.0), None);
    h.run();
    h.snapshot_options("settings_page_1280", &opts());
}

/// 1920 宽快照：两列等宽扩张、同列对齐（任务卡验收宽侧证据）。
#[test]
fn settings_page_1920_snapshot() {
    let mut h = settings_harness((1920.0, 794.0), None);
    h.run();
    h.snapshot_options("settings_page_1920", &opts());
}

/// 改动即时写库即时生效（产品 90）：点「顶栏默认收起」→ settings 表落 true；
/// 点「减少动效」→ REDUCE_MOTION 落 true 且 App 旗标当帧翻转（anim 闸下一帧生效）。
#[test]
fn settings_toggle_writes_store_instantly() {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-settings-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("建临时目录");
    let db = temp.join("user.db");
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    let mut h = settings_harness((1440.0, 794.0), Some(store));
    h.run();
    // 缺行读 = 默认 false。
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_COLLAPSED)
            .unwrap()),
        None
    );
    // 点「顶栏默认收起」行 → 落库 true（同帧 settings_after_show 已写）。
    h.get_by_label_contains("顶栏默认收起").click();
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
    // 点「减少动效」行 → 落库 true + App 缓存旗标翻转（产品 106 即时生效）。
    h.get_by_label_contains("减少动效").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::REDUCE_MOTION)
            .unwrap()),
        Some("true".to_owned())
    );
    assert!(with_app(&h, |a| a.reduce_motion), "减少动效旗标应即时翻转");
    // 点「精确数值输入」行（缺省 true）→ 落库 false + App 缓存翻转（T82c：下一帧
    // num_field 簇按新值显隐，NumField 侧显示探针见 widgets/num_field.rs 单测）。
    h.get_by_label_contains("精确数值输入").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::PRECISE_INPUT)
            .unwrap()),
        Some("false".to_owned())
    );
    assert!(!with_app(&h, |a| a.precise_input), "精确输入旗标应即时翻转");
    // 收尾清理（句柄还在 harness 里，SQLite 单连接——尽力删，失败留给 cargo clean）。
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// 写入非法值被拒（kz-store 统一校验面）：顶栏统计含未知项 → setting_set 报错，
/// 旧行保持。容错读侧（kz-core `*_or`）回落默认——kz-core 单测已覆盖，这里锁读写闭环。
#[test]
fn settings_rejects_bad_shapes() {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-settings-bad-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("建临时目录");
    let mut store = kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库");
    // 旧形状单 bool（升级前存量行）：写侧必拒。
    assert!(store
        .setting_set(kz_core::settings::keys::TOPBAR_STATS, "true")
        .is_err());
    // 未知成员必拒。
    assert!(store
        .setting_set(
            kz_core::settings::keys::TOPBAR_STATS,
            r#"["cards","bogus"]"#
        )
        .is_err());
    // 合法三档导出默认可写。
    store
        .setting_set(kz_core::settings::keys::EXPORT_DEFAULT, "\"image\"")
        .expect("image 档合法");
    assert_eq!(
        store
            .setting_get(kz_core::settings::keys::EXPORT_DEFAULT)
            .unwrap(),
        Some("\"image\"".to_owned())
    );
    let _ = std::fs::remove_dir_all(&temp);
}

// ═══════════════════════════ T92 · 快捷键设置 ═══════════════════════════

/// 带库 + 快捷键测试共用的临时库路径（坑 #21 纪律：不碰活库）。
fn temp_db(tag: &str) -> PathBuf {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-app-test-{tag}-{}-{}",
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

/// 读库里的 SHORTCUTS（None = 未落库）。
fn stored_shortcuts(h: &Harness<'static, HeldApp>) -> Option<String> {
    with_app(h, |a| {
        a.store
            .as_ref()
            .expect("本测试必须带库")
            .setting_get(kz_core::settings::keys::SHORTCUTS)
            .expect("读表失败")
    })
}

/// 解析 SHORTCUTS JSON（断言辅助）。
fn parse_shortcuts(raw: &str) -> BTreeMap<String, Vec<String>> {
    serde_json::from_str(raw).expect("SHORTCUTS 必须是合法 JSON 表")
}

/// 快捷键块快照（1440 标准）：三栏表格 + 恢复默认钮（G10 同列对齐证据）。
#[test]
fn settings_shortcuts_snapshot() {
    let mut h = settings_harness((1440.0, 794.0), None);
    h.run();
    h.snapshot_options("settings_shortcuts", &opts());
}

/// 录制 → 改键 → 旧键不触发、新键触发；落库；重启（重开库）还在；恢复默认整表回默认。
#[test]
fn hotkey_record_apply_dispatch_persist_and_restore() {
    let temp = temp_db("hk-record");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    // 缺行 = 未落库，默认表来自 kz-core。
    assert!(stored_shortcuts(&h).is_none(), "初始不应有 SHORTCUTS 行");
    // 点「新建卡组」行的「修改」→ 录制态出现。
    h.get_by_label_contains("修改新建卡组快捷键").click();
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_some(),
        "点修改后应进录制态"
    );
    // 按 P → 接受：整键覆盖落库，行显示 P。
    h.key_press(egui::Key::P);
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_none(),
        "接受后应退出录制态"
    );
    let raw = stored_shortcuts(&h).expect("接受后应落库");
    assert_eq!(parse_shortcuts(&raw)["new_deck"], vec!["P"]);
    // 分发表即时更新（产品 103 前半）：旧键 N 不再触发，新键 P 触发。
    assert!(
        !with_app(&h, |a| a
            .hotkeys
            .iter()
            .any(|hk| hk.action == kz_app::widgets::hotkeys::Action::NewDeck
                && hk.key == egui::Key::N)),
        "改键后旧键 N 应从分发表移除"
    );
    h.key_press(egui::Key::N);
    h.run();
    assert!(
        !with_app(&h, |a| a.deck_new.active()),
        "旧键 N 不应再触发新建卡组"
    );
    h.key_press(egui::Key::P);
    h.run();
    assert!(
        with_app(&h, |a| a.deck_new.active()),
        "新键 P 应触发新建卡组浮层"
    );
    // 重启还在（读侧半边）：重开同一库文件，行仍在。
    let expect = stored_shortcuts(&h).expect("落库值");
    drop(h);
    let reopened = kz_store::Store::open(&temp.join("user.db")).expect("重开临时库");
    assert_eq!(
        reopened
            .setting_get(kz_core::settings::keys::SHORTCUTS)
            .unwrap(),
        Some(expect.clone())
    );
    assert_eq!(parse_shortcuts(&expect)["new_deck"], vec!["P"]);
    // 恢复默认：整键覆盖回 kz-core 默认表 + 分发表回默认（N 回来了）。
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("重开临时库 2")),
    );
    h.run();
    h.get_by_label_contains("恢复默认").click();
    h.run();
    let raw = stored_shortcuts(&h).expect("恢复默认应落库");
    assert_eq!(
        parse_shortcuts(&raw),
        kz_core::default_shortcuts(),
        "恢复默认后应等于 kz-core 默认表"
    );
    assert!(
        with_app(&h, |a| a
            .hotkeys
            .iter()
            .any(|hk| hk.action == kz_app::widgets::hotkeys::Action::NewDeck
                && hk.key == egui::Key::N)),
        "恢复默认后 N 应回分发表"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// 校验（#45 / 任务卡步骤 4）：保留键与已占用都拒绝不落值、保持修改前不变、
/// 提示后继续录制；通过键位（K）正常接受。
#[test]
fn hotkey_record_rejects_reserved_and_conflict_then_accepts() {
    let temp = temp_db("hk-reject");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    // 录制「搜索」，按 Tab（保留键）→ 拒绝提示 + 继续录制 + 不落库。
    h.get_by_label_contains("修改搜索快捷键").click();
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_some(),
        "录制应已进入"
    );
    h.key_press(egui::Key::Tab);
    h.run();
    assert!(
        h.query_by_label_contains("是保留键，换一个试试").is_some(),
        "保留键应出提示"
    );
    assert!(stored_shortcuts(&h).is_none(), "保留键拒绝不应落库");
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_some(),
        "拒绝后应继续录制"
    );
    // 按 Esc（已被关闭浮层占用）→ 冲突提示点名占用操作，仍不落库。
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        h.query_by_label_contains("已用于：关闭浮层").is_some(),
        "占用冲突应提示「已用于：某操作」"
    );
    assert!(stored_shortcuts(&h).is_none(), "冲突拒绝不应落库");
    // 按 K（无人占用）→ 接受落库。
    h.key_press(egui::Key::K);
    h.run();
    let raw = stored_shortcuts(&h).expect("K 应接受落库");
    assert_eq!(parse_shortcuts(&raw)["focus_search"], vec!["K"]);
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_none(),
        "接受后应退出录制态"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// 取消与回滚（决策 #43/#45）：再点「修改」= 取消；切页 = 放弃，行回修改前，库不动。
#[test]
fn hotkey_record_cancel_by_click_and_page_switch() {
    let temp = temp_db("hk-cancel");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    // 再点一次（录制提示钮 = 原修改钮位置）= 取消。
    h.get_by_label_contains("修改搜索快捷键").click();
    h.run();
    h.get_by_label_contains("请按下新的快捷键…").click();
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_none(),
        "再点修改位应取消录制"
    );
    assert!(stored_shortcuts(&h).is_none(), "取消不应落库");
    // 切页 = 放弃（app 检测 route 离开设置页清录制态；返回后 reload 亦清）。
    h.get_by_label_contains("修改搜索快捷键").click();
    h.run();
    assert!(h.query_by_label_contains("请按下新的快捷键…").is_some());
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Cards, 2.0);
    h.run();
    assert!(
        !with_app(&h, |a| a.settings_page.recording_active()),
        "切离设置页应放弃录制"
    );
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Settings, 3.0);
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_none(),
        "切回设置页不应残留录制态"
    );
    assert!(stored_shortcuts(&h).is_none(), "切页放弃不应落库");
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// 鼠标不算（决策 #43）：录制中点鼠标（点行名 / 点别的行的「修改」以外的区域）
/// 不产生任何设置；点其他行「修改」只换录制对象。
#[test]
fn hotkey_record_mouse_does_not_set() {
    let temp = temp_db("hk-mouse");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    h.get_by_label_contains("修改搜索快捷键").click();
    h.run();
    // 鼠标点击「删除卡组」行名（Sense::hover 的静态行，点击无语义）→ 仍在录制、无落库。
    // 精确匹配（「删除卡组前二次确认」勾选行的 label 同前缀，contains 会撞多节点）。
    h.get_by_label("删除卡组").click();
    h.run();
    assert!(
        h.query_by_label_contains("请按下新的快捷键…").is_some(),
        "鼠标点击不应结束录制"
    );
    assert!(stored_shortcuts(&h).is_none(), "鼠标点击不应产生设置");
    // 点「设置」行的「修改」→ 录制对象换行（仍不算设置）。
    h.get_by_label_contains("修改设置快捷键").click();
    h.run();
    assert!(stored_shortcuts(&h).is_none(), "换录制对象不应落库");
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// Ctrl+Shift+B 类双修饰（任务卡 T92 步骤 7）：录制、存储格式与显示格式统一
/// （修饰序 Ctrl→Shift→Alt，+ 连接）。
#[test]
fn hotkey_record_ctrl_shift_b_display_format() {
    let temp = temp_db("hk-shift");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    h.get_by_label_contains("修改送入白板快捷键").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::B);
    h.run();
    // 存储格式统一。
    let raw = stored_shortcuts(&h).expect("Ctrl+Shift+B 应接受落库");
    assert_eq!(parse_shortcuts(&raw)["send_to_board"], vec!["Ctrl+Shift+B"]);
    // 显示格式统一（行内键位列）。
    assert!(
        h.query_by_label_contains("Ctrl+Shift+B").is_some(),
        "行应显示 Ctrl+Shift+B"
    );
    // 分发表即时更新：双修饰条目在场，旧单键 B 移除。
    with_app(&h, |a| {
        let hits: Vec<_> = a
            .hotkeys
            .iter()
            .filter(|hk| hk.action == kz_app::widgets::hotkeys::Action::SendToBoard)
            .collect();
        assert_eq!(hits.len(), 1, "send_to_board 应收敛为单键位");
        assert!(hits[0].ctrl && hits[0].shift && !hits[0].alt && hits[0].key == egui::Key::B);
    });
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

/// M-18 录制态高亮：三帧证据（120ms 线性淡入，透明度过渡可打断）。
/// 点「修改」后逐帧 `step()` 渲染，取「搜索」行带区均值亮度：
/// 基线（未录制）→ 三帧严格递减（高亮渐显）→ 稳定后 ≤ 基线−5 级（6% 黑可见）。
/// 三帧 PNG 另存 `local/userdata/dev/t92-m18-frames/`（截图取证只存本地不入库，
/// 决策 #51；写盘失败不影响断言）。减少动效开时位移直接到位、透明度照常过渡
/// （#106）——本动效是纯透明度，两态同曲线，无需分闸测。
#[test]
fn hotkey_record_m18_highlight_three_frames() {
    let mut h = settings_harness_dt((1440.0, 794.0), None, 1.0 / 60.0);
    h.run();
    let mean_of = |h: &mut Harness<'static, HeldApp>, rect: egui::Rect| -> f32 {
        let img = h.render().expect("渲染当前帧");
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let x0 = (rect.left().max(0.0) as u32).min(img.width() - 1);
        let x1 = ((rect.right().min(iw - 1.0)).ceil() as u32).max(x0 + 1);
        let y0 = (rect.top().max(0.0) as u32).min(img.height() - 1);
        let y1 = ((rect.bottom().min(ih - 1.0)).ceil() as u32).max(y0 + 1);
        let mut total = 0u64;
        let mut n = 0u64;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.get_pixel(x, y);
                total += (p.0[0] as u64 + p.0[1] as u64 + p.0[2] as u64) / 3;
                n += 1;
            }
        }
        total as f32 / n.max(1) as f32
    };
    // 「搜索」行带区（键位节点矩形 = 整行；锚用 Ctrl+S 键位 Label——「搜索」与
    // 顶栏搜索框的 accessible_name 撞名）。只取行右端无内容切片：录制中该行
    // 「修改」钮 ↔ 提示文字互换会大幅改变均值，混进高亮信号；右端两态皆空白，
    // 均值变化 = 纯高亮（M-18 6% 黑淡入）。
    let band = |h: &Harness<'static, HeldApp>| -> egui::Rect {
        let r = h.get_by_label("Ctrl+S").rect();
        egui::Rect::from_min_max(
            egui::pos2(r.right() - 130.0, r.top() + 4.0),
            egui::pos2(r.right() - 10.0, r.bottom() - 4.0),
        )
    };
    let base_band = band(&h);
    let base = mean_of(&mut h, base_band);
    // 三帧落盘目录（本地取证，不入库——决策 #51；写盘失败不影响断言）。
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local/userdata/dev/t92-m18-frames");
    let _ = std::fs::create_dir_all(&dir);
    // 点「修改」→ 录制态；逐帧 step 采三帧（M-18 淡入 120ms @60fps ≈ 7 帧），
    // 渲染帧即取均值即存档（同一帧，断言与取证同参）。
    h.get_by_label_contains("修改搜索快捷键").click();
    let row_band = band(&h);
    // 先走一帧让点击落地（egui 同帧按下+抬起，click 次帧才进响应），再采三帧。
    h.step();
    let mut frames = Vec::new();
    for i in 0..3 {
        h.step();
        let img = h.render().expect("渲染当前帧");
        frames.push(mean_of(&mut h, row_band));
        let _ = img.save(dir.join(format!("m18_frame{}.png", i + 1)));
    }
    assert!(
        frames[0] > frames[1] && frames[1] > frames[2],
        "高亮应逐帧渐显（亮度严格递减）：{frames:?}（基线 {base}）"
    );
    h.run();
    let settled = mean_of(&mut h, row_band);
    assert!(
        base - settled >= 5.0,
        "稳定高亮应比基线暗 ≥5 级（6% 黑）：base={base} settled={settled} frames={frames:?}"
    );
    if let Ok(img) = h.render() {
        let _ = img.save(dir.join("m18_settled.png"));
    }
}

// ═══════════════════════════ 顶栏统计 · 全隐藏端到端 ═══════════════════════════

/// 顶栏四统计全部取消（需求方 2026-12-18 拍板「允许全隐藏」；读侧 kz-core fix-B3
/// 任务 5：空数组原样返回）端到端：逐个取消 → 落库 `[]`、顶栏当帧不再渲染统计、
/// App 缓存全 false；切到别的页再回来，四个勾选框仍是未勾（读侧不再回落默认）。
#[test]
fn topbar_stats_all_hidden_end_to_end() {
    let temp = temp_db("topbar-all-hidden");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    // 初始默认两项（cards/diy）。
    assert_eq!(
        with_app(&h, |a| a.topbar_stats_shown),
        [true, true, false, false]
    );
    assert!(
        h.query_by_label_contains("顶栏统计 总卡牌数").is_some(),
        "初始顶栏应渲染统计区"
    );
    // 逐个取消已勾的两项 → 第二次写入 `[]`。
    h.get_by_label("总卡牌数：已勾选").click();
    h.run();
    h.get_by_label("DIY 卡牌数：已勾选").click();
    h.run();
    assert_eq!(with_app(&h, |a| a.topbar_stats_shown), [false; 4]);
    assert_eq!(
        with_app(&h, |a| a
            .store
            .as_ref()
            .unwrap()
            .setting_get(kz_core::settings::keys::TOPBAR_STATS)
            .unwrap()),
        Some("[]".to_owned()),
        "全取消应落库空数组（写侧放行）"
    );
    assert!(
        h.query_by_label_contains("顶栏统计 总卡牌数").is_none()
            && h.query_by_label_contains("顶栏统计 DIY 卡牌数").is_none(),
        "顶栏不应再渲染任何统计"
    );
    // 切到别的页再回来：读侧原样读回 `[]`，四个框仍是未勾、顶栏仍无统计。
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Cards, 2.0);
    h.run();
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Settings, 3.0);
    h.run();
    assert_eq!(
        with_app(&h, |a| a.topbar_stats_shown),
        [false; 4],
        "切页回来 App 顶栏缓存应保持全隐藏"
    );
    for label in ["总卡牌数", "DIY 卡牌数", "卡组数", "白板数"] {
        assert!(
            h.query_by_label(&format!("{label}：未勾选")).is_some(),
            "切页回来 {label} 应保持未勾"
        );
    }
    assert!(
        h.query_by_label_contains("顶栏统计 总卡牌数").is_none(),
        "切页回来顶栏仍不应渲染统计"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}

// ═══════════════════════════ DIY 上限 · 数字输入三分支 ═══════════════════════════

/// num_row 交互（A8 F3）：整值写入走 accesskit SetValue（egui 0.38 TextEdit 的
/// `changed` 在该路径置位；board_page 重命名用例同款）。域内直接落库、超域钳制
/// 到 40、解析失败保持旧值且不写库。
#[test]
fn diy_cap_input_clamps_and_parse_failure_keeps_value() {
    let temp = temp_db("diy-cap-num");
    let mut h = settings_harness(
        (1440.0, 794.0),
        Some(kz_store::Store::open(&temp.join("user.db")).expect("打开临时用户库")),
    );
    h.run();
    let stored = |h: &Harness<'static, HeldApp>, key: &str| -> Option<String> {
        with_app(h, |a| {
            a.store
                .as_ref()
                .expect("本测试必须带库")
                .setting_get(key)
                .expect("读设置失败")
        })
    };
    // 前置：缺行未落库，页缓存 = 默认（主 28 / 盟 12）。
    assert_eq!(
        stored(&h, kz_core::settings::keys::DIY_MAIN_CAP),
        None,
        "初始不应有 DIY_MAIN_CAP 行"
    );
    // 键入 50 → 落库为域上界 40（钳制分支）。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "数值 主国上限 输入")
        .set_text_value_accesskit("50");
    h.run_steps(2);
    assert_eq!(
        stored(&h, kz_core::settings::keys::DIY_MAIN_CAP),
        Some("40".to_owned()),
        "50 应钳制为上限 40 落库"
    );
    // 域内值照常落库（对照组，后续用它验证解析失败「值不变」）。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "数值 盟国上限 输入")
        .set_text_value_accesskit("33");
    h.run_steps(2);
    assert_eq!(
        stored(&h, kz_core::settings::keys::DIY_ALLY_CAP),
        Some("33".to_owned()),
        "域内值 33 应原样落库"
    );
    // 键入 abc → 解析失败：值不变、不写库（落库行仍是 33，未被任何改写覆盖）。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "数值 盟国上限 输入")
        .set_text_value_accesskit("abc");
    h.run_steps(2);
    assert_eq!(
        stored(&h, kz_core::settings::keys::DIY_ALLY_CAP),
        Some("33".to_owned()),
        "解析失败应保持旧值且不写库"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&temp);
}
