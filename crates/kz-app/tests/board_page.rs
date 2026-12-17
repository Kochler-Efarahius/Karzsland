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
use kz_app::pages::board::tools::Tool;
use kz_app::pages::Page;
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
    board_harness_steps(tag, 2000)
}

/// 同上，`max_steps` 可调（M-15 开态断言用小预算：try_run 提前撞顶省时长）。
fn board_harness_steps(tag: &str, max_steps: usize) -> Harness<'static, HeldApp> {
    let (store, guard) = temp_db(tag);
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let keep = guard.clone();
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(max_steps as u64)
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

/// 三个矩形（互不重叠、间距 > 最大屏幕尺寸，缩放两极互不遮挡）。T56r 三栏化后
/// 画布右缘 = 1179（右栏 253 + gap），C 左移保证中心仍在画布内（框选可达）。
fn three_rects() -> Vec<kz_core::BoardObject> {
    vec![
        rect((200.0, 150.0), (160.0, 100.0)),
        rect((820.0, 250.0), (140.0, 50.0)),
        rect((1050.0, 550.0), (100.0, 80.0)),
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

    // 空点清除选中（T56r 画布右缘 = 1179，空点取画布内安全点）。
    click_at(&mut h, Pos2::new(700.0, 600.0));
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

    // 框选：矩形覆盖三个对象中心（默认视图 pan=0 → 画布坐标即屏幕坐标，
    // 两端都取画布内安全点）→ 全选。
    h.hover_at(Pos2::new(275.0, 130.0));
    h.run_steps(1);
    drag(&mut h, Pos2::new(275.0, 130.0), Pos2::new(1150.0, 650.0), 8);
    h.drop_at(Pos2::new(1150.0, 650.0));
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

/// 框选口径 = 相交即选中（R1-③，旧版 Fabric selectionFullyContained=false）：
/// 框只压住对象一角（对象中心不在框内）也应选中；零面积框（空点点击不拖动）
/// 不选物（按下沿已清空选中，松手不回填）。
#[test]
fn marquee_selects_by_intersection() {
    let mut h = board_harness("marquee-intersection");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();

    // A = (200,150,160,100)（中心 280,200）。框 (305,240)→(280,230) 起点在 A 外
    // （x>300 按下沿落空），终框 [280,305]×[230,240] 只压住 A 的右下窄条
    //（交叠区 x[280,300]×y[230,240]），中心 y=200 在框外 → 相交口径下 A 入选；
    // B（x∈[820,960]）与 C 无交叠 → 不选。
    h.hover_at(Pos2::new(305.0, 240.0));
    h.run_steps(1);
    drag(&mut h, Pos2::new(305.0, 240.0), Pos2::new(280.0, 230.0), 4);
    h.drop_at(Pos2::new(280.0, 230.0));
    h.run_steps(2);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "只压一角也应选中 A（相交即选中）");

    // 零面积框：点直线包围盒空角（不在线段容差内 → 按下沿落空起框）不拖动松手
    // → 不应误选该直线（旧版 Fabric 零面积选区不选物同口径）。坐标取画布内
    //（T56r 画布 x ≥ 220）。
    with_app_mut(&h, |a| {
        a.board.data.objects.clear();
        a.board.selected.clear();
        a.board
            .add_object(kz_core::BoardObject::Line(kz_core::board::LineObj {
                p1: kz_core::board::Pt { x: 240.0, y: 200.0 },
                p2: kz_core::board::Pt { x: 440.0, y: 500.0 },
                ..kz_core::board::LineObj::default()
            }));
    });
    h.run();
    // (290,480) 在包围盒 [240,440]×[200,500] 内、远离线段（远超命中容差）。
    click_at(&mut h, Pos2::new(290.0, 480.0));
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert!(
        sel.is_empty(),
        "零面积框（空点点击）不应按相交口径误选，实测 {sel:?}"
    );

    // 对照：一维拖动（横向拉一条线框压过直线包围盒）→ 相交选中。
    drag(&mut h, Pos2::new(290.0, 480.0), Pos2::new(430.0, 480.0), 4);
    h.drop_at(Pos2::new(430.0, 480.0));
    h.run_steps(2);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "横向一维框压过包围盒应按相交选中直线");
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

/// A6 审计 F1：离页 flush 落库失败（他连接 BEGIN EXCLUSIVE → board_update BUSY）
/// → 不重置白板会话（工作副本保留待重试），解锁后按防抖节奏重试落库成功。
#[test]
fn leave_flush_failure_keeps_board_session_then_retries() {
    let mut h = board_harness("leave-flush-fail");
    h.run();
    // 注入保存失败：另开一条 SQLite 连接 BEGIN EXCLUSIVE，board_update BUSY。
    let db = with_app(&h, |a| {
        a.store.as_ref().expect("store").db_path().to_path_buf()
    });
    let guard = kz_store::Store::open(&db).expect("开第二连接");
    guard.conn().execute("BEGIN EXCLUSIVE", []).expect("锁库");

    with_app_mut(&h, |a| {
        a.board.add_object(rect((40.0, 40.0), (120.0, 80.0)))
    });
    // 切页时刻用 1.0（empty_db 同款：避免淡入不到 1 让 settle 跑满）。
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Decks, 1.0);
    h.run_steps(2); // 切页后首帧 = 离页 flush 尝试 → BUSY 失败
    let (loaded, dirty) = with_app(&h, |a| (a.board.loaded_id.clone(), a.board.dirty));
    let id = loaded.expect("保存失败不应重置白板会话（A6 F1）");
    assert!(dirty, "dirty 应保留待重试");
    let stored = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .board_get(&id)
            .expect("读板")
            .expect("板应在库")
            .data
            .objects
            .len()
    });
    assert_eq!(stored, 0, "失败不该落库");

    // 解锁 → retry_save_later 排的到点帧重试 → 落库成功 + 会话重置。
    guard.conn().execute("COMMIT", []).expect("解锁");
    h.run_steps(60); // ≥800ms 防抖
    let (dirty, session, stored) = with_app(&h, |a| {
        let stored = a
            .store
            .as_ref()
            .unwrap()
            .board_get(&id)
            .expect("读板")
            .expect("板应在库")
            .data
            .objects
            .len();
        (a.board.dirty, a.board.loaded_id.clone(), stored)
    });
    assert!(!dirty, "解锁后重试应落库清 dirty");
    assert!(session.is_none(), "落库成功后白板会话应重置");
    assert_eq!(stored, 1, "重试应把对象落库");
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

/// 原始事件点击树上节点（定步数不 settle）——M-15 链接视图开着时
/// 页面自持重绘，settle 类点击（click_label / Node::click 内部 run）会撞
/// max_steps 直接 panic，动画态下的点击必须走本入口。
fn click_label_raw(h: &mut Harness<'static, HeldApp>, label: &str) {
    let c = h.get_by_label(label).rect().center();
    click_at(h, c);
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
    img.get_pixel((r.left() + 4.0) as u32, (r.center().y) as u32)
        .0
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
    // 工具面板（T56r 旧版形态：两组 + 删除选中动作钮 + 撤销/前进 + 底部长钮）。
    for label in [
        "↶ 撤销",
        "↷ 前进",
        "选择",
        "导入卡牌",
        "导入图片",
        "删除选中",
        "文字",
        "画笔",
        "橡皮擦",
        "直线",
        "基本图形",
        "链接",
        "＋ 便签",
        "白板导出 PNG",
        "橡皮擦只擦除画笔、文字、直线与基本图形；便签与图片不会被擦除。",
    ] {
        assert_label(&mut h, label);
    }
    // 着色钮（收起态）→ 点开 → 色板只黑一格。
    assert!(h.query_by_label("着色").is_some(), "着色钮应在树上");
    click_label(&mut h, "着色");
    assert_label(&mut h, "黑色");

    // 导出 PNG（T60 转正）：载板即可点（enabled）。
    let export_disabled = h.get_by_label("导出 PNG").accesskit_node().is_disabled();
    assert!(!export_disabled, "导出 PNG T60 起应可点（载板态）");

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
    with_app_mut(&h, |a| {
        a.board.add_object(rect((40.0, 40.0), (120.0, 80.0)))
    });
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
    assert!(
        pixel_near(pixel_at(&mut h, "画笔"), [0, 0, 0]),
        "当前工具应黑底"
    );
    assert!(
        pixel_near(pixel_at(&mut h, "选择"), [255, 255, 255]),
        "选择应恢复白底"
    );

    // 分派骨架：画笔工具下点画布 → 不选中、不起框、不拖动（T58 再接行为）。
    click_at(&mut h, Pos2::new(280.0, 200.0)); // 矩形中心（选择工具下会选中）
    let (sel, n) = with_app(&h, |a| {
        (a.board.selected.clone(), a.board.data.objects.len())
    });
    assert!(sel.is_empty(), "非选择工具画布按下不应选中对象");
    assert_eq!(n, 1, "对象不应被改动");

    // 切回选择：同一位置点选恢复。
    click_label(&mut h, "选择");
    let tool = with_app(&h, |a| a.board.tool);
    assert_eq!(tool, Tool::Select, "点选择应切回");
    assert!(
        pixel_near(pixel_at(&mut h, "画笔"), [255, 255, 255]),
        "画笔应回白底"
    );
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

/// 快捷键 W：置位 want_new_note → T57 便签弹窗消费（坑 #61 三点收口：置位 /
/// 消费 / 清除全链真实效果 = 弹窗打开 + 标志已 take 清除）。
#[test]
fn w_key_sets_want_new_note() {
    let mut h = board_harness("t56-w-note");
    h.run();
    assert!(!with_app(&h, |a| a.board.want_new_note), "未按键不应置位");
    h.key_press(egui::Key::W);
    h.run();
    let (flag, content_open) = {
        let open = h.query_by_label("便签内容").is_some();
        let flag = with_app(&h, |a| a.board.want_new_note);
        (flag, open)
    };
    assert!(!flag, "W 置位后应被便签弹窗消费（take 清除）");
    assert!(content_open, "W 应打开「添加便签」弹窗");
    // 关掉浮层（Esc = 旧版关闭路径），避免影响后续断言。
    h.key_press(egui::Key::Escape);
    h.run();
}

// ===== T58：画笔 / 文字 / 直线 / 图形 / 橡皮 =====
// 对照：产品 69（橡皮只擦笔迹/文字/线/图形，便签与图片保留）；交互参数全部
// 照旧版 boards.js（笔宽 4、直线 <8px 误触、图形宽高 <8 / 圆 r<4 误触、橡皮
// 半径默认 20 可调 5–80、文字/直线/图形一次性工具用后回选择）。

/// 画笔：按住拖动 → Draw 对象入板（画布绝对坐标点列、色黑、宽 4、点数合理），
/// 工具保持画笔（旧版画笔不切回选择）。
#[test]
fn pen_drag_draws_stroke_object() {
    let mut h = board_harness("t58-pen");
    h.run();
    click_label(&mut h, "画笔");

    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(420.0, 360.0), 8);
    h.drop_at(Pos2::new(420.0, 360.0));
    h.run_steps(2);

    let (n, draw, tool) = with_app(&h, |a| {
        let d = a.board.data.objects.first().map(|o| match o {
            kz_core::BoardObject::Draw(d) => d.clone(),
            _ => panic!("唯一对象应为笔迹"),
        });
        (a.board.data.objects.len(), d, a.board.tool)
    });
    assert_eq!(n, 1, "一笔 = 一个笔迹对象");
    let draw = draw.expect("笔迹应存在");
    assert_eq!(draw.color, kz_core::COLOR_BLACK, "颜色取当前着色（黑）");
    assert!((draw.stroke_width - 4.0).abs() < 1e-4, "笔宽 = 旧版固定 4");
    assert!(
        draw.points.len() >= 3 && draw.points.len() <= 64,
        "按移动距离采样：点数应合理，实测 {}",
        draw.points.len()
    );
    let (x0, y0) = (draw.points[0].x, draw.points[0].y);
    let last = draw.points.last().expect("非空点列");
    assert!(
        near(x0, 300.0, 1.0) && near(y0, 300.0, 1.0),
        "起点 = 按下点"
    );
    assert!(
        near(last.x, 420.0, 4.0) && near(last.y, 360.0, 4.0),
        "终点 ≈ 松手点，实测 ({:.1},{:.1})",
        last.x,
        last.y
    );
    assert_eq!(tool, Tool::Pen, "画笔用后保持画笔（旧版不切回选择）");
}

/// 撤销栈联动：画一笔撤一笔（一笔 = 一条撤销）。
#[test]
fn pen_stroke_undo_removes_one_stroke() {
    let mut h = board_harness("t58-pen-undo");
    h.run();
    click_label(&mut h, "画笔");
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(360.0, 330.0), 5);
    h.drop_at(Pos2::new(360.0, 330.0));
    h.run_steps(2);
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "一笔入板");

    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "Ctrl+Z 应撤掉整笔");
}

/// 文字：点画布就地创建 TextObj（占位文案「双击编辑文字」= 旧版）+ 就地编辑浮层
/// 聚焦；输入后点画布别处 = 提交；对象创建（含输入）= 一条撤销。
#[test]
fn text_click_creates_and_edits_in_place() {
    let mut h = board_harness("t58-text");
    h.run();
    click_label(&mut h, "文字");
    click_at(&mut h, Pos2::new(400.0, 300.0));
    h.run_steps(2);

    let (tool, kind, content, pos, edit_open) = with_app(&h, |a| {
        let kind = matches!(
            a.board.data.objects.first(),
            Some(kz_core::BoardObject::Text(_))
        );
        let content = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Text(t)) => t.content.clone(),
            _ => String::new(),
        };
        let pos = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Text(t)) => (t.pos.x, t.pos.y),
            _ => (f32::NAN, f32::NAN),
        };
        (
            a.board.tool,
            kind,
            content,
            pos,
            a.board.inter.text_edit.is_some(),
        )
    });
    assert_eq!(tool, Tool::Select, "旧版 createText：用后立即回选择");
    assert!(kind, "点画布应创建 Text 对象");
    assert_eq!(content, "双击编辑文字", "占位文案 = 旧版默认");
    assert!(
        near(pos.0, 400.0, 0.5) && near(pos.1, 300.0, 0.5),
        "文字落点 = 点击处，实测 {pos:?}"
    );
    assert!(edit_open, "创建后应处于就地编辑");
    assert_label(&mut h, "文字内容");

    // 输入（accesskit SetValue，编辑器重命名同路径）→ 点画布别处收编辑。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "文字内容")
        .set_text_value_accesskit("场面优势明显");
    h.run_steps(3);
    click_at(&mut h, Pos2::new(500.0, 420.0));
    h.run_steps(2);
    let (content, edit_open) = with_app(&h, |a| {
        let content = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Text(t)) => t.content.clone(),
            _ => String::new(),
        };
        (content, a.board.inter.text_edit.is_some())
    });
    assert_eq!(content, "场面优势明显", "编辑内容应实时写进对象");
    assert!(!edit_open, "点画布别处应收编辑");
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "文字留在板上（旧版同义）");

    // 创建 + 编辑 = 一条撤销（快照在创建前压）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "Ctrl+Z 应撤掉整次文字创建");
}

/// 直线：拖出两点（宽 3、色黑、几何 = 两端点）；<8px 误触丢弃；用后回选择。
#[test]
fn line_drag_out_geometry_and_misfire_threshold() {
    let mut h = board_harness("t58-line");
    h.run();
    click_label(&mut h, "直线");
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(380.0, 340.0), 4);
    h.drop_at(Pos2::new(380.0, 340.0));
    h.run_steps(2);

    let (line, tool) = with_app(&h, |a| {
        let l = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Line(l)) => l.clone(),
            _ => panic!("对象应为直线"),
        };
        (l, a.board.tool)
    });
    assert_eq!(with_app(&h, |a| a.board.data.objects.len()), 1);
    assert!(
        near(line.p1.x, 300.0, 0.5) && near(line.p1.y, 300.0, 0.5),
        "p1 = 起点"
    );
    assert!(
        near(line.p2.x, 380.0, 0.5) && near(line.p2.y, 340.0, 0.5),
        "p2 = 终点"
    );
    assert!((line.stroke_width - 3.0).abs() < 1e-4, "线宽 = 旧版 3");
    assert_eq!(line.color, kz_core::COLOR_BLACK, "颜色取当前着色");
    assert_eq!(tool, Tool::Select, "直线一次性：用后回选择");

    // 误触：<8px 拖出不入板（旧版 finishShape 阈值）。
    click_label(&mut h, "直线");
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(305.0, 303.0), 3);
    h.drop_at(Pos2::new(305.0, 303.0));
    h.run_steps(2);
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "5.83px 拖出应视为误触丢弃");
}

/// 图形：矩形 / 三角形 / 圆形拖出（包围盒 = min 角 + 绝对宽高；圆 = r×2 正方形）；
/// 误触阈值（宽高 <8 / 圆 r<4）；图形面板三键切形状。
#[test]
fn shape_drag_rect_triangle_circle_and_threshold() {
    let mut h = board_harness("t58-shape");
    h.run();
    // 图形面板三键随工具出现（旧版 shapePanel 同口径）。
    click_label(&mut h, "基本图形");
    assert_label(&mut h, "矩形");
    assert_label(&mut h, "三角形");
    assert_label(&mut h, "圆形");

    // 矩形（默认形状）：拖 (500,300)→(560,360)。
    drag(&mut h, Pos2::new(500.0, 300.0), Pos2::new(560.0, 360.0), 4);
    h.drop_at(Pos2::new(560.0, 360.0));
    h.run_steps(2);
    let (kind, pos, size, tool) = with_app(&h, |a| match a.board.data.objects.last() {
        Some(kz_core::BoardObject::Shape(s)) => (
            s.shape,
            (s.pos.x, s.pos.y),
            (s.size.w, s.size.h),
            a.board.tool,
        ),
        _ => panic!("对象应为图形"),
    });
    assert_eq!(kind, kz_core::ShapeKind::Rect);
    assert!(
        near(pos.0, 500.0, 0.5) && near(pos.1, 300.0, 0.5),
        "pos = min 角"
    );
    assert!(
        near(size.0, 60.0, 0.5) && near(size.1, 60.0, 0.5),
        "size = 拖出绝对宽高"
    );
    assert_eq!(tool, Tool::Select, "图形一次性：用后回选择");

    // 三角形：点三键 → 拖 (500,400)→(550,440)。
    click_label(&mut h, "基本图形");
    click_label(&mut h, "三角形");
    drag(&mut h, Pos2::new(500.0, 400.0), Pos2::new(550.0, 440.0), 4);
    h.drop_at(Pos2::new(550.0, 440.0));
    h.run_steps(2);
    let (kind, pos, size) = with_app(&h, |a| match a.board.data.objects.last() {
        Some(kz_core::BoardObject::Shape(s)) => (s.shape, (s.pos.x, s.pos.y), (s.size.w, s.size.h)),
        _ => panic!("对象应为图形"),
    });
    assert_eq!(kind, kz_core::ShapeKind::Triangle);
    assert!(near(pos.0, 500.0, 0.5) && near(pos.1, 400.0, 0.5));
    assert!(near(size.0, 50.0, 0.5) && near(size.1, 40.0, 0.5));

    // 圆形：r = max(|w|,|h|)/2、size = r×2 正方形、pos = min 角（旧版 updateShape）。
    click_label(&mut h, "基本图形");
    click_label(&mut h, "圆形");
    drag(&mut h, Pos2::new(500.0, 500.0), Pos2::new(540.0, 530.0), 4);
    h.drop_at(Pos2::new(540.0, 530.0));
    h.run_steps(2);
    let (kind, pos, size, color) = with_app(&h, |a| match a.board.data.objects.last() {
        Some(kz_core::BoardObject::Shape(s)) => (
            s.shape,
            (s.pos.x, s.pos.y),
            (s.size.w, s.size.h),
            s.color.clone(),
        ),
        _ => panic!("对象应为图形"),
    });
    assert_eq!(kind, kz_core::ShapeKind::Circle);
    assert!(near(pos.0, 500.0, 0.5) && near(pos.1, 500.0, 0.5));
    assert!(
        near(size.0, 40.0, 0.5) && near(size.1, 40.0, 0.5),
        "圆 = r(20)×2 正方形，实测 {size:?}"
    );
    assert_eq!(color, kz_core::COLOR_BLACK, "描边色取当前着色");

    // 误触：矩形 <8×<8 拖出不入板。
    click_label(&mut h, "基本图形");
    click_label(&mut h, "矩形");
    drag(&mut h, Pos2::new(300.0, 300.0), Pos2::new(306.0, 303.0), 3);
    h.drop_at(Pos2::new(306.0, 303.0));
    h.run_steps(2);
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "6×3px 拖出应视为误触丢弃");
}

/// 产品 69：板上六类对象（Note + Image + Draw + Text + Line + Shape），橡皮划过
/// → 四类被擦，便签与图片保留。
#[test]
fn product69_eraser_only_removes_draw_text_line_shape() {
    let mut h = board_harness("t58-eraser-p69");
    h.run();
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        // 可擦四类（同一条横带 y≈300，橡皮拖动路径穿过）。
        a.board.add_object(kz_core::BoardObject::Draw(DrawObj {
            points: vec![
                Pt { x: 280.0, y: 300.0 },
                Pt { x: 315.0, y: 300.0 },
                Pt { x: 350.0, y: 300.0 },
            ],
            ..DrawObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Text(TextObj {
            content: "标记".to_owned(),
            pos: Pt { x: 400.0, y: 290.0 },
            ..TextObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Line(LineObj {
            p1: Pt { x: 700.0, y: 280.0 },
            p2: Pt { x: 760.0, y: 320.0 },
            ..LineObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 820.0, y: 280.0 },
            size: Size { w: 100.0, h: 80.0 },
            ..ShapeObj::default()
        }));
        // 不可擦两类（错开拖动带）。
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_p69".to_owned(),
            pos: Pt { x: 250.0, y: 480.0 },
            ..NoteObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Image(ImageObj {
            sha256: "p69".to_owned(),
            pos: Pt { x: 700.0, y: 480.0 },
            size: Size { w: 320.0, h: 240.0 },
            ..ImageObj::default()
        }));
    });
    h.run();
    click_label(&mut h, "橡皮擦");
    let radius = with_app(&h, |a| a.board.eraser_radius);
    assert!((radius - 20.0).abs() < 1e-4, "橡皮半径默认 20（旧版）");
    assert!(
        h.query_by_label_contains("橡皮擦半径").is_some(),
        "橡皮工具应带半径面板（旧版 eraserPanel）"
    );

    // 拖动路径 y=300 横穿四类（含点击式的按下即擦）。
    drag(&mut h, Pos2::new(260.0, 300.0), Pos2::new(930.0, 300.0), 12);
    h.drop_at(Pos2::new(930.0, 300.0));
    h.run_steps(2);

    let kinds = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Note(_) => "note",
                kz_core::BoardObject::Image(_) => "image",
                kz_core::BoardObject::Draw(_) => "draw",
                kz_core::BoardObject::Text(_) => "text",
                kz_core::BoardObject::Line(_) => "line",
                kz_core::BoardObject::Shape(_) => "shape",
                kz_core::BoardObject::Card(_) => "card",
                kz_core::BoardObject::Link(_) => "link",
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(
        kinds,
        vec!["note", "image"],
        "产品 69：只擦笔迹/文字/线/图形，便签与图片保留，实测 {kinds:?}"
    );
    eprintln!("[产品69] 橡皮划过后剩余对象: {kinds:?}（预期只剩 note + image）");
}

/// 橡皮 = 一次拖动合并一条撤销：擦一段 → Ctrl+Z 找回；再撤不动（无多余撤销步）。
#[test]
fn eraser_undo_restores_in_one_step() {
    let mut h = board_harness("t58-eraser-undo");
    h.run();
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 300.0, y: 300.0 },
            size: Size { w: 120.0, h: 80.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_undo".to_owned(),
            pos: Pt { x: 600.0, y: 300.0 },
            ..NoteObj::default()
        }));
    });
    h.run();
    click_label(&mut h, "橡皮擦");
    drag(&mut h, Pos2::new(320.0, 340.0), Pos2::new(400.0, 340.0), 4);
    h.drop_at(Pos2::new(400.0, 340.0));
    h.run_steps(2);
    let kinds = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(kinds, 1, "擦掉图形只剩便签");
    let kind = with_app(&h, |a| {
        matches!(
            a.board.data.objects.first(),
            Some(kz_core::BoardObject::Note(_))
        )
    });
    assert!(kind, "剩下的应是便签");

    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 2, "Ctrl+Z 一次应找回被擦图形");

    // 第二次 Ctrl+Z 撤的是「便签的添加」（注入时 add_object 各占一条，栈 LIFO），
    // 恰好证明擦除本身只占一条撤销：整段拖动的删除一撤全回，不多占一步。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "再撤一步应回到「加便签之前」（只剩图形）");
    let kind = with_app(&h, |a| {
        matches!(
            a.board.data.objects.first(),
            Some(kz_core::BoardObject::Shape(_))
        )
    });
    assert!(kind, "该条剩图形");
}

/// 橡皮半径门控命中：默认 20 擦不到（点到 AABB 边 30px），半径 40 擦得到。
#[test]
fn eraser_radius_gates_hit() {
    let mut h = board_harness("t58-eraser-radius");
    h.run();
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 500.0, y: 300.0 },
            size: Size { w: 100.0, h: 100.0 },
            ..ShapeObj::default()
        }));
    });
    h.run();
    click_label(&mut h, "橡皮擦");
    // (550,270) 距 AABB 顶边 30px > 默认半径 20 → 不擦。
    click_at(&mut h, Pos2::new(550.0, 270.0));
    h.run_steps(2);
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "30px 距离超出默认半径 20，不应擦到");

    // 半径调到 40 → 同一点擦掉（面板值驱动；滑杆 UI 在 p69 用例里验存在）。
    with_app_mut(&h, |a| a.board.eraser_radius = 40.0);
    h.run();
    click_at(&mut h, Pos2::new(550.0, 270.0));
    h.run_steps(2);
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "半径 40 应擦到（30px ≤ 40px）");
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

// ===== T58 取证（#[ignore] 显式运行；PNG 落 docs/07-验收/M7-测评白板_board/shots/，
// 已 gitignore 不入库——决策 #51 纪律同 T55/T56）=====
// 运行：cargo nextest run -p kz-app --test board_page t58_shots -- --ignored

#[test]
#[ignore = "T58 取证：显式运行（会写本地 PNG）"]
fn t58_shots() {
    use kz_core::board::*;

    let mut h = board_harness("t58-shots");
    h.run();

    // 五工具落板形态：笔迹 + 直线 + 三种图形 + 文字。
    with_app_mut(&h, |a| {
        a.board.add_object(kz_core::BoardObject::Draw(DrawObj {
            points: vec![
                Pt { x: 240.0, y: 560.0 },
                Pt { x: 300.0, y: 520.0 },
                Pt { x: 360.0, y: 545.0 },
                Pt { x: 420.0, y: 510.0 },
                Pt { x: 480.0, y: 545.0 },
            ],
            ..DrawObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Line(LineObj {
            p1: Pt { x: 520.0, y: 620.0 },
            p2: Pt { x: 700.0, y: 500.0 },
            ..LineObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 240.0, y: 180.0 },
            size: Size { w: 120.0, h: 90.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Triangle,
            pos: Pt { x: 430.0, y: 190.0 },
            size: Size { w: 120.0, h: 100.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Circle,
            pos: Pt { x: 620.0, y: 200.0 },
            size: Size { w: 110.0, h: 110.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Text(TextObj {
            content: "组合有解".to_owned(),
            pos: Pt { x: 260.0, y: 340.0 },
            ..TextObj::default()
        }));
    });
    h.run();
    save(&mut h, "t58_forms_canvas.png");

    // 橡皮工具 + 半径面板形态（旧版 eraserPanel：5–80px 默认 20）。
    click_label(&mut h, "橡皮擦");
    save(&mut h, "t58_eraser_panel.png");

    // 产品 69 场景：四类可擦 + 便签 / 图片，橡皮划过前后。
    let mut h = board_harness("t58-shots-p69");
    h.run();
    with_app_mut(&h, |a| {
        a.board.add_object(kz_core::BoardObject::Draw(DrawObj {
            points: vec![
                Pt { x: 280.0, y: 300.0 },
                Pt { x: 315.0, y: 300.0 },
                Pt { x: 350.0, y: 300.0 },
            ],
            ..DrawObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Text(TextObj {
            content: "标记".to_owned(),
            pos: Pt { x: 400.0, y: 290.0 },
            ..TextObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Line(LineObj {
            p1: Pt { x: 700.0, y: 280.0 },
            p2: Pt { x: 760.0, y: 320.0 },
            ..LineObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 820.0, y: 280.0 },
            size: Size { w: 100.0, h: 80.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_p69".to_owned(),
            pos: Pt { x: 250.0, y: 480.0 },
            ..NoteObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Image(ImageObj {
            sha256: "p69".to_owned(),
            pos: Pt { x: 700.0, y: 480.0 },
            size: Size { w: 320.0, h: 240.0 },
            ..ImageObj::default()
        }));
    });
    h.run();
    click_label(&mut h, "橡皮擦");
    save(&mut h, "t58_product69_before.png");
    drag(&mut h, Pos2::new(260.0, 300.0), Pos2::new(930.0, 300.0), 12);
    h.drop_at(Pos2::new(930.0, 300.0));
    h.run_steps(2);
    let kinds = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Note(_) => "note",
                kz_core::BoardObject::Image(_) => "image",
                kz_core::BoardObject::Draw(_) => "draw",
                kz_core::BoardObject::Text(_) => "text",
                kz_core::BoardObject::Line(_) => "line",
                kz_core::BoardObject::Shape(_) => "shape",
                kz_core::BoardObject::Card(_) => "card",
                kz_core::BoardObject::Link(_) => "link",
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(kinds, vec!["note", "image"], "取证前置：产品 69 擦除结果");
    save(&mut h, "t58_product69_after.png");
}

// ===== T57：卡牌、便签、链接 =====
// 对照：产品 67（便签弹窗字段 + 实时预览 + 确认入板 + 整体移动缩放）、产品 68
// （点两便签成链 + 链接视图加粗虚线流动 + 其它内容变淡）、M-15（循环动效唯一
// 处：开 = 持续重绘自持，关 / 切页 = 回静止零重绘）；交互参数全部照旧版
// boards.js（openNoteModal / pickLinkNote / createLink / applyLinkView / Fabric
// mtr 旋转柄与角柄缩放）。

/// 便签对象（注入用；note_id 指定便于链接端点断言）。
fn note(id: &str, pos: (f32, f32)) -> kz_core::BoardObject {
    use kz_core::board::{NoteObj, Pt, Size};
    kz_core::BoardObject::Note(NoteObj {
        note_id: id.to_owned(),
        pos: Pt { x: pos.0, y: pos.1 },
        size: Size { w: 240.0, h: 160.0 },
        ..NoteObj::default()
    })
}

/// 卡牌对象（注入用；尺寸 = T54 口径 220 × 卡面实比 416:585）。
fn card(card_id: &str, pos: (f32, f32)) -> kz_core::BoardObject {
    use kz_core::board::{CardObj, Pt, Size};
    kz_core::BoardObject::Card(CardObj {
        card_id: card_id.to_owned(),
        pos: Pt { x: pos.0, y: pos.1 },
        size: Size {
            w: 220.0,
            h: 220.0 * kz_app::widgets::card_tile::IMG_RATIO,
        },
        ..CardObj::default()
    })
}

/// 便签中心屏幕坐标（默认视图 pan=0 zoom=1 → 画布坐标即屏幕坐标）。
fn note_center(pos: (f32, f32)) -> Pos2 {
    Pos2::new(pos.0 + 120.0, pos.1 + 80.0)
}

/// 产品 67 全流程：便签工具点画布 → 弹窗（内容 / 宽高 / 内衬色 / 框线色齐）→
/// 实时预览跟随（像素探针）→ 确认入板（字段逐一对上）。
#[test]
fn product67_note_modal_full_flow() {
    let mut h = board_harness("t57-note-modal");
    h.run();

    // T56r：面板「＋ 便签」长钮（旧版底部长钮同入口）→ 弹窗直接打开
    //（字段全部在无障碍树）。
    click_label(&mut h, "＋ 便签");
    for label in ["便签内容", "便签宽度", "便签高度"] {
        h.get_by_role_and_label(egui::accesskit::Role::TextInput, label);
    }
    // 内衬 / 框线色板（旧版 6 + 11 选一）都在树上。
    assert_label(&mut h, "内衬 #F3D9A4"); // 旧版默认 = NOTE_COLORS[1]
    assert_label(&mut h, "橙色"); // 框线色板第一格

    // 改字段（accesskit 整值写入）→ 换内衬 / 框线色。
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签内容")
        .set_text_value_accesskit("先手抢场面对");
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签宽度")
        .set_text_value_accesskit("300");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签高度")
        .set_text_value_accesskit("200");
    h.run_steps(2);
    click_label(&mut h, "内衬 #D9E6D3");
    click_label(&mut h, "深蓝");
    h.run_steps(2);

    // 实时预览（右侧预览盒 = 内衬底色，产品 67「右侧实时预览」）：
    // 面板 780×430 居中 1440×794 → left 330 / top 182；预览盒 = (784, 262) 300×200，
    // 填充 = #D9E6D3（远离文字区取左上角内一点）。
    let img = h.render().expect("渲染弹窗帧");
    let px = img.get_pixel(792, 270).0;
    assert!(
        pixel_near(px, [0xD9, 0xE6, 0xD3]),
        "预览盒填充应实时跟随内衬色，实测 {px:?}"
    );

    // 确认 → 便签入板，字段逐一对上（含旧版落点 = 视口中心口径）。
    click_label(&mut h, "确定");
    h.run_steps(2);
    let (obj, n) = with_app(&h, |a| {
        (
            a.board.data.objects.first().cloned(),
            a.board.data.objects.len(),
        )
    });
    assert_eq!(n, 1, "确认后应恰好一个对象");
    let note = match obj {
        Some(kz_core::BoardObject::Note(o)) => o,
        other => panic!("对象应为便签，实测 {other:?}"),
    };
    assert_eq!(note.content, "先手抢场面对");
    assert!(
        (note.size.w - 300.0).abs() < 1e-4 && (note.size.h - 200.0).abs() < 1e-4,
        "宽高 = 输入值（300×200），实测 {:?}",
        note.size
    );
    assert_eq!(note.fill, "#D9E6D3", "内衬色 = 弹窗所选");
    assert_eq!(note.frame_color, "#1E3A8A", "框线色 = 弹窗所选（深蓝）");
    // 落点 = 画布视口中心 − 半宽高（第一张错位 0）：取当前画布中心。
    let cx = note.pos.x + 150.0;
    let cy = note.pos.y + 100.0;
    assert_near(
        "便签中心 x",
        cx,
        with_app(&h, |a| a.board.canvas_viewport.center().x),
        0.5,
    );
    assert!(cy > 150.0 && cy < 700.0, "便签中心 y 应在画布内，实测 {cy}");
    assert!(note.note_id.starts_with("n_"), "note_id = 链接端点身份");

    // 浮层已关（长钮口径：工具态不变——本路径不切工具）。
    assert!(h.query_by_label("便签内容").is_none(), "确认后浮层应关闭");
    assert_eq!(with_app(&h, |a| a.board.tool), Tool::Select);
}

/// 产品 67 移动 / 缩放：拖便签整体位移（T55 拖动口径）；选中后拖右下角柄 =
/// 对角锚定缩放（旧版 Fabric 角柄）。
#[test]
fn product67_note_move_and_corner_resize() {
    let mut h = board_harness("t57-note-resize");
    h.run();
    with_app_mut(&h, |a| a.board.add_object(note("n_mv", (300.0, 200.0))));
    h.run();

    // 整体移动：拖中心 → pos 随动。
    drag(
        &mut h,
        note_center((300.0, 200.0)),
        Pos2::new(520.0, 300.0),
        4,
    );
    h.drop_at(Pos2::new(520.0, 300.0));
    h.run_steps(2);
    let pos = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Note(o)) => (o.pos.x, o.pos.y),
        _ => panic!("便签应在"),
    });
    assert_near("移动后 x", pos.0, 400.0, 0.5);
    assert_near("移动后 y", pos.1, 220.0, 0.5);

    // 角柄缩放：点选（新位置中心 (520,300)）→ 拖右下角柄 (640,380) → (730,440)。
    // 对角锚点 = 左上角 (400,220)：新宽 = 730−400 = 330、新高 = 440−220 = 220。
    click_at(&mut h, Pos2::new(520.0, 300.0));
    h.run_steps(1);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "点选应选中便签（角标 = 缩放柄载体）");
    drag(&mut h, Pos2::new(640.0, 380.0), Pos2::new(730.0, 440.0), 4);
    h.drop_at(Pos2::new(730.0, 440.0));
    h.run_steps(2);
    let (pos, size) = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Note(o)) => ((o.pos.x, o.pos.y), (o.size.w, o.size.h)),
        _ => panic!("便签应在"),
    });
    assert_near("缩放锚点 x 不动", pos.0, 400.0, 0.5);
    assert_near("缩放锚点 y 不动", pos.1, 220.0, 0.5);
    assert_near("缩放后宽", size.0, 330.0, 0.6);
    assert_near("缩放后高", size.1, 220.0, 0.6);

    // 缩放 = 一条撤销（整段一次 Ctrl+Z 全回）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let size = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Note(o)) => (o.size.w, o.size.h),
        _ => panic!("便签应在"),
    });
    assert_near("撤销恢复宽", size.0, 240.0, 0.5);
    assert_near("撤销恢复高", size.1, 160.0, 0.5);
}

/// 产品 68 链接流程（旧版 pickLinkNote / createLink）：点 A → toast 引导；点 B →
/// 成链（端点 id 正确、默认单向）；同便签 = 警告不成链；「双向链接」勾选后成链
/// 双向。
#[test]
fn product68_link_flow_and_bidirectional() {
    let mut h = board_harness("t57-link-flow");
    h.run();
    let a_pos = (250.0, 150.0);
    let b_pos = (700.0, 400.0);
    with_app_mut(&h, |a| {
        a.board.add_object(note("n_a", a_pos));
        a.board.add_object(note("n_b", b_pos));
    });
    h.run();

    // 链接工具 + 子面板（旧版 linkPanel 双向链接勾选框）。
    click_label(&mut h, "链接");
    assert_label(&mut h, "双向链接");
    let (bi, tool) = with_app(&h, |a| (a.board.bidirectional, a.board.tool));
    assert!(!bi, "双向默认关（旧版 state.bidirectional=false）");
    assert_eq!(tool, Tool::Link);

    // 同便签：起点后点自己 → 警告、不成链、起点保持。
    click_at(&mut h, note_center(a_pos));
    h.run_steps(2);
    let (start, toast_text) = with_app(&h, |a| {
        (
            a.board.link_start.clone(),
            a.toast.last_text().map(str::to_owned),
        )
    });
    assert_eq!(
        toast_text.as_deref(),
        Some("请选择终点便签"),
        "旧版引导 toast"
    );
    assert_eq!(start.as_deref(), Some("n_a"));
    click_at(&mut h, note_center(a_pos));
    h.run_steps(2);
    let (n, warn) = with_app(&h, |a| {
        (
            a.board.data.objects.len(),
            a.toast.last_text().map(str::to_owned),
        )
    });
    assert_eq!(n, 2, "同便签不成链");
    assert_eq!(warn.as_deref(), Some("起点与终点不能相同"));
    assert_eq!(
        with_app(&h, |a| a.board.link_start.clone()).as_deref(),
        Some("n_a"),
        "警告后起点保持（旧版同义）"
    );

    // 点 B → 成链（单向）。
    click_at(&mut h, note_center(b_pos));
    h.run_steps(2);
    let (link, done_toast) = with_app(&h, |a| match a.board.data.objects.last() {
        Some(kz_core::BoardObject::Link(l)) => (l.clone(), a.toast.last_text().map(str::to_owned)),
        _ => panic!("最后一个对象应为链接"),
    });
    assert_eq!(link.from_note, "n_a");
    assert_eq!(link.to_note, "n_b");
    assert!(!link.bidirectional, "未勾双向 = 单向");
    assert_eq!(done_toast.as_deref(), Some("已创建链接"));
    assert!(
        with_app(&h, |a| a.board.link_start.is_none()),
        "成链后起点清"
    );

    // 勾选「双向链接」→ 再成一条双向链。
    click_label(&mut h, "双向链接");
    h.run_steps(1);
    click_at(&mut h, note_center(a_pos));
    click_at(&mut h, note_center(b_pos));
    h.run_steps(2);
    let link = with_app(&h, |a| match a.board.data.objects.last() {
        Some(kz_core::BoardObject::Link(l)) => l.clone(),
        _ => panic!("第二个链接应在"),
    });
    assert!(link.bidirectional, "勾选后成链 = 双向");
    let last_toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert_eq!(last_toast.as_deref(), Some("已创建双向链接"));
}

/// 产品 68 链接视图：开 = 其它内容变淡（层 alpha 0.35 的像素探针）+ M-15 动效
/// 自持重绘（try_run 跑不满 = 有循环请求）；关 = 内容恢复原色 + 回静止零重绘
/// （run() 两三次内收敛）；切页同样停（M-15 硬要求）。
#[test]
fn product68_link_view_dim_and_m15_stop() {
    let mut h = board_harness_steps("t57-link-view", 400);
    h.run();
    let a_pos = (250.0, 150.0);
    let b_pos = (700.0, 400.0);
    with_app_mut(&h, |a| {
        a.board.add_object(note("n_a", a_pos));
        a.board.add_object(note("n_b", b_pos));
        a.board
            .add_object(kz_core::BoardObject::Link(kz_core::board::LinkObj {
                from_note: "n_a".to_owned(),
                to_note: "n_b".to_owned(),
                bidirectional: false,
            }));
    });
    h.run();
    // 探针点 = 便签 A 右下角填充区（无文字、无链接线经过；指针先停在工具面板
    // 空白处——kittest 会在指针处画光标，压着探针点会污染像素断言，实测踩到）。
    let probe = Pos2::new(a_pos.0 + 200.0, a_pos.1 + 130.0);
    h.hover_at(Pos2::new(100.0, 660.0));
    h.run_steps(1);
    let img = h.render().expect("渲染关态");
    let px_off = img.get_pixel(probe.x as u32, probe.y as u32).0;
    assert!(
        pixel_near(px_off, [0xF3, 0xD9, 0xA4]),
        "链接视图关 = 内容原色（内衬 #F3D9A4），实测 {px_off:?}"
    );

    // 开链接视图：内容变淡 = 内衬 ×0.35 叠白底 ≈ (251,242,223)（钮标签 = 当前态「关」；
    // 开态下页面自持重绘，后续所有点击走 click_label_raw 定步数）。
    click_label_raw(&mut h, "链接视图：关");
    h.run_steps(2);
    let img = h.render().expect("渲染开态");
    let px_on = img.get_pixel(probe.x as u32, probe.y as u32).0;
    // 层 alpha 0.35 → 形变 alpha 89/255，白底合成：result = fill×0.349 + white×0.651。
    let faded: [u8; 3] = [
        ((0xF3_u32 * 89 + 255 * (255 - 89)) / 255) as u8,
        ((0xD9_u32 * 89 + 255 * (255 - 89)) / 255) as u8,
        ((0xA4_u32 * 89 + 255 * (255 - 89)) / 255) as u8,
    ];
    assert!(
        px_on[..3]
            .iter()
            .zip(faded)
            .all(|(g, w)| g.abs_diff(w) <= 4),
        "链接视图开 = 其它内容变淡，实测 {px_on:?} 预期 ≈{faded:?}"
    );

    // M-15 开态：重绘请求自持（try_run 到 max_steps 仍不停 → Err）。
    let tried = h.try_run();
    assert!(tried.is_err(), "链接视图开着应持续请求重绘（M-15 循环）");

    // 关态：立即回静止零重绘（run() 两次都 ≤2 帧收敛）。
    click_label_raw(&mut h, "链接视图：开");
    let n1 = h.run();
    let n2 = h.run();
    assert!(
        n1 <= 2 && n2 <= 2,
        "关后应静止零重绘，实测 run1={n1} run2={n2}"
    );

    // 切页同样停（M-15：切页即停）：落点卡牌库页，settle 后仍零自持重绘。
    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Cards, 1.0);
    let n3 = h.run();
    let n4 = h.run();
    assert!(
        n3 <= 30 && n4 <= 2,
        "切页后应回静止（run3 含新页 M-01 淡入），实测 run3={n3} run4={n4}"
    );
    assert_eq!(with_app(&h, |a| a.route.current), Page::Cards);
}

/// 便签删除级联删链接（旧版 pruneLinks）：删便签 → 挂它的链接同删（同一条撤销
/// ——一撤全回）。
#[test]
fn note_delete_cascades_link() {
    let mut h = board_harness("t57-cascade");
    h.run();
    let a_pos = (250.0, 150.0);
    with_app_mut(&h, |a| {
        a.board.add_object(note("n_a", a_pos));
        a.board.add_object(note("n_b", (700.0, 400.0)));
        a.board
            .add_object(kz_core::BoardObject::Link(kz_core::board::LinkObj {
                from_note: "n_a".to_owned(),
                to_note: "n_b".to_owned(),
                bidirectional: false,
            }));
    });
    h.run();

    click_at(&mut h, note_center(a_pos));
    h.run_steps(1);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "选中便签 A");
    h.key_press(egui::Key::Delete);
    h.run();

    let kinds = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Note(n) => n.note_id.clone(),
                kz_core::BoardObject::Link(_) => "link".to_owned(),
                _ => "other".to_owned(),
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(
        kinds,
        vec!["n_b"],
        "删除便签 A 应级联删掉挂它的链接，只剩 B，实测 {kinds:?}"
    );

    // 一条撤销全回（删除 + 级联同快照）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "Ctrl+Z 应同时找回便签 A 与链接");
}

/// 卡牌导入浮层（旧版 card-picker：搜索 + 网格，点卡即落板）→ 双击卡牌跳卡牌库
/// 并选中（旧版 mouse:dblclick kind=card）。
#[test]
fn card_import_then_double_click_jumps_to_cards() {
    let mut h = board_harness("t57-card-dblclick");
    h.run();

    // 导入卡牌钮 → 选卡浮层（搜索框在树上），工具态不变（旧版：点击即开浮层）。
    click_label(&mut h, "导入卡牌");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "搜索卡牌");
    let tool = with_app(&h, |a| a.board.tool);
    assert_eq!(tool, Tool::Select, "旧版口径：导入卡牌点击只开浮层不切工具");

    // 搜索过滤（点真输入框再写入）→ 点第一张卡。取卡名唯一的一张（网格 label =
    // 「选用 卡名」，重名卡会让 kittest 定位歧义）。
    let first = with_app(&h, |a| {
        let playable: Vec<&kz_core::Card> = a.data.cards.iter().filter(|c| c.playable).collect();
        let (_i, c) = playable
            .iter()
            .enumerate()
            .find(|(i, c)| {
                playable
                    .iter()
                    .enumerate()
                    .all(|(j, o)| j == *i || o.name != c.name)
            })
            .expect("官方数据应有卡名唯一的 playable 卡");
        (c.id.clone(), c.name.clone())
    });
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "搜索卡牌")
        .set_text_value_accesskit(&first.1);
    h.run_steps(2);
    click_label(&mut h, &format!("选用 {}", first.1));
    h.run_steps(2);

    let (obj, n, picker_closed) = with_app(&h, |a| {
        (
            a.board.data.objects.first().cloned(),
            a.board.data.objects.len(),
            a.board.picker_open(),
        )
    });
    assert_eq!(n, 1, "点卡即落板");
    let card = match obj {
        Some(kz_core::BoardObject::Card(c)) => c,
        other => panic!("对象应为卡牌，实测 {other:?}"),
    };
    assert_eq!(card.card_id, first.0, "落板卡 = 浮层所选");
    assert_near("落板宽 220", card.size.w, 220.0, 0.5);
    assert_near(
        "落板高 = 卡面实比",
        card.size.h,
        220.0 * kz_app::widgets::card_tile::IMG_RATIO,
        0.5,
    );
    assert!(!picker_closed, "选卡后浮层应关闭");
    assert!(
        h.query_by_label("搜索卡牌").is_none(),
        "浮层已关（栘里无搜索框）"
    );
    // 等关闭动画走完（M-06 出场 180ms；其间 modal_open 门拦住画布命中，
    // 不等完的话紧接的双击会落在遮罩帧上——实测踩到）。
    h.run();

    // 双击卡牌中心 → 跳卡牌库并选中该卡（home 今日一卡「查看」同通道）。
    // 两次完整 click 间隔 ≈ 0.1s < 0.3s（egui 双击窗口），位置重合。
    let center = Pos2::new(card.pos.x + 110.0, card.pos.y + card.size.h / 2.0);
    click_at(&mut h, center);
    click_at(&mut h, center);
    h.run();
    let (route, selected) = with_app(&h, |a| {
        (a.route.current, a.cards.selected_id().map(str::to_owned))
    });
    assert_eq!(route, Page::Cards, "双击卡牌应跳卡牌库");
    assert_eq!(selected.as_deref(), Some(first.0.as_str()), "并选中该卡");
}

/// 卡牌旋转柄（旧版 Fabric mtr）：选中卡牌顶边中点上方柄，拖到中心右侧 =
/// 旋转 90°（度、绕中心，T53 探针口径）。
#[test]
fn card_rotate_handle_sets_rotation() {
    let mut h = board_harness("t57-card-rotate");
    h.run();
    with_app_mut(&h, |a| a.board.add_object(card("7Z", (300.0, 200.0))));
    h.run();
    // 中心 (410, 200+309/2≈354.5)；顶边中点 (410,200)；柄 (410,176)。
    let center = Pos2::new(410.0, 200.0 + 110.0 * kz_app::widgets::card_tile::IMG_RATIO);
    let handle = Pos2::new(center.x, 200.0 - 24.0);
    click_at(&mut h, center);
    h.run_steps(1);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "点选卡牌");

    drag(&mut h, handle, Pos2::new(center.x + 120.0, center.y), 6);
    h.drop_at(Pos2::new(center.x + 120.0, center.y));
    h.run_steps(2);
    let rot = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Card(c)) => c.rotation,
        _ => panic!("卡牌应在"),
    });
    assert_near("拖柄到中心正右 = 旋转 90°", rot, 90.0, 1.0);

    // 一条撤销回到 0°。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let rot = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Card(c)) => c.rotation,
        _ => panic!("卡牌应在"),
    });
    assert_near("撤销恢复 0°", rot, 0.0, 1.0);
}

// ===== T57 取证（#[ignore] 显式运行；PNG 落 docs/07-验收/M7-测评白板_board/shots/）=====
// 运行：cargo nextest run -p kz-app --test board_page t57_shots -- --ignored

#[test]
#[ignore = "T57 取证：显式运行（会写本地 PNG）"]
fn t57_shots() {
    let mut h = board_harness("t57-shots");
    h.run();
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_shot_a".to_owned(),
            content: "便签\n第 5 回合：T-34-85 换谢尔曼 +1 费，是否值得？".to_owned(),
            pos: Pt { x: 920.0, y: 470.0 },
            size: Size { w: 240.0, h: 160.0 },
            fill: "#F4F1EA".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_shot_b".to_owned(),
            content: "结论\n先手 5 费必出坦克，反制留给 B-17。".to_owned(),
            pos: Pt { x: 700.0, y: 640.0 },
            size: Size { w: 220.0, h: 120.0 },
            fill: "#F3D9A4".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board
            .add_object(kz_core::BoardObject::Card(kz_core::board::CardObj {
                card_id: "7Z".to_owned(),
                pos: Pt { x: 280.0, y: 180.0 },
                size: Size {
                    w: 220.0,
                    h: 220.0 * kz_app::widgets::card_tile::IMG_RATIO,
                },
                rotation: -12.0,
                color: None,
            }));
        a.board
            .add_object(kz_core::BoardObject::Card(kz_core::board::CardObj {
                card_id: "7Z".to_owned(),
                pos: Pt { x: 560.0, y: 300.0 },
                size: Size {
                    w: 220.0,
                    h: 220.0 * kz_app::widgets::card_tile::IMG_RATIO,
                },
                rotation: 6.0,
                color: Some(kz_core::COLOR_BLACK.to_owned()),
            }));
        a.board
            .add_object(kz_core::BoardObject::Link(kz_core::board::LinkObj {
                from_note: "n_shot_a".to_owned(),
                to_note: "n_shot_b".to_owned(),
                bidirectional: false,
            }));
    });
    h.run();
    save(&mut h, "t57_note_card_link_form.png");

    // 链接视图开（加粗虚线流动 + 其它内容变淡；开态自持重绘→定步数点击）。
    click_label_raw(&mut h, "链接视图：关");
    h.run_steps(2);
    save(&mut h, "t57_link_view_on.png");
    click_label_raw(&mut h, "链接视图：开");
    h.run();

    // 便签弹窗形态（含实时预览；run() 等开场动画走完再拍——首版拍到半透明中间帧）。
    click_label(&mut h, "＋ 便签");
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签内容")
        .set_text_value_accesskit("第 5 回合：T-34-85 换谢尔曼 +1 费，是否值得？");
    h.run();
    save(&mut h, "t57_note_modal.png");
    click_label(&mut h, "取消");

    // 选卡浮层形态。
    click_label(&mut h, "导入卡牌");
    h.run_steps(2);
    save(&mut h, "t57_card_picker.png");
}

// ===== T59：外部图片 / T60：自动保存与导出 PNG =====
// 对照：产品 70（导入图片 → 重启还在；同图两次只存一份）、产品 72（导出 PNG =
// 全部内容 + 40px 留白、不含工具栏和选中框）、产品 73（重启后内容与标签顺序一致）。
// 旧版口径（backend/boards.py upload_asset + boards.js addImageUrl/importFiles/
// exportPng）：板内按 sha256 去重、6MB 上限、png/jpg/webp、落板宽 ≤320 保比例、
// 视口中心 −120/−120、删板清目录与行（任务拍板）、bbox 含链接、margin 40。

/// 造一张测试 PNG（真实字节落临时目录；纯红块——取证探针要辨识图色）。
fn make_test_png(w: u32, h: u32) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-board-img-{}-{}x{}.png",
        std::process::id(),
        w,
        h
    ));
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 0, 0]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    std::fs::write(&path, &png).unwrap();
    path
}

/// kittest 注入拖入文件（egui 0.38 RawInput::dropped_files = Arc<dyn DroppedFile>，
/// 具体句柄由集成层持——测试用最小实现；winit 真实窗口路径经 egui-winit 转发
/// 同一入口，测试与实机同链路）。
#[derive(Debug)]
struct TestDrop(PathBuf);

impl egui::DroppedFile for TestDrop {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn drop_files(h: &mut Harness<'static, HeldApp>, paths: &[PathBuf]) {
    {
        let input = h.input_mut();
        for p in paths {
            input
                .dropped_files
                .push(std::sync::Arc::new(TestDrop(p.clone())) as egui::DroppedFileHandle);
        }
    }
    h.run();
}

/// 产品 70 全链（拖入 = 真实 egui 输入管线）：文件落盘 / board_assets 一行 /
/// 对象保比例入板 / 同图再导去重 / 800ms 自动落库 / 重载（页面实例重建）图片还在。
#[test]
fn product70_image_import_dedup_and_reload() {
    let mut h = board_harness("t59-import");
    h.run();
    let img_path = make_test_png(128, 64);
    drop_files(&mut h, std::slice::from_ref(&img_path));

    let (board_id, sha) = with_app(&h, |a| {
        let board_id = a.board.loaded_id.clone().expect("板已载入");
        let sha = kz_core::sha256_hex(&std::fs::read(&img_path).unwrap());
        let obj = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Image(i)) => i.clone(),
            other => panic!("拖入应落图片对象，实测 {other:?}"),
        };
        // 落板尺寸 = 自然尺寸（128 ≤ 320 → 1:1）保比例；落点 = 视口中心 −120/−120。
        assert_eq!(
            (obj.size.w, obj.size.h),
            (128.0, 64.0),
            "自然宽 ≤320 用自然宽（旧版口径）"
        );
        let c = a.board.view.to_canvas(a.board.canvas_viewport.center());
        assert_near("落点 x = 中心−120", obj.pos.x, c.x - 120.0, 0.5);
        assert_near("落点 y = 中心−120", obj.pos.y, c.y - 120.0, 0.5);
        assert_eq!(obj.color.as_deref(), Some("#FFFFFF"), "默认白描边（旧版）");
        (board_id, sha)
    });

    // 文件落盘 + board_assets 一行 + 扩展名缓存（渲染 / 导出取文件名用）。
    let (rows, ext_cached, file) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let rows = store.board_asset_list(&board_id).unwrap();
        (
            rows.len(),
            a.board.image_exts.get(&sha).cloned(),
            store
                .images_root()
                .join(&board_id)
                .join(format!("{0}.png", sha)),
        )
    });
    assert_eq!(rows, 1, "导入一张图 = board_assets 一行");
    assert_eq!(ext_cached.as_deref(), Some("png"));
    assert!(file.exists(), "图片文件应落盘 images/<boardId>/<sha>.png");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        std::fs::read(&img_path).unwrap(),
        "字节原样落盘"
    );

    // 同一张图再拖入：文件仍一份、登记行仍一条、对象再入一个（板内去重口径）。
    drop_files(&mut h, std::slice::from_ref(&img_path));
    let (rows, files, n_objects) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let rows = store.board_asset_list(&board_id).unwrap().len();
        let files = std::fs::read_dir(store.images_root().join(&board_id))
            .unwrap()
            .filter_map(|e| e.ok())
            .count();
        (rows, files, a.board.data.objects.len())
    });
    assert_eq!(rows, 1, "同内容再导不重复登记");
    assert_eq!(files, 1, "同内容再导不重复落文件");
    assert_eq!(n_objects, 2, "两次导入 = 两个图片对象（引用同一份文件）");

    // 自动保存到点（步进 ≥800ms）→ 库里有对象；「重启」= 切页往返（页面实例
    // 重建、数据从库重载）图片对象还在、文件还在。
    h.run_steps(60);
    let stored = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .board_get(&board_id)
            .expect("读板")
            .expect("板应在库")
            .data
            .objects
            .len()
    });
    assert_eq!(stored, 2, "800ms 无新操作应自动落库（不等切页）");

    h.state()
        .lock()
        .unwrap()
        .as_mut()
        .expect("app")
        .route
        .switch_to(Page::Decks, 1.0);
    h.run();
    goto_board(&h, 1.0);
    h.run();
    let (reloaded, exts) = with_app(&h, |a| {
        (
            a.board.data.objects.len(),
            a.board.image_exts.get(&sha).cloned(),
        )
    });
    assert_eq!(reloaded, 2, "重载后图片对象还在（产品 70 前半）");
    assert_eq!(
        exts.as_deref(),
        Some("png"),
        "重载后扩展名缓存重建（渲染可取文件）"
    );
    let file = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .images_root()
            .join(&board_id)
            .join(format!("{0}.png", sha))
    });
    assert!(file.exists(), "重启（重载）后图片文件还在");
}

/// 拖入非图片：内容嗅探拒绝（坑 #70 口径）——不落对象不落盘，toast 提示。
#[test]
fn image_import_rejects_non_image_content() {
    let mut h = board_harness("t59-reject");
    h.run();
    let bad = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("kz-board-img-{}-not-image.png", std::process::id()));
    std::fs::write(&bad, b"definitely-not-an-image").unwrap();
    drop_files(&mut h, &[bad]);
    let (n, rows, toast_text) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let board_id = a.board.loaded_id.clone().unwrap();
        (
            a.board.data.objects.len(),
            store.board_asset_list(&board_id).unwrap().len(),
            a.toast.last_text().map(str::to_owned),
        )
    });
    assert_eq!(n, 0, "非图片不应入板");
    assert_eq!(rows, 0, "非图片不应登记");
    assert_eq!(toast_text.as_deref(), Some("仅支持 png/jpg/webp/gif 图片"));
}

/// 图片对象交互（T59 步骤 3）：可移动（T55 拖动口径）+ 角柄缩放（T57 可缩放类
/// 加入 Image）。图片无真实文件 → 灰块占位（卡牌 no-media 同口径），交互不受影响。
#[test]
fn image_object_move_and_corner_resize() {
    let mut h = board_harness("t59-resize");
    h.run();
    with_app_mut(&h, |a| {
        a.board
            .add_object(kz_core::BoardObject::Image(kz_core::board::ImageObj {
                sha256: "no-file".to_owned(),
                pos: kz_core::board::Pt { x: 300.0, y: 200.0 },
                size: kz_core::board::Size { w: 200.0, h: 100.0 },
                ..kz_core::board::ImageObj::default()
            }));
    });
    h.run();

    // 移动：拖中心 (400,250) → (520,310)。
    drag(&mut h, Pos2::new(400.0, 250.0), Pos2::new(520.0, 310.0), 4);
    h.drop_at(Pos2::new(520.0, 310.0));
    h.run_steps(2);
    let (pos, size) = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Image(i)) => ((i.pos.x, i.pos.y), (i.size.w, i.size.h)),
        _ => panic!("图片对象应在"),
    });
    assert_near("移动后 x", pos.0, 420.0, 0.5);
    assert_near("移动后 y", pos.1, 260.0, 0.5);
    assert_near("移动不改尺寸 w", size.0, 200.0, 0.5);

    // 角柄缩放：点选（新中心 (520,310)）→ 拖右下角 (620,360) → (700,420)。
    // 对角锚 = 左上 (420,260)：新宽 280、新高 160。
    click_at(&mut h, Pos2::new(520.0, 310.0));
    h.run_steps(1);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "图片可点选（角标 = 缩放柄载体）");
    drag(&mut h, Pos2::new(620.0, 360.0), Pos2::new(700.0, 420.0), 4);
    h.drop_at(Pos2::new(700.0, 420.0));
    h.run_steps(2);
    let (pos, size) = with_app(&h, |a| match a.board.data.objects.first() {
        Some(kz_core::BoardObject::Image(i)) => ((i.pos.x, i.pos.y), (i.size.w, i.size.h)),
        _ => panic!("图片对象应在"),
    });
    assert_near("缩放锚点 x 不动", pos.0, 420.0, 0.5);
    assert_near("缩放锚点 y 不动", pos.1, 260.0, 0.5);
    assert_near("缩放后宽", size.0, 280.0, 0.6);
    assert_near("缩放后高", size.1, 160.0, 0.6);
}

/// T60 自动保存：改动后推进 800ms → 库已落（不等切页）；防抖窗口内不写、
/// 可重复排程。
#[test]
fn autosave_fires_800ms_after_last_change() {
    let mut h = board_harness("t60-autosave");
    h.run();
    let board_id = with_app(&h, |a| a.board.loaded_id.clone().expect("板已载入"));
    with_app_mut(&h, |a| {
        a.board.add_object(rect((40.0, 40.0), (120.0, 80.0)))
    });
    // 只推进少量步（<800ms）：不应落库。
    h.run_steps(10);
    let (early, dirty) = with_app(&h, |a| {
        let b = a
            .store
            .as_ref()
            .unwrap()
            .board_get(&board_id)
            .expect("读板")
            .expect("板应在库");
        (b.data.objects.len(), a.board.dirty)
    });
    assert!(
        early == 0 || dirty,
        "800ms 内不应落库（对象 {early} 个 / dirty={dirty}）"
    );

    // 推进过 800ms：自动落库、dirty 清零、仍在白板页（无切页）。
    h.run_steps(60);
    let (stored, dirty, page) = with_app(&h, |a| {
        let n = a
            .store
            .as_ref()
            .unwrap()
            .board_get(&board_id)
            .expect("读板")
            .expect("板应在库")
            .data
            .objects
            .len();
        (n, a.board.dirty, a.route.current)
    });
    assert_eq!(stored, 1, "800ms 无新操作后应自动落库");
    assert!(!dirty, "落库后 dirty 应清");
    assert_eq!(page, Page::Board, "自动保存不切页");

    // 再改动 → 再防抖 → 再落库（防抖可重复排程）。
    with_app_mut(&h, |a| {
        a.board.add_object(rect((200.0, 100.0), (60.0, 40.0)))
    });
    h.run_steps(70);
    let stored = with_app(&h, |a| {
        a.store
            .as_ref()
            .unwrap()
            .board_get(&board_id)
            .expect("读板")
            .expect("板应在库")
            .data
            .objects
            .len()
    });
    assert_eq!(stored, 2, "第二次改动 800ms 后再自动落库");
}

/// 产品 73：两块板（标签顺序 sort_order 接尾）+ 板 2 放对象 → 落库 → 新 Store
/// 实例读回：内容逐字段一致、标签顺序一致。
#[test]
fn product73_reload_content_and_tab_order() {
    let mut h = board_harness("t60-reload");
    h.run();
    let db_path = with_app(&h, |a| a.store.as_ref().unwrap().db_path().to_path_buf());
    click_label(&mut h, "新建"); // 板 2（sort_order = max+1 = 1）
    let (id1, id2) = with_app(&h, |a| {
        let list = a.store.as_ref().unwrap().board_list().unwrap();
        (list[0].id.clone(), list[1].id.clone())
    });
    with_app_mut(&h, |a| {
        a.board.add_object(rect((120.0, 80.0), (140.0, 90.0)));
        a.board.add_object(note("n_p73", (400.0, 200.0)));
    });
    h.run_steps(70); // 自动保存落库

    // 新 Store 实例（= 重启进程等价读侧）：内容与顺序逐一比对。
    let store = kz_store::Store::open(&db_path).expect("重开用户库");
    let list = store.board_list().expect("读板列表");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, id1, "标签顺序：板 1 仍在首位");
    assert_eq!(list[1].id, id2, "标签顺序：板 2 接尾");
    assert_eq!(
        (list[0].sort_order, list[1].sort_order),
        (0, 1),
        "sort_order 一致"
    );
    let b2 = store.board_get(&id2).expect("读板 2").expect("板 2 应在库");
    let expected = with_app(&h, |a| a.board.data.clone());
    assert_eq!(b2.data, expected, "重载内容 = 关闭前工作副本（逐字段一致）");
    assert_eq!(b2.title, "测评白板 2");
}

/// 产品 72：导出 PNG 像素口径——尺寸 = bbox+80、四边留白 = 纸底、对象内容在、
/// **选中框不进图**（同一内容带选中态与不带导出字节完全一致）、空板不导出。
#[test]
fn product72_export_png_pixels_exclude_selection() {
    let mut h = board_harness("t60-export");
    h.run();

    // 空板点导出 → toast 不导出（rfd 保存对话框在空板分支前返回）。
    click_label(&mut h, "导出 PNG");
    h.run();
    let (toast_text, no_path) = with_app(&h, |a| {
        (
            a.toast.last_text().map(str::to_owned),
            a.board.pending_export_path.is_none(),
        )
    });
    assert_eq!(
        toast_text.as_deref(),
        Some("白板为空，无法导出"),
        "旧版同文案"
    );
    assert!(no_path, "空板不应进入保存对话框请求");

    // 摆内容：矩形 + 便签（覆盖文本渲染路径）→ 自动落库。
    with_app_mut(&h, |a| {
        a.board.add_object(rect((120.0, 80.0), (140.0, 90.0)));
        a.board.add_object(note("n_p72", (400.0, 260.0)));
    });
    h.run_steps(70);

    // 渲染两份：无选中 / 选中第一个对象（选中框在屏显可见）→ 字节必须一致
    // （导出 pass 只画画布内容层，不含选中框 / 工具栏）。
    let plain = render_app_board_png(&h, false);
    let with_sel = render_app_board_png(&h, true);
    assert_eq!(plain, with_sel, "选中态不得影响导出图（产品 72）");

    let img = image::load_from_memory(&plain).unwrap().to_rgba8();
    let bg = [
        kz_app::style::BG.r(),
        kz_app::style::BG.g(),
        kz_app::style::BG.b(),
    ];
    // 尺寸 = bbox(120,80)-(640,420)（矩形右缘 260、便签右/下缘 640/420）+ 80。
    assert_eq!(
        (img.width(), img.height()),
        (600, 420),
        "尺寸 = bbox + 40×2"
    );
    // 四边中点留白 = 纸底。
    for (x, y, what) in [
        (300, 3, "上"),
        (300, 416, "下"),
        (3, 210, "左"),
        (596, 210, "右"),
    ] {
        let px = img.get_pixel(x, y).0;
        assert!(
            px[..3].iter().zip(bg).all(|(g, w)| g.abs_diff(w) <= 2),
            "{what}边留白应为纸底，实测 ({x},{y}) {px:?}"
        );
    }
    // 对象内容在：矩形描边顶边中点（画布 (190,80) → 图内 (110,40)）显著暗于纸底。
    let probe = img.get_pixel(110, 40).0;
    assert!(
        probe[..3].iter().all(|g| *g < 128),
        "矩形描边应落在导出图内，实测 {probe:?}"
    );
    // 便签内衬在：便签中心画布 (520,340) → 图内 (440,300) = #F3D9A4。
    let probe = img.get_pixel(440, 300).0;
    assert!(
        pixel_near(probe, [0xF3, 0xD9, 0xA4]),
        "便签内衬应在导出图内，实测 {probe:?}"
    );
}

/// 导出渲染（测试路径）：App 侧数据直喂纯函数（tex_seed 空 = 无卡图纹理引用
/// 的对象按灰块口径；本用例无卡图对象）。`select_first` = 先置选中态。
fn render_app_board_png(h: &Harness<'static, HeldApp>, select_first: bool) -> Vec<u8> {
    let mut g = h.state().lock().unwrap();
    let a = g.as_mut().expect("app");
    if select_first {
        a.board.selected = vec![0];
    }
    kz_app::pages::board::export::render_board_png(
        &a.board.data,
        None,
        &a.data,
        None,
        &kz_app::sw::TexMap::new(),
    )
    .expect("导出渲染失败")
}

/// T59 步骤 4（UI 链，T61 修正口径）：导入图片 → 删板（确认浮层）= 软删进回收站，
/// 图片文件与登记行**原样保留**（回收站可恢复）；回收站彻底删除 = purge 才三清
/// （行 / 登记行 / 图片目录）。
#[test]
fn board_delete_via_ui_cleans_images_dir() {
    let mut h = board_harness("t59-del-clean");
    h.run();
    let img_path = make_test_png(64, 32);
    drop_files(&mut h, &[img_path]);

    let (board_id, dir, rows) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        let board_id = a.board.loaded_id.clone().unwrap();
        let rows = store.board_asset_list(&board_id).unwrap().len();
        let dir = store.images_root().join(&board_id);
        (board_id, dir, rows)
    });
    assert!(dir.exists(), "导入后图片目录应在");
    assert_eq!(rows, 1);

    // 删除当前板（确认开 = 默认）= 软删：文件与登记行保留 + trash 快照 kind=board。
    click_label(&mut h, "删除");
    click_label(&mut h, "确认删除");
    h.run();
    let (kept_rows, dir_kept, in_trash) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        (
            store.board_asset_list(&board_id).unwrap().len(),
            dir.exists(),
            store
                .trash_list()
                .unwrap()
                .iter()
                .any(|e| e.id == board_id && e.kind == "board"),
        )
    });
    assert_eq!(kept_rows, 1, "软删不该清 board_assets 行（修正口径）");
    assert!(dir_kept, "软删不该清图片目录（修正口径）");
    assert!(in_trash, "软删应进回收站（kind=board）");

    // 回收站彻底删除 = purge：boards 行 + board_assets 行 + 图片目录三清。
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .trash_purge(&board_id)
            .expect("彻底删除白板");
    });
    h.run();
    let (gone_rows, dir_gone) = with_app(&h, |a| {
        let store = a.store.as_ref().unwrap();
        (
            store.board_asset_list(&board_id).unwrap().is_empty(),
            !dir.exists(),
        )
    });
    assert!(gone_rows, "purge 应清 board_assets 行");
    assert!(dir_gone, "purge 应清图片目录");
}

// ===== T59/T60 取证（#[ignore] 显式运行；PNG 落 docs/07-验收/M7-测评白板_board/shots/，
// 已 gitignore 不入库——决策 #51 纪律同 T55–T58）=====
// 运行：cargo nextest run -p kz-app --test board_page t59_t60_shots -- --ignored

#[test]
#[ignore = "T59/T60 取证：显式运行（会写本地 PNG）"]
fn t59_t60_shots() {
    let mut h = board_harness("t59-t60-shots");
    h.run();

    // ① 拖入一张真图（128×64 纯红 PNG）→ 图片对象真实纹理渲染（icons 通道异步，
    //    轮询探针 = 图色确认就绪再拍——坑 #71 同族「等真落地」口径）。
    let img_path = make_test_png(128, 64);
    drop_files(&mut h, std::slice::from_ref(&img_path));
    let probe_center = with_app(&h, |a| {
        let obj = match a.board.data.objects.first() {
            Some(kz_core::BoardObject::Image(i)) => i.clone(),
            other => panic!("拖入应落图片对象，实测 {other:?}"),
        };
        a.board.view.to_screen(Pos2::new(
            obj.pos.x + obj.size.w / 2.0,
            obj.pos.y + obj.size.h / 2.0,
        ))
    });
    let mut red = false;
    for _ in 0..120 {
        h.run();
        let img = h.render().expect("渲染");
        let px = img
            .get_pixel(probe_center.x as u32, probe_center.y as u32)
            .0;
        if pixel_near(px, [255, 0, 0]) {
            red = true;
            break;
        }
    }
    assert!(red, "120 帧内图片纹理应就绪（icons 通道真实加载）");
    save(&mut h, "t59_image_object.png");

    // ② 导出样张（T60）：矩形 + 便签 + 图片对象（选中第一个对象同帧——导出不含
    //    选中框）。图片纹理像素经手工 TexMap 注入（sw TexTable 实机等价物）。
    with_app_mut(&h, |a| {
        a.board.add_object(rect((120.0, 300.0), (140.0, 90.0)));
        a.board.add_object(note("n_shot", (360.0, 460.0)));
        a.board.selected = vec![0];
    });
    h.run();
    let (png, probe_red) = {
        let mut g = h.state().lock().unwrap();
        let a = g.as_mut().expect("app");
        // 图片纹理（已就绪）→ 手工纹理表（id → 解码像素）= sw 实机路径同语义。
        let root = a.store.as_ref().unwrap().images_root().to_path_buf();
        let board_id = a.board.loaded_id.clone().unwrap();
        let sha = kz_core::sha256_hex(&std::fs::read(&img_path).unwrap());
        let path = root.join(&board_id).join(format!("{0}.png", sha));
        let mut tex = kz_app::sw::TexMap::new();
        let key = format!("boardimg:{0}:{1}", board_id, sha);
        if let Some(t) = a.media.icon_texture(&key, &path) {
            let rgba = image::load_from_memory(&std::fs::read(&img_path).unwrap())
                .unwrap()
                .to_rgba8();
            tex.insert(
                t.id(),
                (
                    rgba.as_raw().clone(),
                    rgba.width() as usize,
                    rgba.height() as usize,
                ),
            );
        }
        let images = a.board.image_paths(&root);
        let png = kz_app::pages::board::export::render_board_png(
            &a.board.data,
            Some(&mut a.media),
            &a.data,
            images,
            &tex,
        )
        .expect("导出渲染失败");
        // 断言样张里有真实图片像素（红块在图内 = 纹理走通 sw 光栅化器；探针点
        // 不便硬编码——图片落点随画布中心走，全图扫描红块）。
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        let reds: Vec<(u32, u32)> = img
            .enumerate_pixels()
            .filter(|p| pixel_near(p.2 .0, [255, 0, 0]))
            .map(|p| (p.0, p.1))
            .take(5)
            .collect();
        eprintln!(
            "[T60] 导出尺寸 {:?}，红块像素采样 {reds:?}",
            (img.width(), img.height())
        );
        let red = !reds.is_empty();
        (png, red)
    };
    assert!(probe_red, "导出样张应含真实图片像素（纹理 → sw 光栅化器）");
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-验收/M7-测评白板_board/shots");
    std::fs::create_dir_all(&dir).expect("创建取证目录");
    std::fs::write(dir.join("t60_export_sample.png"), &png).expect("样张落盘");
    eprintln!(
        "[T60] 导出样张已保存 {}",
        dir.join("t60_export_sample.png").display()
    );
}

// ===== T62：送入白板入口全量接通（产品 4(B) / 66）=====
// 浮层沿用旧版「送入测评白板」弹窗（cards.js openEvalDialog，决策 #105②）；
// 三入口（卡牌库详情钮 / 首页今日一卡 / 快捷键 B）+「继续上次的白板」回跳。

/// 选一张适合详情面板交互的卡（苏联铁卡、无关联卡无关键词——「送入白板」钮
/// 不被关联卡列表顶出滚动区，快照 harness `soviet_iron_for_join` 同款口径）。
fn send_card(data: &kz_core::OfficialData) -> String {
    data.cards
        .iter()
        .find(|c| {
            c.nation == kz_core::Nation::SovietUnion
                && c.rarity == kz_core::Rarity::Iron
                && c.buildable()
                && c.from_relations.is_empty()
                && c.to_relations.is_empty()
                && c.keywords.is_empty()
        })
        .expect("官方数据里有满足条件的苏联铁卡")
        .id
        .clone()
}

/// 板内某卡的卡牌对象数。
fn board_card_count(b: &kz_core::Board, card_id: &str) -> usize {
    b.data
        .objects
        .iter()
        .filter(|o| matches!(o, kz_core::BoardObject::Card(c) if c.card_id == card_id))
        .count()
}

/// T62 harness：临时用户库 + 预置白板（可空）+ 落点首页（测试自行切卡牌库页）。
/// 步长 1/60 / 步数上限 2000（坑 #37）；目录名带纳秒（坑 #75）。
fn send_harness(tag: &str, boards: &[(&str, &str)]) -> Harness<'static, HeldApp> {
    let (mut store, guard) = temp_db(tag);
    for (i, (id, title)) in boards.iter().enumerate() {
        store
            .board_insert(&kz_core::Board {
                id: (*id).to_owned(),
                title: (*title).to_owned(),
                data: kz_core::BoardData::default(),
                sort_order: i as i64,
                created_at: "2026-12-16T00:00:00Z".into(),
                updated_at: "2026-12-16T00:00:00Z".into(),
            })
            .expect("写入样例白板");
    }
    let holder: HeldApp = Default::default();
    let setup_holder = holder.clone();
    let keep = guard;
    Harness::builder()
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
                let _keep = &keep; // 守卫寿命 ≥ harness
                app.lock()
                    .unwrap()
                    .as_mut()
                    .expect("with_context_setup 未构造 App")
                    .ui(ui);
            },
            holder,
        )
}

/// 产品 66（新建分支）：卡牌库详情「送入白板」→ 浮层（「新建白板」默认选中）→
/// 送入 → 新板「测评白板 1」含此卡（220×308 默认落板）；再送同卡到同板 →
/// 行标「已在这块白板里」、送入 → toast「已在这块白板里」、板内不重复。
#[test]
fn t62_send_to_board_new_then_duplicate() {
    let mut h = send_harness("t62-new", &[]);
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    click_label(&mut h, "送入白板");
    assert!(
        with_app(&h, |a| a.board_join.is_open()),
        "点「送入白板」没开浮层"
    );
    click_label(&mut h, "送入");
    h.run();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已放入新白板"),
        "新建分支 toast"
    );
    with_app(&h, |a| {
        let boards = a.store.as_ref().unwrap().board_list().unwrap();
        assert_eq!(boards.len(), 1, "应新建恰好一块板");
        assert_eq!(boards[0].title, "测评白板 1", "标题 = 预填的下一默认名");
        assert_eq!(board_card_count(&boards[0], &card), 1, "卡应在新板里");
        match boards[0].data.objects.first() {
            Some(kz_core::BoardObject::Card(c)) => {
                assert_eq!((c.size.w, c.size.h), (220.0, 308.0), "T61 默认落板尺寸");
            }
            other => panic!("首对象应为卡牌，实测 {other:?}"),
        }
    });
    h.run();
    assert!(!with_app(&h, |a| a.board_join.active()), "送入后浮层应已关");

    // 再送同卡：该板行带「已在这块白板里」标记；选中它再送 → 提示、不重复。
    click_label(&mut h, "送入白板");
    assert!(with_app(&h, |a| a.board_join.is_open()), "第二次浮层没开");
    let row = h.get_by_label_contains("测评白板 1");
    assert!(
        row.accesskit_node()
            .label()
            .unwrap()
            .contains("已在这块白板里"),
        "已含此卡的板行应带标记"
    );
    row.click();
    h.run();
    click_label(&mut h, "送入");
    h.run();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已在这块白板里"),
        "重复送入应提示「已在这块白板里」（store 409 语义）"
    );
    let n = with_app(&h, |a| {
        let boards = a.store.as_ref().unwrap().board_list().unwrap();
        board_card_count(&boards[0], &card)
    });
    assert_eq!(n, 1, "同一块板里同一张卡不应重复");
    assert!(
        !with_app(&h, |a| a.board_join.is_open()),
        "提示后浮层应已关"
    );
}

/// 产品 66（加入已有分支）：预置两块板 → 浮层列出两行 → 选第二块 → 送入 →
/// 卡落第二块（store 断言），第一块仍为空。
#[test]
fn t62_send_to_board_existing_second() {
    let mut h = send_harness(
        "t62-existing",
        &[("b1", "测评白板 1"), ("b2", "测评白板 2")],
    );
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    click_label(&mut h, "送入白板");
    assert!(with_app(&h, |a| a.board_join.is_open()), "浮层没开");
    // 两块板都在列表里（「加入已有」可选项 = board_list）。
    h.get_by_label_contains("测评白板 1");
    h.get_by_label_contains("测评白板 2");
    h.get_by_label("测评白板 2").click();
    h.run();
    click_label(&mut h, "送入");
    h.run();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已放入 测评白板 2"),
        "加入已有分支 toast 带板名"
    );
    with_app(&h, |a| {
        let boards = a.store.as_ref().unwrap().board_list().unwrap();
        assert_eq!(board_card_count(&boards[0], &card), 0, "第一块板应为空");
        assert_eq!(board_card_count(&boards[1], &card), 1, "卡应落在第二块板");
        assert_eq!(boards[1].title, "测评白板 2");
    });
}

/// 产品 4(B)：B 键 = 把选中的卡送入白板（浮层开、目标卡正确、Esc 关）。
#[test]
fn t62_hotkey_b_opens_send_for_selected_card() {
    let mut h = send_harness("t62-hotkey", &[]);
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    h.key_press(egui::Key::B);
    h.run();
    assert!(with_app(&h, |a| a.board_join.is_open()), "按 B 没开浮层");
    assert_eq!(
        with_app(&h, |a| a.board_join.card_id().map(str::to_owned)),
        Some(card.clone()),
        "浮层目标卡应为选中的卡"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(
        !with_app(&h, |a| a.board_join.active()),
        "Esc 没关送入白板浮层"
    );
}

/// 产品 4(B) 前置「焦点不在输入框」：Ctrl+S 聚焦搜索框后按 B（单键）不触发
/// （poll 的 text_focused 抑制；Ctrl 组合键不受此拦——键位表既有约定）。
#[test]
fn t62_hotkey_b_blocked_while_input_focused() {
    let mut h = send_harness("t62-guard", &[]);
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::S);
    h.run();
    assert!(
        h.get_by_label("搜索").is_focused(),
        "前置：Ctrl+S 应聚焦搜索框"
    );
    h.key_press(egui::Key::B);
    h.run();
    assert!(
        !with_app(&h, |a| a.board_join.is_open()),
        "焦点在输入框时按 B 不应开浮层"
    );
}

/// T62 首页接入（今日一卡）：点「送入白板」→ 浮层开 → 新建成功（库含板与卡）。
#[test]
fn t62_home_today_card_send_to_board() {
    let mut h = send_harness("t62-home", &[]);
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.route.switch_to(Page::Home, 1.0);
        a.today_card = Some(card.clone());
        a.home.scroll = 1524.0; // 第三屏（今日一卡）
    });
    h.run();
    click_label(&mut h, "送入白板");
    assert!(
        with_app(&h, |a| a.board_join.is_open()),
        "今日一卡「送入白板」没开浮层"
    );
    assert_eq!(
        with_app(&h, |a| a.board_join.card_id().map(str::to_owned)),
        Some(card.clone()),
        "今日一卡浮层目标卡 = today_card"
    );
    click_label(&mut h, "送入");
    h.run();
    assert_eq!(
        with_app(&h, |a| a.toast.last_text().map(str::to_owned)).as_deref(),
        Some("已放入新白板")
    );
    with_app(&h, |a| {
        let boards = a.store.as_ref().unwrap().board_list().unwrap();
        assert_eq!(boards.len(), 1);
        assert_eq!(board_card_count(&boards[0], &card), 1, "今日一卡应入板");
    });
}

/// T62 首页接入（继续上次）：进过白板页 → state.last_board + 动态列白板名 →
/// 回首页动态列点那块板 → 跳回白板页且载入的就是它。
#[test]
fn t62_home_continue_last_board() {
    let mut h = send_harness(
        "t62-continue",
        &[("b1", "测评白板 1"), ("b2", "测评白板 2")],
    );
    // 进白板页：ensure_board 载标签序第一块 → 记 last_board + recents。
    with_app_mut(&h, |a| a.route.switch_to(Page::Board, 1.0));
    h.run();
    assert_eq!(
        with_app(&h, |a| a.board.loaded_id.clone()),
        Some("b1".to_owned()),
        "前置：标签序第一块被载入"
    );
    assert_eq!(
        with_app(&h, |a| a.state.last_board.clone()),
        Some("b1".to_owned()),
        "进白板页应记录 last_board"
    );
    assert_eq!(
        with_app(&h, |a| {
            a.state.recents.get("board").and_then(|e| e.object.clone())
        }),
        Some("测评白板 1".to_owned()),
        "动态列白板名应记上"
    );
    // 回首页：动态列显示板名，点它跳回白板页并切到同一块板。
    with_app_mut(&h, |a| a.route.switch_to(Page::Home, 2.0));
    h.run();
    with_app_mut(&h, |a| a.home.scroll = 2286.0); // 页底（动态列）
    h.run();
    h.get_by_label("测评白板 1").click();
    h.run();
    with_app(&h, |a| {
        assert_eq!(a.route.current, Page::Board, "点动态列白板项应跳白板页");
        assert_eq!(a.board.loaded_id.as_deref(), Some("b1"), "应载入上次的白板");
        assert_eq!(a.board.title, "测评白板 1");
    });
}

/// T62 取证（#[ignore] 显式运行；PNG 落 docs/07-验收/M7-测评白板_board/shots/，
/// 已 gitignore 不入库——决策 #51 纪律同 T55–T60）。
/// 运行：cargo nextest run -p kz-app --test board_page t62_shots -- --ignored
#[test]
#[ignore = "T62 取证：显式运行（会写本地 PNG）"]
fn t62_shots() {
    // ① 卡牌库详情面板「送入白板」钮 + ② 浮层（两块板，第一块已含此卡）。
    let mut h = send_harness("t62-shots", &[("b1", "测评白板 1"), ("b2", "测评白板 2")]);
    let card = with_app(&h, |a| send_card(&a.data));
    with_app_mut(&h, |a| {
        a.store
            .as_mut()
            .unwrap()
            .board_add_card(
                "b1",
                &card,
                kz_core::board::Pt { x: 0.0, y: 0.0 },
                0.0,
                "2026-12-16T00:00:00Z",
            )
            .expect("前置：卡入板 1");
        a.route.switch_to(Page::Cards, 1.0);
        a.cards.jump_to("", &card);
    });
    h.run();
    save(&mut h, "t62_cards_detail_button.png");
    click_label(&mut h, "送入白板");
    h.run();
    assert!(with_app(&h, |a| a.board_join.is_open()), "取证前置：浮层开");
    save(&mut h, "t62_board_send_overlay.png");

    // ③ 首页第三屏「送入白板」钮。
    let mut h2 = send_harness("t62-shots-home", &[]);
    let card2 = with_app(&h2, |a| send_card(&a.data));
    with_app_mut(&h2, |a| {
        a.route.switch_to(Page::Home, 1.0);
        a.today_card = Some(card2.clone());
        a.home.scroll = 1524.0;
    });
    h2.run();
    save(&mut h2, "t62_home_today_send.png");

    // ④ 首页页底动态列白板名（进过白板页后 recents 有数据）。
    with_app_mut(&h2, |a| a.route.switch_to(Page::Board, 2.0));
    h2.run();
    with_app_mut(&h2, |a| a.route.switch_to(Page::Home, 3.0));
    h2.run();
    with_app_mut(&h2, |a| a.home.scroll = 2286.0);
    h2.run();
    save(&mut h2, "t62_home_footer_board_recent.png");
}

// ===== M7 收口：样机 09 场景摆样（收口验收第 2 条） =====
// 按样机 09 摆场景：4 张真卡（含倾斜）、2 个便签、1 条链接，全部 kittest 真交互
// （新建 / 重命名标签 → 选卡浮层搜索落卡 → 拖动摆位 → 旋转柄倾斜 → 便签弹窗入板
// → 链接工具点两便签成链 → 800ms 自动落库）。卡 = data/ 真卡（T-34-85 / M4 谢尔曼 /
// 喀秋莎 / B-17 飞行堡垒）；no-media 环境（坑 #58 口径）：卡面灰底 = 测试环境无卡图
// 纹理，实机有图。运行：cargo nextest run -p kz-app --test board_page m7_closure_scene -- --ignored

/// 重命名当前板（重命名浮层：下划线输入整值写入 → 确认 → 关闭动画走完）。
fn rename_board(h: &mut Harness<'static, HeldApp>, title: &str) {
    click_label(h, "重命名");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "白板名称")
        .set_text_value_accesskit(title);
    h.run_steps(3);
    click_label(h, "确认");
    h.run();
    assert_tab(h, title);
}

/// 选卡浮层真流程：导入卡牌 → 搜索卡名 → 选用（落板；浮层关、工具态不变——旧版
/// card-picker 同口径）。
fn import_card(h: &mut Harness<'static, HeldApp>, name: &str) {
    click_label(h, "导入卡牌");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "搜索卡牌")
        .set_text_value_accesskit(name);
    h.run_steps(2);
    click_label(h, &format!("选用 {name}"));
    h.run_steps(2);
    h.run();
    assert!(
        !with_app(h, |a| a.board.picker_open()),
        "选卡后浮层应关闭（{name}）"
    );
}

/// 对象中心（屏幕坐标 = 画布坐标：默认视图 pan=0 zoom=1）。
fn object_center(h: &Harness<'static, HeldApp>, idx: usize) -> Pos2 {
    with_app(h, |a| match &a.board.data.objects[idx] {
        kz_core::BoardObject::Card(c) => {
            Pos2::new(c.pos.x + c.size.w / 2.0, c.pos.y + c.size.h / 2.0)
        }
        kz_core::BoardObject::Note(n) => {
            Pos2::new(n.pos.x + n.size.w / 2.0, n.pos.y + n.size.h / 2.0)
        }
        other => panic!("场景对象应为卡 / 便签，实测 {other:?}"),
    })
}

/// 第 k 个便签的对象下标（场景里链接端点与摆位按便签定位）。
fn note_index(h: &Harness<'static, HeldApp>, k: usize) -> usize {
    with_app(h, |a| {
        a.board
            .data
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| matches!(o, kz_core::BoardObject::Note(_)))
            .nth(k)
            .map(|(i, _)| i)
            .unwrap_or_else(|| panic!("第 {k} 个便签应在"))
    })
}

/// 拖对象到目标中心（按下点 = 中心上方 30px、钳在画布视口内且保持在对象内；
/// 位移差 = 目标差，按下点偏移不影响终点）。
fn move_object(h: &mut Harness<'static, HeldApp>, idx: usize, target: Pos2, clamp: egui::Rect) {
    let center = object_center(h, idx);
    let press = Pos2::new(
        center.x.clamp(clamp.left() + 20.0, clamp.right() - 20.0),
        (center.y - 30.0)
            .max(clamp.top() + 20.0)
            .min(clamp.bottom() - 20.0),
    );
    let to = press + (target - center);
    drag(h, press, to, 6);
    h.drop_at(to);
    h.run_steps(2);
    let now = object_center(h, idx);
    assert_near("场景摆位 x", now.x, target.x, 1.0);
    assert_near("场景摆位 y", now.y, target.y, 1.0);
}

/// 旋转卡牌（旧版 Fabric mtr）：`click` 点选（卡内任意可见点）→ 拖顶边中点上方柄
/// 到目标方位角（rotation = 指针方位角 + 90°，度、绕中心 = T53 探针口径）。
/// `center` = 卡中心（柄位置与方位角基准）。
fn rotate_card(h: &mut Harness<'static, HeldApp>, idx: usize, center: Pos2, click: Pos2, deg: f32) {
    click_at(h, click);
    h.run_steps(1);
    let sel = with_app(h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![idx], "场景前置：点选卡 {idx}");
    let handle = Pos2::new(
        center.x,
        center.y - 110.0 * kz_app::widgets::card_tile::IMG_RATIO - 24.0,
    );
    let az = (deg - 90.0).to_radians();
    let to = center + 150.0 * Vec2::new(az.cos(), az.sin());
    drag(h, handle, to, 6);
    h.drop_at(to);
    h.run_steps(2);
    let rot = with_app(h, |a| match &a.board.data.objects[idx] {
        kz_core::BoardObject::Card(c) => c.rotation,
        other => panic!("卡牌应在，实测 {other:?}"),
    });
    assert!(
        (rot - deg).abs() < 1.5,
        "场景前置：卡 {idx} 应倾斜 {deg}°，实测 {rot}"
    );
}

#[test]
#[ignore = "M7 收口取证：显式运行（会写本地 PNG）"]
fn m7_closure_scene() {
    let mut h = board_harness("m7-scene");
    h.run();

    // 标签行（B1）对齐样机 09：三块板 = 苏美对局复盘 / 待评测·新卡 / 苏德 5 费交换。
    rename_board(&mut h, "苏美对局复盘");
    click_label(&mut h, "新建");
    h.run_steps(2);
    rename_board(&mut h, "待评测·新卡");
    click_label(&mut h, "新建");
    h.run_steps(2);
    rename_board(&mut h, "苏德 5 费交换");
    click_tab(&mut h, "苏美对局复盘");

    // 四张真卡（样机 09 同款）：选卡浮层搜索 → 选用 → 落板。
    for name in ["T-34-85", "M4 谢尔曼", "喀秋莎", "B-17 飞行堡垒"] {
        import_card(&mut h, name);
    }
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 4, "场景前置：4 张卡已入板");

    // 画布视口（canvas 坐标 = 屏幕坐标：pan=0 zoom=1；摆位目标 / 按下点钳制都以
    // 真实视口为准——落板第 3 列（x = ccx+480 = 1179.5）T56r 起出画布右缘（1171），
    // 落板第 4 张在视口下缘之下，旋转 / 摆位的按下点必须钳回视口）。
    let cv = with_app(&h, |a| a.board.canvas_viewport);
    let (cl, ct, cb) = (cv.left(), cv.top(), cv.bottom());
    let ccy = cv.center().y;

    // 先摆位（样机 09 构图：T-34-85 左上 / M4 谢尔曼 中 / 喀秋莎 右上 / B-17 左下；
    // 目标全部相对真实视口取值）——落板行放不下时 move_object 的按下点会自动钳进
    // 视口且仍在卡内。
    move_object(&mut h, 0, Pos2::new(cl + 200.0, ct + 190.0), cv);
    move_object(&mut h, 1, Pos2::new(cl + 490.0, ct + 290.0), cv);
    move_object(&mut h, 2, Pos2::new(cv.right() - 270.0, ct + 190.0), cv);
    move_object(&mut h, 3, Pos2::new(cl + 270.0, cb - 170.0), cv);

    // 再就位倾斜（T56r 后改为「先移后转」：落板行出视口没法原地转；四个目标位的
    // 旋转柄 = 中心上方 178.7px，最低 91.3 仍在视口顶 80 之内）。
    let at = |k: usize| match k {
        0 => Pos2::new(cl + 200.0, ct + 190.0),
        1 => Pos2::new(cl + 490.0, ct + 290.0),
        2 => Pos2::new(cv.right() - 270.0, ct + 190.0),
        _ => Pos2::new(cl + 270.0, cb - 170.0),
    };
    rotate_card(&mut h, 0, at(0), at(0), -8.0);
    rotate_card(&mut h, 1, at(1), at(1), 5.0);
    rotate_card(&mut h, 2, at(2), at(2), 8.0);
    rotate_card(&mut h, 3, at(3), at(3), -7.0);

    // 两个便签（B5；产品 67 弹窗真流程）：「＋ 便签」长钮 → 内容（第二块改宽高）
    // → 确定。内容首行 = 粗标题（B5 标题 + 正文形态）。T56r：面板无便签工具
    //（旧版实体 = 底部长钮同入口）。
    click_label(&mut h, "＋ 便签");
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签内容")
        .set_text_value_accesskit("便签\n第 5 回合：T-34-85 换谢尔曼 +1 费，是否值得？");
    h.run_steps(2);
    click_label(&mut h, "确定");
    h.run();
    click_label(&mut h, "＋ 便签");
    h.run();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签内容")
        .set_text_value_accesskit("结论\n先手 5 费必出坦克，反制留给 B-17。");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签宽度")
        .set_text_value_accesskit("220");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "便签高度")
        .set_text_value_accesskit("120");
    h.run_steps(2);
    click_label(&mut h, "确定");
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 6, "场景前置：4 卡 + 2 便签");

    // 回选择工具（便签工具下点画布 = 再开弹窗，不会拖动对象）。
    click_label(&mut h, "选择");
    h.run_steps(2);

    let (note1, note2) = with_app(&h, |a| {
        let ids: Vec<String> = a
            .board
            .data
            .objects
            .iter()
            .filter_map(|o| match o {
                kz_core::BoardObject::Note(note) => Some(note.note_id.clone()),
                _ => None,
            })
            .collect();
        (ids[0].clone(), ids[1].clone())
    });

    // 便签摆位（样机 09：「便签」右中、「结论」下中；便签落在视口中心错位处，
    // 按下点 = 中心上方 30px 在便签内，命中取最上层 = 便签）。
    let n1_idx = note_index(&h, 0);
    let n2_idx = note_index(&h, 1);
    let note1_c = Pos2::new(cv.right() - 290.0, ccy + 140.0);
    let note2_c = Pos2::new(cv.right() - 530.0, ccy + 250.0);
    move_object(&mut h, n1_idx, note1_c, cv);
    move_object(&mut h, n2_idx, note2_c, cv);

    // 链接（B6；产品 68 真流程）：链接工具 → 点便签 A → 点便签 B → 成链。
    click_label(&mut h, "链接");
    h.run_steps(2);
    click_at(&mut h, note1_c);
    h.run_steps(2);
    click_at(&mut h, note2_c);
    h.run_steps(2);
    let link = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .find_map(|o| match o {
                kz_core::BoardObject::Link(l) => Some(l.clone()),
                _ => None,
            })
            .expect("场景前置：链接应在")
    });
    assert_eq!(link.from_note, note1, "链接起点 = 便签 A");
    assert_eq!(link.to_note, note2, "链接终点 = 便签 B");

    // 回选择工具（样机 09：选择黑底）→ 800ms 无新操作自动落库（T60 口径）。
    click_label(&mut h, "选择");
    h.run_steps(60);
    let saved = with_app(&h, |a| {
        let id = a.board.loaded_id.clone().expect("板 id");
        a.store
            .as_ref()
            .unwrap()
            .board_get(&id)
            .expect("板已落库")
            .unwrap()
            .data
            .objects
            .len()
    });
    assert_eq!(
        saved, 7,
        "自动保存后库里应 7 对象（4 卡 + 2 便签 + 1 链接）"
    );

    // 清拖动遗留的选中态（点空白 = 空点清除）+ 等 toast 淡出（M-03 3.4s）。
    click_at(&mut h, Pos2::new(cl + 100.0, cb - 50.0));
    h.run_steps(210);

    // 全景取证（B1 标签行 / B2 工具面板 / B3 画布 / B4 倾斜卡 / B5 便签 / B6 链接）；
    // 指针先停到空白处（kittest 在指针处画光标，压住对象会污染取证图）。
    h.hover_at(Pos2::new(100.0, 660.0));
    h.run_steps(1);
    save(&mut h, "m7_closure_scene.png");

    // B4 选中态：点选 T-34-85 → 四角角标（角标随旋转落位）。
    click_at(&mut h, Pos2::new(cl + 200.0, ct + 190.0));
    h.run_steps(1);
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert_eq!(sel, vec![0], "取证前置：点选 T-34-85");
    h.hover_at(Pos2::new(100.0, 660.0));
    h.run_steps(1);
    save(&mut h, "m7_closure_b4_selected.png");

    // B6 开态（产品 68）：加粗虚线流动 + 其它内容变淡（M-15 运行中 → 定步数点击）。
    click_label_raw(&mut h, "链接视图：关");
    h.run_steps(2);
    h.hover_at(Pos2::new(100.0, 660.0));
    h.run_steps(1);
    save(&mut h, "m7_closure_b6_link_view_on.png");
    click_label_raw(&mut h, "链接视图：开");
    h.run();
}

// ===== T56r：面板照抄原版 + 三栏化 =====
// 对照：旧版 boards.js 866–882（面板 DOM）+ pages.css 602–644（212 宽 / 两列组 /
// 高 32 / 组间底线 / disabled 置灰）+ schemes/A.css 944–948（.on 黑底白字）；
// 修订二三栏（左 212 全高 / 右 253 全高 / 标签行贴顶 / 页头删除、错误迁行）。

/// 面板结构（旧版形态）：钮集合齐全 + 视觉 y 序 = 旧版 DOM 序 + 组间分隔线 +
/// 撤销 / 前进 / 删除选中置灰联动（空栈 / 空选）。
#[test]
fn t56r_panel_structure_order_groups() {
    let mut h = board_harness("t56r-structure");
    h.run();

    // 钮集合（旧版全量：撤销/前进/着色/两组工具/删除选中/底部长钮/hint）。
    for label in [
        "↶ 撤销",
        "↷ 前进",
        "着色",
        "选择",
        "导入卡牌",
        "导入图片",
        "删除选中",
        "文字",
        "画笔",
        "橡皮擦",
        "直线",
        "基本图形",
        "链接",
        "＋ 便签",
        "白板导出 PNG",
        "橡皮擦只擦除画笔、文字、直线与基本图形；便签与图片不会被擦除。",
    ] {
        assert_label(&mut h, label);
    }

    // 视觉顺序（y 序 = 旧版 DOM 序；同组两列同排 → 组间比 y、组内比 x）。
    let top = |label: &str| h.get_by_label(label).rect().top();
    let left = |label: &str| h.get_by_label(label).rect().left();
    // 组间（上一组 y < 下一组 y）。
    let rows: [(&str, &str); 6] = [
        ("着色", "选择"),        // 着色区 → 组 1 首行
        ("选择", "导入图片"),    // 组 1 行 0 → 行 1
        ("导入图片", "文字"),    // 组 1 → 组 2
        ("文字", "橡皮擦"),      // 组 2 行 0 → 行 1
        ("橡皮擦", "基本图形"),  // 组 2 行 1 → 行 2
        ("基本图形", "＋ 便签"), // 组 2 → 底部长钮（便签在导出上方）
    ];
    for (a, b) in rows {
        assert!(
            top(a) < top(b),
            "面板顺序应 {a} 在 {b} 上方（{} vs {}）",
            top(a),
            top(b)
        );
    }
    assert!(
        top("白板导出 PNG") < top("橡皮擦只擦除画笔、文字、直线与基本图形；便签与图片不会被擦除。"),
        "导出长钮应在 hint 上方"
    );
    // 组内两列（grid 1fr 1fr）：左列 x < 右列 x。
    for (l, r) in [
        ("选择", "导入卡牌"),
        ("导入图片", "删除选中"),
        ("文字", "画笔"),
    ] {
        assert!(
            left(l) < left(r),
            "组内两列应 {l} 在左、{r} 在右（{} vs {}）",
            left(l),
            left(r)
        );
    }

    // 组间分隔线（pages.css .tool-group border-bottom = line-soft 灰）：
    // 撤销钮底 +7 = 分隔线 y；组 2 为末组（:last-of-type）无底线。
    let undo_r = h.get_by_label("↶ 撤销").rect();
    let img = h.render().expect("渲染");
    let px = img.get_pixel(100, (undo_r.bottom() + 7.0) as u32).0;
    assert!(
        pixel_near(px, [0xE6, 0xE6, 0xE6]),
        "撤销组下应有 line-soft 分隔线，实测 {px:?}"
    );
    let del_r = h.get_by_label("删除选中").rect();
    let px = img.get_pixel(100, (del_r.bottom() + 7.0) as u32).0;
    assert!(
        pixel_near(px, [0xE6, 0xE6, 0xE6]),
        "组 1 下应有分隔线，实测 {px:?}"
    );
    let shape_r = h.get_by_label("基本图形").rect();
    let px = img.get_pixel(100, (shape_r.bottom() + 7.0) as u32).0;
    assert!(
        pixel_near(px, [255, 255, 255]),
        "组 2 是末组不应有分隔线，实测 {px:?}"
    );

    // 置灰联动：空栈撤销 / 前进置灰、空选删除选中置灰。
    assert!(
        h.get_by_label("↶ 撤销").accesskit_node().is_disabled(),
        "空栈撤销应置灰"
    );
    assert!(
        h.get_by_label("↷ 前进").accesskit_node().is_disabled(),
        "空栈前进应置灰"
    );
    assert!(
        h.get_by_label("删除选中").accesskit_node().is_disabled(),
        "空选删除选中应置灰"
    );
}

/// 撤销 / 前进钮真点击 = Ctrl+Z/Y 同一出口：加对象 → 撤销钮可点 → 点后对象消失 +
/// 置灰回空栈态 → 前进钮可点 → 点后对象回来。
#[test]
fn t56r_undo_redo_buttons_drive_history() {
    let mut h = board_harness("t56r-undo-redo");
    h.run();
    with_app_mut(&h, |a| {
        a.board.add_object(rect((300.0, 200.0), (120.0, 80.0)))
    });
    h.run();
    assert!(
        !h.get_by_label("↶ 撤销").accesskit_node().is_disabled(),
        "有撤销步后撤销钮应可点"
    );

    click_label(&mut h, "↶ 撤销");
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "撤销钮点击应真撤（= Ctrl+Z 出口）");
    assert!(
        h.get_by_label("↶ 撤销").accesskit_node().is_disabled(),
        "撤光后撤销钮应回置灰"
    );
    assert!(
        !h.get_by_label("↷ 前进").accesskit_node().is_disabled(),
        "有重做步后前进钮应可点"
    );

    click_label(&mut h, "↷ 前进");
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 1, "前进钮点击应真重做（= Ctrl+Y 出口）");
}

/// 删除选中钮：选中 2 便签（挂一条链接）→ 点 → 删光 + 级联删链接（Delete 同
/// 路径）→ Ctrl+Z 找回。
#[test]
fn t56r_delete_selected_button_with_cascade_undo() {
    let mut h = board_harness("t56r-delete-selected");
    h.run();
    with_app_mut(&h, |a| {
        a.board.add_object(note("n_del_a", (300.0, 200.0)));
        a.board.add_object(note("n_del_b", (700.0, 400.0)));
        a.board
            .add_object(kz_core::BoardObject::Link(kz_core::board::LinkObj {
                from_note: "n_del_a".to_owned(),
                to_note: "n_del_b".to_owned(),
                bidirectional: false,
            }));
        a.board.selected = vec![0, 1];
    });
    h.run();
    click_label(&mut h, "删除选中");

    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 0, "删除选中应删光便签并级联删链接");
    let sel = with_app(&h, |a| a.board.selected.clone());
    assert!(sel.is_empty(), "删除后选中应清空");

    // Ctrl+Z 找回（删除 + 级联 = 一条撤销）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let n = with_app(&h, |a| a.board.data.objects.len());
    assert_eq!(n, 3, "Ctrl+Z 应找回两便签 + 链接");
}

/// 对齐面板：选中 <2 不显示；≥2 显示六 mini 钮；点「左对齐」三对象 x 全等
/// （参照 = 选中集整体包围盒）；一条撤销找得回；「顶对齐」y 全等。
#[test]
fn t56r_align_panel_geometric_actions() {
    let mut h = board_harness("t56r-align");
    h.run();
    with_app_mut(&h, |a| {
        for obj in three_rects() {
            a.board.add_object(obj);
        }
    });
    h.run();

    // 单选：对齐面板不显示。
    with_app_mut(&h, |a| a.board.selected = vec![0]);
    h.run();
    assert!(
        h.query_by_label("左对齐").is_none(),
        "单选时对齐面板不应显示"
    );

    // 全选：六钮出现；点「左对齐」→ 三个对象 x 全等（= 最左对象左缘 200）。
    with_app_mut(&h, |a| a.board.selected = vec![0, 1, 2]);
    h.run();
    for label in [
        "左对齐",
        "水平居中",
        "右对齐",
        "顶对齐",
        "垂直居中",
        "底对齐",
    ] {
        assert_label(&mut h, label);
    }
    click_label(&mut h, "左对齐");
    let xs = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => s.pos.x,
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    assert!(
        xs.iter().all(|&x| (x - 200.0).abs() < 1e-3),
        "左对齐后 x 应全等 200，实测 {xs:?}"
    );

    // 一条撤销找得回（对齐前原 x：200 / 820 / 1050）。
    h.key_press_modifiers(Modifiers::CTRL, egui::Key::Z);
    h.run();
    let xs = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => s.pos.x,
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(xs, vec![200.0, 820.0, 1050.0], "Ctrl+Z 应回到对齐前");

    // 顶对齐 → y 全等（= 最高对象顶缘 150）。
    with_app_mut(&h, |a| a.board.selected = vec![0, 1, 2]);
    h.run();
    click_label(&mut h, "顶对齐");
    let ys = with_app(&h, |a| {
        a.board
            .data
            .objects
            .iter()
            .map(|o| match o {
                kz_core::BoardObject::Shape(s) => s.pos.y,
                _ => unreachable!(),
            })
            .collect::<Vec<_>>()
    });
    assert!(
        ys.iter().all(|&y| (y - 150.0).abs() < 1e-3),
        "顶对齐后 y 应全等 150，实测 {ys:?}"
    );
}

/// 底部长钮区：「＋ 便签」开便签弹窗（W 键同入口）；「白板导出 PNG」与标签行
/// 导出同流程（空板 = 同一 toast 口径）。
#[test]
fn t56r_long_buttons_note_and_export() {
    let mut h = board_harness("t56r-long-buttons");
    h.run();

    // 白板导出 PNG（空板）：与标签行导出同出口 requested_export → 空板 toast。
    click_label(&mut h, "白板导出 PNG");
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert_eq!(
        toast.as_deref(),
        Some("白板为空，无法导出"),
        "长钮导出应走标签行同流程（空板口径）"
    );

    // ＋ 便签：弹窗直接打开（W 键同入口）→ Esc 关。
    click_label(&mut h, "＋ 便签");
    assert!(
        h.query_by_label("便签内容").is_some(),
        "＋ 便签长钮应打开便签弹窗"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("便签内容").is_none(), "Esc 应关闭便签弹窗");
}

/// 工具栏跟随卡牌库，标签行和画布延伸至页面右侧。
#[test]
fn board_two_column_geometry() {
    let mut h = board_harness("t56r-geometry");
    h.run();

    let (panel, tab, canvas) = with_app(&h, |a| {
        (
            a.board.panel_rect,
            a.board.tab_row_rect,
            a.board.canvas_viewport,
        )
    });
    // 根 ui 带 8px 页边距（全程既有一致行为）：页面区 = [8,1432]×[40,786]
    //（顶栏展开 32 从 40 起被面板消费——顶栏下缘 = 40）。
    // 左栏 = 工具面板 全高（顶 = 顶栏下缘、底 = 页底）。
    assert_near("左栏宽", panel.width(), kz_app::style::SIDE_FILTER_W, 0.5);
    assert_near("左栏左缘", panel.left(), 8.0, 0.5);
    assert_near("左栏顶", panel.top(), 40.0, 0.5);
    assert_near("左栏底", panel.bottom(), 786.0, 0.5);
    assert_near("标签行顶", tab.top(), 40.0, 0.5);
    assert_near("标签行左", tab.left(), panel.right(), 0.5);
    assert_near("标签行右", tab.right(), 1432.0, 0.5);
    assert_near("标签行高", tab.height(), 32.0, 0.5);
    // 画布 = 标签行下、左右留白（小 gap 8、底留白 16）。
    assert_near("画布左", canvas.left(), panel.right() + 8.0, 0.5);
    assert_near("画布右", canvas.right(), 1424.0, 0.5);
    assert_near("画布顶", canvas.top(), 80.0, 0.5);
    assert_near("画布底", canvas.bottom(), 770.0, 0.5);

    // 页头已删：树上不应再有「N 对象」计数（页头残留哨兵）。
    assert!(
        !h.query_all_by_label_contains("对象").any(|_| true),
        "页头删除后不应存在计数文本"
    );

    // 右栏左边框已按需求方 2026-12-17 拍板去掉（探针：右栏左缘 x=1179 列
    // = 纯 BG 白，不再有 hair 线）。
    let img = h.render().expect("渲染");
    let px = img.get_pixel(1179, 400).0;
    assert!(
        pixel_near(px, [255, 255, 255]),
        "右栏左缘不应再有 hair 边框（需求方拍板去掉），实测 {px:?}"
    );
    // 面板右缘 = 墨线（A.css .board-tools border-right ink；画在栏内末列）。
    let px = img.get_pixel(panel.right() as u32 - 1, 400).0;
    assert!(pixel_near(px, [0, 0, 0]), "左栏右缘应为墨线，实测 {px:?}");
}

/// 功能区切换键：下拉开合（树上节点数变化 + 点当前项收起、无 toast）+ 占位
/// toast（非当前项；表内暂无第二项可点——直驱占位路径）。
#[test]
fn t56r_feature_switch_dropdown() {
    let mut h = board_harness("t56r-feature-switch");
    h.run();

    // 收起态：树上「测评白板」= 顶栏导航 + 左栏切换键 = 2 个。
    let nav_and_switch = h.query_all_by_label("测评白板").count();
    assert_eq!(nav_and_switch, 2, "收起态应只有导航 + 切换键两个节点");

    // 点切换键（左栏顶部：面板 x 18–210、顶栏下 50–82）→ 下拉展开（+1 项）。
    click_at(&mut h, Pos2::new(100.0, 66.0));
    h.run();
    let count = h.query_all_by_label("测评白板").count();
    assert_eq!(count, 3, "下拉展开后应多出功能区项（当前仅测评白板一项）");

    // 点当前项 = 收起（无 toast）。
    click_at(&mut h, Pos2::new(100.0, 98.0));
    h.run();
    let count = h.query_all_by_label("测评白板").count();
    assert_eq!(count, 2, "点当前项应收起下拉");
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert_eq!(toast, None, "当前项不应弹占位 toast");

    // 占位分支：非当前项 = toast「该功能区尚未开放」。
    with_app_mut(&h, |a| a.board.select_feature(1));
    h.run();
    let toast = with_app(&h, |a| a.toast.last_text().map(str::to_owned));
    assert_eq!(
        toast.as_deref(),
        Some("该功能区尚未开放"),
        "非当前项应弹占位 toast"
    );
}

/// 错误行迁移：op_error 出现 = 标签行正下方占行（画布下移 18），清空 = 不占位。
#[test]
fn t56r_error_line_below_tab_row() {
    let mut h = board_harness("t56r-error-line");
    h.run();
    let top0 = with_app(&h, |a| a.board.canvas_viewport.top());

    with_app_mut(&h, |a| {
        a.board.op_error = Some("保存失败：测试注入".to_owned())
    });
    h.run();
    let top1 = with_app(&h, |a| a.board.canvas_viewport.top());
    assert_near("错误行应占行（画布下移）", top1 - top0, 18.0, 0.5);
    assert!(
        h.query_by_label("保存失败：测试注入").is_some(),
        "错误信息应在无障碍树可见（不能静默）"
    );
    // 错误行位置 = 标签行正下方（标签行底 72 → 错误行 [72, 90]）。
    let err_r = h.get_by_label("保存失败：测试注入").rect();
    assert_near("错误行顶=标签行底", err_r.top(), 72.0, 0.5);

    // 清空 → 不占位（画布回原位、文本消失）。
    with_app_mut(&h, |a| a.board.op_error = None);
    h.run();
    let top2 = with_app(&h, |a| a.board.canvas_viewport.top());
    assert_near("清空后画布应回原位", top2, top0, 0.5);
    assert!(
        h.query_by_label("保存失败：测试注入").is_none(),
        "清空后错误行不应残留"
    );
}
