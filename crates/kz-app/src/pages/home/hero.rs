//! 第一屏（白底 hero）：标题排版 + 墨迹显影 + M-19 入场。
use super::*;

impl HomePage {
    /// 第一屏（白）：M-19 两段入场（英文划过 → 中文下方浮现，#59 恢复 #56 v4）；
    /// 层序（#63 两层蒙版定稿）= 墨迹（黑底）→ 白中文（底层白字）→ 黑英文（顶层黑
    /// 字压其上）：常态纯净白底黑字，墨迹扫过处露出「黑底白字」；标题垂直位 = 上
    /// 黄金位（固定）；墨迹 = 纯黑硬边液体带（快甩成丝、慢移成淤、1s 后向内消失）。
    pub(super) fn draw_hero(&mut self, p: &Painter, ctx: &Context, screen: Rect, s: f32) {
        let now = ctx.time();
        // ── 墨滴采样（相邻点距离超阈值才落新滴；方向 = 鼠标移动方向）──
        // 坐标存屏 0 局部系（滚动时墨迹随屏走）。
        // 墨迹采样闸门（#64）：滚离吸附位（scroll>1）期间持续续期封锁、回屏 0 后
        // 静默 0.2s——吸附滚动期间鼠标在屏 0 局部系直线平移，会画出笔直一条线；
        // 静默期清采样锚点，闸门解除后首滴不与旧位置连线。
        if s > 1.0 {
            self.ink_gate_until = Some(now + INK_GATE_SECS);
        }
        let gated = self.ink_gate_until.is_some_and(|t| now < t);
        if gated {
            self.last_ink_pos = None;
            self.last_ink_t = None;
        }
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        if !gated && pointer.is_some_and(|pt| screen.contains(pt)) {
            let pt = Pos2::new(
                pointer.unwrap().x - screen.left(),
                pointer.unwrap().y - screen.top(),
            );
            match self.last_ink_pos {
                None => {
                    self.ink_drop_at(pt, Vec2::ZERO, 0.0, now);
                    self.last_ink_pos = Some(pt);
                    self.last_ink_t = Some(now);
                }
                Some(last) => {
                    let d = pt - last;
                    let len = d.length();
                    if len >= INK_SAMPLE_DIST {
                        // 甩速归一（本帧扫过距 / 帧间隔，px/s → 0..1）：快甩远溅细流。
                        let dt = self.last_ink_t.map_or(0.016, |t| (now - t).max(0.001));
                        let spd = ((len / dt as f32) / INK_SPD_REF).clamp(0.0, 1.0);
                        let dir = if len > f32::EPSILON {
                            d / len
                        } else {
                            Vec2::ZERO
                        };
                        // #62：沿扫过路径每 SAMPLE_DIST 补一滴——快速甩动也全覆盖。
                        let n = (len / INK_SAMPLE_DIST) as usize;
                        let step = d / n as f32;
                        for i in 1..=n {
                            self.ink_drop_at(last + step * i as f32, dir, spd, now);
                        }
                        self.last_ink_pos = Some(last + step * n as f32);
                        self.last_ink_t = Some(now);
                    }
                }
            }
        }
        // 生命周期：泼出（cubic ease-out）→ 存活 1s → 二次方曲线半径向内收缩到 0；
        // 全部落定被 retain 清空后自然停帧（T90 静止零重绘）。
        self.ink_drops
            .retain(|d| now - d.born < INK_LIFE + INK_FADE_DUR);
        // 墨滴按出生时间追加。全都静止时，等最早的一滴开始收缩再唤醒。
        if let (Some(first), Some(last)) = (self.ink_drops.first(), self.ink_drops.last()) {
            let wait = first.born + INK_LIFE - now;
            if wait > 0.0 && now - last.born >= f64::from(INK_SPLASH_DUR.max(INK_BLOOM_DUR)) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            } else {
                ctx.request_repaint();
            }
        }

        // M-19 入场（None = 终态；快照确定性不随时钟漂移）。中文不入场——
        // #60：同高度白字**常驻**（白底隐形 / 黑英文字形上显形 / 墨迹上显影）。
        // 减少动效（产品 106）：t1 与位移/淡入同源，直取终值（T82c 顶栏同口径）。
        let t1 = match self.entered_at {
            Some(t0) if !anim::reduce_motion(ctx) => {
                let p1 = (((now - t0) as f32) / ENTRANCE_DUR).clamp(0.0, 1.0);
                if p1 < 1.0 {
                    ctx.request_repaint();
                }
                (style::MOTION_SMALL.open_ease)(p1)
            }
            _ => 1.0,
        };

        // #62/#63：标题垂直位 = 上黄金位（0.618 从底部量），需求方拍板固定此位。
        let title_cy = screen.top() + screen.height() * HERO_TITLE_T;
        // ── 层序（#63 两层蒙版定稿）＝墨迹（底层的黑底）→ 白中文（底层白字）→
        // 黑英文（顶层黑字压其上）：常态 = 纯净白底黑字（白中文白底隐形、被字母
        // 笔画压住无白痕）；墨迹扫过处露出「黑底白字」──
        // ── 液体墨带（#61 几何绘制：逐滴实心圆 + 相邻滴圆头连接带——纯黑
        // 硬边；快甩变细（INK_THIN）、飞溅断连（INK_BREAK_F）= 慢移成淤、快甩成丝）──
        if !self.ink_drops.is_empty() {
            let mut prev: Option<(Pos2, f32)> = None;
            for d in &self.ink_drops {
                let age = now - d.born;
                let sp = ((age as f32) / INK_SPLASH_DUR).clamp(0.0, 1.0);
                let splash =
                    d.dir * (INK_SPLASH_DIST * d.splash_f * egui::emath::easing::cubic_out(sp));
                let bloom =
                    (style::MOTION_SMALL.open_ease)(((age as f32) / INK_BLOOM_DUR).clamp(0.0, 1.0));
                let shrink = if age > INK_LIFE {
                    let q = (((age - INK_LIFE) / INK_FADE_DUR) as f32).clamp(0.0, 1.0);
                    1.0 - q * q // 二次方曲线：由边缘向内
                } else {
                    bloom
                };
                let r = INK_R * d.r_mul * shrink * (1.0 - INK_THIN * d.spd);
                let pos = Pos2::new(d.pos.x + splash.x, d.pos.y + splash.y);
                if r > 0.5 {
                    p.circle_filled(pos, r, Color32::BLACK);
                    if let Some((pp, pr)) = prev {
                        // 连接带宽 = 窄端直径（液体颈缩）；超断连距 = 飞溅孤点。
                        let gap = (pos - pp).length();
                        if gap < INK_BREAK_F * pr.max(r) {
                            p.line_segment([pp, pos], Stroke::new(2.0 * pr.min(r), Color32::BLACK));
                        }
                    }
                }
                prev = Some((pos, r));
            }
        }
        // ── 底层白字（墨迹 = 其黑底；白底上隐形；被顶层黑英文字母笔画压住）——
        // #64 加粗 + 字号 96 上下平齐英文大写字面 ──
        bold_spaced_text(
            p,
            Pos2::new(screen.center().x, title_cy),
            "卡兹大陆",
            &FontId::new(HERO_ZH_PX, egui::FontFamily::Name(style::MEDIUM.into())),
            HERO_ZH_SPACING,
            Color32::WHITE,
            HERO_ZH_BOLD_PX,
        );
        // ── 顶层黑英文（划过 + 淡入，M-19）──
        let en_c = Pos2::new(screen.center().x + (1.0 - t1) * -ENTRANCE_SLIDE, title_cy);
        spaced_text(
            p,
            en_c,
            "KARZSLAND",
            FontId::new(HERO_EN_PX, egui::FontFamily::Name(style::MEDIUM.into())),
            HERO_EN_SPACING,
            Color32::from_black_alpha((t1 * 255.0).round() as u8),
        );
    }
}

/// 加粗字距白字（#64：8 方向偏移叠加同一 galley = 笔画每侧加粗——项目无 Bold
/// 字重文件（T08 只子集 Regular/Medium），中文标题在墨迹黑底上需更重字重；
/// 一次排版 9 次绘制，无重复排版开销）。
pub(super) fn bold_spaced_text(
    p: &Painter,
    center: Pos2,
    text: &str,
    font: &FontId,
    spacing: f32,
    color: Color32,
    bold_px: f32,
) {
    let mut total = 0.0;
    let mut gals = Vec::with_capacity(text.chars().count());
    for ch in text.chars() {
        let gal = p.layout_no_wrap(ch.to_string(), font.clone(), color);
        total += gal.size().x + spacing;
        gals.push(gal);
    }
    total -= spacing;
    let offs = [
        (0.0, 0.0),
        (bold_px, 0.0),
        (-bold_px, 0.0),
        (0.0, bold_px),
        (0.0, -bold_px),
        (bold_px, bold_px),
        (-bold_px, -bold_px),
        (bold_px, -bold_px),
        (-bold_px, bold_px),
    ];
    let mut x = center.x - total / 2.0;
    for gal in &gals {
        let h = gal.size().y;
        let pos = Pos2::new(x, center.y - h / 2.0);
        for (dx, dy) in offs {
            p.galley(Pos2::new(pos.x + dx, pos.y + dy), gal.clone(), color);
        }
        x += gal.size().x + spacing;
    }
}
