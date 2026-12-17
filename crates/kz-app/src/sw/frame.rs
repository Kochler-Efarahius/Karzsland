//! draw 编排：一帧 = 输入 → App::ui → tess → TexturesDelta → 光栅化 → BitBlt。

use super::raster::{apply_textures, mesh_bbox, rasterize_mesh, MeshBbox};
use super::stats::*;
use super::*;

impl SwApp {
    pub(super) fn draw(&mut self, el: &ActiveEventLoop) {
        let t0 = Instant::now();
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
        {
            let data: &mut [u32] = &mut buf;
            // 清屏色沿用原 clear_color 语义（X5 纸底）；最高字节必须 0（P1-5）。
            let bg = crate::style::BG;
            let bg_bits = ((bg.r() as u32) << 16) | ((bg.g() as u32) << 8) | bg.b() as u32;
            let seg_t0 = Instant::now();
            data.fill(bg_bits);
            // 行带并行（rayon，报备理由见 Cargo.toml）：每带独立光栅化全部 mesh——
            // src-over 逐像素独立无跨界混合，带间零同步；带外三角被 bbox 早退砍。
            let n_bands = rayon::current_num_threads().clamp(1, 16);
            let band = (h as usize).div_ceil(n_bands);
            // D1：mesh bbox 每帧算一次（原本每带重算一遍顶点 bbox，16 带 = 16×）；
            // 统计计数只在 KARZS_FPS 下累加（热路径原子操作归零）。
            let stats = self.fps_log;
            let metas: Vec<Option<MeshBbox>> = prims
                .iter()
                .map(|prim| match &prim.primitive {
                    egui::epaint::Primitive::Mesh(m) => Some(mesh_bbox(m, ppp)),
                    _ => None,
                })
                .collect();
            let bands: Vec<&mut [u32]> = data.chunks_mut(band * stride).collect();
            bands
                .into_par_iter()
                .enumerate()
                .for_each(|(bi, band_slice)| {
                    let y_off = (bi * band) as i32;
                    let band_h = (band_slice.len() / stride) as u32;
                    let y0 = y_off as f32;
                    let y1 = y_off as f32 + band_h as f32;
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
                            band_slice, stride, w, band_h, clip, mesh, ppp, &self.tex, y_off, h,
                            bbox, stats,
                        );
                    }
                });
            self.seg.mesh += seg_t0.elapsed().as_secs_f32() * 1000.0;
        }
        let seg_t0 = Instant::now();
        buf.present().expect("present");
        self.seg.present += seg_t0.elapsed().as_secs_f32() * 1000.0;
        if !self.painted_once {
            self.painted_once = true;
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
