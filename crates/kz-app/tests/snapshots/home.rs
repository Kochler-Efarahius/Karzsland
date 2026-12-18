//! 首页三屏 / 顶栏窄宽 / 启动兜底测试。

use crate::harness::*;

/// 固定同一张卡和卡墙，复核文字、星标及入口在两档 DPI 下的实际排版。
#[test]
#[ignore = "首页与卡组网格局部取证，仅写入本地 shots"]
fn home_grid_evidence() {
    let dir = Path::new("../../docs/07-验收/shots");
    std::fs::create_dir_all(dir).expect("截图目录");
    for (width, height, scale) in [(1440, 794, 100), (1440, 794, 125), (1024, 576, 125)] {
        let mut decks = deck_sample();
        decks[0].name = "苏联卡组 1".into();
        decks[1].name = "测试卡组 2026 超长名称 123456789".into();
        decks[2].name = "测试卡组 3 超长名称 123456789".into();
        let mut h = harness_with(
            egui::vec2(width as f32, height as f32) * (scale as f32 / 100.0),
            load_official().expect("官方数据"),
            AppState {
                last_page: Some("home".into()),
                last_edited_deck: Some("d2".into()),
                ..Default::default()
            },
            Some(decks),
            None,
            None,
            None,
            None,
        );
        h.set_pixels_per_point(scale as f32 / 100.);
        with_app_mut(&h, |a| {
            a.wall_cards = a
                .data
                .cards
                .iter()
                .take(120)
                .map(|c| c.id.clone())
                .collect();
            a.today_card = Some(a.data.cards[0].id.clone());
        });
        for (i, screen) in ["hero", "carousel", "today", "footer", "grid"]
            .iter()
            .enumerate()
        {
            if i == 4 {
                goto_decks(&mut h);
            } else {
                with_app_mut(&h, |a| a.home.scroll = (height - 32) as f32 * i as f32);
            }
            for _ in 0..100 {
                h.run_steps(1);
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            h.render()
                .expect("渲染")
                .save(dir.join(format!("ui-v1-{width}-{scale}-{screen}.png")))
                .expect("写图");
        }
    }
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
    with_app(&h, |a| {
        assert_eq!(a.media.grid_pending() + a.media.grid_len(), 0);
        assert_eq!(a.media.icon_keys_with_prefix("home"), 0);
        assert_eq!(a.media.icon_keys_with_prefix("full:"), 0);
    });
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
    h.get_by_label("查看快捷键").click();
    h.run_steps(10);
    let shortcut = h.get_by_label("Ctrl+S").rect();
    assert!(
        shortcut.top() >= 32.0 && shortcut.bottom() < 260.0,
        "{shortcut:?}"
    );
    with_app_mut(&h, |app| {
        assert_eq!(app.route.current, kz_app::pages::Page::Settings);
        assert!(!app.settings_page.focus_shortcuts);
    });
}

/// T62 首页接入：动态列「board」行显示上次白板名（recents 直注——显示形态锁在
/// 快照；数据写入与点击回跳路径由 board_page.rs `t62_home_continue_last_board`
/// 行为测试覆盖）。
#[test]
fn home_board_recent_entry() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let mut recents = std::collections::BTreeMap::new();
    recents.insert(
        "board".to_owned(),
        kz_app::state::RecentEntry {
            object: Some("测评白板 2".to_owned()),
            kind: "白板".to_owned(),
        },
    );
    let state = AppState {
        last_page: Some("home".into()),
        recents,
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
        a.home.scroll = 2286.0; // 目标屏④（页底三列）
        a.today_card = Some(today);
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_board_recent_entry", &opts());
}

/// T81 首页接入：动态列「diy」行显示上次编辑的 DIY 卡名（recents 直注——显示形态
/// 锁在快照；数据写入路径由 app.rs 进 DIY 页 persisted 每帧回写，点击回跳见
/// `home_diy_recent_click_jumps_to_diy`）。
#[test]
fn home_diy_recent_entry() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let mut recents = std::collections::BTreeMap::new();
    recents.insert(
        "diy".to_owned(),
        kz_app::state::RecentEntry {
            object: Some("高原雄狮".to_owned()),
            kind: "DIY 卡".to_owned(),
        },
    );
    let state = AppState {
        last_page: Some("home".into()),
        recents,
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
        a.home.scroll = 2286.0; // 目标屏④（页底三列）
        a.today_card = Some(today);
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.snapshot_options("home_diy_recent_entry", &opts());
}

/// T81 点击回跳：动态列 DIY 项（无障碍标签 = 卡名）点击 → 跳 DIY 编辑器
/// （recents 直注 = 数据已存在的形态；载入该卡随 DIY 页公开载入接口落位，
/// 本测试钉「跳页 + requested_from_recent 通道置位」的既有行为）。
#[test]
fn home_diy_recent_click_jumps_to_diy() {
    let data = load_official().expect("测试加载官方数据失败");
    let today = data.cards[0].id.clone();
    let mut recents = std::collections::BTreeMap::new();
    recents.insert(
        "diy".to_owned(),
        kz_app::state::RecentEntry {
            object: Some("高原雄狮".to_owned()),
            kind: "DIY 卡".to_owned(),
        },
    );
    let state = AppState {
        last_page: Some("home".into()),
        recents,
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
        a.home.scroll = 2286.0; // 页底（动态列）
        a.today_card = Some(today);
        a.shots_dir = PathBuf::from(".kittest-no-shots");
    }
    h.run();
    h.get_by_label("高原雄狮").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(
            a.route.current,
            kz_app::pages::Page::Diy,
            "点 DIY 项跳编辑器"
        );
    });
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
    with_app(&h, |app| {
        assert!(app.home_evicted);
        assert_eq!(app.media.icon_keys_with_prefix("home"), 0);
    });
    // T83 恢复备份会回到首页，旧请求取消后同一组图片须能重新请求。
    with_app_mut(&h, |a| a.route.switch_to(kz_app::pages::Page::Home, 2.0));
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(!a.home_evicted);
        assert!(a.media.icon_keys_with_prefix("home") >= 3);
    });
    goto_decks(&mut h);
    h.run_steps(2);
    with_app(&h, |a| assert_eq!(a.media.icon_keys_with_prefix("home"), 0));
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
