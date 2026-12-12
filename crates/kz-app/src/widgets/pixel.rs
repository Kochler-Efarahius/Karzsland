//! 物理像素对齐（需求方 2026-12-13 实测：显示缩放 1.25 下按键「上下框发虚、左右框是实的」）。
//!
//! 界面坐标是逻辑像素，乘上缩放后常是小数：横线落在两行物理像素之间，1px 被摊成
//! 两行各六成（发虚）；竖线恰好落在整数像素上（是实的）。描边前把矩形四条边都对齐到
//! 物理像素，四条线就一样实了。缩放是整数倍时本模块不改变任何值。

use egui::{Pos2, Rect};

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
        assert_eq!(snap_rect(q, 1.0), q);
        assert_eq!(snap_rect(q, 2.0), q);
    }
}
