//! draw 编排：一帧 = 输入 → App::ui → tess → TexturesDelta → 光栅化 → BitBlt。

use super::raster::{apply_textures, mesh_bbox, rasterize_mesh, MeshBbox};
use super::stats::*;
use super::*;
use egui::epaint::{ClippedPrimitive, Primitive};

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

impl SwApp {
    pub(super) fn draw(&mut self, el: &ActiveEventLoop) {
        let t0 = Instant::now();
        // 只在取证时记录真实绘制调用，不加定时器，不触发重绘。
        if self.trace_draw {
            tracing::info!(at_ms = self.main_start.elapsed().as_millis() as u64, "draw");
        }
        // 取证句柄每帧喂入（F11 / KARZS_DEV_SHOT 用；双门 cfg 与 dev_shot 模块一致）。
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        {
            self.app.window_hwnd = window_hwnd(&self.window);
        }

        // ── 输入 + UI（真实 App：与 bin/kittest 同一份渲染路径）──
        let mut raw = self.egui_state.take_egui_input(&self.window);
        // KARZS_FPS 测量钩子：每帧交替方向注入滚轮 → 首页吸附动画反向打断重定向
        // （#57 语义）永不结束 → 30 帧窗口 = 纯动画期帧率口径（自动化可测）。必须
        // 每帧注入：静止 = 无帧 = 帧内注入永不发生（首帧起爆后动画自持）。
        if self.fps_log {
            let dir = if self.frame_ms_n.is_multiple_of(2) {
                -50.0
            } else {
                50.0
            };
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dir),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Default::default(),
            });
        }
        let seg_t0 = Instant::now();
        let mut out = self.egui_ctx.run_ui(raw, |ui| self.app.ui(ui));
        self.seg.ui += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 平台输出：光标 / 剪贴板 / OpenUrl / IME（评审 P3-8：IME 中文输入出口）──
        self.egui_state.handle_platform_output_with_event_loop(
            &self.window,
            el,
            out.platform_output,
        );

        // ── 纹理（epaint 契约：绘制前应用 set / free，含 atlas 局部补丁语义）──
        let seg_t0 = Instant::now();
        let textures_changed = !out.textures_delta.is_empty();
        apply_textures(&mut self.tex, &out.textures_delta);
        // 已应用 → 显式 clear 免 Drop 的 debug_assert 误报（release 静默、debug panic；
        // S0 未暴露是因为 spike 只跑 release——eframe 同款纪律）。
        out.textures_delta.clear();
        self.seg.tex += seg_t0.elapsed().as_secs_f32() * 1000.0;

        // ── 视口命令（App 用到的全集：Visible / InnerSize 钳制 / OuterPosition / Close）──
        if let Some(vo) = out.viewport_output.get(&egui::ViewportId::ROOT) {
            let mut actions = Vec::new(); // Copy/Paste/Screenshot 本 App 不发，落地即弃
            egui_winit::process_viewport_commands(
                &self.egui_ctx,
                &mut self.viewport_info,
                vo.commands.clone(),
                &self.window,
                &mut actions,
            );
        }
        if self
            .viewport_info
            .events
            .contains(&egui::ViewportEvent::Close)
        {
            self.viewport_info.events.clear();
            self.exit(el);
            return;
        }
        self.viewport_info.events.clear();

        // ── 光栅化 → softbuffer present ──
        let sz = self.window.inner_size();
        let (w, h) = (sz.width, sz.height);
        if w == 0 || h == 0 {
            return;
        }
        let ppp = out.pixels_per_point;
        let seg_t0 = Instant::now();
        let prims = self.egui_ctx.tessellate(out.shapes, ppp);
        self.seg.tess += seg_t0.elapsed().as_secs_f32() * 1000.0;
        self.surface
            .resize(w.try_into().expect("w>0"), h.try_into().expect("h>0"))
            .expect("resize");
        let mut buf = self.surface.buffer_mut().expect("buffer");
        let stride = w as usize;
        let metas;
        {
            let data: &mut [u32] = &mut buf;
            // 清屏色沿用原 clear_color 语义（X5 纸底）；最高字节必须 0（P1-5）。
            let bg = crate::style::BG;
            let bg_bits = ((bg.r() as u32) << 16) | ((bg.g() as u32) << 8) | bg.b() as u32;
            let seg_t0 = Instant::now();
            // 行带并行（rayon，报备理由见 Cargo.toml）：每带独立光栅化全部 mesh——
            // src-over 逐像素独立无跨界混合，带间零同步；带外三角被 bbox 早退砍。
            let workers = rayon::current_num_threads().clamp(1, 16);
            // 拆分任务但保留原行带的坐标原点。改变原点会影响旋转卡面 UV 的浮点舍入。
            let band = (h as usize).div_ceil(workers);
            let part = band.div_ceil(3).max(16);
            // D1：mesh bbox 每帧算一次（原本每带重算一遍顶点 bbox，16 带 = 16×）；
            // 统计计数只在 KARZS_FPS 下累加（热路径原子操作归零）。
            let stats = self.fps_log;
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
            self.seg.mesh += seg_t0.elapsed().as_secs_f32() * 1000.0;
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
                    && t0.saturating_duration_since(p.time) < std::time::Duration::from_millis(50)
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
        self.seg.present += seg_t0.elapsed().as_secs_f32() * 1000.0;
        if !self.painted_once {
            let elapsed_ms = self.main_start.elapsed().as_millis() as u64;
            self.painted_once = true;
            #[cfg(windows)]
            crate::splash::finish();
            tracing::info!(
                elapsed_ms,
                draw_ms = t0.elapsed().as_millis() as u64,
                "主界面首次提交"
            );
            println!(
                "[sw] main→主界面首次提交 = {} ms",
                self.main_start.elapsed().as_millis()
            );
            let _ = std::io::stdout().flush();
            // 仅在真正提交首帧后启动，命中时不复制卡表。
            self.app
                .media
                .preheat(self.app.data.cards.iter().map(|c| (&c.id, &c.image_rel)));
        }

        // ── T60 白板导出后处理：app.rs（UI pass 内）rfd 定好保存路径后置位请求，
        //    渲染在主 pass 之后做——卡图 / 图片纹理像素只存在于本帧光栅化器的
        //    TexTable（egui 不回读纹理），导出走同一张表（见 sw/export.rs）。
        if let Some(path) = self.app.board.pending_export_path.take() {
            let images = self
                .app
                .store
                .as_ref()
                .and_then(|s| self.app.board.image_paths(s.images_root()));
            let result = crate::pages::board::export::render_board_png(
                &self.app.board.data,
                Some(&mut self.app.media),
                &self.app.data,
                images,
                &self.tex,
            );
            match result {
                Ok(png) => match std::fs::write(&path, png) {
                    Ok(()) => self.app.toast.show(
                        &self.egui_ctx,
                        crate::widgets::toast::Kind::Success,
                        "已导出白板 PNG",
                    ),
                    Err(e) => self.app.toast.show(
                        &self.egui_ctx,
                        crate::widgets::toast::Kind::Error,
                        format!("写入文件失败：{e}"),
                    ),
                },
                Err(e) => self.app.toast.show(
                    &self.egui_ctx,
                    crate::widgets::toast::Kind::Error,
                    format!("导出 PNG 失败：{e}"),
                ),
            }
        }

        // ── 帧耗时统计（KARZS_FPS=1：每 120 帧平均，测动效期光栅化帧率口径）──
        if self.fps_log {
            self.frame_ms_sum += t0.elapsed().as_secs_f32() * 1000.0;
            self.frame_ms_n += 1;
            if self.frame_ms_n >= 30 {
                let dumped = MESH_DETAIL_FRAME.swap(0, Ordering::Relaxed);
                let details = std::mem::take(&mut *MESH_DETAIL.lock().unwrap());
                if dumped == 0 {
                    MESH_DETAIL_FRAME.store(1, Ordering::Relaxed);
                } else {
                    let mut sorted = details;
                    sorted.sort_by_key(|d| {
                        std::cmp::Reverse(
                            d.split_once("px=")
                                .unwrap()
                                .1
                                .split(' ')
                                .next()
                                .unwrap()
                                .parse::<usize>()
                                .unwrap_or(0),
                        )
                    });
                    for (i, d) in sorted.iter().take(8).enumerate() {
                        println!("[sw-mesh{}] {d}", i + 1);
                    }
                    println!("[sw-mesh] 共 {} 个有像素 mesh，以上 top8", sorted.len());
                    let _ = std::io::stdout().flush();
                }
                let (m_total, m_skip) = (
                    MESH_TOTAL.swap(0, Ordering::Relaxed),
                    MESH_SKIPPED.swap(0, Ordering::Relaxed),
                );
                let (t_total, t_skip) = (
                    TRI_TOTAL.swap(0, Ordering::Relaxed),
                    TRI_SKIPPED.swap(0, Ordering::Relaxed),
                );
                let meshes = FRAME_MESHES.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let tris = FRAME_TRIS.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let px = FRAME_PIXELS.swap(0, Ordering::Relaxed) / self.frame_ms_n as usize;
                let pct = |a: usize, b: usize| {
                    if b > 0 {
                        a as f64 / b as f64 * 100.0
                    } else {
                        0.0
                    }
                };
                let n = self.frame_ms_n as f32;
                let scroll = self.app.home.scroll;
                println!(
                    "[sw-fps] 近 {} 帧平均 = {:.1} ms（≈{:.0} fps，scroll={:.0}）| 分段 ui {:.1} tex {:.1} tess {:.1} mesh {:.1} present {:.1} | mesh/帧 {} 三角/帧 {} 像素/帧 {} mesh 裁剪 {:.0}% 三角裁剪 {:.0}%",
                    self.frame_ms_n,
                    self.frame_ms_sum / n,
                    1000.0 * n / self.frame_ms_sum,
                    scroll,
                    self.seg.ui / n,
                    self.seg.tex / n,
                    self.seg.tess / n,
                    self.seg.mesh / n,
                    self.seg.present / n,
                    meshes,
                    tris,
                    px,
                    pct(m_skip, m_total),
                    pct(t_skip, t_total),
                );
                let _ = std::io::stdout().flush();
                self.frame_ms_sum = 0.0;
                self.frame_ms_n = 0;
                self.seg = FrameSeg::default();
            }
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
