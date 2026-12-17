//! 中栏画布（T77 步骤 2，Y5–Y7 + 动效 M-17）：样机 11 的 `iw-m` 复刻——
//! 头行（面包屑 + 适应 / 100% / 200%）、画布区（白底 + 卡面 + 四角选择柄）、
//! 底行（尺寸 · PNG + 缩放百分比 + 模板摘要）。
//!
//! 视图模型（diy.js L548-659 同构）：`screen = pan + canvas × zoom`；档位切换
//! 走 M-17 缩放过渡（320/200 cubic，gen 计数 + `animate_value_with_time` 0–1
//! 进度——M-16 同款通道，可打断：滚轮 / 拖动即转自由档，新状态立刻接管）；
//! 滚轮缩放与拖动平移是直接操作 1:1 跟手不缓动（动效规范 §4）。滚轮锚定光标
//! （clamp 豁免，保住光标下像素——onWheel L629）；拖动钳制卡面至少
//! [`state::VIEW_KEEP`] px 在视口内（clampPan L577-584）。
//!
//! 半像素纪律：卡面矩形 / 选择柄 / 分隔线全过 [`pixel::snap`]，描边
//! [`pixel::phys_width`]（坑 #47/#48）。

use egui::{vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::Nation;

use super::state::{DiyEditorState, ZoomMode, CANVAS_H, CANVAS_W};
use crate::style;
use crate::widgets::{anim, pixel};

/// 头行高（A.css `.iw-bar` 40px）与底行高（`.iw-ft` 36px）。
const BAR_H: f32 = 40.0;
const FOOT_H: f32 = 36.0;
/// 选择柄边长与外扩（A.css `.iw-card .h` 8×8、±4px 出角）。
const HANDLE: f32 = 8.0;
const HANDLE_OUT: f32 = 4.0;
/// 齿轮钮宽与间距（kz-seg 口径）。
const GEAR_W: f32 = 44.0;

/// 中栏一帧。`texture` = 最近一次渲染完成上传的卡面纹理（尚无 = 白底空画布）。
/// 返回本帧是否发生了视图直接操作（滚轮 / 拖动——调用方无需据此重绘：egui
/// 输入本身触发帧）。
pub fn show(ui: &mut egui::Ui, st: &mut DiyEditorState, texture: Option<&egui::TextureHandle>) {
    let avail = ui.available_size();
    // 头行 ------------------------------------------------------------
    let (bar, _) = ui.allocate_exact_size(vec2(avail.x, BAR_H), Sense::hover());
    let p = ui.painter_at(bar);
    p.line_segment(
        [
            Pos2::new(bar.left(), bar.bottom() - 0.5),
            Pos2::new(bar.right(), bar.bottom() - 0.5),
        ],
        egui::Stroke::new(
            pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
            style::INK,
        ),
    );
    // 面包屑「DIY / 单位 · 指令」（Y5：`DIY` 实、余段 dim）。
    let crumb = format!("DIY / {}", st.mode.label());
    p.text(
        Pos2::new(bar.left() + 20.0, bar.center().y),
        Align2::LEFT_CENTER,
        crumb,
        style::label_strong(),
        style::INK,
    );
    // 右侧三枚档位钮（适应 / 100% / 200%；Y5）。
    let gears = [
        (ZoomMode::Fit, "适应"),
        (ZoomMode::P100, "100%"),
        (ZoomMode::P200, "200%"),
    ];
    for (i, &(mode, label)) in gears.iter().enumerate() {
        // 档位钮 = 头行内右对齐（y 相对 bar.top——初版写死 6.0 画进了顶栏，快照抓出）。
        let r = Rect::from_min_size(
            Pos2::new(
                bar.right() - 20.0 - (3 - i) as f32 * GEAR_W - (2 - i) as f32 * 8.0,
                bar.top() + 6.0,
            ),
            vec2(GEAR_W, BAR_H - 12.0),
        );
        let gear = ui.allocate_rect(r, Sense::click());
        gear.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("缩放档位 {label}"),
            )
        });
        let on = st.zoom_mode == mode;
        if on {
            ui.painter_at(r).rect_filled(r, 0.0, style::INK);
        }
        ui.painter_at(r).text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            style::label(),
            if on { style::ON_INK } else { style::INK },
        );
        if gear.clicked() {
            switch_gear(ui.ctx(), st, mode);
        }
    }

    // 画布区（D11 拍板：wrap 底白——旧版编辑器即白底；样机 --grey 留审） ------
    let wrap_avail = vec2(avail.x, avail.y - BAR_H - FOOT_H);
    let (wrap, resp) = ui.allocate_exact_size(wrap_avail, Sense::click_and_drag());
    let p = ui.painter_at(wrap);
    p.rect_filled(wrap, 0.0, style::BG);

    // 档位过渡（M-17）：显示缩放 = from→target 插值（320/200 cubic）。
    let zoom_disp = gear_zoom_display(ui.ctx(), st, wrap.size());

    // 平移钳制：拖动 / 档位 / 重排夹取；滚轮豁免（onWheel clamp:false 保光标锚点）。
    // 旧版 setZoom（diy.js L600-608）档位切换恒居中（centerView L571-575 =
    // (wrap − 卡面×zoom)/2）：非自由档 pan 由布局推导、每帧随 zoom_disp 归中
    // （需求方 2026-12-17 实机拍板：卡面贴左上 = 复刻偏差）；过渡动画期间
    // 随插值平滑归位。自由档不在此钳（拖动 / 滚轮各自处理，滚轮 clamp:false）。
    if st.zoom_mode != ZoomMode::Free {
        let centered = Vec2::new(
            (wrap.width() - CANVAS_W as f32 * zoom_disp) * 0.5,
            (wrap.height() - CANVAS_H as f32 * zoom_disp) * 0.5,
        );
        st.pan = clamp_pan(centered, wrap.size(), zoom_disp);
    }
    st.zoom = zoom_disp;

    // 卡面矩形（物理像素对齐；纹理未就绪先空白）。
    let card = pixel::snap_rect(
        Rect::from_min_size(
            wrap.left_top() + st.pan,
            Vec2::new(CANVAS_W as f32 * zoom_disp, CANVAS_H as f32 * zoom_disp),
        ),
        ui.ctx().pixels_per_point(),
    );
    if let Some(tex) = texture {
        // 坑 #23：`Painter::image` 第 4 参是 tint（色乘）——恒白 = 原样显示。
        p.image(
            tex.id(),
            card,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    // 卡框描边（Y6 空态可辨；1px ink 走 pixel 入口）。
    pixel::stroke_rect(
        &p,
        card,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    // 四角选择柄（装饰，Y6）。
    for h in handles(card) {
        p.rect_filled(h, 0.0, style::INK);
    }

    // 直接操作 ----------------------------------------------------------
    // 滚轮缩放（锚定光标；档位灯熄灭转自由档；不缓动）。
    let over = wrap.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO));
    let (dx, dy) = ui.input(|i| (i.smooth_scroll_delta.x, i.smooth_scroll_delta.y));
    if over && (dx != 0.0 || dy != 0.0) {
        let anchor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(wrap.center());
        // to = from × e^(−dy·0.001)（旧版 onWheel 同式；滚轮行模式 deltaMode≈1 由
        // egui 统一为像素，不做行×16 折算）。
        let to = clamp_scale(st.zoom * (-dy * 0.001f32).exp(), wrap.size());
        if (to - st.zoom).abs() > f32::EPSILON {
            // pan' = a − (a − pan) × (to / from)：光标下画面点不动。
            let a = anchor.to_vec2();
            let k = to / st.zoom;
            st.zoom_mode = ZoomMode::Free;
            st.pan = a - (a - st.pan) * k;
            st.zoom = to;
        }
    }
    // 左键拖动平移（1:1；转自由档并钳制）。
    if resp.dragged_by(egui::PointerButton::Primary) {
        st.zoom_mode = ZoomMode::Free;
        st.pan += resp.drag_delta();
        st.pan = clamp_pan(st.pan, wrap.size(), st.zoom);
    }

    // 底行 --------------------------------------------------------------
    let (foot, _) = ui.allocate_exact_size(vec2(avail.x, FOOT_H), Sense::hover());
    let p = ui.painter_at(foot);
    p.text(
        Pos2::new(foot.left() + 20.0, foot.center().y),
        Align2::LEFT_CENTER,
        "1000 × 1404 · PNG",
        style::label(),
        style::DIM,
    );
    // 右侧：模板摘要（「模板:单位 · 美国 · 精英」式）+ 当前缩放百分比。
    let nat = nation_short(st.card.nation);
    let tpl = match st.mode {
        super::state::Mode::Common(k) => match k {
            kz_core::diy::DiyTemplateKind::Order => "指令",
            _ => "单位",
        },
        super::state::Mode::Location => "总部",
        super::state::Mode::Flash => "闪卡",
        super::state::Mode::Preset => "模板预设",
    };
    let summary = format!("模板:{} · {} · {}", tpl, nat, st.card.rarity.as_str());
    let pct = format!(
        "{}%{}",
        (zoom_disp * 100.0).round() as i32,
        if st.zoom_mode == ZoomMode::Fit {
            " · 适应"
        } else {
            ""
        }
    );
    let pct_w = 60.0;
    p.text(
        Pos2::new(foot.right() - 20.0 - pct_w - 12.0, foot.center().y),
        Align2::RIGHT_CENTER,
        summary,
        style::label(),
        style::DIM,
    );
    p.text(
        Pos2::new(foot.right() - 20.0, foot.center().y),
        Align2::RIGHT_CENTER,
        pct,
        style::label(),
        style::DIM,
    );
}

/// 齿轮切换（M-17 过渡入口）：记录过渡起点缩放，gen 推进；`drag = None` 断拖。
/// pub(crate)：载入卡 / ＋新卡的 fit 缩放复用（mod.rs 编排）。
pub fn switch_gear(ctx: &egui::Context, st: &mut DiyEditorState, mode: ZoomMode) {
    if st.zoom_mode == mode {
        return;
    }
    st.zoom_mode = mode;
    st.zoom_from = st.zoom;
    st.zoom_gen += 1;
    ctx.request_repaint();
}

/// 档位目标缩放（fitScale L560-563：min(1, (w−32)/1000, (h−32)/1404)）。
fn gear_target(mode: ZoomMode, wrap: Vec2) -> f32 {
    match mode {
        ZoomMode::Fit => fit_scale(wrap),
        ZoomMode::P100 => 1.0,
        ZoomMode::P200 => 2.0,
        ZoomMode::Free => 1.0, // 不走此路（自由档直取 st.zoom）。
    }
}

/// 当前显示缩放：档位态 = from→target 320/200 cubic 过渡（M-17，可打断）；
/// 自由态 = st.zoom 直取。
fn gear_zoom_display(ctx: &egui::Context, st: &DiyEditorState, wrap: Vec2) -> f32 {
    match st.zoom_mode {
        ZoomMode::Free => st.zoom,
        mode => {
            // 减少动效（产品 106）：M-17 缩放过渡直接到位（滚轮 / 拖动本就不缓动）。
            let p = if st.zoom_gen == 0 || anim::reduce_motion(ctx) {
                1.0
            } else {
                let raw = ctx.animate_value_with_time(
                    egui::Id::unique("diy_zoom_gen"),
                    st.zoom_gen as f32,
                    style::MOTION_CANVAS_ZOOM.open_dur,
                );
                (style::MOTION_CANVAS_ZOOM.open_ease)(
                    (raw - (st.zoom_gen as f32 - 1.0)).clamp(0.0, 1.0),
                )
            };
            let target = clamp_scale(gear_target(mode, wrap), wrap);
            st.zoom_from + (target - st.zoom_from) * p
        }
    }
}

/// 适应缩放（含 [`state::VIEW_INSET`]）。
fn fit_scale(wrap: Vec2) -> f32 {
    (1.0f32)
        .min((wrap.x - 2.0 * super::state::VIEW_INSET) / CANVAS_W as f32)
        .min((wrap.y - 2.0 * super::state::VIEW_INSET) / CANVAS_H as f32)
        .max(0.01)
}

/// 缩放界（clampScale L565-569：适应 × 0.25 起，400% 封顶）。
fn clamp_scale(v: f32, wrap: Vec2) -> f32 {
    v.clamp(
        fit_scale(wrap) * super::state::VIEW_MIN_FACTOR,
        super::state::VIEW_MAX,
    )
}

/// 平移钳制（clampPan L577-584：keep = min(80, 卡宽×zoom×0.5)）。
fn clamp_pan(pan: Vec2, wrap: Vec2, zoom: f32) -> Vec2 {
    let cw = CANVAS_W as f32 * zoom;
    let ch = CANVAS_H as f32 * zoom;
    let keep = super::state::VIEW_KEEP.min(cw * 0.5).min(ch * 0.5);
    let lo_x = keep - cw;
    let hi_x = wrap.x - keep;
    let lo_y = keep - ch;
    let hi_y = wrap.y - keep;
    Vec2::new(pan.x.clamp(lo_x, hi_x), pan.y.clamp(lo_y, hi_y))
}

/// 四角柄矩形（8×8，出角 4px；A.css `.iw-card .h`）。
fn handles(card: Rect) -> [Rect; 4] {
    let s = HANDLE;
    let corners = [
        (card.left_top(), -1.0, -1.0),
        (card.right_top(), 1.0, -1.0),
        (card.left_bottom(), -1.0, 1.0),
        (card.right_bottom(), 1.0, 1.0),
    ];
    corners.map(|(c, sx, sy)| {
        Rect::from_min_size(
            Pos2::new(
                c.x + HANDLE_OUT * sx - s / 2.0,
                c.y + HANDLE_OUT * sy - s / 2.0,
            ),
            Vec2::splat(s),
        )
    })
}

/// Nation 枚举 → 短名（strip 旧版国家码序号）。
fn nation_short(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "德国",
        Nation::UnitedKingdom => "英国",
        Nation::Japan => "日本",
        Nation::SovietUnion => "苏联",
        Nation::UnitedStates => "美国",
        Nation::France => "法国",
        Nation::Italy => "意大利",
        Nation::Poland => "波兰",
        Nation::Finland => "芬兰",
        Nation::Anzac => "澳新",
        Nation::Neutral => "中立",
    }
}
