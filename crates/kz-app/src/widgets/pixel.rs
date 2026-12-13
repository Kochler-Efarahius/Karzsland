//! 物理像素对齐（需求方 2026-12-13 实测：显示缩放 1.25 下按键「上下框发虚、左右框是实的」）。
//!
//! 界面坐标是逻辑像素，乘上缩放后常是小数：横线落在两行物理像素之间，1px 被摊成
//! 两行各六成（发虚）；竖线恰好落在整数像素上（是实的）。描边前把矩形四条边都对齐到
//! 物理像素，四条线就一样实了。缩放 ≥2 的整数倍时本模块不改变任何值；ppp=1.0 下
//! `.5` 结尾的坐标会被取整挪 0.5px（kittest 快照即此口径）。
//!
//! 注意（对抗评审 2026-12-13）：epaint 0.38 默认 tessellation 自带像素取整
//!（round_rect/line_to_pixels），大多数 1px 线即使不 snap 也由它兜底；本模块的
//! 价值在两处——坐标域统一（浮层布局与描边同网格）与**描边宽度归一整物理像素**
//!（2026-12-13 需求方实机拍板扩口径：1px 摊两行各 60% 被感知为「边线缺失」，
//! 2px 框含 50% 幽灵行「略微发虚」——宽度归一后全部实线）。斜线三角（1.2pt）等
//! 非横竖元素不走本模块。

use egui::{Painter, Pos2, Rect, Stroke, StrokeKind};

/// 对齐到物理像素网格后的坐标。
pub fn snap(v: f32, pixels_per_point: f32) -> f32 {
    (v * pixels_per_point).round() / pixels_per_point
}

/// 四条边各自对齐到物理像素网格后的矩形。
pub fn snap_rect(r: Rect, pixels_per_point: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            snap(r.min.x, pixels_per_point),
            snap(r.min.y, pixels_per_point),
        ),
        Pos2::new(
            snap(r.max.x, pixels_per_point),
            snap(r.max.y, pixels_per_point),
        ),
    )
}

/// 描边宽度归一到整物理像素（决策 #73 稳态描边口径，需求方 2026-12-13 实机拍板扩口径）：
/// 1px@1.25 → 0.8pt = 恰好一行 100% 实（原 1.25 物理摊两行各 60% = 「缺失/发虚」）；
/// 2px@1.25 → 2.4pt = 三行实（原 2.5 物理两行实 + 一侧 50% 幽灵行）。整数倍缩放不变。
pub fn phys_width(w: f32, pixels_per_point: f32) -> f32 {
    (w * pixels_per_point).round() / pixels_per_point
}

/// 描边唯一入口（决策 #73 全 UI 推广）：坐标四边对齐 + 宽度归一整物理像素。
/// 所有 `rect_stroke` 一律走这里，不要直接调 painter。
pub fn stroke_rect(p: &Painter, rect: Rect, stroke: Stroke, kind: StrokeKind) {
    let ppp = p.ctx().pixels_per_point();
    p.rect_stroke(
        snap_rect(rect, ppp),
        0.0,
        Stroke::new(phys_width(stroke.width, ppp), stroke.color),
        kind,
    );
}

/// 线段唯一入口：两端对齐到物理像素网格 + 宽度归一——横线整行、竖线整列。
/// 所有 `line_segment` 一律走这里（斜线端点同样对齐，无害）。
pub fn line(p: &Painter, points: [Pos2; 2], stroke: Stroke) {
    let ppp = p.ctx().pixels_per_point();
    let snap_pt = |q: Pos2| Pos2::new(snap(q.x, ppp), snap(q.y, ppp));
    let stroke = Stroke::new(phys_width(stroke.width, ppp), stroke.color);
    p.line_segment([snap_pt(points[0]), snap_pt(points[1])], stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 对齐后每条边 × 缩放都是整数物理像素（1.25 下 204.375 → 204.4 是做不到的，取 204.4
    /// 附近的 204.0 / 204.4 二者之一——总之落在物理像素上）。
    #[test]
    fn edges_land_on_physical_pixels() {
        let r = snap_rect(
            Rect::from_min_max(Pos2::new(300.3, 163.5), Pos2::new(860.3, 503.5)),
            1.25,
        );
        for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
            let px = v * 1.25;
            assert!(
                (px - px.round()).abs() < 1e-3,
                "{v} → {px} 没落在物理像素上"
            );
        }
        // 整数倍缩放：原样返回。
        let q = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 70.0));
        assert_eq!(snap_rect(q, 2.0), q);
    }

    /// 宽度归一：1px@1.25 → 0.8pt（一行实）；2px@1.25 → 2.4pt（三行实）；整数倍不变。
    #[test]
    fn phys_width_lands_on_whole_physical_pixels() {
        assert_eq!(phys_width(1.0, 1.25), 0.8);
        assert_eq!(phys_width(2.0, 1.25), 2.4);
        assert_eq!(phys_width(1.0, 1.0), 1.0);
        assert_eq!(phys_width(2.0, 1.0), 2.0);
        for (w, ppp) in [(1.0, 1.25), (2.0, 1.25), (1.5, 1.25)] {
            let px = phys_width(w, ppp) * ppp;
            assert!(
                (px - px.round()).abs() < 1e-3,
                "{w}pt@{ppp} → {px} 物理不是整数"
            );
        }
    }
}
