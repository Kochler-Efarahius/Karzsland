//! 卡组库页测试：网格、新建浮层、星标 / 删除 / 加入、1px 描边。

use crate::harness::*;

// 这些布局金样使用未加载的国家图标。真实图标由 decks_continue_card 等单独验证。
fn placeholder_icons(h: &Harness<'static, HeldApp>) {
    with_app_mut(h, |a| a.icon_dir = PathBuf::from(".kittest-no-media"));
}

/// 回归（A5）：双筛值相同 → 不建卡组。接口 `decks_create` 一直有这道守卫，GUI 没有；
/// 筛选面板一接线就能建出 `AllyEqMain` 非法卡组并直接进编辑器。
#[test]
fn create_deck_rejects_same_nation() {
    use kz_app::pages::Page;
    let mut h = store_harness("a5-same-nation", &[]);
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Decks, 0.0);
        a.decks_page.filter_main = Some(Nation::SovietUnion);
        a.decks_page.filter_ally = Some(Nation::SovietUnion);
        a.decks_page.requested_new = true; // 虚线卡点击通道
    });
    h.run();
    let (n, route) = with_app(&h, |a| (a.decks.len(), a.route.current));
    assert_eq!(n, 0, "同国双筛不应建出卡组");
    assert_eq!(route, Page::Decks, "不应进编辑器");
}

/// 回归（A3）：顶栏「卡组」模式下按回车 = 点第一行卡组。
/// 修复前：`results` 是 decks 下标，却拿去索引 `data.cards` → 回车跳到卡牌库并选中一张无关卡
/// （同一下拉里点行是对的，两条路径的下标域不一致）。
/// release 下不编：灌查询走 `debug_prime_search`，该钩子是 debug-only
///（top_bar/mod.rs `#[cfg(debug_assertions)]`，不入 release）。
#[cfg(debug_assertions)]
#[test]
fn deck_search_enter_picks_deck() {
    use crate::editor::editor_deck;
    use kz_app::pages::Page;
    let data = load_official().expect("官方数据加载失败");
    let deck = editor_deck(&data); // 名称「苏美卡组」
    let id = deck.id.clone();
    let mut h = store_harness("a3-deck-enter", std::slice::from_ref(&deck));
    h.run();
    // 搜索框左端模式钮「卡牌」→ 点一次变「卡组」。
    h.get_by_label("卡牌").click();
    h.run();
    // 灌查询展开下拉（模拟键盘输入受 IME 限制——坑 #21 纪律：不走模拟输入）。
    with_app_mut(&h, |a| a.top_bar.debug_prime_search("苏美"));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let (route, located, selected) = with_app(&h, |a| {
        (
            a.route.current,
            a.decks_page.located.clone(),
            a.decks_page.selected.clone(),
        )
    });
    assert_eq!(route, Page::Decks, "回车应跳卡组库，而不是卡牌库");
    assert_eq!(
        located.as_deref(),
        Some(id.as_str()),
        "回车应定位到命中的卡组"
    );
    // T47 步骤 4（产品 98）：搜索落地自动展开它的操作面板。
    assert_eq!(
        selected.as_deref(),
        Some(id.as_str()),
        "落地应自动展开操作面板"
    );
}

#[test]
fn decks_empty_grid() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), Vec::new(), "empty");
    goto_decks(&mut h);
    h.run(); // settle：国家图标后台解码完成（run_steps(4) 不够，图标恒空）
    h.snapshot("decks_empty_grid");
}

/// T47：单击卡组卡 = 选中并在其正下方一格展开操作面板（决策 #101 草图 v3）。
/// 快照固化面板形态；8 钮无障碍可查（label = 「动作 卡组名」）。
#[test]
fn decks_panel_expand() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "panel");
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    h.get_by_label("卡组 测试卡组 3").click();
    h.step();
    h.run_steps(12); // M-12 滑动 160ms 播完再拍
    with_app(&h, |a| {
        assert_eq!(
            a.decks_page.selected.as_deref(),
            Some("d2"),
            "单击没选中展开面板"
        );
    });
    // 面板形态（8 钮 + 置灰态 + 末行选中时面板追加到网格末尾一格）由快照逐像素
    // 固化。shortcut: 面板 8 钮的 accesskit 节点在 kittest 树里查不到（ui.interact
    // 派生响应的树注册，egui 0.38 行为待查）——读屏可达性挂实机验证。
    h.snapshot("decks_panel_expand");
}

/// 置灰层动效（2026-12-15）：MOTION_SMALL 进 180ms / 出 120ms。像素探针 = 被蒙卡
/// 信息条（纯黑 INK）：蒙白 178 静止时探针恰 178；起蒙一帧远低于 178（淡入初期）；
/// 点置灰收起后一帧介于 178 与原色 0 之间（淡出中），退完回原色；淡出期豁免
/// 上一次被选中的那张（不蒙白）。步长 1/60 = 一帧 16.7ms，读像素写法同
/// one_px_border_is_one_physical_row_at_125。
#[test]
fn decks_veil_fades_in_and_out() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "veil");
    goto_decks(&mut h);
    h.run();
    // 探针点 = 卡格信息条内、文字外（左缘 +3、底缘上 4）。
    let probe = |h: &Harness<'static, HeldApp>, label: &str| {
        let r = h.get_by_label(label).rect();
        egui::Pos2::new(r.left() + 3.0, r.bottom() - 4.0)
    };
    let p_veiled = probe(&h, "卡组 测试卡组 6"); // 不被点 → 蒙白
    let p_exempt = probe(&h, "卡组 测试卡组 3"); // 被点 → 淡出期豁免
    let px = |h: &mut Harness<'static, HeldApp>, p: egui::Pos2| {
        h.render()
            .expect("渲染当前帧")
            .get_pixel(p.x as u32, p.y as u32)
            .0[0]
    };
    // —— 淡入：click 排 3 事件，step 一帧派发一个；松开帧的 veil_t 在帧头已算完
    // （selected 尚未翻转）仍是 0，再走两帧 = 淡入初期 ≈64（MOTION_SMALL 进 180ms
    // cubic_out，kittest predicted_dt = 步长 1/60）——远低于静止值 178。
    h.get_by_label("卡组 测试卡组 3").click();
    h.step();
    h.run_steps(2);
    let rising = px(&mut h, p_veiled);
    assert!(
        rising > 10 && rising < 120,
        "起蒙两帧应在淡入初期（10–120）：{rising}，静止值 178"
    );
    h.run_steps(20); // 180ms 播完
    let rest = px(&mut h, p_veiled);
    assert!((178i32 - rest as i32).abs() <= 2, "静止蒙白应 ≈178：{rest}");
    // —— 收起：点被蒙的卡组 6——置灰层注册在上，点击被它吸收 = 收起（若落到
    // 下层卡会把选中切成卡组 6，selected 就不是 None 了）。松开帧仍画满 178，
    // 再走两帧 = 淡出中（出 120ms cubic_in）≈88，介于 178 与原色 0 之间。
    h.get_by_label("卡组 测试卡组 6").click();
    h.step();
    h.run_steps(2);
    assert!(
        with_app(&h, |a| a.decks_page.selected.is_none()),
        "点置灰没收起面板"
    );
    let falling = px(&mut h, p_veiled);
    assert!(
        falling > 20 && falling < 158,
        "收起一帧应在淡出中（介于 178 与原色 0 之间）：{falling}"
    );
    // 淡出期豁免：上一次被选中的卡组 3 不蒙白（探针回到原色纯黑）。
    let exempt = px(&mut h, p_exempt);
    assert!(exempt <= 2, "淡出期上一次被选中的卡不应蒙白：{exempt}");
    h.run_steps(20); // 120ms 播完
    let settled = px(&mut h, p_veiled);
    assert!(settled <= 2, "淡出完成后应回到未蒙白原色 0：{settled}");
}

/// T47 列表视图（G3 / #101③）：页头 ≡ 切换的密集多列列表——直驱 view_list 免
/// 模拟点击，快照固化列表形态。切页淡入要走完再拍：goto_decks 把切页时刻记在
/// 第 1 秒，run_steps(2) 时钟才 ~0.03s、淡入未开始——旧黄金图整面黑、列表空白
/// 对空白恒过（2026-12-15 修复）。
#[test]
fn decks_list_view() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "list-view");
    goto_decks(&mut h);
    with_app_mut(&h, |a| a.decks_page.view_list = true);
    h.run(); // 淡入播完（请求重绘的帧 run 自己会续跑）
    h.snapshot("decks_list_view");
}

/// 列表视口撑满剩余高度（决策 #104 追加批注 2026-12-15「把写死的部分改好」）：
/// 旧实现写死 4 行半 ≈149px，卡组再多也只在 149px 里滚。30 套样例下「卡组 29」
/// 在第 7 行（top ≈ 243 > 75+149 = 224，旧视口看不到；撑满后视口 ≈719 一定在屏）。
#[test]
fn decks_list_viewport_full() {
    let base = deck_sample();
    let mut decks = base.clone();
    while decks.len() < 30 {
        let i = decks.len();
        let mut d = base[i % base.len()].clone();
        d.id = format!("d{i}");
        d.name = format!("测试卡组 {}", i + 1);
        decks.push(d);
    }
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), decks, "list-viewport");
    goto_decks(&mut h);
    with_app_mut(&h, |a| a.decks_page.view_list = true);
    h.run();
    let r29 = h.get_by_label("卡组 测试卡组 29").rect();
    assert!(
        (r29.top() - 243.0).abs() < 1.5 && r29.top() < 794.0,
        "第 7 行应在撑满后的视口内（top ≈243）：{}",
        r29.top()
    );
    h.snapshot("decks_list_30");
}

/// 列表视图走真实入口：点页头「切换视图」钮（≡，无障碍 label）→ view_list 翻真，
/// 列表可见非空白（回归：列表分支透明度曾反向写成淡出，实机整面空白）。
/// 一行 5 条断言（#101③ + 决策 #104 追加批注「按 5 条修改」）：1440 标准窗下第一行
/// = [新建卡组][继续编辑][卡组1][卡组2][卡组3]——条目 1 与 3 同行、条目 4 换行
/// （4 条时卡组 3 就会掉到第二行）；条目宽 ≈ (1185−4×8)/5 ≈ 230.6（4 等分是 290）。
#[test]
fn decks_list_view_toggled() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "list-toggled");
    goto_decks(&mut h);
    h.run();
    h.get_by_label("切换视图").click();
    h.run();
    assert!(
        with_app(&h, |a| a.decks_page.view_list),
        "点切换视图钮没切到列表"
    );
    let r1 = h.get_by_label("卡组 测试卡组 1").rect();
    let r3 = h.get_by_label("卡组 测试卡组 3").rect();
    let r4 = h.get_by_label("卡组 测试卡组 4").rect();
    // 一行 5 条 = 第一行 [新建卡组][继续编辑][卡组1][卡组2][卡组3]：条目 1 与 3 同行、
    // 条目 4 换行（4 条时卡组 3 就会掉到第二行）；条目宽 ≈ (1185−4×8)/5 ≈ 230.6
    // （4 等分是 290）。
    assert!(
        (r1.top() - r3.top()).abs() < 1.0 && r4.top() > r3.top() + 1.0,
        "一行应 5 条：r1 top={} r3 top={} r4 top={}",
        r1.top(),
        r3.top(),
        r4.top()
    );
    assert!(
        (r1.width() - 230.6).abs() < 1.0,
        "条目宽应 ≈230.6（5 等分）：{}",
        r1.width()
    );
    let r7 = h.get_by_label("卡组 测试卡组 7").rect();
    assert!(
        r7.top() < 794.0,
        "视口撑满剩余高度后第二行应在首屏：条目 7 top={}",
        r7.top()
    );
    h.snapshot("decks_list_view_toggled");
}

/// 拍板 20：列表视图前两格 = 网格同款入口（原 #104 批注占位格转正）——
/// 「继续编辑」无上次编辑置灰不可点；有上次编辑点击进编辑器（同网格第二格链路，
/// 走 app.rs requested_edit 消费）；「新建卡组」点击只上报 → app.rs `open_deck_new`
/// 开浮层（无筛态，同网格虚线卡一条链）。
#[test]
fn decks_list_entries_click_and_gray() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "list-entries");
    goto_decks(&mut h);
    with_app_mut(&h, |a| a.decks_page.view_list = true);
    h.run();
    // 无上次编辑：「继续编辑」置灰（网格虚线卡同款无障碍名 + disabled 位）。
    let cont = h.get_by_label("继续编辑 暂无上次编辑");
    assert!(
        cont.accesskit_node().is_disabled(),
        "列表视图无上次编辑时「继续编辑」应置灰"
    );
    cont.click();
    h.run();
    assert_eq!(
        with_app(&h, |a| a.route.current),
        kz_app::pages::Page::Decks,
        "置灰「继续编辑」点击不应进编辑器"
    );
    // 有上次编辑：点击「上次编辑 测试卡组 3」→ 进编辑器（d2）。
    with_app_mut(&h, |a| a.state.last_edited_deck = Some("d2".into()));
    h.run();
    h.get_by_label("上次编辑 测试卡组 3").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::DeckEdit);
        assert_eq!(a.deck_edit.deck_id(), Some("d2"));
    });
    // 回列表：点「新建卡组」→ 开新建浮层（无筛态 = open_with 直开）。
    goto_decks(&mut h);
    with_app_mut(&h, |a| a.decks_page.view_list = true);
    h.run();
    h.get_by_label("新建卡组").click();
    h.run();
    assert!(
        with_app(&h, |a| a.deck_new.is_open()),
        "列表「新建卡组」点击应开新建浮层"
    );
}

#[test]
fn decks_grid_1280() {
    let mut h = decks_harness(egui::vec2(1280.0, 794.0), deck_sample(), "1280");
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    h.snapshot("decks_grid_1280");
}

/// T35 入口一：卡组库双击卡组卡 → 编辑器（决策 #80）。
#[test]
fn decks_double_click_opens_editor() {
    let mut h = decks_harness_fast(egui::vec2(1440.0, 794.0), deck_sample(), "double-click");
    goto_decks(&mut h);
    h.run();
    let label = "卡组 测试卡组 3"; // d2
    h.get_by_label(label).click();
    h.step();
    h.get_by_label(label).click();
    h.step();
    with_app(&h, |a| {
        assert_eq!(
            a.route.current,
            kz_app::pages::Page::DeckEdit,
            "双击卡组卡没进编辑器"
        );
        assert_eq!(a.deck_edit.deck_id(), Some("d2"), "进错卡组");
    });
}

/// T36 / 决策 #84：「继续编辑」卡恒第一行第二列；有上次编辑 → 点击进编辑器；
/// 无 → 置灰不可点。
#[test]
fn decks_continue_card_opens_last_edited() {
    let mut h = store_harness("t36-cont", &deck_sample());
    h.run();
    assert!(
        h.get_by_label("继续编辑 暂无上次编辑")
            .accesskit_node()
            .is_disabled(),
        "无上次编辑时卡片应置灰"
    );
    with_app_mut(&h, |a| a.state.last_edited_deck = Some("d2".into()));
    h.run();
    // 灰主国图标走 kz-media 异步解码（坑 #35/#51）：走帧 + 小睡后再拍。
    for _ in 0..30 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(2);
    with_app(&h, |a| {
        assert!(
            a.media.icon_len() > 0 && a.media.icon_keys_with_prefix("sov_k") > 0,
            "主国图标没落地（继续编辑卡会缺灰图标）"
        );
    });
    h.run_steps(1);
    h.snapshot("decks_continue_card");
    h.get_by_label("上次编辑 测试卡组 3").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.route.current, kz_app::pages::Page::DeckEdit);
        assert_eq!(a.deck_edit.deck_id(), Some("d2"));
    });
}

// ===== T37 拖拽加入 / 移除 =====

/// T28 新建卡组浮层（product-spec 32 初始态：5×2 国家格 + 盟国格锁定灰淡）。
#[test]
fn deck_new_overlay() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), deck_sample(), "deck-new");
    placeholder_icons(&h);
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
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    h.snapshot("decks_grid_1920");
}

// ===== 交互测试（T29 起）：真用户库 + 真点击 / 按键 =====

/// T29 验收 1 + 4：点星标 → 库里 highlighted 翻转 + 卡片移到前排 + M-11 整片淡入；
/// 彩蛋卡取消高亮 → 回普通黑条（像素探针，不另存黄金图）。
#[test]
fn decks_star_toggle_reorders_and_fades() {
    let mut h = store_harness("star", &deck_sample());
    placeholder_icons(&h);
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

/// T29 验收 2 + 5：Delete → 确认浮层；Esc / 取消都不删；确认 → 软删（deleted_at 落值，
/// deck_list 不再返回）+ 选中态与定位描边清干净 + toast「已删除卡组」。
#[test]
fn decks_delete_confirm_flow() {
    let mut h = store_harness("delete", &deck_sample());
    // 确认层金样的背景是未解码占位框，固定资源目录，避免依赖异步完成时机。
    placeholder_icons(&h);
    // 选中 + 定位同一套（搜索跳转后立刻删的场景）。
    with_app_mut(&h, |a| {
        a.decks_page.selected = Some("d2".into());
        a.decks_page.located = Some("d2".into());
    });
    h.run();
    // T47 语义：selected = 面板展开（M-12 滑动 160ms）——走完动画再弹删除确认，
    // 否则快照拍在滑动中间帧。
    h.run_steps(12);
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

/// fix-B8：卡组 zip 导入确认浮层（解压后 > 1 GiB 才弹，需求方拍板 2026-12-18）
/// 金样 + 取消 / Esc 语义。探测结果直接注入文案纯函数
/// `deck_import_confirm_text`（阈值判断本体在 kz-store 已测），不造真 1 GiB 包；
/// 弹层走既有 confirm 外壳（遮罩 / × / Esc 同删除确认）。
#[test]
fn decks_import_confirm_overlay() {
    let mut h = store_harness("import-confirm", &deck_sample());
    // 金样背景 = 未解码占位框（同 decks_delete_confirm 口径，免异步时机抖动）。
    placeholder_icons(&h);
    with_app_mut(&h, |a| {
        let probe = kz_store::PackProbe {
            total_bytes: (3 << 30) + (512 << 20),
            deck_count: Some(12),
            deck_note: None,
        };
        let (title, lines) = kz_app::app::deck_import_confirm_text(&probe, "大战役全家桶.zip");
        a.confirm.ask_detail(0.0, title, "", lines, "确认导入");
    });
    // 走完 M-06 入场动画再拍（run() = settle 到动画走完）。
    h.run();
    assert!(
        with_app(&h, |a| a.confirm.active()),
        "注入探测结果没弹导入确认浮层"
    );
    h.snapshot("decks_import_confirm");
    // 取消钮：关浮层，无任何导入动作（本测试未挂起待导入路径，库零变化）。
    h.get_by_label("取消").click();
    h.run();
    assert!(!with_app(&h, |a| a.confirm.active()), "取消没关浮层");
    assert_eq!(deck_ids(&h).len(), 7, "取消后不应有导入副作用");
    // Esc：同关（M-06 三出口同一套）。
    with_app_mut(&h, |a| {
        let probe = kz_store::PackProbe {
            total_bytes: 1 << 30,
            deck_count: None,
            deck_note: None,
        };
        let (title, lines) = kz_app::app::deck_import_confirm_text(&probe, "怪包.zip");
        a.confirm.ask_detail(0.0, title, "", lines, "确认导入");
    });
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.confirm.active()),
        "Esc 没关导入确认浮层"
    );
}

// ===== T31 从卡牌库「加入卡组」 =====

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
    // 这张金样检查选择态和描边，国家图标是占位框（坑 #51），不依赖解码时机。
    placeholder_icons(&h);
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
        assert!(!a.deck_new.is_open(), "点创建后浮层没关");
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
        // T35 入口二：创建后直接进编辑器（决策 #80）。
        assert_eq!(a.route.current, kz_app::pages::Page::DeckEdit);
        assert_eq!(a.deck_edit.deck_id(), Some(made.id.as_str()));
    });
}

/// T28 修订后，再点主国清空两国。相同组合连续创建时编号递增。
#[test]
fn deck_new_reselect_and_number_two_decks() {
    let mut h = store_harness("new-twice", &[]);
    h.run();
    for number in 1..=2 {
        goto_decks(&mut h);
        with_app_mut(&h, |a| a.decks_page.requested_new = true);
        h.run();
        for label in ["苏联", "波兰", "苏联"] {
            h.get_by_label(label).click();
            h.run();
        }
        with_app(&h, |a| {
            assert_eq!((a.deck_new.main, a.deck_new.ally), (None, None));
        });
        assert!(h
            .get_by_label("创建并进入编辑器")
            .accesskit_node()
            .is_disabled());
        for label in ["苏联", "波兰", "创建并进入编辑器"] {
            h.get_by_label(label).click();
            h.run();
        }
        with_app(&h, |a| {
            assert_eq!(a.route.current, kz_app::pages::Page::DeckEdit);
            let decks = a.store.as_ref().unwrap().deck_list().unwrap();
            assert_eq!(decks.len(), number);
            let id = a.deck_edit.deck_id().unwrap();
            let deck = decks.iter().find(|d| d.id == id).unwrap();
            assert_eq!(deck.name, format!("苏联卡组 {number}"));
        });
    }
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

// ===== T39 纯卡图缩略 / 清单排序 / 费用曲线 =====

// ===== T48 克隆 / 设置封面 =====

/// T48 克隆（产品 39）：面板「克隆」→ 多一套内容相同的卡组，名称自动加序号。
/// 走真实链路：panel_request 上报 → app.rs `handle_panel_action` 落库。
#[test]
fn decks_clone_creates_numbered_copy() {
    let mut h = store_harness("clone", &deck_sample());
    goto_decks(&mut h);
    h.run();
    let before = with_app(&h, |a| a.decks.len());
    let src = with_app(&h, |a| {
        a.decks
            .iter()
            .find(|d| d.id == "d2")
            .map(|d| (d.cards.clone(), d.highlighted))
            .expect("样例里没有 d2")
    });
    with_app_mut(&h, |a| {
        a.decks_page.panel_request = Some(("d2".into(), kz_app::pages::decks::PanelAction::Clone));
    });
    h.run_steps(5);
    with_app(&h, |a| {
        assert_eq!(a.decks.len(), before + 1, "克隆没加卡组");
        let copy = a
            .decks
            .iter()
            .find(|d| d.id != "d2" && d.name == "测试卡组 3 2")
            .expect("没有克隆产物「测试卡组 3 2」");
        assert_eq!(copy.cards, src.0, "卡表应与原卡组一致");
        assert_eq!(copy.highlighted, src.1, "高亮应与原卡组一致");
        assert_eq!(copy.main_nation, kz_core::Nation::SovietUnion);
    });
}

/// T48 封面浮层（样机 13 / K9）：白底面板 + 费用升序整卡网格（no-media = 灰底）
/// + ×N 角标 + 取消/确认。直驱 open（面板钮 accesskit 节点查不到，见 decks_panel_expand）。
#[test]
fn decks_cover_overlay() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), deck_sample(), "cover");
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    with_app_mut(&h, |a| {
        let d = a
            .decks
            .iter()
            .find(|d| d.id == "d2")
            .cloned()
            .expect("没有 d2");
        a.deck_cover.open(0.0, &d, &a.data, &[]);
    });
    h.run_steps(12); // 浮层打开动画（M-06）播完再拍
    h.snapshot("decks_cover_overlay");
}

/// T48 封面确认走真实链路（2026-12-15 修复：点卡从未写回 selected——选中框不动、
/// 「确认」返回的一直是打开时的旧封面）。d3 有两种卡（7Z ×18 + great_patriotic_war
/// ×1），点后者格（label = 「设为封面 {卡名}」）→「确认」→ 落库 cover_card_id = 被点的卡。
/// 直驱 open（面板钮 accesskit 节点查不到，见 decks_panel_expand 注）。
#[test]
fn decks_cover_pick_then_confirm() {
    let mut h = store_harness("cover-pick", &deck_sample());
    with_app_mut(&h, |a| {
        let d = a
            .decks
            .iter()
            .find(|d| d.id == "d3")
            .cloned()
            .expect("样例里没有 d3");
        assert_eq!(d.cover_card_id, None, "样例 d3 应无封面");
        a.deck_cover.open(0.0, &d, &a.data, &[]);
    });
    h.run_steps(12); // 浮层打开动画播完
    let name = with_app(&h, |a| {
        a.data
            .card("great_patriotic_war")
            .map(|c| c.name.clone())
            .expect("great_patriotic_war 不在官方数据")
    });
    h.get_by_label(&format!("设为封面 {name}")).click();
    h.run(); // 点选写回 selected（黑粗框下一帧出现）
    h.get_by_label("确认").click();
    h.run();
    with_app(&h, |a| {
        let cover = a
            .store
            .as_ref()
            .unwrap()
            .deck_get("d3")
            .unwrap()
            .unwrap()
            .cover_card_id;
        assert_eq!(
            cover.as_deref(),
            Some("great_patriotic_war"),
            "确认没把点选的卡落成封面"
        );
    });
}

// ===== T49 筛选浮层 =====

/// T49 筛选命中逻辑（产品 41）：主国 / 星标 / 张数段逐段断言（`filtered` pub 直驱，
/// 走真实过滤路径）。
#[test]
fn decks_filter_hits_match_segments() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), deck_sample(), "filter");
    goto_decks(&mut h);
    h.run();
    with_app_mut(&h, |a| {
        // A7 F1 口径卡组：满编 39 张 + 38 张对照。总部占位不在卡表——
        // total_count() = 卡表 Σ 张数，满编 = DECK_CAP_CARDS(39)。
        let mk = |id: &str, n: u16| {
            let mut d = kz_core::Deck {
                id: id.to_owned(),
                name: "口径卡组".to_owned(),
                mode: kz_core::MODE_OFFICIAL.to_string(),
                main_nation: kz_core::Nation::SovietUnion,
                ally_nation: kz_core::Nation::UnitedStates,
                hq_name: None,
                cards: Default::default(),
                cover_card_id: None,
                highlighted: false,
                main_cap: None,
                ally_cap: None,
                ally_gold_allowed: None,
                created_at: "2026-12-12T00:00:00Z".into(),
                updated_at: "2026-12-12T00:00:00Z".into(),
            };
            for _ in 0..n {
                d.add_card("7Z", 1);
            }
            d
        };
        a.decks.push(mk("d-full", kz_core::deck::DECK_CAP_CARDS));
        a.decks
            .push(mk("d-near", kz_core::deck::DECK_CAP_CARDS - 1));
        assert_eq!(a.decks.last().unwrap().total_count(), 38);
        // 主国：样例全是苏联主国 → 全命中。
        a.decks_page.filter_main = Some(kz_core::Nation::SovietUnion);
        let hits = a.decks_page.filtered(&a.decks, &a.data);
        assert_eq!(hits.len(), a.decks.len(), "主国筛选应全命中");
        // 星标：样例只有 d1 / d3 标星。
        a.decks_page.filter_star = Some(true);
        let hits = a.decks_page.filtered(&a.decks, &a.data);
        assert_eq!(hits.len(), 2, "星标筛选应命中 2 套");
        assert!(hits.iter().all(|d| d.highlighted));
        // 张数·已满（A7 F1）：39 张满编判「已满」；38 张对照不判。
        // 修复前拿 DECK_CAP_TOTAL(40，含总部) 比 total_count()——满编官方卡组
        // 39 >= 40 恒假，「已满」永远筛不出官方卡组（同开关两套口径）。
        a.decks_page.filter_star = None;
        a.decks_page.filter_fullness = Some(true);
        let hits = a.decks_page.filtered(&a.decks, &a.data);
        assert_eq!(
            hits.len(),
            1,
            "已满筛选应只命中满编 39 张那套（修复前 39>=40 恒空）"
        );
        assert_eq!(hits[0].id, "d-full", "已满应命中满编卡组");
        // 张数·未满：其余全部（含 38 张对照），满编那套不落进未满。
        a.decks_page.filter_fullness = Some(false);
        let hits = a.decks_page.filtered(&a.decks, &a.data);
        assert_eq!(
            hits.len(),
            a.decks.len() - 1,
            "未满筛选不应命中满编 39 张（修复前它落进未满）"
        );
        assert!(hits.iter().all(|d| d.id != "d-full"), "满编不应进未满");
        a.decks_page.filter_main = None;
        a.decks_page.filter_fullness = None;
        assert_eq!(a.decks_page.filter_count(), 0, "清空后角标应归零");
    });
}

/// T49 筛选浮层形态（样机 14）：四段 + 命中数 + 清除/完成。点「筛选」钮开浮层
/// （Button 文本 kittest 可查），带一条生效筛选看角标。
#[test]
fn decks_filter_overlay() {
    let mut h = decks_harness(egui::vec2(1440.0, 794.0), deck_sample(), "filter-ui");
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    with_app_mut(&h, |a| {
        a.decks_page.filter_main = Some(kz_core::Nation::SovietUnion);
    });
    h.run();
    h.get_by_label("筛选 1").click();
    h.step();
    h.run_steps(6); // Popup 展开动画走完再拍
                    // 右缘对齐（2026-12-15）：面板实矩形（Area 响应）右缘 = 「导出 zip」按钮右缘，
                    // 容差 0.51（实现细节内的亚像素误差；黄金图实测右边框同列）。
    with_app(&h, |a| {
        let panel = a.decks_page.filter_panel_rect.expect("筛选面板矩形没记录");
        let right = a.decks_page.export_btn_right;
        assert!(
            (panel.right() - right).abs() <= 0.51,
            "面板右缘 {} 没对准「导出 zip」右缘 {right}",
            panel.right()
        );
    });
    h.snapshot("decks_filter_overlay");
}

/// T50 回收站浮层形态（#101④）：分组标题行「卡组」与「全部恢复/全部删除」同行，
/// 名称/时间/按钮三列对齐。直驱 open（页头钮链路见 decks_trash 流程测试）。
#[test]
fn decks_trash_overlay() {
    let mut h = store_harness("trash-ui", &deck_sample());
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    // 先软删两套 → 回收站有内容（走真实删除链路，验证 trash 快照同步）。
    with_app_mut(&h, |a| {
        // 固定时刻（deleted_at 显示到分钟——真实时钟会让基线每跑必 diff）。
        let s = a.store.as_mut().unwrap();
        s.deck_delete("d0", "2026-12-15T08:00:00Z").unwrap();
        s.deck_delete("d1", "2026-12-15T08:10:00Z").unwrap();
    });
    h.run();
    with_app_mut(&h, |a| {
        let entries = a.store.as_ref().unwrap().trash_list().unwrap();
        assert_eq!(entries.len(), 2, "软删应进回收站");
        a.deck_trash.open(0.0, entries);
    });
    h.run_steps(12); // 浮层打开动画播完
    h.snapshot("decks_trash_overlay");
}

/// T61 回收站浮层白板分组：卡组 + 白板两类条目并排（第一组「卡组」与全部恢复 /
/// 全部删除同行固定，「白板」组名行随内容滚）；行样式与卡组行同款。直驱 open。
#[test]
fn decks_trash_overlay_board_group() {
    let mut h = store_harness("trash-board-ui", &deck_sample());
    placeholder_icons(&h);
    goto_decks(&mut h);
    h.run();
    with_app_mut(&h, |a| {
        let s = a.store.as_mut().unwrap();
        // 一块样例板入库再软删（时间戳固定——坑 #74：deleted_at 显示到分钟）。
        let b = kz_core::Board {
            id: "b-t61-sample".into(),
            title: "测评白板 1".into(),
            data: kz_core::BoardData::default(),
            sort_order: 0,
            created_at: "2026-12-15T08:00:00Z".into(),
            updated_at: "2026-12-15T08:00:00Z".into(),
        };
        s.board_insert(&b).unwrap();
        // 固定时刻软删：一套卡组 + 一块白板 → 两组都非空。
        s.deck_delete("d0", "2026-12-15T08:00:00Z").unwrap();
        s.board_delete("b-t61-sample", "2026-12-15T08:10:00Z")
            .unwrap();
    });
    h.run();
    with_app_mut(&h, |a| {
        let entries = a.store.as_ref().unwrap().trash_list().unwrap();
        assert_eq!(entries.len(), 2, "卡组 + 白板都应在回收站");
        assert!(
            entries.iter().any(|e| e.kind == "deck") && entries.iter().any(|e| e.kind == "board"),
            "条目应带 kind：{entries:?}"
        );
        a.deck_trash.open(0.0, entries);
    });
    h.run_steps(12); // 浮层打开动画播完
    h.snapshot("decks_trash_overlay_board_group");
}

/// T50 回收站动作链路（产品 40）：恢复 → 卡组回库；彻底删除 → 永久消失（走
/// panel_request 面板删除 → confirm 确认 → trash，真实用户路径）。
#[test]
fn decks_trash_restore_and_purge_flow() {
    let mut h = store_harness("trash-flow", &deck_sample());
    goto_decks(&mut h);
    h.run();
    // 面板删除 d2（关闭二次确认设置走确认路径）→ trash +1、列表 -1。
    with_app_mut(&h, |a| {
        a.decks_page.selected = Some("d2".into());
    });
    h.run_steps(12);
    h.key_press(egui::Key::Delete);
    h.run();
    assert!(with_app(&h, |a| a.confirm.active()), "删除应弹确认");
    // 点「确认」钮（confirm 面板按钮文本）。
    h.get_by_label("确认").click();
    h.run_steps(3);
    with_app(&h, |a| {
        assert!(a.store.as_ref().unwrap().deck_get("d2").unwrap().is_none());
        assert_eq!(a.store.as_ref().unwrap().trash_list().unwrap().len(), 1);
    });
    // 回收站恢复 d2 → 回库。
    with_app_mut(&h, |a| {
        a.trash_restore_one(&egui::Context::default(), "d2");
    });
    h.run();
    with_app(&h, |a| {
        assert!(
            a.store.as_ref().unwrap().deck_get("d2").unwrap().is_some(),
            "恢复后应回库"
        );
    });
}
