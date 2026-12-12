//! 新建卡组浮层（T28，动效 M-06 / M-10；对照 = 样机 07 交互源 `F.deckNew` + 点击处理）。
//!
//! 交互口径按交互源 JS（2026-12-12 实读；产品文档 34「点主国无反应」与源不符，
//! 按坑 #30 以交互源为准——再点主国 = 清空两国重选，即需求方「可更换主国」路径）：
//! - 主国只能从 5 大国选；未选主国时盟国格（小国行）锁定灰淡，选定后解锁（M-10）；
//! - 未选主国点大国 = 设主国；已选主国再点主国 = 清空两国（可换主国）；点其他国 = 盟国切换；
//! - 底部默认名称 = [`kz_core::deck::next_default_name`]（现名序自动 +1，product-spec 35）、
//!   总部名 = `data.hq_defaults` 国家映射；两国齐 → 「创建并进入编辑器」可用；
//! - 「官方卡组」切换钮先在（DIY 模式 M9 启用）。
//! - 创建动作本身由 app.rs 执行（写库 + 缓存刷新 + toast）；M4 前编辑器未实装，
//!   创建后回卡组库提示（T28 任务卡口径）。

use std::collections::BTreeSet;

use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Vec2};

use kz_core::{deck::next_default_name, Nation, OfficialData};

use crate::style;
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::overlay::Overlay;

/// 主国候选（样机 MZ.MAJORS 实值序 = 卡牌库左栏第一行同源）。
pub const MAJORS: [Nation; 5] = [
    Nation::Germany,
    Nation::UnitedKingdom,
    Nation::Japan,
    Nation::SovietUnion,
    Nation::UnitedStates,
];
/// 盟国候选行（样机 MZ.MINORS = 卡牌库左栏第二行同源）。
pub const MINORS: [Nation; 5] = [
    Nation::France,
    Nation::Italy,
    Nation::Poland,
    Nation::Finland,
    Nation::Anzac,
];

/// 面板尺寸（样机 .kz-dn 观感：窄长面板；宽 560 高 420 手排不弯折）。
const PANEL_W: f32 = 560.0;
const PANEL_H: f32 = 340.0;

/// 新建卡组浮层状态（App 持有；内存态不落盘）。
#[derive(Default)]
pub struct DeckNewPage {
    pub open: bool,
    overlay: Option<Overlay>,
    pub main: Option<Nation>,
    pub ally: Option<Nation>,
    mode_official: bool,
}

impl DeckNewPage {
    /// 打开（`main/ally` = 预选——卡组库筛选态联动，需求方 2026-12-12 指令：
    /// 筛了主国默认选上可换；筛选双国时 app.rs 直建不进浮层）。
    pub fn open_with(&mut self, now: f64, main: Option<Nation>, ally: Option<Nation>) {
        self.open = true;
        self.overlay = Some(Overlay::open(None, now));
        self.main = main;
        self.ally = if main.is_some() { ally } else { None };
        self.mode_official = true;
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.overlay.is_some()
    }

    /// 关闭（Esc / × / 遮罩同链；原路缩回）。
    pub fn close(&mut self, now: f64) {
        if self.open {
            if let Some(o) = self.overlay.as_mut() {
                o.close(now, style::MOTION_MID.open_dur);
            }
        }
    }

    /// show → `Some((main, ally))` = 用户点了创建（app.rs 写库并 close）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut kz_media::CardMedia,
        icon_dir: &std::path::Path,
        existing_names: &[String],
    ) -> Option<(Nation, Nation)> {
        let ov = self.overlay.as_ref()?;
        let (t, done) = ov.progress(
            ui.ctx(),
            style::MOTION_MID.open_dur,
            style::MOTION_MID.close_dur,
        );
        if done {
            // 关闭动画走完：复位内存态，等下次 open_with。
            self.overlay = None;
            self.main = None;
            self.ally = None;
            return None;
        }
        if !self.open {
            return None; // 关闭中不接收交互
        }

        // 遮罩（点击关闭）；面板位 = 居中 − M-06 上移量。
        if Overlay::mask(ui, t) {
            self.close(ui.ctx().time());
            return None;
        }
        let avail = ui.max_rect();
        let dy = Overlay::rise_offset(t);
        let panel = Rect::from_center_size(
            Pos2::new(avail.center().x, avail.center().y + dy),
            Vec2::new(PANEL_W, PANEL_H),
        );
        let alpha = t.clamp(0.0, 1.0);

        let mut create = None;
        let mut pick: Option<Nation> = None;
        egui::Area::new(Id::unique("deck_new_panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.left_top())
            .show(ui.ctx(), |ui| {
                ui.set_max_size(panel.size());
                ui.scope(|ui| {
                    ui.set_opacity(alpha);
                    let p = ui.painter().clone(); // Painter 可克隆——后面 new_child 需 &mut ui
                    p.rect_filled(panel, 0.0, style::BG);
                    p.rect_stroke(
                        panel,
                        0.0,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );

                    // ── 头部：eyebrow / 标题 / 说明 / 「官方卡组」钮 / × ──
                    let pad = 16.0;
                    p.text(
                        Pos2::new(panel.left() + pad, panel.top() + 22.0),
                        Align2::LEFT_CENTER,
                        "卡组 · 新建",
                        FontId::proportional(11.0),
                        style::DIM,
                    );
                    p.text(
                        Pos2::new(panel.left() + pad, panel.top() + 44.0),
                        Align2::LEFT_CENTER,
                        "新建卡组 · 选择主国与盟国",
                        FontId::proportional(16.0),
                        style::INK,
                    );
                    p.text(
                        Pos2::new(panel.left() + pad, panel.top() + 66.0),
                        Align2::LEFT_CENTER,
                        "先点一个国家作主国，再点一国即作盟国。小国不能作主国。",
                        FontId::proportional(10.5),
                        style::DIM,
                    );
                    // 「官方卡组」切换钮（DIY M9 前 only 读）。
                    let mode_rect = Rect::from_min_size(
                        Pos2::new(panel.right() - pad - 84.0, panel.top() + 14.0),
                        Vec2::new(84.0, 22.0),
                    );
                    let mode = ui
                        .interact(mode_rect, Id::unique("dn_mode"), Sense::click())
                        .clone();
                    p.rect_stroke(
                        mode_rect,
                        0.0,
                        egui::Stroke::new(1.0, style::LINE),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        mode_rect.center(),
                        Align2::CENTER_CENTER,
                        if self.mode_official {
                            "官方卡组"
                        } else {
                            "DIY 卡组"
                        },
                        FontId::proportional(11.0),
                        style::INK,
                    );
                    if mode.clicked() {
                        self.mode_official = !self.mode_official; // DIY M9 前仅占位切换
                    }
                    // ×（右上角，遮罩外最后一个元素，点击关闭）。
                    let x_rect = Rect::from_center_size(
                        Pos2::new(panel.right() - pad, panel.top() + 44.0),
                        Vec2::splat(24.0),
                    );
                    if ui
                        .interact(x_rect, Id::unique("dn_close"), Sense::click())
                        .clicked()
                    {
                        self.close(ui.ctx().time());
                    }
                    p.text(
                        x_rect.center(),
                        Align2::CENTER_CENTER,
                        "×",
                        FontId::proportional(16.0),
                        style::INK,
                    );

                    // ── 5×2 国家格（第一行大国 = 主国候选；第二行小国 = 盟国候选）──
                    let grid_top = panel.top() + 84.0;
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                            Pos2::new(panel.left() + pad, grid_top),
                            Vec2::new(PANEL_W - pad * 2.0, 210.0),
                        )));
                    {
                        let selected: BTreeSet<Nation> =
                            self.main.iter().chain(self.ally.iter()).copied().collect();
                        let main = self.main;
                        let ally = self.ally;
                        let grid = NationGrid {
                            rows: vec![
                                NationRow {
                                    nations: MAJORS.to_vec(),
                                    wide: false,
                                    locked: false,
                                },
                                NationRow {
                                    nations: MINORS.to_vec(),
                                    wide: false,
                                    locked: main.is_none(), // 未选主国盟国格未解锁（M-10）
                                },
                            ],
                            selected: &selected,
                            count: &|_| 0,
                            tag: &|n: Nation| {
                                if main == Some(n) {
                                    Some("主国")
                                } else if ally == Some(n) {
                                    Some("盟国")
                                } else {
                                    None
                                }
                            },
                        };
                        grid.show(&mut child, media, icon_dir, &mut |n| pick = Some(n));
                    }

                    // ── 底部：默认名称 / HQ / 提示 + 取消 / 创建 ──
                    let foot = panel.bottom() - 62.0;
                    let (name, hq, hint) = match self.main {
                        None => ("先选主国".to_owned(), "—".to_owned(), "请选择主国"),
                        Some(m) => {
                            let name = next_default_name(existing_names, m);
                            let hq = data
                                .hq_defaults
                                .get(&m)
                                .cloned()
                                .unwrap_or_else(|| "—".to_owned());
                            let hint = if self.ally.is_none() {
                                "请选择盟国"
                            } else {
                                ""
                            };
                            (name, hq, hint)
                        }
                    };
                    p.text(
                        Pos2::new(panel.left() + pad, foot + 10.0),
                        Align2::LEFT_CENTER,
                        format!("默认名称 {name}"),
                        FontId::proportional(11.5),
                        style::INK,
                    );
                    p.text(
                        Pos2::new(panel.left() + pad + 190.0, foot + 10.0),
                        Align2::LEFT_CENTER,
                        format!("HQ {hq}"),
                        FontId::proportional(11.5),
                        style::INK,
                    );
                    if !hint.is_empty() {
                        p.text(
                            Pos2::new(panel.left() + pad + 340.0, foot + 10.0),
                            Align2::LEFT_CENTER,
                            hint,
                            FontId::proportional(11.0),
                            style::DIM,
                        );
                    }
                    // 取消（描边钮）/ 创建并进入编辑器（黑底主钮；两国齐才可用）。
                    let ready = self.main.is_some() && self.ally.is_some();
                    let cancel = Rect::from_min_size(
                        Pos2::new(panel.right() - pad - 220.0, foot + 24.0),
                        Vec2::new(100.0, 28.0),
                    );
                    let ok = Rect::from_min_size(
                        Pos2::new(panel.right() - pad - 112.0, foot + 24.0),
                        Vec2::new(112.0, 28.0),
                    );
                    if ui
                        .interact(cancel, Id::unique("dn_cancel"), Sense::click())
                        .clicked()
                    {
                        self.close(ui.ctx().time());
                    }
                    p.rect_stroke(
                        cancel,
                        0.0,
                        egui::Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        cancel.center(),
                        Align2::CENTER_CENTER,
                        "取消",
                        FontId::proportional(12.0),
                        style::INK,
                    );
                    if ready {
                        if ui
                            .interact(ok, Id::unique("dn_create"), Sense::click())
                            .clicked()
                        {
                            create = Some((self.main.unwrap(), self.ally.unwrap()));
                        }
                        p.rect_filled(ok, 0.0, style::INK);
                        p.text(
                            ok.center(),
                            Align2::CENTER_CENTER,
                            "创建并进入编辑器",
                            FontId::proportional(11.0),
                            style::ON_INK,
                        );
                    } else {
                        p.rect_stroke(
                            ok,
                            0.0,
                            egui::Stroke::new(1.0, style::LINE),
                            egui::StrokeKind::Inside,
                        );
                        p.text(
                            ok.center(),
                            Align2::CENTER_CENTER,
                            "创建并进入编辑器",
                            FontId::proportional(11.0),
                            style::DIM,
                        );
                    }
                });
            });

        // 国家格点选（交互源口径；组件回调送出，面板作用域外处理防借用叠加）。
        if let Some(n) = pick {
            if MAJORS.contains(&n) {
                match self.main {
                    None => self.main = Some(n),
                    Some(m) if m == n => {
                        // 再点主国 = 清空两国重选（交互源 JS；= 需求方「可换主国」）。
                        self.main = None;
                        self.ally = None;
                    }
                    Some(_) => {
                        // 已选主国点其他大国 = 盟国切换（样机 05 双大国产卡组口径）。
                        self.ally = if self.ally == Some(n) { None } else { Some(n) };
                    }
                }
            } else if self.main.is_some() {
                // 小国作盟国（未选主国时锁定，回调虽被锁定视觉抑制，此处再保险）。
                self.ally = if self.ally == Some(n) { None } else { Some(n) };
            }
        }
        create
    }
}
