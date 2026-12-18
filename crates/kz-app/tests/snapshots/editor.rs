//! 编辑器测试：快照、加卡、拖拽、撤销 / 自动保存、排序与曲线。

use crate::harness::*;

/// 编辑器样例卡组（T35 快照）：苏/美/中立各取若干可构筑卡，跨度覆盖费用 1–10。
pub(crate) fn editor_deck(data: &OfficialData) -> kz_core::Deck {
    let mut d = kz_core::Deck {
        id: "e1".into(),
        name: "苏美卡组".into(),
        mode: kz_core::MODE_OFFICIAL.into(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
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
    for (n, card) in data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.nation == Nation::SovietUnion)
        .take(8)
        .enumerate()
    {
        // 合法样例：金卡 1 张（同名上限），其余 2/1——不再造违规行（违规另用专门快照）。
        let copies = if card.rarity == Rarity::Gold {
            1
        } else if n % 3 == 0 {
            2
        } else {
            1
        };
        d.add_card(&card.id, copies);
    }
    for card in data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.nation == Nation::UnitedStates && c.rarity != Rarity::Gold)
        .take(4)
    {
        d.add_card(&card.id, 1);
    }
    // 一张铁卡顶到同名上限（4 张）→ 快照里该行不应再画「+」。
    if let Some(card) = data.cards.iter().find(|c| {
        c.buildable() && c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Iron
    }) {
        d.set_card(&card.id, kz_core::deck::copy_cap(card.rarity));
    }
    d
}

/// 滚动测试用长卡组（>18 行，右清单可滚 → 滚动条出现）。
fn editor_deck_full(data: &OfficialData) -> kz_core::Deck {
    let mut d = editor_deck(data);
    for card in data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.nation == Nation::SovietUnion)
        .skip(8)
        .take(12)
    {
        d.add_card(&card.id, 1);
    }
    for card in data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.nation == Nation::UnitedStates && c.rarity != Rarity::Gold)
        .skip(4)
        .take(8)
    {
        d.add_card(&card.id, 1);
    }
    d
}

/// T35 编辑器三栏骨架（1440：中栏 7 列；左右 253）。
#[test]
fn deck_edit_1440() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "editor-1440");
    goto_deck_edit(&mut h, "e1");
    h.run();
    h.snapshot("deck_edit_1440");
}

/// T35 编辑器窄窗（1000：中栏降到 3 列，决策 #83 的 2–7 自适应）。
#[test]
fn deck_edit_1000() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(1000.0, 794.0), vec![deck], "editor-1000");
    goto_deck_edit(&mut h, "e1");
    h.run();
    h.snapshot("deck_edit_1000");
}

/// T35 编辑器左栏中段（国家组 = 主/盟两格，官方模式不含中立，决策 #81 修订）。
#[test]
fn deck_edit_nation_group() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "editor-nations");
    goto_deck_edit(&mut h, "e1");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_set_sidebar_scroll(520.0));
    // kz-media 图标 worker 不受 kittest 图片等待管辖（坑 #35）：显式走帧 + 小睡让 3 个图标落地。
    for _ in 0..10 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    h.run_steps(2); // 睡醒后再走两帧，poll 收割最后一颗图标纹理
    with_app(&h, |a| {
        assert!(
            a.media.icon_keys_with_prefix("sov_k") > 0,
            "sov_k 图标没落地（快照会是虚线空框）"
        );
    });
    h.run_steps(1); // 图标已进 media.icons，再走一帧把纹理画进输出
    h.snapshot("deck_edit_nation_group");
}

/// T35 编辑器右清单滚动条：悬停时滑块在**左侧**，不与行尾「+」重叠。
#[test]
fn deck_edit_scrollbar_left() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck_full(&data);
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "editor-scrollbar");
    goto_deck_edit(&mut h, "e1");
    h.run();
    h.hover_at(egui::pos2(1300.0, 400.0)); // 右清单视口内
    h.run_steps(2);
    h.snapshot("deck_edit_scrollbar_left");
}

/// T35 编辑器左栏底部（套装 / 现役 / 关系等全量筛选组，决策 #81）。
#[test]
fn deck_edit_sidebar_bottom() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "editor-sidebar");
    goto_deck_edit(&mut h, "e1");
    h.run(); // 首帧装载 browser（loaded_key 首次生效）
    with_app_mut(&h, |a| a.deck_edit.debug_pin_sidebar_bottom());
    h.run_steps(4); // 静止页面不会自己重绘：强制走帧让钳底偏移生效
    h.snapshot("deck_edit_sidebar");
}

// ===== T36 编辑器加减 / 置灰 / 转 DIY / 继续编辑 =====

/// 取一张苏联可构筑铁卡（加号测试用；不在同名上限）。
fn t36_card(data: &OfficialData) -> &kz_core::Card {
    data.cards
        .iter()
        .find(|c| {
            c.buildable() && c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Iron
        })
        .expect("数据里没有苏联铁卡")
}

/// T36 验收 46：清单行「+」加一张、「−」减一张，减到 0 行消失；800ms 防抖后落库 + 回填缓存（T38）。
#[test]
fn editor_row_plus_minus_writes_through() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t36".into();
    deck.name = "T36 加减".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t36-add", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t36");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run();
    settle_autosave(&mut h);
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t36").unwrap().unwrap();
        assert_eq!(stored.card_count(&card.id), 2, "「+」没落库");
        let cached = a.decks.iter().find(|d| d.id == "t36").unwrap();
        assert_eq!(cached.card_count(&card.id), 2, "缓存没回填");
    });
    for left in [1u8, 0] {
        h.get_by_label(&format!("减少 {}", card.name)).click();
        h.run();
        settle_autosave(&mut h);
        with_app(&h, |a| {
            let stored = a.store.as_ref().unwrap().deck_get("t36").unwrap().unwrap();
            assert_eq!(stored.card_count(&card.id), left, "「−」没落库");
        });
    }
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t36").unwrap().unwrap();
        assert!(stored.cards.is_empty(), "减到 0 后卡表应清空");
    });
}

/// T36 验收 46/45：候选瓦片点击 = 加 1（右上角标同源）；入组后角标显示张数。
#[test]
fn editor_candidate_click_adds_and_badges() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut deck = editor_deck(&data);
    deck.id = "t36c".into();
    deck.cards.clear();
    let mut h = store_harness("t36-cand", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t36c");
    h.run();
    let label = h
        .get_all_by_label_contains("加入 ")
        .filter_map(|n| n.accesskit_node().label())
        .find(|l| l.starts_with("加入 "))
        .expect("候选瓦片没有「加入 X」无障碍名");
    h.get_by_label(&label).click();
    h.run();
    settle_autosave(&mut h);
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t36c").unwrap().unwrap();
        assert_eq!(stored.total_count(), 1, "候选点击没落库");
    });
    // 再点一次同一张（角标已是 1）→ 2 张。
    let again = h
        .get_all_by_label_contains(label.as_str())
        .find(|n| n.accesskit_node().label().is_some())
        .expect("加卡后瓦片没了");
    again.click();
    h.run();
    settle_autosave(&mut h);
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t36c").unwrap().unwrap();
        assert_eq!(stored.total_count(), 2, "第二次点击没加");
    });
}

/// T36 验收 48/49/50：同名上限、主卡 39、盟国金卡三种原因都置灰且点不进去。
#[test]
fn editor_greys_at_cap() {
    let data = load_official().expect("测试加载官方数据失败");
    let silver = data
        .cards
        .iter()
        .find(|c| {
            c.buildable() && c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Silver
        })
        .expect("没有苏联银卡");
    let us_gold = data
        .cards
        .iter()
        .find(|c| {
            c.buildable() && c.nation == Nation::UnitedStates && c.rarity == kz_core::Rarity::Gold
        })
        .expect("没有美国金卡");
    let mut deck = editor_deck(&data);
    deck.id = "t36g".into();
    deck.cards.clear();
    deck.set_card(&silver.id, 2); // 银卡同名上限 2 → 该卡置灰
    deck.add_card(&us_gold.id, 1); // 盟国金卡 → 该卡置灰
                                   // 盟国侧再补 11 张 → 12 张顶格（第 13 张置灰）。
    let us_ok: Vec<_> = data
        .cards
        .iter()
        .filter(|c| {
            c.buildable() && c.nation == Nation::UnitedStates && c.rarity != kz_core::Rarity::Gold
        })
        .take(11)
        .collect();
    for c in &us_ok {
        deck.add_card(&c.id, 1);
    }
    let us_free = data
        .cards
        .iter()
        .find(|c| {
            c.buildable()
                && c.nation == Nation::UnitedStates
                && c.rarity != kz_core::Rarity::Gold
                && deck.card_count(&c.id) == 0
        })
        .expect("没有第 13 张美国卡");
    // 总数上限 39（含盟国 12）：主卡补到总数 39 为止（27 主 + 12 盟）。
    let mut total = deck.total_count();
    for c in data
        .cards
        .iter()
        .filter(|c| c.buildable() && c.nation == Nation::SovietUnion)
    {
        if total == 39 {
            break;
        }
        if deck.card_count(&c.id) == 0 {
            deck.add_card(&c.id, 1);
            total += 1;
        }
    }
    assert_eq!(deck.total_count(), 39, "总数应到上限");
    assert_eq!(kz_core::deck::side_counts(&deck, &data), (27, 12));
    let mut h = store_harness("t36-grey", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t36g");
    h.run();
    // 候选区用搜索把目标卡置顶（虚拟化只看可见行，540 张里找标签不可靠）。
    let free = data
        .cards
        .iter()
        .find(|c| c.buildable() && c.nation == Nation::SovietUnion && deck.card_count(&c.id) == 0)
        .expect("没有未入组的苏联卡");
    for (query, want) in [
        (
            silver.name.as_str(),
            format!("不可加入 {}：同名上限 2 张", silver.name),
        ),
        (
            us_gold.name.as_str(),
            format!("不可加入 {}：盟国金卡", us_gold.name),
        ),
        (
            us_free.name.as_str(),
            format!("不可加入 {}：盟国 12 张上限", us_free.name),
        ),
    ] {
        with_app_mut(&h, |a| a.deck_edit.debug_search(query));
        h.run();
        let labels: Vec<String> = h
            .get_all_by_label_contains("不可加入 ")
            .filter_map(|n| n.accesskit_node().label())
            .collect();
        assert!(
            labels.iter().any(|l| l == &want),
            "{want} 没出现：{labels:?}"
        );
    }
    with_app_mut(&h, |a| a.deck_edit.debug_search(&free.name));
    h.run();
    let capped = h
        .get_all_by_label_contains("不可加入 ")
        .filter_map(|n| n.accesskit_node().label())
        .find(|l| l.contains("卡组总数 39 张上限"))
        .expect("39 张后没有置灰候选");
    let before = deck.total_count();
    h.get_by_label(&capped).click();
    h.run();
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t36g").unwrap().unwrap();
        assert_eq!(stored.total_count(), before, "置灰卡被点进去了");
    });
}

/// 编辑器「正常 / 限制」单钮（2026-12-14 批注）：限制 = 黄底 + 白纱置灰；
/// 正常 = 白底 + 取消白纱，但规则仍拦点击（置灰只是显示）。
#[test]
fn editor_limit_toggle_hides_greying_only() {
    let data = load_official().expect("测试加载官方数据失败");
    let silver = data
        .cards
        .iter()
        .find(|c| {
            c.buildable() && c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Silver
        })
        .expect("没有苏联银卡");
    let mut deck = editor_deck(&data);
    deck.id = "t38t".into();
    deck.cards.clear();
    deck.set_card(&silver.id, 2);
    let mut h = store_harness("t38-toggle", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38t");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_search(&silver.name));
    h.run();
    let tile = h
        .get_by_label(&format!("不可加入 {}：同名上限 2 张", silver.name))
        .rect();
    let probe = ((tile.left() + 20.0) as u32, (tile.top() + 40.0) as u32);
    let limit_px = h.render().expect("渲染").get_pixel(probe.0, probe.1).0;
    // 切到正常：白纱取消 → 同一点变暗（SURFACE2 原色）。
    h.get_by_label_contains("正常/限制").click();
    h.run();
    let normal_px = h.render().expect("渲染").get_pixel(probe.0, probe.1).0;
    assert!(
        normal_px[0] < limit_px[0],
        "正常模式没取消白纱：限制 {limit_px:?} / 正常 {normal_px:?}"
    );
    // 规则仍拦：正常模式下点这张卡也不加入。
    h.get_by_label(&format!("不可加入 {}：同名上限 2 张", silver.name))
        .click();
    h.run_steps(2);
    assert_eq!(
        stored_count(&h, "t38t", &silver.id),
        2,
        "正常模式把超限卡加进去了"
    );
    // 切回限制：白纱回来。
    h.get_by_label_contains("正常/限制").click();
    h.run();
    let back_px = h.render().expect("渲染").get_pixel(probe.0, probe.1).0;
    assert!(
        back_px[0] >= normal_px[0],
        "切回限制没恢复白纱：正常 {normal_px:?} / 限制 {back_px:?}"
    );
}

/// T36 验收 51：导入带进的违规卡（超同名上限 + 不可构筑）→ 清单行置灰、仍可移除。
#[test]
fn deck_edit_invalid_rows_grey_but_removable() {
    let data = load_official().expect("测试加载官方数据失败");
    let gold = data
        .cards
        .iter()
        .find(|c| c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Gold)
        .expect("没有苏联金卡");
    let nonbuild = data
        .cards
        .iter()
        .find(|c| !c.buildable() && c.nation == Nation::SovietUnion)
        .expect("没有苏联不可构筑卡");
    let mut deck = editor_deck(&data);
    deck.id = "t36bad".into();
    deck.name = "T36 违规".into();
    deck.cards.clear();
    deck.set_card(&gold.id, 2); // 金卡同名上限 1
    if nonbuild.id != gold.id {
        deck.add_card(&nonbuild.id, 1);
    }
    let mut h = store_harness("t36-bad", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t36bad");
    h.run();
    // 坑 #35 同款（deck_edit_nation_group 口径）：store_harness 落点 = 首页，icon
    // worker 队列被首页大图占着，左栏主/盟国家格图标要显式轮询等落地再拍——
    // 否则基线记成虚线空框，队列时序一变就误报。
    let mut landed = false;
    for _ in 0..120 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(12));
        if with_app(&h, |a| {
            a.media.icon_loaded("sov_k") && a.media.icon_loaded("usa_k")
        }) {
            landed = true;
            break;
        }
    }
    assert!(landed, "主/盟国家格图标没落地（快照会是虚线空框）");
    h.run_steps(2); // poll 帧末收割纹理 → 再走帧把它画进输出（nation_group 同口径）
    h.run_steps(1);
    h.snapshot("deck_edit_invalid");
    h.get_by_label(&format!("减少 {}", gold.name)).click();
    h.run();
    settle_autosave(&mut h);
    with_app(&h, |a| {
        let stored = a
            .store
            .as_ref()
            .unwrap()
            .deck_get("t36bad")
            .unwrap()
            .unwrap();
        assert_eq!(stored.card_count(&gold.id), 1, "违规行减不掉");
    });
}

/// T36 / 决策 #82：点表头主/盟 → 确认弹窗 → 确认后只转 mode，国家与表头保持原值。
#[test]
fn editor_convert_to_diy_after_confirm() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut deck = editor_deck(&data);
    deck.id = "t36diy".into();
    let mut h = store_harness("t36-diy", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t36diy");
    h.run();
    h.get_by_label("转为 DIY 卡组").click();
    h.run();
    with_app(&h, |a| assert!(a.confirm.active(), "点主/盟行没弹确认"));
    // 图标 worker 不受 kittest 管辖（坑 #35/#51）：走帧 + 小睡，避免背景国家格图标
    // 在并发跑时未落地造成 50px 级随机 diff；指针移出表头（滚动条悬停态不进快照）。
    for _ in 0..10 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    h.run_steps(2);
    h.hover_at(egui::pos2(719.0, 300.0));
    h.run_steps(1);
    h.snapshot("deck_edit_diy_confirm");
    h.get_by_label("确认切换").click();
    h.run();
    settle_autosave(&mut h);
    with_app(&h, |a| {
        let stored = a
            .store
            .as_ref()
            .unwrap()
            .deck_get("t36diy")
            .unwrap()
            .unwrap();
        assert_eq!(stored.mode, kz_core::MODE_DIY, "没落库为 DIY");
        assert_eq!(
            (stored.main_nation, stored.ally_nation),
            (Nation::SovietUnion, Nation::UnitedStates),
            "转 DIY 不应改国家"
        );
        let cached = a.decks.iter().find(|d| d.id == "t36diy").unwrap();
        assert_eq!(cached.mode, kz_core::MODE_DIY, "缓存没同步 mode");
    });
}

/// 取一张不在卡组里的苏联可构筑卡（拖拽测试用）。
fn t37_candidate<'a>(data: &'a OfficialData, deck: &kz_core::Deck) -> &'a kz_core::Card {
    data.cards
        .iter()
        .find(|c| c.buildable() && c.nation == Nation::SovietUnion && deck.card_count(&c.id) == 0)
        .expect("没有可拖的候选卡")
}

/// T37 步骤 2：多张同一卡拖出 = 每次减 1（不是整行删）；减到 0 行消失。
#[test]
fn editor_drag_out_removes_one_copy() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t37m".into();
    deck.cards.clear();
    deck.set_card(&card.id, 2);
    let mut h = store_harness("t37-multi", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t37m");
    h.run();
    for left in [1u8, 0] {
        let minus = h.get_by_label(&format!("减少 {}", card.name)).rect();
        let start = minus.center() - egui::vec2(100.0, 0.0);
        drag_gesture(&mut h, start, egui::pos2(600.0, 700.0), 10);
        h.drop_at(egui::pos2(600.0, 700.0));
        h.run();
        settle_autosave(&mut h);
        assert_eq!(
            stored_count(&h, "t37m", &card.id),
            left,
            "拖出应每次减 1（剩 {left}）"
        );
    }
}

/// T37 验收（产品 47）：候选拖进清单加入；清单拖出移除；来回 10 次数量都对。
#[test]
fn editor_drag_in_and_out_ten_times() {
    let data = load_official().expect("测试加载官方数据失败");
    let anchor = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t37".into();
    deck.name = "T37 拖拽".into();
    deck.cards.clear();
    deck.add_card(&anchor.id, 1);
    let cand = t37_candidate(&data, &deck).clone();
    let mut h = store_harness("t37", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t37");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_search(&cand.name));
    h.run();
    let tile = h.get_by_label(&format!("加入 {}", cand.name)).rect();
    let target = h.get_by_label(&format!("减少 {}", anchor.name)).rect();
    drag_gesture(&mut h, tile.center(), target.center(), 12);
    // 背景国家图标异步解码（坑 #51/#53）：按住等图标落地再拍，避免底部 50px 随机 diff。
    for _ in 0..30 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    h.run_steps(1);
    assert!(
        with_app(&h, |a| a.deck_edit.debug_drop_line_start().is_some()),
        "拖动中应有落点线（M-14）"
    );
    h.snapshot("deck_edit_dragging");
    h.drop_at(target.center());
    h.run();
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t37", &cand.id), 1, "拖入没落库");
    for round in 0..10 {
        // 清单 → 面板外 = 移除一张。
        let minus = h.get_by_label(&format!("减少 {}", cand.name)).rect();
        let start = minus.center() - egui::vec2(100.0, 0.0);
        drag_gesture(&mut h, start, egui::pos2(600.0, 700.0), 10);
        h.drop_at(egui::pos2(600.0, 700.0));
        h.run();
        settle_autosave(&mut h);
        assert_eq!(
            stored_count(&h, "t37", &cand.id),
            0,
            "第 {} 轮拖出没移除",
            round + 1
        );
        // 候选 → 清单 = 再加一张。
        let tile = h.get_by_label(&format!("加入 {}", cand.name)).rect();
        let target = h.get_by_label(&format!("减少 {}", anchor.name)).rect();
        drag_gesture(&mut h, tile.center(), target.center(), 10);
        h.drop_at(target.center());
        h.run();
        settle_autosave(&mut h);
        assert_eq!(
            stored_count(&h, "t37", &cand.id),
            1,
            "第 {} 轮拖入没加入",
            round + 1
        );
    }
}

/// T37 / T34 结论：拖到清单下缘自动滚动，松手仍能加入。
#[test]
fn editor_drag_edge_autoscroll() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck_full(&data);
    let cand = t37_candidate(&data, &deck).clone();
    let mut h = store_harness("t37-scroll", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "e1");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_search(&cand.name));
    h.run();
    let tile = h.get_by_label(&format!("加入 {}", cand.name)).rect();
    // 右栏清单视口：x 1199–1415，y 84–708（1440×794）；下缘 24px 内触发。
    let target = egui::pos2(1300.0, 690.0);
    drag_gesture(&mut h, tile.center(), target, 14);
    let before = with_app(&h, |a| a.deck_edit.debug_list_scroll());
    h.run_steps(40);
    let after = with_app(&h, |a| a.deck_edit.debug_list_scroll());
    assert!(after > before + 40.0, "下缘没自动滚动：{before} → {after}");
    h.drop_at(target);
    h.run();
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "e1", &cand.id), 1, "滚动后松手没加入");
}

/// T37 步骤 3：置灰卡不挂拖源，拖到清单不产生任何变化。
#[test]
fn editor_drag_blocked_card_does_nothing() {
    let data = load_official().expect("测试加载官方数据失败");
    let silver = data
        .cards
        .iter()
        .find(|c| {
            c.buildable() && c.nation == Nation::SovietUnion && c.rarity == kz_core::Rarity::Silver
        })
        .expect("没有苏联银卡");
    let mut deck = editor_deck(&data);
    deck.id = "t37b".into();
    deck.cards.clear();
    deck.set_card(&silver.id, 2);
    let mut h = store_harness("t37-blocked", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t37b");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_search(&silver.name));
    h.run();
    let tile = h
        .get_by_label(&format!("不可加入 {}：同名上限 2 张", silver.name))
        .rect();
    let target = h.get_by_label(&format!("减少 {}", silver.name)).rect();
    drag_gesture(&mut h, tile.center(), target.center(), 10);
    h.drop_at(target.center());
    h.run();
    assert_eq!(stored_count(&h, "t37b", &silver.id), 2, "置灰卡被拖进去了");
}

/// T37：候选列表形态也能拖入清单（网格 / 列表两种候选形态一致）。
#[test]
fn editor_drag_from_candidate_list_view() {
    let data = load_official().expect("测试加载官方数据失败");
    let anchor = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t37l".into();
    deck.cards.clear();
    deck.add_card(&anchor.id, 1);
    let cand = t37_candidate(&data, &deck).clone();
    let mut h = store_harness("t37-list", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t37l");
    h.run();
    with_app_mut(&h, |a| {
        a.deck_edit.debug_set_view(CardView::List);
        a.deck_edit.debug_search(&cand.name);
    });
    h.run();
    let row = h.get_by_label(&format!("加入 {}", cand.name)).rect();
    let target = h.get_by_label(&format!("减少 {}", anchor.name)).rect();
    drag_gesture(&mut h, row.center(), target.center(), 12);
    h.drop_at(target.center());
    h.run();
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t37l", &cand.id), 1, "列表形态拖入没落库");
}

// ===== T38 自动保存 / 撤销重做 / 名称 / 保存并退出 =====

/// T38 / 产品 52：改动后 800ms 内不写库；超过 800ms 无新操作才写。
#[test]
fn editor_autosave_debounces_800ms() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38a".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-autosave", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38a");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2); // 33ms：防抖窗口内
    assert_eq!(stored_count(&h, "t38a", &card.id), 1, "800ms 内不应写库");
    settle_autosave(&mut h); // 50 帧 ≈ 833ms
    assert_eq!(stored_count(&h, "t38a", &card.id), 2, "800ms 后没自动保存");
}

/// T38 / 产品 53：连续加 3 张 → Ctrl+Z ×3 回到改动前 → Ctrl+Y ×3 恢复（拖拽同为一条记录）。
#[test]
fn editor_undo_redo_three_times() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38u".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-undo", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38u");
    h.run();
    for _ in 0..3 {
        h.get_by_label(&format!("增加 {}", card.name)).click();
        h.run_steps(2);
    }
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t38u", &card.id), 4, "3 次加卡没落库");
    for _ in 0..3 {
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Z);
        h.run_steps(2);
    }
    settle_autosave(&mut h);
    assert_eq!(
        stored_count(&h, "t38u", &card.id),
        1,
        "Ctrl+Z ×3 没回到改动前"
    );
    for _ in 0..3 {
        h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Y);
        h.run_steps(2);
    }
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t38u", &card.id), 4, "Ctrl+Y ×3 没恢复");
}

/// T38 / 产品 52/53：拖拽也压一条操作记录（拖入后 Ctrl+Z 回滚）。
#[test]
fn editor_drag_pushes_undo() {
    let data = load_official().expect("测试加载官方数据失败");
    let anchor = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38d".into();
    deck.cards.clear();
    deck.add_card(&anchor.id, 1);
    let cand = t37_candidate(&data, &deck).clone();
    let mut h = store_harness("t38-drag-undo", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38d");
    h.run();
    with_app_mut(&h, |a| a.deck_edit.debug_search(&cand.name));
    h.run();
    let tile = h.get_by_label(&format!("加入 {}", cand.name)).rect();
    let target = h.get_by_label(&format!("减少 {}", anchor.name)).rect();
    drag_gesture(&mut h, tile.center(), target.center(), 10);
    h.drop_at(target.center());
    h.run();
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t38d", &cand.id), 1, "拖入没落库");
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Z);
    h.run_steps(2);
    settle_autosave(&mut h);
    assert_eq!(stored_count(&h, "t38d", &cand.id), 0, "拖入没进撤销栈");
}

/// T38 / 产品 52：名称回车 / 失焦保存（空名回退）。
#[test]
fn editor_name_enter_and_blur_save() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut deck = editor_deck(&data);
    deck.id = "t38n".into();
    deck.name = "T38 名称".into();
    deck.cards.clear();
    let mut h = store_harness("t38-name", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38n");
    h.run();
    // 回车提交。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "卡组名称")
        .click();
    h.step();
    h.event(egui::Event::Text("甲".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(5);
    let after_enter = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .deck_get("t38n")
            .unwrap()
            .unwrap()
            .name
    });
    assert!(after_enter.contains('甲'), "回车没保存名称：{after_enter}");
    // 失焦提交（点「列表」按钮让输入框失焦）。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "卡组名称")
        .click();
    h.step();
    h.event(egui::Event::Text("乙".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Tab); // 焦点移出输入框 = 失焦提交
    h.run_steps(5);
    let after_blur = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .deck_get("t38n")
            .unwrap()
            .unwrap()
            .name
    });
    assert!(after_blur.contains('乙'), "失焦没保存名称：{after_blur}");
}

/// T38 / 产品 52：防抖未到点就离开编辑器 → 离页 flush，改动不丢。
#[test]
fn editor_leave_flushes_pending_change() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38l".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-leave", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38l");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2); // 防抖未到点
    h.get_by_label("卡牌库").click();
    h.run_steps(5);
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::Cards, "没切到卡牌库");
    });
    assert_eq!(
        stored_count(&h, "t38l", &card.id),
        2,
        "离页没 flush 未保存改动"
    );
}

/// T38 / 产品 52：关窗路径的退出 flush（不写 state.json）也把防抖中的改动落库。
#[test]
fn editor_exit_flush_persists_pending() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38e".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-exit-flush", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38e");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2); // 防抖未到点
    with_app_mut(&h, |a| a.flush_editor_on_exit());
    assert_eq!(stored_count(&h, "t38e", &card.id), 2, "退出 flush 没落库");
}

/// T38 / 产品 56：保存并退出 → 立即落库（不等防抖）→ 回卡组库 + 顶栏提示已保存。
#[test]
fn editor_save_and_exit_flushes_then_returns() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38x".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-exit", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38x");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2); // 防抖未到点
    h.get_by_label("保存并退出").click();
    h.run_steps(5);
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::Decks, "没回卡组库");
        assert!(
            a.toast.last_text().is_some_and(|t| t.contains("已保存")),
            "没有已保存提示：{:?}",
            a.toast.last_text()
        );
    });
    assert_eq!(
        stored_count(&h, "t38x", &card.id),
        2,
        "保存并退出没把待存改动落库"
    );
}

/// T38：保存失败 → 留在编辑器并提示，改动不丢（无用户库路径）。
#[test]
fn editor_save_failure_keeps_editor() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38f".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "t38-fail");
    goto_deck_edit(&mut h, "t38f");
    h.run();
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2);
    h.get_by_label("保存并退出").click();
    h.run_steps(5);
    with_app(&h, |a| {
        assert_eq!(
            a.route.current,
            kz_app::pages::Page::DeckEdit,
            "保存失败不该离开编辑器"
        );
        assert!(
            a.toast
                .last_text()
                .is_some_and(|t| t.contains("用户库未打开")),
            "没有失败提示：{:?}",
            a.toast.last_text()
        );
    });
}

/// A6 审计 F1：离页 flush 落库失败（他连接 BEGIN EXCLUSIVE → deck_update BUSY）
/// → 不重置编辑器会话（草稿 + 撤销栈保留待重试），解锁后按防抖节奏重试落库成功。
#[test]
fn editor_leave_flush_failure_keeps_session_then_retries() {
    let data = load_official().expect("测试加载官方数据失败");
    let card = t36_card(&data);
    let mut deck = editor_deck(&data);
    deck.id = "t38lf".into();
    deck.cards.clear();
    deck.add_card(&card.id, 1);
    let mut h = store_harness("t38-leave-fail", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t38lf");
    h.run();
    // 注入保存失败：另开一条 SQLite 连接 BEGIN EXCLUSIVE，deck_update BUSY。
    let db = with_app(&h, |a| {
        a.store.as_ref().expect("store").db_path().to_path_buf()
    });
    let guard = kz_store::Store::open(&db).expect("开第二连接");
    guard.conn().execute("BEGIN EXCLUSIVE", []).expect("锁库");
    h.get_by_label(&format!("增加 {}", card.name)).click();
    h.run_steps(2); // 防抖未到点就切页
    h.get_by_label("卡牌库").click();
    h.run_steps(5); // 切页后首帧离页 flush 尝试落库（editor_leave_flushes 同款步数）
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::Cards, "没切到卡牌库");
        assert!(
            a.deck_edit.deck_id().is_some(),
            "保存失败后编辑器会话被重置，草稿丢失（A6 F1）"
        );
        assert!(a.deck_edit.is_dirty(), "dirty 应保留待重试");
    });
    assert_eq!(stored_count(&h, "t38lf", &card.id), 1, "失败不该落库");
    // 解锁 → retry_save_later 排的到点帧重试 → 落库成功 + 会话重置。
    guard.conn().execute("COMMIT", []).expect("解锁");
    settle_autosave(&mut h); // 50 帧 ≈ 833ms ≥ 800ms
    assert_eq!(stored_count(&h, "t38lf", &card.id), 2, "解锁后重试没落库");
    with_app(&h, |a| {
        assert!(
            a.deck_edit.deck_id().is_none(),
            "重试落库成功后编辑器会话应重置"
        );
    });
}

/// T36：候选区列表形态也有加卡角标（T36 步骤 1「两种形态都要有 +」）。
#[test]
fn deck_edit_candidate_list_view() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut deck = editor_deck(&data);
    deck.id = "e1".into();
    let mut h = editor_harness(egui::vec2(1440.0, 794.0), vec![deck], "editor-cand-list");
    goto_deck_edit(&mut h, "e1");
    h.run();
    with_app_mut(&h, |a| {
        a.deck_edit.debug_set_view(CardView::List);
    });
    h.run();
    assert!(
        h.get_all_by_label_contains("加入 ").any(|n| n
            .accesskit_node()
            .label()
            .is_some_and(|l| l.starts_with("加入 "))),
        "列表形态没有加卡入口"
    );
    h.snapshot("deck_edit_candidate_list");
}

/// T39：清单行缩略 = 纯卡图裁切（art 通道），黄金图肉眼可验「是插画不是整卡」。
#[test]
fn deck_edit_art_thumbnails() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let (mut h, snapshot) = editor_harness_images(
        egui::vec2(1440.0, 794.0),
        vec![deck],
        "deck_edit_art_thumbnails",
    );
    goto_deck_edit(&mut h, "e1");
    h.run();
    wait_art(&mut h, 12);
    with_app(&h, |a| {
        assert!(
            a.media.art_len() >= 12,
            "art 缩略没落地：{} 张",
            a.media.art_len()
        );
    });
    h.snapshot(&snapshot);
}

/// T39 / 产品 55：点「排序」小字循环 费用升序 → 费用降序 → 类型 → 稀有度 → 回费用升序；
/// 顺序立刻变化，卡组码与 user.db 不变。
#[test]
fn editor_sort_cycles_and_keeps_deck() {
    let data = load_official().expect("测试加载官方数据失败");
    let mut deck = editor_deck_full(&data);
    deck.id = "t39s".into();
    let original = deck.cards.clone();
    let mut h = store_harness("t39-sort", std::slice::from_ref(&deck));
    goto_deck_edit(&mut h, "t39s");
    h.run();

    let rows = |h: &Harness<'static, HeldApp>| with_app(h, |a| a.deck_edit.debug_rows(&data, &[]));
    let costs = |rows: &[(String, u8)]| -> Vec<u8> {
        rows.iter()
            .map(|(c, _)| data.card(c).and_then(|x| x.cost).unwrap_or(0))
            .collect()
    };
    let label = |h: &Harness<'static, HeldApp>| with_app(h, |a| a.deck_edit.debug_sort_label());

    assert_eq!(label(&h), "费用升序");
    let first = rows(&h);
    let c = costs(&first);
    assert!(c.windows(2).all(|w| w[0] <= w[1]), "费用升序不成立：{c:?}");

    h.get_by_label("清单排序").click();
    h.run_steps(2);
    assert_eq!(label(&h), "费用降序");
    let c = costs(&rows(&h));
    assert!(c.windows(2).all(|w| w[0] >= w[1]), "费用降序不成立：{c:?}");

    h.get_by_label("清单排序").click();
    h.run_steps(2);
    assert_eq!(label(&h), "类型");
    let kinds: Vec<u8> = rows(&h)
        .iter()
        .map(|(code, _)| {
            let t = data.card(code).map_or("", |c| c.card_type.as_str());
            kz_core::card_kind_rank(t)
        })
        .collect();
    assert!(
        kinds.windows(2).all(|w| w[0] <= w[1]),
        "类型档序不成立：{kinds:?}"
    );

    h.get_by_label("清单排序").click();
    h.run_steps(2);
    assert_eq!(label(&h), "稀有度");
    let ranks: Vec<u8> = rows(&h)
        .iter()
        .map(|(code, _)| {
            data.card(code).map_or(u8::MAX, |c| match c.rarity {
                Rarity::Iron => 0,
                Rarity::Bronze => 1,
                Rarity::Silver => 2,
                Rarity::Gold => 3,
            })
        })
        .collect();
    assert!(
        ranks.windows(2).all(|w| w[0] <= w[1]),
        "稀有度序不成立：{ranks:?}"
    );

    h.get_by_label("清单排序").click();
    h.run_steps(2);
    assert_eq!(label(&h), "费用升序", "四次循环回到默认");

    // 只改显示：行集合（卡码 + 张数）与 user.db 都不变（产品 55「卡组码不变」）。
    let mut before = first.clone();
    before.sort();
    let mut after = rows(&h);
    after.sort();
    assert_eq!(before, after, "排序改了卡表内容");
    with_app(&h, |a| {
        let stored = a.store.as_ref().unwrap().deck_get("t39s").unwrap().unwrap();
        assert_eq!(stored.cards, original, "排序写进了 user.db");
    });
}

/// T39 / 产品 54：点「费用曲线」→ 右栏内浮层（柱状 + 单位/指令/反制统计）；
/// × 关、Esc 关、再点标题也关。
#[test]
fn deck_edit_cost_curve_popup() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    // 左/中区点击用：一张还没进卡组、可加入的苏联铁卡（搜索后只剩它一个候选）。
    let free = data
        .cards
        .iter()
        .find(|c| {
            c.buildable()
                && c.nation == Nation::SovietUnion
                && c.rarity == Rarity::Iron
                && deck.card_count(&c.id) == 0
        })
        .expect("没有可加入的苏联铁卡");
    let free_name = free.name.clone();
    let (mut h, snapshot) = editor_harness_images(
        egui::vec2(1440.0, 794.0),
        vec![deck],
        "deck_edit_cost_curve",
    );
    goto_deck_edit(&mut h, "e1");
    h.run();
    wait_art(&mut h, 12);

    h.get_by_label("费用曲线").click();
    h.run_steps(3);
    with_app(&h, |a| {
        assert!(a.deck_edit.debug_curve_open(), "点费用曲线没开浮层")
    });
    h.snapshot(&snapshot);

    // 点左栏 / 中间候选区的任何内容都不关（需求方 2026-12-14：只认右栏内点击）。
    // 点候选瓦片 = 加卡（左中区不受浮层影响），浮层应还在。
    with_app_mut(&h, |a| a.deck_edit.debug_search(&free_name));
    h.run();
    h.get_by_label(&format!("加入 {free_name}")).click();
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(a.deck_edit.debug_curve_open(), "点中间候选区把浮层关掉了")
    });
    // 点右栏内任意内容（排序小字）= 关闭浮层 + 该操作照常生效。
    h.get_by_label("清单排序").click();
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(!a.deck_edit.debug_curve_open(), "点右栏内容没关掉浮层");
        assert_eq!(a.deck_edit.debug_sort_label(), "费用降序");
    });

    h.get_by_label("费用曲线").click();
    h.run_steps(2);
    h.get_by_label("关闭费用曲线").click();
    h.run_steps(2);
    with_app(&h, |a| assert!(!a.deck_edit.debug_curve_open(), "× 没关掉"));

    h.get_by_label("费用曲线").click();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(!a.deck_edit.debug_curve_open(), "Esc 没关掉")
    });

    h.get_by_label("费用曲线").click();
    h.run_steps(2);
    h.get_by_label("费用曲线").click();
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(!a.deck_edit.debug_curve_open(), "再点标题没关掉")
    });
}

// ===== M4 收口：「宇 宙 苏」实样逐张对照 =====

/// 旧库 `01_卡牌数据库/卡组/宇 宙 苏.txt` 的卡表（苏联 27 + 美国 12 = 39 张 + HQ 布良斯克）。
/// 名称与官方数据 `name` 逐字一致（2026-12-14 预核对 29 条全命中）。
const YUZHOU_SAMPLE: &[(&str, u8)] = &[
    ("柏林之路", 1),
    ("工兵第 329 营", 1),
    ("加特契纳第 289 团", 1),
    ("间谍组织", 3),
    ("苏联军事研发", 1),
    ("伊尔-10", 1),
    ("阅兵", 1),
    ("近卫步兵第 1 团", 1),
    ("步兵第 39 团", 1),
    ("五年计划", 1),
    ("严冬", 1),
    ("BP-43 装甲列车", 1),
    ("步兵第 75 团", 1),
    ("近卫空降第 6 团", 1),
    ("游击队", 2),
    ("KV-1 1941", 1),
    ("T-34-85 1945", 1),
    ("战略重心", 1),
    ("近卫步兵第 272 团", 1),
    ("拖拉机厂", 1),
    ("修道院行动", 1),
    ("方面军", 1),
    ("近卫步兵第 4 团", 1),
    ("小国成员", 1),
    ("生产令", 2),
    ("阴云密布", 3),
    ("战争需要", 2),
    ("战争债券", 2),
    ("反潜巡逻", 3),
];

/// 按卡名查卡码（实样卡表只有卡名）。
fn card_id_by_name(data: &OfficialData, name: &str) -> String {
    data.cards
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("官方数据里没有卡：{name}"))
        .id
        .clone()
}

/// M4 收口 3：在编辑器里真实点击逐张加卡，组出「宇 宙 苏」，清单与实样逐张一致。
#[test]
fn editor_builds_yuzhou_sample() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = kz_core::Deck {
        id: "yzs".into(),
        name: "宇 宙 苏".into(),
        mode: kz_core::MODE_OFFICIAL.into(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: None,
        cards: Default::default(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-14T00:00:00Z".into(),
        updated_at: "2026-12-14T00:00:00Z".into(),
    };
    let (mut h, snapshot) = editor_harness_images(
        egui::vec2(1440.0, 1240.0),
        vec![deck],
        "deck_edit_yuzhou_sample",
    );
    goto_deck_edit(&mut h, "yzs");
    h.run();
    // 逐张：搜索卡名 → 点「加入」n 次（真实点击，走 T36 的加卡出口）。
    for (name, n) in YUZHOU_SAMPLE {
        with_app_mut(&h, |a| a.deck_edit.debug_search(name));
        h.run_steps(2);
        for _ in 0..*n {
            h.get_by_label(&format!("加入 {name}")).click();
            h.run_steps(2);
        }
    }
    // 逐张断言：卡码 + 张数，29 行 / 39 张。
    let expect: Vec<(String, u8)> = YUZHOU_SAMPLE
        .iter()
        .map(|(name, n)| (card_id_by_name(&data, name), *n))
        .collect();
    let got = with_app(&h, |a| a.deck_edit.debug_rows(&data, &[]));
    assert_eq!(got.len(), expect.len(), "清单行数与实样不一致：{got:?}");
    assert_eq!(
        got.iter().map(|(_, n)| u16::from(*n)).sum::<u16>(),
        39,
        "总张数应为 39"
    );
    let mut a: Vec<(String, u8)> = got.clone();
    let mut b = expect.clone();
    a.sort();
    b.sort();
    assert_eq!(a, b, "清单与「宇 宙 苏」实样逐张不一致");
    wait_art(&mut h, YUZHOU_SAMPLE.len());
    with_app(&h, |a| {
        assert!(
            a.media.art_len() >= YUZHOU_SAMPLE.len(),
            "清单缩略没全落地：{} / {}",
            a.media.art_len(),
            YUZHOU_SAMPLE.len()
        )
    });
    h.snapshot(&snapshot);
}

// ===== 2026-12-14：响应式侧栏（极限窄窗不叠，卡牌库同规则） =====

/// 窄窗但还放得下两栏 + 2 列候选（600）→ 两栏一起收窄到 190，中间 220，不重叠。
#[test]
fn deck_edit_medium_shrinks_panels() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(650.0, 794.0), vec![deck], "narrow-650");
    goto_deck_edit(&mut h, "e1");
    h.run_steps(8); // 窄窗下 Grid 列宽要多几帧才收敛（egui Grid 自请求重绘）
                    // 650 宽：两栏都按可用宽收窄（< 标准 253），互不重叠、中间至少 2 列。
    let curve = h.get_by_label("费用曲线").rect();
    let right_w = 650.0 - (curve.left() - 12.0);
    assert!(
        right_w < 233.0 && right_w > 180.0,
        "650 宽下右栏没收窄：{right_w}"
    );
    let limit = h.get_by_label_contains("正常/限制").rect();
    assert!(
        limit.right() < curve.left() - 12.0,
        "左右栏重叠：限制 {limit:?} / 右栏左缘 {}",
        curve.left() - 12.0
    );
    h.snapshot("deck_edit_650");
}

/// 窄到下限以下（480）→ 右清单收起，只留左栏 + 候选区（两栏不再叠）。
#[test]
fn deck_edit_narrow_hides_list() {
    let data = load_official().expect("测试加载官方数据失败");
    let deck = editor_deck(&data);
    let mut h = editor_harness(egui::vec2(480.0, 794.0), vec![deck], "narrow-480");
    goto_deck_edit(&mut h, "e1");
    h.run();
    assert!(
        h.query_by_label("费用曲线").is_none(),
        "窄到下限后右清单应收起"
    );
    // 左栏 = min(253, max(171, 480×0.5)) = 240 → 限制钮在左栏内容区内。
    let limit = h.get_by_label_contains("正常/限制").rect();
    assert!(limit.right() <= 240.0, "左栏内容溢出：{limit:?}");
    h.snapshot("deck_edit_480_narrow");
}
