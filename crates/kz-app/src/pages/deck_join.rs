//! 加入卡组浮层（T31，动效 M-06；复用 overlay.rs 遮罩 + 中央面板）。
//!
//! 样机没画这张浮层（任务卡无对照行），按方案 A 实物（黑白灰 · 全直角）手排：
//! - 头部：eyebrow / 标题 /「加入：卡名」/ 说明 / ×；
//! - 列出**全部**卡组：名称、主国 + 盟国、n / 40；
//! - 这张卡加不进去的卡组置灰、不可点，悬停显示 kz-core `can_add` 给的原因；
//! - 点一套可加入的 → 只回传卡组 id，写库由 app.rs 执行（`Store::deck_add_card`——
//!   置灰与落库是同一个判定出口）。
//!
//! 新文案的字形要进字体子集（`脚本_scripts/subset-fonts.py`），否则 kittest 缺字 panic。

use crate::widgets::pixel;
use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::deck::{can_add, nation_line, DECK_CAP_TOTAL};
use kz_core::{Card, Deck, OfficialData};

use crate::style;
use crate::widgets::overlay::Overlay;

/// 面板宽（同新建卡组浮层）/ 内边距 / 头部高 / 行高 / 一次最多显示的行数（更多则滚动）。
const PANEL_W: f32 = 560.0;
const PAD: f32 = 16.0;
const HEAD_H: f32 = 96.0;
const ROW_H: f32 = 32.0;
const VISIBLE_ROWS: usize = 8;
/// 名称列宽（其右是「主国 + 盟国」，再右是贴右缘的 n / 40）。
const NAME_W: f32 = 216.0;

/// 加入卡组浮层状态（App 持有；内存态不落盘）。
#[derive(Default)]
pub struct DeckJoinPage {
    pub open: bool,
    overlay: Option<Overlay>,
    /// 要加入的卡（卡牌库当前选中卡的 id）。
    card_id: Option<String>,
}

impl DeckJoinPage {
    pub fn open_with(&mut self, now: f64, card_id: &str) {
        self.open = true;
        self.overlay = Some(Overlay::open(None, now));
        self.card_id = Some(card_id.to_owned());
    }

    /// 当前要加入的卡 id（关闭动画期间仍可读）。
    pub fn card_id(&self) -> Option<&str> {
        self.card_id.as_deref()
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.overlay.is_some()
    }

    /// 关闭（Esc / × / 遮罩 / 选定后同链）：从当前进度原路缩回（M-06）。
    pub fn close(&mut self, now: f64) {
        if self.open {
            if let Some(o) = self.overlay.as_mut() {
                o.begin_close(now, style::MOTION_MID.open_dur, style::MOTION_MID.close_dur);
            }
            self.open = false;
        }
    }

    /// show → `Some(deck_id)` = 用户点了某套可加入的卡组（app.rs 写库并 close）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
    ) -> Option<String> {
        let ov = self.overlay.as_ref()?;
        let (t, done) = ov.progress(
            ui.ctx(),
            style::MOTION_MID.open_dur,
            style::MOTION_MID.close_dur,
        );
        if done {
            // 关闭动画走完：复位内存态，等下次 open_with。
            self.overlay = None;
            self.card_id = None;
            return None;
        }
        // 关闭动画中照画、不收点击（加入后的收尾动画里再点行 = 重复加）。
        let live = self.open;
        // 卡得在官方数据里才开得了（DIY 卡的规则判定随 M9）；卡没了就直接收掉。
        let Some(card) = self.card_id.as_deref().and_then(|id| data.card(id)) else {
            self.overlay = None;
            self.card_id = None;
            self.open = false;
            return None;
        };

        if Overlay::mask(ui, t) && live {
            self.close(ui.ctx().time());
            return None;
        }
        let avail = ui.max_rect();
        let rows = decks.len().clamp(1, VISIBLE_ROWS);
        // P1-4：panel 先对齐物理像素再画（deck_new 范式）——填充与描边同网格，
        // 避免 1.25 缩放下填充贴边相对描边差 ≤0.4 逻辑 px。
        let panel = pixel::snap_rect(
            Rect::from_center_size(
                Pos2::new(avail.center().x, avail.center().y + Overlay::rise_offset(t)),
                Vec2::new(PANEL_W, HEAD_H + rows as f32 * ROW_H + PAD),
            ),
            ui.ctx().pixels_per_point(),
        );
        let alpha = t.clamp(0.0, 1.0);

        let mut pick: Option<String> = None;
        let mut close = false;
        egui::Area::new(Id::unique("deck_join_panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.left_top())
            .show(ui.ctx(), |ui| {
                ui.set_max_size(panel.size());
                ui.scope(|ui| {
                    ui.set_opacity(alpha);
                    let p = ui.painter().clone(); // Painter 可克隆——后面 new_child 需 &mut ui
                    p.rect_filled(panel, 0.0, style::BG);
                    pixel::stroke_rect(
                        &p,
                        panel,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );

                    // ── 头部：eyebrow / 标题 /「加入：卡名」/ 说明 / × ──
                    p.text(
                        Pos2::new(panel.left() + PAD, panel.top() + 22.0),
                        Align2::LEFT_CENTER,
                        "卡组 · 加入",
                        style::label_small(),
                        style::DIM,
                    );
                    p.text(
                        Pos2::new(panel.left() + PAD, panel.top() + 44.0),
                        Align2::LEFT_CENTER,
                        "加入卡组",
                        FontId::proportional(16.0),
                        style::INK,
                    );
                    p.text(
                        Pos2::new(panel.left() + PAD, panel.top() + 66.0),
                        Align2::LEFT_CENTER,
                        format!("加入：{}", card.name),
                        style::label(),
                        style::INK,
                    );
                    p.text(
                        Pos2::new(panel.right() - PAD - 28.0, panel.top() + 66.0),
                        Align2::RIGHT_CENTER,
                        "加不进去的卡组已置灰，悬停看原因。",
                        style::label_small(),
                        style::DIM,
                    );
                    let x_rect = Rect::from_center_size(
                        Pos2::new(panel.right() - PAD, panel.top() + 44.0),
                        Vec2::splat(24.0),
                    );
                    let x = ui.interact(x_rect, Id::unique("dj_close"), Sense::click());
                    x.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭")
                    });
                    close = live && x.clicked();
                    p.text(
                        x_rect.center(),
                        Align2::CENTER_CENTER,
                        "×",
                        FontId::proportional(16.0),
                        style::INK,
                    );

                    // ── 卡组列表（没有卡组 = 一行说明）──
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                            Pos2::new(panel.left() + PAD, panel.top() + HEAD_H),
                            Vec2::new(PANEL_W - PAD * 2.0, rows as f32 * ROW_H),
                        )));
                    if decks.is_empty() {
                        child.label(
                            egui::RichText::new("还没有卡组，先去卡组库新建。")
                                .font(style::label())
                                .color(style::DIM),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(&mut child, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for deck in decks {
                                    if row(ui, card, deck, data, PANEL_W - PAD * 2.0) && live {
                                        pick = Some(deck.id.clone());
                                    }
                                }
                            });
                    }
                });
            });
        if close {
            self.close(ui.ctx().time());
        }
        pick
    }
}

/// 一行卡组：名称 / 主国 + 盟国 / n / 40。加不进 = 置灰、不可点，悬停出原因。
/// 返回 true = 用户点了这一行（只对加得进的卡组发生）。
fn row(ui: &mut egui::Ui, card: &Card, deck: &Deck, data: &OfficialData, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let reason = can_add(card, deck, data, deck.card_count(&card.id)).err();
    let disabled = reason.is_some();
    let resp = ui.interact(
        rect,
        Id::unique(("join_row", deck.id.as_str())),
        if disabled {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    // 无障碍：整行一个名字；加不进的把原因一并念出（kittest 同样按名字定位）。
    let label = match &reason {
        Some(why) => format!("{}（不可加入：{why}）", deck.name),
        None => deck.name.clone(),
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, !disabled, label.clone())
    });

    // painter_at 裁到本行：卡组名再长也不压到右边的国家列。
    let p = ui.painter_at(rect);
    if !disabled && resp.hovered() {
        p.rect_filled(rect, 0.0, style::SURFACE2); // 悬停灰底（卡牌库关联卡行同款）
    }
    let (main_c, sub_c) = if disabled {
        (style::DIM, style::MUTED)
    } else {
        (style::INK, style::DIM)
    };
    let cy = rect.center().y;
    // 提示框的锚 = 卡组名这一格（名称列）。
    let name_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 8.0 + NAME_W * 0.5, cy),
        Vec2::new(NAME_W, 20.0),
    );
    p.text(
        Pos2::new(rect.left() + 8.0, cy),
        Align2::LEFT_CENTER,
        &deck.name,
        style::label(),
        main_c,
    );
    p.text(
        Pos2::new(rect.left() + NAME_W, cy),
        Align2::LEFT_CENTER,
        nation_line(deck.main_nation, deck.ally_nation, false),
        style::label_small(),
        sub_c,
    );
    p.text(
        Pos2::new(rect.right() - 8.0, cy),
        Align2::RIGHT_CENTER,
        format!("{} / {}", deck.total_count(), DECK_CAP_TOTAL),
        style::label(),
        sub_c,
    );
    pixel::line(
        &p,
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    match reason {
        Some(why) => {
            // 提示框和卡组名同一行：锚在名称右侧、垂直居中。默认是贴在指针下方，
            // 会盖到下一行，看着像「下一行加不进」（需求方 2026-12-13）。
            let mut tip = egui::Tooltip::for_enabled(&resp);
            tip.popup = tip
                .popup
                .anchor(egui::PopupAnchor::ParentRect(name_rect))
                .align(egui::RectAlign::RIGHT)
                .gap(8.0);
            tip.show(|ui| {
                ui.label(why);
            });
            false
        }
        None => resp.clicked(),
    }
}
