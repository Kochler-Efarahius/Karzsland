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
    click_painted(&mut h, "×");
    assert!(h.query_by_label(&expected).is_none());
    h.get_by_label("放大卡牌").click();
    h.run();
    assert!(h.query_by_label(&expected).is_some());
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label(&expected).is_none());
    assert!(with_app(&h, |a| a.cards.selected_id() == Some("v1_flying_bomb")));
}

// 部分控件用 painter 自绘。按当帧文字定位点击，不依赖字体宽度或固定窗口坐标。
fn painted(h: &Harness<'_, HeldApp>, label: &str) -> egui::Pos2 {
    painted_in(h, label, |_| true)
}

fn painted_in(
    h: &Harness<'_, HeldApp>,
    label: &str,
    accept: impl Fn(egui::Pos2) -> bool,
) -> egui::Pos2 {
    h.output()
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let center = t.pos + t.galley.rect.center().to_vec2();
                (s.clip_rect.contains(center) && accept(center)).then_some(center)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("视口未绘制 {label}"))
}

fn click_painted(h: &mut Harness<'_, HeldApp>, label: &str) {
    let pos = painted(h, label);
    click_at(h, pos);
}

fn click_at(h: &mut Harness<'_, HeldApp>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
    }
}

#[test]
fn cards_list_compact_and_grid_roundtrip() {
    use kz_core::settings::CardsListForm;
    let mut h = harness_1440();
    h.run();
    click_painted(&mut h, "列表");
    assert_eq!(with_app(&h, |a| a.cards.list_form()), CardsListForm::Spread);
    click_painted(&mut h, "紧凑");
    assert_eq!(
        with_app(&h, |a| a.cards.list_form()),
        CardsListForm::Compact
    );
    click_painted(&mut h, "卡片");
    painted(&h, "页面行数");
}

#[test]
fn cards_search_and_filter_chip_clear() {
    let mut h = harness_1440();
    let count =
        |h: &Harness<'static, HeldApp>| with_app_mut(h, |a| a.cards.hit_count(&a.data, &a.diy));
    with_app_mut(&h, |a| a.cards.filter.search = "T-34".into());
    h.run();
    assert!((1..1745).contains(&count(&h)));
    h.get_by_label("搜索 T-34 ×").click();
    h.run();
    assert_eq!(count(&h), 1745);
    h.get_by_label("苏联 293").click();
    h.run();
    assert_eq!(count(&h), 293);
    let five = with_app(&h, |a| {
        a.data
            .cards
            .iter()
            .filter(|c| c.nation == Nation::SovietUnion && c.cost == Some(5))
            .count()
    });
    let branches = painted(&h, "兵种");
    let bar = painted_in(&h, "5", |p| p.y > branches.y);
    assert!(
        h.output().shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == five.to_string()
        && (t.pos + t.galley.rect.center().to_vec2()).distance(bar + egui::vec2(0.0, 16.0)) < 1.0))
    );
    click_at(&mut h, bar);
    assert_eq!(count(&h), five);
    h.get_by_label(&format!("苏联 {five}"));
    click_painted(&mut h, "单位");
    assert!(count(&h) < five);
    h.get_all_by_label("清除").next().unwrap().click();
    h.run();
    assert_eq!(count(&h), five);
    h.get_by_label("国家 苏联 ×");
    h.get_by_label("费用 5 ×").click();
    h.run();
    assert_eq!(count(&h), 293);
    click_at(&mut h, bar);
    h.get_by_label("清空全部").click();
    h.run();
    assert_eq!(count(&h), 1745);
    assert!(h.query_by_label("清空全部").is_none());
}

#[test]
fn cards_detail_copy_and_jump_to_related_tile() {
    let mut h = harness(
        egui::vec2(1440.0, 1100.0),
        load_official().unwrap(),
        AppState {
            last_page: Some("cards".into()),
            ..Default::default()
        },
        Some(PathBuf::from(".kittest-no-media")),
    );
    h.run();
    with_app_mut(&h, |a| a.cards.jump_to("", "1081st_smolensk"));
    h.run();
    with_app(&h, |a| {
        let c = a.data.card("1081st_smolensk").unwrap();
        let category = format!(
            "{} · {} · {} · {}",
            kz_core::nation_label(c.nation),
            c.card_type.trim_end_matches("单位"),
            c.series,
            kz_core::rarity_label(c.rarity)
        );
        for label in [
            &category,
            &c.name,
            &c.english,
            &c.text_flat,
            &c.keywords.join(" · "),
            "费用",
            "攻击",
            "防御",
            "行动",
            "导入码",
            "卡池",
            "关联卡",
        ] {
            painted_in(&h, label, |p| p.x > 1100.0);
        }
    });
    h.get_by_label("复制导入码").click();
    let mut copied = Vec::new();
    for _ in 0..6 {
        h.step();
        for cmd in &h.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = cmd {
                copied.push(text.clone());
            }
        }
    }
    assert_eq!(copied, ["yZ"]);
    click_painted(&mut h, "爆破");
    assert!(with_app(&h, |a| a.cards.selected_id() == Some("blast")));
    // 网格仅为选中瓦片绘制 14px 勾选角标。目标卡和来源卡相隔四费，原视口没有它。
    assert!(
        h.output().shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Rect(r) if r.rect.size() == egui::Vec2::splat(14.0)
        && (260.0..1100.0).contains(&r.rect.center().x)
        && s.clip_rect.contains(r.rect.center()))),
        "关联卡需滚入网格"
    );
}

#[test]
fn cards_global_search_click_and_enter_select_first_hit() {
    for enter in [true, false] {
        let mut h = harness_1440();
        h.run();
        let (id, name) = with_app(&h, |a| {
            let first = kz_core::search_hits(&a.data, "T-34", 1)[0];
            let c = &a.data.cards[first];
            (c.id.clone(), c.name.clone())
        });
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::S);
        h.run();
        h.event(egui::Event::Text("T-34".into()));
        h.run();
        assert!(with_app(&h, |a| a.top_bar.search_open));
        if enter {
            h.key_press(egui::Key::Enter);
        } else {
            click_painted(&mut h, &name);
        }
        h.run();
        with_app(&h, |a| {
            assert_eq!(a.route.current, kz_app::pages::Page::Cards);
            assert_eq!(a.cards.filter.search, "T-34", "enter={enter}");
            assert_eq!(a.cards.selected_id(), Some(id.as_str()));
            assert!(!a.top_bar.search_open);
        });
    }
}

#[test]
fn cards_global_search_click_deck_name_opens_panel() {
    let deck = crate::editor::editor_deck(&load_official().unwrap());
    let mut h = store_harness("search-deck-click", std::slice::from_ref(&deck));
    // 从卡牌库搜索，避免同名卡组卡干扰下拉行定位，同时验证跨页跳转。
    with_app_mut(&h, |a| a.route.switch_to(kz_app::pages::Page::Cards, 1.0));
    h.run();
    h.get_by_label("卡牌").click();
    h.run();
    with_app_mut(&h, |a| a.top_bar.debug_prime_search("苏美"));
    h.run();
    click_painted(&mut h, &deck.name);
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::Decks);
        assert_eq!(a.decks_page.located.as_deref(), Some(deck.id.as_str()));
        assert_eq!(a.decks_page.selected.as_deref(), Some(deck.id.as_str()));
    });
}

#[test]
fn cards_global_search_blocks_n_and_dismisses() {
    for escape in [true, false] {
        let mut h = harness_1440();
        h.run();
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::S);
        h.run();
        h.key_press(egui::Key::N);
        h.event(egui::Event::Text("N".into()));
        h.run();
        assert!(with_app(&h, |a| a.top_bar.search_open && !a.deck_new.active()));
        if escape {
            h.key_press(egui::Key::Escape);
        } else {
            click_painted(&mut h, "页面行数");
        }
        h.run();
        assert!(with_app(&h, |a| !a.top_bar.search_open && !a.deck_new.active()));
    }
}
