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

/// 一组固定矩形 + 一张默认便签（占位渲染口径）。x 全部 ≥240——T56 起画布左缘
/// = 200（工具面板让位），避免样例对象被画布左边缘裁切。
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
        shape((240.0, 160.0), (160.0, 100.0)),
        shape((520.0, 300.0), (140.0, 90.0)),
        shape((800.0, 180.0), (120.0, 80.0)),
        BoardObject::Note(NoteObj {
            note_id: "n_t55".to_owned(),
            content: "便签".to_owned(),
            pos: Pt { x: 440.0, y: 480.0 },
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

/// T58 画笔 / 直线 / 三种图形 / 文字的已落板形态：笔迹折线（宽 4）、直线（宽 3）、
/// 矩形 / 三角形 / 圆形（描边 2px + 15% 填充）、一行文字（18px）。
#[test]
fn board_t58_draw_forms() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Draw(DrawObj {
            points: vec![
                Pt { x: 240.0, y: 500.0 },
                Pt { x: 280.0, y: 470.0 },
                Pt { x: 330.0, y: 480.0 },
                Pt { x: 380.0, y: 450.0 },
                Pt { x: 430.0, y: 470.0 },
                Pt { x: 470.0, y: 500.0 },
            ],
            ..DrawObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Line(LineObj {
            p1: Pt { x: 520.0, y: 560.0 },
            p2: Pt { x: 700.0, y: 440.0 },
            ..LineObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Rect,
            pos: Pt { x: 240.0, y: 160.0 },
            size: Size { w: 120.0, h: 90.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Triangle,
            pos: Pt { x: 420.0, y: 170.0 },
            size: Size { w: 120.0, h: 100.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Shape(ShapeObj {
            shape: kz_core::ShapeKind::Circle,
            pos: Pt { x: 600.0, y: 180.0 },
            size: Size { w: 110.0, h: 110.0 },
            ..ShapeObj::default()
        }));
        a.board.add_object(kz_core::BoardObject::Text(TextObj {
            content: "组合有解".to_owned(),
            pos: Pt { x: 260.0, y: 300.0 },
            ..TextObj::default()
        }));
    });
    h.run(); // settle：M-01 淡入走完（坑 #78：拍前必跑）
    h.snapshot("board_t58_draw_forms");
}

/// T58 橡皮工具形态：橡皮选中（黑底）+ 半径子面板（旧版 eraserPanel：5–80px
/// 默认 20），板上留一笔迹供对照。
#[test]
fn board_t58_eraser_panel() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Draw(DrawObj {
            points: vec![
                Pt { x: 300.0, y: 300.0 },
                Pt { x: 380.0, y: 330.0 },
                Pt { x: 460.0, y: 300.0 },
                Pt { x: 540.0, y: 340.0 },
            ],
            ..DrawObj::default()
        }));
        a.board.tool = kz_app::pages::board::tools::Tool::Eraser;
    });
    h.run(); // settle：M-01 淡入走完（坑 #78：拍前必跑）
    h.snapshot("board_t58_eraser_panel");
}

/// T57 便签 / 卡牌 / 链接落板形态（B4 / B5 / B6）：便签 = 内衬填充 + 框线 2px +
/// 首行标题（粗）+ 正文（样机 09 视觉）；卡牌 = 旋转灰块（no-media 确定性口径，
/// 坑 #58——灰底布局锁形合法）+ 可选描边；链接 = 细虚线曲线淡色垫底（视图关态）。
/// 标签行右端含「链接视图：关」（T57 新钮）。
#[test]
fn board_t57_note_card_link_form() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        // 卡牌在前（叠放下层），便签放卡牌之外——样例互不叠盖（首版实拍卡牌
        // 压住便签标题，重排）。
        a.board.add_object(kz_core::BoardObject::Card(CardObj {
            card_id: "7Z".to_owned(),
            pos: Pt { x: 260.0, y: 160.0 },
            size: Size {
                w: 220.0,
                h: 220.0 * kz_app::widgets::card_tile::IMG_RATIO,
            },
            rotation: -12.0,
            color: None,
        }));
        a.board.add_object(kz_core::BoardObject::Card(CardObj {
            card_id: "7Z".to_owned(),
            pos: Pt { x: 500.0, y: 200.0 },
            size: Size {
                w: 220.0,
                h: 220.0 * kz_app::widgets::card_tile::IMG_RATIO,
            },
            rotation: 6.0,
            color: Some(kz_core::COLOR_BLACK.to_owned()),
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_t57a".to_owned(),
            content: "便签\n第 5 回合：T-34-85 换谢尔曼 +1 费，是否值得？".to_owned(),
            pos: Pt { x: 880.0, y: 200.0 },
            size: Size { w: 240.0, h: 160.0 },
            fill: "#F4F1EA".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_t57b".to_owned(),
            content: "结论\n先手 5 费必出坦克，反制留给 B-17。".to_owned(),
            pos: Pt { x: 560.0, y: 590.0 },
            size: Size { w: 220.0, h: 120.0 },
            fill: "#F3D9A4".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board.add_object(kz_core::BoardObject::Link(LinkObj {
            from_note: "n_t57a".to_owned(),
            to_note: "n_t57b".to_owned(),
            bidirectional: true,
        }));
    });
    h.run(); // settle：M-01 淡入走完（坑 #78：拍前必跑）
    h.snapshot("board_t57_note_card_link_form");
}

/// T57 链接视图开（产品 68 / M-15）：链接加粗虚线满色 + 箭头，其它内容层变淡
/// （alpha 0.35）。虚线相位 = 纯时间函数且动效自持重绘（run() 永不收敛，实测坑
/// max_steps panic）→ 确定性拍法 = 对象注入（开关未开）→ run_steps(100) 推时钟
/// 越过 M-01 淡入（切页刻 t=1.0 + 300ms；淡入没走完就拍 = 整页透明，首版实拍
/// 踩到黑底空图，坑 #78 同型）→ 开开关 → run_steps(2) 定步拍：相位 = 帧数 × dt
/// 固定，可复现。
#[test]
fn board_t57_link_view_on() {
    let mut h = harness_with(
        egui::vec2(1440.0, 794.0),
        load_official().expect("官方数据加载失败"),
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(Vec::new()),
        Some(PathBuf::from(".kittest-no-media")),
        Some(1.0 / 60.0), // 固定步长：相位 = 帧数 × dt，定步拍确定性的前提
        None,
        None,
    );
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        use kz_core::board::*;
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_t57a".to_owned(),
            content: "便签\n第 5 回合：换谢尔曼是否值得？".to_owned(),
            pos: Pt { x: 620.0, y: 430.0 },
            size: Size { w: 240.0, h: 160.0 },
            fill: "#F4F1EA".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board.add_object(kz_core::BoardObject::Note(NoteObj {
            note_id: "n_t57b".to_owned(),
            content: "结论\n先手 5 费必出坦克。".to_owned(),
            pos: Pt { x: 900.0, y: 560.0 },
            size: Size { w: 220.0, h: 120.0 },
            fill: "#F3D9A4".to_owned(),
            frame_color: kz_core::COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }));
        a.board.add_object(kz_core::BoardObject::Link(LinkObj {
            from_note: "n_t57a".to_owned(),
            to_note: "n_t57b".to_owned(),
            bidirectional: false,
        }));
    });
    h.run_steps(100); // 时钟 1.667s：M-01 淡入（1.0 起 300ms）已走完，动效未开可安全定步
    with_app_mut(&h, |a| a.board.link_view = true);
    h.run_steps(2); // 定步（动效自持重绘不能 run()：步数固定 = 相位固定）
    h.snapshot("board_t57_link_view_on");
}

/// T57「添加便签」浮层（产品 67）：左表单（内容 / 宽高 / 内衬 6 色 / 框线 11 色）
/// + 右侧实时预览（旧版 note-dialog 版式）。
#[test]
fn board_t57_note_modal() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| {
        a.board.open_note_modal(1.0);
        a.board.note_buf.content = "先手抢场面对".to_owned();
        a.board.note_buf.w = "300".to_owned();
        a.board.note_buf.h = "200".to_owned();
        a.board.note_buf.fill = "#D9E6D3".to_owned();
        a.board.note_buf.frame = "#1E3A8A".to_owned();
    });
    h.run();
    h.snapshot("board_t57_note_modal");
}

/// T57「导入卡牌」选卡浮层（旧版 card-picker）：搜索框 + 6 列卡网格
/// （no-media = 灰底瓦片，确定性布局骨架）。
#[test]
fn board_t57_card_picker() {
    let mut h = board_snap_harness();
    goto_board(&mut h);
    with_app_mut(&h, |a| a.board.open_card_picker(1.0));
    h.run();
    h.snapshot("board_t57_card_picker");
}

// ===== T59：外部图片对象形态（真实纹理加载）=====
// 带库 harness：临时图（纯红 128×64 PNG）经 store 落盘 + 对象注入（导入管线本身 =
// board_page.rs 真拖入用例，这里锁**纹理就绪后的落板形态**）；轮询 `icon_loaded`
// 到真值再拍（坑 #71「等真落地」口径——纹理走 icons 通道异步，就绪 = 确定性终态）。

/// T59 图片对象形态：白描边 + 真实图片纹理（红块）+ 选中角标同帧（B4 形态对照）。
#[test]
fn board_t59_image_object() {
    // 临时图（CARGO_TARGET_TMPDIR + pid 防撞，坑 #75 口径）。
    let img_path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("kz-snap-img-{}-128x64.png", std::process::id()));
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        128,
        64,
        image::Rgb([255, 0, 0]),
    ))
    .write_to(
        &mut std::io::Cursor::new(&mut png_bytes),
        image::ImageFormat::Png,
    )
    .unwrap();
    std::fs::write(&img_path, &png_bytes).unwrap();
    let sha = kz_core::sha256_hex(&png_bytes);

    // 临时库（TempDbGuard 寿命绑 harness）+ 真落盘 + 资产行（导入管线落库侧）。
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "kz-snap-board-img-{}-{}",
        std::process::id(),
        sha
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let mut store = kz_store::Store::open(&temp.join("user.db")).expect("临时库");
    let board_id = kz_store::new_board_id();
    store
        .board_insert(&kz_core::Board {
            id: board_id.clone(),
            title: "测评白板 1".to_owned(),
            data: kz_core::BoardData::default(),
            sort_order: 0,
            created_at: "2026-12-16T08:00:00Z".to_owned(),
            updated_at: "2026-12-16T08:00:00Z".to_owned(),
        })
        .unwrap();
    store
        .board_asset_put(&board_id, &sha, "png", &png_bytes)
        .unwrap();
    let guard = Arc::new(TempDbGuard(temp));

    let mut h = harness_with(
        egui::vec2(1440.0, 794.0),
        load_official().expect("官方数据加载失败"),
        AppState {
            last_page: Some("cards".into()),
            ..AppState::default()
        },
        Some(Vec::new()),
        Some(PathBuf::from(".kittest-no-media")),
        None,
        Some(store),
        Some(guard),
    );
    goto_board(&mut h);
    h.run(); // ensure_board 先跑（载入库中板），再注入——否则首帧重载会清掉注入对象
    with_app_mut(&h, |a| {
        // 注入图片对象（导入管线的入板侧结果同形态：默认白描边、保比例落板）。
        a.board
            .add_object(kz_core::BoardObject::Image(kz_core::board::ImageObj {
                sha256: sha.clone(),
                pos: kz_core::board::Pt { x: 400.0, y: 200.0 },
                size: kz_core::board::Size { w: 128.0, h: 64.0 },
                rotation: 0.0,
                color: Some("#FFFFFF".to_owned()),
            }));
        a.board.image_exts.insert(sha.clone(), "png".to_owned());
        a.board.selected = vec![0];
    });
    // 轮询纹理真就绪（icons 通道异步；200 帧 ≈ 3.3s 远超一次文件解码）。
    let key = format!("boardimg:{0}:{1}", board_id, sha);
    let mut ready = false;
    for _ in 0..200 {
        h.run();
        if with_app(&h, |a| a.media.icon_loaded(&key)) {
            ready = true;
            break;
        }
    }
    assert!(ready, "200 帧内图片纹理应就绪（icons 通道真实加载）");
    h.run();
    h.snapshot("board_t59_image_object");
}
