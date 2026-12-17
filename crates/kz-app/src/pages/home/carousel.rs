//! 第二屏（黑底）：功能区截图轮播（中图 / 侧图 / 渐隐 / 入场）。
use super::*;

impl HomePage {
    /// 第二屏（黑）：功能区截图轮播。中间大图所属页 = center_idx（初始 = 上次退出
    /// 功能页）；左右 = 循环链相邻页侧图（灰度 32%、压边 190、外侧渐隐）；点中间
    /// 跳页、点侧图换中；悬停中间 = M-21 反色蒙版 +「跳转至 xx」。
    /// `enter` = 第二屏入场进度（#61）：中图先行小滑入，侧图滞后自外侧大位移滑入。
    #[allow(clippy::too_many_arguments)] // 轮播输入即这八样，同 draw_today 先例
    pub(super) fn draw_carousel(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        media: &mut CardMedia,
        shots_dir: &std::path::Path,
        screen: Rect,
        ctx: &Context,
        enter: f32,
    ) {
        let shots = feature_shots();
        let n = shots.len();
        let car_cy = screen.center().y;
        let cx = screen.center().x;
        let idx = self.center_idx;
        let center_page = shots[idx];
        let left_page = shots[neighbor(idx, -1, n)];
        let right_page = shots[neighbor(idx, 1, n)];
        // 入场进度分流：中图随 enter 直驱；侧图起点后移 25%（慢一拍）。
        let mid_e = egui::emath::easing::cubic_out(enter);
        let side_e = egui::emath::easing::cubic_out(
            ((enter - CAR_SIDE_LAG) / (1.0 - CAR_SIDE_LAG)).clamp(0.0, 1.0),
        );

        // ── 侧图（下层，先画；自外侧滑入 + 渐显，#61）──
        let side_cx = |sign: f32| cx + sign * (-CENTER_W / 2.0 - SIDE_W / 2.0 + SIDE_OVERLAP);
        for (sign, page) in [(-1.0, left_page), (1.0, right_page)] {
            let rect = Rect::from_center_size(
                Pos2::new(
                    side_cx(sign) + sign * (1.0 - side_e) * CAR_SIDE_SLIDE,
                    car_cy,
                ),
                Vec2::new(SIDE_W, SIDE_H),
            );
            let key = format!("homeg:{}", page.key());
            let tint = fade_pm(Color32::from_gray(SIDE_TINT_LUMA), side_e);
            match media.icon_texture(&key, &shots_dir.join(format!("{}.png", page.key()))) {
                Some(tex) => draw_cover(p, tex, rect, tint),
                None => {
                    p.rect_filled(rect, 0.0, fade_pm(SHOT_PLACEHOLDER, side_e));
                }
            }
            // 外侧渐隐（css mask 62% 点）：黑底渐变 mesh 覆盖外侧 38% 带。
            // sign 是换页索引方向，位置公式带负号。渐隐和文字按实际画面侧别排列。
            let side = (rect.center().x - cx).signum();
            fade_mesh(p, rect, side, SIDE_FADE_FRAC);
            // 只在侧图露出的外沿排字，窄窗时跟随视口，避免右侧页名被中图盖住。
            let visible = rect.intersect(screen).shrink2(Vec2::new(12.0, 8.0));
            let (pos, align) = if side < 0.0 {
                (visible.left_bottom(), egui::Align2::LEFT_BOTTOM)
            } else {
                (visible.right_bottom(), egui::Align2::RIGHT_BOTTOM)
            };
            let label = p.layout_no_wrap(
                page.label().into(),
                style::label(),
                fade_pm(style::DIMW, side_e),
            );
            if (cx - pos.x).abs() >= CENTER_W / 2.0 + label.size().x + 8.0 {
                p.galley(
                    align.anchor_size(pos, label.size()).min,
                    label,
                    style::ON_INK,
                );
            }
            let resp = ui.allocate_rect(rect, Sense::click());
            if resp.clicked() {
                self.prev_center_idx = Some(self.center_idx);
                self.switch_dir = sign; // 点左图 = 旧图向右推出、新图自左滑入
                self.center_idx = neighbor(idx, if sign < 0.0 { -1 } else { 1 }, n);
                self.center_switched_at = Some(ctx.time());
                ctx.request_repaint();
            }
        }

        // ── 中图（z 上层，后画）──
        // #60 换中动效 = **推移**：180ms 内新图自点击侧滑入、旧图向对侧推出
        // （#59 的 alpha 淡入过弱被否）。动画中画双帧，结束恒单帧。
        // 减少动效（产品 106）：推移进度直取终值——换中即时落位，无位移。
        let switch_t = match self.center_switched_at {
            Some(t0) if !anim::reduce_motion(ctx) => {
                let v = (((ctx.time() - t0) as f32) / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
                if v < 1.0 {
                    ctx.request_repaint();
                }
                Some((style::MOTION_SMALL.open_ease)(v))
            }
            Some(_) => Some(1.0),
            None => None,
        };
        let mut center_rect = Rect::from_center_size(
            Pos2::new(cx + (1.0 - mid_e) * CAR_ENTER_SLIDE, car_cy),
            Vec2::new(CENTER_W, CENTER_H),
        );
        if let (Some(t), Some(prev_idx)) = (switch_t, self.prev_center_idx) {
            let d = self.switch_dir;
            if t < 1.0 {
                // 旧图推出（对侧滑出）
                let prev_rect = center_rect.translate(egui::vec2(d * CENTER_W * t, 0.0));
                let prev_key = format!("home:{}", shots[prev_idx].key());
                if let Some(tex) = media.icon_texture(
                    &prev_key,
                    &shots_dir.join(format!("{}.png", shots[prev_idx].key())),
                ) {
                    draw_cover(p, tex, prev_rect, Color32::WHITE);
                }
                // 新图自点击侧滑入
                center_rect = center_rect.translate(egui::vec2(-d * CENTER_W * (1.0 - t), 0.0));
            }
        }
        let key = format!("home:{}", center_page.key());
        match media.icon_texture(&key, &shots_dir.join(format!("{}.png", center_page.key()))) {
            Some(tex) => draw_cover(p, tex, center_rect, fade_pm(Color32::WHITE, mid_e)),
            None => {
                p.rect_filled(center_rect, 0.0, fade_pm(SHOT_PLACEHOLDER, mid_e));
            }
        }
        pixel::stroke_rect(
            p,
            center_rect,
            Stroke::new(
                1.0,
                Color32::from_white_alpha((128.0 * mid_e).round() as u8),
            ),
            egui::StrokeKind::Inside,
        );
        // 实际截图常有白底，局部黑底保证浅色页名可读。
        let label = p.layout_no_wrap(
            center_page.label().into(),
            style::label(),
            fade_pm(style::ON_INK, mid_e),
        );
        let pos = center_rect.left_bottom() + Vec2::new(12.0, -8.0 - label.size().y);
        p.rect_filled(
            Rect::from_min_size(pos, label.size()).expand2(Vec2::new(6.0, 3.0)),
            0.0,
            fade_pm(style::DIM, mid_e),
        );
        p.galley(pos, label, style::ON_INK);
        // M-21 反色蒙版 +「跳转至 xx」；点击跳页。
        let resp = ui.allocate_rect(center_rect, Sense::click());
        invert_mask::gray_overlay(
            ui,
            center_rect,
            ui.make_persistent_id("home_center_mask"),
            resp.hovered(),
            &format!("跳转至 {}", center_page.label()),
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.requested_page = Some(center_page);
        }
    }
}

/// FEATURE_SHOTS 数据驱动（#56：轮播 = 顶栏 6 页循环链；图按 `Page::key()` 取
/// `assets/home-shots/<key>.png`——页面完成后重拍替换，列表即生效）。
pub(super) fn feature_shots() -> Vec<Page> {
    Page::ALL.to_vec()
}

/// 侧图外侧渐隐：黑底色 mesh（外缘 alpha 1 → 内缘 alpha 0，真渐变非分段 tint）。
/// sign −1 = 左图（左侧渐隐）/ +1 = 右图。与黑屏融合 = css mask 等效。
pub(super) fn fade_mesh(p: &Painter, rect: Rect, sign: f32, fade_frac: f32) {
    let band_w = rect.width() * fade_frac;
    let band = if sign < 0.0 {
        Rect::from_min_size(rect.left_top(), Vec2::new(band_w, rect.height()))
    } else {
        Rect::from_min_size(
            Pos2::new(rect.right() - band_w, rect.top()),
            Vec2::new(band_w, rect.height()),
        )
    };
    let (outer_x, inner_x) = if sign < 0.0 {
        (band.left(), band.right())
    } else {
        (band.right(), band.left())
    };
    let mut mesh = egui::Mesh::default();
    let solid = Color32::from_black_alpha(255);
    let clear = Color32::from_black_alpha(0);
    mesh.colored_vertex(Pos2::new(outer_x, band.top()), solid);
    mesh.colored_vertex(Pos2::new(outer_x, band.bottom()), solid);
    mesh.colored_vertex(Pos2::new(inner_x, band.top()), clear);
    mesh.colored_vertex(Pos2::new(inner_x, band.bottom()), clear);
    let base = mesh.vertices.len() - 4;
    mesh.add_triangle(base as u32, (base + 1) as u32, (base + 2) as u32);
    mesh.add_triangle((base + 1) as u32, (base + 2) as u32, (base + 3) as u32);
    p.add(mesh);
}
