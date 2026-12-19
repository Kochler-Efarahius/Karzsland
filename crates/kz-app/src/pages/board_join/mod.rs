//! 送入白板浮层（T62，产品 66；决策 #105② 沿用旧版设计——事实源 = 旧库
//! `frontend/js/pages/cards.js` openEvalDialog「送入测评白板」弹窗（cards.js 857–863）：
//! 标题行（标题 + ×）+ 说明行（已有 N 块 / 还没有，先新建一块）+ 白板单选列表
//! （标题 + N 张 + 已含标记「含 N 张所选」）+「新建白板」单选行（标题输入预填
//! 「测评白板 N」、默认选中）+ 底部 取消 / 送入。旧版为多选批量口径，本程序
//! 单卡口径适配：已含标记 =「已在这块白板里」；点「送入」后同一块板同一张卡由
//! store `board_add_card`（T61）409 拦截 → app.rs toast「已在这块白板里」。
//!
//! 结构与「加入卡组」浮层（deck_join.rs）同构：只回传目标（`SendTarget`），
//! 写库由 app.rs 执行（store 出口唯一）。新文案的字形要进字体子集
//! （`tools/data/subset_fonts.py` 按源码收集，改完重跑），否则 kittest 缺字 panic。

use egui::{Align2, FontId, Id, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Vec2};

use kz_core::{Board, OfficialData};

use crate::style;
use crate::widgets::pixel;

/// 面板宽（deck_join 同）/ 内边距 / 头部高 / 板行高 / 新建行高 / 底部钮区高。
const PANEL_W: f32 = 560.0;
const PAD: f32 = 16.0;
const HEAD_H: f32 = 96.0;
const ROW_H: f32 = 32.0;
const NEW_ROW_H: f32 = 44.0;
const FOOTER_H: f32 = 64.0;
/// 一次最多显示的板行数（更多则滚动，deck_join 同式）。
const VISIBLE_ROWS: usize = 6;

/// 送入目标（app.rs 落库）：新建白板（标题；空串回落 store 下一默认名）或已有板。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendTarget {
    New { title: String },
    Existing { board_id: String },
}

/// 送入白板浮层状态（App 持有；内存态不落盘）。
#[derive(Default)]
pub struct BoardJoinPage {
    modal: crate::widgets::modal::Modal,
    /// 要送入的卡（卡牌库当前选中卡 / 首页今日一卡的 id）。
    card_id: Option<String>,
    /// 「新建白板」行标题输入（open 时预填 store 下一默认名「测评白板 N」——旧版
    /// evalTitle 同口径）。
    title_buf: String,
    /// 目标：None = 新建白板（旧版默认选中）；Some(id) = 已有板。
    picked: Option<String>,
}

impl BoardJoinPage {
    pub fn open_with(&mut self, now: f64, card_id: &str, default_title: String) {
        self.modal.open(now);
        self.card_id = Some(card_id.to_owned());
        self.title_buf = default_title;
        self.picked = None;
    }

    /// 当前要送入的卡 id（关闭动画期间仍可读）。
    pub fn card_id(&self) -> Option<&str> {
        self.card_id.as_deref()
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.modal.active()
    }

    /// 完全打开（关闭动画中为 false）。
    pub fn is_open(&self) -> bool {
        self.modal.live()
    }

    /// 关闭（Esc / × / 遮罩 / 送入后同链）：从当前进度原路缩回（M-06）。
    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    /// show → `Some(SendTarget)` = 用户点了「送入」（app.rs 写库并已 close）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        boards: &[Board],
        data: &OfficialData,
    ) -> Option<SendTarget> {
        let (t, done) = self.modal.progress(ui.ctx())?;
        if done {
            // 关闭动画走完：复位内存态，等下次 open_with。
            self.modal.finish();
            self.card_id = None;
            return None;
        }
        // 关闭动画中照画、不收点击（deck_join 同纪律——收尾动画里再点行会搅乱 pick）。
        let live = self.modal.live();
        // 卡得在官方数据里才开得了（DIY 卡随 M9）；卡没了就直接收掉。
        let Some(card_id) = self.card_id.clone() else {
            self.modal.finish();
            return None;
        };
        let Some(card) = data.card(&card_id) else {
            self.modal.finish();
            self.card_id = None;
            return None;
        };

        // 遮罩每帧都画（含关闭动画期）；只有完全打开时认点击。
        if self.modal.mask(ui, t) && live {
            self.modal.close(ui.ctx().time());
            return None;
        }
        let rows = boards.len().clamp(1, VISIBLE_ROWS);
        let mut action: Option<SendTarget> = None;
        let mut close = false;
        // 闭包前拷出（闭包内外不能同时借 self）。
        let picked = self.picked.clone();
        let mut title_buf = self.title_buf.clone();
        let mut pick_new = false;
        let mut pick: Option<String> = None;
        crate::widgets::modal::panel(
            ui,
            "board_send_panel",
            Vec2::new(PANEL_W, HEAD_H + rows as f32 * ROW_H + NEW_ROW_H + FOOTER_H),
            t,
            |ui, panel, p| {
                // ── 头部：eyebrow / 标题 /「送入：卡名」/ 说明 / ×（deck_join 版式）──
                p.text(
                    Pos2::new(panel.left() + PAD, panel.top() + 22.0),
                    Align2::LEFT_CENTER,
                    "白板 · 送入",
                    style::label_small(),
                    style::DIM,
                );
                p.text(
                    Pos2::new(panel.left() + PAD, panel.top() + 44.0),
                    Align2::LEFT_CENTER,
                    "送入测评白板",
                    FontId::proportional(16.0),
                    style::INK,
                );
                p.text(
                    Pos2::new(panel.left() + PAD, panel.top() + 66.0),
                    Align2::LEFT_CENTER,
                    format!("送入：{}", card.name),
                    style::label(),
                    style::INK,
                );
                p.text(
                    Pos2::new(panel.right() - PAD - 28.0, panel.top() + 66.0),
                    Align2::RIGHT_CENTER,
                    "同一块板里同一张卡不重复。",
                    style::label_small(),
                    style::DIM,
                );
                let x_rect = Rect::from_center_size(
                    Pos2::new(panel.right() - PAD, panel.top() + 44.0),
                    Vec2::splat(24.0),
                );
                let x = ui.interact(x_rect, Id::unique("bs_close"), Sense::click());
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭")
                });
                close |= live && x.clicked();
                p.text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(16.0),
                    style::INK,
                );

                // ── 已有板列表（标题 + 张数；已含此卡的行右侧标「已在这块白板里」）──
                let body_w = PANEL_W - PAD * 2.0;
                let list_h = rows as f32 * ROW_H;
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                    Pos2::new(panel.left() + PAD, panel.top() + HEAD_H),
                    Vec2::new(body_w, list_h),
                )));
                if boards.is_empty() {
                    child.label(
                        egui::RichText::new("还没有测评白板，先新建一块。")
                            .font(style::label())
                            .color(style::DIM),
                    );
                } else {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(&mut child, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for board in boards {
                                let contains = board_contains_card(board, &card_id);
                                let selected = picked.as_deref() == Some(board.id.as_str());
                                if board_row(ui, board, contains, selected, body_w, live) {
                                    pick = Some(board.id.clone());
                                }
                            }
                        });
                }

                // ──「新建白板」行（旧版 eval-board-new：标题输入 + 默认选中）──
                let new_top = panel.top() + HEAD_H + list_h;
                let new_sel = picked.is_none();
                let label_w = 104.0;
                let label_rect = Rect::from_min_size(
                    Pos2::new(panel.left() + PAD, new_top),
                    Vec2::new(label_w, NEW_ROW_H),
                );
                let cy = label_rect.center().y;
                let sel = ui.interact(label_rect, Id::unique("bs_new"), Sense::click());
                sel.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::accesskit::Role::Button,
                        true,
                        new_sel,
                        "新建白板".to_owned(),
                    )
                });
                if sel.hovered() {
                    p.rect_filled(label_rect, 0.0, style::SURFACE2);
                }
                if sel.clicked() && live {
                    pick_new = true;
                }
                let sq = Rect::from_center_size(
                    Pos2::new(label_rect.left() + 12.0, cy),
                    Vec2::splat(12.0),
                );
                if new_sel {
                    p.rect_filled(sq, 0.0, style::INK);
                }
                pixel::stroke_rect(p, sq, Stroke::new(1.0, style::INK), StrokeKind::Inside);
                p.text(
                    Pos2::new(label_rect.left() + 26.0, cy),
                    Align2::LEFT_CENTER,
                    "新建白板",
                    style::label(),
                    style::INK,
                );
                // 标题输入（预填「测评白板 N」；整行右段都是它，与行点击互不抢——
                // interact 先注册、put 后放，TextEdit 命中优先）。
                let input_rect = Rect::from_min_size(
                    Pos2::new(label_rect.right() + 8.0, new_top + (NEW_ROW_H - 22.0) / 2.0),
                    Vec2::new(body_w - label_w - 8.0, 22.0),
                );
                let tr = ui.put(
                    input_rect,
                    egui::TextEdit::singleline(&mut title_buf)
                        .font(style::label())
                        .background_color(style::BG),
                );
                tr.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, "白板标题")
                });

                // ── 底部两钮（便签弹窗同版式：取消 | 送入黑底）──
                let ppp = ui.ctx().pixels_per_point();
                let bw = 108.0;
                let cancel = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(panel.center().x - bw - 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    ),
                    ppp,
                );
                let ok = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(panel.center().x + 12.0, panel.bottom() - 44.0),
                        Vec2::new(bw, 28.0),
                    ),
                    ppp,
                );
                let no = ui.interact(cancel, Id::unique("bs_cancel"), Sense::click());
                no.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消")
                });
                if no.clicked() {
                    close = true;
                }
                pixel::stroke_rect(p, cancel, Stroke::new(1.0, style::INK), StrokeKind::Inside);
                p.text(
                    cancel.center(),
                    Align2::CENTER_CENTER,
                    "取消",
                    FontId::proportional(12.0),
                    style::INK,
                );
                let yes = ui.interact(ok, Id::unique("bs_send"), Sense::click());
                yes.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "送入")
                });
                if live && yes.clicked() {
                    action = Some(match &picked {
                        Some(id) => SendTarget::Existing {
                            board_id: id.clone(),
                        },
                        None => SendTarget::New {
                            title: title_buf.trim().to_owned(),
                        },
                    });
                    close = true;
                }
                p.rect_filled(ok, 0.0, style::INK);
                p.text(
                    ok.center(),
                    Align2::CENTER_CENTER,
                    "送入",
                    FontId::proportional(12.0),
                    style::ON_INK,
                );
            },
        );
        self.title_buf = title_buf;
        if pick_new {
            self.picked = None;
        } else if pick.is_some() {
            self.picked = pick;
        }
        if close {
            self.close(ui.ctx().time());
        }
        action
    }
}

/// 板内是否已有这张卡（与 store `board_add_card` 的重复检测同一判定，标「已在这块
/// 白板里」用；真拦截仍在 store——界面标记只是提示）。
fn board_contains_card(board: &Board, card_id: &str) -> bool {
    board
        .data
        .objects
        .iter()
        .any(|o| matches!(o, kz_core::BoardObject::Card(c) if c.card_id == card_id))
}

/// 板内卡牌对象数（行右端「N 张」）。
fn card_count(board: &Board) -> usize {
    board
        .data
        .objects
        .iter()
        .filter(|o| matches!(o, kz_core::BoardObject::Card(_)))
        .count()
}

/// 一行白板：选择方块 / 标题 / 右端「N 张」或「已在这块白板里」。行常可点
/// （选中后点「送入」；对已含卡的同板送入 → store 409 → toast「已在这块白板里」
/// ——与旧版「去重跳过」语义一致，但按 T61 拍板整次不写库）。
/// 返回 true = 用户点了这一行。
fn board_row(
    ui: &mut egui::Ui,
    board: &Board,
    contains: bool,
    selected: bool,
    width: f32,
    live: bool,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let resp = ui.interact(
        rect,
        Id::unique(("send_board_row", board.id.as_str())),
        Sense::click(),
    );
    // 无障碍：整行一个名字；已含卡的把标记一并念出（kittest 同样按名字定位）。
    let label = if contains {
        format!("{}（已在这块白板里）", board.title)
    } else {
        board.title.clone()
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label.clone())
    });

    // painter_at 裁到本行（deck_join 同式：长标题不压右边标签）。
    let p = ui.painter_at(rect);
    if selected || resp.hovered() {
        p.rect_filled(rect, 0.0, style::SURFACE2);
    }
    let cy = rect.center().y;
    // 选择方块（方案 A 直角语言：选中 = ink 填充；未选 = 描边空块）。
    let sq = Rect::from_center_size(Pos2::new(rect.left() + 12.0, cy), Vec2::splat(12.0));
    if selected {
        p.rect_filled(sq, 0.0, style::INK);
    }
    pixel::stroke_rect(&p, sq, Stroke::new(1.0, style::INK), StrokeKind::Inside);
    p.text(
        Pos2::new(rect.left() + 26.0, cy),
        Align2::LEFT_CENTER,
        &board.title,
        style::label(),
        if contains { style::DIM } else { style::INK },
    );
    p.text(
        Pos2::new(rect.right() - 8.0, cy),
        Align2::RIGHT_CENTER,
        if contains {
            "已在这块白板里".to_owned()
        } else {
            format!("{} 张", card_count(board))
        },
        style::label_small(),
        style::DIM,
    );
    pixel::line(
        &p,
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    live && resp.clicked()
}
