//! 第三/四屏背景：固定视口卡牌墙 + 淡黑层。
use super::*;

impl HomePage {
    /// 第三/四屏背景：卡牌墙（固定视口）→ 淡黑层 66.6%（#62 模糊层删除，两屏同
    /// 观感）。clip = 屏 2∪屏 3 可见区（滚动过渡中交界自然裁开）。
    pub(super) fn draw_wall_bg(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        deps: &mut HomeDeps<'_>,
        rect: Rect,
        s: f32,
        vh: f32,
    ) {
        // 墙纹理预触发（#62）：首页任何屏都先把全部池卡的后台加载发出去——滚到
        // 第三屏时通常已就绪（debug worker 慢，加载中途整片灰底被误读为「完全
        // 相同的卡牌」）；pending 集合防重，每帧空查廉价。放 early-return 之前。
        // 首屏先提交，下一帧再预取两屏之外的墙卡。可见墙卡仍由下方按需加载。
        if ui.ctx().cumulative_frame_nr() > 0 {
            let (wall_cards, data, media) = (deps.wall_cards, &deps.data, &mut deps.media);
            for id in wall_cards {
                if let Some(&i) = data.by_id.get(id) {
                    media.grid_texture(id, &data.cards[i].image_rel);
                }
            }
        }
        let clip = Rect::from_min_max(
            Pos2::new(rect.left(), (rect.top() + 2.0 * vh - s).max(rect.top())),
            Pos2::new(rect.right(), (rect.top() + 4.0 * vh - s).min(rect.bottom())),
        );
        if clip.height() <= 1.0 || deps.wall_cards.is_empty() {
            return;
        }
        let wp = p.with_clip_rect(clip);
        // 墙卡尺寸 = 卡牌库 6 行等效布局（左栏 253 + egui 窗口 margin 运行时取值，
        // 与 cards 页 CentralPanel 一致——不写死像素）。
        let m = ui.style().spacing.window_margin;
        let bar_h = crate::widgets::top_bar::BAR_H_EXPANDED;
        let cw = crate::widgets::browse::grid_layout(
            vh - bar_h - f32::from(m.top) * 2.0,
            rect.width() - style::SIDE_FILTER_W - f32::from(m.left) * 2.0,
            WALL_ROWS,
        )
        .0;
        let ch = cw * crate::widgets::card_tile::IMG_RATIO;

        // ── 最下层：卡牌墙（固定视口，-16° 砖块交错；旋转后视口 AABB 外扩一圈确保覆盖）──
        let ang = WALL_ANGLE_DEG.to_radians();
        let rot = egui::emath::Rot2::from_angle(ang);
        let (ca, sa) = (ang.cos(), ang.sin());
        let center = rect.center();
        let col_w = cw + WALL_GAP;
        let row_h = ch + WALL_GAP;
        let ext_x = rect.width() / 2.0 * ca.abs() + rect.height() / 2.0 * sa.abs() + col_w;
        let ext_y = rect.width() / 2.0 * sa.abs() + rect.height() / 2.0 * ca.abs() + row_h;
        let cols = (ext_x / col_w).ceil() as i32;
        let rows = (ext_y / row_h).ceil() as i32;
        let mut gi = 0usize;
        for col in -cols..=cols {
            for row in -rows..=rows {
                // 砖块交错：奇数列整体下移半格（墙局部系）。
                let gy = row as f32 * row_h
                    + if col.rem_euclid(2) == 1 {
                        row_h / 2.0
                    } else {
                        0.0
                    };
                let gx = col as f32 * col_w;
                let c = center + rot * egui::vec2(gx, gy);
                if !rect.expand(row_h).contains(c) {
                    continue; // 视口外一格余量裁剪（旋转边缘覆盖保底）
                }
                let id = &deps.wall_cards[gi % deps.wall_cards.len()];
                gi += 1;
                let tex = deps.data.by_id.get(id).and_then(|&i| {
                    let card = &deps.data.cards[i];
                    deps.media.grid_texture(id, &card.image_rel)
                });
                let tint = Color32::WHITE;
                wall_tile(&wp, tex, c, cw, ch, rot, tint);
            }
        }
        // ── 上层：淡黑层 66.6% 纯黑（#61；#62 模糊层删除后 = 背景最后一层）──
        wp.rect_filled(
            clip,
            0.0,
            Color32::from_black_alpha((WALL_DIM_ALPHA * 255.0).round() as u8),
        );
    }
}

/// 卡牌墙一格：纹理就绪 = 旋转卡面 mesh（UV 全图）；未就绪 = 旋转灰块（布局可见
/// ——快照确定性：灰底布局锁形，worker 异步时序免疫）。
#[allow(clippy::too_many_arguments)] // 墙格输入即这七样，同 top_bar::show 先例
pub(super) fn wall_tile(
    p: &Painter,
    tex: Option<&TextureHandle>,
    c: Pos2,
    w: f32,
    h: f32,
    rot: egui::emath::Rot2,
    tint: Color32,
) {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let off = [
        rot * egui::vec2(-hw, -hh),
        rot * egui::vec2(hw, -hh),
        rot * egui::vec2(hw, hh),
        rot * egui::vec2(-hw, hh),
    ];
    let pos = |i: usize| Pos2::new(c.x + off[i].x, c.y + off[i].y);
    let mut m = match tex {
        Some(t) => {
            let mut m = egui::Mesh::with_texture(t.id());
            let uvs = [
                Pos2::ZERO,
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
            ];
            for (i, uv) in uvs.into_iter().enumerate() {
                m.vertices.push(egui::epaint::Vertex {
                    pos: pos(i),
                    uv,
                    color: tint,
                });
            }
            m
        }
        None => {
            let mut m = egui::Mesh::default();
            for i in 0..4 {
                m.colored_vertex(pos(i), SHOT_PLACEHOLDER);
            }
            m
        }
    };
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]); // 共享对角线 TL-BR（[0,1,2,1,2,3] 会蝴蝶结）
    p.add(m);
}
