//! DIY 卡面几何底板（T75）：单位卡关闭「显示种类」时补画的三块底板
//! （diy-render.js L222-254 `plateCircle/plateSquare/plateShield`，防攻/防数值
//! 悬空）。填充 rgb(46,51,47)，描边 #d9d5c8 宽 7（L224-225）。
//!
//! 光栅化：4×4 超采样覆盖度（canvas fill/stroke 的解析 AA 的近似——该状态无
//! 逐像素基准，见 T75 验收文档偏差清单）。圆形/圆角方走带符号距离函数；
//! 盾形按原路径（quad 曲线控制点逐点转抄）展平成多边形后做内点判定与边界距离。
//! tiny-skia 仍只用于圆角裁剪（管线铁律），底板不走它。

use super::composite::Canvas;
use super::consts::{
    PLATE_CIRCLE, PLATE_RGB, PLATE_SHIELD, PLATE_SQUARE, PLATE_SQUARE_RADIUS, PLATE_STROKE_RGB,
    PLATE_STROKE_W,
};

/// 每像素 4×4 子采样。
const SS: f32 = 4.0;

/// 通用覆盖度绘制：`fill` = 内点判定，`stroke` = 描边带判定（各按子采样累计）。
/// 先填充后描边（canvas fill→stroke 顺序同义）。
fn draw_coverage(
    canvas: &mut Canvas,
    bbox: (i64, i64, i64, i64),
    fill: &dyn Fn(f32, f32) -> bool,
    stroke: &dyn Fn(f32, f32) -> bool,
) {
    let (x0, y0, x1, y1) = bbox;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let mut fill_hits = 0u32;
            let mut stroke_hits = 0u32;
            for i in 0..4 {
                for j in 0..4 {
                    let sx = px as f32 + (i as f32 + 0.5) / SS;
                    let sy = py as f32 + (j as f32 + 0.5) / SS;
                    if stroke(sx, sy) {
                        stroke_hits += 1;
                    }
                    if fill(sx, sy) {
                        fill_hits += 1;
                    }
                }
            }
            if fill_hits > 0 {
                let a = ((fill_hits as f32 / 16.0) * 255.0).round() as u8;
                canvas.blend_solid(px, py, PLATE_RGB, a);
            }
            if stroke_hits > 0 {
                let a = ((stroke_hits as f32 / 16.0) * 255.0).round() as u8;
                canvas.blend_solid(px, py, PLATE_STROKE_RGB, a);
            }
        }
    }
}

/// 圆形底板：填充 `d≤r`，描边 `|d−r|≤w/2`（d=到圆心距离）。
pub fn draw_plate_circle(canvas: &mut Canvas, cx: f32, cy: f32, r: f32) {
    let half = PLATE_STROKE_W / 2.0;
    let pad = (r + half + 1.0).ceil() as i64;
    let d = |x: f32, y: f32| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    let bbox = (
        cx as i64 - pad,
        cy as i64 - pad,
        cx as i64 + pad,
        cy as i64 + pad,
    );
    draw_coverage(canvas, bbox, &|x, y| d(x, y) <= r, &|x, y| {
        (d(x, y) - r).abs() <= half
    });
}

/// 圆角方形底板（半边长 `half`、角半径 `rad`）：圆角矩形 SDF。
pub fn draw_plate_square(canvas: &mut Canvas, cx: f32, cy: f32, half: f32, rad: f32) {
    let stroke_half = PLATE_STROKE_W / 2.0;
    let pad = (half + stroke_half + 1.0).ceil() as i64;
    let r = rad.min(half);
    let sdf = |x: f32, y: f32| -> f32 {
        let qx = (x - cx).abs() - (half - r);
        let qy = (y - cy).abs() - (half - r);
        let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        out + qx.max(qy).min(0.0) - r
    };
    let bbox = (
        cx as i64 - pad,
        cy as i64 - pad,
        cx as i64 + pad,
        cy as i64 + pad,
    );
    draw_coverage(canvas, bbox, &|x, y| sdf(x, y) <= 0.0, &|x, y| {
        sdf(x, y).abs() <= stroke_half
    });
}

/// 盾形底板：按 L227-239 原路径（quad 控制点逐点转抄）展平成多边形，
/// 内点=射线判定，描边=到边界距离 ≤w/2。
pub fn draw_plate_shield(canvas: &mut Canvas, cx: f32, cy: f32, r: f32) {
    let stroke_half = PLATE_STROKE_W / 2.0;
    let verts = shield_polygon(cx, cy, r);
    let (vx0, vy0, vx1, vy1) = bounds(&verts);
    let pad = (stroke_half + 1.0).ceil() as i64;
    let bbox = (
        vx0 as i64 - pad,
        vy0 as i64 - pad,
        vx1 as i64 + pad,
        vy1 as i64 + pad,
    );
    let inside = |x: f32, y: f32| point_in_poly(x, y, &verts);
    let dist = |x: f32, y: f32| poly_boundary_dist(x, y, &verts);
    draw_coverage(canvas, bbox, &inside, &move |x, y| {
        dist(x, y) <= stroke_half
    });
}

/// 展平盾形路径（L227-239；quad 每段 12 折）。
fn shield_polygon(cx: f32, cy: f32, r: f32) -> Vec<[f32; 2]> {
    let mut v = Vec::with_capacity(64);
    let mut start = [cx - r, cy - r + 12.0];
    v.push(start);
    // 左上角：quad_to(cx-r+20, cy-r) ctrl (cx-r, cy-r)
    quad_append(&mut v, start, [cx - r, cy - r], [cx - r + 20.0, cy - r], 12);
    // 顶边
    v.push([cx + r - 20.0, cy - r]);
    // 右上角：quad_to(cx+r, cy-r+12) ctrl (cx+r, cy-r)
    start = [cx + r - 20.0, cy - r];
    quad_append(&mut v, start, [cx + r, cy - r], [cx + r, cy - r + 12.0], 12);
    // 右边到 y+r*0.15
    v.push([cx + r, cy + r * 0.15]);
    // 右下曲：quad_to(cx, cy+r) ctrl (cx+r, cy+r*0.75)
    start = [cx + r, cy + r * 0.15];
    quad_append(&mut v, start, [cx + r, cy + r * 0.75], [cx, cy + r], 12);
    // 左下曲：quad_to(cx-r, cy+r*0.15) ctrl (cx-r, cy+r*0.75)
    start = [cx, cy + r];
    quad_append(
        &mut v,
        start,
        [cx - r, cy + r * 0.75],
        [cx - r, cy + r * 0.15],
        12,
    );
    v
}

/// 二次贝塞尔按 `steps` 折线追加（不含起点，含终点）。
fn quad_append(v: &mut Vec<[f32; 2]>, p0: [f32; 2], c: [f32; 2], p1: [f32; 2], steps: usize) {
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        v.push([
            u * u * p0[0] + 2.0 * t * u * c[0] + t * t * p1[0],
            u * u * p0[1] + 2.0 * t * u * c[1] + t * t * p1[1],
        ]);
    }
}

fn bounds(verts: &[[f32; 2]]) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for v in verts {
        b.0 = b.0.min(v[0]);
        b.1 = b.1.min(v[1]);
        b.2 = b.2.max(v[0]);
        b.3 = b.3.max(v[1]);
    }
    b
}

/// 偶奇射线内点判定。
fn point_in_poly(px: f32, py: f32, verts: &[[f32; 2]]) -> bool {
    let n = verts.len();
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (vi, vj) = (verts[i], verts[j]);
        if (vi[1] > py) != (vj[1] > py) {
            let x_int = vj[0] + (py - vj[1]) * (vi[0] - vj[0]) / (vi[1] - vj[1]);
            if px < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// 到多边形边界的最小距离（逐段点-线段距离）。
fn poly_boundary_dist(px: f32, py: f32, verts: &[[f32; 2]]) -> f32 {
    let n = verts.len();
    let mut best = f32::MAX;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (verts[j], verts[i]);
        let (ax, ay, bx, by) = (a[0], a[1], b[0], b[1]);
        let dx = bx - ax;
        let dy = by - ay;
        let len2 = dx * dx + dy * dy;
        let t = if len2 <= f32::EPSILON {
            0.0
        } else {
            (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
        };
        let (qx, qy) = (ax + t * dx, ay + t * dy);
        best = best.min(((px - qx).powi(2) + (py - qy).powi(2)).sqrt());
        j = i;
    }
    best
}

/// 三块底板一次画齐（L369-371 的常量位）。
pub fn draw_plates(canvas: &mut Canvas) {
    let (px, py, pr) = PLATE_CIRCLE;
    draw_plate_circle(canvas, px as f32, py as f32, pr);
    let (sx, sy, sh) = PLATE_SQUARE;
    draw_plate_square(canvas, sx as f32, sy as f32, sh, PLATE_SQUARE_RADIUS);
    let (hx, hy, hr) = PLATE_SHIELD;
    draw_plate_shield(canvas, hx as f32, hy as f32, hr);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_paint_three_regions() {
        let mut c = Canvas::new(1000, 1404);
        draw_plates(&mut c);
        let img = c.to_rgba8();
        // 各底板中心应有填充色（圆心 (259,1026)、方心 (500,1032)、盾心 (740,~1005)）
        for (x, y) in [(259u32, 1026u32), (500, 1032), (740, 1010)] {
            let p = img.get_pixel(x, y);
            assert_eq!(
                (p[0], p[1], p[2], p[3]),
                (46, 51, 47, 255),
                "({x},{y}) 应为底板填充色"
            );
        }
        // 圆形底板描边点：圆心正上方 r+2 处应带描边色（AA 全覆盖内）
        let stroke = img.get_pixel(259, 1026 - 72);
        assert_eq!(
            (stroke[0], stroke[1], stroke[2]),
            (217, 213, 200),
            "描边色 #d9d5c8"
        );
        // 底板之外应为空
        assert_eq!(img.get_pixel(259, 900), &image::Rgba([0, 0, 0, 0]));
        assert_eq!(img.get_pixel(950, 1026), &image::Rgba([0, 0, 0, 0]));
    }
}
