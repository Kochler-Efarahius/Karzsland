//! CPU 光栅化器：TexturesDelta 应用 + 扫描线三角 + src-over 预乘混合。

use std::sync::atomic::Ordering;

use super::stats::*;

/// egui 纹理像素表（TexturesDelta 应用目标）：TextureId → RGBA8 预乘位图。
/// 与导出口 [`crate::TexMap`] 同型（类型别名互认）；壳经 [`crate::Renderer::textures`]
/// 只读访问。
pub type TexTable = std::collections::HashMap<egui::TextureId, (Vec<u8>, usize, usize)>;

/// mesh 物理像素 bbox（每帧算一次，各行带复用——D1「每带 bbox 预算」）。
#[derive(Clone, Copy)]
pub(super) struct MeshBbox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

pub(super) fn mesh_bbox(mesh: &egui::epaint::Mesh, ppp: f32) -> MeshBbox {
    let (mut b, mut min_max) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for v in &mesh.vertices {
        let (x, y) = (v.pos[0] * ppp, v.pos[1] * ppp);
        b.0 = b.0.min(x);
        b.1 = b.1.min(y);
        min_max.0 = min_max.0.max(x);
        min_max.1 = min_max.1.max(y);
    }
    MeshBbox {
        x0: b.0,
        y0: b.1,
        x1: min_max.0,
        y1: min_max.1,
    }
}

/// TexturesDelta → 位图表（全量 set/free + atlas 局部补丁 memcpy，评审 P0-1 语义）。
pub(super) fn apply_textures(tex: &mut TexTable, delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            let img = &d.image;
            let size = (img.width(), img.height());
            let rgba = match img {
                // ImageData 0.38 仅 Color 一个变体（epaint image.rs），穷尽匹配无 wildcard。
                egui::ImageData::Color(c) => c
                    .pixels()
                    .iter()
                    .flat_map(|c| c.to_array())
                    .collect::<Vec<u8>>(),
            };
            // epaint 契约：pos=None = 整图替换；Some([px,py]) = 补丁，memcpy 进全尺寸图
            // （评审 P0-1：整表替换会让 atlas 变成小补丁 → 纯色 rect 采到透明 texel 全黑）。
            match d.pos {
                None => {
                    tex.insert(*id, (rgba, size.0, size.1));
                }
                Some([px, py]) => {
                    let entry = tex
                        .entry(*id)
                        .or_insert_with(|| (vec![0u8; size.0 * size.1 * 4], size.0, size.1));
                    let (buf, tw, _) = entry;
                    for row in 0..size.1 {
                        let dst = ((py + row) * *tw + px) * 4;
                        let src = row * size.0 * 4;
                        buf[dst..dst + size.0 * 4].copy_from_slice(&rgba[src..src + size.0 * 4]);
                    }
                }
            }
        }
    }
    for id in &delta.free {
        tex.remove(id);
    }
}

/// 一个 clipped mesh 的 CPU 光栅化（扫描线，最近邻纹理采样，src-over 预乘混合）。
#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_mesh(
    data: &mut [u32],
    stride: usize,
    sw: u32,
    sh: u32,
    clip: &egui::Rect,
    mesh: &egui::epaint::Mesh,
    ppp: f32,
    tex: &TexTable,
    y_off: i32,
    start: usize,
    h_full: u32,
    bbox: &MeshBbox,
    stats: bool,
) {
    // 坐标域约定：clip 入参 = 逻辑屏域；sh = 带高；h_full = 全屏高。
    // 内部把 clip ∩ 带 ∩ 屏幕换算成「物理带域」传 raster_tri——bbox/clip/顶点
    // 三处同域，早退与扫描才正确（首版 clip.max.y 被误钳到带高 → 可见内容被砍）。
    let verts = &mesh.vertices;
    let idx = &mesh.indices;
    let tex_bits = mesh.texture_id;
    let img = tex.get(&tex_bits);
    let dump = stats && MESH_DETAIL_FRAME.load(Ordering::Relaxed) > 0;
    let px_before = if dump {
        FRAME_PIXELS.load(Ordering::Relaxed)
    } else {
        0
    };

    // mesh 级 bbox 早退（S3）：bbox 由 frame 每帧算一次复用（D1），这里只做相交判定。
    let (bx0, by0, bx1, by1) = (bbox.x0, bbox.y0, bbox.x1, bbox.y1);
    let cx0 = (clip.min.x * ppp).max(0.0);
    let cx1 = (clip.max.x * ppp).min(sw as f32);
    // clip ∩ 带 ∩ 屏幕（屏域物理坐标）。
    // start 是任务首行相对原行带的偏移。裁剪与写入只覆盖任务本身。
    let top = y_off as f32 + start as f32;
    let cy0s = (clip.min.y * ppp).max(0.0).max(top);
    let cy1s = (clip.max.y * ppp).min(h_full as f32).min(top + sh as f32);
    // 空区间（含首页固定视口墙的屏外 clip / 带外区间）→ 整 mesh 跳过。
    if cx0 > cx1 || cy0s > cy1s || bx1 < cx0 || bx0 > cx1 || by1 < cy0s || by0 > cy1s {
        if stats {
            MESH_SKIPPED.fetch_add(1, Ordering::Relaxed);
        }
        return;
    }
    // 物理带域 clip（raster_tri 直接用；y 已减带顶，x 保持物理）。
    let phys_clip = egui::Rect::from_min_max(
        egui::pos2(cx0, cy0s - y_off as f32),
        egui::pos2(cx1, cy1s - y_off as f32),
    );

    // 纯色底（fonts atlas 等 Managed 纹理若缺席表 → 退化为白底纹理=不透明）
    for [i0, i1, i2] in idx.as_chunks::<3>().0 {
        let (a, b, c) = (
            verts[*i0 as usize],
            verts[*i1 as usize],
            verts[*i2 as usize],
        );
        // 大网格可能横跨几十个任务。先仅用纵坐标剔除带外三角，
        // 避免为每个任务重复传递顶点、转换横坐标和计算完整包围盒。
        let ay = a.pos.y * ppp;
        let by = b.pos.y * ppp;
        let cy = c.pos.y * ppp;
        if (ay < cy0s && by < cy0s && cy < cy0s) || (ay > cy1s && by > cy1s && cy > cy1s) {
            if stats {
                TRI_SKIPPED.fetch_add(1, Ordering::Relaxed);
            }
            continue;
        }
        raster_tri(
            data, stride, sw, sh, &phys_clip, a, b, c, img, ppp, y_off, start, stats,
        );
    }
    if dump {
        let px = FRAME_PIXELS.load(Ordering::Relaxed) - px_before;
        if px > 0 {
            let detail = format!(
                "px={:>9} tri={:>5} tex={} texsize={} clip=({:.0},{:.0})-({:.0},{:.0}) bbox=({:.0},{:.0})-({:.0},{:.0})",
                px,
                mesh.indices.len() / 3,
                img.is_some(),
                img.map_or("-".to_owned(), |(_, w, h)| format!("{w}x{h}")),
                clip.min.x, clip.min.y, clip.max.x, clip.max.y,
                bx0 / ppp, by0 / ppp, bx1 / ppp, by1 / ppp,
            );
            MESH_DETAIL.lock().unwrap().push(detail);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn raster_tri(
    data: &mut [u32],
    stride: usize,
    sw: u32,
    sh: u32,
    clip: &egui::Rect,
    a: egui::epaint::Vertex,
    b: egui::epaint::Vertex,
    c: egui::epaint::Vertex,
    img: Option<&(Vec<u8>, usize, usize)>,
    ppp: f32,
    y_off: i32,
    start: usize,
    stats: bool,
) {
    // 物理带域坐标：顶点 ×ppp 后立即减带顶（bbox/扫描全带域一致）。
    let mut vs = [a, b, c];
    // Vertex.pos = 逻辑点（评审 P1-4）：光栅化在物理像素域，须 ×ppp。
    for v in &mut vs {
        v.pos[0] *= ppp;
        v.pos[1] = v.pos[1] * ppp - y_off as f32;
    }
    // 三角级 bbox 早退：clip 已是物理带域（rasterize_mesh 换算好）。
    let cx0 = clip.min.x.max(0.0);
    let cy0 = clip.min.y.max(start as f32);
    let cx1 = clip.max.x.min(sw as f32);
    let cy1 = clip.max.y.min(start as f32 + sh as f32);
    let (tx0, ty0, tx1, ty1) = (
        vs[0].pos[0].min(vs[1].pos[0]).min(vs[2].pos[0]),
        vs[0].pos[1].min(vs[1].pos[1]).min(vs[2].pos[1]),
        vs[0].pos[0].max(vs[1].pos[0]).max(vs[2].pos[0]),
        vs[0].pos[1].max(vs[1].pos[1]).max(vs[2].pos[1]),
    );
    if tx1 < cx0 || tx0 > cx1 || ty1 < cy0 || ty0 > cy1 {
        if stats {
            TRI_SKIPPED.fetch_add(1, Ordering::Relaxed);
        }
        return;
    }
    if stats {
        TRI_TOTAL.fetch_add(1, Ordering::Relaxed);
    }
    let mut pixel_cover = 0usize;
    vs.sort_by(|p, q| p.pos[1].total_cmp(&q.pos[1]));
    let (t, m, btm) = (vs[0], vs[1], vs[2]);
    // clip 值已在 bbox 早退处算好（cx0..cy1）。

    let y0 = (t.pos[1].ceil().max(cy0) as i32).max(0);
    let y1 = (btm.pos[1].floor().min(cy1) as i32).min(start as i32 + sh as i32 - 1);
    if y0 > y1 {
        return;
    }
    // 轻量边插值（纯色分支专用）：只算 x。
    let edge_x = |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, y: f32| -> f32 {
        let dy = q.pos[1] - p.pos[1];
        let k = if dy.abs() < 1e-6 {
            0.0
        } else {
            (y - p.pos[1]) / dy
        };
        p.pos[0] + (q.pos[0] - p.pos[0]) * k
    };

    // ── 纯色快速路径（60fps 方案①）：三顶点同色 + 常量采样 → 跳过 uv/色插值与
    // 采样循环（过绘大头 = 全屏纯色层/罩/底，这条路径决定帧率）。
    // 常量采样判定：无纹理（=白 texel），或三顶点 uv 全同（epaint 0.38 白 texel
    // 并入 fonts atlas——纯色 rect 的 uv 恒指向同一 texel，读一次即常量；
    // 1×1 纹理任意 uv 亦然）。α=255 → 整行 fill（memset 级）；α<255 → 行内
    // 常量 src-over，避免逐像素采样。
    let const_texel: Option<[u8; 4]> = match img {
        None => Some([255, 255, 255, 255]),
        Some((px, tw, th)) if a.uv == b.uv && b.uv == c.uv => {
            let tu = ((a.uv[0].clamp(0.0, 1.0) * *tw as f32).floor() as usize).min(*tw - 1);
            let tv = ((a.uv[1].clamp(0.0, 1.0) * *th as f32).floor() as usize).min(*th - 1);
            let off = (tv * *tw + tu) * 4;
            Some([px[off], px[off + 1], px[off + 2], px[off + 3]])
        }
        Some(_) => None,
    };
    if let Some(texel) = const_texel {
        if a.color == b.color && b.color == c.color {
            let col = [
                (a.color.r() as u32 * texel[0] as u32 / 255),
                (a.color.g() as u32 * texel[1] as u32 / 255),
                (a.color.b() as u32 * texel[2] as u32 / 255),
                (a.color.a() as u32 * texel[3] as u32 / 255),
            ];
            for y in y0..=y1 {
                let yf = y as f32 + 0.5;
                if yf < t.pos[1] || yf > btm.pos[1] {
                    continue;
                }
                let xl = edge_x(&t, &btm, yf);
                let xr = if yf < m.pos[1] {
                    edge_x(&t, &m, yf)
                } else {
                    edge_x(&m, &btm, yf)
                };
                let (mut xa, mut xb) = (xl, xr);
                if xa > xb {
                    std::mem::swap(&mut xa, &mut xb);
                }
                let x0 = (xa.ceil().max(cx0) as i32).max(0);
                let x1 = (xb.floor().min(cx1) as i32).min(sw as i32 - 1);
                if x0 > x1 {
                    continue;
                }
                let row = (y as usize - start) * stride;
                pixel_cover += (x1 - x0 + 1) as usize;
                if col[3] == 255 {
                    // 不透明：整行覆盖同值。
                    let bits = (255 << 24) | (col[0] << 16) | (col[1] << 8) | col[2];
                    data[row + x0 as usize..=row + x1 as usize].fill(bits);
                } else {
                    for dst in &mut data[row + x0 as usize..=row + x1 as usize] {
                        *dst = over(col, *dst);
                    }
                }
            }
            if stats {
                FRAME_PIXELS.fetch_add(pixel_cover, Ordering::Relaxed);
            }
            return;
        }
    }

    // 卡面、图标和文字通常只用一种顶点色。保留原来的边插值、像素覆盖与 UV
    // 累加顺序，跳过逐像素四通道浮点插值。旋转图片仍按每个像素的 v 采样。
    let tint =
        (a.color == b.color && b.color == c.color).then(|| a.color.to_array().map(u32::from));
    // ── 渐变/纹理路径（60fps 方案②：行内增量递推替代逐像素除法与 lerp 乘法）。
    let edge =
        |p: &egui::epaint::Vertex, q: &egui::epaint::Vertex, y: f32| -> (f32, f32, f32, [f32; 4]) {
            // 返回 (x, u, v, 顶点色)——线性插值 x / uv / color（P2-6 重心插值：
            // 渐变与整页透明度不再用单顶点近似，M-01 淡入与渐变瓦片正确）。
            let dy = q.pos[1] - p.pos[1];
            let k = if dy.abs() < 1e-6 {
                0.0
            } else {
                (y - p.pos[1]) / dy
            };
            let x = p.pos[0] + (q.pos[0] - p.pos[0]) * k;
            let u = p.uv[0] + (q.uv[0] - p.uv[0]) * k;
            let v = p.uv[1] + (q.uv[1] - p.uv[1]) * k;
            let pc = [
                p.color.r() as f32,
                p.color.g() as f32,
                p.color.b() as f32,
                p.color.a() as f32,
            ];
            let qc = [
                q.color.r() as f32,
                q.color.g() as f32,
                q.color.b() as f32,
                q.color.a() as f32,
            ];
            let col = [
                pc[0] + (qc[0] - pc[0]) * k,
                pc[1] + (qc[1] - pc[1]) * k,
                pc[2] + (qc[2] - pc[2]) * k,
                pc[3] + (qc[3] - pc[3]) * k,
            ];
            (x, u, v, col)
        };
    for y in y0..=y1 {
        let yf = y as f32 + 0.5;
        if yf < t.pos[1] || yf > btm.pos[1] {
            continue;
        }
        // 长边 t→btm；短边 = yf 在 t..m 时 t→m，否则 m→btm。
        let (xl, ul, vl, cl) = edge(&t, &btm, yf);
        let short = if yf < m.pos[1] {
            edge(&t, &m, yf)
        } else {
            edge(&m, &btm, yf)
        };
        let (mut xa, mut ua, mut va, mut ca) = (short.0, short.1, short.2, short.3);
        let (mut xb, mut ub, mut vb, mut cb) = (xl, ul, vl, cl);
        if xa > xb {
            std::mem::swap(&mut xa, &mut xb);
            std::mem::swap(&mut ua, &mut ub);
            std::mem::swap(&mut va, &mut vb);
            std::mem::swap(&mut ca, &mut cb);
        }
        let x0 = (xa.ceil().max(cx0) as i32).max(0);
        let x1 = (xb.floor().min(cx1) as i32).min(sw as i32 - 1);
        if x0 > x1 {
            continue;
        }
        let span = (xb - xa).max(1e-6);
        let row = (y as usize - start) * stride;
        pixel_cover += (x1 - x0 + 1) as usize;
        // 行内增量递推：行首算一次起点值，逐像素 +d（省 k 除法与 6 次 lerp 乘法；
        // f32 累加误差 ~1e-4，颜色 ±1 不可见）。
        let inv = 1.0 / span;
        let dk = (x0 as f32 + 0.5) - xa;
        let du = (ub - ua) * inv;
        let dv = (vb - va) * inv;
        let (mut uu, mut vv) = (ua + (ub - ua) * dk * inv, va + (vb - va) * dk * inv);
        let pixels = &mut data[row + x0 as usize..=row + x1 as usize];
        if let (Some(color), Some((tex, width, height))) = (tint, img) {
            if dv == 0.0 {
                let start = texel_index(vv, *height) * *width * 4;
                sample_row(pixels, &tex[start..start + *width * 4], color, uu, du);
            } else {
                for dst in pixels {
                    *dst = blend8(color, img, uu, vv, *dst);
                    uu += du;
                    vv += dv;
                }
            }
            continue;
        }
        let mut c = [
            ca[0] + (cb[0] - ca[0]) * dk * inv,
            ca[1] + (cb[1] - ca[1]) * dk * inv,
            ca[2] + (cb[2] - ca[2]) * dk * inv,
            ca[3] + (cb[3] - ca[3]) * dk * inv,
        ];
        let dcl = [
            (cb[0] - ca[0]) * inv,
            (cb[1] - ca[1]) * inv,
            (cb[2] - ca[2]) * inv,
            (cb[3] - ca[3]) * inv,
        ];
        for dst in pixels {
            let cc = [
                ((c[0] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[1] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[2] + 0.5).clamp(0.0, 255.0)) as u32,
                ((c[3] + 0.5).clamp(0.0, 255.0)) as u32,
            ];
            *dst = blend8(cc, img, uu, vv, *dst);
            uu += du;
            vv += dv;
            c[0] += dcl[0];
            c[1] += dcl[1];
            c[2] += dcl[2];
            c[3] += dcl[3];
        }
    }
    if stats {
        FRAME_PIXELS.fetch_add(pixel_cover, Ordering::Relaxed);
    }
}

/// 归一化 UV 最近邻采样。浮点转无符号整数自带负数归零与向下截断。
#[inline]
fn texel_index(uv: f32, size: usize) -> usize {
    ((uv * size as f32) as usize).min(size - 1)
}

#[inline]
fn modulate(color: [u32; 4], texel: &[u8; 4]) -> [u32; 4] {
    std::array::from_fn(|i| color[i] * u32::from(texel[i]) / 255)
}

/// 水平纹理行，白色顶点不调色，不透明像素直接覆盖。保留透明边缘的预乘混合。
fn sample_row(dst: &mut [u32], rgba: &[u8], color: [u32; 4], mut u: f32, du: f32) {
    let row = rgba.as_chunks::<4>().0;
    // 图片宽度在 u32 范围内。热循环只转换到 32 位，再拓宽为数组索引，
    // 避免 x64 上每像素执行浮点到无符号 64 位的转换。
    let width = row.len() as f32;
    let last = row.len() - 1;
    let index = |u: f32| ((u * width) as u32 as usize).min(last);
    if color == [255; 4] {
        for pixel in dst {
            let [r, g, b, a] = row[index(u)];
            *pixel = if a == 255 {
                u32::from_be_bytes([a, r, g, b])
            } else {
                over([r, g, b, a].map(u32::from), *pixel)
            };
            u += du;
        }
    } else {
        for pixel in dst {
            let texel = &row[index(u)];
            *pixel = over(modulate(color, texel), *pixel);
            u += du;
        }
    }
}

#[inline]
fn blend8(color: [u32; 4], img: Option<&(Vec<u8>, usize, usize)>, u: f32, v: f32, dst: u32) -> u32 {
    let src = match img {
        Some((px, tw, th)) => {
            let idx = texel_index(v, *th) * *tw + texel_index(u, *tw);
            modulate(color, &px.as_chunks::<4>().0[idx])
        }
        None => color,
    };
    over(src, dst)
}

/// 预乘混合，含加色像素（alpha 为零但 RGB 非零），保留原来的整数舍入。
#[inline]
fn over([sr, sg, sb, sa]: [u32; 4], dst: u32) -> u32 {
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let inv = 255 - sa;
    // x/255 用魔数乘移精确替代（x·0x8081>>23，x ≤ 65535 域内零误差）——
    // 原整数除 idiv ~30 cycles × 每像素 3 次，是纯色路径的最大内耗。
    let div255 = |x: u32| (x * 0x8081) >> 23;
    let r = (sr + div255(dr * inv)).min(255);
    let g = (sg + div255(dg * inv)).min(255);
    let b = (sb + div255(db * inv)).min(255);
    (255 << 24) | (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod tests {
    use super::*;

    // P4 的采样和混合公式，单独计算以检测边缘采样、舍入和加色差异。
    fn reference(color: [u32; 4], tex: &[u8], u: f32, dst: u32) -> u32 {
        let width = tex.len() / 4;
        let i = ((u.clamp(0.0, 1.0) * width as f32).floor() as usize).min(width - 1);
        let src: [u32; 4] = std::array::from_fn(|c| color[c] * u32::from(tex[i * 4 + c]) / 255);
        let channel = |c: usize, shift: u32| {
            (src[c] + ((dst >> shift) & 255) * (255 - src[3]) / 255).min(255)
        };
        0xff00_0000 | channel(0, 16) << 16 | channel(1, 8) << 8 | channel(2, 0)
    }

    #[test]
    fn row_matches_reference_for_tints_transparency_and_reversed_uv() {
        let tex: Vec<_> = (0..=255u8).flat_map(|a| [a / 3, a / 2, 7, a]).collect();
        for color in [[255; 4], [120, 0, 97, 132], [0; 4], [255, 127, 11, 0]] {
            for (u, du) in [(-0.2, 0.003), (1.2, -0.003), (1.0, 0.0), (0.0, 0.0)] {
                let mut pixels = [0x0031_71af; 512];
                sample_row(&mut pixels, &tex, color, u, du);
                let mut x = u;
                for actual in pixels {
                    assert_eq!(actual, reference(color, &tex, x, 0x0031_71af));
                    x += du;
                }
            }
        }
    }

    #[test]
    fn rotated_texture_matches_when_a_band_is_split() {
        let mut mesh = egui::Mesh::default();
        mesh.add_rect_with_uv(
            egui::Rect::from_min_max(egui::pos2(-3.2, 2.4), egui::pos2(48.6, 64.1)),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        for v in &mut mesh.vertices {
            v.pos.x += v.pos.y * 0.17;
            v.pos.y -= v.pos.x * 0.17;
        }
        let mut tex = TexTable::new();
        tex.insert(
            mesh.texture_id,
            ((0..63u8).flat_map(|i| [i, 2, 3, 255]).collect(), 7, 9),
        );
        let bbox = mesh_bbox(&mesh, 1.25);
        let render = |part: usize| {
            let mut data = vec![0u32; 64 * 37];
            for (i, slice) in data.chunks_mut(64 * part).enumerate() {
                rasterize_mesh(
                    slice,
                    64,
                    64,
                    (slice.len() / 64) as u32,
                    &egui::Rect::EVERYTHING,
                    &mesh,
                    1.25,
                    &tex,
                    13,
                    i * part,
                    50,
                    &bbox,
                    false,
                );
            }
            data
        };
        let whole = render(37);
        assert!(whole.iter().any(|&p| p != 0));
        for part in [1, 13, 16, 21] {
            assert_eq!(whole, render(part));
        }
    }

    #[test]
    fn triangles_touching_task_and_clip_edges_match_full_pass() {
        let mut mesh = egui::Mesh::default();
        for y in [0.0, 3.2, 6.4, 9.6, 12.8] {
            mesh.add_colored_rect(
                egui::Rect::from_min_size(egui::pos2(1.0, y), egui::vec2(5.0, 3.2)),
                egui::Color32::from_white_alpha(128),
            );
        }
        let bbox = mesh_bbox(&mesh, 1.25);
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 3.2), egui::pos2(8.0, 12.8));
        let tex = TexTable::new();
        let render = |step: usize| {
            let mut pixels = vec![0; 10 * 20];
            for (i, rows) in pixels.chunks_mut(step * 10).enumerate() {
                rasterize_mesh(
                    rows,
                    10,
                    10,
                    step as u32,
                    &clip,
                    &mesh,
                    1.25,
                    &tex,
                    0,
                    i * step,
                    20,
                    &bbox,
                    false,
                );
            }
            pixels
        };
        let full = render(20);
        assert_ne!(full[4 * 10 + 3], 0);
        assert_ne!(full[16 * 10 + 3], 0);
        assert_eq!(render(4), full);
    }

    #[test]
    fn non_square_texture_clamps_both_axes() {
        let texture = ((1..=6u8).flat_map(|r| [r, 2, 3, 255]).collect(), 3, 2);
        for (u, v, expected) in [
            (-1.0, -0.5, 1),
            (1.0, 0.0, 3),
            (0.4, 0.5, 5),
            (1.25, 2.0, 6),
        ] {
            assert_eq!(
                blend8([255; 4], Some(&texture), u, v, 0),
                0xff00_0203 | expected << 16
            );
        }
    }
}
