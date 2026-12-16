//! DIY 卡面像素合成原语：8-bit 预乘画布（HTML5 canvas 同构）、alpha-over 贴图、
//! fillRect、圆角裁剪。
//!
//! 官方导出样张出自浏览器 canvas：内部按 8-bit **预乘 alpha** 存储与合成，导出
//! PNG 时才还原直通 alpha。逐像素等值对比必须复刻同一条量化链
//!（premul → over → unpremul）——纯浮点直通合成在低 alpha 像素上会偏差几十个
//! 色阶（T74 实测：α=3 处色差 ~40：canvas premul 把 (125,119,99) 量化成
//! (1,1,1)，unpremul 还原为 (85,85,85)）。
//!
//! 舍入口径按 skia/canvas 实测校准：premul 与 over 衰减项 = round(v/255)，
//! unpremul = round(p·255/a)。样张逐点验证见 `paste_over_semantics` 回归断言。
//!
//! 不用 `image::imageops::overlay`：其 blend 按 max 合成 alpha，与 canvas
//! `drawImage` 不一致。

use image::{Rgba, RgbaImage};

/// 8-bit 预乘画布（RGBA，每通道 round(c·a/255) 预乘），初始全透明。
pub struct Canvas {
    buf: Vec<u8>,
    w: u32,
    h: u32,
}

impl Canvas {
    /// 新建全透明画布（对应样张：插画区/圆角外 alpha=0，不是白底）。
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            buf: vec![0; (w as usize) * (h as usize) * 4],
            w,
            h,
        }
    }

    /// 宽。
    pub fn width(&self) -> u32 {
        self.w
    }

    /// 高。
    pub fn height(&self) -> u32 {
        self.h
    }

    /// 把直通 alpha 的 `src` 以标准 over 贴到 `(x, y)`（不缩放；越界自动裁剪）。
    /// 源像素先 premul 量化，再在预乘域合成：`out_p = sp + round(dp·(255−sa)/255)`。
    /// `sa=0` 跳过、`sa=255` 直写（卡框大面积不透明，省掉逐通道乘法）。
    pub fn paste(&mut self, src: &RgbaImage, x: i64, y: i64) {
        let dw = self.w as i64;
        let dh = self.h as i64;
        let sw = src.width() as i64;
        let sh = src.height() as i64;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + sw).min(dw);
        let y1 = (y + sh).min(dh);
        for dy in y0..y1 {
            for dx in x0..x1 {
                let sp = src.get_pixel((dx - x) as u32, (dy - y) as u32);
                let sa = sp[3];
                if sa == 0 {
                    continue;
                }
                let idx = ((dy as u32) * self.w + dx as u32) as usize * 4;
                if sa == 255 {
                    self.buf[idx..idx + 4].copy_from_slice(&sp.0);
                    continue;
                }
                let keep = u32::from(255 - sa);
                let mut out = [0u8; 4];
                for c in 0..3 {
                    let sp_p = div255_round(u32::from(sp[c]) * u32::from(sa));
                    let dp_p = u32::from(self.buf[idx + c]);
                    out[c] = sp_p.saturating_add(div255_round(dp_p * keep));
                }
                let da = u32::from(self.buf[idx + 3]);
                out[3] = sa.saturating_add(div255_round(da * keep));
                self.buf[idx..idx + 4].copy_from_slice(&out);
            }
        }
    }

    /// 填不透明矩形（`rect = [x, y, w, h]`；canvas fillRect globalAlpha=1 → 直写）。
    pub fn fill_rect(&mut self, rect: [i64; 4], rgb: [u8; 3]) {
        let [rx, ry, rw, rh] = rect;
        if rw <= 0 || rh <= 0 {
            return;
        }
        let dw = self.w as i64;
        let dh = self.h as i64;
        let x0 = rx.max(0);
        let y0 = ry.max(0);
        let x1 = (rx + rw).min(dw);
        let y1 = (ry + rh).min(dh);
        for dy in y0..y1 {
            let row = ((dy as u32) * self.w) as usize;
            for dx in x0..x1 {
                let idx = (row + dx as usize) * 4;
                self.buf[idx] = rgb[0];
                self.buf[idx + 1] = rgb[1];
                self.buf[idx + 2] = rgb[2];
                self.buf[idx + 3] = 255;
            }
        }
    }

    /// 实色像素按覆盖度 `a`（0–255）做预乘 over 混合（canvas `fill`/`fillText`
    /// 的 AA 覆盖度口径：先 premul=round(c·a/255)，再走与 [`Canvas::paste`] 同一条
    /// over 链）。文字与几何底板的光栅化都落到这里。
    pub fn blend_solid(&mut self, x: i64, y: i64, rgb: [u8; 3], a: u8) {
        if a == 0 || x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return;
        }
        let idx = ((y as u32) * self.w + x as u32) as usize * 4;
        let keep = u32::from(255 - a);
        let mut out = [0u8; 4];
        for c in 0..3 {
            let sp = div255_round(u32::from(rgb[c]) * u32::from(a));
            out[c] = sp.saturating_add(div255_round(u32::from(self.buf[idx + c]) * keep));
        }
        out[3] = a.saturating_add(div255_round(u32::from(self.buf[idx + 3]) * keep));
        self.buf[idx..idx + 4].copy_from_slice(&out);
    }

    /// 缩放贴图（canvas `drawImage(img, x, y, w, h)` 同义）：源先按目标盒
    /// `Triangle`（双线性级）重采样，再走 [`Canvas::paste`] 同一条预乘链。
    ///
    /// 与 skia 的差异：目标盒按 round 取整（skia 对小数目标盒有解析边缘 AA）；
    /// T75 的缩放图层（插画 / 角标）无逐像素基准，误差可接受（见 T75 验收文档）。
    pub fn paste_scaled(&mut self, src: &RgbaImage, x: f32, y: f32, w: f32, h: f32) {
        if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let tw = (w.round() as i64).max(1) as u32;
        let th = (h.round() as i64).max(1) as u32;
        let scaled = image::imageops::resize(src, tw, th, image::imageops::FilterType::Triangle);
        self.paste(&scaled, x.round() as i64, y.round() as i64);
    }

    /// 圆角裁剪：按 APK 原始路径（`moveTo(r,0) → lineTo(w−r,0) →
    /// quadraticCurveTo(w,0,w,r) → … → closePath`，r=29，控制点在角点）构建
    /// tiny-skia 路径，用其抗锯齿扫描覆盖度缩放预乘缓冲（canvas `clip()` 同义）。
    ///
    /// 不用几何圆近似：quad 曲线在 45° 处外凸于圆、在角点处内收，逐像素等值对比
    /// 必须走同一条路径 + 同一套扫描 AA（skia 同源算法）。手写超采样圆弧与样张
    /// 实测差 8~139 个 alpha（T74 r12 轮数据），tiny-skia 覆盖度逐点吻合。
    pub fn apply_rounded_corners(&mut self, radius: f32) {
        let r = radius;
        if r <= 0.0 {
            return;
        }
        let (w, h) = (f32::from(self.w as u16), f32::from(self.h as u16));
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(r, 0.0);
        pb.line_to(w - r, 0.0);
        pb.quad_to(w, 0.0, w, r);
        pb.line_to(w, h - r);
        pb.quad_to(w, h, w - r, h);
        pb.line_to(r, h);
        pb.quad_to(0.0, h, 0.0, h - r);
        pb.line_to(0.0, r);
        pb.quad_to(0.0, 0.0, r, 0.0);
        pb.close();
        let Some(path) = pb.finish() else {
            return;
        };
        let Some(mut mask) = tiny_skia::Mask::new(self.w, self.h) else {
            return;
        };
        mask.fill_path(
            &path,
            tiny_skia::FillRule::Winding,
            true,
            tiny_skia::Transform::identity(),
        );
        // mask 是单通道覆盖度（w×h），预乘缓冲是 RGBA（w×h×4）：按像素对齐缩放
        for (i, &cov) in mask.data().iter().enumerate() {
            if cov == 255 {
                continue;
            }
            let idx = i * 4;
            for b in &mut self.buf[idx..idx + 4] {
                *b = div255_round(u32::from(*b) * u32::from(cov));
            }
        }
    }

    /// 还原为直通 alpha 的 RGBA 图（canvas → PNG 导出口径：`c = round(p·255/a)`，
    /// a=0 保持全 0）。
    pub fn to_rgba8(&self) -> RgbaImage {
        let mut img = RgbaImage::new(self.w, self.h);
        for (i, p) in img.pixels_mut().enumerate() {
            let b = &self.buf[i * 4..i * 4 + 4];
            let a = b[3];
            *p = if a == 0 {
                Rgba([0, 0, 0, 0])
            } else {
                Rgba([
                    unpremul_round(b[0], a),
                    unpremul_round(b[1], a),
                    unpremul_round(b[2], a),
                    a,
                ])
            };
        }
        img
    }
}

/// round(v/255)（整数域；skia MulDiv255Round 等价口径）。
#[inline]
fn div255_round(v: u32) -> u8 {
    ((v + 127) / 255) as u8
}

/// round(p·255/a)：预乘还原直通（a>0）。
#[inline]
fn unpremul_round(p: u8, a: u8) -> u8 {
    let pu = u32::from(p);
    let au = u32::from(a);
    ((pu * 255 + au / 2) / au) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_pixel(px: [u8; 4]) -> RgbaImage {
        let mut img = RgbaImage::new(1, 1);
        img.put_pixel(0, 0, Rgba(px));
        img
    }

    #[test]
    fn opaque_paste_writes_directly() {
        let mut c = Canvas::new(1, 1);
        c.paste(&one_pixel([10, 20, 30, 255]), 0, 0);
        assert_eq!(c.to_rgba8().get_pixel(0, 0), &Rgba([10, 20, 30, 255]));
    }

    /// 回归（T74 样张逐点校准）：
    /// · (198,134,52,204) over (47,51,47,255) → (167,117,51,255)（K 徽章实测）
    /// · (198,134,52,238) over (47,51,47,255) → (188,128,52,255)（K 徽章左上角实测）
    /// · (125,119,99,3) over 透明 → (85,85,85,3)（插画窗左缘 α=3 实测：canvas
    ///   premul 量化 (125,119,99)→(1,1,1) 后 unpremul 还原 (85,85,85)）
    #[test]
    fn paste_over_semantics_matches_canvas_quantization() {
        let mut c = Canvas::new(1, 1);
        c.paste(&one_pixel([47, 51, 47, 255]), 0, 0);
        c.paste(&one_pixel([198, 134, 52, 204]), 0, 0);
        assert_eq!(c.to_rgba8().get_pixel(0, 0), &Rgba([167, 117, 51, 255]));

        let mut c2 = Canvas::new(1, 1);
        c2.paste(&one_pixel([47, 51, 47, 255]), 0, 0);
        c2.paste(&one_pixel([198, 134, 52, 238]), 0, 0);
        assert_eq!(c2.to_rgba8().get_pixel(0, 0), &Rgba([188, 128, 52, 255]));

        let mut c3 = Canvas::new(1, 1);
        c3.paste(&one_pixel([125, 119, 99, 3]), 0, 0);
        assert_eq!(c3.to_rgba8().get_pixel(0, 0), &Rgba([85, 85, 85, 3]));
    }

    #[test]
    fn transparent_source_is_noop() {
        let mut c = Canvas::new(1, 1);
        c.paste(&one_pixel([47, 51, 47, 255]), 0, 0);
        let before = c.to_rgba8().get_pixel(0, 0).0;
        c.paste(&one_pixel([255, 255, 255, 0]), 0, 0);
        assert_eq!(c.to_rgba8().get_pixel(0, 0).0, before);
    }

    #[test]
    fn paste_clips_out_of_bounds() {
        let mut c = Canvas::new(1000, 1404);
        let mut src = RgbaImage::new(2, 2);
        src.put_pixel(1, 1, Rgba([1, 2, 3, 255]));
        // (998,1402) 让 src(1,1) 恰落在画布右下角；四角外贴不得 panic
        c.paste(&src, 998, 1402);
        assert_eq!(c.to_rgba8().get_pixel(999, 1403), &Rgba([1, 2, 3, 255]));
        c.paste(&src, -5, -5);
        c.paste(&src, 999, 1403);
    }

    #[test]
    fn fill_rect_clips_and_fills() {
        let mut c = Canvas::new(1000, 1404);
        c.fill_rect([10, 10, 5, 5], [32, 40, 46]);
        assert_eq!(c.to_rgba8().get_pixel(12, 12), &Rgba([32, 40, 46, 255]));
        assert_eq!(c.to_rgba8().get_pixel(10, 15), &Rgba([0, 0, 0, 0]));
        c.fill_rect([-5, -5, 10, 10], [1, 2, 3]);
        assert_eq!(c.to_rgba8().get_pixel(0, 0), &Rgba([1, 2, 3, 255]));
        c.fill_rect([0, 0, 0, 5], [1, 2, 3]); // 空矩形
    }

    #[test]
    fn premul_alpha_composition_is_associative_enough() {
        // 两层半透明叠加的 alpha 走 canvas 口径：sa + round(da·(255−sa)/255)
        let mut c = Canvas::new(1, 1);
        c.paste(&one_pixel([255, 0, 0, 128]), 0, 0);
        c.paste(&one_pixel([0, 255, 0, 128]), 0, 0);
        let p = c.to_rgba8().get_pixel(0, 0).0;
        // α: 128 + round(128·127/255) = 128 + 64 = 192（canvas 同式）
        assert_eq!(p[3], 192);
    }

    /// blend_solid 与 paste 同一条预乘链：a=204 的实色 (198,134,52) over
    /// (47,51,47) 应与 `paste` 一个 (198,134,52,204) 像素结果一致（T74 样张
    /// K 徽章实测点 (167,117,51)）。
    #[test]
    fn blend_solid_matches_paste_quantization() {
        let mut a = Canvas::new(1, 1);
        a.paste(&one_pixel([47, 51, 47, 255]), 0, 0);
        a.blend_solid(0, 0, [198, 134, 52], 204);
        let mut b = Canvas::new(1, 1);
        b.paste(&one_pixel([47, 51, 47, 255]), 0, 0);
        b.paste(&one_pixel([198, 134, 52, 204]), 0, 0);
        assert_eq!(a.to_rgba8().get_pixel(0, 0), b.to_rgba8().get_pixel(0, 0));
        assert_eq!(a.to_rgba8().get_pixel(0, 0), &Rgba([167, 117, 51, 255]));
        // 越界 / a=0 安全
        a.blend_solid(-1, 0, [1, 2, 3], 255);
        a.blend_solid(0, -1, [1, 2, 3], 255);
        a.blend_solid(0, 0, [9, 9, 9], 0);
    }

    #[test]
    fn paste_scaled_sizes_and_clips() {
        let mut src = RgbaImage::new(10, 10);
        for p in src.pixels_mut() {
            *p = Rgba([200, 100, 50, 255]);
        }
        let mut c = Canvas::new(1000, 1404);
        c.paste_scaled(&src, 10.4, 20.6, 30.2, 40.8);
        let img = c.to_rgba8();
        // round 定位/定盒：30×41 @(10,21)
        assert_eq!(img.get_pixel(12, 22), &Rgba([200, 100, 50, 255]));
        assert_eq!(img.get_pixel(39, 61), &Rgba([200, 100, 50, 255]));
        assert_eq!(img.get_pixel(40, 61), &Rgba([0, 0, 0, 0]));
        // 非法盒 no-op
        c.paste_scaled(&src, 0.0, 0.0, 0.0, 10.0);
        c.paste_scaled(&src, 0.0, 0.0, f32::NAN, 10.0);
        // 越界放大不 panic
        c.paste_scaled(&src, -5.0, -5.0, 2000.0, 2000.0);
    }
}
