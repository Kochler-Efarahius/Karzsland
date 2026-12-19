//! 帧驱动：一帧 = run_ui → 平台输出 → TexturesDelta → 视口命令 → tess → 光栅化 →
//! BitBlt。事件循环 / UI 闭包 / 帧后处理在壳（kz-app `shell` 模块）——本文件只收
//! egui 输出与 present 之间的渲染步骤，逐步对应解耦前 `SwApp::draw` 帧内段。

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::epaint::{ClippedPrimitive, Primitive};
use egui_winit::State as EguiWinitState;
use rayon::prelude::*;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use super::raster::{apply_textures, mesh_bbox, rasterize_mesh, MeshBbox};
use super::stats::*;
use super::{FrameInfo, FrameSeg, Renderer};

pub(super) struct PreviousFrame {
    size: (u32, u32),
    ppp: f32,
    time: Instant,
    prims: Vec<ClippedPrimitive>,
    metas: Vec<Option<MeshBbox>>,
}

// 两端内容相同的图元不影响差分。中间有新增、删除或重排时，取新旧图元可见范围的并集。
// 只缩小提交区域，内存缓冲每帧仍完整绘制。没有变化时也全量提交以响应系统重画。
fn damage(
    (old, old_bounds): (&[ClippedPrimitive], &[Option<MeshBbox>]),
    (new, new_bounds): (&[ClippedPrimitive], &[Option<MeshBbox>]),
    ppp: f32,
    w: u32,
    h: u32,
) -> Option<softbuffer::Rect> {
    let same = |(a, b): &(&ClippedPrimitive, &ClippedPrimitive)| {
        a.clip_rect == b.clip_rect
            && matches!((&a.primitive, &b.primitive),
            (Primitive::Mesh(x),Primitive::Mesh(y)) if x == y)
    };
    let start = old.iter().zip(new).take_while(same).count();
    let (old, new) = (&old[start..], &new[start..]);
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take_while(same)
        .count();
    let old = &old[..old.len() - tail];
    let new = &new[..new.len() - tail];
    let mut rect = egui::Rect::NOTHING;
    // 复用光栅化时已算好的物理包围盒。取新旧两帧与裁剪区的交集，
    // 贴着裁剪边界的零宽交集也要保留。
    let mut include = |p: &ClippedPrimitive, bbox: Option<MeshBbox>| {
        let mut bounds = p.clip_rect * ppp;
        if let Some(b) = bbox {
            bounds = bounds.intersect(egui::Rect::from_min_max(
                egui::pos2(b.x0, b.y0),
                egui::pos2(b.x1, b.y1),
            ));
        }
        if !bounds.is_negative() {
            rect = rect.union(bounds);
        }
    };
    for (i, p) in old.iter().enumerate() {
        if old.len() != new.len() || !same(&(p, &new[i])) {
            include(p, old_bounds[start + i]);
            if old.len() == new.len() {
                include(&new[i], new_bounds[start + i]);
            }
        }
    }
    if old.len() != new.len() {
        for (i, p) in new.iter().enumerate() {
            include(p, new_bounds[start + i]);
        }
    }
    if !rect.is_positive() {
        return None;
    }
    // 光栅化包含右、下边界，向外取整并保留一个物理像素余量。
    let x = (rect.min.x.floor() as u32).saturating_sub(1);
    let y = (rect.min.y.floor() as u32).saturating_sub(1);
    let right = (rect.max.x.ceil() as u32).saturating_add(1).min(w);
    let bottom = (rect.max.y.ceil() as u32).saturating_add(1).min(h);
    Some(softbuffer::Rect {
        x,
        y,
        width: right.checked_sub(x)?.try_into().ok()?,
        height: bottom.checked_sub(y)?.try_into().ok()?,
    })
}

fn mesh_bounds(prims: &[ClippedPrimitive], ppp: f32) -> Vec<Option<MeshBbox>> {
    prims
        .iter()
        .map(|p| match &p.primitive {
            Primitive::Mesh(m) => Some(mesh_bbox(m, ppp)),
            _ => None,
        })
        .collect()
}

impl Renderer {
    /// 一帧渲染。`frame_start` = 壳侧 draw 起点（差分 50ms 连绘窗口的基准，与解耦前
    /// t0 同值）；`clear` = 清屏色（壳传 style::BG）；`ui` = 每帧 UI pass（泛型闭包，
    /// 帧内零动态分发）。视口 Close 与零尺寸帧不 present（`presented = false`）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn frame(
        &mut self,
        egui_state: &mut EguiWinitState,
        window: &Window,
        el: &ActiveEventLoop,
        frame_start: Instant,
        raw_input: egui::RawInput,
        clear: egui::Color32,
        ui: impl FnMut(&mut egui::Ui),
    ) -> FrameInfo {
        let mut seg = FrameSeg::default();

        // ── UI（真实 App：与 bin/kittest 同一份渲染路径）──
        let seg_t0 = Instant::now();
        let mut out = egui_state.egui_ctx().run_ui(raw_input, ui);
        seg.ui += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 平台输出：光标 / 剪贴板 / OpenUrl / IME（评审 P3-8：IME 中文输入出口）──
        egui_state.handle_platform_output_with_event_loop(window, el, out.platform_output);

        // ── 纹理（epaint 契约：绘制前应用 set / free，含 atlas 局部补丁语义）──
        let seg_t0 = Instant::now();
        let textures_changed = !out.textures_delta.is_empty();
        apply_textures(&mut self.tex, &out.textures_delta);
        // 已应用 → 显式 clear 免 Drop 的 debug_assert 误报（release 静默、debug panic；
        // S0 未暴露是因为 spike 只跑 release——eframe 同款纪律）。
        out.textures_delta.clear();
        seg.tex += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 视口命令（App 用到的全集：Visible / InnerSize 钳制 / OuterPosition / Close）──
        if let Some(vo) = out.viewport_output.get(&egui::ViewportId::ROOT) {
            let mut actions = Vec::new(); // Copy/Paste/Screenshot 本 App 不发，落地即弃
            egui_winit::process_viewport_commands(
                egui_state.egui_ctx(),
                &mut self.viewport_info,
                vo.commands.clone(),
                window,
                &mut actions,
            );
        }
        if self
            .viewport_info
            .events
            .contains(&egui::ViewportEvent::Close)
        {
            self.viewport_info.events.clear();
            return FrameInfo {
                presented: false,
                first_frame: false,
                close_requested: true,
                pixels_per_point: out.pixels_per_point,
                size: (0, 0),
                seg,
            };
        }
        self.viewport_info.events.clear();

        // ── 光栅化 → softbuffer present ──
        let sz = window.inner_size();
        let (w, h) = (sz.width, sz.height);
        if w == 0 || h == 0 {
            return FrameInfo {
                presented: false,
                first_frame: false,
                close_requested: false,
                pixels_per_point: out.pixels_per_point,
                size: (w, h),
                seg,
            };
        }
        let ppp = out.pixels_per_point;
        let seg_t0 = Instant::now();
        let prims = egui_state.egui_ctx().tessellate(out.shapes, ppp);
        seg.tess += seg_t0.elapsed().as_secs_f32() * 1000.0;
        self.surface
            .resize(w.try_into().expect("w>0"), h.try_into().expect("h>0"))
            .expect("resize");
        let mut buf = self.surface.buffer_mut().expect("buffer");
        let stride = w as usize;
        let metas;
        {
            let data: &mut [u32] = &mut buf;
            // 清屏色 = clear 参数（壳传 style::BG，X5 纸底）；最高字节必须 0（P1-5）。
            let bg_bits = ((clear.r() as u32) << 16) | ((clear.g() as u32) << 8) | clear.b() as u32;
            let seg_t0 = Instant::now();
            // 行带并行（rayon，报备理由见 Cargo.toml）：每带独立光栅化全部 mesh——
            // src-over 逐像素独立无跨界混合，带间零同步；带外三角被 bbox 早退砍。
            let workers = rayon::current_num_threads().clamp(1, 16);
            // 拆分任务但保留原行带的坐标原点。改变原点会影响旋转卡面 UV 的浮点舍入。
            let band = (h as usize).div_ceil(workers);
            let part = band.div_ceil(3).max(16);
            // D1：mesh bbox 每帧算一次（原本每带重算一遍顶点 bbox，16 带 = 16×）；
            // 统计计数只在 KARZS_FPS 下累加（热路径原子操作归零）。
            let stats = self.stats;
            metas = mesh_bounds(&prims, ppp);
            data.par_chunks_mut(band * stride)
                .enumerate()
                .flat_map(|(bi, rows)| {
                    rows.par_chunks_mut(part * stride)
                        .enumerate()
                        .map(move |(i, slice)| (bi * band, i * part, slice))
                })
                .for_each(|(origin, start, band_slice)| {
                    // 每条带由同一线程清屏并绘制，避免主线程先串行写完整个缓冲。
                    band_slice.fill(bg_bits);
                    let y_off = origin as i32;
                    let band_h = (band_slice.len() / stride) as u32;
                    let y0 = (origin + start) as f32;
                    let y1 = y0 + band_h as f32;
                    for (pi, prim) in prims.iter().enumerate() {
                        let (clip, mesh, bbox) = match (&prim.primitive, &metas[pi]) {
                            (egui::epaint::Primitive::Mesh(m), Some(b)) => (&prim.clip_rect, m, b),
                            _ => continue,
                        };
                        if stats {
                            FRAME_MESHES.fetch_add(1, Ordering::Relaxed);
                            FRAME_TRIS.fetch_add(mesh.indices.len() / 3, Ordering::Relaxed);
                            MESH_TOTAL.fetch_add(1, Ordering::Relaxed);
                        }
                        // 带外 bbox 预算：整 mesh 与本带无交集 → 不进光栅化（省 clip 换算）。
                        if bbox.y1 < y0 || bbox.y0 > y1 {
                            if stats {
                                MESH_SKIPPED.fetch_add(1, Ordering::Relaxed);
                            }
                            continue;
                        }
                        rasterize_mesh(
                            band_slice, stride, w, band_h, clip, mesh, ppp, &self.tex, y_off,
                            start, h, bbox, stats,
                        );
                    }
                });
            seg.mesh += seg_t0.elapsed().as_secs_f32() * 1000.0;
        }
        let seg_t0 = Instant::now();
        // 仅连续绘制且上帧缓冲有效时允许局部提交。纹理补丁、切换窗口及停顿后全刷。
        let region = self
            .previous
            .as_ref()
            .filter(|p| {
                !textures_changed
                    && buf.age() == 1
                    && p.size == (w, h)
                    && p.ppp == ppp
                    && frame_start.saturating_duration_since(p.time) < Duration::from_millis(50)
            })
            .and_then(|p| damage((&p.prims, &p.metas), (&prims, &metas), ppp, w, h));
        if let Some(rect) = region {
            buf.present_with_damage(&[rect]).expect("present");
        } else {
            buf.present().expect("present");
        }
        self.previous = Some(PreviousFrame {
            size: (w, h),
            ppp,
            time: Instant::now(),
            prims,
            metas,
        });
        seg.present += seg_t0.elapsed().as_secs_f32() * 1000.0;
        let first_frame = !self.presented_any;
        self.presented_any = true;
        FrameInfo {
            presented: true,
            first_frame,
            close_requested: false,
            pixels_per_point: ppp,
            size: (w, h),
            seg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn damage(
        old: &[ClippedPrimitive],
        new: &[ClippedPrimitive],
        ppp: f32,
        w: u32,
        h: u32,
    ) -> Option<softbuffer::Rect> {
        super::damage(
            (old, &mesh_bounds(old, ppp)),
            (new, &mesh_bounds(new, ppp)),
            ppp,
            w,
            h,
        )
    }

    fn item(x: f32, id: u64) -> ClippedPrimitive {
        let clip_rect = egui::Rect::from_min_size(egui::pos2(x, 1.0), egui::vec2(10.0, 4.0));
        let mut mesh = egui::epaint::Mesh::with_texture(egui::TextureId::Managed(id));
        mesh.add_rect_with_uv(clip_rect, egui::Rect::ZERO, egui::Color32::WHITE);
        ClippedPrimitive {
            clip_rect,
            primitive: Primitive::Mesh(mesh),
        }
    }

    #[test]
    fn damage_uses_visible_bounds_and_skips_stable_middle() {
        let mut a = [item(10.0, 0), item(70.0, 1), item(30.0, 2)];
        let mut b = [item(15.0, 0), item(70.0, 1), item(35.0, 2)];
        for p in a.iter_mut().chain(&mut b) {
            p.clip_rect = egui::Rect::EVERYTHING;
        }
        b[2].clip_rect.max.x = 41.0;
        let r = damage(&a, &b, 1.0, 100, 50).expect("两处变化");
        assert_eq!((r.x, r.y, r.width.get(), r.height.get()), (9, 0, 33, 6));
    }

    #[test]
    fn damage_includes_old_and_new_clips_but_excludes_stable_ends() {
        let a = [item(0.0, 0), item(10.0, 1), item(60.0, 2)];
        let b = [item(0.0, 0), item(30.0, 1), item(60.0, 2)];
        let r = damage(&a, &b, 1.25, 100, 50).expect("移动");
        assert_eq!((r.x, r.y, r.width.get(), r.height.get()), (11, 0, 40, 8));
        assert!(damage(&a, &a, 1.25, 100, 50).is_none());
        let c = [item(0.0, 0), item(60.0, 2)];
        for (old, new) in [(&a[..], &c[..]), (&c[..], &a[..])] {
            let r = damage(old, new, 1.0, 100, 50).expect("增删");
            assert_eq!((r.x, r.width.get()), (9, 12));
        }
    }

    #[test]
    fn damage_clamps_at_window_and_checks_mesh_content() {
        let r = damage(&[item(90.0, 1)], &[item(90.0, 2)], 1.0, 96, 3).expect("换纹理");
        assert_eq!((r.x, r.y, r.width.get(), r.height.get()), (89, 0, 7, 3));
        assert!(damage(&[], &[item(110.0, 2)], 1.0, 96, 3).is_none());
    }
}
