//! 回收站浮层（T50 / 产品 40·95 / #101④；T61 起白板、T81 起 DIY 卡同场）：白底
//! 面板 = 标题「回收站」+ 分组标题行（「卡组」「白板」「DIY 卡」——第一组与
//! 「全部恢复 / 全部删除」同行）+ 名称 / 删除时间 / 按钮三列对齐；每行「恢复」
//! 「彻底删除」。动作只上报（`TrashAction`），落库与二次确认（彻底删除 / 全部
//! 删除）在 app.rs（store 按 kind 分流，DIY purge 连带码派生文件）。分组按类型
//! 展开，不为单一类型写死布局。

use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};
use kz_store::TrashEntry;

use crate::style;
use crate::widgets::{modal, pixel};

const PANEL_W: f32 = 560.0;
const PAD: f32 = 20.0;
const ROW_H: f32 = 34.0;
const HEAD_H: f32 = 48.0;
const GROUP_H: f32 = 36.0;
const MAX_ROWS: f32 = 8.0;

/// 回收站动作上报（T50）：落库在 app.rs；Purge* 由 app.rs 先二次确认。
#[derive(Debug, Clone, PartialEq)]
pub enum TrashAction {
    Restore(String),
    Purge(String),
    RestoreAll,
    PurgeAll,
}

/// 回收站浮层（T50）：条目 open / reload 时由 app.rs 从 store 拉好传入。
pub struct DeckTrashPage {
    modal: crate::widgets::modal::Modal,
    entries: Vec<TrashEntry>,
}

impl Default for DeckTrashPage {
    fn default() -> Self {
        Self {
            modal: crate::widgets::modal::Modal::new(),
            entries: Vec::new(),
        }
    }
}

impl DeckTrashPage {
    /// 打开并装载条目。
    pub fn open(&mut self, now: f64, entries: Vec<TrashEntry>) {
        self.modal.open(now);
        self.entries = entries;
    }

    /// 确认动作落库后重装（条目集变化，浮层保持打开）。
    pub fn reload(&mut self, entries: Vec<TrashEntry>) {
        self.entries = entries;
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.modal.active()
    }

    /// 关闭（× / Esc / 遮罩走同一链，M-06 原路缩回）。
    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    /// show → `Some(action)` = 用户点了恢复 / 彻底删除（app.rs 落库并 reload）。
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<TrashAction> {
        let (t, done) = self.modal.progress(ui.ctx())?;
        if done {
            self.modal.finish();
            return None;
        }
        let live = self.modal.live();
        if self.modal.mask_clicked(ui, t) {
            return None;
        }
        let ppp = ui.ctx().pixels_per_point();

        // ── 分组（T61 白板 / T81 DIY）：kind = diy → DIY 卡、board → 白板、
        //    其余（deck）→ 卡组；只列非空组（卡组 → 白板 → DIY 卡在前在后固定）。──
        let decks: Vec<&TrashEntry> = self
            .entries
            .iter()
            .filter(|e| e.kind != "board" && e.kind != "diy")
            .collect();
        let boards: Vec<&TrashEntry> = self.entries.iter().filter(|e| e.kind == "board").collect();
        let diys: Vec<&TrashEntry> = self.entries.iter().filter(|e| e.kind == "diy").collect();
        let groups: Vec<(&'static str, &Vec<&TrashEntry>)> = [
            (!decks.is_empty()).then_some(("卡组", &decks)),
            (!boards.is_empty()).then_some(("白板", &boards)),
            (!diys.is_empty()).then_some(("DIY 卡", &diys)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let rows = self.entries.len() as f32;
        let visible = rows.min(MAX_ROWS);
        let group_h = if groups.is_empty() { 1 } else { groups.len() } as f32 * GROUP_H;
        let panel_h = HEAD_H + group_h + visible * ROW_H + PAD * 2.0;

        let mut action: Option<TrashAction> = None;
        let mut close = false;
        modal::panel(
            ui,
            "deck_trash_panel",
            Vec2::new(PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                // ── 头部：标题居中 + × 右上 ──
                let head_cy = panel.top() + PAD + HEAD_H * 0.5 - 6.0;
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "回收站",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x = ui.interact(
                    pixel::snap_rect(
                        Rect::from_center_size(
                            Pos2::new(panel.right() - PAD - 12.0, head_cy),
                            Vec2::splat(28.0),
                        ),
                        ppp,
                    ),
                    Id::unique("deck_trash_close"),
                    Sense::click(),
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "关闭回收站")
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

                // ── 第一组标题行（固定不滚）：组名 + 同行右「全部恢复 / 全部删除」
                //    （#101④；T50 单组形态在单组时逐像素不变）──
                let group_cy = panel.top() + PAD + HEAD_H + GROUP_H * 0.5;
                p.text(
                    Pos2::new(panel.left() + PAD, group_cy),
                    Align2::LEFT_CENTER,
                    groups.first().map_or("卡组", |(l, _)| *l),
                    FontId::proportional(13.0),
                    style::INK,
                );
                let all_btn = |ui: &mut egui::Ui, rect: Rect, _label: &str, id: &str| {
                    ui.interact(pixel::snap_rect(rect, ppp), Id::unique(id), Sense::click())
                };
                let ra = all_btn(
                    ui,
                    Rect::from_center_size(
                        Pos2::new(panel.right() - PAD - 64.0, group_cy),
                        Vec2::new(64.0, 24.0),
                    ),
                    "全部恢复",
                    "deck_trash_restore_all",
                );
                ra.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "全部恢复")
                });
                p.text(
                    ra.rect.center(),
                    Align2::CENTER_CENTER,
                    "全部恢复",
                    FontId::proportional(11.0),
                    style::INK,
                );
                if live && ra.clicked() {
                    action = Some(TrashAction::RestoreAll);
                }
                let pa = all_btn(
                    ui,
                    Rect::from_center_size(
                        Pos2::new(ra.rect.left() - 8.0 - 64.0, group_cy),
                        Vec2::new(64.0, 24.0),
                    ),
                    "全部删除",
                    "deck_trash_purge_all",
                );
                pa.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, live, "全部删除")
                });
                p.text(
                    pa.rect.center(),
                    Align2::CENTER_CENTER,
                    "全部删除",
                    FontId::proportional(11.0),
                    style::INK,
                );
                if live && pa.clicked() {
                    action = Some(TrashAction::PurgeAll);
                }
                p.line_segment(
                    [
                        Pos2::new(panel.left() + PAD, group_cy + GROUP_H * 0.5),
                        Pos2::new(panel.right() - PAD, group_cy + GROUP_H * 0.5),
                    ],
                    Stroke::new(1.0, style::HAIR),
                );

                // ── 行列表（三列：名称 / 删除时间 / 恢复·彻底删除；超 8 行滚动）。
                //    第二组起的组名行随内容滚（第一组已固定在上）──
                if self.entries.is_empty() {
                    p.text(
                        Pos2::new(panel.center().x, panel.center().y + 12.0),
                        Align2::CENTER_CENTER,
                        "回收站为空",
                        FontId::proportional(12.0),
                        style::DIM,
                    );
                    return;
                }
                let list_top = panel.top() + PAD + HEAD_H + GROUP_H;
                let scroll_h = visible * ROW_H + (groups.len() as f32 - 1.0).max(0.0) * GROUP_H;
                let mut list_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        Pos2::new(panel.left() + PAD, list_top),
                        Vec2::new(panel.width() - PAD * 2.0, scroll_h),
                    )));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(scroll_h)
                    .show(&mut list_ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 0.0);
                        for (gi, (label, entries)) in groups.iter().enumerate() {
                            if gi > 0 {
                                // 后续组的组名行 + 底线（首组已固定在浮层头部）。
                                let (head, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), GROUP_H),
                                    Sense::hover(),
                                );
                                let hcy = head.center().y;
                                ui.painter().text(
                                    Pos2::new(head.left() + 4.0, hcy),
                                    Align2::LEFT_CENTER,
                                    *label,
                                    FontId::proportional(13.0),
                                    style::INK,
                                );
                                ui.painter().line_segment(
                                    [head.left_bottom(), head.right_bottom()],
                                    Stroke::new(1.0, style::HAIR),
                                );
                            }
                            for e in entries.iter() {
                                let (row, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), ROW_H),
                                    Sense::hover(),
                                );
                                let cy = row.center().y;
                                let p = ui.painter();
                                // DIY 行（T81）名称列带码——「名称 · 码」（码 = 回收站
                                // 条目 id；缩略不进本浮层：与卡组 / 白板行同版式，
                                // 无纹理依赖）。
                                let name = if e.kind == "diy" {
                                    format!("{} · {}", e.name, e.id)
                                } else {
                                    e.name.clone()
                                };
                                p.text(
                                    Pos2::new(row.left() + 4.0, cy),
                                    Align2::LEFT_CENTER,
                                    name,
                                    FontId::proportional(12.0),
                                    style::INK,
                                );
                                // 删除时间（ISO 秒级取日期段 + 时分；显示口径同卡组卡日期）。
                                p.text(
                                    Pos2::new(row.center().x, cy),
                                    Align2::CENTER_CENTER,
                                    e.deleted_at[..16.min(e.deleted_at.len())].replace('T', " "),
                                    FontId::proportional(11.0),
                                    style::DIM,
                                );
                                // 行按钮（右缘）：恢复 / 彻底删除。
                                let btn_w = 56.0;
                                let restore = ui.interact(
                                    pixel::snap_rect(
                                        Rect::from_center_size(
                                            Pos2::new(row.right() - btn_w, cy),
                                            Vec2::new(btn_w, 24.0),
                                        ),
                                        ppp,
                                    ),
                                    Id::unique("trash_restore").with(&e.id),
                                    Sense::click(),
                                );
                                restore.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::accesskit::Role::Button,
                                        live,
                                        format!("恢复 {}", e.name),
                                    )
                                });
                                p.text(
                                    restore.rect.center(),
                                    Align2::CENTER_CENTER,
                                    "恢复",
                                    FontId::proportional(11.0),
                                    style::INK,
                                );
                                if live && restore.clicked() {
                                    action = Some(TrashAction::Restore(e.id.clone()));
                                }
                                let purge = ui.interact(
                                    pixel::snap_rect(
                                        Rect::from_center_size(
                                            Pos2::new(row.right() - btn_w - 8.0 - btn_w, cy),
                                            Vec2::new(btn_w, 24.0),
                                        ),
                                        ppp,
                                    ),
                                    Id::unique("trash_purge").with(&e.id),
                                    Sense::click(),
                                );
                                purge.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::accesskit::Role::Button,
                                        live,
                                        format!("彻底删除 {}", e.name),
                                    )
                                });
                                p.text(
                                    purge.rect.center(),
                                    Align2::CENTER_CENTER,
                                    "彻底删除",
                                    FontId::proportional(11.0),
                                    style::DANGER,
                                );
                                if live && purge.clicked() {
                                    action = Some(TrashAction::Purge(e.id.clone()));
                                }
                                // 行底线。
                                p.line_segment(
                                    [row.left_bottom(), row.right_bottom()],
                                    Stroke::new(1.0, style::HAIR),
                                );
                            }
                        }
                    });
            },
        );

        action.or_else(|| {
            if close {
                self.modal.close(ui.ctx().time());
            }
            None
        })
    }
}
