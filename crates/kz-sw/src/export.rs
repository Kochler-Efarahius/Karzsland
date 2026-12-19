//! 离屏内存光栅化出口（T60 白板导出 PNG，T53 结论路线①）：egui tessellation →
//! [`rasterize_mesh`] 扫描线写内存缓冲 → RGBA 字节。与屏显同一光栅化器（AA 来自
//! egui tessellate 的羽化三角 + 纹理采样全量）——「导出与屏显像素同源」由这条链
//! 保证；T53 探针的扁平光栅化器禁止复用（T53 验收文档警告口径）。
//!
//! 窗口耦合只在 frame.rs 的 softbuffer present 段——本出口零窗口依赖（纯内存），
//! sw 实机路径与 kittest 测试路径共用。

use std::collections::HashMap;

use egui::{ClippedPrimitive, TextureId};

use super::raster::{apply_textures, mesh_bbox, rasterize_mesh};

/// 导出纹理表：TextureId → (RGBA8 预乘字节, 宽, 高)。与窗口路径的
/// `raster::TexTable` 同型（类型别名互认）；实机 = sw::SwApp.tex 传入（egui 不回读
/// 纹理像素，sw 表是唯一像素来源），测试 = 空表 + 导出 pass 自产字体图集。
pub type TexMap = HashMap<TextureId, (Vec<u8>, usize, usize)>;

/// 把一个 egui pass 的 tessellation 结果光栅化进内存缓冲，返回 RGBA8 字节
///（行主序 4 字节/像素，长 = w×h×4）。`delta` = 本 pass 的 TexturesDelta（字体
/// 图集 / 新纹理），先于光栅化应用进 seed 克隆——seed 与 delta 可同 id：导出走
/// 独立 egui Context，其字体图集恒为 Managed(0)，覆盖 seed 同 id 项即本 pass
/// 语义（卡图等 seed 纹理 id 不受影响）。
///
/// 底色 = `bg` 参数（实机 / 导出调用方传 style::BG 界面纸底，X5 同款；sw 不读
/// style tokens——5d-1 解耦后清屏色一律注入），与窗口 clear 语义一致。
pub fn rasterize_prims_rgba(
    seed: &TexMap,
    mut delta: egui::TexturesDelta,
    prims: Vec<ClippedPrimitive>,
    w: u32,
    h: u32,
    ppp: f32,
    bg: egui::Color32,
) -> Vec<u8> {
    let bg_bits = ((bg.r() as u32) << 16) | ((bg.g() as u32) << 8) | bg.b() as u32;
    let mut buf = vec![bg_bits; (w as usize) * (h as usize)];
    let mut tex: TexMap = seed.clone();
    apply_textures(&mut tex, &delta);
    // 已应用 → 显式 clear 免 Drop 的 debug_assert 误报（frame.rs 同纪律）。
    delta.clear();
    let stride = w as usize;
    for prim in &prims {
        let mesh = match &prim.primitive {
            egui::epaint::Primitive::Mesh(m) => m,
            // Callback / Clear 本导出路径不产（画布层只有 painter 形状与 mesh）。
            _ => continue,
        };
        let bbox = mesh_bbox(mesh, ppp);
        // 单带全图（y_off=0、sh=h）：导出是一次性离屏任务，不分带并行。
        rasterize_mesh(
            &mut buf,
            stride,
            w,
            h,
            &prim.clip_rect,
            mesh,
            ppp,
            &tex,
            0,
            0,
            h,
            &bbox,
            false,
        );
    }
    // u32 位型（0xAARRGGBB 位排布）→ RGBA8 字节序。
    let mut out = Vec::with_capacity(buf.len() * 4);
    for px in buf {
        out.push(((px >> 16) & 0xFF) as u8);
        out.push(((px >> 8) & 0xFF) as u8);
        out.push((px & 0xFF) as u8);
        out.push(255);
    }
    out
}
