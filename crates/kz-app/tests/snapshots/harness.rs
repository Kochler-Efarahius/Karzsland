//! 快照测试公共件（C8 拆分）：harness 构造统一走 `harness_with`，外加交互小工具与样例卡组。
//!
//! 测试文件按页面分组：cards / home / decks / editor；本模块同时把测试依赖 re-export，
//! 各文件只需 `use crate::harness::*;`。

pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::sync::{Arc, Mutex};

pub(crate) use egui_kittest::kittest::{NodeT, Queryable};
pub(crate) use egui_kittest::{Harness, SnapshotOptions};
pub(crate) use kz_app::app::{build_app_ctx, load_official, App};
pub(crate) use kz_app::pages::cards::{CardMode, CardView};
pub(crate) use kz_app::state::AppState;
pub(crate) use kz_core::{Nation, OfficialData, Rarity};

/// 测试侧 App 句柄：with_context_setup 构造、build_ui_state 闭包每帧取用。
pub(crate) type HeldApp = Arc<Mutex<Option<App>>>;

/// 快照落点锚死 crate 内（cwd 相对路径会被 workspace 根劫走）。
pub(crate) fn opts() -> SnapshotOptions {
    SnapshotOptions::new()
        .output_path(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"))
}

/// 临时库目录守卫（E 轮）。目录用 `CARGO_TARGET_TMPDIR`（target/tmp/）而非系统
/// `%TEMP%`——残留本来拖垮过 `Store::open`（补记八十五/八十七）；guard 在 harness
/// drop 时尽力即时删，SQLite 句柄未释放时 rename/删除失败也只留在 target/tmp，
/// `cargo clean` 一并清掉，不再积累在系统临时目录。挂在 [`harness_with`] 的
/// `keep_alive` 上：闭包持有 Arc，harness drop → 闭包 drop → guard drop。
/// 先改名再删；改名产物（`*-dead`）无活连接，由下一次 [`store_harness`] 开头清。
pub(crate) struct TempDbGuard(pub(crate) PathBuf);

impl Drop for TempDbGuard {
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

/// 统一 harness 构造（C8：原 decks / editor / fast / images / store 五份副本合一）。
/// `decks = Some(..)` 覆盖 App 卡组缓存；`None` 保留既有（store_harness 走库加载）。
/// `step_dt = Some(..)` 同时放大步数上限（动效 / toast 需要跑满）。
/// `keep_alive = Some(..)` 把 Drop guard 的寿命绑进 harness（临时库目录清理用）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn harness_with(
    size: egui::Vec2,
    data: OfficialData,
    state: AppState,
    decks: Option<Vec<kz_core::Deck>>,
    media_dir: Option<PathBuf>,
    step_dt: Option<f32>,
    store: Option<kz_store::Store>,
    keep_alive: Option<Arc<TempDbGuard>>,
) -> Harness<'static, HeldApp> {
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let mut builder = Harness::builder().with_size(size);
    if let Some(dt) = step_dt {
        builder = builder.with_step_dt(dt).with_max_steps(2000);
    }
    builder
        .with_context_setup(move |ctx| {
            let mut app = build_app_ctx(ctx, data, false, media_dir, state, store);
            if let Some(decks) = decks {
                app.decks = decks;
            }
            *setup_holder.lock().unwrap() = Some(app);
        })
        .build_ui_state(
            move |ui, app: &mut HeldApp| {
                let _keep_alive = &keep_alive; // guard 寿命 ≥ harness（见 TempDbGuard）
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        )
}

/// 无 eframe harness 构造：App 在 harness 自建 ctx 上构造（[App::ui] 与实机同源）。
pub(crate) fn harness(
    size: egui::Vec2,
    data: OfficialData,
    state: AppState,
    img_dir: Option<PathBuf>,
) -> Harness<'static, HeldApp> {
    harness_with(
        size,
        data,
        state,
        Some(Vec::new()),
        img_dir,
        None,
        None,
        None,
    )
}

/// 1440×794 标准窗（T96 并排核验口径）+ 真数据 + 免预热 + 卡图指向空路径（瓦片全
/// 灰底：headless 下卡图异步加载时序不定会让基线抖动，灰底 = 确定性布局骨架）。
/// 高度 794 = 实机初始视口（#55④ 工作区钳制：993 物理 ÷ 1.25 ≈ 794.4，快照取 794；
/// 2026-12-13 修复后口径，旧 824 = bug 期「屏高 −40」值作废）。
/// T22 起手造 AppState（last_page = cards 锁落点；测试不碰真实 state.json——
/// bin 侧启动落点随用户上次退出页变化，快照必须确定性）。
pub(crate) fn harness_1440() -> Harness<'static, HeldApp> {
    harness_with(
        egui::vec2(1440.0, 794.0),
        load_official().expect("测试加载官方数据失败"),
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(Vec::new()),
        Some(PathBuf::from(".kittest-no-media")),
        None,
        None,
        None,
    )
}

pub(crate) fn decks_harness(
    size: egui::Vec2,
    decks: Vec<kz_core::Deck>,
    tag: &str,
) -> Harness<'static, HeldApp> {
    let _ = tag;
    harness_with(
        size,
        load_official().expect("官方数据加载失败"),
        AppState::default(),
        Some(decks),
        Some(PathBuf::from(".kittest-no-media")),
        None,
        None,
        None,
    )
}

/// 编辑器快照专用：启动落点 = 卡牌库（不吃首页 6 张大图的 icon worker 队列——
/// 否则国家图标排在首页图后面，快照只拍到虚线空框）。卡组缓存直接注入。
pub(crate) fn editor_harness(
    size: egui::Vec2,
    decks: Vec<kz_core::Deck>,
    tag: &str,
) -> Harness<'static, HeldApp> {
    let _ = tag;
    harness_with(
        size,
        load_official().expect("官方数据加载失败"),
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(decks),
        Some(PathBuf::from(".kittest-no-media")),
        None,
        None,
        None,
    )
}

/// 双击测试专用：步长 1/60（默认 0.25s 会让两次点击超出 egui 的 0.3s 双击窗）。
pub(crate) fn decks_harness_fast(
    size: egui::Vec2,
    decks: Vec<kz_core::Deck>,
    tag: &str,
) -> Harness<'static, HeldApp> {
    let _ = tag;
    harness_with(
        size,
        load_official().expect("官方数据加载失败"),
        AppState::default(),
        Some(decks),
        Some(PathBuf::from(".kittest-no-media")),
        Some(1.0 / 60.0),
        None,
        None,
    )
}

/// T39 快照专用：真实卡图（决策 #100：源 = data/cards.zip 容器，由 img_dir 兄弟路径推导；
/// 目录本体已退役，CardSource 容器命中解码）——art 通道要能真解码出缩略。
pub(crate) fn editor_harness_images(
    size: egui::Vec2,
    decks: Vec<kz_core::Deck>,
    snapshot: &'static str,
) -> (Harness<'static, HeldApp>, String) {
    let root = kz_app::app::data_root();
    let mut data = load_official().expect("官方数据加载失败");
    // #52 排除 cards.zip。干净检出仍跑完整交互、解码和像素比对，使用独立金样。
    let (media, name) = if root.join("cards.zip").is_file()
        && std::env::var_os("KARZS_TEST_PLACEHOLDER").is_none()
    {
        (root.join("卡牌图片_images"), snapshot.to_owned())
    } else {
        for card in &mut data.cards {
            "placeholder.jpg".clone_into(&mut card.image_rel);
        }
        (root.join("diy-assets"), format!("{snapshot}_placeholder"))
    };
    let harness = harness_with(
        size,
        data,
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(decks),
        Some(media),
        None,
        None,
        None,
    );
    (harness, name)
}

/// 带临时用户库的 harness：星标 / 删除 / 加入卡组要验证落库，快照用的 store=None 走不到
/// 写路径。步长 1/60、步数上限放大——M-11 淡入 300ms、toast 3.4s，kittest 默认
/// 「每步 0.25s × 最多 4 步」既拍不到中间帧也 settle 不了。落点直接是卡组库页。
/// 临时库按（进程号, 标签）定名、开库前先清上次残留；断言失败会留下目录，下次同标签
/// 测试启动时清掉。
pub(crate) fn store_harness(tag: &str, decks: &[kz_core::Deck]) -> Harness<'static, HeldApp> {
    let temp = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    // 清 guard 改名后没删干净的残留（*-dead 无活连接，跨进程可删——E 轮）。
    if let Ok(entries) = std::fs::read_dir(temp) {
        for entry in entries.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                if name.starts_with("kz-app-test-") && name.ends_with("-dead") {
                    let _ = std::fs::remove_dir_all(temp.join(name));
                }
            }
        }
    }
    // 目录名带纳秒：pid 跨进程复用 + 上个进程 guard 清理失败的正常名残留，会让
    // 本进程 open 到旧库 → 固定 id 样例 insert 撞 UNIQUE（坑 #45 族新变体，实测）。
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let db = temp.join(format!("kz-app-test-{}-{tag}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&db);
    let mut store = kz_store::Store::open(&db).expect("打开临时用户库");
    for d in decks {
        store.deck_insert(d).expect("写入样例卡组");
    }
    let mut h = harness_with(
        egui::vec2(1440.0, 794.0),
        load_official().expect("官方数据加载失败"),
        AppState::default(),
        None,
        Some(PathBuf::from(".kittest-no-media")),
        Some(1.0 / 60.0),
        Some(store),
        Some(Arc::new(TempDbGuard(db))),
    );
    goto_decks(&mut h);
    h
}

/// T27 卡组库快照：空态（只新建虚线卡）+ 7 套网格（1280 / 1920 两宽——
/// 任务卡验收「窄卡信息条不溢出」的截图证据即快照基线）。
/// 样例覆盖信息条三态：普通黑条（多数）/ 金条高亮（i==1）/ 苏联国旗彩蛋（i==3，
/// 高亮 + 卡表含 great_patriotic_war 1 张 = 决策 #69 触发口径）。
pub(crate) fn deck_sample() -> Vec<kz_core::Deck> {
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

/// 切卡组库页（state_mut 直驱——坑 #21 纪律：不走模拟输入；先例 = 320 行离页驱逐测试）。
pub(crate) fn goto_decks(h: &mut Harness<'static, HeldApp>) {
    {
        let mut g = h.state_mut().lock().unwrap();
        g.as_mut()
            .expect("with_context_setup 未构造 App")
            .route
            .switch_to(kz_app::pages::Page::Decks, 1.0);
    }
}

pub(crate) fn goto_deck_edit(h: &mut Harness<'static, HeldApp>, id: &str) {
    with_app_mut(h, |a| {
        a.deck_edit.open(id);
        a.route.switch_to(kz_app::pages::Page::DeckEdit, 0.0);
    });
}

/// 按住分步移动（T34 探针同款；每步一帧）。
pub(crate) fn drag_gesture(
    h: &mut Harness<'static, HeldApp>,
    from: egui::Pos2,
    to: egui::Pos2,
    steps: usize,
) {
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(2);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        h.hover_at(from + (to - from) * t);
        h.run_steps(1);
    }
}

/// 等自动保存防抖（T38：800ms；步长 1/60 → 走 50 帧）。
pub(crate) fn settle_autosave(h: &mut Harness<'static, HeldApp>) {
    h.run_steps(50);
}

pub(crate) fn stored_count(h: &Harness<'static, HeldApp>, deck_id: &str, card_id: &str) -> u8 {
    with_app(h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .deck_get(deck_id)
            .unwrap()
            .unwrap()
            .card_count(card_id)
    })
}

/// 测试内直驱 App（读）。
pub(crate) fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

/// 测试内直驱 App（写）。句柄是 `Arc<Mutex<_>>`，`state().lock()` 就能改，不必 `&mut h`。
pub(crate) fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
}

/// 当前卡组缓存的 id 序（断言重排结果）。
pub(crate) fn deck_ids(h: &Harness<'static, HeldApp>) -> Vec<String> {
    with_app(h, |a| a.decks.iter().map(|d| d.id.clone()).collect())
}

/// 按 Delete（卡组库页：删选中的卡组）并跑到画面稳定。
pub(crate) fn press_delete(h: &mut Harness<'static, HeldApp>) {
    h.key_press(egui::Key::Delete);
    h.run();
}

/// 卡组卡信息条内一点的像素。星标 rect 反推：条顶下 12、距卡右缘 3——高亮★
/// （右对齐留 6px）与左起文字都盖不到。
pub(crate) fn bar_pixel(h: &mut Harness<'static, HeldApp>, star: egui::Rect) -> [u8; 4] {
    let img = h.render().expect("渲染当前帧");
    img.get_pixel((star.max.x - 1.0) as u32, (star.max.y - 10.0) as u32)
        .0
}

/// 像素探针容差（wgpu sRGB 往返可能差 1）。
pub(crate) fn near(got: [u8; 4], want: [u8; 3]) -> bool {
    got[..3].iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2)
}

/// 加入卡组测试的两套卡组：苏美（能收苏联卡）、英日（收不了）。
pub(crate) fn join_sample() -> Vec<kz_core::Deck> {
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
pub(crate) fn soviet_iron_for_join(data: &kz_core::OfficialData) -> String {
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

/// kz-media 单 worker 不受 kittest 图片等待管辖（坑 #35）：走帧 + 小睡等 art 缩略落地。
/// 源图解码 debug 下每张几十毫秒、且排在候选瓦片之后——最多等 3s。
pub(crate) fn wait_art(h: &mut Harness<'static, HeldApp>, min: usize) {
    for _ in 0..600 {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(10));
        // 清单 art 与候选卡走不同解码队列。两者都就绪才可对照真图金样。
        if with_app(h, |a| {
            a.media.art_len() >= min && a.media.grid_pending() == 0
        }) {
            break;
        }
    }
    h.run_steps(2);
}
