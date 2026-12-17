//! 第四屏（页底）：三列按键（更多/功能/动态）+ 数据条。
use super::*;

impl HomePage {
    /// 第四屏（黑，吸附点④）：页底三列（更多/功能/动态，行列对齐无灰字，草图红注）
    /// + 底部数据条收尾。
    pub(super) fn draw_footer(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        deps: &mut HomeDeps<'_>,
        screen: Rect,
        ctx: &Context,
    ) {
        let cx = screen.center().x;
        let width = FOOTER_COLS_W.min((screen.width() - 24.0).max(0.0));
        let gap = FOOTER_GAP.min(width / 12.0);
        let col_w = (width - gap * 2.0) / 3.0;
        let left = cx - width / 2.0;
        let head_cy = screen.top() + FOOTER_TOP + COL_HEAD_PX / 2.0;

        // ── 三列列头（「更 多」式字距 + 列宽全宽白底线，.fcol .cat）──
        let head_font = FontId::new(COL_HEAD_PX, egui::FontFamily::Name(style::MEDIUM.into()));
        for (ci, head) in ["更多", "功能", "动态"].iter().enumerate() {
            let col_left = left + (col_w + gap) * ci as f32;
            spaced_text(
                p,
                Pos2::new(
                    col_left
                        + ITEM_PAD_X
                        + spaced_width(p, head, &head_font, COL_HEAD_SPACING) / 2.0,
                    head_cy,
                ),
                head,
                head_font.clone(),
                COL_HEAD_SPACING,
                Color32::from_white_alpha(255),
            );
            pixel::line(
                p,
                [
                    Pos2::new(col_left, head_cy + COL_HEAD_PX / 2.0 + 10.0),
                    Pos2::new(col_left + col_w, head_cy + COL_HEAD_PX / 2.0 + 10.0),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(255)),
            );
        }

        // ── 更多（外链，用户点击才开）──
        for (i, (label, url)) in EXTERNAL_LINKS.iter().enumerate() {
            let item_rect = item_rect(left, head_cy, col_w, i as f32);
            self.footer_item(ui, p, ctx, item_rect, label, FooterAction::External(url));
        }
        let keys = item_rect(left, head_cy, col_w, EXTERNAL_LINKS.len() as f32);
        self.footer_item(ui, p, ctx, keys, "查看快捷键", FooterAction::Shortcuts);
        // ── 功能（6 页跳页面开头）──
        let col2 = left + col_w + gap;
        for (i, page) in Page::ALL.iter().enumerate() {
            let item_rect = item_rect(col2, head_cy, col_w, i as f32);
            self.footer_item(
                ui,
                p,
                ctx,
                item_rect,
                page.label(),
                FooterAction::Page(*page),
            );
        }
        // ── 新建卡组（#40 顶栏按钮取消后，首页功能列带新建入口；T28 三入口之三）──
        let new_rect = item_rect(col2, head_cy, col_w, Page::ALL.len() as f32);
        self.footer_item(ui, p, ctx, new_rect, "新建卡组", FooterAction::NewDeck);
        // ── 动态（各页「上一次」对象名；设置=账号设置隐藏 → 5 项）──
        let col3 = left + (col_w + gap) * 2.0;
        let max_item_w = col_w - ITEM_PAD_X * 2.0;
        for (i, (key, verb, fallback)) in RECENT_PAGES.iter().enumerate() {
            let name = deps.recents.get(*key).and_then(|e| e.object.clone());
            let page = Page::from_key(key);
            let (text, page) = match (&name, page) {
                (Some(n), Some(pg)) => {
                    // 过长 → 「继续{动词}」（按渲染宽度实测，自适应字体/列宽）。
                    let gal =
                        p.layout_no_wrap(n.clone(), FontId::proportional(ITEM_PX), style::ON_INK);
                    if gal.size().x > max_item_w {
                        (format!("继续{verb}"), Some(pg))
                    } else {
                        (n.clone(), Some(pg))
                    }
                }
                _ => ((*fallback).to_owned(), page),
            };
            let item_rect = item_rect(col3, head_cy, col_w, i as f32);
            self.footer_item(ui, p, ctx, item_rect, &text, FooterAction::PageOpt(page));
        }

        // ── 数据条 ──
        let buildable = deps.data.cards.iter().filter(|c| c.buildable()).count();
        let bar = format!(
            "官方库版本 {} · {} 卡 · {} 关系 · {} 可构筑 · {} 卡组 · {} DIY 卡牌",
            deps.official_version,
            crate::widgets::text::fmt_thousands(deps.data.cards.len()),
            crate::widgets::text::fmt_thousands(deps.data.relations.len()),
            crate::widgets::text::fmt_thousands(buildable),
            crate::widgets::text::fmt_thousands(deps.deck_count),
            crate::widgets::text::fmt_thousands(deps.diy_count),
        );
        p.text(
            Pos2::new(cx, screen.bottom() - DATABAR_BOTTOM - 7.0),
            egui::Align2::CENTER_CENTER,
            bar,
            // .databar 13px 常规字重（草图 css）。
            FontId::new(13.0, egui::FontFamily::Proportional),
            style::DIMW,
        );
    }

    /// 页底一个按键（无边框；悬停 = 白自上而下填充 + 文本反色，M-21②）。
    fn footer_item(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        ctx: &Context,
        rect: Rect,
        label: &str,
        action: FooterAction<'_>,
    ) {
        let id = ui.make_persistent_id(("home_item", rect.left() as i64, rect.top() as i64));
        let resp = ui.allocate_rect(rect, Sense::click());
        // 条目文字是 painter 画的，不进无障碍树（坑 #36）——读屏与 kittest 都靠这个标签。
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let v = invert_mask::top_fill(p, rect, id, resp.hovered());
        let text_pos = Pos2::new(rect.left() + ITEM_PAD_X, rect.center().y);
        // .fcol .item 14px（草图 css；非 style::label 12.5）。
        let font = FontId::new(ITEM_PX, egui::FontFamily::Proportional);
        invert_mask::inverted_text(p, text_pos, egui::Align2::LEFT_CENTER, label, font, v);
        if resp.clicked() {
            match action {
                FooterAction::External(url) => self.open_url = Some(url.to_owned()),
                FooterAction::Page(pg) => self.requested_page = Some(pg),
                FooterAction::PageOpt(Some(pg)) => {
                    self.requested_page = Some(pg);
                    self.requested_from_recent = true;
                }
                FooterAction::PageOpt(None) => {}
                FooterAction::NewDeck => self.requested_new_deck = true,
                FooterAction::Shortcuts => {
                    self.requested_page = Some(Page::Settings);
                    self.requested_shortcuts = true;
                }
            }
        }
    }
}

/// 页底按键动作（外链 / 跳页 / 可选跳页——动态列无数据时点击无动作）。
pub(super) enum FooterAction<'a> {
    External(&'a str),
    Page(Page),
    PageOpt(Option<Page>),
    NewDeck,
    Shortcuts,
}

/// 动态列/页底 item 矩形（列头下方第 row 个；列头白底线 pb10 + mt14 草图间距）。
pub(super) fn item_rect(col_left: f32, head_cy: f32, col_w: f32, row: f32) -> Rect {
    let head_bottom = head_cy + COL_HEAD_PX / 2.0 + 10.0;
    let top = head_bottom + 14.0 + row * (ITEM_PX + ITEM_PAD_Y * 2.0 + ITEM_GAP);
    Rect::from_min_size(
        Pos2::new(col_left, top),
        Vec2::new(col_w, ITEM_PX + ITEM_PAD_Y * 2.0),
    )
}
