//! 数据分析页 · 中栏参数面板（T68 填充）+ 左栏卡组列表（T67）。
//! 全部尺寸/配色取样机交互源 redesign/src（坑 #30 禁 PNG 目测）：
//! - 中栏 = `.aw-m`（内距 20/24/24）+ `.kz-ag` 分节（节距 28、题行编号+标题），
//!   分节可折叠（产品 3.8「分节可折叠」）；五节内容（A3–A8）：
//!   引导行 `.kz-guide`（「怎么调参数 · 展开」）、节 1 模型输入（grid2 两列）、
//!   节 2 起手与调度（先手/后手 `.kz-seg` + 参数字段 + 调度策略三选一）、
//!   节 3 目标牌（`.kz-trow` 缩略图 30 高 + 名称·兵种 + y / c 小输入 + ×，行高
//!   44、hair 底线，题行右上角「N 种」角标）、节 4 检索与路线、节 5 KPI 概览
//!   （`.kz-klist` 28 条单列，dt dim 左、数值右对齐、min-height 28 hair 底线；
//!   数值 = [`super::AnalysisPage::kpi_value`]，T69 起 compute 实值）。
//!   节内字段记号以 `卡牌的概率与期望/计算公式/变量说明.md` 为准（样机字段名
//!   是占位假名，出入见 T68 验收文档偏差清单）；
//! - 左栏 = `.aw-l`（内距 20/20/24/--m=32，行 `.ar` 高 34 间距 2、选中黑底、
//!   底部「选择其他卡组」黑底长钮 `.aw-b`）；对照 A1/A2。
//!
//! 参数模型 = kz-core `ComputeParams`（T65）；面板**内存装配**
//! （[`AnalysisPage::to_compute_params`] / [`AnalysisPage::to_deck_spec`]），
//! per-deck 落库随 T71。产品 79 的「带入」= 点目标牌行重读卡组张数到 y。
//! 数值控件 = [`crate::widgets::num_field`]（滑杆 + 输入框 + ± 步进，两位小数、
//! 越界夹取）。滚动复用 [`crate::widgets::browse::scroll_region`]（坑 #29）。

use kz_core::{Deck, HandSide, OfficialData, Strategy};
use kz_media::CardMedia;

use crate::style;
use crate::widgets::{browse, num_field};

use super::{persist::SavedTarget, AnalysisPage, SavedState};

/// 中栏宽（A.css `.tool.aw` 380px）。
const AW_M_W: f32 = 380.0;
/// 卡组行高（A.css `.ar` height:34px）。
const ROW_H: f32 = 34.0;
/// 卡组行间距（A.css `.ar` margin-bottom:2px）。
const ROW_GAP: f32 = 2.0;
/// 黑底钮高（A.css `.btn` height:28px）。
const BTN_H: f32 = 28.0;
/// 分节距（A.css `.kz-ag` margin-bottom:28px）。
const SECTION_GAP: f32 = 28.0;
/// 分节题行高（h3 一行 12px 字的高度余量）。
const SECTION_TITLE_H: f32 = 20.0;
/// 分节题与内容的距（A.css `.kz-ag .kz-grid2` margin-top:12px）。
const SECTION_BODY_GAP: f32 = 12.0;
/// 中栏参数分节（A4–A8 五节题 = 样机 `F.anParams`）。
const SECTIONS: [&str; 5] = ["模型输入", "起手与调度", "目标牌", "检索与路线", "KPI 概览"];
pub(super) const SECTION_N: usize = SECTIONS.len();
/// grid2 两列列距 / 行距（A.css `.kz-grid2{gap:10px 16px}`）。
const GRID2_COL_GAP: f32 = 16.0;
const GRID2_ROW_GAP: f32 = 10.0;
/// grid2 单元高（标签 ≈17 + 下距 4 + 控件 28，留 1px 余量）。
const CELL_H: f32 = 50.0;
/// 目标牌行高（A.css `.kz-trow{height:44px}`）与行距（margin-top:8px）。
const TROW_H: f32 = 44.0;
const TROW_GAP: f32 = 8.0;
/// 目标牌缩略图高（A.css `.kz-trow img{height:30px}`）；宽按卡图 229×322 比例。
const THUMB_H: f32 = 30.0;
const THUMB_W: f32 = 30.0 * 229.0 / 322.0;
/// 目标牌 y / c 小输入（A.css `.kz-trow input{width:30px;height:24px}`）。
const TIN_W: f32 = 30.0;
const TIN_H: f32 = 24.0;
/// KPI 概览行高（A.css `.kz-klist>div{min-height:28px}`）。
const KPI_ROW_H: f32 = 28.0;
/// 引导行下距（A.css `.kz-guide{margin-bottom:20px}`）。
const GUIDE_GAP: f32 = 20.0;
/// 路线组上距（A.css `.kz-route{margin-top:14px}`）。
const ROUTE_GAP: f32 = 14.0;

/// KPI 概览 28 条（任务卡「KPI 概览（28 条单列）」；行集 = 旧库
/// analysis.js `kpiRows()` 基础五组平铺：核心 7 + 分布与分位 6 + 效率与成本 6 +
/// 离散度 2 + 边际与对比 7；检索 / 路线两组为启用后的附加项不计）。
/// (名称, 记号) 记号以变量说明.md 为准；数值 = [`super::AnalysisPage::kpi_value`]
/// 按 compute 输出填充（T69）。pub 供结构断言测试（tests/analysis_page.rs）逐行核对。
pub const KPI_ROWS: [(&str, &str); 28] = [
    // 核心
    ("关键回合达标率", "S_t*"),
    ("当前回合达标率", "S_t"),
    ("期望完成回合", "E[D]"),
    ("未达标率", "1−S_t*"),
    ("分位回合", "t_q"),
    ("尾部条件期望", "CTE_q"),
    ("无调度自然达标率", "S_nat"),
    // 分布与分位
    ("达标过半回合", "t50"),
    ("70% 达标回合", "t70"),
    ("90% 达标回合", "t90"),
    ("恰好达标峰值回合", "argmax f_t"),
    ("条件风险率（t* 处）", "h_t*"),
    ("最晚可完成回合", "Z_D"),
    // 效率与成本
    ("抽牌效率", "η_D"),
    ("归一化抽牌效率", "η_Z*"),
    ("净过滤成本", "C_b"),
    ("物理过滤成本", "C_b^phys"),
    ("物理期望回合", "E[Z_phys]"),
    ("调度弃牌数", "E[d]"),
    // 离散度
    ("回合标准差", "σ_D"),
    ("离散系数", "CV_D"),
    // 边际与对比
    ("先后手期望差（先−后）", "ΔE[D]"),
    ("最优换牌收益", "ΔE[D]"),
    ("压缩 1 张非目标", "ΔE[D]"),
    ("最大瓶颈", "β_max"),
    ("旧策略期望差", "G_old"),
    ("目标占比", "Y/M"),
    ("起手最概形概率", "max A_k"),
];

/// 引导文案（A3「怎么调参数 · 展开」展开后；旧库 GUIDE_TEXT 速览版）。
const GUIDE_LINES: [&str; 4] = [
    "导入卡组后点目标牌，y 自动带出（卡组内张数），c 是调度打算留的张数。",
    "t* 是你关心的回合；所有「达标率」都指到 t* 为止拿到手的概率。",
    "k / b 是过牌速度（默认 1 / 0）；检索 t_s 与多路线按需开启。",
    "图表竖线永远在 t*；参数改完重新计算即更新读数。",
];

/// 面板内存参数（字段集 = `kz_core::ComputeParams` 的可编辑面；缺省值 =
/// compute.rs 钳制缺省）。样机字段名是占位假名（换牌策略 y 等），记号以
/// 变量说明.md 为准——出入记录在 T68 验收文档。
#[derive(Debug, Clone)]
pub struct PanelParams {
    /// 卡组总数 M（1–60；缺省随卡组 = totalWithHq）。
    pub m: u32,
    /// 先手起手 x_s（1–10）。
    pub x_s: u32,
    /// 后手起手 h_s（1–10）。
    pub h_s: u32,
    /// 每回合抽牌 k（1–10）。
    pub k: u32,
    /// 调度后额外抽 b（0–30）。
    pub b: u32,
    /// 分位点 q（0.01–0.99，两位小数）。
    pub q: f64,
    /// 关键回合 t*（1–30）。
    pub tstar: u32,
    /// 回合游标 t（1–30）。
    pub cursor: u32,
    /// 窗口起 t1（1–30）。
    pub t1: u32,
    /// 窗口止 t2（1–30）。
    pub t2: u32,
    /// 调度策略 π（缺省新）。
    pub strategy: Strategy,
    /// 主口径先后手（缺省先手；两手恒全算，只影响主口径读数）。
    pub primary: HandSide,
    /// 启用检索（F35）。
    pub retrieval_enabled: bool,
    /// 检索回合 t_s（1–30，缺省 3）。
    pub ts: u32,
    /// 检索种类 j（目标下标，缺省 0）。
    pub j: usize,
    /// 启用多路线（F36）。
    pub routes_enabled: bool,
    /// 路线配额（每条 = 各目标种的 c 向量；硬上限 6）。
    pub routes: Vec<Vec<u32>>,
}

impl Default for PanelParams {
    fn default() -> Self {
        Self {
            m: 39,
            x_s: 4,
            h_s: 5,
            k: 1,
            b: 0,
            q: 0.9,
            tstar: 4,
            cursor: 1,
            t1: 2,
            t2: 5,
            strategy: Strategy::New,
            primary: HandSide::First,
            retrieval_enabled: false,
            ts: 3,
            j: 0,
            routes_enabled: false,
            routes: Vec::new(),
        }
    }
}

/// 目标牌行（节 3；样机 `.kz-trow`）。y / c 可编辑（越界夹取），× 移除，
/// 点行 = 产品 79「带入」：y 重读卡组张数并置为主口径目标。
#[derive(Debug, Clone)]
pub struct PanelTarget {
    /// 卡码（deck.cards 键；带入时按码重读张数）。
    pub code: String,
    /// 官方卡 id（缩略图来源；码解析不到时 None）。
    pub card_id: Option<String>,
    /// 展示名（官方卡名；解析不到 = 码）。
    pub name: String,
    /// 兵种（行内灰字；样机 `.kz-trow>span i`）。
    pub type_name: String,
    /// 卡图相对路径（kz-media）。
    pub image_rel: String,
    /// 卡组内张数 y（1–40）。
    pub y: u32,
    /// 阈值 c（0–99 原始值；引擎按 [1, y] 钳制并写 warnings）。
    pub c: u32,
}

impl AnalysisPage {
    /// 参数播种 / 恢复（T71）：选中卡组变化（含首帧、「数据分析」带卡组进）时——
    /// - user.db 有存档（`analysis_states`）→ 恢复参数面（目标码不在卡表的
    ///   stale 行剔除），目标牌置第一张（产品 75「自动点第一张目标牌」的落点之一；
    ///   无存档入口同样走默认播种置第一张）；
    /// - 无存档 → 参数缺省 + 目标牌 = 卡表前两码（BTreeMap 升序；样机 2 行形态）。
    ///   y = 卡组内张数（产品 79「y 自动带出」），c 缺省 1。
    ///
    /// 播种 / 恢复完成即记 [`super::AnalysisPage::last_saved_sig`] = 当前签名：
    /// 默认态不写库（磁盘最小），改了参数防抖后才落（产品 81 最小满足）。
    pub(super) fn ensure_seeded(
        &mut self,
        decks: &[Deck],
        data: &OfficialData,
        diy: &[kz_core::DiyCard],
        store: Option<&kz_store::Store>,
    ) {
        let sel = self.selected.clone();
        if self.seeded_for.as_deref() == sel.as_deref() {
            return;
        }
        let Some(deck) = decks.iter().find(|d| Some(&d.id) == sel.as_ref()) else {
            return;
        };
        // 有存档（`analysis_states` 行）→ 恢复；无 → 默认播种。换卡组 / 重开进页
        // 同一条路（产品 81「每个卡组的参数保存，重开恢复」）。
        let saved = store.and_then(|s| s.analysis_state_get(&deck.id).ok().flatten());
        if let Some(state) = saved.as_deref().and_then(SavedState::parse) {
            // 恢复（产品 81 前半）：写回字段即可——签名 diff 下帧自动后台重算
            // （T70 交接口径；运行态 in_flight/result 等从不落库）。
            self.params = state.params.to_panel();
            self.targets = state
                .targets
                .iter()
                .filter_map(|t| {
                    // 码不在卡表（卡组改过）= stale 行剔除；y/c 钳回控件域。
                    (deck.card_count(&t.card_id) > 0)
                        .then(|| restore_target(t, data, diy))
                        .flatten()
                })
                .collect();
            self.routes_n = state.routes_n.clamp(1, 6);
            self.resync_routes();
        } else {
            self.params = PanelParams::default();
            // M 缺省随卡组（totalWithHq 口径 = 卡表张数 + 总部 1 张）。
            self.params.m = u32::from(deck.total_count()) + 1;
            self.targets.clear();
            for (code, &n) in deck.cards.iter().take(2) {
                let Some(rc) = resolve_deck_card(code, data, diy) else {
                    continue;
                };
                self.targets.push(rc.target(code, u32::from(n), 1));
            }
            self.active_target = (!self.targets.is_empty()).then_some(0);
            self.routes_n = 1;
            // 首条路线配额缺省 = 各目标当前 c（一条「主线」）。
            self.params.routes = vec![self.targets.iter().map(|t| t.c).collect()];
        }
        // 目标牌置第一张（产品 75）：主口径 = 首行（默认播种 / 恢复 / 恢复后全被
        // 剔除三种情形统一）。
        self.active_target = (!self.targets.is_empty()).then_some(0);
        self.seeded_for = sel;
        self.last_saved_sig = Some(self.compute_sig(u32::from(deck.total_count()) + 1));
        self.save_due = None;
    }

    /// 路线形状同步：条数 = [`Self::routes_n`]，每条长度 = 目标种数（缺省补 0）。
    /// 提交计算前先同步（mod.rs `show`）：routes 在签名里，渲染侧才 resync 会
    /// 慢一帧 → 签名连跳、多提交一份重任务（T70 实测坑）。
    pub(super) fn resync_routes(&mut self) {
        let n = self.targets.len();
        self.params.routes = (0..self.routes_n as usize)
            .map(|r| {
                let mut v = self.params.routes.get(r).cloned().unwrap_or_default();
                v.resize(n, 0);
                v
            })
            .collect();
    }

    /// 移除目标牌（行内 ×）：主口径下标回收 + j 钳制 + 路线形状同步。
    fn remove_target(&mut self, i: usize) {
        self.targets.remove(i);
        let n = self.targets.len();
        // 路线和检索下标按目标顺序存储，删除中间行时也要移除对应列。
        for route in &mut self.params.routes {
            if i < route.len() {
                route.remove(i);
            }
        }
        let shift = |idx: usize| (idx - usize::from(idx > i)).min(n.saturating_sub(1));
        self.active_target = self.active_target.filter(|_| n > 0).map(shift);
        self.params.j = shift(self.params.j);
        self.resync_routes();
    }

    /// 内存装配：引擎参数包（T70 后台计算直取；`deck_m_default` = 卡组缺省 M，
    /// 面板 M 与之一致时传 None 保持「跟卡组」语义）。
    pub fn to_compute_params(&self, deck_m_default: u32) -> kz_core::ComputeParams {
        kz_core::ComputeParams {
            m: (self.params.m != deck_m_default).then_some(self.params.m),
            x_s: Some(self.params.x_s),
            h_s: Some(self.params.h_s),
            k: Some(self.params.k),
            b: Some(self.params.b),
            q: Some(self.params.q),
            tstar: Some(self.params.tstar),
            cursor: Some(self.params.cursor),
            t1: Some(self.params.t1),
            t2: Some(self.params.t2),
            strategy: Some(self.params.strategy),
            primary: Some(self.params.primary),
            retrieval_enabled: self.params.retrieval_enabled,
            ts: Some(self.params.ts),
            j: Some(self.params.j as u32),
            routes_enabled: self.params.routes_enabled,
            routes: self.params.routes.clone(),
        }
    }

    /// 内存装配：牌组解析包（目标 y 与原始 c 按面板当前值）。
    pub fn to_deck_spec(&self, deck_m_default: u32) -> kz_core::analysis::DeckSpec {
        kz_core::analysis::DeckSpec {
            m_default: deck_m_default,
            targets: self
                .targets
                .iter()
                .map(|t| kz_core::analysis::TargetSpec {
                    label: t.name.clone(),
                    y: t.y,
                    raw_c: t.c,
                })
                .collect(),
        }
    }

    /// 左栏（A1/A2）：卡组列表 + 底部「清空导入」（T71，产品 81）+「选择其他卡组」
    /// 黑底长钮。样机 10 只有「选择其他卡组」一钮——「清空导入」按产品 81 要求补在
    /// 其上方（次要描边样式，与主钮区分；偏差见 T71 验收文档）。
    pub(super) fn deck_list_panel(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
        diy: &[kz_core::DiyCard],
        mut store: Option<&mut kz_store::Store>,
    ) {
        let (side_w, _) = browse::side_layout(ui.available_width());
        egui::Panel::left("kz_analysis_decks")
            .size_range(side_w..=side_w)
            .resizable(false)
            .show(ui, |ui| {
                // `.aw-l` padding:20px 20px 24px var(--m)（左 32）。
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 32,
                        right: 20,
                        top: 20,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        let deck = decks.iter().find(|d| self.selected.as_ref() == Some(&d.id));
                        if let Some(deck) = deck.filter(|_| self.cards_scroll.is_some()) {
                            if ui
                                .add_sized(
                                    [ui.available_width(), BTN_H],
                                    egui::Button::new("返回卡组列表"),
                                )
                                .clicked()
                            {
                                self.cards_scroll = None;
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&deck.name).font(style::label_strong()),
                                )
                                .truncate(),
                            );
                            ui.label(
                                egui::RichText::new("点击卡牌添加或移除目标")
                                    .font(style::label_small())
                                    .color(style::DIM),
                            );
                            ui.add_space(6.0);
                        }
                        // 两钮（清空导入 + 选择其他卡组）+ 8px 钮距。
                        let btn_zone = 12.0 + BTN_H + 8.0 + BTN_H;
                        let mut list_rect = ui.available_rect_before_wrap();
                        list_rect.max.y -= btn_zone;
                        let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
                        let mut scroll = self.cards_scroll.unwrap_or(self.list_scroll);
                        let picking = self.cards_scroll.is_some();
                        let mut enter = None;
                        browse::scroll_region(
                            &mut list_ui,
                            egui::Id::unique(("scroll", "analysis_decks", picking)),
                            &mut scroll,
                            false,
                            false,
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                if let Some(deck) = deck.filter(|_| picking) {
                                    self.card_list(ui, deck, data, diy);
                                } else {
                                    for d in decks {
                                        let count = format!(
                                            "{} / {}",
                                            d.total_count(),
                                            kz_core::deck::DECK_CAP_TOTAL
                                        );
                                        if list_row(
                                            ui,
                                            &d.name,
                                            count,
                                            self.selected.as_ref() == Some(&d.id),
                                            "卡组",
                                        ) {
                                            enter = Some(d);
                                        }
                                    }
                                }
                            },
                        );
                        if picking {
                            self.cards_scroll = Some(scroll);
                        } else {
                            self.list_scroll = scroll;
                        }
                        if let Some(d) = enter {
                            // 切组前立即保存，避免快速返回时丢失刚选的目标。
                            if let (Some(old), Some(store)) = (deck, store.as_deref_mut()) {
                                if old.id != d.id {
                                    let sig = self.compute_sig(u32::from(old.total_count()) + 1);
                                    self.save_due = Some(ui.ctx().time());
                                    self.flush_save(store, ui.ctx().time(), sig);
                                }
                            }
                            self.enter_with_deck(&d.id);
                            ui.ctx().request_repaint();
                        }
                        // new_child 不推进父游标——补一块等高占位把游标推过列表区，
                        // 按钮才钉在底（`.aw-list{flex:1}` 后接 `.aw-b`）。
                        ui.allocate_exact_size(
                            egui::Vec2::new(list_rect.width(), list_rect.height()),
                            egui::Sense::hover(),
                        );
                        ui.add_space(12.0);
                        // 「清空导入」（T71，产品 81 后半）：删该卡组参数行 + 回空态
                        // （整区 T67 空态入口；重进 = 「数据分析」重新带卡组）。
                        let clear_btn = egui::Button::new(
                            egui::RichText::new("清空导入")
                                .font(style::label_strong())
                                .color(style::INK),
                        )
                        .fill(style::BG)
                        .stroke(egui::Stroke::new(1.0, style::HAIR))
                        .corner_radius(0.0);
                        if ui
                            .add_sized([ui.available_width(), BTN_H], clear_btn)
                            .clicked()
                        {
                            self.clear_import(store);
                        }
                        ui.add_space(8.0);
                        let btn = egui::Button::new(
                            egui::RichText::new("选择其他卡组")
                                .font(style::label_strong())
                                .color(style::ON_INK),
                        )
                        .fill(style::INK)
                        .corner_radius(0.0);
                        // A2「黑底长按钮」：通栏宽。
                        if ui.add_sized([ui.available_width(), BTN_H], btn).clicked() {
                            // 点击跳卡组库（在那里选卡组再「数据分析」进来——真实
                            // 带卡组链路 T71 已通）。
                            self.requested_page = Some(crate::pages::Page::Decks);
                        }
                    });
            });
    }

    fn card_list(
        &mut self,
        ui: &mut egui::Ui,
        deck: &Deck,
        data: &OfficialData,
        diy: &[kz_core::DiyCard],
    ) {
        if deck.cards.is_empty() {
            ui.label("卡组为空");
        }
        for (code, &count) in &deck.cards {
            let selected = self.targets.iter().position(|t| t.code == *code);
            let card = resolve_deck_card(code, data, diy);
            let Some(card) = card else {
                ui.add_enabled(
                    false,
                    egui::Label::new(format!("{code} ×{count}")).truncate(),
                );
                continue;
            };
            if list_row(
                ui,
                card.name,
                format!("×{count}"),
                selected.is_some(),
                "组内卡牌",
            ) {
                if let Some(i) = selected {
                    self.remove_target(i);
                } else {
                    self.active_target = Some(self.targets.len());
                    self.targets.push(card.target(code, u32::from(count), 1));
                    self.resync_routes();
                    self.open[2] = true;
                }
                ui.ctx().request_repaint();
            }
        }
    }

    /// 中栏（A3–A8，T68 填内容）：引导行 + 五节（题行可折叠 + 节内字段）。
    pub(super) fn params_panel(
        &mut self,
        ui: &mut egui::Ui,
        deck: Option<&Deck>,
        media: &mut CardMedia,
    ) {
        egui::Panel::left("kz_analysis_params")
            .exact_size(AW_M_W)
            .resizable(false)
            .show(ui, |ui| {
                // `.aw-m` padding:20px 24px 24px。
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 20,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        // 滚动偏移取局部（节内容走 self 方法调用，整借 self；
                        // 与 scroll 的 &mut 字段借冲突——T67 字段级捕获不适用）。
                        let mut scroll = self.params_scroll;
                        browse::scroll_region(
                            ui,
                            egui::Id::unique(("scroll", "analysis_params")),
                            &mut scroll,
                            false,
                            false,
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                // A3 引导行（`.kz-guide`：左对齐文本钮，下距 20px）。
                                guide_row(ui, &mut self.guide_open);
                                for (i, title) in SECTIONS.iter().enumerate() {
                                    // 节 3 题行右上角角标「N 种」（样机 `.kz-badge`）。
                                    let badge =
                                        (i == 2).then(|| format!("{} 种", self.targets.len()));
                                    section_title(ui, &mut self.open, i, title, badge.as_deref());
                                    if self.open[i] {
                                        ui.add_space(SECTION_BODY_GAP);
                                        match i {
                                            0 => self.section_inputs(ui),
                                            1 => self.section_hands(ui),
                                            2 => self.section_targets(ui, deck, media),
                                            3 => self.section_routes(ui),
                                            _ => self.section_kpis(ui),
                                        }
                                    }
                                    ui.add_space(SECTION_GAP);
                                }
                            },
                        );
                        self.params_scroll = scroll;
                    });
            });
    }

    /// 节 1 模型输入（A4）：M 可编辑；n / Y / T_c 派生只读；时间轴参数
    /// （t* / t / t1 / t2 / q）样机无落点，按「不丢参数」并入本节（偏差留审）。
    fn section_inputs(&mut self, ui: &mut egui::Ui) {
        let col_w = grid2_col_w(ui);
        let mut m = f64::from(self.params.m);
        // 行 1：卡组总数（M）｜目标种类（n，只读派生）
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::NumField::new(&mut m, "an_m", "卡组总数（M）")
                    .range(1.0, 60.0)
                    .step(1.0)
                    .decimals(0)
                    .show(ui);
            },
            |ui| {
                readonly_cell(ui, "目标种类（n）", &self.targets.len().to_string());
            },
        );
        self.params.m = m.round().clamp(1.0, 60.0) as u32;
        // 行 2：目标张数（Y，只读）｜最晚牌位（T_c，只读公式）
        let y_total: u32 = self.targets.iter().map(|t| t.y).sum();
        // 变量说明：T_c = max_{i:cᵢ>0}(M − yᵢ + cᵢ)（最晚需要看到的牌位）。
        let t_c = self
            .targets
            .iter()
            .filter(|t| t.c > 0)
            .map(|t| i64::from(self.params.m) - i64::from(t.y) + i64::from(t.c))
            .max()
            .unwrap_or_else(|| i64::from(self.params.m));
        grid2_row(
            ui,
            col_w,
            |ui| {
                readonly_cell(ui, "目标张数（Y）", &y_total.to_string());
            },
            |ui| {
                readonly_cell(ui, "最晚牌位（T_c）", &t_c.to_string());
            },
        );
        // 行 3：关键回合（t*）｜回合游标（t）
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(
                    ui,
                    "an_tstar",
                    "关键回合（t*）",
                    &mut self.params.tstar,
                    1,
                    30,
                );
            },
            |ui| {
                num_field::u32_field(
                    ui,
                    "an_cursor",
                    "回合游标（t）",
                    &mut self.params.cursor,
                    1,
                    30,
                );
            },
        );
        // 行 4：窗口起（t1）｜窗口止（t2）
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(ui, "an_t1", "窗口起（t1）", &mut self.params.t1, 1, 30);
            },
            |ui| {
                num_field::u32_field(ui, "an_t2", "窗口止（t2）", &mut self.params.t2, 1, 30);
            },
        );
        // 行 5：分位点（q，两位小数）｜（右侧留空）
        grid2_row(
            ui,
            col_w,
            |ui| {
                let mut q = self.params.q;
                num_field::NumField::new(&mut q, "an_q", "分位点（q）")
                    .range(0.01, 0.99)
                    .step(0.01)
                    .decimals(2)
                    .show(ui);
                self.params.q = q;
            },
            |ui| {
                // 单数行右侧留空。
                ui.allocate_exact_size(
                    egui::Vec2::new(ui.available_width(), CELL_H),
                    egui::Sense::hover(),
                );
            },
        );
        // warnings（节 1 底部灰字，T68 交接 #3）：引擎最近一次产出的钳制 /
        // 自检提示原样列出；「目标种类较多」分级行除外——那条按当前目标数
        // 即时显示在节 3 底部（产品 80 分级提示），不在此重复。
        let warns: Vec<&str> = self
            .result
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|o| {
                o.warnings
                    .iter()
                    .map(String::as_str)
                    .filter(|w| !w.starts_with("目标种类较多"))
                    .collect()
            })
            .unwrap_or_default();
        for w in warns {
            // 内置字体缺少「抬」，只替换界面文案，保留计算结果的原始警告。
            hint_line(ui, &w.replace("抬升", "提高"));
        }
    }

    /// 节 2 起手与调度（A5）：先手 / 后手分段（产品 3.8 先后手切换）+ 起手 /
    /// 过牌参数 + 调度策略三选一。样机字段名（换牌策略 y / 刷新手牌 c）为占位
    /// 假名，按变量说明记号重排（偏差留审）。
    fn section_hands(&mut self, ui: &mut egui::Ui) {
        let col_w = grid2_col_w(ui);
        // 先手 / 后手分段（`.kz-ag .kz-seg{margin:12px 0}`）。
        ui.add_space(12.0);
        let mut side = match self.params.primary {
            HandSide::First => 0,
            HandSide::Second => 1,
        };
        seg(ui, "先后手", &["先手", "后手"], &mut side);
        self.params.primary = if side == 0 {
            HandSide::First
        } else {
            HandSide::Second
        };
        ui.add_space(12.0);
        // 行：先手起手（x_s）｜后手起手（h_s）
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(ui, "an_xs", "先手起手（x_s）", &mut self.params.x_s, 1, 10);
            },
            |ui| {
                num_field::u32_field(ui, "an_hs", "后手起手（h_s）", &mut self.params.h_s, 1, 10);
            },
        );
        // 行：每回合抽牌（k）｜调度后额外抽（b）
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(ui, "an_k", "每回合抽牌（k）", &mut self.params.k, 1, 10);
            },
            |ui| {
                num_field::u32_field(ui, "an_b", "调度后额外抽（b）", &mut self.params.b, 0, 30);
            },
        );
        // 调度策略三选一（变量说明 π ∈ none / old / new）。
        let mut st = match self.params.strategy {
            Strategy::None => 0,
            Strategy::Old => 1,
            Strategy::New => 2,
        };
        seg(ui, "调度策略", &["不调度", "旧", "新"], &mut st);
        self.params.strategy = match st {
            0 => Strategy::None,
            1 => Strategy::Old,
            _ => Strategy::New,
        };
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("旧 = 目标全留 · 新 = 每种留到 c（当前）")
                .font(style::label_small())
                .color(style::DIM),
        );
    }

    /// 节 3 目标牌（A6）：每行 缩略图 + 名称·兵种 + y / c 小输入 + ×。
    /// 点行 = 产品 79「带入」：y 重读卡组张数 + 置主口径目标（重算 = 页级
    /// 参数签名 diff → 自动触发，见 mod.rs `sync_compute`）。
    fn section_targets(&mut self, ui: &mut egui::Ui, deck: Option<&Deck>, media: &mut CardMedia) {
        if self.targets.is_empty() {
            ui.label(
                egui::RichText::new("点选目标牌后出现在这里（y 为卡组内张数）")
                    .font(style::label())
                    .color(style::DIM),
            );
            return;
        }
        let name_w = trow_name_w(ui);
        let mut i = 0;
        while i < self.targets.len() {
            if i > 0 {
                ui.add_space(TROW_GAP);
            }
            let active = self.active_target == Some(i);
            let mut row = TargetRow::default();
            {
                let t = &mut self.targets[i];
                row.draw(ui, t, active, name_w, media);
            }
            if row.clicked_row {
                // 产品 79：点另一张目标牌 → y 和 c 带入该卡（y = 卡组内张数，
                // c 保留该卡已填阈值；主口径目标切到该行；重算自动）。
                self.active_target = Some(i);
                if let Some(d) = deck {
                    let y = u32::from(d.card_count(&self.targets[i].code)).clamp(1, 40);
                    self.targets[i].y = y;
                }
            }
            if row.remove {
                self.remove_target(i);
                return; // 行集已变，下一帧重画
            }
            i += 1;
        }
        // 产品 80 分级提示（两级；文案同引擎 warnings，按当前目标数即时显示，
        // 无需等计算）：≥9 种 = 一级「明显变慢」，≥13 种 = 二级「数分钟甚至更久」。
        let n = self.targets.len();
        if n >= 13 {
            hint_line(
                ui,
                &format!("目标种类较多（{n} 种），计算可能需要数分钟甚至更久"),
            );
        } else if n >= 9 {
            hint_line(ui, &format!("目标种类较多（{n} 种），计算可能明显变慢"));
        }
    }

    /// 节 4 检索与路线（A7）：启用检索（t_s / j）+ 启用多路线（路线数 +
    /// 每条路线的各目标 c 配额，硬上限 6）。样机该节只有两行占位假名字段，
    /// 实际字段按变量说明 §8/§9 与 ComputeParams 重排（偏差留审）。
    fn section_routes(&mut self, ui: &mut egui::Ui) {
        let col_w = grid2_col_w(ui);
        check_row(ui, "启用检索（F35）", &mut self.params.retrieval_enabled);
        ui.add_space(GRID2_ROW_GAP);
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(ui, "an_ts", "检索回合（t_s）", &mut self.params.ts, 1, 30);
            },
            |ui| {
                // 检索种类 j = 目标下标（无目标时灰字提示）。
                if self.targets.is_empty() {
                    ui.label(
                        egui::RichText::new("先点目标牌")
                            .font(style::label())
                            .color(style::DIM),
                    );
                } else {
                    let names: Vec<String> = self.targets.iter().map(|t| t.name.clone()).collect();
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    let mut j = self.params.j.min(refs.len() - 1);
                    seg(ui, "检索种类", &refs, &mut j);
                    self.params.j = j;
                }
            },
        );
        ui.add_space(GRID2_ROW_GAP);
        check_row(ui, "启用多路线（F36）", &mut self.params.routes_enabled);
        ui.add_space(GRID2_ROW_GAP);
        // 路线数（1–6，硬上限照引擎）。
        grid2_row(
            ui,
            col_w,
            |ui| {
                num_field::u32_field(ui, "an_rn", "路线数", &mut self.routes_n, 1, 6);
            },
            |ui| {
                ui.allocate_exact_size(
                    egui::Vec2::new(ui.available_width(), CELL_H),
                    egui::Sense::hover(),
                );
            },
        );
        self.resync_routes();
        // 每条路线：路线名 + 各目标 c 配额小输入（样机 `.kz-route` 分组形态）。
        for (r, route) in self.params.routes.iter_mut().enumerate() {
            ui.add_space(ROUTE_GAP);
            ui.label(
                egui::RichText::new(format!("路线 {}", route_letter(r)))
                    .font(style::label_strong())
                    .color(style::INK),
            );
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for (ti, c) in route.iter_mut().enumerate() {
                    if ti > 0 {
                        ui.add_space(10.0);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let name = self
                            .targets
                            .get(ti)
                            .map_or_else(|| format!("目标 {}", ti + 1), |t| t.name.clone());
                        ui.label(
                            egui::RichText::new(ellipsize(&name, 8))
                                .font(style::label_xs())
                                .color(style::DIM),
                        );
                        ui.add_space(2.0);
                        num_field::u32_input(
                            ui,
                            ("an_route_c", r, ti),
                            c,
                            0,
                            99,
                            TIN_W,
                            TIN_H,
                            true,
                            format!("路线 {} 目标 {} 配额", route_letter(r), ti + 1),
                        );
                    });
                }
            });
        }
    }

    /// 节 5 KPI 概览（A8）：28 条单列（dt 记号+名称 dim 左，数值右对齐 ink，
    /// min-height 28、hair 底线）。数值 = [`super::AnalysisPage::kpi_value`]
    /// （T69 接 compute；无结果时 —）。
    fn section_kpis(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0); // `.kz-klist{margin-top:8px}`（题下 12 已含）
        let w = ui.available_width();
        for (i, (name, sym)) in KPI_ROWS.iter().enumerate() {
            let value = self.kpi_value(i).unwrap_or_else(|| "—".to_owned());
            let (rect, resp) =
                ui.allocate_exact_size(egui::Vec2::new(w, KPI_ROW_H), egui::Sense::hover());
            let p = ui.painter();
            let cy = rect.center().y;
            let dt = format!("{sym} {name}");
            p.text(
                egui::pos2(rect.left(), cy),
                egui::Align2::LEFT_CENTER,
                &dt,
                style::label(),
                style::DIM,
            );
            p.text(
                egui::pos2(rect.right(), cy),
                egui::Align2::RIGHT_CENTER,
                &value,
                style::label_strong(),
                style::INK,
            );
            // hair 底线（`.kz-klist>div{border-bottom:1px solid var(--hair)}`；
            // y − 0.5 居物理像素行，1px 不跨行稀释——坑 #47 口径）。
            p.line_segment(
                [
                    egui::pos2(rect.left(), rect.bottom() - 0.5),
                    egui::pos2(rect.right(), rect.bottom() - 0.5),
                ],
                egui::Stroke::new(1.0, style::HAIR),
            );
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Label,
                    true,
                    format!("KPI {dt} {value}"),
                )
            });
        }
    }
}

/// 卡表键 → 官方卡（键域 = 卡 id——deck_edit / deckcode / store 加卡全以 id 入表；
/// 历史数据若以 2 字符卡组码为键则回落 `by_import_code` 解析——T71 修正 T68 的
/// 单一码域查找，真实卡组此前会静默落零目标）。
/// 卡码 → 展示解析视图（官方 / DIY 统一三字段；M9 DIY 卡组进分析页：
/// 旧实现只查官方数据，DIY 卡组目标牌全被剔除 =「点击卡组未能正确进入」，
/// 需求方 2026-12-17 实机反馈）。
struct ResolvedCard<'a> {
    card_id: Option<&'a str>,
    name: &'a str,
    type_name: &'a str,
    image_rel: &'a str,
}

impl ResolvedCard<'_> {
    fn target(&self, code: &str, y: u32, c: u32) -> PanelTarget {
        PanelTarget {
            code: code.to_owned(),
            card_id: self.card_id.map(str::to_owned),
            name: self.name.to_owned(),
            type_name: self.type_name.to_owned(),
            image_rel: self.image_rel.to_owned(),
            y,
            c,
        }
    }
}

fn resolve_deck_card<'a>(
    code: &str,
    data: &'a OfficialData,
    diy: &'a [kz_core::DiyCard],
) -> Option<ResolvedCard<'a>> {
    if let Some(c) = data
        .card(code)
        .or_else(|| data.by_import_code.get(code).and_then(|id| data.card(id)))
    {
        return Some(ResolvedCard {
            card_id: Some(&c.id),
            name: &c.name,
            type_name: &c.card_type,
            image_rel: &c.image_rel,
        });
    }
    let d = diy.iter().find(|d| d.code == code)?;
    Some(ResolvedCard {
        card_id: None,
        name: &d.name,
        type_name: &d.card_type,
        image_rel: &d.thumb_rel,
    })
}

/// 存档目标行 → 面板行（展示字段按官方 / DIY 数据现解析；码解析不到 = None → 剔除）。
fn restore_target(
    t: &SavedTarget,
    data: &OfficialData,
    diy: &[kz_core::DiyCard],
) -> Option<PanelTarget> {
    let card = resolve_deck_card(&t.card_id, data, diy)?;
    Some(card.target(&t.card_id, t.y.clamp(1, 40), t.c.clamp(0, 99)))
}

/// 目标牌行交互结果（点击 / 移除）。
#[derive(Default)]
struct TargetRow {
    clicked_row: bool,
    remove: bool,
}

/// 灰字提示行（产品 80 分级提示 / 引擎 warnings 共用；label_small DIM，8px 上
/// 距，18px 行高）。挂 widget_info 供读屏 / kittest 定位（Role::Label 存 value，
/// T69 同口径）。
fn hint_line(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::new(w, 18.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        style::label_small(),
        style::DIM,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, text.to_owned())
    });
}

impl TargetRow {
    /// 绘制一行（样机 `.kz-trow`：高 44、hair 底线、缩略图 30 高、名称 + 兵种
    /// 灰字、y / c 30×24 居中小输入、× 灰钮；选中行名称加粗 = 主口径目标可见位）。
    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        t: &mut PanelTarget,
        active: bool,
        name_w: f32,
        media: &mut CardMedia,
    ) {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(w, TROW_H), egui::Sense::hover());
        let cy = rect.center().y;
        // 右起定值：×（中心 −18）、c 输入、c 标、y 输入、y 标（间距 10 / 标宽 10）。
        // × 必须避开滚动条带：scroll_region 浮动条 = 视口右缘内 8px 的
        // click_and_drag 全高热区（x 615..623），压住其上的控件点击（实测 × 失联）。
        let x_cx = rect.right() - 18.0;
        let c_in_left = x_cx - 7.0 - 10.0 - TIN_W;
        let c_lb_cx = c_in_left - 10.0 - 5.0;
        let y_in_left = c_lb_cx - 5.0 - 10.0 - TIN_W;
        let y_lb_cx = y_in_left - 10.0 - 5.0;
        // 行体点击区 = 左段（缩略图 + 名称；y / c 与 × 各自交互）。走 Button 机制
        // （空文本 + min_size 定形，同 seg/guide 的已验证点击链路）；整行裸 interact
        // 在 kittest 里点击不达（节点 bbox 亦非行矩形，中心落进右侧输入框）。
        let zone =
            egui::Rect::from_min_max(rect.left_top(), egui::pos2(y_in_left - 10.0, rect.bottom()));
        let zone_btn = egui::Button::new(egui::RichText::new("").font(style::label()))
            .frame(false)
            .corner_radius(0.0)
            .min_size(egui::Vec2::new(zone.width(), TROW_H));
        let resp = ui.put(zone, zone_btn);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("目标牌 {}", t.name),
            )
        });
        if resp.clicked() {
            self.clicked_row = true;
        }
        // 静态绘制先行（painter 借 ui 不可变；输入控件要 &mut ui，作用域隔开）。
        {
            let p = ui.painter();
            // hair 底线（选中 = ink 主口径线）。
            p.line_segment(
                [
                    egui::pos2(rect.left(), rect.bottom() - 0.5),
                    egui::pos2(rect.right(), rect.bottom() - 0.5),
                ],
                egui::Stroke::new(1.0, if active { style::INK } else { style::HAIR }),
            );
            // 缩略图（未就绪 = SURFACE2 底；cover 填满裁边 = rows.rs draw_thumb 同式）。
            let tr = egui::Rect::from_min_size(
                egui::pos2(rect.left(), cy - THUMB_H * 0.5),
                egui::Vec2::new(THUMB_W, THUMB_H),
            );
            p.rect_filled(tr, 0.0, style::SURFACE2);
            if let Some(id) = t.card_id.as_deref() {
                if let Some(tex) = media.grid_texture(id, &t.image_rel) {
                    let ts = tex.resolution_vec2();
                    let scale = (THUMB_W / ts.x).max(THUMB_H / ts.y);
                    let draw = ts * scale;
                    p.image(
                        tex.id(),
                        egui::Rect::from_min_size(tr.center() - draw * 0.5, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
            }
            // 名称（选中行加粗）。
            let name_g = browse::elided(
                ui,
                &t.name,
                if active {
                    style::label_strong()
                } else {
                    style::label()
                },
                style::INK,
                name_w,
            );
            p.galley(
                egui::pos2(rect.left() + THUMB_W + 10.0, cy - name_g.size().y * 0.5),
                name_g,
                style::INK,
            );
            p.text(
                egui::pos2(y_lb_cx, cy),
                egui::Align2::CENTER_CENTER,
                "y",
                style::label(),
                style::DIM,
            );
            p.text(
                egui::pos2(c_lb_cx, cy),
                egui::Align2::CENTER_CENTER,
                "c",
                style::label(),
                style::DIM,
            );
        }
        // y / c 输入（放行内预定矩形；点击落输入框不触发行点击——后注册者得之）。
        let y_in = egui::Rect::from_min_size(
            egui::pos2(y_in_left, cy - TIN_H * 0.5),
            egui::Vec2::new(TIN_W, TIN_H),
        );
        let c_in = egui::Rect::from_min_size(
            egui::pos2(c_in_left, cy - TIN_H * 0.5),
            egui::Vec2::new(TIN_W, TIN_H),
        );
        num_field::u32_input_at(
            ui,
            ("an_ty", &t.code),
            y_in,
            &mut t.y,
            1,
            40,
            TIN_W,
            TIN_H,
            true,
            format!("目标 {} 张数 y", t.name),
        );
        num_field::u32_input_at(
            ui,
            ("an_tc", &t.code),
            c_in,
            &mut t.c,
            0,
            99,
            TIN_W,
            TIN_H,
            true,
            format!("目标 {} 阈值 c", t.name),
        );
        // × 移除（样机 `.kz-x`：dim 文本钮）。显式稳定 id 的 interact 区
        // （auto id 随注册序漂移，kittest 点击偶发丢失）。
        let xr = egui::Rect::from_center_size(egui::pos2(x_cx, cy), egui::Vec2::splat(14.0));
        let x_resp = ui.interact(
            xr,
            ui.scope_id().with(("an_tx", &t.code)),
            egui::Sense::click(),
        );
        let xh = x_resp.hovered();
        ui.painter().text(
            egui::pos2(x_cx, cy),
            egui::Align2::CENTER_CENTER,
            "×",
            style::label(),
            if xh { style::INK } else { style::DIM },
        );
        x_resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("移除目标 {}", t.name),
            )
        });
        if x_resp.clicked() {
            self.remove = true;
        }
    }
}

/// 左栏卡组行（A.css `.ar`）：高 34、行距 2、名称（左、单行省略）+ n / 40（右、灰）；
/// 选中 = 黑底白字（计数 `.dimw`）。点卡组进入卡表，点卡牌切换目标。
fn list_row(ui: &mut egui::Ui, name: &str, count: String, sel: bool, kind: &str) -> bool {
    let row_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::new(row_w, ROW_H), egui::Sense::click());
    ui.add_space(ROW_GAP);
    let p = ui.painter();
    if sel {
        p.rect_filled(rect, 0.0, style::INK);
    }
    let cy = rect.center().y;
    let pad = 10.0; // `.ar` padding:0 10px
    let count_g = p.layout_no_wrap(
        count,
        style::label(),
        if sel { style::DIMW } else { style::DIM },
    );
    let count_w = count_g.size().x;
    let name_w = (row_w - pad * 2.0 - count_w - 8.0).max(40.0); // gap:8px
    let name_color = if sel { style::ON_INK } else { style::INK };
    let name_g = browse::elided(ui, name, style::label(), name_color, name_w);
    p.galley(
        egui::pos2(rect.left() + pad, cy - name_g.size().y * 0.5),
        name_g,
        name_color,
    );
    let count_color = if sel { style::DIMW } else { style::DIM };
    p.galley(
        egui::pos2(rect.right() - pad - count_w, cy - count_g.size().y * 0.5),
        count_g,
        count_color,
    );
    // 无障碍名（读屏 / kittest 点选，坑 #36；与卡组库行同口径「卡组 {名}」）。
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("{kind} {name}"),
        )
    });
    resp.on_hover_text(name).clicked()
}

/// 中栏分节题行（A.css `.kz-ag h3`：编号 + 标题同行；可折叠 = 产品 3.8）。
/// 右端小三角为折叠指示（样机 h3 无此标，可折叠交互的最小示意——偏差清单见验收文档）；
/// `badge` = 右对齐角标（节 3「N 种」，样机 `.kz-badge`，位于三角左侧）。
fn section_title(
    ui: &mut egui::Ui,
    open: &mut [bool; SECTION_N],
    i: usize,
    title: &str,
    badge: Option<&str>,
) {
    let is_open = open[i];
    let (rect, resp) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width(), SECTION_TITLE_H),
        egui::Sense::click(),
    );

    let p = ui.painter();
    let cy = rect.center().y;
    let num = (i + 1).to_string();
    let num_g = p.layout_no_wrap(num.clone(), style::label_strong(), style::INK);
    let num_w = num_g.size().x;
    p.galley(
        egui::pos2(rect.left(), cy - num_g.size().y * 0.5),
        num_g,
        style::INK,
    );
    // 题行元素距 8px（`.kz-ag h3` gap:8px）。
    let title_x = rect.left() + num_w + 8.0;
    p.text(
        egui::pos2(title_x, cy),
        egui::Align2::LEFT_CENTER,
        title,
        style::label_strong(),
        style::INK,
    );
    // 角标（灰，右对齐，位于三角左侧——`.kz-ag h3 .kz-badge{margin-left:auto}`）。
    if let Some(b) = badge {
        let g = p.layout_no_wrap(b.to_owned(), style::label(), style::DIM);
        p.galley(
            egui::pos2(rect.right() - 14.0 - g.size().x, cy - g.size().y * 0.5),
            g,
            style::DIM,
        );
    }
    // 折叠指示小三角（坑 #34：▴/▾ 字形不在思源黑体与 egui 回退链——顶栏 tri_button
    // 先例改 painter 画线，不依赖字形）：展开 = ∨ 下指 / 收起 = ∧ 上指，dim 灰 1.2px。
    let cx = rect.right() - 3.5;
    let (base_y, apex_y) = if is_open {
        (cy - 1.8, cy + 1.8)
    } else {
        (cy + 1.8, cy - 1.8)
    };
    let tri = egui::Stroke::new(1.2, style::DIM);
    p.line_segment([egui::pos2(cx - 3.2, base_y), egui::pos2(cx, apex_y)], tri);
    p.line_segment([egui::pos2(cx, apex_y), egui::pos2(cx + 3.2, base_y)], tri);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("参数 {num} {title}"),
        )
    });
    if resp.clicked() {
        open[i] = !open[i];
    }
}

/// A3 引导行（样机 `.kz-guide`：左对齐文本钮「怎么调参数 · 展开」，下距 20px；
/// 展开后出速览文案，钮文转「收起」）。
fn guide_row(ui: &mut egui::Ui, open: &mut bool) {
    let text = if *open {
        "怎么调参数 · 收起"
    } else {
        "怎么调参数 · 展开"
    };
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .font(style::label())
            .color(style::INK),
    )
    .frame(false)
    .corner_radius(0.0);
    if ui.add(btn).clicked() {
        *open = !*open;
    }
    if *open {
        ui.add_space(8.0);
        for line in GUIDE_LINES {
            ui.label(
                egui::RichText::new(line)
                    .font(style::label())
                    .color(style::DIM),
            );
            ui.add_space(4.0);
        }
    }
    ui.add_space(GUIDE_GAP);
}

/// 分段选择（样机 `.kz-seg`：按钮 gap 8、高 26、左右衬 12；选中黑底白字）。
/// 垂直对齐必须 TOP：本栏滚动内容 ui 高度无界（scroll_region），Center 取
/// 可用高中点 = inf → NaN 污染其后全部控件坐标（kittest 点击即 NaN 指针）。
pub(super) fn seg(ui: &mut egui::Ui, prefix: &str, options: &[&str], sel: &mut usize) {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(8.0); // `.kz-seg{gap:8px}`
        for (i, opt) in options.iter().enumerate() {
            let on = *sel == i;
            let btn = egui::Button::new(
                egui::RichText::new(opt.to_owned())
                    .font(style::label())
                    .color(if on { style::ON_INK } else { style::INK }),
            )
            .fill(if on { style::INK } else { style::BG })
            .corner_radius(0.0)
            .min_size(egui::Vec2::new(0.0, 26.0));
            let resp = ui.add(btn);
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    true,
                    format!("{prefix} {opt}"),
                )
            });
            if resp.clicked() {
                *sel = i;
            }
        }
    });
}

/// 勾选行（样机 `.kz-check`：12px 方框 1px ink，选中填黑，右侧标签；整行可点）。
fn check_row(ui: &mut egui::Ui, label: &str, checked: &mut bool) {
    let (rect, resp) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width(), 28.0),
        egui::Sense::click(),
    );

    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("{} {}", if *checked { "已启用" } else { "未启用" }, label),
        )
    });
    if resp.clicked() {
        *checked = !*checked;
    }
    let p = ui.painter();
    let cy = rect.center().y;
    let box_r =
        egui::Rect::from_min_size(egui::pos2(rect.left(), cy - 6.0), egui::Vec2::splat(12.0));
    p.rect_stroke(
        box_r,
        0.0,
        egui::Stroke::new(1.0, style::INK),
        egui::StrokeKind::Inside,
    );
    if *checked {
        p.rect_filled(box_r.shrink(1.0), 0.0, style::INK);
    }
    p.text(
        egui::pos2(rect.left() + 20.0, cy),
        egui::Align2::LEFT_CENTER,
        label,
        style::label(),
        style::INK,
    );
}

/// grid2 半列宽（列距 16px）。
fn grid2_col_w(ui: &egui::Ui) -> f32 {
    (ui.available_width() - GRID2_COL_GAP) / 2.0
}

/// grid2 一行两列（A.css `.kz-grid2{gap:10px 16px}`；列宽均分、行距 10）。
fn grid2_row(
    ui: &mut egui::Ui,
    col_w: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    // 格内必须显式 top_down：allocate_ui 继承外层 L2R 布局，格内「标签 + 控件」
    // 会横排溢出列宽，egui 对溢出内容逐帧扩 max_rect（列宽 / 行位全被撑爆——
    // 首轮实测行宽 315 → 480 自增长）。
    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.allocate_ui_with_layout(
            egui::Vec2::new(col_w, CELL_H),
            egui::Layout::top_down(egui::Align::TOP),
            left,
        );
        ui.add_space(GRID2_COL_GAP);
        ui.allocate_ui_with_layout(
            egui::Vec2::new(col_w, CELL_H),
            egui::Layout::top_down(egui::Align::TOP),
            right,
        );
    });
    ui.add_space(GRID2_ROW_GAP);
}

/// 只读派生单元格（标签 dim + 值 ink 粗，占位同输入框高——旧库 an-readonly 口径）。
fn readonly_cell(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(style::label())
            .color(style::DIM),
    );
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::Vec2::new(ui.available_width(), 28.0),
        egui::Sense::hover(),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 4.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        value,
        style::label_strong(),
        style::INK,
    );
}

/// 目标牌行的名称可用宽（行宽 − 缩略图/组距/y c 组/×，见 TargetRow::draw 定值）。
fn trow_name_w(ui: &egui::Ui) -> f32 {
    let fixed = THUMB_W
        + 10.0 // 名称距
        + 10.0 + 5.0 + TIN_W + 10.0 + 5.0 // y 标 + y 输入
        + 10.0 + 5.0 + TIN_W + 10.0 + 5.0 // c 标 + c 输入
        + 7.0 + 7.0; // ×
    (ui.available_width() - fixed).max(40.0)
}

/// 路线名（0 → A … 5 → F；路线硬上限 6）。
fn route_letter(r: usize) -> char {
    (b'A' + r as u8) as char
}

/// 纯文本省略（路线配额列题等；字符数截断 + …）。
fn ellipsize(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
