//! 新建卡组浮层（T28，动效 M-06 / M-10；对照 = 样机 07 交互源 `F.deckNew` + 点击处理）。
//!
//! 版式 = 需求方 2026-12-13 返工（原「卡组 · 新建 / 标题 / 说明灰字 / 默认名称 / HQ」全去掉）：
//! - 头部一行：左 =「官方卡组 / DIY 卡组」切换钮，中 =「新建卡组」，右 = 红色 ×（同一高度）；
//! - 5×2 国家格：每格 = 卡牌比例（`cards::IMG_RATIO`，需求方 2026-12-13「采用卡牌的高度」），
//!   面板高随格高推；图标等比放大、国名下方不出数量（组件 `show_count` 参数）；
//! - 底部一行：左 =「选择主国 / 选择盟国」提示，右 =「取消」+「创建并进入编辑器」；
//! - 两国选齐后创建键自上而下填成黑底白字（首页页底按键同款动效，微档）。
//!
//! 交互口径按交互源 JS（2026-12-12 实读；产品文档 34「点主国无反应」与源不符，
//! 按坑 #30 以交互源为准——再点主国 = 清空两国重选，即需求方「可更换主国」路径）：
//! - 主国只能从 5 大国选；未选主国时盟国格（小国行）锁定灰淡，选定后解锁（M-10）；
//! - 未选主国点大国 = 设主国；已选主国再点主国 = 清空两国（可换主国）；点其他国 = 盟国切换；
//! - 「官方卡组」切换钮先在（DIY 模式 M9 启用）。
//! - 创建动作本身由 app.rs 执行（写库 + 缓存刷新 + toast）；M4 前编辑器未实装，
//!   创建后回卡组库提示（T28 任务卡口径）。
//! - 所有描边矩形先对齐物理像素（widgets/pixel.rs：1.25 缩放下上下边不再发虚）。

use std::collections::BTreeSet;

use egui::{pos2, vec2, Align2, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::Nation;

use crate::style;
use crate::widgets::nation_grid::{cell_width, NationGrid, NationRow};
use crate::widgets::{invert_mask, pixel};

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

/// 面板宽 / 内边距（需求方 2026-12-13「面板比较小，等比例放大」：宽 560 → 700）。
const PANEL_W: f32 = 700.0;
const PAD: f32 = 20.0;
/// 头部一行的中线（距面板顶）/ 切换钮宽 / 各键高度。
const HEAD_CY: f32 = 36.0;
const MODE_W: f32 = 108.0;
const BTN_H: f32 = 40.0;
/// 国家格起始（距面板顶）/ 国家格到底部按键的留白。
const GRID_TOP: f32 = 68.0;
const GRID_FOOT_GAP: f32 = 16.0;
/// 底部两个键的宽。
const CANCEL_W: f32 = 104.0;
const CREATE_W: f32 = 200.0;
/// 国家格列数（大国行 / 小国行同）。
const GRID_COLS: usize = 5;
/// 国家格宽 = 面板内容宽 ÷ 列数；格高按卡牌比例（需求方 2026-12-13：采用卡牌的高度）。
const GRID_W: f32 = PANEL_W - PAD * 2.0;
const CELL_W: f32 = cell_width(GRID_W, GRID_COLS);
const CELL_H: f32 = CELL_W * crate::widgets::card_tile::IMG_RATIO;
/// 面板高 = 头部 + 两行国家格（行间 6 = 组件内 add_space 2 + item_spacing 4）+ 留白 + 底部键。
const PANEL_H: f32 = GRID_TOP + CELL_H * 2.0 + 6.0 + GRID_FOOT_GAP + BTN_H + PAD;
/// DIY 上限行高（旧库 `[data-dn-caps]`：主国/盟国两数字输入，仅 DIY 模式出现）。
const CAPS_ROW_H: f32 = 44.0;
/// 上限输入框尺寸（A.css `.kz-field input` 28px 高同源；宽装三位数字）。
const CAPS_INPUT_W: f32 = 52.0;
const CAPS_INPUT_H: f32 = 28.0;

/// 新建卡组浮层状态（App 持有；内存态不落盘）。
pub struct DeckNewPage {
    modal: crate::widgets::modal::Modal,
    pub main: Option<Nation>,
    pub ally: Option<Nation>,
    mode_official: bool,
    /// DIY 上限（T82b：打开 / 切模式时回显设置默认值，可临时改，仅本次新建生效——
    /// 旧库 live.js setCaps + `[data-dn-caps]` 同款；随后随卡组存档）。
    cap_main: u8,
    cap_ally: u8,
    /// 回显基准 = 打开时的设置值（切模式重灌用）。
    cap_main_default: u8,
    cap_ally_default: u8,
}

impl Default for DeckNewPage {
    fn default() -> Self {
        Self {
            modal: crate::widgets::modal::Modal::default(),
            main: None,
            ally: None,
            mode_official: true,
            cap_main: 28,
            cap_ally: 12,
            cap_main_default: 28,
            cap_ally_default: 12,
        }
    }
}

impl DeckNewPage {
    /// 打开（`main/ally` = 预选——卡组库筛选态联动，需求方 2026-12-12 指令：
    /// 筛了主国默认选上可换；筛选双国时 app.rs 直建不进浮层）。
    /// `caps_default` = 设置里的 DIY 上限默认值（主国 / 盟国；T82b 回显源）。
    pub fn open_with(
        &mut self,
        now: f64,
        main: Option<Nation>,
        ally: Option<Nation>,
        caps_default: (u8, u8),
    ) {
        self.modal.open(now);
        self.main = main;
        self.ally = if main.is_some() { ally } else { None };
        self.mode_official = true;
        self.cap_main_default = caps_default.0;
        self.cap_ally_default = caps_default.1;
        self.cap_main = caps_default.0;
        self.cap_ally = caps_default.1;
    }

    /// 浮层可见（含关闭动画中）——app.rs 据此决定是否绘制。
    pub fn active(&self) -> bool {
        self.modal.active()
    }

    /// 完全打开（关闭动画中为 false）：点创建后到这里已是 false，用来防「同一动作点两次」。
    pub fn is_open(&self) -> bool {
        self.modal.live()
    }

    /// 关闭（Esc / × / 遮罩 / 取消 / 创建同链）：从当前进度原路缩回（M-06），并立即
    /// 停收点击——关闭动画那 0.18s 里再点「创建」会建出第二套同名卡组。
    pub fn close(&mut self, now: f64) {
        self.modal.close(now);
    }

    /// show → `Some((main, ally, mode, 主国上限, 盟国上限))` = 用户点了创建（app.rs 写库并
    /// close；上限仅 DIY 模式有效，随卡组存档——T82b）。`mode` = 头部切换钮的当前选择
    /// （`MODE_OFFICIAL` / `MODE_DIY`）——浮层只负责选，落库与模式语义在 app/kz-core。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        media: &mut kz_media::CardMedia,
        icon_dir: &std::path::Path,
    ) -> Option<(Nation, Nation, &'static str, u8, u8)> {
        let (t, done) = self.modal.progress(ui.ctx())?;
        if done {
            // 关闭动画走完：复位内存态，等下次 open_with。
            self.modal.finish();
            self.main = None;
            self.ally = None;
            return None;
        }
        // 关闭动画中照画、不收点击（点创建后的 0.18s 里再点会建出第二套同名卡组）。
        let live = self.modal.live();

        // 遮罩（点击关闭）；面板位 = 居中 − M-06 上移量，四边对齐物理像素。
        if self.modal.mask_clicked(ui, t) {
            return None;
        }
        let ppp = ui.ctx().pixels_per_point();

        let mut create = false;
        let mut close = false;
        let mut pick: Option<Nation> = None;
        // DIY 模式加一行上限输入（旧库 [data-dn-caps] 同位），面板随之增高。
        let panel_h = if self.mode_official {
            PANEL_H
        } else {
            PANEL_H + CAPS_ROW_H
        };
        crate::widgets::modal::panel(
            ui,
            "deck_new_panel",
            Vec2::new(PANEL_W, panel_h),
            t,
            |ui, panel, p| {
                // ── 头部：切换钮 / 标题 / ×，同一条中线 ──
                let head_cy = panel.top() + HEAD_CY;
                let mode_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.left() + PAD + MODE_W * 0.5, head_cy),
                        Vec2::new(MODE_W, BTN_H),
                    ),
                    ppp,
                );
                if live
                    && outline_button(
                        ui,
                        mode_rect,
                        Id::unique("dn_mode"),
                        if self.mode_official {
                            "官方卡组"
                        } else {
                            "DIY 卡组"
                        },
                    )
                {
                    self.mode_official = !self.mode_official; // 建出的卡组模式随之切换（见 mode()）
                                                              // 切模式重灌设置默认值（旧库 live.js:683 [data-dn-mode] 点击同口径）。
                    self.cap_main = self.cap_main_default;
                    self.cap_ally = self.cap_ally_default;
                }
                p.text(
                    Pos2::new(panel.center().x, head_cy),
                    Align2::CENTER_CENTER,
                    "新建卡组",
                    style::overlay_title_font(),
                    style::INK,
                );
                let x_rect = pixel::snap_rect(
                    Rect::from_center_size(
                        Pos2::new(panel.right() - PAD - BTN_H * 0.5, head_cy),
                        Vec2::splat(BTN_H),
                    ),
                    ppp,
                );
                let x = ui.interact(x_rect, Id::unique("dn_close"), Sense::click());
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "关闭")
                });
                close = live && x.clicked();
                p.text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(22.0),
                    style::DANGER,
                );

                // ── 5×2 国家格（第一行大国 = 主国候选；第二行小国 = 盟国候选）──
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                    Pos2::new(panel.left() + PAD, panel.top() + GRID_TOP),
                    Vec2::new(PANEL_W - PAD * 2.0, CELL_H * 2.0 + 8.0),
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
                        cell_h: CELL_H,
                        show_count: false,
                    };
                    grid.show(&mut child, media, icon_dir, &mut |n| pick = Some(n));
                }

                // ── DIY 上限行（旧库 [data-dn-caps]：主国/盟国两数字输入，0..=40 夹取）──
                if !self.mode_official {
                    let band_cy = panel.top() + GRID_TOP + CELL_H * 2.0 + 6.0 + CAPS_ROW_H * 0.5;
                    let mut x = panel.left() + PAD;
                    x = caps_field(
                        ui,
                        x,
                        band_cy,
                        Id::unique("dn_cap_main"),
                        "主国上限",
                        &mut self.cap_main,
                    ) + 28.0;
                    caps_field(
                        ui,
                        x,
                        band_cy,
                        Id::unique("dn_cap_ally"),
                        "盟国上限",
                        &mut self.cap_ally,
                    );
                }

                // ── 底部一行：提示（左）/ 取消 / 创建（右）──
                let foot_cy = panel.bottom() - PAD - BTN_H * 0.5;
                let ready = self.main.is_some() && self.ally.is_some();
                let hint = match self.main {
                    None => "选择主国",
                    Some(_) if self.ally.is_none() => "选择盟国",
                    Some(_) => "",
                };
                p.text(
                    Pos2::new(panel.left() + PAD, foot_cy),
                    Align2::LEFT_CENTER,
                    hint,
                    style::label(),
                    style::DIM,
                );
                let create_rect = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(panel.right() - PAD - CREATE_W, foot_cy - BTN_H * 0.5),
                        Vec2::new(CREATE_W, BTN_H),
                    ),
                    ppp,
                );
                let cancel_rect = pixel::snap_rect(
                    Rect::from_min_size(
                        Pos2::new(create_rect.left() - 12.0 - CANCEL_W, create_rect.top()),
                        Vec2::new(CANCEL_W, BTN_H),
                    ),
                    ppp,
                );
                if live && outline_button(ui, cancel_rect, Id::unique("dn_cancel"), "取消") {
                    close = true;
                }
                create = live && create_button(ui, create_rect, ready);
            },
        );

        if !live {
            return None;
        }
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
        if close {
            self.close(ui.ctx().time());
        }
        if create {
            self.main
                .zip(self.ally)
                .map(|(main, ally)| (main, ally, self.mode(), self.cap_main, self.cap_ally))
        } else {
            None
        }
    }

    /// 头部切换钮对应的卡组模式（唯一判定点：按钮文案与返回值同源，不会各说各话）。
    fn mode(&self) -> &'static str {
        if self.mode_official {
            kz_core::MODE_OFFICIAL
        } else {
            kz_core::MODE_DIY
        }
    }
}

/// DIY 上限数字输入（settings 页 num_row 同款缓冲口径：焦点内保留键入文本，焦点外
/// 回显当前值；解析失败保持旧值；0..=40 夹取——旧库 input min=0 max=40）。返回输入框右缘 x。
fn caps_field(ui: &mut egui::Ui, x: f32, cy: f32, id: Id, label: &str, value: &mut u8) -> f32 {
    let font = style::label();
    ui.painter().text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        label,
        font.clone(),
        style::INK,
    );
    let label_w = crate::widgets::text::text_w(ui, label, &font);
    let inp = pixel::snap_rect(
        Rect::from_min_size(
            pos2(x + label_w + 8.0, cy - CAPS_INPUT_H * 0.5),
            Vec2::new(CAPS_INPUT_W, CAPS_INPUT_H),
        ),
        ui.ctx().pixels_per_point(),
    );
    let mut buf = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.to_string());
    let edit = egui::TextEdit::singleline(&mut buf)
        .id(id)
        .desired_width(CAPS_INPUT_W)
        .min_size(Vec2::new(CAPS_INPUT_W, CAPS_INPUT_H))
        .font(font.clone())
        .frame(egui::Frame::NONE);
    let out = ui.put(inp, edit);
    out.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::TextInput,
            true,
            format!("数值 {label} 输入"),
        )
    });
    if out.changed() {
        if let Some(v) = buf
            .trim()
            .parse::<u64>()
            .ok()
            .map(|v| v.clamp(0, 40) as u8)
            .filter(|v| *v != *value)
        {
            *value = v;
        }
    }
    let keep = if out.has_focus() {
        buf
    } else {
        value.to_string()
    };
    ui.data_mut(|d| d.insert_temp(id, keep));
    // 下划线（1px ink，pixel:: 入口半像素口径——坑 #47）。
    pixel::line(
        ui.painter(),
        [
            pos2(inp.left(), inp.bottom()),
            pos2(inp.right(), inp.bottom()),
        ],
        Stroke::new(1.0, style::INK),
    );
    inp.right()
}

/// 描边键（切换 / 取消共用）：1px ink 框 + 黑字，悬停淡灰底；返回是否点击。
fn outline_button(ui: &mut egui::Ui, rect: Rect, id: Id, label: &str) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::SURFACE2);
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        style::INK,
    );
    resp.clicked()
}

/// 创建键：两国齐 = 黑底白字自上而下填满（首页页底按键同款动效，微档），可点；
/// 没齐 = 淡框灰字，不可点。返回是否点击。
fn create_button(ui: &mut egui::Ui, rect: Rect, ready: bool) -> bool {
    let resp = ui.interact(rect, Id::unique("dn_create"), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ready, "创建并进入编辑器")
    });
    let v = invert_mask::mask_progress(ui.ctx(), Id::unique("dn_create_fill"), ready);
    let fill = Rect::from_min_size(rect.left_top(), vec2(rect.width(), rect.height() * v));
    let label = "创建并进入编辑器";
    let font = style::label();
    let p = ui.painter();
    // 没填到的下半截：淡框灰字。
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::LINE),
        egui::StrokeKind::Inside,
    );
    p.with_clip_rect(Rect::from_min_max(
        pos2(rect.left(), fill.bottom()),
        rect.right_bottom(),
    ))
    .text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font.clone(),
        style::DIM,
    );
    // 填到的上半截：黑底白字。
    if v > 0.0 {
        p.rect_filled(fill, 0.0, style::INK);
        p.with_clip_rect(fill).text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            style::ON_INK,
        );
    }
    ready && resp.clicked()
}
