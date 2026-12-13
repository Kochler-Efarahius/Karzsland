//! T95 · kittest 快照测试（决策 #50 通道 A）。
//!
//! 基线口径：
//! - 数据 = 官方数据快照（data/，决策 #5 冻结）：更新 data/ 后基线随之更新；
//! - 字体 = dev_fonts 本机思源黑体（KARZS_FONT_DIR 可覆盖）：T08 子集落地后基线一并更新；
//! - 黄金文件入库 = 测试资产（决策 #55②）；diff/new 临时产物 gitignore；
//! - 改布局 → `UPDATE_SNAPSHOTS=true cargo nextest run -p kz-app` 重新生成后逐张过目。
//!
//! 渲染：kittest wgpu renderer（仅测试构建）。harness 构造 = build_ui_state +
//! with_context_setup（删 glow #66 后无 eframe）：State = 外部句柄
//! [`HeldApp`]，App 在 harness 自建 ctx 上构造（from_builder 保证 setup 先于
//! 首帧）——CardMedia / style::install 与 harness 共用同一 Context。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, SnapshotOptions};
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::cards::{CardMode, CardView};
use kz_app::state::AppState;
use kz_core::{Nation, OfficialData, Rarity};

/// 测试侧 App 句柄：with_context_setup 构造、build_ui_state 闭包每帧取用。
type HeldApp = Arc<Mutex<Option<App>>>;

/// 快照落点锚死 crate 内（cwd 相对路径会被 workspace 根劫走）。
fn opts() -> SnapshotOptions {
    SnapshotOptions::new()
        .output_path(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"))
}

/// 无 eframe harness 构造：App 在 harness 自建 ctx 上构造（[App::ui] 与实机同源）。
fn harness(
    size: egui::Vec2,
    data: OfficialData,
    state: AppState,
    img_dir: Option<PathBuf>,
) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    Harness::builder()
        .with_size(size)
        .with_context_setup(move |ctx| {
            // store = None：快照无用户库（渲染路径不依赖卡组数据，T26）。
            *setup_holder.lock().unwrap() =
                Some(build_app_ctx(ctx, data, false, img_dir, state, None));
        })
        .build_ui_state(
            |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        )
}

/// 1440×794 标准窗（T96 并排核验口径）+ 真数据 + 免预热 + 卡图指向空路径（瓦片全
/// 灰底：headless 下卡图异步加载时序不定会让基线抖动，灰底 = 确定性布局骨架）。
/// 高度 794 = 实机初始视口（#55④ 工作区钳制：993 物理 ÷ 1.25 ≈ 794.4，快照取 794；
/// 2026-12-13 修复后口径，旧 824 = bug 期「屏高 −40」值作废）。
/// T22 起手造 AppState（last_page = cards 锁落点；测试不碰真实 state.json——
/// bin 侧启动落点随用户上次退出页变化，快照必须确定性）。
fn harness_1440() -> Harness<'static, HeldApp> {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("cards".into()),
        ..AppState::default()
    };
    harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    )
}

/// 卡牌库 · 官方网格（默认态）。
#[test]
fn cards_grid_official() {
    let mut h = harness_1440();
    h.run();
    h.snapshot_options("cards_grid_official", &opts());
}

/// 卡牌库 · 官方列表（舒展形式）。
#[test]
fn cards_list_official() {
    let mut h = harness_1440();
    h.state_mut()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .cards
        .set_view(CardView::List);
    h.run();
    h.snapshot_options("cards_list_official", &opts());
}

/// 卡牌库 · 混合模式（DIY 数据源 M9 前为空：网格与官方一致，顶栏计数后缀变）。
#[test]
fn cards_grid_mixed() {
    let mut h = harness_1440();
    h.state_mut()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .cards
        .set_mode(CardMode::Mixed);
    h.run();
    h.snapshot_options("cards_grid_mixed", &opts());
}

/// 卡牌库 · DIY 模式空态（产品文档 14：空态 + 入口，M9 填充）。
#[test]
fn cards_grid_diy_empty() {
    let mut h = harness_1440();
    h.state_mut()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .cards
        .set_mode(CardMode::Diy);
    h.run();
    h.snapshot_options("cards_grid_diy_empty", &opts());
}

/// 首页第一屏（T22-②）：白底 hero 终态（KARZSLAND + 卡兹大陆）+ 白顶栏；入场动效
/// 默认终态（bin 启动才播 M-19——快照确定性不随时钟漂移）。基线随三屏内容演进更新。
#[test]
fn home_first_screen() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    h.snapshot_options("home_first_screen", &opts());
}

/// 首页墨迹显影态（#63/#64 取证）：注入三滴稳定中段墨滴（born = now−0.5s——晕开
/// 完成、未收缩、kittest 固定步进时钟下确定）拍「墨迹黑底 + 白字显影 + 字母笔画
/// 压白字 + 中英文字面上下平齐」。动态效果免连续帧（#48），以该确定性帧为准。
#[test]
fn home_ink_reveal() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    // with_context_setup 截获 egui Context（取注入用当前时刻）并在同一 ctx 上构造
    // App（from_builder 保证 setup 先于首帧——CardMedia 与 harness 共用 Context）。
    let ctx_holder: Arc<Mutex<Option<egui::Context>>> = Default::default();
    let app_holder: HeldApp = Default::default();
    let ch2 = ctx_holder.clone();
    let ah2 = app_holder.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_context_setup(move |ctx| {
            *ch2.lock().unwrap() = Some(ctx.clone());
            *ah2.lock().unwrap() = Some(build_app_ctx(
                ctx,
                data,
                false,
                Some(PathBuf::from(".kittest-no-media")),
                state,
                None,
            ));
        })
        .build_ui_state(
            |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            app_holder,
        );
    h.run();
    let now = ctx_holder
        .lock()
        .unwrap()
        .as_ref()
        .expect("context_setup 未执行")
        .time();
    // 屏 0 局部坐标：标题带 y ≈ 762×0.382 ≈ 291；四滴对准「卡兹大陆」四字字形
    // 中心（总宽 4×96+3×30 = 474，起点 720−237 = 483，字心 = 起点+48+i×126）。
    for x in [531.0, 657.0, 783.0, 909.0] {
        h.state_mut()
            .lock()
            .unwrap()
            .as_mut()
            .expect("app")
            .home
            .inject_ink_for_test(now - 0.5, egui::pos2(x, 291.0));
    }
    // 墨滴存活期恒 request_repaint（home.rs 保活），run() 等 settle 会超步上限——
    // 固定步进 1 帧（age = 0.5s + 1×step_dt，仍在稳定显影段）。
    h.run_steps(1);
    h.snapshot_options("home_ink_reveal", &opts());
}

/// 首页第二屏（T22-②）：黑底轮播骨架——shots_dir 指空路径全占位（坑 #35 灰底方案
/// 同款：kz-media worker 异步加载时序不定，占位 = 确定性布局骨架）；顶栏反相。
#[test]
fn home_second_screen() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    // 滚到第二屏（实际窗 794 = #55④ 工作区钳制 → 视口 794−顶栏 32 = 762）
    // + 图目录指空路径（恒占位）。
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 762.0;
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_second_screen", &opts());
}

/// 首页第三屏（T22-③，吸附点③）：今日一卡卡底占位（卡图走 media 空根路径 failed
/// 集——恒占位确定性；today_card 固定首卡防随机漂移）+ 文本行 + 底缘分类词。
/// scroll 直设按实际视口 762（794 窗 − 顶栏 32）的倍数——屏③ = 2×762。
#[test]
fn home_third_screen() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 1524.0; // 目标屏③（2×实际视口高 762）
        a.today_card = Some(today);
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_third_screen", &opts());
}

/// 首页页底（T22-③，吸附点④）：三列列头白底线 + 更多/功能/动态按键 + 数据条。
#[test]
fn home_footer() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 2286.0; // 目标屏④（3×实际视口高 762）
        a.today_card = Some(today);
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_footer", &opts());
}

/// T23 内存方案点验（需求方拍板）：离开首页 → 轮播纹理驱逐干净（icons 通道
/// home/homeg 前缀零残留）+ 一次制标记置位。纹理净占实测口径见 T23 验收文档。
#[test]
fn home_evict_carousel_on_leave() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        None, // 真图目录 = 轮播真加载
    );
    h.state_mut()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .home
        .scroll = 762.0; // 第二屏：轮播画到即请求加载
    h.run();
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.route.switch_to(kz_app::pages::Page::Cards, 1.0);
    }
    h.run();
    let app = h.state().lock().unwrap();
    let app = app.as_ref().expect("app");
    assert!(app.home_evicted, "离页驱逐标记未置位");
    assert_eq!(
        app.media.icon_keys_with_prefix("home"),
        0,
        "轮播纹理驱逐后有残留"
    );
    // 卡牌库通道不受影响：grid 池照常（瓦片非零即未误伤——media 完好可用）。
}

/// product-spec 9 点验（T22-④）：第三屏点今日一卡 = 「查看」跳卡牌库并选中该卡。
#[test]
fn home_today_card_view_jumps_to_cards() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut app = h.state_mut().lock().unwrap();
        let app = app.as_mut().expect("app");
        app.home.scroll = 1524.0;
        app.today_card = Some(today.clone());
        app.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    // 卡底中心 = 顶栏 32 + TODAY_TOP 84 + 卡高 364÷2 = 298（水平居中 720）。
    // kittest 0.38 无裸坐标点击（Node::click 走无障碍树，卡底是自绘无标注）→
    // 注入 PointerButton 按下/抬起两帧（T95 事件注入同通道）。
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: egui::pos2(720.0, 298.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
        h.run();
    }
    let app = h.state().lock().unwrap();
    let app = app.as_ref().expect("app");
    assert_eq!(app.route.current, kz_app::pages::Page::Cards);
    assert_eq!(app.cards.selected_id(), Some(today.as_str()));
}

/// T97 顶栏优先级隐藏：逐级缩窗三档（卡牌库展开态）——900 = 藏品牌+搜索（T6/T3）、
/// 720 = 再藏导航（T2）、560 = 只剩收起钮（T1 恒在）。快照即逐级缩窗验收证据。
#[test]
fn topbar_t97_narrow_900() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("cards".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(900.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    h.snapshot_options("topbar_t97_narrow_900", &opts());
}

#[test]
fn topbar_t97_narrow_720() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("cards".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(720.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    h.snapshot_options("topbar_t97_narrow_720", &opts());
}

#[test]
fn topbar_t97_narrow_560() {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("cards".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(560.0, 794.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    h.snapshot_options("topbar_t97_narrow_560", &opts());
}

/// 侧栏无障碍基线：左筛选栏组题经 accesskit 可达（T95 步骤 3 的断言面）。
/// 组题在树中的形态 = role Label + value 文本（egui label 不带 label 字段，
/// 探树实测 2026-12-10），故按 value 断言。
#[test]
fn sidebar_groups_reachable_by_label() {
    let mut h = harness_1440();
    h.run();
    let values: Vec<String> = h
        .get_all_by_label_contains("")
        .filter_map(|n| n.value())
        .collect();
    for group in [
        "兵种",
        "费用",
        "国家",
        "稀有度",
        "套装",
        "现役状态",
        "卡池",
        "关系",
    ] {
        assert!(
            values.iter().any(|v| v.contains(group)),
            "侧栏组题「{group}」在 accesskit 树中不可达——检查组题渲染是否退化为纯 painter 文本"
        );
    }
}

/// T26 机制证据：startup_recovery 在首帧转 toast（视觉呈现见 dev-shot 时序说明——
/// debug 构建攒帧 > toast 3.4s 存活期，自动快照拍不到，验收文档另记）。
#[test]
fn startup_recovery_shows_toast() {
    let data = load_official().expect("官方数据加载失败");
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let assert_holder = holder.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_context_setup(move |ctx| {
            let mut app = build_app_ctx(
                ctx,
                data,
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                None,
            );
            app.startup_recovery = Some("用户库损坏，已自动从安全副本恢复".into());
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    h.step();
    let app = assert_holder.lock().unwrap();
    let app = app.as_ref().expect("App 未构造");
    assert_eq!(
        app.toast.last_text(),
        Some("用户库损坏，已自动从安全副本恢复"),
        "首帧必须把自愈提示转成 toast"
    );
}

/// T27 卡组库快照：空态（只新建虚线卡）+ 7 套网格（1280 / 1920 两宽——
/// 任务卡验收「窄卡信息条不溢出」的截图证据即快照基线）。
/// 样例覆盖信息条三态：普通黑条（多数）/ 金条高亮（i==1）/ 苏联国旗彩蛋（i==3，
/// 高亮 + 卡表含 great_patriotic_war 1 张 = 决策 #69 触发口径）。
fn deck_sample() -> Vec<kz_core::Deck> {
    (0..7)
        .map(|i| {
            let mut d = kz_core::Deck {
                id: format!("d{i}"),
                name: format!("测试卡组 {}", i + 1),
                mode: kz_core::MODE_OFFICIAL.into(),
                main_nation: kz_core::Nation::SovietUnion,
                ally_nation: if i % 2 == 0 {
                    kz_core::Nation::UnitedStates
                } else {
                    kz_core::Nation::UnitedKingdom
                },
                hq_name: None,
                cards: Default::default(),
                cover_card_id: None,
                highlighted: i == 1 || i == 3,
                main_cap: None,
                ally_cap: None,
                ally_gold_allowed: None,
                created_at: "2026-12-12T00:00:00Z".into(),
                updated_at: "2026-12-12T00:00:00Z".into(),
            };
            for _ in 0..(9 + i * 3) {
                d.add_card("7Z", 1);
            }
            if i == 3 {
                d.add_card("great_patriotic_war", 1);
            }
            d
        })
        .collect()
}

fn decks_harness(
    size: egui::Vec2,
    decks: Vec<kz_core::Deck>,
    tag: &str,
) -> Harness<'static, HeldApp> {
    let data = load_official().expect("官方数据加载失败");
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let h = Harness::builder()
        .with_size(size)
        .with_context_setup(move |ctx| {
            let mut app = build_app_ctx(
                ctx,
                data,
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                None,
            );
            app.decks = decks;
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    let _ = tag;
    h
}

/// 切卡组库页（state_mut 直驱——坑 #21 纪律：不走模拟输入；先例 = 320 行离页驱逐测试）。
fn goto_decks(h: &mut Harness<'static, HeldApp>) {
    {
        let mut g = h.state_mut().lock().unwrap();
        g.as_mut()
            .expect("with_context_setup 未构造 App")
            .route
            .switch_to(kz_app::pages::Page::Decks, 1.0);
    }
}

#[test]
fn decks_empty_grid() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), Vec::new(), "empty");
    goto_decks(&mut h);
    h.run(); // settle：国家图标后台解码完成（run_steps(4) 不够，图标恒空）
    h.snapshot("decks_empty_grid");
}

#[test]
fn decks_grid_1280() {
    let mut h = decks_harness(egui::vec2(1280.0, 794.0), deck_sample(), "1280");
    goto_decks(&mut h);
    h.run();
    h.snapshot("decks_grid_1280");
}

/// T28 新建卡组浮层（product-spec 32 初始态：5×2 国家格 + 盟国格锁定灰淡）。
#[test]
fn deck_new_overlay() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), deck_sample(), "deck-new");
    goto_decks(&mut h);
    {
        let mut g = h.state_mut().lock().unwrap();
        g.as_mut().unwrap().decks_page.requested_new = true;
    }
    h.run();
    h.snapshot("deck_new_overlay");
}

#[test]
fn decks_grid_1920() {
    let mut h = decks_harness(egui::vec2(1920.0, 1000.0), deck_sample(), "1920");
    goto_decks(&mut h);
    h.run();
    h.snapshot("decks_grid_1920");
}

// ===== 交互测试（T29 起）：真用户库 + 真点击 / 按键 =====

/// 带临时用户库的 harness：星标 / 删除 / 加入卡组要验证落库，快照用的 store=None 走不到
/// 写路径。步长 1/60、步数上限放大——M-11 淡入 300ms、toast 3.4s，kittest 默认
/// 「每步 0.25s × 最多 4 步」既拍不到中间帧也 settle 不了。落点直接是卡组库页。
/// 临时库按（进程号, 标签）定名、开库前先清上次残留；断言失败会留下目录，下次同标签
/// 测试启动时清掉。
fn store_harness(tag: &str, decks: &[kz_core::Deck]) -> Harness<'static, HeldApp> {
    let db = std::env::temp_dir().join(format!("kz-app-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&db);
    let mut store = kz_store::Store::open(&db).expect("打开临时用户库");
    for d in decks {
        store.deck_insert(d).expect("写入样例卡组");
    }
    let data = load_official().expect("官方数据加载失败");
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2000)
        .with_context_setup(move |ctx| {
            let app = build_app_ctx(
                ctx,
                data,
                false,
                Some(PathBuf::from(".kittest-no-media")),
                AppState::default(),
                Some(store),
            );
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            |ui, app: &mut HeldApp| {
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    goto_decks(&mut h);
    h
}

/// 测试内直驱 App（读）。
fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

/// 测试内直驱 App（写）。句柄是 `Arc<Mutex<_>>`，`state().lock()` 就能改，不必 `&mut h`。
fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
}

/// 当前卡组缓存的 id 序（断言重排结果）。
fn deck_ids(h: &Harness<'static, HeldApp>) -> Vec<String> {
    with_app(h, |a| a.decks.iter().map(|d| d.id.clone()).collect())
}

/// 按 Delete（卡组库页：删选中的卡组）并跑到画面稳定。
fn press_delete(h: &mut Harness<'static, HeldApp>) {
    h.key_press(egui::Key::Delete);
    h.run();
}

/// 卡组卡信息条内一点的像素。星标 rect 反推：条顶下 12、距卡右缘 3——高亮★
/// （右对齐留 6px）与左起文字都盖不到。
fn bar_pixel(h: &mut Harness<'static, HeldApp>, star: egui::Rect) -> [u8; 4] {
    let img = h.render().expect("渲染当前帧");
    img.get_pixel((star.max.x - 1.0) as u32, (star.max.y - 10.0) as u32)
        .0
}

/// T29 验收 1 + 4：点星标 → 库里 highlighted 翻转 + 卡片移到前排 + M-11 整片淡入；
/// 彩蛋卡取消高亮 → 回普通黑条（像素探针，不另存黄金图）。
#[test]
fn decks_star_toggle_reorders_and_fades() {
    let mut h = store_harness("star", &deck_sample());
    // 启动即高亮在前：d3（彩蛋）/ d1（金条）同刻，保持库里新→旧的相对序。
    assert_eq!(deck_ids(&h), ["d3", "d1", "d6", "d5", "d4", "d2", "d0"]);
    h.run();
    // 普通卡 d6（测试卡组 7）点星标 → 置高亮；刚写入 = 高亮组里最新 → 最前。
    h.get_by_label("高亮 测试卡组 7").click();
    h.run();
    assert_eq!(deck_ids(&h), ["d6", "d3", "d1", "d5", "d4", "d2", "d0"]);
    assert!(with_app(&h, |a| a
        .store
        .as_ref()
        .unwrap()
        .deck_get("d6")
        .unwrap()
        .unwrap()
        .highlighted));
    // M-11：切换后 300ms 内网格整片淡入。起点拨到「下一帧时过去 216ms」拍中间帧
    // （不透明度 0.72）——动态效果免连续帧（#48），以该确定性帧为准。
    let clicked_at = with_app(&h, |a| a.decks_page.reorder_at).expect("点星标后未触发重排淡入");
    with_app_mut(&h, |a| {
        a.decks_page.reorder_at = Some(clicked_at - 0.2 + 1.0 / 60.0)
    });
    // 日期解耦（坑 #48）：星标写库 touch updated_at = 运行日，信息条随之显示运行日——
    // 黄金图必须与运行日无关，快照前把 d6 的 updated_at 固定回样例值（只改渲染缓存）。
    with_app_mut(&h, |a| {
        if let Some(d) = a.decks.iter_mut().find(|d| d.id == "d6") {
            d.updated_at = "2026-12-12T00:00:00Z".into();
        }
    });
    h.run_steps(1);
    h.snapshot("decks_reorder_fade");
    h.run();
    // 信息条三态各取一张卡读探针：彩蛋 d3（测试卡组 4）= 红、金条 d1（测试卡组 2）= 金、
    // 普通 d5（测试卡组 6）= 黑。
    let probe = |star: egui::Rect| ((star.max.x - 1.0) as u32, (star.max.y - 10.0) as u32);
    let egg = h.get_by_label("取消高亮 测试卡组 4").rect();
    let gold = h.get_by_label("取消高亮 测试卡组 2").rect();
    let plain = h.get_by_label("高亮 测试卡组 6").rect();
    let before = h.render().expect("渲染当前帧");
    for (name, star, want) in [
        ("彩蛋", egg, [0xC8, 0x10, 0x2E]),
        ("金条", gold, [0xD4, 0xAF, 0x37]),
        ("普通", plain, [0x00, 0x00, 0x00]),
    ] {
        let got = before.get_pixel(probe(star).0, probe(star).1).0;
        assert!(near(got, want), "{name}条探针 {got:?}，期望 {want:?}");
    }
    h.get_by_label("取消高亮 测试卡组 4").click();
    h.run();
    with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let d3 = store.deck_get("d3").unwrap().unwrap();
        assert!(!d3.highlighted, "库里 highlighted 没翻回");
        assert!(!kz_core::deck::is_soviet_flag_egg(&d3));
    });
    // 不再高亮 → 排到高亮组（d6、d1）之后；同秒写入并列，稳定排序按现序落位。
    assert_eq!(deck_ids(&h), ["d6", "d1", "d3", "d5", "d4", "d2", "d0"]);
    let egg = h.get_by_label("高亮 测试卡组 4").rect();
    assert!(near(bar_pixel(&mut h, egg), [0x00, 0x00, 0x00]));
    // 淡入途中再次切换：从当前不透明度接着淡入（起点不拨回开头），不闪回全透明。
    // kittest 一帧送一个事件（移动 / 按下 / 抬起），点一下 = 3 帧。
    h.get_by_label("高亮 测试卡组 4").click();
    h.run_steps(3);
    let fresh = with_app(&h, |a| a.decks_page.reorder_at).expect("点星标后未触发重排淡入");
    with_app_mut(&h, |a| a.decks_page.reorder_at = Some(fresh + 0.15)); // 相当于已淡到一半
    h.get_by_label("取消高亮 测试卡组 4").click();
    h.run_steps(3);
    let resumed = with_app(&h, |a| a.decks_page.reorder_at).unwrap();
    assert!(
        (resumed - (fresh + 0.15)).abs() < 1e-3,
        "重排淡入没有接着当前不透明度：{resumed}，期望 {}",
        fresh + 0.15
    );
}

/// 像素探针容差（wgpu sRGB 往返可能差 1）。
fn near(got: [u8; 4], want: [u8; 3]) -> bool {
    got[..3].iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2)
}

/// T29 验收 2 + 5：Delete → 确认浮层；Esc / 取消都不删；确认 → 软删（deleted_at 落值，
/// deck_list 不再返回）+ 选中态与定位描边清干净 + toast「已删除卡组」。
#[test]
fn decks_delete_confirm_flow() {
    let mut h = store_harness("delete", &deck_sample());
    // 选中 + 定位同一套（搜索跳转后立刻删的场景）。
    with_app_mut(&h, |a| {
        a.decks_page.selected = Some("d2".into());
        a.decks_page.located = Some("d2".into());
    });
    h.run();
    press_delete(&mut h);
    assert!(
        with_app(&h, |a| a.confirm.active()),
        "按 Delete 没弹确认浮层"
    );
    assert_eq!(
        with_app(&h, |a| a.confirm.message.clone()),
        "删除「测试卡组 3」？"
    );
    h.snapshot("decks_delete_confirm");
    // Esc：关浮层、不删（M-06：点遮罩 / × / Esc 走同一套）。
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!with_app(&h, |a| a.confirm.active()), "Esc 没关掉确认浮层");
    assert!(with_app(&h, |a| a
        .store
        .as_ref()
        .unwrap()
        .deck_get("d2")
        .unwrap()
        .is_some()));
    // 取消钮：同样不删。
    press_delete(&mut h);
    h.get_by_label("取消").click();
    h.run();
    assert!(!with_app(&h, |a| a.confirm.active()));
    assert!(with_app(&h, |a| a
        .store
        .as_ref()
        .unwrap()
        .deck_get("d2")
        .unwrap()
        .is_some()));
    // 确认钮：软删。
    press_delete(&mut h);
    h.get_by_label("确认").click();
    h.step();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已删除卡组")
    );
    h.run();
    assert_eq!(deck_ids(&h), ["d3", "d1", "d6", "d5", "d4", "d0"]);
    with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        assert!(
            store.deck_get("d2").unwrap().is_none(),
            "deck_list / deck_get 仍返回已删卡组"
        );
        let deleted_at: Option<String> = store
            .conn()
            .query_row("SELECT deleted_at FROM decks WHERE id = 'd2'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(deleted_at.is_some(), "行没了：应是软删（deleted_at 落值）");
        assert!(a.decks_page.selected.is_none(), "删除后选中态没清");
        assert!(a.decks_page.located.is_none(), "删除后定位描边没清");
    });
}

/// T29 验收 3：设置 confirm_delete_deck = false → Delete 直接删、不弹确认；
/// 没选中卡组时 Delete 无动作。
#[test]
fn decks_delete_without_confirm_setting() {
    let mut h = store_harness("delete-direct", &deck_sample());
    h.run();
    press_delete(&mut h);
    assert!(!with_app(&h, |a| a.confirm.active()));
    assert_eq!(deck_ids(&h).len(), 7, "没选中卡组时 Delete 不该删任何卡组");
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .setting_set(kz_core::settings::keys::CONFIRM_DELETE_DECK, "false")
            .unwrap();
        a.decks_page.selected = Some("d0".into());
    });
    press_delete(&mut h);
    assert!(!with_app(&h, |a| a.confirm.active()), "关了确认还弹");
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已删除卡组")
    );
    assert_eq!(deck_ids(&h), ["d3", "d1", "d6", "d5", "d4", "d2"]);
}

// ===== T31 从卡牌库「加入卡组」 =====

/// 加入卡组测试的两套卡组：苏美（能收苏联卡）、英日（收不了）。
fn join_sample() -> Vec<kz_core::Deck> {
    let mk = |id: &str, name: &str, main: kz_core::Nation, ally: kz_core::Nation| kz_core::Deck {
        id: id.into(),
        name: name.into(),
        mode: kz_core::MODE_OFFICIAL.into(),
        main_nation: main,
        ally_nation: ally,
        hq_name: None,
        cards: Default::default(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-13T00:00:00Z".into(),
        updated_at: "2026-12-13T00:00:00Z".into(),
    };
    vec![
        mk(
            "su",
            "苏联卡组 1",
            Nation::SovietUnion,
            Nation::UnitedStates,
        ),
        mk("uk", "英国卡组 1", Nation::UnitedKingdom, Nation::Japan),
    ]
}

/// 一张苏联铁卡，且无关联卡、无关键词：详情面板短，「加入卡组」钮落在可视区
/// （关联卡列表会把按钮顶出滚动区）。
fn soviet_iron_for_join(data: &kz_core::OfficialData) -> String {
    data.cards
        .iter()
        .find(|c| {
            c.nation == Nation::SovietUnion
                && c.rarity == Rarity::Iron
                && c.buildable()
                && c.from_relations.is_empty()
                && c.to_relations.is_empty()
                && c.keywords.is_empty()
        })
        .expect("官方数据里有满足条件的苏联铁卡")
        .id
        .clone()
}

/// T31 验收：详情面板「加入卡组」→ 浮层列出全部卡组；英日卡组置灰并显示原因；
/// 苏联卡能加进苏美卡组（落库 + 缓存 + toast「已加入 苏联卡组 1」）；Esc 只关浮层。
#[test]
fn cards_join_to_deck_lists_and_greys() {
    let mut h = store_harness("join", &join_sample());
    let card = with_app(&h, |a| soviet_iron_for_join(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(kz_app::pages::Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    h.get_by_label("加入卡组").click();
    h.run();
    assert!(
        with_app(&h, |a| a.deck_join.active()),
        "点「加入卡组」没开浮层"
    );
    h.snapshot("cards_join_overlay");
    let why = "不属于主国/盟国/中立";
    // 英日卡组：不可点，名字里带原因；悬停出原因提示。
    {
        let uk = h.get_by_label_contains("英国卡组 1");
        assert!(uk.accesskit_node().is_disabled(), "英日卡组没置灰");
        assert!(uk.accesskit_node().label().unwrap().contains(why));
        uk.hover();
    }
    // egui 悬停提示延迟 0.5s 才出现（1/60 步长 = 30 帧）。
    h.run_steps(45);
    // 提示框要和这一行的卡组名同一条线、在名称右侧——默认贴在指针下方会盖到下一行，
    // 看着像「下一行加不进」（需求方 2026-12-13）。
    let tip = h
        .root()
        .children_recursive()
        .find(|n| n.value().is_some_and(|v| v.contains(why)))
        .expect("悬停置灰卡组没出原因提示")
        .rect();
    let row = h.get_by_label_contains("英国卡组 1").rect();
    assert!(
        (tip.center().y - row.center().y).abs() <= 8.0,
        "提示框没和卡组名在同一行：提示中线 y={}，行中线 y={}",
        tip.center().y,
        row.center().y
    );
    assert!(
        tip.left() >= row.left() + 200.0 && tip.left() < row.right(),
        "提示框没接在卡组名右侧：x={}",
        tip.left()
    );
    // 点置灰行：不落库。
    h.get_by_label_contains("英国卡组 1").click();
    h.run();
    // 苏美卡组：加 1 张。
    assert!(with_app(&h, |a| a.deck_join.open), "点置灰行把浮层关了");
    assert_eq!(
        with_app(&h, |a| {
            a.store
                .as_ref()
                .unwrap()
                .deck_get("uk")
                .unwrap()
                .unwrap()
                .total_count()
        }),
        0,
        "点置灰行居然写库了"
    );
    h.get_by_label("苏联卡组 1").click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已加入 苏联卡组 1")
    );
    h.run();
    assert!(!with_app(&h, |a| a.deck_join.active()), "加入后浮层没关");
    with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let su = store.deck_get("su").unwrap().unwrap();
        assert_eq!(su.card_count(&card), 1, "库里没加上");
        assert_eq!(store.deck_get("uk").unwrap().unwrap().total_count(), 0);
        let cached = a
            .decks
            .iter()
            .find(|d| d.id == "su")
            .expect("缓存里没有苏美卡组");
        assert_eq!(cached.card_count(&card), 1, "卡组缓存没刷新");
    });
    // Esc：只关浮层，不动下面的选中卡。
    h.get_by_label("加入卡组").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.deck_join.active()),
        "Esc 没关掉加入浮层"
    );
    assert_eq!(
        with_app(&h, |a| a.cards.selected_id().map(str::to_owned)),
        Some(card)
    );
}

/// 决策 #73 防复发：1.25 缩放下浮层面板顶边 1px 描边必须恰占 1 行物理像素。
/// 摊薄时黑分到两行、各 ~50%（落不进深黑行）→ 测试失败。探针实测分布：
/// 遮罩 115 / 描边 0 / stroke 1.25 物理宽的外缘过渡 191（视觉不可见，合格）。
#[test]
fn one_px_border_is_one_physical_row_at_125() {
    let mut h = store_harness("deck-new-125", &deck_sample());
    h.set_pixels_per_point(1.25);
    with_app_mut(&h, |a| a.decks_page.requested_new = true);
    h.run();
    let img = h.render().unwrap();
    let (w, _h) = (img.width(), img.height());
    let px = |x: u32, y: u32| img.get_pixel(x, y).0[0];
    let x_mid = w / 2;
    let mut top = None;
    for y in 40..500u32 {
        if px(x_mid, y) > 200 {
            top = Some(y);
            break;
        }
    }
    let top = top.expect("没找到面板顶边");
    let rows = [px(x_mid, top - 3), px(x_mid, top - 2), px(x_mid, top - 1)];
    let dark = rows.iter().filter(|&&r| r < 50).count();
    assert_eq!(dark, 1, "1px 描边应恰占 1 行物理像素，实际分布 {rows:?}");
}

// ===== 浮层关闭（M-06）：从当前进度原路缩回 =====

/// M-06 关闭 = 从当前进度原路缩回：Esc 后头几帧面板仍近乎全显。曾经把时长常量当进度
/// 传给 `Overlay::close`，面板先掉到 18% / 30% 再淡出——肉眼是跳一下。
/// 判据 = 面板内空白点比面板外（遮罩上）空白点亮多少：全显 ≈ 0.55×255 ≈ 130 以上；
/// 掉下去后两者几乎一样（< 20）。两个浮层都居中于内容区（中心 720,397 = 视口 794）：
/// 新建卡组 560×340、删除确认 360×150。
#[test]
fn overlays_close_from_current_progress() {
    let mut h = store_harness("close-fade", &deck_sample());
    // 面板内点 vs 面板外同一行的空白点（卡片区下方，没别的东西）。
    let lead = |h: &mut Harness<'static, HeldApp>, inside: (u32, u32), outside: (u32, u32)| {
        let img = h.render().unwrap();
        img.get_pixel(inside.0, inside.1).0[0] as i32
            - img.get_pixel(outside.0, outside.1).0[0] as i32
    };
    with_app_mut(&h, |a| a.decks_page.requested_new = true);
    h.run();
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let new_deck = lead(&mut h, (448, 495), (300, 495));
    assert!(
        new_deck >= 100,
        "新建卡组浮层关闭瞬间跳了一下：面板只比遮罩亮 {new_deck}"
    );
    h.run();
    with_app_mut(&h, |a| a.decks_page.selected = Some("d2".into()));
    h.run();
    press_delete(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let confirm = lead(&mut h, (548, 397), (300, 397));
    assert!(
        confirm >= 100,
        "删除确认浮层关闭瞬间跳了一下：面板只比遮罩亮 {confirm}"
    );
    h.run();
    // 加入卡组浮层（560 宽；7 套卡组 → 高 96+7×32+16 = 336）：取面板底边内 8px 的空白点。
    // 曾经把「关闭」做成立刻不画，关闭动画整段消失——面板瞬间没了。
    with_app_mut(&h, |a| {
        a.route.switch_to(kz_app::pages::Page::Cards, 1.0);
        let card = soviet_iron_for_join(&a.data);
        a.cards.jump_to("", &card);
    });
    h.run();
    h.get_by_label("加入卡组").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let join = lead(&mut h, (448, 557), (300, 557));
    assert!(
        join >= 100,
        "加入卡组浮层关闭时面板直接没了：面板只比遮罩亮 {join}"
    );
}

/// 新建卡组两步点选（此前只有「初始态」一张图，没人点过）+ 需求方显示缩放 1.25 下的
/// 浮层（1440×794）：点苏联（主国）→ 点波兰（盟国）→ 创建键可用 → 点创建落库；
/// 选齐后创建键黑底白字（填黑动效的终态）；按键四边一样实（widgets/pixel.rs）；
/// 国家格标签不带数量（需求方 2026-12-13：去掉国家下方的数字）。
#[test]
fn deck_new_pick_then_create_at_125() {
    let mut h = store_harness("deck-new-125", &deck_sample());
    h.set_pixels_per_point(1.25);
    with_app_mut(&h, |a| a.decks_page.requested_new = true);
    h.run();
    let create = h.get_by_label("创建并进入编辑器");
    assert!(create.accesskit_node().is_disabled(), "没选国家就能创建");
    h.get_by_label("苏联").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.deck_new.main, Some(Nation::SovietUnion));
        assert_eq!(a.deck_new.ally, None);
    });
    h.get_by_label("波兰").click();
    h.run();
    with_app(&h, |a| assert_eq!(a.deck_new.ally, Some(Nation::Poland)));
    h.snapshot("deck_new_ready_125");
    let create = h.get_by_label("创建并进入编辑器");
    assert!(
        !create.accesskit_node().is_disabled(),
        "两国选齐了创建键还不可用"
    );
    create.click();
    h.run();
    with_app(&h, |a| {
        assert!(!a.deck_new.open, "点创建后浮层没关");
        let list = a.store.as_ref().unwrap().deck_list().unwrap();
        assert_eq!(list.len(), 8, "没落库");
        let made = list
            .iter()
            .find(|d| d.name == "苏联卡组 1")
            .expect("新卡组不在库里");
        assert_eq!(
            (made.main_nation, made.ally_nation),
            (Nation::SovietUnion, Nation::Poland)
        );
    });
}

/// F11 连拍的按键开关（决策 #72）：按住 Shift+F11 起拍、按住期间持续、松开收拍；不带 Shift 的
/// F11 是单拍，不起连拍。无头环境没有窗口句柄（拍不了也不收），所以这里只验开关本身。
#[cfg(feature = "dev-shot")]
#[test]
// 连拍期间每帧都请求重绘，run() 等不到静止——这里按步走。
fn burst_holds_while_shift_f11_down() {
    fn key(pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key: egui::Key::F11,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }
    let mut h = store_harness("burst", &deck_sample());
    // 修饰键走输入状态，要单独发（真实窗口由后端填；事件自带的 modifiers 不算数）。
    let shift = egui::Event::ModifiersChanged(egui::Modifiers::SHIFT);
    h.event(shift.clone());
    h.event(key(true, egui::Modifiers::SHIFT));
    h.run_steps(1);
    with_app(&h, |a| {
        assert!(a.dev_burst.is_some(), "按住 Shift+F11 应起拍")
    });
    h.run_steps(1);
    with_app(&h, |a| assert!(a.dev_burst.is_some(), "按住期间应一直在拍"));
    h.event(key(false, egui::Modifiers::SHIFT));
    h.run_steps(1);
    with_app(&h, |a| assert!(a.dev_burst.is_none(), "松开应收拍"));
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::default()));
    h.event(key(true, egui::Modifiers::NONE));
    h.run_steps(1);
    with_app(&h, |a| {
        assert!(a.dev_burst.is_none(), "不带 Shift 的 F11 是单拍")
    });
}

/// T33 首页接入卡组（决策 #71）：卡组库里选中的卡组 = 动态列「上一次的卡组」；从动态列点进去
/// = 回卡组库并定位到它；卡组删了动态列清空（显示「无」）。数据条的卡组数见 home_footer 快照。
#[test]
fn home_recent_deck_jumps_back_and_clears_on_delete() {
    let mut h = store_harness("recent", &deck_sample());
    h.run();
    let recent = |h: &Harness<'static, HeldApp>| {
        with_app(h, |a| {
            a.state.recents.get("decks").and_then(|e| e.object.clone())
        })
    };
    with_app_mut(&h, |a| a.decks_page.selected = Some("d2".into()));
    h.run();
    assert_eq!(
        recent(&h).as_deref(),
        Some("测试卡组 3"),
        "选中的卡组应记进动态列"
    );
    // 回首页页底：动态列显示卡组名，点它 = 回卡组库 + 定位（M4 前先进卡组库）。
    with_app_mut(&h, |a| {
        a.route.switch_to(kz_app::pages::Page::Home, 0.0);
        a.home.scroll = 2286.0;
    });
    h.run();
    // get_by_label 找不到会直接失败 = 动态列没显示上一次的卡组名。
    h.get_by_label("测试卡组 3").click();
    h.run_steps(1);
    with_app(&h, |a| {
        assert_eq!(
            a.route.current,
            kz_app::pages::Page::Decks,
            "点动态列应回卡组库"
        );
        assert_eq!(
            a.decks_page.located.as_deref(),
            Some("d2"),
            "应定位到那张卡组"
        );
    });
    // 删掉它 → 动态列清空。
    h.run();
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .setting_set(kz_core::settings::keys::CONFIRM_DELETE_DECK, "false")
            .unwrap();
        a.decks_page.selected = Some("d2".into());
    });
    press_delete(&mut h);
    assert_eq!(recent(&h), None, "已删的卡组不应留在动态列");
}
