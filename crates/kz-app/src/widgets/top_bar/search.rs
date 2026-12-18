//! 顶栏全局搜索（C4 拆分：搜索框 + 结果下拉 + 回车 / Esc 纪律）。

use super::*;
use crate::widgets::text::underline;

impl TopBar {
    /// 搜索框（T91）：框内左端黑底模式钮「卡牌 / 卡组」+ 下划线输入框 + 右端快捷键淡字；
    /// 输入 ≥1 字符出结果下拉（缩略图 + 卡名 + K 费，≤8 条）；Esc / 点框外收起。
    pub(super) fn search_shell(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        decks: &[kz_core::Deck],
        media: &mut CardMedia,
        hotkey_hint: &str,
        colors: &BarColors,
    ) -> Option<(String, String)> {
        let mut pick = None;
        ui.horizontal(|ui| {
            // 模式钮：点一下切换（X3 修订——黑底钮在框内左端；反相区白底黑字 #56②）。
            let btn = egui::Button::new(
                egui::RichText::new(self.mode.label())
                    .color(colors.chip_text)
                    .font(style::label()),
            )
            .fill(colors.chip_bg);
            if ui.add(btn).clicked() {
                self.mode = match self.mode {
                    SearchMode::Cards => SearchMode::Decks,
                    SearchMode::Decks => SearchMode::Cards,
                };
            }
            let resp = ui
                .add(
                    egui::TextEdit::singleline(&mut self.search_buf)
                        .desired_width(SEARCH_W - 56.0)
                        .id(Id::unique("topbar_search"))
                        .text_color(colors.text)
                        // 反相区输入框随顶栏底色（#56②）：默认 visuals 是白底（scheme_a），
                        // 黑屏区白底白字 = hint 与输入文字双双不可见（home_skeleton 快照实拍定位）。
                        .background_color(colors.bg),
                )
                // 无障碍名显式补上（原由 hint_text 兼职——撤 hint 后 kittest 缺名 panic 抓出）。
                .accessible_name("搜索");
            // 快捷键「聚焦搜索」（键位表 FocusSearch）：置位后本帧 request_focus 即自清。
            // 顶栏收起 / T97 隐藏搜索段时不进这里，标志留到下次展开再用（不丢）。
            if std::mem::take(&mut self.focus_search) {
                resp.request_focus();
            }
            // 框内左端淡字「搜索」：egui 0.38 的 hint_text 强制走 widget style 的
            // weak_text_color（override_text_color = INK → 黑 hint），显式色被无视
            // （builder.rs 743「users won't be able to override it」）——黑屏区不可见，
            // 改自画可控色（hint 只剩视觉语义，无行为差异）。
            if self.search_buf.is_empty() {
                ui.painter().text(
                    egui::pos2(resp.rect.left() + 8.0, resp.rect.center().y),
                    Align2::LEFT_CENTER,
                    "搜索",
                    style::label(),
                    colors.text_dim,
                );
            }
            let focused = resp.has_focus();
            // 框内右端淡字：当前搜索快捷键（跟随键位表，T92 换表自动变）。
            if self.search_buf.is_empty() {
                ui.painter().text(
                    egui::pos2(resp.rect.right() - 6.0, resp.rect.center().y),
                    Align2::RIGHT_CENTER,
                    hotkey_hint,
                    style::label(),
                    colors.text_dim,
                );
            }
            underline(ui, &resp, colors.accent);

            // 下拉可见性规则（T91 实测两轮修正）：进入 = 聚焦且非空；**失焦不关闭**——点行的
            // 那一帧 TextEdit 必然已失焦，靠焦点判定会在 Area 消失后永远收不到行点击。
            // 关闭只走三条路：Esc、点框外（搜索框 ∪ 下拉矩形之外）、清空关键词。
            // 本帧 search_open 让 main 跳过全局快捷键（焦点纪律，任务卡 T91 步骤 4）。
            let esc = ui.ctx().input(|i| i.key_pressed(Key::Escape));
            if focused && !self.search_buf.is_empty() {
                self.dropdown_visible = true;
            }
            let dd_rect = self.dropdown_rect.unwrap_or(egui::Rect::NOTHING);
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .hover_pos()
                        .is_some_and(|p| !resp.rect.contains(p) && !dd_rect.contains(p))
            });
            if focused && self.search_buf.is_empty() {
                self.dropdown_visible = false;
            }
            let mut esc_consumed = false;
            if self.dropdown_visible && (esc || clicked_outside) {
                resp.surrender_focus();
                self.dropdown_visible = false;
                // Esc 帧保持 search_open=true：同帧压住全局 Esc（详情面板不被误关），下一帧恢复。
                esc_consumed = esc;
            }
            self.search_open = self.dropdown_visible || esc_consumed;

            if self.dropdown_visible {
                // 卡组域数据 T27 接入前，卡组模式恒空态（空态分支可见）。
                let results = match self.mode {
                    SearchMode::Cards => search_hits(data, &self.search_buf, MAX_RESULTS),
                    SearchMode::Decks => kz_core::deck::deck_search_hits(decks, &self.search_buf)
                        .into_iter()
                        .take(MAX_RESULTS)
                        .collect::<Vec<_>>(),
                };
                // 回车选首条（T91 挂账闭环，M1 收口）：下拉开着且有结果时 Enter = 点第一行
                // （点选 / 回车两条路同参——任务卡 T91 步骤 3；卡组模式空态不响应）。
                // 两条路的下标域不同：卡牌 = data.cards 下标，卡组 = decks 下标——必须按模式分支。
                let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
                if enter && !results.is_empty() {
                    match self.mode {
                        SearchMode::Cards => {
                            let card = &data.cards[results[0]];
                            pick = Some((card.id.clone(), self.search_buf.clone()));
                        }
                        SearchMode::Decks => {
                            self.pending_deck = Some(decks[results[0]].id.clone());
                        }
                    }
                    resp.surrender_focus();
                    self.dropdown_visible = false;
                }
                let mode = self.mode;
                let area = egui::Area::new(Id::unique("topbar_search_dd"))
                    .fixed_pos(egui::pos2(resp.rect.left(), resp.rect.bottom() + 4.0))
                    .order(egui::Order::Foreground);
                // Area 的 response rect 是整屏——「点框外」判定必须用 Frame 实绘矩形（闭包内取回）。
                let dd_out = area.show(ui.ctx(), |ui| {
                    // egui 内部绘制的边框：宽度物理像素化（0.8pt@1.25 = 一行实，
                    // 1.25pt 摊两行各 60% = 上下边线缺失，决策 #79）。
                    let frame_out = egui::Frame::default()
                        .fill(style::BG)
                        .stroke(egui::Stroke::new(
                            pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
                            style::LINE,
                        ))
                        .show(ui, |ui| {
                            ui.set_min_width(resp.rect.width());
                            // 结果整行可点，名称和费用标签不能抢走行点击。
                            ui.style_mut().interaction.selectable_labels = false;
                            if results.is_empty() {
                                let empty = match mode {
                                    SearchMode::Cards => "没有匹配的卡牌",
                                    SearchMode::Decks => "没有匹配的卡组",
                                };
                                ui.label(
                                    egui::RichText::new(empty)
                                        .color(style::MUTED)
                                        .font(style::label()),
                                );
                                return;
                            }
                            if matches!(mode, SearchMode::Decks) {
                                // 卡组行（product-spec 98）：名称 + 国家行 + n/cap。
                                for &idx in &results {
                                    let d = &decks[idx];
                                    let row_resp = ui
                                        .allocate_ui(egui::vec2(resp.rect.width(), 32.0), |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(&d.name)
                                                        .font(style::label()),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{} · {} / {}",
                                                                kz_core::deck::nation_line(
                                                                    d.main_nation,
                                                                    d.ally_nation,
                                                                    false
                                                                ),
                                                                d.total_count(),
                                                                kz_core::deck::DECK_CAP_TOTAL
                                                            ))
                                                            .color(style::MUTED)
                                                            .font(style::label()),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    if row_resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_resp.rect,
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 12),
                                        );
                                    }
                                    if row_resp.clicked() {
                                        self.pending_deck = Some(d.id.clone());
                                        resp.surrender_focus();
                                        self.dropdown_visible = false;
                                    }
                                }
                            } else {
                                for &idx in &results {
                                    let card = &data.cards[idx];
                                    let row_resp = ui
                                        .allocate_ui(egui::vec2(resp.rect.width(), 44.0), |ui| {
                                            ui.horizontal(|ui| {
                                                let (rect, _) = ui.allocate_exact_size(
                                                    egui::vec2(31.0, 44.0),
                                                    egui::Sense::hover(),
                                                );
                                                let p = ui.painter_at(rect);
                                                p.rect_filled(rect, 0.0, style::SURFACE2);
                                                if let Some(tex) =
                                                    media.grid_texture(&card.id, &card.image_rel)
                                                {
                                                    let ts = tex.resolution_vec2();
                                                    let draw = ts * (rect.width() / ts.x);
                                                    p.image(
                                                        tex.id(),
                                                        egui::Rect::from_min_size(rect.min, draw),
                                                        egui::Rect::from_min_max(
                                                            egui::pos2(0.0, 0.0),
                                                            egui::pos2(1.0, 1.0),
                                                        ),
                                                        style::BG,
                                                    );
                                                }
                                                ui.label(
                                                    egui::RichText::new(&card.name)
                                                        .font(style::label()),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "K{}",
                                                                card.cost.unwrap_or(0)
                                                            ))
                                                            .color(style::MUTED)
                                                            .font(style::label()),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    let hover = row_resp.hovered();
                                    if hover {
                                        ui.painter().rect_filled(
                                            row_resp.rect,
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 12),
                                        );
                                    }
                                    if row_resp.clicked() {
                                        pick = Some((card.id.clone(), self.search_buf.clone()));
                                        resp.surrender_focus();
                                        self.dropdown_visible = false;
                                    }
                                }
                            }
                        });
                    frame_out.response.rect
                });
                self.dropdown_rect = Some(dd_out.inner);
            }
        });
        self.focus_search = false;
        pick
    }
}
