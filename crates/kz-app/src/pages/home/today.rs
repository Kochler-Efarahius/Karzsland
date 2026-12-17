//! 第三屏（黑底）：今日一卡 + 文本行 + 分类词。
use super::*;

impl HomePage {
    /// 第三屏（黑，吸附点③）：今日一卡（随机可构筑官方卡，App 启动随机好）卡图
    /// 卡底 + 文本行「{费用}k {国家}{稀有度}{类型} {卡名}」（决策 #56 以例为准）+
    /// 底缘分类词（悬停字号放大 M-21③、点击线性下滑到页底 M-20）。
    #[allow(clippy::too_many_arguments)] // 三屏输入即这八样，同 top_bar::show 先例
    pub(super) fn draw_today(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        deps: &mut HomeDeps<'_>,
        screen: Rect,
        ctx: &Context,
        vh: f32,
        total: f32,
    ) {
        let cx = screen.center().x;
        // 矮窗给说明、按钮和底部分类词留出空间，常规窗口仍用原 84px 上距。
        const CAP_H: f32 = 20.0;
        const BUTTON_GAP: f32 = 10.0;
        const BUTTON_H: f32 = 26.0;
        let button_bottom = TODAY_CAP_GAP + CAP_H + BUTTON_GAP + BUTTON_H;
        let available = (vh - button_bottom - CAT_BOTTOM - CAT_PX_HOVER - 16.0).max(1.0);
        let top = TODAY_TOP.min((available - TODAY_H).max(0.0));
        let size = Vec2::new(TODAY_W, TODAY_H) * (available / TODAY_H).min(1.0);
        let card_rect = Rect::from_min_size(Pos2::new(cx - size.x / 2.0, screen.top() + top), size);
        let mut card_clicked = false;
        if let Some(id) = deps.today_card {
            // full_texture（原图 416×585，单槽换卡清旧）——瓦片半尺寸放大到 259 会糊。
            let tex = deps.data.by_id.get(id).and_then(|&i| {
                let c = &deps.data.cards[i];
                deps.media.full_texture(&c.id, &c.image_rel)
            });
            match tex {
                Some(tex) => draw_cover(p, tex, card_rect, Color32::WHITE),
                None => {
                    // 缺卡图 = 灰底占位即终态、不绘卡名（#55③）。
                    p.rect_filled(card_rect, 0.0, SHOT_PLACEHOLDER);
                }
            }
            let resp = ui.allocate_rect(card_rect, Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            card_clicked = resp.clicked();
        } else {
            p.rect_filled(card_rect, 0.0, SHOT_PLACEHOLDER);
        }
        pixel::stroke_rect(
            p,
            card_rect,
            Stroke::new(1.0, Color32::from_white_alpha(89)), // 白 35%（.today .card outline）
            egui::StrokeKind::Inside,
        );
        // ── 文本行 ──
        if let Some(id) = deps.today_card {
            if let Some(&i) = deps.data.by_id.get(id) {
                let c = &deps.data.cards[i];
                let cap = format!(
                    "{}k  {}{}{}",
                    c.cost.unwrap_or(0),
                    kz_core::nation_label(c.nation),
                    kz_core::rarity_label(c.rarity),
                    type_label(&c.card_type),
                );
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    &cap,
                    0.0,
                    egui::TextFormat::simple(FontId::proportional(15.0), style::ON_INK),
                );
                job.append(
                    &c.name,
                    12.0,
                    egui::TextFormat::simple(style::medium_font(15.0), style::ON_INK),
                );
                job.wrap.max_width = (screen.width() - 32.0).max(1.0);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let text = p.layout_job(job);
                let center = Pos2::new(cx, card_rect.bottom() + TODAY_CAP_GAP + CAP_H / 2.0);
                p.galley(center - text.size() / 2.0, text, style::ON_INK);
            }
        }
        if card_clicked {
            // product-spec 9：点今日一卡 = 「查看」跳卡牌库并选中（加入卡组/送入白板随 M3/M7）。
            self.requested_card = deps.today_card.map(str::to_owned);
        }

        // ── 「送入白板」钮（T62 / 产品 9 的 M7 接入部分；「加入卡组」钮属 M3 挂账）──
        // 页底按键同款反相语言（悬停白填充自上而下 + 文字反色，M-21②）+ 1px 白 35%
        // 描边（卡底描边同色）；自绘 + 无障碍标签（坑 #36：kittest/读屏靠它）。
        if deps.today_card.is_some() {
            let label = "送入白板";
            let font = FontId::new(14.0, egui::FontFamily::Proportional);
            let gal = p.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
            let btn = Rect::from_center_size(
                Pos2::new(cx, card_rect.bottom() + button_bottom - BUTTON_H / 2.0),
                Vec2::new(gal.size().x + 28.0, BUTTON_H),
            );
            let id = ui.make_persistent_id(("home_today_send", btn.left() as i64));
            let resp = ui.allocate_rect(btn, Sense::click());
            // 条目文字是 painter 画的，不进无障碍树（坑 #36）——读屏与 kittest 都靠这个标签。
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label)
            });
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let v = invert_mask::top_fill(p, btn, id, resp.hovered());
            pixel::stroke_rect(
                p,
                btn,
                Stroke::new(1.0, Color32::from_white_alpha(89)),
                egui::StrokeKind::Inside,
            );
            invert_mask::inverted_text(
                p,
                btn.center(),
                egui::Align2::CENTER_CENTER,
                label,
                font,
                v,
            );
            if resp.clicked() {
                self.requested_card_send = true;
            }
        }

        // ── 底缘分类词（更多 / 功能 / 动态）──
        let words = ["更多", "功能", "动态"];
        let cat_cy = screen.bottom() - CAT_BOTTOM - CAT_PX_HOVER / 2.0;
        // 词宽按 24px 峰值字号量（悬停字号变化不挤压间距布局）。
        let peak_font = FontId::new(CAT_PX_HOVER, egui::FontFamily::Name(style::MEDIUM.into()));
        let mut widths = Vec::new();
        for w in words {
            widths.push(spaced_width(p, w, &peak_font, CAT_SPACING));
        }
        let total_w = widths.iter().sum::<f32>() + CAT_GAP * (words.len() - 1) as f32;
        let mut x = cx - total_w / 2.0;
        for (i, w) in words.iter().enumerate() {
            let id = ui.make_persistent_id(("home_cat", *w));
            let center = Pos2::new(x + widths[i] / 2.0, cat_cy);
            // 悬停判定用词的峰值矩形（含字距、24px 字号高）。
            let hit =
                Rect::from_center_size(center, Vec2::new(widths[i] + 8.0, CAT_PX_HOVER * 1.4));
            let resp = ui.allocate_rect(hit, Sense::click());
            let v = invert_mask::mask_progress(ctx, id, resp.hovered());
            let px = CAT_PX + (CAT_PX_HOVER - CAT_PX) * v;
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            spaced_text(
                p,
                center,
                w,
                FontId::new(px, egui::FontFamily::Name(style::MEDIUM.into())),
                CAT_SPACING,
                Color32::from_white_alpha(255),
            );
            if resp.clicked() {
                // M-20：点分类词 → 线性下滑到页底按键区（吸附点④）。
                self.start_snap(ctx, total - vh, egui::emath::easing::linear);
            }
            x += widths[i] + CAT_GAP;
        }
    }
}
