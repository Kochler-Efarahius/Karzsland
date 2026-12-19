//! 卡组库页（T27）：页头（标题 / 提示 / N·N 套）+ 卡组卡网格（**决策 #69 布局终稿**，
//! 需求方五轮示意图迭代拍板 2026-12-12）：
//! - 网格 = **10 列贴合留白禁止线**：卡宽 = (全宽 − 9·GAP) / 12，左右各留 1 列卡宽空白；
//! - 行数 = **4 行完整 + 第五行露 20%**（卡牌库 PEEK 同款滚动暗示）；间隙 8px（卡牌库同款）；
//! - 整卡比例 = 卡牌 416:585（黑条叠加在卡内底部，不额外占高）；
//! - 「新建卡组」虚线卡恒**第一行第一列**（修订 K4，顶栏按钮取消后即新建主入口 #40），
//!   四边虚线统一深灰；「上次编辑 / 继续编辑」虚线卡恒**第一行第二列**（#84/#87）；
//! - 高亮态 = 黑条变金色 + ★ 黑色加大；彩蛋（kz-core [`kz_core::deck::is_soviet_flag_egg`]）
//!   = 信息条整条苏联国旗（红底金锤镰★图案，无任何文字）。
//!
//! 对照 = 样机 05 交互源 `F.deckCards`（kz-dcard：封面 + 黑条 = 名称 / 国家行 / n·cap·日期 /
//! 星标位）；国家行默认双名「苏联 + 美国」——只显盟国是筛选主国后的条件态（#41 条件化拍板，
//! 接线在 T49 筛选面板，[kz-core nation_line]）。悬停 / 选中按 M-04（描边透明度过渡，
//! 不位移不缩放）。
//!
//! 纹理加载 = cards.rs 同款机制：未就绪画灰底占位，靠自然重绘捡回（kz-media poll 每帧
//! 全局跑 app.rs:424；零重绘语义 = 稳定态不再请求）——快捷照固化首态（图标占位），实机
//! 一两帧后到位。

use crate::widgets::{self, pixel};
use egui::{Align2, Color32, FontId, Id, Pos2, Rect, RichText, Stroke, Vec2};
use std::collections::{BTreeMap, BTreeSet};

use kz_core::deck::{is_soviet_flag_egg, nation_line, DECK_CAP_CARDS, DECK_CAP_TOTAL};
use kz_core::{deck_cover_pick, Deck, DiyCard, Nation, OfficialData};

use crate::style;
use crate::widgets::{anim, browse::elided};

/// 网格列数上限（决策 #69②：全屏 10 列贴合留白禁止线，几何 = (MAX+2)·W + (MAX−1)·GAP = 全宽）。
const COLS: usize = 10;
/// 单卡最小宽（窗口自适应：卡宽低于此值降列数保文本可读——需求方 2026-12-12 指令；
/// 120 = 「苏联 + 美国」+双图标+名称省略的可读下限示意值，可调）。
const MIN_TILE_W: f32 = 120.0;
/// 列表条目最小宽（#101③「一行 5 条自适应」）：1440 标准窗可用内容宽 ≈1187 →
/// 1187 / 232 = 5.1 出满 5 条；窄窗照旧降列。232 = 序号 + 双国名（各 46）+ 名称区
/// ≈134px（11px 字号约 12 个汉字）的可读下限。原 240 在 1440 下只出 4 条
/// （1187 / 240 = 4.94 向下取整），2026-12-15 需求方批注「按 5 条修改」。
const LIST_ITEM_MIN_W: f32 = 232.0;
/// 间隙 8px（决策 #69④，卡牌库 GAP 同款）。
const GAP: f32 = 8.0;
/// 整卡比例 = 卡图同款 416:585（样机 `.kz-dcard::before` aspect-ratio 实值；
/// 信息条叠加在卡内底部不额外占高，#69①）。
const ART_RATIO: f32 = 585.0 / 416.0;
/// 信息条高（黑条：名称 / 国家行 / 计数三行 + 内边距；8 列时代实值沿用）。
const META_H: f32 = 52.0;
/// 行数 = 4 行完整（决策 #69③）。
const ROWS: f32 = 4.0;
/// 第五行露出比例（滚动暗示，卡牌库 PEEK_FRACTION 同款口径）。
const PEEK: f32 = 0.2;
/// 封面裁剪区域（需求方 2026-12-15 画图手裁定稿，替换 12-12 的 x 13..403 / y 84..392）：
/// 在原图 416×585 的 **3 倍放大副本**上框选，框 = x 34..1214 / y 253..1118（放大图像素），
/// 逐字节匹配回原图后除 3、再归一化。纵向 ≈84–373：上缘在单位卡标题栏之下，下缘在
/// 指令卡「！」徽记与单位卡攻防盾之上——指令卡与单位卡共用同一块，不分卡型。
const COVER_CROP: (f32, f32, f32, f32) = (
    34.0 / 3.0 / 416.0,
    253.0 / 3.0 / 585.0,
    1214.0 / 3.0 / 416.0,
    1118.0 / 3.0 / 585.0,
);
/// 彩蛋金锤镰★图案（需求方成品图抠金 292×403 透明底，#69⑦；include_bytes 内嵌
/// 零运行时 IO，#25 报备 ~4KB）。
const EGG_IMG: &[u8] = include_bytes!("../../../assets/hammer-sickle-gold.png");
const EGG_RATIO: f32 = 292.0 / 403.0;
/// 筛选浮层 Frame 内边距与描边宽（内容宽 = 外宽 − 2×(内边距+描边)；曾散落写死）。
const FILTER_PAD: f32 = 12.0;
const FILTER_STROKE: f32 = 1.0;

/// 卡组库页状态（T27）：选中与定位均为内存态；操作面板随 T47。
/// T47 操作面板动作（面板 8 格 → app.rs 统一判定出口；「封面/克隆」T48 接）。
/// T71：「分析」接通 = `Analyze`（带卡组进分析页，产品 75）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelAction {
    CopyCode,
    ExportImage,
    Clone,
    Analyze,
    Cover,
    Edit,
    Highlight,
    Delete,
}

/// 筛选态字段先立（面板 UI 随 T49）——新建卡条件化文案 / 浮层预选 / 双筛直建
/// （需求方 2026-12-12 指令）按这两个字段分支；快照/测试可直设。
#[derive(Default)]
pub struct DecksPage {
    /// 选中卡组（边框 INK 常亮，再点取消——样机 is-open 语义的 T27 前身）。
    /// T47：选中 = 其正下方一格展开操作面板（草图 v3）。
    pub selected: Option<String>,
    /// 搜索跳转定位（product-spec 98）：顶栏点卡组结果 → 跳页 + 该卡描边高亮。
    pub located: Option<String>,
    /// 点「新建卡组」虚线卡 → 只上报点击，**双筛直建 / 开浮层由 app.rs `open_deck_new`
    /// 一处判定**（三个入口共用同一条规则——页内再判一次就是两套行为）。
    pub requested_new: bool,
    /// 双击卡组卡 → 请求进编辑器（T35，决策 #80）；app.rs 取走并切页。
    pub requested_edit: Option<String>,
    /// 面板 8 格点击上报（T47）：(卡组 id, 动作)——app.rs 一处判定执行。
    pub panel_request: Option<(String, PanelAction)>,
    /// 页头「粘贴导入」点击上报（T47）：剪贴板直读多码批量建组，无浮层。
    pub paste_import_request: bool,
    /// 页头「回收站」点击上报（T50）：app.rs 拉条目开浮层。
    pub trash_request: bool,
    /// 页头「导出 zip」点击上报（T51）：app.rs 开导出勾选浮层（#101⑤ B 方案）。
    pub export_zip_request: bool,
    /// 页头「导入 zip」点击上报（T51）：app.rs rfd 选文件 → pack_import。
    pub import_zip_request: bool,
    /// 视图切换（T47 / 草图 G3）：false = 网格（默认），true = 密集多列列表。
    pub view_list: bool,
    /// 筛选浮层开合（T49 修订：手动 Area 自持——Popup toggle 被页面重绘重置，
    /// 点面板内按键面板消失，2026-12-16 反馈）。
    pub filter_open: bool,
    /// 页头「导出 zip」按钮右缘（筛选浮层右缘对齐目标，2026-12-15；浮层画在该钮
    /// 之前，用的是上一帧值——≤ 0 = 还没量到，本帧不画面板）。
    pub export_btn_right: f32,
    /// 筛选浮层面板实矩形（Area 响应；测试断言与「导出 zip」右缘对齐用）。
    pub filter_panel_rect: Option<Rect>,
    /// 面板展开动画起点（M-12 滑动：面板从被点卡下方滑出，clip 高 0→178）。
    panel_opened_at: Option<f64>,
    /// 上一次被选中的卡组 id（置灰收起的淡出期豁免这张——白幕退去不蒙它，2026-12-15）。
    veil_last: Option<String>,
    /// 筛选主国（T49 面板接线；Some = 已筛选）。
    pub filter_main: Option<Nation>,
    /// 筛选盟国（Some = 已筛选）。
    pub filter_ally: Option<Nation>,
    /// 筛选·现役状态（T49 / 产品 41）：Some(true) = 含预备卡 / Some(false) = 含现役卡
    /// （旧库 decks.py 口径 = 卡表内 any 卡属该池）。
    pub filter_pool: Option<bool>,
    /// 筛选·张数（T49）：Some(true) = 已满（39）/ Some(false) = 未满。
    pub filter_fullness: Option<bool>,
    /// 筛选·星标（T49）：Some(true) = 已标星。
    pub filter_star: Option<bool>,
    /// 星标切换请求（T29）：(卡组 id, 新状态)——app.rs 写库 + 重排缓存。
    pub highlight_request: Option<(String, bool)>,
    /// 重排淡入起点（T29 / M-11：星标切换触发网格整片淡入一次）。
    pub reorder_at: Option<f64>,
    /// 彩蛋图案纹理（页级持有 = kittest 多 Context 安全；首用解码一次）。
    egg_tex: Option<egui::TextureHandle>,
}

/// 新建虚线卡副文案（三态，需求方 2026-12-12 指令）：未筛选 = 「主国+盟国」；
/// 已筛主国 = 「补齐盟国」；双筛 = 「点击编辑卡组」。
fn new_card_subtitle(f_main: Option<Nation>, f_ally: Option<Nation>) -> &'static str {
    match (f_main, f_ally) {
        (Some(_), Some(_)) => "点击编辑卡组",
        (Some(_), None) => "补齐盟国",
        (None, _) => "主国+盟国",
    }
}

impl DecksPage {
    /// 彩蛋纹理：首用解码走 kz-media（`texture_from_bytes`——kz-app 不直依赖 image，
    /// 解码能力集中在 kz-media）；失败 None（内嵌文件 + 快照覆盖，正常路径不可达）。
    fn egg_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if self.egg_tex.is_none() {
            self.egg_tex =
                kz_media::CardMedia::texture_from_bytes(ctx, "kz_egg_hammer_sickle", EGG_IMG);
        }
        self.egg_tex.as_ref()
    }

    /// T47 步骤 4（产品 98）：搜索落地自动展开操作面板——selected 与 M-12 起点一并
    /// 置上，与点卡展开同一条动画口径（外部入口；页内点卡的 toggle 逻辑不受影响）。
    pub fn open_panel(&mut self, id: &str, at: f64) {
        self.selected = Some(id.to_owned());
        self.panel_opened_at = Some(at);
    }

    /// T49 筛选命中（产品 41）：主/盟国精确匹配；现役状态 = 卡表内 any 卡属该池
    /// （旧库 decks.py 口径）；张数 = 已满（39）/ 未满；星标 = highlighted。
    pub fn filtered<'a>(&self, decks: &'a [Deck], data: &OfficialData) -> Vec<&'a Deck> {
        decks
            .iter()
            .filter(|d| {
                self.filter_main.is_none_or(|n| d.main_nation == n)
                    && self.filter_ally.is_none_or(|n| d.ally_nation == n)
                    && self.filter_pool.is_none_or(|reserve| {
                        d.cards.keys().any(|c| {
                            data.card(c)
                                .is_some_and(|card| (card.pool == "预备") == reserve)
                        })
                    })
                    && self
                        .filter_fullness
                        // 满编口径 = 卡表张数 ≥ DECK_CAP_CARDS(39，不含总部；决策 #89)
                        // ——total_count() 不含总部，曾错配 DECK_CAP_TOTAL(40)导致满编
                        // 官方卡组 39>=40 恒判不进「已满」（审计 A7 F1）。
                        .is_none_or(|full| (d.total_count() >= DECK_CAP_CARDS) == full)
                    && self.filter_star.is_none_or(|star| d.highlighted == star)
            })
            .collect()
    }

    /// 筛选生效条件数（角标）：主国 + 盟国各算一条，其余三段各算一条（样机 14「筛选 3」）。
    pub fn filter_count(&self) -> usize {
        usize::from(self.filter_main.is_some())
            + usize::from(self.filter_ally.is_some())
            + usize::from(self.filter_pool.is_some())
            + usize::from(self.filter_fullness.is_some())
            + usize::from(self.filter_star.is_some())
    }

    /// 筛选浮层里的分段钮（「全部」+ 各选项；选中黑底白字）——样机 14 形态。
    /// 返回 Some(新值) = 用户点了某钮（点「全部」回 None）。
    fn seg(
        ui: &mut egui::Ui,
        items: &[(&str, Option<bool>)],
        on: Option<bool>,
    ) -> Option<Option<bool>> {
        let mut out = None;
        ui.spacing_mut().item_spacing = egui::Vec2::new(6.0, 0.0);
        let btn = |ui: &mut egui::Ui, label: &str, sel: bool| {
            ui.add(
                egui::Button::new(
                    egui::RichText::new(label)
                        .font(FontId::proportional(11.0))
                        .color(if sel { style::ON_INK } else { style::INK }),
                )
                .fill(if sel { style::INK } else { style::BG })
                .stroke(Stroke::new(1.0, if sel { style::INK } else { style::HAIR }))
                .corner_radius(0.0),
            )
        };
        if btn(ui, "全部", on.is_none()).clicked() {
            out = Some(None);
        }
        for (label, v) in items {
            if btn(ui, label, on == *v).clicked() {
                out = Some(*v);
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
        diy: &[DiyCard],
        icon_dir: &std::path::Path,
        media: &mut kz_media::CardMedia,
        last_edited: Option<&Deck>,
    ) {
        // T49 筛选（产品 41）：页内遮蔽命中列表——网格 / 列表 / 计数 / 面板全走命中序。
        let total = decks.len();
        let decks: Vec<&Deck> = self.filtered(decks, data);
        // 列数自适应 + 留白线性适配（需求方 2026-12-12）：全屏 = 10 列贴留白禁止线
        // （#69②，留白 = 全宽/12 ≈ 1 列卡宽）；窗口缩小 → 留白按全宽/12 线性收窄 +
        // 降列保单卡 ≥ MIN_TILE_W（文本可读）。
        let avail_w = ui.available_width();
        let margin = avail_w / 12.0;
        let content_w = avail_w - margin * 2.0;
        let cols = (((content_w - GAP) / (MIN_TILE_W + GAP)).floor() as usize).clamp(1, COLS);
        let tile_w = ((content_w - (cols as f32 - 1.0) * GAP) / cols as f32).max(60.0);
        let tile_h = tile_w * ART_RATIO;
        let row_h = tile_h + GAP;

        // 页头一行（2026-12-16 需求方反馈）：标题 + 操作钮一排；右侧 = 计数 + 视图 toggle
        // （单钮：网格态白底黑线、列表态黑底白线）。
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(
                egui::RichText::new("卡组库")
                    .font(FontId::proportional(20.0))
                    .strong(),
            );
            ui.add_space(12.0);
            let txt = |s: &str| egui::RichText::new(s).font(FontId::proportional(11.0));
            // 筛选（T49 / 产品 41 / 样机 14）：钮带生效条件数角标；浮层四段实时过滤，
            // 点外自动关（egui Popup toggle）。
            let n = self.filter_count();
            let f_label = if n > 0 {
                format!("筛选 {n}")
            } else {
                "筛选".to_owned()
            };
            let f_resp = ui.add(
                egui::Button::new(txt(&f_label).color(style::INK))
                    .fill(style::BG)
                    .stroke(Stroke::new(1.0, style::HAIR))
                    .corner_radius(0.0),
            );
            if f_resp.clicked() {
                self.filter_open = !self.filter_open;
            }
            if self.filter_open && self.export_btn_right > 0.0 {
                // 手动 Area 浮层（2026-12-16 反馈：Popup toggle 状态被页面重绘重置，
                // 点面板内按键面板就消失）——开合自持 `filter_open`，点面板外 / Esc 关。
                let mut panel_hover = false;
                // 右缘对齐「导出 zip」（需求方 2026-12-15 拍板：左上角位置不变、国家格
                // 比例不变、面板右边框 = 按钮右边框）。外宽钉死 = 按钮右缘 − 筛选钮左缘；
                // 内容宽 = 外宽 − 2×(内边距+描边)（Frame 描边画 Inside，egui frame.rs）。
                // set_width 同时钉 min/max——曾用 set_min_width(330.0)，只是下限，面板
                // 被 Area 首帧默认 600 宽和国家格 available_width 撑成 600（2026-12-15 修复）。
                let outer_w = self.export_btn_right - f_resp.rect.left();
                let area = egui::Area::new(Id::unique("decks_filter_panel"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(f_resp.rect.left_bottom() + Vec2::new(0.0, 4.0))
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .fill(style::BG)
                            .stroke(Stroke::new(FILTER_STROKE, style::INK))
                            .inner_margin(FILTER_PAD)
                            .show(ui, |ui| {
                                ui.set_width(outer_w - 2.0 * (FILTER_PAD + FILTER_STROKE));
                                // ── 国家：上行 = 主国候选，下行 = 盟国候选（主国未选
                                // 灰置——deck_new M-10 同款灰置方式，需求方 2026-12-16
                                // 指定）；格高 = 卡牌比例（格宽 × 585/416）──
                                ui.label(
                                    RichText::new("国家")
                                        .font(FontId::proportional(12.0))
                                        .strong(),
                                );
                                let locked = self.filter_main.is_none();
                                let nation_rows = vec![
                                    widgets::nation_grid::NationRow {
                                        nations: crate::pages::deck_new::MAJORS.to_vec(),
                                        wide: false,
                                        locked: false,
                                    },
                                    widgets::nation_grid::NationRow {
                                        nations: crate::pages::deck_new::MINORS.to_vec(),
                                        wide: false,
                                        locked,
                                    },
                                ];
                                let cell_w =
                                    widgets::nation_grid::cell_width(ui.available_width(), 5);
                                let cell_h = cell_w * ART_RATIO;
                                let mut selected = BTreeSet::new();
                                if let Some(m) = self.filter_main {
                                    selected.insert(m);
                                }
                                if let Some(a) = self.filter_ally {
                                    selected.insert(a);
                                }
                                let count = |_: Nation| 0usize;
                                // 角标先物化（NationGrid 借引用期间 on_toggle 回调要可变
                                // 借 self——闭包活借会双借报错）。
                                let mut tags: BTreeMap<Nation, &'static str> = BTreeMap::new();
                                if let Some(m) = self.filter_main {
                                    tags.insert(m, "主国");
                                }
                                if let Some(a) = self.filter_ally {
                                    tags.insert(a, "盟国");
                                }
                                let tag = |n: Nation| tags.get(&n).copied();
                                let hit = decks.len();
                                let ctx = ui.ctx().clone();
                                widgets::nation_grid::NationGrid {
                                    rows: nation_rows,
                                    selected: &selected,
                                    count: &count,
                                    tag: &tag,
                                    cell_h,
                                    show_count: false,
                                }
                                .show(
                                    ui,
                                    media,
                                    icon_dir,
                                    &mut |n| {
                                        // 上行 toggle 主国（清主国连带清盟国）；下行盟国
                                        // toggle（主国已选才解锁，locked 已拦）。
                                        if crate::pages::deck_new::MAJORS.contains(&n) {
                                            if self.filter_main == Some(n) {
                                                self.filter_main = None;
                                                self.filter_ally = None;
                                            } else {
                                                self.filter_main = Some(n);
                                            }
                                        } else if self.filter_ally == Some(n) {
                                            self.filter_ally = None;
                                        } else if self.filter_main.is_some() {
                                            self.filter_ally = Some(n);
                                        }
                                        self.reorder_at = Some(ctx.time());
                                    },
                                );
                                ui.add_space(4.0);
                                // ── 现役状态（旧库口径：卡表内 any 卡属该池）──
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("现役状态")
                                            .font(FontId::proportional(12.0))
                                            .strong(),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    if let Some(v) = Self::seg(
                                        ui,
                                        &[("现役", Some(false)), ("预备", Some(true))],
                                        self.filter_pool,
                                    ) {
                                        self.filter_pool = v;
                                        self.reorder_at = Some(ui.ctx().time());
                                    }
                                });
                                ui.add_space(4.0);
                                // ── 张数 ──
                                ui.label(
                                    RichText::new("张数")
                                        .font(FontId::proportional(12.0))
                                        .strong(),
                                );
                                ui.horizontal(|ui| {
                                    if let Some(v) = Self::seg(
                                        ui,
                                        &[("已满", Some(true)), ("未满", Some(false))],
                                        self.filter_fullness,
                                    ) {
                                        self.filter_fullness = v;
                                        self.reorder_at = Some(ui.ctx().time());
                                    }
                                });
                                ui.add_space(4.0);
                                // ── 星标 ──
                                ui.label(
                                    RichText::new("星标")
                                        .font(FontId::proportional(12.0))
                                        .strong(),
                                );
                                ui.horizontal(|ui| {
                                    if let Some(v) =
                                        Self::seg(ui, &[("已标星", Some(true))], self.filter_star)
                                    {
                                        self.filter_star = v;
                                        self.reorder_at = Some(ui.ctx().time());
                                    }
                                });
                                ui.add_space(8.0);
                                // ── 底部：命中数 + 清除 | 完成 ──
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{hit} / {total} 套"))
                                            .font(FontId::proportional(11.0))
                                            .color(style::DIM),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(txt("清除").color(style::MUTED))
                                                .frame(false),
                                        )
                                        .clicked()
                                    {
                                        self.filter_main = None;
                                        self.filter_ally = None;
                                        self.filter_pool = None;
                                        self.filter_fullness = None;
                                        self.filter_star = None;
                                        self.reorder_at = Some(ui.ctx().time());
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        txt("完成").color(style::ON_INK),
                                                    )
                                                    .fill(style::INK)
                                                    .corner_radius(0.0),
                                                )
                                                .clicked()
                                            {
                                                self.filter_open = false;
                                            }
                                        },
                                    );
                                });
                                panel_hover = ui.rect_contains_pointer(ui.min_rect());
                            });
                    });
                self.filter_panel_rect = Some(area.response.rect);
                // 点面板外 / Esc 关（面板内点击不算外——含面板按钮自身）。
                let any_click = ui.input(|i| i.pointer.any_click());
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if esc || (any_click && !panel_hover && !f_resp.hovered()) {
                    self.filter_open = false;
                }
            }
            if ui
                .add(
                    egui::Button::new(txt("粘贴导入").color(style::ON_INK))
                        .fill(style::INK)
                        .corner_radius(0.0),
                )
                .clicked()
            {
                self.paste_import_request = true;
            }
            if ui
                .add(
                    egui::Button::new(txt("回收站").color(style::INK))
                        .fill(style::BG)
                        .stroke(Stroke::new(1.0, style::HAIR))
                        .corner_radius(0.0),
                )
                .clicked()
            {
                self.trash_request = true;
            }
            // zip 导入导出（T51）：占位灰字转正——导出开勾选浮层、导入 rfd 选文件。
            if ui
                .add(
                    egui::Button::new(txt("导入 zip").color(style::INK))
                        .fill(style::BG)
                        .stroke(Stroke::new(1.0, style::HAIR))
                        .corner_radius(0.0),
                )
                .clicked()
            {
                self.import_zip_request = true;
            }
            let export_resp = ui.add(
                egui::Button::new(txt("导出 zip").color(style::INK))
                    .fill(style::BG)
                    .stroke(Stroke::new(1.0, style::HAIR))
                    .corner_radius(0.0),
            );
            // 筛选浮层右缘对齐目标（浮层画在本帧靠前处，用的是上一帧的这个值）。
            self.export_btn_right = export_resp.rect.right();
            if export_resp.clicked() {
                self.export_zip_request = true;
            }
            // 视图切换单钮（2026-12-16 需求方反馈：两钮合一）——恒 ≡ 三横线自绘
            // （T08 子集无 U+2261，epaint 缺字 panic，坑 #73）：网格态白底黑线（点了
            // 去列表）、列表态黑底白线（点了回网格）；计数在钮左侧（「靠前」）。
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                if view_toggle(ui, self.view_list) {
                    self.view_list = !self.view_list;
                    self.reorder_at = Some(ui.ctx().time());
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!("{} / {} 套", decks.len(), total))
                        .font(FontId::proportional(12.0))
                        .color(style::DIM),
                );
            });
        });

        // 列表视图列数（T47 G3 / #101③ 一行 5 条）：条目下限 [`LIST_ITEM_MIN_W`]，
        // 窄窗降列（网格同款思路）。
        let list_cols = ((content_w / LIST_ITEM_MIN_W).floor() as usize).clamp(2, COLS);
        let list_w = (content_w - (list_cols as f32 - 1.0) * GAP) / list_cols as f32;

        // M-11 重排淡入：切换星标后网格整片透明度渐入（时长 = 中档；动画期自请重绘）。
        let dur = style::MOTION_MID.open_dur;
        let reorder_t = self.reorder_at.map(|t0| {
            let e = (ui.ctx().time() - t0) as f32;
            if e < dur {
                ui.ctx().request_repaint();
            }
            (e / dur).clamp(0.0, 1.0)
        });

        // 置灰层动效（T47 三层 · MOTION_SMALL：进 180ms cubic_out / 出 120ms cubic_in）。
        // 三个视图分支都要经过这一行，收起动画才走得完；淡出期豁免上一次被选中的
        // 那张（白幕退去时不蒙它）。
        if self.selected.is_some() {
            self.veil_last = self.selected.clone();
        }
        let veil_exempt_cell = self
            .veil_last
            .as_deref()
            .and_then(|id| decks.iter().position(|d| d.id == id))
            .map(|p| p + 2);
        let veil_t = anim::toggle(
            ui.ctx(),
            Id::unique("decks_veil"),
            self.selected.is_some(),
            style::MOTION_SMALL,
        );

        let located = self.located.clone();
        // TextureHandle = Arc 克隆断开借用（闭包内还要写 selected/located）。
        let egg_tex = self.egg_texture(ui.ctx()).cloned();
        let mut new_request = false;

        if decks.is_empty() {
            // 空态（product-spec 30；样式参照旧版实装空态截图 30-decks.png：
            // 左上虚线新建卡 + 中央「还没有卡组」标题 / 说明 / 黑色主按钮；
            // 「粘贴卡组代码导入」说明与导入入口随 T40 一并补）。
            let rest = ui.available_rect_before_wrap();
            ui.horizontal(|ui| {
                ui.add_space(margin);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tile_w, tile_h), egui::Sense::click());
                new_request |= paint_new_card(
                    ui,
                    rect,
                    &resp,
                    new_card_subtitle(self.filter_main, self.filter_ally),
                );
                ui.add_space(GAP);
                let (crect, cresp) =
                    ui.allocate_exact_size(Vec2::new(tile_w, tile_h), egui::Sense::click());
                paint_continue_card(ui, crect, &cresp, None, icon_dir, media);
            });
            let cx = rest.center().x;
            let cy = rest.top() + rest.height() * 0.30;
            let p = ui.painter();
            p.text(
                Pos2::new(cx, cy),
                Align2::CENTER_CENTER,
                "还没有卡组",
                FontId::proportional(16.0),
                style::INK,
            );
            p.text(
                Pos2::new(cx, cy + 24.0),
                Align2::CENTER_CENTER,
                "先新建一套卡组。",
                FontId::proportional(12.0),
                style::DIM,
            );
            let btn_rect = Rect::from_center_size(Pos2::new(cx, cy + 56.0), Vec2::new(96.0, 30.0));
            let btn = ui.put(
                btn_rect,
                egui::Button::new(
                    egui::RichText::new("新建卡组")
                        .font(FontId::proportional(12.0))
                        .color(style::ON_INK),
                )
                .fill(style::INK)
                .corner_radius(0.0),
            );
            new_request |= btn.clicked();
        } else if self.view_list {
            // 密集多列列表（T47 / 草图 G3）：条目 = 序号 / 主国 / 盟国 / 名称，行高 28。
            // 前两格 = 入口（拍板 20 / #104 批注「后面还有别的功能」落点）：第一格
            // 「新建卡组」、第二格「继续编辑」——网格视图同款入口行为（点击上报 /
            // 置灰 / 文案两态），形态只留居中文本（行高 28 画不下整卡虚线版式）。
            let item_h = 28.0;
            let selected_cell = self
                .selected
                .as_deref()
                .and_then(|id| decks.iter().position(|d| d.id == id))
                .map(|p| p + 2);
            // 面板占位同网格口径：正下方一格，末行溢出 → 追加到列表末尾一格。
            let deck_last_cell = decks.len() + 2;
            let panel_cell = selected_cell.map(|c| {
                let below = c + list_cols;
                if below < deck_last_cell {
                    below
                } else {
                    deck_last_cell
                }
            });
            let total_cells =
                deck_last_cell + usize::from(panel_cell.is_some_and(|c| c == deck_last_cell));
            let total_rows = total_cells.div_ceil(list_cols);
            let mut grid_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()));
            // M-11 重排淡入与网格分支同源（函数头已算好的 reorder_t，MOTION_MID）。
            // 旧实现 1−t 写反成淡出、且时长另起 0.20 秒——动画走完停在 0.001，列表
            // 整面近乎全透明（2026-12-15 修复）。
            grid_ui.set_opacity(reorder_t.unwrap_or(1.0));
            // 视口撑满剩余高度（决策 #104 追加批注 2026-12-15「把写死的部分改好」）：
            // 旧实现写死 4 行半 ≈149px（4×28 + 4×8 + 0.2×28），卡组再多也只在这一段
            // 里滚动——与网格分支「占满可用、窗高不足收缩」的口径不一致。
            let viewport_h = ui.available_height();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .max_height(viewport_h)
                .show_rows(&mut grid_ui, item_h, total_rows, |ui, row_range| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    for row in row_range {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                            ui.add_space(margin);
                            let start = row * list_cols;
                            let end = (start + list_cols).min(total_cells);
                            for cell in start..end {
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(list_w, item_h),
                                    egui::Sense::click(),
                                );
                                if Some(cell) == panel_cell {
                                    paint_action_panel(ui, rect, &resp, self, &decks, data);
                                } else if cell == 0 {
                                    // 第一格「新建卡组」（拍板 20）：网格虚线卡同款行为
                                    // ——点击只上报，双筛直建 / 开浮层由 app.rs 统一判定；
                                    // 面板展开时置灰层盖在本层之上收点击（veil_over）。
                                    new_request |= paint_list_new_card(ui, rect, &resp);
                                    veil_over(
                                        ui,
                                        rect,
                                        &resp,
                                        cell,
                                        selected_cell,
                                        veil_t,
                                        veil_exempt_cell,
                                        &mut self.selected,
                                        &mut self.panel_opened_at,
                                    );
                                } else if cell == 1 {
                                    // 第二格「继续编辑」（拍板 20）：无上次编辑置灰不可点
                                    // （[paint_list_continue_card] 返回 false）；点击同网格
                                    // 第二格 = 请求进编辑器。
                                    if paint_list_continue_card(ui, rect, &resp, last_edited) {
                                        if let Some(d) = last_edited {
                                            self.requested_edit = Some(d.id.clone());
                                        }
                                    }
                                    veil_over(
                                        ui,
                                        rect,
                                        &resp,
                                        cell,
                                        selected_cell,
                                        veil_t,
                                        veil_exempt_cell,
                                        &mut self.selected,
                                        &mut self.panel_opened_at,
                                    );
                                } else {
                                    if resp.clicked() {
                                        let want = (cell >= 2).then(|| decks[cell - 2].id.clone());
                                        let switching = want.as_deref() != self.selected.as_deref();
                                        self.selected = if switching { want } else { None };
                                        self.panel_opened_at =
                                            self.selected.is_some().then(|| ui.ctx().time());
                                        self.located = None;
                                    }
                                    if resp.double_clicked() && cell >= 2 {
                                        self.requested_edit = Some(decks[cell - 2].id.clone());
                                    }
                                    if Some(cell) == selected_cell {
                                        paint_state_border(ui, rect, &resp, true, false);
                                    }
                                    paint_list_item(ui, rect, &resp, cell, &decks, data);
                                    veil_over(
                                        ui,
                                        rect,
                                        &resp,
                                        cell,
                                        selected_cell,
                                        veil_t,
                                        veil_exempt_cell,
                                        &mut self.selected,
                                        &mut self.panel_opened_at,
                                    );
                                }
                            }
                        });
                    }
                });
        } else {
            // 网格视口 = 4 行完整 + 第五行露 20%（#69③）；窗高不足时收缩（露出 <20%）。
            let viewport_h = (ROWS * tile_h + ROWS * GAP + PEEK * tile_h)
                .min(ui.available_height())
                .max(row_h);
            // T47 三层：面板(顶) > 置灰(中) > 卡组(底)。面板 = 被点卡正下方一格占位。
            let selected_cell = self
                .selected
                .as_deref()
                .and_then(|id| decks.iter().position(|d| d.id == id))
                .map(|p| p + 2);
            // 面板 = 被点卡正下方一格占位（#101）；最后一行没有下一格 → 追加到网格
            // 末尾一格（total_cells 相应 +1，行数多一行），面板不消失。
            let deck_last_cell = decks.len() + 2; // 新建卡 idx0 + 继续编辑 idx1（#84）
            let panel_cell = selected_cell.map(|c| {
                let below = c + cols;
                if below < deck_last_cell {
                    below
                } else {
                    deck_last_cell
                }
            });
            let total_cells =
                deck_last_cell + usize::from(panel_cell.is_some_and(|c| c == deck_last_cell));
            let total_rows = total_cells.div_ceil(cols);

            // located → 滚动到目标卡组所在行（product-spec 98 跳转定位，用后不清——
            // 描边保留至点击别处，同 cards.rs 口径）。
            let mut scroll_row: Option<usize> = None;
            if let Some(id) = located.as_deref() {
                if let Some(i) = decks.iter().position(|d| d.id == id) {
                    scroll_row = Some((i + 2) / cols);
                }
            }

            // M-11：重排淡入期内网格整片透明（含滚动区），动画期自请重绘已由 reorder_t 侧处理。
            let grid_opacity = reorder_t.unwrap_or(1.0);
            let mut grid_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()));
            grid_ui.set_opacity(grid_opacity);
            let ui = &mut grid_ui;
            let mut area = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .max_height(viewport_h);
            if let Some(r) = scroll_row {
                area = area.scroll_offset(Vec2::new(0.0, r as f32 * row_h));
            }
            area.show_rows(ui, row_h, total_rows, |ui, row_range| {
                ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                for row in row_range {
                    // 顶对齐 + 左缩进 = 左留白禁止线（行尾自然留出右线，#69②）。
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.add_space(margin);
                        let start = row * cols;
                        let end = (start + cols).min(total_cells);
                        for cell in start..end {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(tile_w, tile_h),
                                egui::Sense::click(),
                            );
                            match cell {
                                0 => {
                                    new_request |= paint_new_card(
                                        ui,
                                        rect,
                                        &resp,
                                        new_card_subtitle(self.filter_main, self.filter_ally),
                                    );
                                    veil_over(
                                        ui,
                                        rect,
                                        &resp,
                                        cell,
                                        selected_cell,
                                        veil_t,
                                        veil_exempt_cell,
                                        &mut self.selected,
                                        &mut self.panel_opened_at,
                                    );
                                }
                                1 => {
                                    if paint_continue_card(
                                        ui,
                                        rect,
                                        &resp,
                                        last_edited,
                                        icon_dir,
                                        media,
                                    ) {
                                        if let Some(d) = last_edited {
                                            self.requested_edit = Some(d.id.clone());
                                        }
                                    }
                                    veil_over(
                                        ui,
                                        rect,
                                        &resp,
                                        cell,
                                        selected_cell,
                                        veil_t,
                                        veil_exempt_cell,
                                        &mut self.selected,
                                        &mut self.panel_opened_at,
                                    );
                                }
                                i => {
                                    if Some(cell) == panel_cell {
                                        paint_action_panel(ui, rect, &resp, self, &decks, data);
                                    } else {
                                        let di = i - 2;
                                        paint_deck_card(
                                            ui,
                                            rect,
                                            &resp,
                                            decks[di],
                                            di,
                                            data,
                                            diy,
                                            icon_dir,
                                            media,
                                            egg_tex.as_ref(),
                                        );
                                        let want = &decks[di].id;
                                        // 无障碍名（读屏 / kittest 双击入口测试，坑 #36）。
                                        resp.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::accesskit::Role::Button,
                                                true,
                                                format!("卡组 {}", decks[di].name),
                                            )
                                        });
                                        // 双击进编辑器（T35 / 决策 #80）；单击 = 选中并展开面板。
                                        if resp.double_clicked() {
                                            self.requested_edit = Some(want.clone());
                                        }
                                        if resp.clicked() {
                                            let switching = self.selected.as_deref() != Some(want);
                                            self.selected =
                                                if switching { Some(want.clone()) } else { None };
                                            self.panel_opened_at =
                                                self.selected.is_some().then(|| ui.ctx().time());
                                            self.located = None;
                                        }
                                        paint_state_border(
                                            ui,
                                            rect,
                                            &resp,
                                            self.selected.as_deref() == Some(want),
                                            located.as_deref() == Some(want),
                                        );
                                        // 星标位点击（T29）：信息条右上 24×20——金条★取消 /
                                        // 普通卡高亮 / 彩蛋卡取消（彩蛋要求高亮态）。切换后
                                        // M-11 重排淡入（reorder_at 由 app.rs 置位）。
                                        let star_rect = Rect::from_min_size(
                                            Pos2::new(
                                                rect.right() - 26.0,
                                                rect.bottom() - 52.0 + 2.0,
                                            ),
                                            Vec2::new(24.0, 20.0),
                                        );
                                        let star = ui.interact(
                                            star_rect,
                                            resp.id.with("star"),
                                            egui::Sense::click(),
                                        );
                                        // 星标位自绘无文字 → 补无障碍标签（动作 + 卡组名；
                                        // 读屏与 kittest 都按它定位，坑 #36）。
                                        star.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::accesskit::Role::Button,
                                                true,
                                                format!(
                                                    "{} {}",
                                                    if decks[di].highlighted {
                                                        "取消高亮"
                                                    } else {
                                                        "高亮"
                                                    },
                                                    decks[di].name
                                                ),
                                            )
                                        });
                                        if star.clicked() {
                                            let cur = decks[di].highlighted;
                                            self.highlight_request = Some((want.clone(), !cur));
                                        }
                                        veil_over(
                                            ui,
                                            rect,
                                            &resp,
                                            cell,
                                            selected_cell,
                                            veil_t,
                                            veil_exempt_cell,
                                            &mut self.selected,
                                            &mut self.panel_opened_at,
                                        );
                                    }
                                }
                            }
                        }
                    });
                }
            });
        }

        // 虚线卡点击：只上报请求；「双筛直建 / 开浮层」由 app.rs `open_deck_new` 统一判定。
        if new_request {
            self.requested_new = true;
        }
    }
}

/// 卡组卡两块区域：封面区（上）+ 信息条（下）。输入已对齐物理像素的卡格
/// （[`pixel::snap_rect`]）。两块共用同一对竖边——左右严格对齐（需求方 2026-12-15
/// 实机反馈「图与底栏左右没对齐，必须严格对齐」）；接缝线单独对齐物理像素：
/// `META_H` 在 1.1 / 1.3 这类缩放下不是整物理像素（52pt × 1.1 = 57.2px），不对齐会
/// 落在两行像素之间（坑 #47 同类）。信息条高随之取整，与 `META_H` 差不到 1 物理像素。
fn card_rects(rect: Rect, ppp: f32) -> (Rect, Rect) {
    let split_y = pixel::snap(rect.bottom() - META_H, ppp);
    let art = Rect::from_min_max(rect.min, Pos2::new(rect.right(), split_y));
    let meta = Rect::from_min_max(Pos2::new(rect.left(), split_y), rect.max);
    (art, meta)
}

/// 卡组卡（样机 kz-dcard + 决策 #69）：封面铺满整卡（416:585），信息条叠加卡内底部。
/// T80：DIY 卡组封面区左上角「DIY」小标（样机未画，最小角标拍板，偏差记录）；
/// 显式封面命中 DIY 码时封面 = DIY 缩略（thumb_rel 已绝对路径化）。
#[allow(clippy::too_many_arguments)]
fn paint_deck_card(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    deck: &Deck,
    index: usize,
    data: &OfficialData,
    diy: &[DiyCard],
    icon_dir: &std::path::Path,
    media: &mut kz_media::CardMedia,
    egg_tex: Option<&egui::TextureHandle>,
) {
    let painter = ui.painter();
    // 卡格四边落物理像素网格（坑 #47 口径）：tile_h = tile_w × 1.406 常是小数——
    // 封面区与黑栏的接缝落在两行物理像素之间，1px 缝摊两行各六成；蒙白置灰后
    // 背景变亮缝更扎眼（2026-12-16 需求方实机反馈「图与底栏没对齐」）。
    let ppp = ui.ctx().pixels_per_point();
    let rect = pixel::snap_rect(rect, ppp);
    // 封面区（上）与信息条（下）：左右严格同边、接缝落物理像素行（[`card_rects`]）。
    let (art, meta) = card_rects(rect, ppp);
    // 封面：显式封面 > 主国卡池循环取（product-spec 42，deck_cover_pick 纯函数）。
    let cover_id = deck.cover_card_id.clone().or_else(|| {
        // 池 = 主国**可构筑**卡（决策 #33：老兵 / 衍生物不可构筑——漏滤会抽到
        // 老兵白底大字版卡图当封面，2026-12-12 实机抓到）。
        let mut pool: Vec<String> = data
            .cards
            .iter()
            .filter(|c| c.nation == deck.main_nation && c.buildable())
            .map(|c| c.id.clone())
            .collect();
        pool.sort();
        deck_cover_pick(&pool, index)
    });
    // 封面走**缩略图**通道（grid_texture，thumbs.zip 缓存；与 cards.rs 网格同机制）——
    // 全尺寸 full_texture 会让一页 55 张原图全部解码驻留（2026-12-12 实测私有内存暴涨
    // 至 ~780MB、长时间停页帧率骤降），显示尺寸只有 ~114×160，缩略图足够。
    // T80：封面码不在官方索引 = DIY 卡 → 取 DIY 缩略。
    let loaded = cover_id.as_deref().and_then(|id| match data.by_id.get(id) {
        Some(&idx) => media
            .grid_texture(&data.cards[idx].id, &data.cards[idx].image_rel)
            .cloned(),
        None => diy
            .iter()
            .find(|d| d.code == id)
            .and_then(|d| media.grid_texture(&d.code, &d.thumb_rel).cloned()),
    });

    // 封面区 = 黑条**外**的上部（2026-12-12 需求方改造：原整卡铺底+黑条叠加在裁剪
    // 源图下不可用）；图等比缩放 cover-fit 居中裁切填满封面区，不留白。
    if let Some(tex) = loaded {
        // cover-fit（需求方确认预览 2026-12-12）：先取 [`COVER_CROP`] 艺术区，区内按
        // 封面区比例居中裁切——区更扁裁图上下、区更瘦裁图左右；不留白。
        let (cx0, cy0, cx1, cy1) = COVER_CROP;
        let crop_ratio = ((cy1 - cy0) * 585.0) / ((cx1 - cx0) * 416.0); // 裁剪区 h/w
        let art_ratio = art.height() / art.width();
        let (ux0, uy0, ux1, uy1) = if art_ratio < crop_ratio {
            let keep = (art_ratio / crop_ratio).clamp(0.0, 1.0);
            let off = (1.0 - keep) / 2.0;
            (0.0, off, 1.0, off + keep)
        } else {
            let keep = (crop_ratio / art_ratio).clamp(0.0, 1.0);
            let off = (1.0 - keep) / 2.0;
            (off, 0.0, off + keep, 1.0)
        };
        let uv0 = Pos2::new(cx0 + (cx1 - cx0) * ux0, cy0 + (cy1 - cy0) * uy0);
        let uv1 = Pos2::new(cx0 + (cx1 - cx0) * ux1, cy0 + (cy1 - cy0) * uy1);
        painter.image(tex.id(), art, Rect::from_min_max(uv0, uv1), Color32::WHITE);
    } else {
        painter.rect_filled(art, 0.0, style::SURFACE2); // 加载中/空池灰底占位（坑 #35 确定性）
    }

    // DIY 角标（T80 / 样机 06 未画 → 最小角标）：封面区左上白底黑字小标，黑白灰
    // 语言（决策 #34）；彩蛋 / 金条条形不变（角标在封面区，不与信息条相撞）。
    if deck.mode == kz_core::MODE_DIY {
        let badge = Rect::from_min_size(
            Pos2::new(art.left() + 6.0, art.top() + 6.0),
            Vec2::new(34.0, 18.0),
        );
        painter.rect_filled(
            badge,
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 235),
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "DIY",
            FontId::proportional(10.0),
            style::INK,
        );
    }

    // 信息条（#69⑥⑦）：彩蛋 > 金条高亮 > 普通黑条。
    let egg = is_soviet_flag_egg(deck);
    let gold = deck.highlighted && !egg;
    painter.rect_filled(
        meta,
        0.0,
        if egg {
            style::DECK_EGG_RED
        } else if gold {
            style::DECK_GOLD
        } else {
            style::INK
        },
    );

    if egg {
        // 苏联国旗彩蛋：只贴金锤镰★图案，无任何文字信息（#69⑦；位置 = 需求方六稿
        // 改稿 2026-12-12：高 = 条高 32%、中心 y = 条高 30%、x 距条左 9px）。
        // 纹理未就绪（解码中）仅红底占位，下一帧自然就绪——同封面灰底口径。
        let h = META_H * 0.32;
        let w = h * EGG_RATIO;
        if let Some(tex) = egg_tex {
            painter.image(
                tex.id(),
                Rect::from_min_size(
                    Pos2::new(meta.left() + 9.0, meta.top() + META_H * 0.30 - h / 2.0),
                    Vec2::new(w, h),
                ),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        return;
    }

    // 文字配色：金条 = 黑字；黑条 = 白字（#69⑥）。
    let (txt_hi, txt_lo) = if gold {
        (style::INK, style::DECK_ON_GOLD)
    } else {
        (style::ON_INK, style::DECK_ON_BLACK)
    };
    let pad = 6.0;
    // 标题、国家、数量三行中心分别为 10 / 26 / 42。星标只占标题行右端。
    let name_w = meta.width() - pad * 2.0 - if gold { 22.0 } else { 0.0 };
    let galley = elided(ui, &deck.name, style::medium_font(11.5), txt_hi, name_w);
    painter.galley(
        Pos2::new(meta.left() + pad, meta.top() + 10.0 - galley.size().y / 2.0),
        galley,
        txt_hi,
    );
    // 在浮层绘制全名，避免被相邻卡组盖住。
    if resp.hovered() {
        resp.show_tooltip_text(&deck.name);
    }
    let row_y = meta.top() + 26.0;
    let mut x = meta.left() + pad;
    // 国家行：主国图标恒保留 + 盟国图标（#45）；文本默认双名（样机口径），
    // 筛选主国后的单名条件态随 T49（nation_line 的 only_ally 参数就绪）。
    for n in [deck.main_nation, deck.ally_nation] {
        let icon_rect = Rect::from_min_size(Pos2::new(x, row_y - 7.0), Vec2::splat(14.0));
        let variant = if gold { "_k" } else { "_w" };
        if let Some(tex) = crate::widgets::nation_grid::stem_of(n, icon_dir, variant, media) {
            painter.image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        x += 16.0;
    }
    let line = nation_line(deck.main_nation, deck.ally_nation, false);
    painter.text(
        Pos2::new(x, row_y),
        Align2::LEFT_CENTER,
        line,
        FontId::proportional(10.0),
        txt_lo,
    );
    if gold {
        // 高亮★黑色加大（#69⑥，约条高 40%）；普通黑条与彩蛋不画星。
        painter.text(
            Pos2::new(meta.right() - pad, meta.top() + 10.0),
            Align2::RIGHT_CENTER,
            "★",
            FontId::proportional(20.0),
            style::INK,
        );
    }
    // n / 40（DECK_CAP_TOTAL）+ 日期（ISO8601 截日期段）。
    // 计数 galley 锚点 = 左上，按自身高回退半行与「/ 40」基线对齐。
    let count = painter.text(
        Pos2::new(meta.left() + pad, row_y + 16.0),
        Align2::LEFT_CENTER,
        deck.total_count().to_string(),
        style::medium_font(11.0),
        txt_hi,
    );
    painter.text(
        Pos2::new(count.right() + 2.0, row_y + 16.0),
        Align2::LEFT_CENTER,
        format!("/ {}", DECK_CAP_TOTAL),
        FontId::proportional(10.0),
        txt_lo,
    );
    painter.text(
        Pos2::new(meta.right() - pad, row_y + 16.0),
        Align2::RIGHT_CENTER,
        &deck.updated_at[..deck.updated_at.len().min(10)],
        FontId::proportional(9.5),
        txt_lo,
    );
}

/// 虚线新建卡（K4 修订：第一行第一列；#69⑤ 四边虚线统一深灰）。虚线 = 4 边分段线段
/// （egui 无原生 dash）。`subtitle` = 条件化副文案（筛选态三态，需求方 2026-12-12）。
fn paint_new_card(ui: &mut egui::Ui, rect: Rect, resp: &egui::Response, subtitle: &str) -> bool {
    let painter = ui.painter();
    // M-04：悬停过渡（背景白 → 淡灰 + 描边深灰 → ink，同 token 同步渐变）。
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("decks_new_hover"),
        resp.hovered(),
        style::MOTION_SMALL,
    );
    painter.rect_filled(rect, 0.0, blend(style::BG, style::SURFACE2, t));
    let color = blend(style::DIM, style::INK, t);
    dashed_rect(painter, rect.shrink(1.0), color, 6.0, 5.0);
    let cx = rect.center();
    painter.text(
        Pos2::new(cx.x, cx.y - 22.0),
        Align2::CENTER_CENTER,
        "+",
        FontId::proportional(26.0),
        color,
    );
    painter.text(
        Pos2::new(cx.x, cx.y + 4.0),
        Align2::CENTER_CENTER,
        "新建卡组",
        style::medium_font(12.0),
        style::INK,
    );
    painter.text(
        Pos2::new(cx.x, cx.y + 23.0),
        Align2::CENTER_CENTER,
        subtitle,
        FontId::proportional(10.0),
        style::MUTED,
    );
    resp.clicked()
}

/// 视图切换单钮（2026-12-16 反馈）：恒三横线；列表态黑底白线（激活）、网格态白底黑线。
/// painter 自绘——字体子集（T08）无 U+2261，epaint 缺字 panic（坑 #73）；
/// 方案 A 直角语言同源，零字体依赖。
fn view_toggle(ui: &mut egui::Ui, list: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 20.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if list { style::INK } else { style::BG });
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, if list { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    let ink = if list { style::ON_INK } else { style::INK };
    let c = rect.center();
    let arm = Stroke::new(1.0, ink);
    // 恒三横线（≡）——单钮表意「列表开关」。
    for dy in [-4.0, 0.0, 4.0] {
        pixel::line(
            p,
            [
                Pos2::new(c.x - 6.0, c.y + dy),
                Pos2::new(c.x + 6.0, c.y + dy),
            ],
            arm,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "切换视图"));
    resp.clicked()
}

/// 「上次编辑 / 继续编辑」虚线卡（决策 #84 + #87，恒第一行第二列）：版式对标新建卡——
/// 灰主国图标占「+」位（cy−16）、标题与「新建卡组」同排（cy+10）、小字与「主国+盟国」同排
/// （cy+28）。有上次编辑 = 标题「上次编辑」+ 卡组名；无 = 「继续编辑」+「暂无上次编辑」置灰。
fn paint_continue_card(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    last: Option<&Deck>,
    icon_dir: &std::path::Path,
    media: &mut kz_media::CardMedia,
) -> bool {
    let enabled = last.is_some();
    let painter = ui.painter();
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("decks_continue_hover"),
        resp.hovered() && enabled,
        style::MOTION_SMALL,
    );
    painter.rect_filled(rect, 0.0, blend(style::BG, style::SURFACE2, t));
    let color = blend(
        if enabled { style::DIM } else { style::MUTED2 },
        style::INK,
        t,
    );
    dashed_rect(painter, rect.shrink(1.0), color, 6.0, 5.0);
    let cx = rect.center();
    // 与新建卡的加号同一中线，无上次编辑时留空。
    if let Some(d) = last {
        let icon = Rect::from_center_size(Pos2::new(cx.x, cx.y - 22.0), Vec2::splat(22.0));
        if let Some(tex) =
            crate::widgets::nation_grid::stem_of(d.main_nation, icon_dir, "_k", media)
        {
            painter.image(
                tex.id(),
                icon,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                // 灰度 = 黑图标按 alpha 混合（#84「灰色主国图标」）。
                Color32::from_rgba_unmultiplied(255, 255, 255, 120),
            );
        }
    }
    painter.text(
        Pos2::new(cx.x, cx.y + 4.0),
        Align2::CENTER_CENTER,
        if enabled {
            "上次编辑"
        } else {
            "继续编辑"
        },
        style::medium_font(12.0),
        if enabled { style::INK } else { style::DIM },
    );
    let subtitle = last.map_or("暂无上次编辑", |d| d.name.as_str());
    let color = if enabled { style::MUTED } else { style::MUTED2 };
    let text = elided(
        ui,
        subtitle,
        FontId::proportional(10.0),
        color,
        rect.width() - 12.0,
    );
    if enabled && text.elided && resp.hovered() {
        resp.show_tooltip_text(subtitle);
    }
    painter.galley(cx + Vec2::new(0.0, 23.0) - text.size() / 2.0, text, color);
    if let Some(d) = last {
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("上次编辑 {}", d.name),
            )
        });
    } else {
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                false,
                "继续编辑 暂无上次编辑",
            )
        });
    }
    resp.clicked() && enabled
}

/// 选中 / 定位描边：选中 = INK 常亮；搜索定位 = INK（点击别处清除）。
fn paint_state_border(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    selected: bool,
    located: bool,
) {
    if selected || located {
        pixel::stroke_rect(
            ui.painter(),
            rect,
            Stroke::new(2.0, style::INK),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        let t = anim::toggle(
            ui.ctx(),
            Id::unique("decks_card_hover").with(resp.id),
            resp.hovered(),
            style::MOTION_SMALL,
        );
        pixel::stroke_rect(
            ui.painter(),
            rect,
            Stroke::new(1.0, blend(style::LINE, style::INK, t)),
            egui::StrokeKind::Inside,
        );
    }
}

/// 两色线性混合（悬停过渡用；sRGB 近似即可——过渡帧肉眼无 banding）。
fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// 虚线矩形：4 边各按 dash/gap 分段画线段。坐标取整（半像素对齐消 AA 稀释——
/// 上下边曾因 y 落半像素被摊薄成两行各半强度，观感「太细太淡」）+ 线宽 1.5
/// （贴五稿 t27-layout-proposal.png 虚线粗度，需求方 2026-12-12 指令）。
fn dashed_rect(p: &egui::Painter, rect: Rect, color: Color32, dash: f32, gap: f32) {
    let rect = rect.round();
    let stroke = Stroke::new(1.5, color);
    let (tl, tr, br, bl) = (
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    );
    let seg = |a: Pos2, b: Pos2| {
        let len = (b - a).length();
        let dir = (b - a) / len;
        let mut d = 0.0;
        while d < len {
            let e = (d + dash).min(len);
            p.line_segment([a + dir * d, a + dir * e], stroke);
            d = e + gap;
        }
    };
    seg(tl, tr);
    seg(tr, br);
    seg(br, bl);
    seg(bl, tl);
}

/// T47 三层置灰（中间层）：面板展开时蒙住非被点格（淡白），点击 = 收起面板返回。
/// 注册在格内容之后 = 层序在上（点击被本层吸收，下层卡不响应）。
/// 动效 = MOTION_SMALL（`veil_t`：进 180ms / 出 120ms，2026-12-15）——
/// - 有选中：画白（alpha = 178 × veil_t）并注册点击（点置灰收起面板）；
/// - 无选中但仍在淡出（veil_t > 0）：只画不注册点击（点击穿透到下层卡），
///   豁免上一次被选中的那张（`exempt_cell`）；
/// - 其余（无选中且已退完）：直接返回。
#[allow(clippy::too_many_arguments)]
fn veil_over(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    cell: usize,
    selected_cell: Option<usize>,
    veil_t: f32,
    exempt_cell: Option<usize>,
    selected: &mut Option<String>,
    panel_opened_at: &mut Option<f64>,
) {
    let is_selected = selected_cell.map(|s| cell == s).unwrap_or(false);
    if selected.is_some() {
        if is_selected {
            return;
        }
        let veil = ui.interact(rect, resp.id.with("veil"), egui::Sense::click());
        ui.painter().rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, (178.0 * veil_t) as u8),
        );
        veil.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "收起操作面板")
        });
        if veil.clicked() {
            *selected = None;
            *panel_opened_at = None;
        }
    } else if veil_t > 0.0 && exempt_cell != Some(cell) {
        ui.painter().rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, (178.0 * veil_t) as u8),
        );
    }
}

/// T47 操作面板（草图 v3）：被点卡正下方一格（126×178 贴卡宽），4 行 2 列浅灰细线
/// 分割；顺序 = 复制 / 出图 / 克隆 / 分析(T71 接通) / 封面 / 编辑 / 高亮 / 删除(红)。
/// M-12 滑动 = 面板从被点卡下缘向下抽出（clip 高 0→178，
/// 160ms）；三层 = 面板(顶) > 置灰(中) > 卡组(底)，被点卡始终可见。
#[allow(clippy::too_many_arguments)]
fn paint_action_panel(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    page: &mut DecksPage,
    decks: &[&Deck],
    data: &OfficialData,
) {
    let Some(deck_id) = page.selected.clone() else {
        return;
    };
    let t = if anim::reduce_motion(ui.ctx()) {
        // 减少动效（产品 106）：面板滑出（clip 高 0→178）直接到位。
        1.0
    } else {
        match page.panel_opened_at {
            Some(t0) => (((ui.ctx().time() - t0) as f32) / 0.16).clamp(0.0, 1.0),
            None => 1.0,
        }
    };
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    // clip 自面板顶端向下展开 = 面板从被点卡下方抽出（不越过被点卡底缘）。
    let clip = Rect::from_min_size(rect.left_top(), Vec2::new(rect.width(), rect.height() * t));
    let p = ui.painter().with_clip_rect(clip);
    p.rect_filled(rect, 0.0, style::BG);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_black_alpha(140)),
        egui::StrokeKind::Inside,
    );
    let ops: [(Option<PanelAction>, &str); 8] = [
        (Some(PanelAction::CopyCode), "复制"),
        (Some(PanelAction::ExportImage), "出图"),
        (Some(PanelAction::Clone), "克隆"),
        (Some(PanelAction::Analyze), "分析"),
        (Some(PanelAction::Cover), "封面"),
        (Some(PanelAction::Edit), "编辑"),
        (Some(PanelAction::Highlight), "高亮"),
        (Some(PanelAction::Delete), "删除"),
    ];
    // T71：8 钮全接通（「分析」= 带卡组进分析页；此前置灰占位）。
    let enabled = |a: Option<PanelAction>| a.is_some();
    let (w, h) = (rect.width(), rect.height());
    for (gi, (action, label)) in ops.iter().enumerate() {
        let sub = Rect::from_min_size(
            rect.left_top() + Vec2::new((gi % 2) as f32 * w / 2.0, (gi / 2) as f32 * h / 4.0),
            Vec2::new(w / 2.0, h / 4.0),
        );
        let on = enabled(*action);
        let color = if !on {
            style::MUTED2
        } else if *action == Some(PanelAction::Delete) {
            style::DANGER
        } else {
            style::INK
        };
        p.text(
            sub.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(11.0),
            color,
        );
        let r = ui.interact(
            sub,
            resp.id.with("op").with(gi as u64),
            egui::Sense::click(),
        );
        r.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                on,
                format!(
                    "{label} {}",
                    decks
                        .iter()
                        .find(|d| d.id == deck_id)
                        .map(|d| d.name.as_str())
                        .unwrap_or("")
                ),
            )
        });
        if on && r.clicked() {
            if let Some(action) = action {
                page.panel_request = Some((deck_id.clone(), *action));
            }
        }
    }
    // 浅灰细线分割（草图 v3）：中央竖线 + 3 条横线（hair 黑 16%）。
    let hair = Stroke::new(1.0, style::HAIR);
    let cx = rect.center().x;
    p.line_segment(
        [Pos2::new(cx, rect.top()), Pos2::new(cx, rect.bottom())],
        hair,
    );
    for r_i in 1..4 {
        let y = rect.top() + h / 4.0 * r_i as f32;
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            hair,
        );
    }
    let _ = data;
}

/// 列表视图第一格「新建卡组」（拍板 20 / #104 批注落点）：网格虚线卡（[paint_new_card]）
/// 的列表形态——行为同款（悬停过渡 / 点击上报），形态只留居中文本（行高 28 无副文案
/// 无「+」无虚线框）。
fn paint_list_new_card(ui: &mut egui::Ui, rect: Rect, resp: &egui::Response) -> bool {
    let painter = ui.painter();
    // M-04：悬停过渡（背景白 → 淡灰 + 文本暗灰 → ink，同网格虚线卡 token 同步渐变）。
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("decks_list_new_hover"),
        resp.hovered(),
        style::MOTION_SMALL,
    );
    painter.rect_filled(rect, 0.0, blend(style::BG, style::SURFACE2, t));
    // hair 分隔与列表条目同款（右线 + 底线）——行格结构，随占位格保留。
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    // 文本恒 INK = 网格虚线卡标题同色（那边的「+」/虚线框的 blend(DIM, INK, t) 因
    // blend 只取 RGB 丢 alpha，静置渲染同样是黑——快照已固化的现行观感，此处直取同值）。
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "新建卡组",
        style::medium_font(11.0),
        style::INK,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "新建卡组"));
    resp.clicked()
}

/// 列表视图第二格「继续编辑」（拍板 20）：[paint_continue_card] 的列表形态——文案
/// 两态同款（有上次编辑 = 「上次编辑 + 卡组名」；无 = 「继续编辑」置灰不可点），
/// 只留居中文本（无灰图标无副文案行）。返回 true = 已点击且可用。
fn paint_list_continue_card(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    last: Option<&Deck>,
) -> bool {
    let enabled = last.is_some();
    let painter = ui.painter();
    // 置灰 = 不可点：悬停过渡与背景渐变都只在可用态发生（网格虚线卡同款闸法）。
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("decks_list_continue_hover"),
        resp.hovered() && enabled,
        style::MOTION_SMALL,
    );
    painter.rect_filled(rect, 0.0, blend(style::BG, style::SURFACE2, t));
    // hair 分隔与列表条目同款（右线 + 底线）——行格结构，随占位格保留。
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    let label = match last {
        Some(d) => format!("上次编辑 {}", d.name),
        None => "继续编辑".to_owned(),
    };
    let color = if enabled { style::INK } else { style::DIM };
    // 超宽省略（网格卡组名副文案同款 elided + hover 全名浮层）。
    let text = elided(
        ui,
        &label,
        style::medium_font(11.0),
        color,
        rect.width() - 12.0,
    );
    if enabled && text.elided && resp.hovered() {
        resp.show_tooltip_text(&label);
    }
    let center = rect.center();
    painter.galley(center - text.size() / 2.0, text, color);
    // 无障碍名与网格第二格一致（读屏 / kittest 同一查询入口）。
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            enabled,
            if enabled {
                label.clone()
            } else {
                "继续编辑 暂无上次编辑".to_owned()
            },
        )
    });
    resp.clicked() && enabled
}

/// 列表条目（T47 / 草图 G3）：序号 / 主国 / 盟国 / 名称（国名前无方框）；官方卡组
/// 数量不合法 = 序号位红「！」（不占号）；hover「！」整行居中替换为具体原因。
/// 仅 cell ≥ 2（前两格 = 入口格，见 [paint_list_new_card] / [paint_list_continue_card]）。
#[allow(clippy::too_many_arguments)]
fn paint_list_item(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    cell: usize,
    decks: &[&Deck],
    data: &OfficialData,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, style::BG);
    // hair 分隔（右缘最后一列由外框统一，条目恒画右线 + 底线）。
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
    let d = &decks[cell - 2];
    // 数量类违规（官方卡组）：总张数超 39 / 盟国超 12 / 同名超上限。
    let bad_reason = if d.mode == kz_core::MODE_OFFICIAL {
        kz_core::deck::validate_deck(d, data).into_iter().find(|v| {
            matches!(
                v,
                kz_core::deck::Violation::CopyCap { .. }
                    | kz_core::deck::Violation::MainCap { .. }
                    | kz_core::deck::Violation::AllyCap { .. }
            )
        })
    } else {
        None
    };
    if let (true, Some(v)) = (resp.hovered(), bad_reason.as_ref()) {
        // hover「！」：整行信息居中替换为具体原因（草图 v3 G3）。
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("卡组不合法：{v}"),
            FontId::proportional(11.0),
            style::DANGER,
        );
        return;
    }
    let (seq_no, no_color) = if bad_reason.is_some() {
        ("！".to_owned(), style::DANGER)
    } else {
        ((cell - 1).to_string(), style::DIM)
    };
    painter.text(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        Align2::CENTER_CENTER,
        seq_no,
        FontId::proportional(11.0),
        no_color,
    );
    let mn = rect.left() + 32.0;
    painter.text(
        Pos2::new(mn, rect.center().y),
        Align2::LEFT_CENTER,
        kz_core::deck::nation_line(d.main_nation, d.main_nation, true),
        FontId::proportional(11.0),
        style::MUTED2,
    );
    painter.text(
        Pos2::new(mn + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        kz_core::deck::nation_line(d.ally_nation, d.ally_nation, true),
        FontId::proportional(11.0),
        style::MUTED2,
    );
    painter.text(
        Pos2::new(mn + 96.0, rect.center().y),
        Align2::LEFT_CENTER,
        &d.name,
        FontId::proportional(11.0),
        style::INK,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("卡组 {}", d.name),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 封面区与信息条左右严格同边、接缝落物理像素行（需求方 2026-12-15 实机反馈
    /// 「图与底栏没对齐」的防复发线）：任意缩放、小数起点下四条边都是整物理像素。
    #[test]
    fn cover_and_meta_share_left_right_edges() {
        for ppp in [1.0, 1.1, 1.25, 1.3, 1.5, 1.75, 2.0, 2.5] {
            // 小数起点 / 小数尺寸 = 窗口自适应算出的卡格实况。
            for (x, y, w, h) in [
                (120.37, 74.12, 112.83, 158.67),
                (300.0, 200.0, 126.0, 177.2),
            ] {
                let rect =
                    pixel::snap_rect(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)), ppp);
                let (art, meta) = card_rects(rect, ppp);
                assert_eq!(art.left(), meta.left(), "ppp={ppp}");
                assert_eq!(art.right(), meta.right(), "ppp={ppp}");
                assert_eq!(art.bottom(), meta.top(), "ppp={ppp}：接缝同一行");
                assert_eq!((art.top(), meta.bottom()), (rect.top(), rect.bottom()));
                for v in [
                    art.left(),
                    art.right(),
                    art.top(),
                    art.bottom(),
                    meta.left(),
                    meta.right(),
                    meta.bottom(),
                ] {
                    let px = v * ppp;
                    assert!(
                        (px - px.round()).abs() < 1e-3,
                        "ppp={ppp}：{v} → {px} 不在物理像素上"
                    );
                }
                // 信息条高 ≈ META_H（取整误差 < 1 物理像素）。
                assert!((meta.height() - META_H).abs() < 1.0 / ppp);
            }
        }
    }
}
