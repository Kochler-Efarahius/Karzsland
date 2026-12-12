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

use egui_kittest::{kittest::Queryable, Harness, SnapshotOptions};
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::cards::{CardMode, CardView};
use kz_app::state::AppState;
use kz_core::OfficialData;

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

/// 1440×900 标准窗（T96 并排核验口径）+ 真数据 + 免预热 + 卡图指向空路径（瓦片全
/// 灰底：headless 下卡图异步加载时序不定会让基线抖动，灰底 = 确定性布局骨架）。
/// T22 起手造 AppState（last_page = cards 锁落点；测试不碰真实 state.json——
/// bin 侧启动落点随用户上次退出页变化，快照必须确定性）。
fn harness_1440() -> Harness<'static, HeldApp> {
    let data = load_official().expect("测试加载官方数据失败");
    let state = AppState {
        last_page: Some("cards".into()),
        ..AppState::default()
    };
    harness(
        egui::vec2(1440.0, 900.0),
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
        egui::vec2(1440.0, 900.0),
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
    // 屏 0 局部坐标：标题带 y ≈ 792×0.382 ≈ 302；四滴对准「卡兹大陆」四字字形
    // 中心（总宽 4×96+3×30 = 474，起点 720−237 = 483，字心 = 起点+48+i×126）。
    for x in [531.0, 657.0, 783.0, 909.0] {
        h.state_mut()
            .lock()
            .unwrap()
            .as_mut()
            .expect("app")
            .home
            .inject_ink_for_test(now - 0.5, egui::pos2(x, 302.0));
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
        egui::vec2(1440.0, 900.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    // 滚到第二屏（实际窗 824 = #55④ 屏高钳制 → 视口 824−顶栏 32 = 792）
    // + 图目录指空路径（恒占位）。
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 792.0;
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_second_screen", &opts());
}

/// 首页第三屏（T22-③，吸附点③）：今日一卡卡底占位（卡图走 media 空根路径 failed
/// 集——恒占位确定性；today_card 固定首卡防随机漂移）+ 文本行 + 底缘分类词。
/// scroll 直设按实际视口 792（824 窗 − 顶栏 32）的倍数——屏③ = 2×792。
#[test]
fn home_third_screen() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let state = AppState {
        last_page: Some("home".into()),
        ..AppState::default()
    };
    let mut h = harness(
        egui::vec2(1440.0, 900.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 1584.0; // 目标屏③（2×实际视口高 792）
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
        egui::vec2(1440.0, 900.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut g = h.state_mut().lock().unwrap();
        let a = g.as_mut().expect("app");
        a.home.scroll = 2376.0; // 目标屏④（3×实际视口高 792）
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
        egui::vec2(1440.0, 900.0),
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
        .scroll = 792.0; // 第二屏：轮播画到即请求加载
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
        egui::vec2(1440.0, 900.0),
        data,
        state,
        Some(PathBuf::from(".kittest-no-media")),
    );
    {
        let mut app = h.state_mut().lock().unwrap();
        let app = app.as_mut().expect("app");
        app.home.scroll = 1584.0;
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
        egui::vec2(900.0, 900.0),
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
        egui::vec2(720.0, 900.0),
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
        egui::vec2(560.0, 900.0),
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
    let mut h = decks_harness(egui::vec2(1440.0, 824.0), Vec::new(), "empty");
    goto_decks(&mut h);
    h.run(); // settle：国家图标后台解码完成（run_steps(4) 不够，图标恒空）
    h.snapshot("decks_empty_grid");
}

#[test]
fn decks_grid_1280() {
    let mut h = decks_harness(egui::vec2(1280.0, 824.0), deck_sample(), "1280");
    goto_decks(&mut h);
    h.run();
    h.snapshot("decks_grid_1280");
}

/// T28 新建卡组浮层（product-spec 32 初始态：5×2 国家格 + 盟国格锁定灰淡）。
#[test]
fn deck_new_overlay() {
    let mut h = decks_harness(egui::vec2(1440.0, 824.0), deck_sample(), "deck-new");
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
