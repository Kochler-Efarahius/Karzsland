//! 测评白板页快照（T55）：页头（标题 / 计数 / 缩放比）+ 画布（细边框 + 矩形对象
//! + 便签占位）与选中四角角标态（B3 / B4）。
//!
//! 无库路径（store=None → ensure 不触发，工作副本内存态）——对象由测试注入，
//! 零时间戳零媒体，确定性口径。

use crate::harness::*;

use kz_app::pages::Page;

use kz_core::board::{NoteObj, Pt, ShapeObj, Size};
use kz_core::BoardObject;

fn board_snap_harness() -> Harness<'static, HeldApp> {
    harness_with(
        egui::vec2(1440.0, 794.0),
        load_official().expect("官方数据加载失败"),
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

fn goto_board(h: &mut Harness<'static, HeldApp>) {
    with_app_mut(h, |a| a.route.switch_to(Page::Board, 1.0));
}

/// 一组固定矩形 + 一张默认便签（占位渲染口径）。
fn sample_objects() -> Vec<BoardObject> {
    let shape = |pos: (f32, f32), size: (f32, f32)| {
        BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: pos.0, y: pos.1 },
            size: Size {
                w: size.0,
                h: size.1,
            },
            rotation: 0.0,
            color: kz_core::COLOR_BLACK.to_owned(),
        })
    };
    vec![
        shape((180.0, 160.0), (160.0, 100.0)),
        shape((480.0, 300.0), (140.0, 90.0)),
        shape((760.0, 180.0), (120.0, 80.0)),
        BoardObject::Note(NoteObj {
            note_id: "n_t55".to_owned(),
            content: "便签".to_owned(),
            pos: Pt { x: 420.0, y: 480.0 },
            size: Size { w: 240.0, h: 160.0 },
            ..NoteObj::default()
        }),
    ]
}

/// 页头 + 空白大画布细边框（B3）+ 三个矩形与一张便签。
#[test]
fn board_canvas_rects() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        for obj in sample_objects() {
            a.board.add_object(obj);
        }
    });
    h.run(); // settle：M-01 淡入走完（坑 #78：拍前必跑）
    h.snapshot("board_canvas_rects");
}

/// 选中态（B4）：选中第一个矩形 → 四角黑角标 + 细描边圈。
#[test]
fn board_canvas_selected_handles() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        for obj in sample_objects() {
            a.board.add_object(obj);
        }
        a.board.selected = vec![0]; // 直接置选中（视觉态；交互路径在 board_page.rs 锁）
    });
    h.run();
    h.snapshot("board_canvas_selected_handles");
}

/// T56 标签行 + 工具面板形态（B1/B2）：画笔选中（黑底）+ 着色小面板展开
/// （只黑一格，决策 #105）。无库路径 → 新建 / 重命名 / 删除 / 导出 PNG 置灰。
#[test]
fn board_tab_row_tools_panel() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        for obj in sample_objects() {
            a.board.add_object(obj);
        }
        a.board.tool = kz_app::pages::board::tools::Tool::Pen;
        a.board.color_open = true;
    });
    h.run(); // settle：M-01 淡入走完（坑 #78：拍前必跑）
    h.snapshot("board_tab_row_tools_panel");
}
