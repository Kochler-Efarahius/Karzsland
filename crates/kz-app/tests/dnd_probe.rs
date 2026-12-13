//! T34 · 拖拽可行性探针（**不进主程序**，仅测试构建；`#[ignore]` 显式运行）。
//!
//! 目的：用 egui 0.38 的真实输入管线验证编辑器要用的五件事——
//! 1. 候选网格（自绘滚动区）→ 卡组清单（另一个自绘滚动区）能拖入；
//! 2. 源滚动区滚动后仍能拖（跨滚动区域，payload 是 Context 级）；
//! 3. 拖到清单上下边缘时能自动滚动（内置无此能力，本探针自管）；
//! 4. 置灰项拖不动（不挂 `dnd_drag_source` → 无 payload）；
//! 5. 从清单拖到面板外 = 移除一张（旧版口径）。
//!
//! 幽灵 = egui 内置 `Ui::dnd_drag_source`（Tooltip 层重绘源体并跟手，无缓动）；
//! 落点指示 = 自绘 2px 横线（内置不提供）。本文件只服务 T34 结论，
//! T37 落地后删或转成回归测试。
//!
//! 运行：`cargo test -p kz-app --test dnd_probe -- --ignored --nocapture`
//! 截图落 `docs/07-验收/M4-编辑器_deck-editor/shots/`（已 gitignore）。

use std::path::Path;
use std::sync::{Arc, Mutex};

use egui::{
    Align2, Color32, FontId, Id, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2,
};
use egui_kittest::Harness;

const GRID_X: f32 = 16.0;
const GRID_Y: f32 = 64.0;
const GRID_W: f32 = 720.0;
const GRID_H: f32 = 600.0;
const TILE_W: f32 = 112.0;
const TILE_H: f32 = 78.0;
const TILE_GAP: f32 = 8.0;
const COLS: usize = 6;
const GRID_ROWS: usize = 10;

const LIST_X: f32 = 780.0;
const LIST_Y: f32 = 64.0;
const LIST_W: f32 = 380.0;
const LIST_H: f32 = 600.0;
const ROW_H: f32 = 44.0;

/// 拖拽载荷：来源 + 卡 id（与编辑器将来的 `DragCard` 同构）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DragItem {
    id: usize,
    from_list: bool,
}

#[derive(Default)]
struct Probe {
    grid_scroll: f32,
    list_scroll: f32,
    /// 清单行（卡 id, 张数）。
    list: Vec<(usize, u8)>,
    drop_index: Option<usize>,
    payload: Option<DragItem>,
    /// 本场景内出现过的所有 payload（验证置灰项从未起拖）。
    payload_seen: Vec<DragItem>,
}

type Shared = Arc<Mutex<Probe>>;

fn grid_tile_rect(idx: usize, scroll: f32) -> Rect {
    let row = idx / COLS;
    let col = idx % COLS;
    Rect::from_min_size(
        Pos2::new(
            GRID_X + col as f32 * (TILE_W + TILE_GAP),
            GRID_Y - scroll + row as f32 * (TILE_H + TILE_GAP),
        ),
        Vec2::new(TILE_W, TILE_H),
    )
}

fn list_row_rect(idx: usize, scroll: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(LIST_X + 8.0, LIST_Y - scroll + idx as f32 * ROW_H),
        Vec2::new(LIST_W - 16.0, ROW_H - 6.0),
    )
}

fn draw_tile(ui: &mut Ui, idx: usize, enabled: bool) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(TILE_W, TILE_H), Sense::hover());
    draw_tile_at(ui, rect, idx, enabled);
    rect
}

fn draw_tile_at(ui: &mut Ui, rect: Rect, idx: usize, enabled: bool) {
    let p = ui.painter();
    let fill = if enabled {
        Color32::from_gray(242)
    } else {
        Color32::from_gray(212)
    };
    p.rect_filled(rect, 0.0, fill);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(60)),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("卡 {idx}"),
        FontId::proportional(14.0),
        if enabled {
            Color32::BLACK
        } else {
            Color32::from_gray(120)
        },
    );
    if !enabled {
        p.text(
            rect.center() + Vec2::new(0.0, 18.0),
            Align2::CENTER_CENTER,
            "置灰",
            FontId::proportional(11.0),
            Color32::from_gray(120),
        );
    }
}

fn draw_row(ui: &mut Ui, id: usize, count: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(LIST_W - 16.0, ROW_H - 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::from_gray(248));
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(200)),
        StrokeKind::Inside,
    );
    p.text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        Align2::LEFT_CENTER,
        format!("清单行 {id} ×{count}"),
        FontId::proportional(13.0),
        Color32::BLACK,
    );
}

/// 自绘滚动区（与 cards.rs `scroll_region` 同机制：视口裁剪 + 滚轮直改偏移）。
/// 本探针按内容总高显式钳制（绝对定位子件不扩张 `min_rect`）。
fn scroll_region(
    ui: &mut Ui,
    id: Id,
    offset: &mut f32,
    viewport: Rect,
    content_h: f32,
    add: impl FnOnce(&mut Ui, f32),
) {
    let max_off = (content_h - viewport.height()).max(0.0);
    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
    let hovered = ui
        .input(|i| i.pointer.latest_pos())
        .is_some_and(|p| viewport.contains(p));
    if hovered && wheel != 0.0 {
        *offset = (*offset - wheel).clamp(0.0, max_off);
    }
    *offset = offset.clamp(0.0, max_off);
    let mut content = ui.new_child(UiBuilder::new().max_rect(viewport));
    content.set_clip_rect(viewport);
    add(&mut content, *offset);
    // 浮动滚动条（只为看得出滚动位置，非验证项）。
    if max_off > 0.0 {
        let bar = Rect::from_min_max(
            Pos2::new(viewport.right() - 8.0, viewport.top() + 2.0),
            Pos2::new(viewport.right() - 3.0, viewport.bottom() - 2.0),
        );
        let shown = (viewport.height() / content_h).clamp(0.08, 1.0);
        let handle_h = bar.height() * shown;
        let handle = Rect::from_min_size(
            Pos2::new(
                bar.left(),
                bar.top() + (bar.height() - handle_h) * (*offset / max_off),
            ),
            Vec2::new(bar.width(), handle_h),
        );
        let p = ui.painter_at(viewport);
        p.rect_filled(bar, 2.0, Color32::from_gray(215));
        p.rect_filled(handle, 2.0, Color32::from_gray(90));
    }
    let _ = id;
}

fn probe_ui(ui: &mut Ui, shared: &mut Shared) {
    let mut st = shared.lock().unwrap();
    let ctx = ui.ctx().clone();
    let list_viewport = Rect::from_min_size(Pos2::new(LIST_X, LIST_Y), Vec2::new(LIST_W, LIST_H));

    // ── 帧首：松手帧统一判定落点 ──
    // 不在容器 Response 上调 `dnd_release_payload`：子件（清单行）覆盖指针时
    // `contains_pointer()` 为 false（egui 0.38 语义，见 Response::contains_pointer 文档），
    // 整区投放会漏。改用 Context 级 payload + 视口 rect 命中，行/空白区一视同仁。
    if ui.input(|i| i.pointer.any_released()) {
        if let Some(item) = egui::DragAndDrop::payload::<DragItem>(&ctx) {
            let ptr = ctx.pointer_interact_pos();
            let inside = ptr.is_some_and(|p| list_viewport.contains(p));
            if let Some(p) = ptr {
                if inside && !item.from_list {
                    if let Some(row) = st.list.iter_mut().find(|(id, _)| *id == item.id) {
                        row.1 = row.1.saturating_add(1);
                    } else {
                        // 按落点指示的位置插入（T37 的实现口径；不是简单追加）。
                        let idx = ((p.y - LIST_Y + st.list_scroll) / ROW_H)
                            .round()
                            .clamp(0.0, st.list.len() as f32)
                            as usize;
                        st.list.insert(idx, (item.id, 1));
                    }
                } else if !inside && item.from_list {
                    if let Some(pos) = st.list.iter().position(|(id, _)| *id == item.id) {
                        st.list[pos].1 = st.list[pos].1.saturating_sub(1);
                        if st.list[pos].1 == 0 {
                            st.list.remove(pos);
                        }
                    }
                }
            }
            egui::DragAndDrop::clear_payload(&ctx);
        }
    }
    st.payload = egui::DragAndDrop::payload::<DragItem>(&ctx).map(|p| *p);
    if let Some(p) = st.payload {
        if !st.payload_seen.contains(&p) {
            st.payload_seen.push(p);
        }
    } else {
        st.drop_index = None;
    }

    // ── 背景与标题 ──
    ui.painter().rect_filled(ui.max_rect(), 0.0, Color32::WHITE);
    ui.painter().text(
        Pos2::new(GRID_X, 36.0),
        Align2::LEFT_CENTER,
        "T34 探针 · 候选卡（滚动区 A，第 0/7/14… 项置灰）",
        FontId::proportional(13.0),
        Color32::BLACK,
    );
    ui.painter().text(
        Pos2::new(LIST_X, 36.0),
        Align2::LEFT_CENTER,
        "卡组清单（滚动区 B / 投放区）",
        FontId::proportional(13.0),
        Color32::BLACK,
    );

    // ── 左：候选网格（可滚动）──
    let grid_viewport = Rect::from_min_size(Pos2::new(GRID_X, GRID_Y), Vec2::new(GRID_W, GRID_H));
    let grid_content_h = GRID_ROWS as f32 * (TILE_H + TILE_GAP) - TILE_GAP;
    let mut plus_clicked: Option<usize> = None;
    scroll_region(
        ui,
        Id::unique("probe_grid"),
        &mut st.grid_scroll,
        grid_viewport,
        grid_content_h,
        |ui, scroll| {
            for idx in 0..GRID_ROWS * COLS {
                let rect = grid_tile_rect(idx, scroll);
                if !grid_viewport.intersects(rect) {
                    continue; // 视口外的项不画：验证「源滚出视口后拖拽仍活」
                }
                let enabled = idx % 7 != 0;
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    if enabled {
                        ui.dnd_drag_source(
                            Id::unique(("probe_tile", idx)),
                            DragItem {
                                id: idx,
                                from_list: false,
                            },
                            |ui| {
                                draw_tile(ui, idx, true);
                            },
                        );
                    } else {
                        // 置灰：只 hover，不挂拖源 → 永远没有 payload。
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::new(TILE_W, TILE_H), Sense::hover());
                        draw_tile_at(ui, r, idx, false);
                    }
                });
                // 「+」是拖源之上另注册的独立点击件（后注册 = 命中优先）：
                // 验证 T36/T37 的「点 + 加一张」与「拖整张加入」能并存。
                if enabled {
                    let plus = Rect::from_min_size(
                        Pos2::new(rect.right() - 22.0, rect.top() + 2.0),
                        Vec2::splat(18.0),
                    );
                    ui.scope_builder(UiBuilder::new().max_rect(plus), |ui| {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r, 0.0, Color32::BLACK);
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(14.0),
                            Color32::WHITE,
                        );
                        if resp.clicked() {
                            plus_clicked = Some(idx);
                        }
                    });
                }
            }
        },
    );
    if let Some(id) = plus_clicked {
        if let Some(row) = st.list.iter_mut().find(|(cid, _)| *cid == id) {
            row.1 = row.1.saturating_add(1);
        } else {
            st.list.push((id, 1));
        }
    }

    // ── 右：清单（可滚动 / 行可拖出）──
    let list_content_h = st.list.len().max(1) as f32 * ROW_H;
    let rows: Vec<(usize, u8)> = st.list.clone();
    scroll_region(
        ui,
        Id::unique("probe_list"),
        &mut st.list_scroll,
        list_viewport,
        list_content_h,
        |ui, scroll| {
            for (idx, (id, count)) in rows.iter().enumerate() {
                let rect = list_row_rect(idx, scroll);
                if !list_viewport.intersects(rect) {
                    continue;
                }
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.dnd_drag_source(
                        Id::unique(("probe_row", *id)),
                        DragItem {
                            id: *id,
                            from_list: true,
                        },
                        |ui| draw_row(ui, *id, *count),
                    );
                });
            }
        },
    );

    // ── 落点指示（自绘）+ 边缘自动滚动（自管）──
    if st.payload.is_some() {
        if let Some(ptr) = ctx.pointer_interact_pos() {
            if list_viewport.contains(ptr) {
                let idx = ((ptr.y - LIST_Y + st.list_scroll) / ROW_H)
                    .round()
                    .clamp(0.0, st.list.len() as f32) as usize;
                st.drop_index = Some(idx);
                let y = LIST_Y + idx as f32 * ROW_H - st.list_scroll;
                let p = ui.painter_at(list_viewport);
                p.line_segment(
                    [
                        Pos2::new(LIST_X + 4.0, y),
                        Pos2::new(LIST_X + LIST_W - 12.0, y),
                    ],
                    Stroke::new(2.0, Color32::BLACK),
                );
            } else {
                st.drop_index = None;
            }
            let edge = 24.0;
            let max_scroll = (st.list.len().max(1) as f32 * ROW_H - LIST_H).max(0.0);
            let mut scrolled = false;
            if ptr.y > list_viewport.bottom() - edge {
                st.list_scroll = (st.list_scroll + 8.0).min(max_scroll);
                scrolled = true;
            } else if ptr.y < list_viewport.top() + edge {
                st.list_scroll = (st.list_scroll - 8.0).max(0.0);
                scrolled = true;
            }
            if scrolled {
                ctx.request_repaint();
            }
        }
    }

    // ── 状态行（截图里可直接读到探针内部状态）──
    ui.painter().text(
        Pos2::new(GRID_X, 730.0),
        Align2::LEFT_CENTER,
        format!(
            "payload={:?}  drop={:?}  grid_scroll={:.0}  list_scroll={:.0}  list={} 行",
            st.payload,
            st.drop_index,
            st.grid_scroll,
            st.list_scroll,
            st.list.len()
        ),
        FontId::proportional(12.0),
        Color32::from_gray(70),
    );
}

fn harness() -> Harness<'static, Shared> {
    let shared: Shared = Arc::new(Mutex::new(Probe::default()));
    Harness::builder()
        .with_size(egui::vec2(1200.0, 760.0))
        .with_step_dt(1.0 / 60.0)
        // kittest 默认不装字体（kz-app 关掉了 egui default_fonts）；探针用实机同款子集。
        .with_context_setup(|ctx| {
            kz_app::style::install(ctx, kz_app::app::dev_fonts());
        })
        .build_ui_state(probe_ui, shared)
}

fn save(h: &mut Harness<'static, Shared>, name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/07-验收/M4-编辑器_deck-editor/shots");
    std::fs::create_dir_all(&dir).expect("创建取证目录");
    let img = h.render().expect("kittest 渲染失败");
    img.save(dir.join(name)).expect("PNG 落盘失败");
    eprintln!("[T34] 已保存 {}", dir.join(name).display());
}

/// 按住并分步移动（每步一帧，模拟真实指针轨迹）。
fn drag(h: &mut Harness<'static, Shared>, from: Pos2, to: Pos2, steps: usize) {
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

/// 单击（按下 + 抬起各一帧）。
fn click_at(h: &mut Harness<'static, Shared>, pos: Pos2) {
    h.hover_at(pos);
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

fn state<'a>(h: &'a Harness<'static, Shared>) -> std::sync::MutexGuard<'a, Probe> {
    h.state().lock().unwrap()
}

#[test]
#[ignore = "T34 取证：显式运行（会写本地 PNG）"]
fn t34_drag_probe() {
    let mut h = harness();
    // 初始清单 20 行（内容高 880 > 视口 600，可滚动）；网格先滚到 240（跨滚动区起点）。
    {
        let mut st = state(&h);
        st.list = (100..120).map(|id| (id, 1u8)).collect();
        st.grid_scroll = 240.0;
    }
    h.run_steps(2);

    // ── 场景 A：滚过网格后，把卡 32 拖进清单 ──
    // 卡 32 = 第 5 行第 2 列：y = 64 − 240 + 5×86 = 254，中心 (312, 293)。
    let start = Pos2::new(312.0, 293.0);
    let target = Pos2::new(960.0, 320.0);
    drag(&mut h, start, target, 12);
    {
        let st = state(&h);
        assert_eq!(
            st.payload,
            Some(DragItem {
                id: 32,
                from_list: false
            }),
            "场景 A：拖动中应有 payload（跨滚动区）"
        );
        assert!(st.drop_index.is_some(), "场景 A：清单内应出现落点指示");
    }
    save(&mut h, "t34_dragging.png");

    h.drop_at(target);
    h.run_steps(3);
    {
        let st = state(&h);
        assert!(
            st.list.iter().any(|(id, n)| *id == 32 && *n == 1),
            "场景 A：松手后清单应加入卡 32"
        );
    }
    save(&mut h, "t34_dropped.png");

    // ── 场景 B：拖到清单下缘，悬停让清单自动滚动；再松手加入 ──
    {
        let mut st = state(&h);
        st.list_scroll = 0.0;
    }
    // 卡 33 = 第 5 行第 3 列，中心 (432, 293)。
    let start = Pos2::new(432.0, 293.0);
    let edge = Pos2::new(960.0, 650.0);
    drag(&mut h, start, edge, 10);
    let before = state(&h).list_scroll;
    h.run_steps(40);
    let after = state(&h).list_scroll;
    assert!(
        after > before,
        "场景 B：拖到下缘应自动滚动（before={before}, after={after}）"
    );
    assert!(
        after >= 200.0,
        "场景 B：40 帧应滚出明显距离（实测 {after}）"
    );
    save(&mut h, "t34_autoscroll.png");
    h.drop_at(edge);
    h.run_steps(3);
    assert!(
        state(&h).list.iter().any(|(id, _)| *id == 33),
        "场景 B：自动滚动后松手仍应加入卡 33"
    );

    // ── 场景 C：从清单拖到面板外 = 移除一张 ──
    let (row_y, row_id, len_before) = {
        let st = state(&h);
        let idx = (st.list_scroll / ROW_H).floor() as usize + 1;
        let (id, _) = st
            .list
            .get(idx)
            .copied()
            .unwrap_or_else(|| *st.list.last().expect("清单非空"));
        (
            LIST_Y + idx as f32 * ROW_H - st.list_scroll + 19.0,
            id,
            st.list.len(),
        )
    };
    drag(&mut h, Pos2::new(960.0, row_y), Pos2::new(400.0, 720.0), 10);
    h.drop_at(Pos2::new(400.0, 720.0));
    h.run_steps(3);
    {
        let st = state(&h);
        let len_after = st.list.len();
        let still = st.list.iter().any(|(id, _)| *id == row_id);
        assert!(
            len_after < len_before || !still,
            "场景 C：拖出面板应移除（行 {row_id}，{len_before} → {len_after}）"
        );
    }
    save(&mut h, "t34_drag_out.png");

    // ── 场景 D：置灰项拖不动（不挂拖源 → 无 payload、清单不变）──
    {
        let mut st = state(&h);
        st.payload_seen.clear();
    }
    let len_before = state(&h).list.len();
    // 卡 35 = 第 5 行第 5 列（35 % 7 == 0 → 置灰），中心 (672, 293)。
    drag(&mut h, Pos2::new(672.0, 293.0), Pos2::new(960.0, 320.0), 8);
    h.drop_at(Pos2::new(960.0, 320.0));
    h.run_steps(3);
    {
        let st = state(&h);
        assert!(
            st.payload_seen.is_empty(),
            "场景 D：置灰项不应产生任何 payload，实测 {:?}",
            st.payload_seen
        );
        assert_eq!(st.list.len(), len_before, "场景 D：置灰项不应改变清单");
    }

    // ── 场景 E：「+」点击与整张拖拽并存（T36/T37 的前置风险）──
    {
        let mut st = state(&h);
        st.payload_seen.clear();
    }
    let count36 = |h: &Harness<'static, Shared>| {
        state(h)
            .list
            .iter()
            .find(|(id, _)| *id == 36)
            .map(|(_, n)| *n)
            .unwrap_or(0)
    };
    let before = count36(&h);
    // 卡 36 = 第 6 行第 0 列（enabled），「+」在瓦片右上 18×18，中心 (115, 351)。
    click_at(&mut h, Pos2::new(115.0, 351.0));
    {
        let st = state(&h);
        let now = st
            .list
            .iter()
            .find(|(id, _)| *id == 36)
            .map(|(_, n)| *n)
            .unwrap_or(0);
        assert_eq!(now, before + 1, "场景 E：点「+」应加一张");
        assert!(
            st.payload_seen.is_empty(),
            "场景 E：点「+」不应起拖，实测 {:?}",
            st.payload_seen
        );
    }
    // 从瓦片本体（非 + 区）整张拖入 → 再加一张。
    drag(&mut h, Pos2::new(72.0, 379.0), Pos2::new(960.0, 320.0), 8);
    h.drop_at(Pos2::new(960.0, 320.0));
    h.run_steps(3);
    assert_eq!(
        count36(&h),
        before + 2,
        "场景 E：拖整张应再加一张（+ 与拖拽并存）"
    );

    eprintln!("[T34] 探针全部通过：跨滚动 / 自动滚动 / 拖出移除 / 置灰不可拖 / + 与拖拽并存");
}
