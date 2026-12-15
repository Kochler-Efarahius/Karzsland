//! T55 · 测评白板画布基础功能测试（真点击 / 真按键，坑 #37/#38 纪律）。
//!
//! 覆盖：产品 65（滚轮缩放 20%–400% 钳制、空格拖动平移）、20%/400% 点选仍准
//! （T53 探针的页面级再锁）、框选 / 拖动 / Delete / Ctrl+Z / Ctrl+Y（产品 71 矩形
//! 对象口径 = 三次加对象撤一个恢复一个）、空库进页自动建板（T54
//! `ensure_default_board` 接线）+ 离页 flush 落库。
//! 快照黄金图在 `tests/snapshots/board.rs`（同一页面、快照口径）。
//!
//! 用户库走 `CARGO_TARGET_TMPDIR` + 纳秒目录名（坑 #75）；harness 步长 1/60
//! （坑 #37）。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use kz_app::app::{build_app_ctx, load_official, App};
use kz_app::pages::Page;
use kz_app::pages::board::tools::Tool;
use kz_app::state::AppState;

type HeldApp = Arc<Mutex<Option<App>>>;

/// 临时库目录守卫（快照 harness.rs TempDbGuard 同款：改名再删，删不掉留给 cargo clean）。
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

fn temp_db(tag: &str) -> (kz_store::Store, Arc<TempDb>) {
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    // 清上次 guard 没删干净的残留（*-dead 无活连接，跨进程可删——坑 #75 先例）。
    if let Ok(entries) = std::fs::read_dir(temp) {
        for entry in entries.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                if name.starts_with("kz-app-board-") && name.ends_with("-dead") {
                    let _ = std::fs::remove_dir_all(temp.join(name));
                }
            }
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let db = temp.join(format!("kz-app-board-{}-{tag}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&db);
    let store = kz_store::Store::open(&db).expect("打开临时用户库");
    (store, Arc::new(TempDb(db)))
}

/// 带临时用户库的白板 harness：步长 1/60、落点直切测评白板页。
fn board_harness(tag: &str) -> Harness<'static, HeldApp> {
    let (store, guard) = temp_db(tag);
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let keep = guard.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(2000)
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
                let _keep = &keep; // 守卫寿命 ≥ harness（Store drop 后才删目录）
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        );
    goto_board(&h, 0.0);
    h
}

/// 切测评白板页（state_mut 直驱——坑 #21 纪律；`at` = 切页时刻，供 M-01 淡入计算）。
fn goto_board(h: &Harness<'static, HeldApp>, at: f64) {
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Board, at);
}

fn with_app<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&App) -> R) -> R {
    let g = h.state().lock().unwrap();
    f(g.as_ref().expect("app"))
}

fn with_app_mut<R>(h: &Harness<'static, HeldApp>, f: impl FnOnce(&mut App) -> R) -> R {
    let mut g = h.state().lock().unwrap();
    f(g.as_mut().expect("app"))
}

/// 矩形对象（Shape rect 口径；pos = 包围盒左上，T54 模型口径）。
fn rect(pos: (f32, f32), size: (f32, f32)) -> kz_core::BoardObject {
    use kz_core::board::{Pt, ShapeObj};
    kz_core::BoardObject::Shape(ShapeObj {
        shape: kz_core::ShapeKind::Rect,
        pos: Pt { x: pos.0, y: pos.1 },
        size: kz_core::board::Size {
            w: size.0,
            h: size.1,
        },
        rotation: 0.0,
        color: kz_core::COLOR_BLACK.to_owned(),
    })
}

/// 三个矩形（互不重叠、间距 > 最大屏幕尺寸，缩放两极互不遮挡）。
fn three_rects() -> Vec<kz_core::BoardObject> {
    vec![
        rect((200.0, 150.0), (160.0, 100.0)),
        rect((820.0, 250.0), (140.0, 50.0)),
        rect((1150.0, 550.0), (100.0, 80.0)),
    ]
}

/// 一个滚轮事件 = 一步（页面读 events 原始事件，探针同款）。
fn wheel(h: &mut Harness<'static, HeldApp>, dy: f32, n: usize) {
    for _ in 0..n {
        h.event(egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
    }
}

fn press_at(h: &mut Harness<'static, HeldApp>, pos: Pos2) {
    h.hover_at(pos);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
}

fn release_at(h: &mut Harness<'static, HeldApp>, pos: Pos2) {
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

fn click_at(h: &mut Harness<'static, HeldApp>, pos: Pos2) {
    press_at(h, pos);
    release_at(h, pos);
}

/// 分步拖动（按下 → 逐步移动；松手由调用方 drop_at）。
fn drag(h: &mut Harness<'static, HeldApp>, from: Pos2, to: Pos2, steps: usize) {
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

fn middle_drag(h: &mut Harness<'static, HeldApp>, from: Pos2, to: Pos2, steps: usize) {
    h.hover_at(from);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos: from,
        button: PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        h.hover_at(from + (to - from) * t);
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn assert_near(what: &str, a: f32, b: f32, tol: f32) {
    assert!(
        near(a, b, tol),
        "{what}: got {a:.4} want {b:.4} (tol {tol})"
    );
}

// ===== 产品 65：滚轮缩放钳制 + 空格 / 中键平移 =====

#[test]
fn zoom_clamps_at_20_and_400_percent() {
    let mut h = board_harness("zoom-clamp");
    h.run();
    let canvas_mid = Pos2::new(700.0, 400.0);

    // 放大到触顶：40 档远超 400% 上限 → 钳 4.0。
    h.hover_at(canvas_mid);
    h.run_steps(1);
    wheel(&mut h, 24.0, 40);
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!(
        (zoom - 4.0).abs() < 1e-4,
        "连续放大应钳在 400%，实测 {zoom}"
    );

    // 缩到触底：80 档 → 钳 0.2。
    wheel(&mut h, -24.0, 80);
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!((zoom - 0.2).abs() < 1e-4, "连续缩小应钳在 20%，实测 {zoom}");
}

#[test]
fn pan_by_middle_drag_and_space_drag() {
    let mut h = board_harness("pan");
    h.run();

    // 中键拖动：pan = 指针位移（1:1 跟手，探针同款断言）。
    middle_drag(&mut h, Pos2::new(700.0, 400.0), Pos2::new(800.0, 450.0), 5);
    let pan = with_app(&h, |a| a.board.view.pan);
    assert_near("中键平移 pan.x", pan.x, 100.0, 0.5);
    assert_near("中键平移 pan.y", pan.y, 50.0, 0.5);

    // 空格按住 + 左键拖动：再叠加 (50,40)。
    h.key_down(egui::Key::Space);
    h.run_steps(1);
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(350.0, 340.0), 5);
    h.drop_at(Pos2::new(350.0, 340.0));
    h.run_steps(1);
    h.key_up(egui::Key::Space);
    h.run_steps(1);
    let pan = with_app(&h, |a| a.board.view.pan);
    assert_near("空格平移 pan.x", pan.x, 150.0, 0.5);
    assert_near("空格平移 pan.y", pan.y, 90.0, 0.5);

    // 普通左键拖空白（无空格）不平移，而是起框选——pan 不再变。
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(360.0, 330.0), 3);
    h.drop_at(Pos2::new(360.0, 330.0));
    h.run_steps(1);
    let pan = with_app(&h, |a| a.board.view.pan);
    assert_near("空白左键拖不平移 x", pan.x, 150.0, 0.5);
    assert_near("空白左键拖不平移 y", pan.y, 90.0, 0.5);
}

/// 缩放绕指针锚点：锚点（对象中心）的画面位置不动。
#[test]
fn zoom_keeps_pointer_anchor() {
    let mut h = board_harness("zoom-anchor");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();
    // A 中心画布 (280,200)；pan=0,zoom=1 → 屏幕 (280,200)。
    let anchor = Pos2::new(280.0, 200.0);
    h.hover_at(anchor);
    h.run_steps(1);
    wheel(&mut h, 24.0, 12);
    let (zoom, a_screen) = with_app(&h, |a| {
        let v = a.board.view;
        (v.zoom, v.to_screen(Pos2::new(280.0, 200.0)))
    });
    assert!(zoom > 3.0, "12 档应接近上限，实测 {zoom}");
    assert_near("锚点 x 不动", a_screen.x, anchor.x, 0.5);
    assert_near("锚点 y 不动", a_screen.y, anchor.y, 0.5);
}

// ===== 20% / 400% 点选仍准（页面级锁，探针结论的回归）=====

#[test]
fn click_select_accurate_at_zoom_extremes() {
    let mut h = board_harness("hit-extremes");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();
    let anchor = Pos2::new(280.0, 200.0); // A 中心（pan=0,zoom=1 时）

    // 放大到 400%：锚点 = A 中心。
    h.hover_at(anchor);
    h.run_steps(1);
    wheel(&mut h, 24.0, 40);
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!((zoom - 4.0).abs() < 1e-4, "应钳在 400%，实测 {zoom}");
    click_at(&mut h, anchor);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "400% 下点 A 中心应只选中 A");

    // 缩到 20%（同一锚点）再点。
    h.hover_at(anchor);
    h.run_steps(1);
    wheel(&mut h, -24.0, 80);
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!((zoom - 0.2).abs() < 1e-4, "应钳在 20%，实测 {zoom}");
    click_at(&mut h, anchor);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "20% 下点 A 中心应只选中 A");

    // 空点清除选中。
    click_at(&mut h, Pos2::new(1250.0, 720.0));
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert!(sel.is_empty(), "点空白应清除选中");
}

// ===== 框选 / 拖动 / Delete / 撤销重做 =====

#[test]
fn marquee_drag_delete_and_undo_redo() {
    let mut h = board_harness("marquee-drag-delete");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();

    // 框选：矩形覆盖三个对象中心（默认视图 pan=0 → 画布坐标即屏幕坐标；
    // T56 起画布左缘 = 200，起点不能落回工具面板区）→ 全选。
    h.hover_at(Pos2::new(220.0, 120.0));
    h.run_steps(1);
    drag(&mut h, Pos2::new(220.0, 120.0), Pos2::new(1260.0, 650.0), 8);
    h.drop_at(Pos2::new(1260.0, 650.0));
    h.run_steps(2);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0, 1, 2], "框选应选中三个对象");

    // 拖动 A（已在多选里）→ 整体移动 (−40,+30)；首次移动才压撤销快照。
    let before = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => (s.pos.x, s.pos.y),
                _ => unreachable!("测试只有矩形"),
            })
            .collect::<Vec<_>>()
    });
    drag(&mut h, Pos2::new(280.0, 200.0), Pos2::new(240.0, 230.0), 4);
    h.drop_at(Pos2::new(240.0, 230.0));
    h.run_steps(2);
    let after = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => (s.pos.x, s.pos.y),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    for (i, ((bx, by), (ax, ay))) in before.iter().zip(&after).enumerate() {
        assert_near(&format!("对象{i} dx"), ax - bx, -40.0, 0.5);
        assert_near(&format!("对象{i} dy"), ay - by, 30.0, 0.5);
    }

    // Delete 删选中 → 空表。
    h.key_press(egui::Key::Delete);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "Delete 应删光选中对象");
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert!(sel.is_empty(), "删除后选中应清空");

    // Ctrl+Z 找回（删除可撤销——任务硬性要求）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "Ctrl+Z 应找回被删的三个对象");
    let after_undo = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => (s.pos.x, s.pos.y),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    for (i, ((bx, by), (ux, uy))) in before.iter().zip(&after_undo).enumerate() {
        // 删除的快照 = 移动后的位置（before → after 已挪 (−40,+30)）。
        assert_near(&format!("撤销后对象{i} x"), ux - bx, -40.0, 0.5);
        assert_near(&format!("撤销后对象{i} y"), uy - by, 30.0, 0.5);
    }

    // 再 Ctrl+Z：撤掉拖动 → 回原始位置。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let after_undo2 = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => (s.pos.x, s.pos.y),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    for (i, ((bx, by), (ux, uy))) in before.iter().zip(&after_undo2).enumerate() {
        assert_near(&format!("二撤对象{i} x"), *bx, *ux, 0.5);
        assert_near(&format!("二撤对象{i} y"), *by, *uy, 0.5);
    }

    // Ctrl+Y ×2：恢复拖动、恢复删除。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Y);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "第一次重做应恢复拖动（3 个对象仍在）");
    let after_redo = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => (s.pos.x, s.pos.y),
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    for (i, ((bx, by), (rx, ry))) in before.iter().zip(&after_redo).enumerate() {
        assert_near(&format!("重做拖动对象{i} x"), rx - bx, -40.0, 0.5);
        assert_near(&format!("重做拖动对象{i} y"), ry - by, 30.0, 0.5);
    }
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Y);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "第二次重做应恢复删除");
}

/// 产品 71（矩形口径）：三次加对象后 Ctrl+Z 撤一个、Ctrl+Y 恢复。
#[test]
fn undo_redo_three_adds() {
    let mut h = board_harness("undo-three-adds");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "加三个矩形");

    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 2, "Ctrl+Z 撤回最后一个");

    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Y);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "Ctrl+Y 恢复");

    // 连撤三次 = 全空；再撤不动（空栈安全）。
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
        h.run();
    }
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "三撤全空");
}

// ===== 空库自动建板 + 离页 flush（T54 接线）=====

#[test]
fn empty_db_creates_default_board_and_flush_on_leave() {
    let mut h = board_harness("empty-db-default");
    h.run();

    // 空库进页 → 自动建「测评白板 1」且已入库。
    let (loaded, title, rows) = with_app(&h, |a| {
        let id = a.board.loaded_id.clone().expect("应自动建板");
        let rows = a
            .store
            .as_ref()
            .unwrap()
            .board_list()
            .expect("读板列表")
            .len();
        (id, a.board.title.clone(), rows)
    });
    assert_eq!(title, "测评白板 1", "默认标题应从 1 起");
    assert_eq!(rows, 1, "库里应恰好一块板");

    // 画一个矩形 → 切走（离页 flush）→ 库里有 1 个对象。
    with_app_mut(&h, |a| {
        a.board.add_object(rect((40.0, 40.0), (120.0, 80.0)))
    });
    // 切页时刻用 1.0（goto_decks 同款：ctx 时钟从此值起算淡入，传未来时刻会
    // 让 fade_alpha 永不到 1、run() 走满 2000 步仍不停——本条实测踩到）。
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Decks, 1.0);
    h.run();
    let (stored, dirty) = with_app(&h, |a| {
        let b = a
            .store
            .as_ref()
            .unwrap()
            .board_get(&loaded)
            .expect("读板")
            .expect("板应在库");
        (b.data.objects.len(), a.board.dirty)
    });
    assert_eq!(stored, 1, "离页应 flush 工作副本落库");
    assert!(!dirty, "落库后 dirty 应清");

    // 切回白板页：从库里重载（1 个对象还在）。
    goto_board(&h, 1.0);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "重进页应从库里读回对象");
    let title2 = with_app(&h, |a| a.board.title.clone());
    assert_eq!(title2, "测评白板 1");
}

// ===== 取证（#[ignore] 显式运行；PNG 落 docs/07-验收/M7-测评白板_board/shots/，
// 已 gitignore 不入库——决策 #51 纪律同 T53 探针）=====
// 运行：cargo nextest run -p kz-app --test board_page t55_shots -- --ignored

fn save(h: &mut Harness<'static, HeldApp>, name: &str) {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-验收/M7-测评白板_board/shots");
    std::fs::create_dir_all(&dir).expect("创建取证目录");
    let img = h.render().expect("kittest 渲染失败");
    img.save(dir.join(name)).expect("PNG 落盘失败");
    eprintln!("[T55] 已保存 {}", dir.join(name).display());
}

#[test]
#[ignore = "T55 取证：显式运行（会写本地 PNG）"]
fn t55_shots() {
    let mut h = board_harness("t55-shots");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();
    save(&mut h, "t55_canvas_overview.png");

    // 选中角标态（B4）。
    click_at(&mut h, Pos2::new(280.0, 200.0));
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "取证前置：点选 A");
    save(&mut h, "t55_selected_handles.png");

    // 400% + 同一点选仍准 + 锚点不动。
    h.hover_at(Pos2::new(280.0, 200.0));
    h.run_steps(1);
    wheel(&mut h, 24.0, 40);
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!(
        (zoom - 4.0).abs() < 1e-4,
        "取证前置：400% 钳制，实测 {zoom}"
    );
    click_at(&mut h, Pos2::new(280.0, 200.0));
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "取证：400% 点选仍准");
    save(&mut h, "t55_zoom400_selected.png");
}

// ===== T56：标签行 / 工具面板 / 着色 / 删除确认 / W 置位 =====
// 对照：产品 64（标签栏六件套 + 工具面板九钮 + 着色）、产品 74（删除按设置确认，
// 软删 + 自动切换）；布局对照 B1 / B2（样机 09）。

/// 点无障碍树里的命名节点（真点击，坑 #37 纪律；kittest 自动 settle）。
fn click_label(h: &mut Harness<'static, HeldApp>, label: &str) {
    h.get_by_label(label).click();
    h.run();
}

/// 断言无障碍树里存在某标签节点。
fn assert_label(h: &mut Harness<'static, HeldApp>, label: &str) {
    h.get_by_label(label);
}

/// 点板标签（Role::Tab 定位——页头板名同文案是普通文本角色，避免重名冲突）。
fn click_tab(h: &mut Harness<'static, HeldApp>, title: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Tab, title)
        .click();
    h.run();
}

/// 断言板标签在树上（同上按 Role::Tab）。
fn assert_tab(h: &mut Harness<'static, HeldApp>, title: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Tab, title);
}

/// 工具钮填充色探针：取左缘内 4px（中点会打在文字字形上——字形是反色）。
fn pixel_at(h: &mut Harness<'static, HeldApp>, label: &str) -> [u8; 4] {
    let r = h.get_by_label(label).rect();
    let img = h.render().expect("渲染当前帧");
    img.get_pixel((r.left() + 4.0) as u32, (r.center().y) as u32).0
}

/// 像素探针容差（wgpu sRGB 往返可能差 1，快照 harness 同口径）。
fn pixel_near(got: [u8; 4], want: [u8; 3]) -> bool {
    got[..3].iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2)
}

/// 产品 64：标签栏六件套（新建 / 重命名 / 删除 / 缩放比例 / 1:1 / 导出 PNG）
/// + 工具面板九钮 + 「着色」钮 + 色板（展开后只黑一格）。
#[test]
fn product64_tab_bar_and_tool_panel_present() {
    let mut h = board_harness("p64-present");
    h.run();

    // 标签：首块板已在树上（Role::Tab，标签 = 板标题）。
    assert_tab(&mut h, "测评白板 1");
    // 标签栏右侧六件套。
    for label in ["新建", "重命名", "删除", "100%", "1:1", "导出 PNG"] {
        assert_label(&mut h, label);
    }
    // 工具面板九钮（B2 顺序）。
    for label in [
        "选择", "导入卡牌", "图片", "文字", "画笔", "橡皮", "直线", "图形", "链接",
    ] {
        assert_label(&mut h, label);
    }
    // 着色钮（收起态）→ 点开 → 色板只黑一格。
    assert!(h.query_by_label("着色").is_some(), "着色钮应在树上");
    click_label(&mut h, "着色");
    assert_label(&mut h, "黑色");

    // 导出 PNG 占位 = enabled=false（置灰，T60 接）。
    let export_disabled = h
        .get_by_label("导出 PNG")
        .accesskit_node()
        .is_disabled();
    assert!(export_disabled, "导出 PNG 本任务应置灰");

    // 缩放比例与状态一致（放大后文本变化——真缩放驱动）。
    h.hover_at(Pos2::new(700.0, 400.0));
    h.run_steps(1);
    wheel(&mut h, 24.0, 1);
    h.run();
    let zoom = with_app(&h, |a| a.board.view.zoom);
    assert!(zoom > 1.0, "滚轮应放大，实测 {zoom}");
    assert_label(&mut h, "110%"); // 1.0 × WHEEL_FACTOR(1.1)
}

/// 新建板：点「新建」→ 第二标签出现且选中、库 2 行、默认标题「测评白板 2」、
/// sort_order 接尾 max+1。
#[test]
fn board_new_creates_tab_and_persists() {
    let mut h = board_harness("t56-new");
    h.run();
    click_label(&mut h, "新建");

    let (old_id, new_id, title, rows, sort) = with_app(&h, |a| {
        let list = a.store.as_ref().unwrap().board_list().expect("读板列表");
        let old = list.first().expect("旧板应在").clone();
        let new = list.last().expect("新板应在").clone();
        (
            old.id.clone(),
            a.board.loaded_id.clone().expect("应已切到新板"),
            a.board.title.clone(),
            list.len(),
            (old.sort_order, new.sort_order),
        )
    });
    assert_ne!(old_id, new_id, "应切到新板");
    assert_eq!(title, "测评白板 2", "默认标题应接「测评白板 N」规则");
    assert_eq!(rows, 2, "库里应有两块板");
    assert_eq!(sort, (0, 1), "新建板 sort_order 应 = max+1");

    // 第二标签在树上且可点回（标签文本 = 新板标题）。
    assert_tab(&mut h, "测评白板 2");
    click_tab(&mut h, "测评白板 1");
    let back = with_app(&h, |a| a.board.title.clone());
    assert_eq!(back, "测评白板 1", "点旧标签应切回");
}

/// 重命名：浮层下划线输入 → 确认 → 标签文本变、落库（产品 52 同路径风格）。
#[test]
fn board_rename_modal_updates_tab_and_db() {
    let mut h = board_harness("t56-rename");
    h.run();
    click_label(&mut h, "重命名");

    // 浮层输入框（预填当前标题）→ 整值替换 → 确认。
    // egui 0.38 的 TextEdit 不吃键盘 Ctrl+A 全选；读屏同款整值写入走
    // accesskit SetValue（egui builder.rs accesskit_set_text_request 同路径）。
    let id = with_app(&h, |a| a.board.loaded_id.clone().expect("板已载入"));
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "白板名称")
        .set_text_value_accesskit("苏美对局复盘");
    h.run_steps(3);
    click_label(&mut h, "确认");

    let (title, db_title) = with_app(&h, |a| {
        let t = a.store.as_ref().unwrap().board_get(&id).expect("读板");
        (a.board.title.clone(), t.map(|b| b.title))
    });
    assert_eq!(title, "苏美对局复盘", "标签标题应更新");
    assert_eq!(db_title.as_deref(), Some("苏美对局复盘"), "应落库");
    assert_tab(&mut h, "苏美对局复盘");
}

/// 产品 74（确认开 = 默认）：点「删除」→ 确认浮层 → 确认 → 软删 + 自动切到剩余板；
/// 全删光兜底重建。
#[test]
fn board_delete_with_confirm_then_all_deleted_fallback() {
    let mut h = board_harness("t56-del-confirm");
    h.run();
    click_label(&mut h, "新建"); // 板 2，当前选中板 2
    let current = with_app(&h, |a| a.board.loaded_id.clone().expect("板 2"));

    click_label(&mut h, "删除");
    // 确认浮层在树上（题「删除白板」是画师文本不入树，钮「确认删除」在）。
    click_label(&mut h, "确认删除");

    let (gone, rows, title) = with_app(&h, |a| {
        let list = a.store.as_ref().unwrap().board_list().expect("读板列表");
        (
            a.store
                .as_ref()
                .unwrap()
                .board_get(&current)
                .expect("读被删板")
                .is_none(),
            list.len(),
            a.board.title.clone(),
        )
    });
    assert!(gone, "被删板应查不到（软删行不出列表/详情）");
    assert_eq!(rows, 1, "活动板应剩一块");
    assert_eq!(title, "测评白板 1", "应自动切到剩余第一块");

    // 全删光 → ensure_default_board 兜底重建（T54 规则：默认标题只数活动板，
    // 软删的不参与 → 回到「测评白板 1」）。
    click_label(&mut h, "删除");
    click_label(&mut h, "确认删除");
    let (rows, title) = with_app(&h, |a| {
        let list = a.store.as_ref().unwrap().board_list().expect("读板列表");
        (list.len(), a.board.title.clone())
    });
    assert_eq!(rows, 1, "兜底应重建一块");
    assert_eq!(title, "测评白板 1", "兜底标题按活动板重算");
}

/// 产品 74（确认关）：CONFIRM_DELETE_BOARD=false 时点「删除」直接软删，无浮层。
#[test]
fn board_delete_without_confirm_when_setting_off() {
    let mut h = board_harness("t56-del-off");
    h.run();
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .setting_set(kz_core::settings::keys::CONFIRM_DELETE_BOARD, "false")
            .expect("写设置");
    });
    h.run();
    click_label(&mut h, "新建"); // 当前在板 2
    let current = with_app(&h, |a| a.board.loaded_id.clone().expect("板 2"));

    click_label(&mut h, "删除");

    let (gone, rows, title) = with_app(&h, |a| {
        let list = a.store.as_ref().unwrap().board_list().expect("读板列表");
        (
            a.store
                .as_ref()
                .unwrap()
                .board_get(&current)
                .expect("读被删板")
                .is_none(),
            list.len(),
            a.board.title.clone(),
        )
    });
    assert!(gone, "关闭确认时应直接软删");
    assert_eq!(rows, 1, "活动板应剩一块");
    assert_eq!(title, "测评白板 1", "应自动切回板 1");
    // 确认浮层不应出现过：树上没有「确认删除」。
    assert!(
        h.query_by_label("确认删除").is_none(),
        "关闭确认键后不应弹确认浮层"
    );
}

/// 切标签自动 flush 工作副本：板 2 画矩形 → 点板 1 → 板 2 改动已在库。
#[test]
fn tab_switch_flushes_working_copy() {
    let mut h = board_harness("t56-switch-flush");
    h.run();
    click_label(&mut h, "新建"); // 到板 2
    with_app_mut(&h, |a| a.board.add_object(rect((40.0, 40.0), (120.0, 80.0))));
    h.run();
    let b2 = with_app(&h, |a| a.board.loaded_id.clone().expect("板 2"));
    click_tab(&mut h, "测评白板 1");
    let n = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .board_get(&b2)
            .expect("读板 2")
            .expect("板 2 应在库")
            .data
            .objects
            .len()
    });
    assert_eq!(n, 1, "切标签前应 flush 板 2 的工作副本");
}

/// 工具切换：点「画笔」→ 状态切 + 黑底高亮；「选择」恢复；非选择工具画布按下
/// 无对象行为（分派骨架）；着色展开只黑一格、点击置 brush_color。
#[test]
fn tool_switch_highlight_and_dispatch_skeleton() {
    let mut h = board_harness("t56-tools");
    h.run();
    with_app_mut(&h, |a| {
        a.board.add_object(rect((200.0, 150.0), (160.0, 100.0)));
    });
    h.run();

    // 画笔：状态切 + 黑底（当前工具高亮，B2）。
    click_label(&mut h, "画笔");
    let tool = with_app(&h, |a| a.board.tool);
    assert_eq!(tool, Tool::Pen, "点画笔应切到画笔工具");
    assert!(pixel_near(pixel_at(&mut h, "画笔"), [0, 0, 0]), "当前工具应黑底");
    assert!(
        pixel_near(pixel_at(&mut h, "选择"), [255, 255, 255]),
        "选择应恢复白底"
    );

    // 分派骨架：画笔工具下点画布 → 不选中、不起框、不拖动（T58 再接行为）。
    click_at(&mut h, Pos2::new(280.0, 200.0)); // 矩形中心（选择工具下会选中）
    let (sel, n) = with_app(&h, |a| (a.board.selected.clone(), a.board.data.objects.len()));
    assert!(sel.is_empty(), "非选择工具画布按下不应选中对象");
    assert_eq!(n, 1, "对象不应被改动");

    // 切回选择：同一位置点选恢复。
    click_label(&mut h, "选择");
    let tool = with_app(&h, |a| a.board.tool);
    assert_eq!(tool, Tool::Select, "点选择应切回");
    assert!(pixel_near(pixel_at(&mut h, "画笔"), [255, 255, 255]), "画笔应回白底");
    click_at(&mut h, Pos2::new(280.0, 200.0));
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "选择工具点选应恢复");

    // 着色：展开 → 只黑一格；点击置 brush_color（决策 #105 当前只黑）。
    click_label(&mut h, "着色");
    assert_label(&mut h, "黑色");
    with_app_mut(&h, |a| a.board.brush_color = "#FFFFFF".to_owned());
    h.run();
    click_label(&mut h, "黑色");
    let brush = with_app(&h, |a| a.board.brush_color.clone());
    assert_eq!(brush, kz_core::COLOR_BLACK, "点黑格应置当前着色");
}

/// 快捷键 W：置位 want_new_note（坑 #61 本任务只验置位点；消费点随 T57）。
#[test]
fn w_key_sets_want_new_note() {
    let mut h = board_harness("t56-w-note");
    h.run();
    assert!(
        !with_app(&h, |a| a.board.want_new_note),
        "未按键不应置位"
    );
    h.key_press(egui::Key::W);
    h.run();
    assert!(
        with_app(&h, |a| a.board.want_new_note),
        "W 应置位新建便签标志"
    );
}

// ===== T56 取证（样机 09 并排用）=====

#[test]
#[ignore = "T56 取证：显式运行（会写本地 PNG）"]
fn t56_shots() {
    let mut h = board_harness("t56-shots");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();
    save(&mut h, "t56_tabbar_tools_canvas.png");

    // 工具面板形态：画笔选中 + 着色展开。
    click_label(&mut h, "画笔");
    click_label(&mut h, "着色");
    save(&mut h, "t56_tools_pen_color_open.png");

    // 重命名浮层形态。
    click_label(&mut h, "重命名");
    h.run();
    save(&mut h, "t56_rename_modal.png");
    // 关掉浮层（点取消）。
    click_label(&mut h, "取消");
}
