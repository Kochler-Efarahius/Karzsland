//! 费用曲线浮层（右栏内）：状态 + 绘制（T39 / 决策 #92）。

use super::*;
use kz_core::cost_curve;

/// 费用曲线浮层状态：打开标记 + 淡入起点（关闭立即）。
#[derive(Default)]
pub(super) struct CurvePopup {
    pub(super) open: bool,
    pub(super) at: f64,
}
/// 费用曲线浮层（右栏内浮层，需求方 2026-12-14 拍板；按旧版复刻但不带 Y 轴刻度）：
/// 卡组名 + 0–6 / 7+ 柱状 + 柱顶数值 + x 轴「费用」+ 单位 / 指令 / 反制统计 + ×。
/// 开 120ms 淡入、关立即；盖住清单行并吃掉点击（行内 −/＋ 在下一层）。
pub(super) fn curve_popup(
    ui: &mut egui::Ui,
    deck: &Deck,
    data: &OfficialData,
    rect: Rect,
    curve: &mut CurvePopup,
    now: f64,
) {
    let alpha =
        (((now - curve.at) / f64::from(style::MOTION_MICRO.open_dur)) as f32).clamp(0.0, 1.0);
    if alpha < 1.0 {
        ui.ctx().request_repaint();
    }
    let a = |c: egui::Color32| c.gamma_multiply(alpha);
    let rect = pixel::snap_rect(rect, ui.ctx().pixels_per_point());
    ui.interact(
        rect,
        egui::Id::unique("kz_curve_block"),
        Sense::click_and_drag(),
    );
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, a(style::BG));
    pixel::stroke_rect(
        &p,
        rect,
        Stroke::new(1.0, a(style::INK)),
        egui::StrokeKind::Inside,
    );

    let left = rect.left() + 12.0;
    let right = rect.right() - 12.0;
    let title_y = rect.top() + 16.0;
    let galley = elided(
        ui,
        &deck.name,
        style::label_strong(),
        a(style::INK),
        right - left - 26.0,
    );
    p.galley(
        Pos2::new(left, title_y - galley.size().y * 0.5),
        galley,
        a(style::INK),
    );
    // × 关闭（注册在遮罩之后 = 最上层）。
    let x_rect = Rect::from_center_size(Pos2::new(rect.right() - 18.0, title_y), Vec2::splat(20.0));
    let xr = ui.interact(x_rect, egui::Id::unique("kz_curve_close"), Sense::click());
    xr.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭费用曲线")
    });
    if xr.clicked() {
        curve.open = false;
    }
    p.text(
        x_rect.center(),
        Align2::CENTER_CENTER,
        "×",
        style::label(),
        a(style::DIM),
    );

    // 柱状：0–6 各一柱、末柱 7+；yMax = 峰值的偶数上取整（最少 4，旧版同法）。
    // 绘图顶留给柱顶数值一行（标题下 26px 起）——峰值柱的数值不撞标题。
    let data_curve = cost_curve(deck, data);
    let y_max = data_curve.peak().max(1).div_ceil(2) * 2;
    let y_max = y_max.max(4) as f32;
    let plot = Rect::from_min_max(
        Pos2::new(left, rect.top() + 42.0),
        Pos2::new(right, rect.top() + 104.0),
    );
    let slot = plot.width() / 8.0;
    let bar_w = (slot * 0.62).min(18.0);
    pixel::line(
        &p,
        [
            Pos2::new(plot.left(), plot.bottom()),
            Pos2::new(plot.right(), plot.bottom()),
        ],
        Stroke::new(1.0, a(style::HAIR)),
    );
    for (i, v) in data_curve.bins.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = (f32::from(*v) / y_max) * plot.height();
        let bar = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5, plot.bottom() - h),
            Pos2::new(cx + bar_w * 0.5, plot.bottom()),
        );
        p.rect_filled(bar, 0.0, a(style::INK));
        p.text(
            Pos2::new(cx, bar.top() - 7.0),
            Align2::CENTER_CENTER,
            v.to_string(),
            style::label_xs(),
            a(style::DIM),
        );
        p.text(
            Pos2::new(cx, plot.bottom() + 9.0),
            Align2::CENTER_CENTER,
            if i == 7 {
                "7+".to_owned()
            } else {
                i.to_string()
            },
            style::label_xs(),
            a(style::DIM),
        );
    }
    p.text(
        Pos2::new(plot.center().x, plot.bottom() + 23.0),
        Align2::CENTER_CENTER,
        "费用",
        style::label_xs(),
        a(style::DIM),
    );
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        format!(
            "单位 {}   指令 {}   反制 {}",
            data_curve.unit, data_curve.order, data_curve.counter
        ),
        style::label_small(),
        a(style::DIM),
    );
}
