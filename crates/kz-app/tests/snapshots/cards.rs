//! 卡牌库页快照与行为测试。

use crate::harness::*;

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

/// 回归（A2）：Ctrl+S（键位表 FocusSearch）必须真的把焦点放进搜索框。
/// 修复前 `focus_search` 只被置位、再被无条件下清，全仓没有任何 `request_focus`。
#[test]
fn ctrl_s_focuses_search() {
    let mut h = harness_1440();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::S);
    h.run();
    assert!(
        h.get_by_label("搜索").is_focused(),
        "Ctrl+S 后搜索框应获得焦点"
    );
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
    assert!(
        with_app(&h, |a| a.deck_join.is_open()),
        "点置灰行把浮层关了"
    );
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

/// T62 送入白板浮层形态（产品 66 / 决策 #105② 沿用旧版「送入测评白板」弹窗）：
/// 两块板（第一块已含此卡 → 行标「已在这块白板里」）+「新建白板」行（预填下一
/// 默认名，默认选中）+ 取消 / 送入。行为面（新建 / 重复提示 / B 键 / 首页入口）
/// 在 tests/board_page.rs 的 t62_* 用例。
#[test]
fn cards_board_send_overlay() {
    let mut h = store_harness("boardsend", &[]);
    with_app_mut(&h, |a| {
        let store = a.store.as_mut().unwrap();
        let mk = |id: &str, title: &str, order: i64| kz_core::Board {
            id: id.to_owned(),
            title: title.to_owned(),
            data: kz_core::BoardData::default(),
            sort_order: order,
            created_at: "2026-12-16T00:00:00Z".into(),
            updated_at: "2026-12-16T00:00:00Z".into(),
        };
        store.board_insert(&mk("b1", "测评白板 1", 0)).unwrap();
        store.board_insert(&mk("b2", "测评白板 2", 1)).unwrap();
        let card = soviet_iron_for_join(&a.data);
        store
            .board_add_card(
                "b1",
                &card,
                kz_core::board::Pt { x: 0.0, y: 0.0 },
                0.0,
                "2026-12-16T00:00:00Z",
            )
            .unwrap();
        a.route.switch_to(kz_app::pages::Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    h.get_by_label("送入白板").click();
    h.run();
    h.snapshot_options("cards_board_send_overlay", &opts());
}

/// 卡牌库同规则：480 宽 + 选中一张卡 → 详情面板收起（不叠成两栏）。
#[test]
fn cards_narrow_hides_detail() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut h = harness(
        egui::vec2(480.0, 700.0),
        data,
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    with_app_mut(&h, |a| a.cards.jump_to("", "v1_flying_bomb"));
    h.run_steps(3);
    assert!(
        h.query_by_label("复制导入码").is_none(),
        "窄窗下卡牌库详情面板应收起"
    );
    h.snapshot("cards_480_narrow");
}

/// 中立国家格（2026-12-15 neu 菱形圈接入）：窗高 1000 让国家 facet 全量入画，
/// 拍横排中立行——原为虚线空框，现为图标。图标走 kz-media 异步解码（坑 #35，同
/// decks_continue_card 的等待方式），解码未就绪时该格仍是空框，故先等落地再拍。
/// （794 标准窗下中立行在视口外，既有黄金图全都不含它——侧栏 scroll_down 事件
/// 实测不生效，遂用高窗。）
#[test]
fn cards_sidebar_neutral_icon() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut h = harness(
        egui::vec2(1440.0, 1000.0),
        data,
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    for _ in 0..30 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
        if with_app(&h, |a| a.media.icon_keys_with_prefix("neu") > 0) {
            break;
        }
    }
    h.run_steps(2);
    h.snapshot("cards_sidebar_neutral");
}

/// 放大图的费用、国家、稀有度、类型和名称与首页今日一卡一致。
#[test]
fn cards_zoom_today_caption() {
    let mut h = harness_1440();
    h.run();
    let expected = with_app_mut(&h, |a| {
        let c = a.data.card("v1_flying_bomb").unwrap();
        a.cards.jump_to("", &c.id);
        format!(
            "{}k  {}{}{}{}",
            c.cost.unwrap_or(0),
            kz_core::nation_label(c.nation),
            kz_core::rarity_label(c.rarity),
            c.card_type.trim_end_matches("单位"),
            c.name
        )
    });
    h.run();
    h.get_by_label("放大卡牌").click();
    h.run();
    assert!(h.query_by_label(&expected).is_some(), "{expected}");
}
