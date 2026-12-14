//! 设置卡组封面浮层（T48 / 样机 13 / K9）：白底面板 = 标题「设置卡组封面」+ 副标题
//! 「主国 + 盟国 · N 种卡牌 · 按费用从低到高」+ 整卡网格（费用升序去重、右上角 ×N
//! 张数、点选黑粗框）+ 底部 取消 / 确认。确认只上报 (deck_id, card_id)，落库在
//! app.rs（决策 #102：已有封面直接覆盖，不二次确认）。

use egui::{Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use kz_core::{deck::ordered_entries, nation_line, Deck, OfficialData};

use crate::style;
use crate::widgets::{modal, pixel};

/// 面板宽（样机 13 实测 ≈ 8 列整卡）。
const PANEL_W: f32 = 1000.0;
const PAD: f32 = 24.0;
/// 一格 = 整卡缩略 + 右上 ×N + 下方卡名。
const CELL_W: f32 = 104.0;
const CELL_IMG_H: f32 = 146.0;
const CELL_NAME_H: f32 = 22.0;
const CELL_H: f32 = CELL_IMG_H + CELL_NAME_H;
const GAP: f32 = 10.0;
const COLS: usize = 8;
/// 网格最多显示 3 行，超出滚动（卡组种类通常 ≤24）。
const MAX_ROWS: f32 = 3.0;
const HEAD_H: f32 = 56.0;
const SUB_H: f32 = 26.0;
const FOOT_H: f32 = 56.0;

/// 封面浮层状态（T48）：条目在 open 时快照（浮层期卡组在别处变更不感知——确认走
/// app.rs 重新取库，浮层只负责选）。
pub struct DeckCoverPage {
    modal: crate::widgets::modal::Modal,
    deck_id: String,
    /// (卡 id, 卡名, 张数)，费用升序。
    entries: Vec<(String, String, u8)>,
    main: kz_core::Nation,
    ally: kz_core::Nation,
    selected: Option<String>,
}

impl Default for DeckCoverPage {
    fn default() -> Self {
        Self {
            modal: crate::widgets::modal::Modal::new(),
            deck_id: String::new(),
            entries: Vec::new(),
            main: kz_core::Nation::SovietUnion,
            ally: kz_core::Nation::UnitedStates,
            selected: None,
        }
    }
}

impl DeckCoverPage {
    /// 打开并快照卡组条目（费用升序 = `ordered_entries` 导出规范序，去重计张数）。
    pub fn open(&mut self, now: f64, deck: &Deck, data: &OfficialData) {
        self.modal.open(now);
        self.deck_id = deck.id.clone();
        self.main = deck.main_nation;
        self.ally = deck.ally_nation;
        self.selected = deck.cover_card_id.clone();
        self.entries.clear();
        for (id, n) in ordered_entries(deck, data) {
            match self.entries.last_mut() {
                // 同卡相邻（ordered_entries 同卡聚合）→ 累加张数。
                Some(e) if e.0 == id => e.2 += n,
                _ => {
                    let name = data
                        .card(&id)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| id.clone());
                    self.entries.push((id, name, n));
                }
            }
        }
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.modal.active()
    }

    /// 关闭（确认落库 / Esc / × / 遮罩走同一链，M-06 原路缩回）。
    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    /// show → `Some((deck_id, card_id))` = 用户点了确认（app.rs 落库并 close）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        media: &mut kz_media::CardMedia,
        data: &OfficialData,
    ) -> Option<(String, String)> {
        let (t, done) = self.modal.progress(ui.ctx())?;
        if done {
            self.modal.finish();
            self.entries.clear();
            return None;
        }
        let live = self.modal.live();
        if self.modal.mask_clicked(ui, t) {
            return None;
        }
        let ppp = ui.ctx().pixels_per_point();

        let rows = self.entries.len().div_ceil(COLS).max(1) as f32;
        let grid_rows = rows.min(MAX_ROWS);
        let panel_h = HEAD_H + SUB_H + grid_rows * (CELL_H + GAP) + FOOT_H + PAD * 2.0;

        let mut close = false;
        let mut confirm: Option<String> = None;
        modal::panel(
            ui,
            "deck_cover_panel",
            Vec2::new(PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                // ── 头部：标题居中 + × 右上 ──
                let head_cy = panel.top() + PAD + HEAD_H * 0.5;
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "设置卡组封面",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x = ui.interact(
                    pixel::snap_rect(
                        Rect::from_center_size(
                            Pos2::new(panel.right() - PAD - 14.0, head_cy),
                            Vec2::splat(28.0),
                        ),
                        ppp,
                    ),
                    Id::unique("deck_cover_close"),
                    Sense::click(),
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "关闭封面浮层")
                });
                p.text(
                    x.rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::DIM,
                );
                if live && x.clicked() {
                    close = true;
                }
                // ── 副标题：「苏联 + 美国 · 18 种卡牌 · 按费用从低到高」──
                let sub_cy = panel.top() + PAD + HEAD_H + SUB_H * 0.5;
                p.text(
                    Pos2::new(panel.center().x, sub_cy),
                    Align2::CENTER_CENTER,
                    format!(
                        "{} · {} 种卡牌 · 按费用从低到高",
                        nation_line(self.main, self.ally, false),
                        self.entries.len()
                    ),
                    FontId::proportional(12.0),
                    style::DIM,
                );

                // ── 卡片网格（≤3 行，超出滚动；流式 Grid，cells 相对布局）──
                let grid_h = grid_rows * (CELL_H + GAP);
                let grid_top = panel.top() + PAD + HEAD_H + SUB_H;
                let mut pick = None;
                let mut grid_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        Pos2::new(panel.left() + PAD, grid_top),
                        Vec2::new(panel.width() - PAD * 2.0, grid_h),
                    )));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(grid_h)
                    .show(&mut grid_ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::splat(GAP);
                        egui::Grid::new("cover_grid")
                            .min_col_width(CELL_W)
                            .spacing([GAP, GAP])
                            .show(ui, |ui| {
                                // 按 COLS 分行（Grid 一次 end_row 只断一行——首版漏分行
                                // 全排成一排，2026-12-16 实机反馈）。
                                for row in self.entries.chunks(COLS) {
                                    for (id, name, n) in row {
                                        let sel = self.selected.as_deref() == Some(id.as_str());
                                        let (cell, r) = ui.allocate_exact_size(
                                            Vec2::new(CELL_W, CELL_H),
                                            Sense::click(),
                                        );
                                        r.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::accesskit::Role::Button,
                                                live,
                                                format!("设为封面 {name}"),
                                            )
                                        });
                                        if live && r.clicked() {
                                            pick = Some(id.clone());
                                        }
                                        let p = ui.painter();
                                        // 封面缩略走 grid_texture 多卡池（与卡组卡封面/卡牌库
                                        // 网格同机制）——full_texture 是单槽逐出（T21 放大浮层
                                        // 专用），网格里逐张调用互相逐出 = 恒灰底（2026-12-16
                                        // 实机反馈「全部无卡图」根因）。
                                        let img = Rect::from_min_size(
                                            cell.left_top(),
                                            Vec2::new(CELL_W, CELL_IMG_H),
                                        );
                                        match media.grid_texture(id, image_rel_of(data, id)) {
                                            Some(tex) => {
                                                p.image(
                                                    tex.id(),
                                                    img,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            }
                                            None => {
                                                p.rect_filled(img, 0.0, style::SURFACE2);
                                            }
                                        }
                                        // 选中 = 黑粗框（样机 13）。
                                        if sel {
                                            pixel::stroke_rect(
                                                p,
                                                cell,
                                                Stroke::new(2.0, style::INK),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                        // 右上角 ×N 白底黑字（样机 13 同位）。
                                        let badge = Rect::from_min_size(
                                            img.right_top() - Vec2::new(30.0, 0.0),
                                            Vec2::new(30.0, 20.0),
                                        );
                                        p.rect_filled(
                                            badge,
                                            0.0,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                                        );
                                        p.text(
                                            badge.center(),
                                            Align2::CENTER_CENTER,
                                            format!("×{n}"),
                                            FontId::proportional(11.0),
                                            style::INK,
                                        );
                                        // 卡名（卡图下方，居中省略）。
                                        p.text(
                                            Pos2::new(
                                                cell.center().x,
                                                cell.top() + CELL_IMG_H + CELL_NAME_H * 0.5,
                                            ),
                                            Align2::CENTER_CENTER,
                                            truncate_name(name),
                                            FontId::proportional(11.0),
                                            style::INK,
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                // ── 底部：取消 / 确认（右下，样机 13）──
                let foot_cy = panel.bottom() - PAD - FOOT_H * 0.5;
                let btn_w = 88.0;
                let btn_h = 30.0;
                let ok_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - PAD - btn_w * 0.5, foot_cy),
                        Vec2::new(btn_w, btn_h),
                    ),
                    ppp,
                );
                let cancel_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(ok_rect.left() - GAP - btn_w * 0.5, foot_cy),
                        Vec2::new(btn_w, btn_h),
                    ),
                    ppp,
                );
                let cancel = ui.put(
                    cancel_rect,
                    egui::Button::new(
                        egui::RichText::new("取消")
                            .font(FontId::proportional(12.0))
                            .color(style::INK),
                    )
                    .fill(style::BG)
                    .stroke(Stroke::new(1.0, style::HAIR))
                    .corner_radius(0.0),
                );
                if live && cancel.clicked() {
                    close = true;
                }
                let can_confirm = self.selected.is_some();
                let ok = ui.put(
                    ok_rect,
                    egui::Button::new(
                        egui::RichText::new("确认")
                            .font(FontId::proportional(12.0))
                            .color(if can_confirm {
                                style::ON_INK
                            } else {
                                style::MUTED2
                            }),
                    )
                    .fill(if can_confirm {
                        style::INK
                    } else {
                        style::SURFACE2
                    })
                    .corner_radius(0.0),
                );
                if live && can_confirm && ok.clicked() {
                    confirm = self.selected.clone();
                }
            },
        );

        if let Some(card_id) = confirm {
            return Some((std::mem::take(&mut self.deck_id), card_id));
        }
        if close {
            self.modal.close(ui.ctx().time());
        }
        None
    }
}

/// 卡名截断（16 字符上限，超出加省略号——样机 13 单行）。
fn truncate_name(name: &str) -> String {
    const MAX: usize = 16;
    if name.chars().count() <= MAX {
        return name.to_owned();
    }
    let mut s: String = name.chars().take(MAX).collect();
    s.push('…');
    s
}

/// 卡图相对路径（浮层整卡纹理键；未知 id 回空 → 灰底）。
fn image_rel_of<'a>(data: &'a OfficialData, id: &str) -> &'a str {
    data.card(id).map(|c| c.image_rel.as_str()).unwrap_or("")
}
