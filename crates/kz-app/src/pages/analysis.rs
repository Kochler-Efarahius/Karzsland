//! 数据分析页（T67 · 三栏骨架）——样机 10 的结构级复刻：
//! 左栏卡组列表（270px）｜中栏参数面板（380px）｜右栏图表两列网格。
//! 全部尺寸/配色取样机交互源 redesign/src（坑 #30 禁 PNG 目测）：
//! - 列宽 = A.css `.tool.aw{grid-template-columns:270px 380px minmax(0,1fr)}`；
//! - 左栏 = `.aw-l`（内距 20/20/24/--m=32，行 `.ar` 高 34 间距 2、选中黑底、
//!   底部「选择其他卡组」黑底长钮 `.aw-b`）；对照 A1/A2；
//! - 中栏 = `.aw-m`（内距 20/24/24）+ `.kz-ag` 分节（节距 28、题行编号+标题），
//!   分节可折叠（产品 3.8「分节可折叠」）；内容容器本轮留空（T68 填 A3–A8）；
//! - 右栏 = `.aw-r`（内距 20/24/24/--m=32）+ `.kz-kpis` 两列网格 gap 24 +
//!   `.kz-kpi` 上边框黑线；图表本轮占位方块（T69 填 A9–A11 自绘图）；
//! - 空态（产品 82）：无卡组时整区显示「从卡组库导入」入口，点击跳卡组库。
//!
//! 「带卡组进来」（产品 75，从卡组库操作面板点「数据分析」）随 T71；本轮左栏
//! 选中 = 进页兜底选首套（样机首行 `on` 语义）+ 页内点选切换，不触发计算。
//! 滚动复用 [`crate::widgets::browse::scroll_region`]（坑 #29：Panel 内 egui
//! ScrollArea 滚轮失效的自绘件），零新增依赖。

use kz_core::Deck;

use crate::pages::Page;
use crate::style;
use crate::widgets::browse;

/// 左栏宽（A.css `.tool.aw` 270px）。
const AW_L_W: f32 = 270.0;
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
/// 图表网格间距（A.css `.kz-kpis` gap:24px）。
const GRID_GAP: f32 = 24.0;
/// 图表区高占位（A.css `.kz-kpi .kz-svg` height:128px；T69 自绘图同高）。
const CHART_H: f32 = 128.0;
/// 图表卡头区高占位（T69 填标题/编号/读数——`.kz-kpi` padding-top:10 + 一行题）。
const CARD_HEAD_H: f32 = 10.0 + 18.0;
/// 图表卡头与图区的距（A.css `.kz-kpi .kz-svg` margin-top:8px）。
const CARD_BODY_GAP: f32 = 8.0;
/// 右栏图表张数（产品 3.8「12 张，两列排布」；样机 10 可视 8 张为 KPI 子集，
/// 张数以产品文档为准，T69 按引擎输出定稿）。
const CHARTS: usize = 12;
/// 中栏参数分节（A4–A8 五节题 = 样机 `F.anParams`；内容 T68 填）。
const SECTIONS: [&str; 5] = ["模型输入", "起手与调度", "目标牌", "检索与路线", "KPI 概览"];
const SECTION_N: usize = SECTIONS.len();

/// 数据分析页状态（T67 骨架）：选中与折叠为内存态（参数落库随 T68/T71）。
pub struct AnalysisPage {
    /// 左栏选中卡组 id。None = 进页自动选首套（样机首行 `on`）；
    /// 指向已删卡组时同样兜底回首套。T71 起由入口带卡组置位。
    pub selected: Option<String>,
    /// 中栏五节折叠态（true = 展开；默认全开 = 样机形态）。
    pub open: [bool; SECTION_N],
    /// 页内跳转请求：空态「从卡组库导入」/ 左栏「选择其他卡组」→ 卡组库
    /// （任务卡指定：按钮在即可，点击先接跳卡组库；真实带卡组链路 T71）。
    pub requested_page: Option<Page>,
    /// 左栏列表滚动偏移（[`browse::scroll_region`] 自绘滚动）。
    list_scroll: f32,
    /// 中栏参数滚动偏移。
    params_scroll: f32,
    /// 右栏图表滚动偏移。
    charts_scroll: f32,
}

impl Default for AnalysisPage {
    fn default() -> Self {
        Self {
            selected: None,
            open: [true; SECTION_N],
            requested_page: None,
            list_scroll: 0.0,
            params_scroll: 0.0,
            charts_scroll: 0.0,
        }
    }
}

impl AnalysisPage {
    pub fn show(&mut self, ui: &mut egui::Ui, decks: &[Deck]) {
        // 空态（产品 82）：整区「从卡组库导入」入口，三栏骨架不出。
        if decks.is_empty() {
            self.show_empty(ui);
            return;
        }
        // 选中兜底：无选中 / 指向不在列表的卡组（被删）→ 首套（样机首行选中语义）。
        let first = decks[0].id.clone();
        let valid = self
            .selected
            .as_deref()
            .is_some_and(|id| decks.iter().any(|d| d.id == id));
        if !valid {
            self.selected = Some(first);
        }

        self.deck_list_panel(ui, decks);
        self.params_panel(ui);
        self.charts_panel(ui);
    }

    /// 空态（产品 82）：三栏区域整体显示「从卡组库导入」入口。
    /// 文案口径对齐卡组库空态（「还没有卡组」+ 中性说明 + 黑色主按钮）。
    fn show_empty(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(160.0);
                ui.label(egui::RichText::new("还没有卡组").font(style::label_strong()));
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("先导入或新建一套卡组，再来分析。")
                        .font(style::label())
                        .color(style::DIM),
                );
                ui.add_space(24.0);
                let btn = egui::Button::new(
                    egui::RichText::new("从卡组库导入")
                        .font(style::label_strong())
                        .color(style::ON_INK),
                )
                .fill(style::INK)
                .corner_radius(0.0);
                if ui.add_sized([120.0, BTN_H], btn).clicked() {
                    self.requested_page = Some(Page::Decks);
                }
            });
        });
    }

    /// 左栏（A1/A2）：卡组列表 + 底部「选择其他卡组」黑底长钮。
    fn deck_list_panel(&mut self, ui: &mut egui::Ui, decks: &[Deck]) {
        egui::Panel::left("kz_analysis_decks")
            .exact_size(AW_L_W)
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
                        // `.aw-list{flex:1}`：列表占满余高，按钮钉底（`.aw-b` margin-top 12）。
                        let btn_zone = 12.0 + BTN_H;
                        let mut list_rect = ui.available_rect_before_wrap();
                        list_rect.max.y -= btn_zone;
                        let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
                        let scroll = &mut self.list_scroll;
                        browse::scroll_region(
                            &mut list_ui,
                            egui::Id::unique(("scroll", "analysis_decks")),
                            scroll,
                            false,
                            false,
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                let row_w = ui.available_width();
                                for d in decks {
                                    deck_row(ui, &mut self.selected, row_w, d);
                                }
                            },
                        );
                        // new_child 不推进父游标——补一块等高占位把游标推过列表区，
                        // 按钮才钉在底（`.aw-list{flex:1}` 后接 `.aw-b`）。
                        ui.allocate_exact_size(
                            egui::Vec2::new(list_rect.width(), list_rect.height()),
                            egui::Sense::hover(),
                        );
                        ui.add_space(12.0);
                        let btn = egui::Button::new(
                            egui::RichText::new("选择其他卡组")
                                .font(style::label_strong())
                                .color(style::ON_INK),
                        )
                        .fill(style::INK)
                        .corner_radius(0.0);
                        // A2「黑底长按钮」：通栏宽。
                        if ui.add_sized([ui.available_width(), BTN_H], btn).clicked() {
                            // 点击先接「跳卡组库」（选其他卡组在库里选；T71 换真实链路）。
                            self.requested_page = Some(Page::Decks);
                        }
                    });
            });
    }

    /// 中栏（容器，T68 填内容）：分节题行可折叠，内容留空容器。
    fn params_panel(&mut self, ui: &mut egui::Ui) {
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
                        let scroll = &mut self.params_scroll;
                        browse::scroll_region(
                            ui,
                            egui::Id::unique(("scroll", "analysis_params")),
                            scroll,
                            false,
                            false,
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                for (i, title) in SECTIONS.iter().enumerate() {
                                    section_title(ui, &mut self.open, i, title);
                                    if self.open[i] {
                                        // 内容容器留空（T68 填 A3–A8）：只留题下 12px 距。
                                        ui.add_space(SECTION_BODY_GAP);
                                    }
                                    ui.add_space(SECTION_GAP);
                                }
                            },
                        );
                    });
            });
    }

    /// 右栏（A11 结构）：图表两列网格，本轮占位方块（T69 换自绘图 A9/A10）。
    fn charts_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            // `.aw-r` padding:20px var(--m) 24px 24px（右 32）。
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 24,
                    right: 32,
                    top: 20,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    let scroll = &mut self.charts_scroll;
                    browse::scroll_region(
                        ui,
                        egui::Id::unique(("scroll", "analysis_charts")),
                        scroll,
                        false,
                        false,
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            let card_w = (ui.available_width() - GRID_GAP) / 2.0;
                            // 卡高 = 上边框 1 + 头区 28 + 题图距 8 + 图区 128。
                            let card_h = 1.0 + CARD_HEAD_H + CARD_BODY_GAP + CHART_H;
                            for r in 0..CHARTS.div_ceil(2) {
                                // 一行两卡：allocate 在默认 top_down 布局里会竖排，
                                // 行内必须显式左到右（decks.rs 网格同式）。
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::TOP),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                        for c in 0..2 {
                                            if r * 2 + c >= CHARTS {
                                                break;
                                            }
                                            if c == 1 {
                                                ui.add_space(GRID_GAP);
                                            }
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::Vec2::new(card_w, card_h),
                                                egui::Sense::hover(),
                                            );
                                            chart_placeholder(ui, rect);
                                        }
                                    },
                                );
                                ui.add_space(GRID_GAP);
                            }
                        },
                    );
                });
        });
    }
}

/// 左栏卡组行（A.css `.ar`）：高 34、行距 2、名称（左、单行省略）+ n / 40（右、灰）；
/// 选中 = 黑底白字（计数 `.dimw`）。点选只切选中，不触发计算（计算随 T68/T71）。
fn deck_row(ui: &mut egui::Ui, selected: &mut Option<String>, row_w: f32, d: &Deck) {
    let sel = selected.as_deref() == Some(d.id.as_str());
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::new(row_w, ROW_H), egui::Sense::click());
    ui.add_space(ROW_GAP);
    let p = ui.painter();
    if sel {
        p.rect_filled(rect, 0.0, style::INK);
    }
    let cy = rect.center().y;
    let pad = 10.0; // `.ar` padding:0 10px
    let count = format!("{} / {}", d.total_count(), kz_core::deck::DECK_CAP_TOTAL);
    let count_g = p.layout_no_wrap(
        count,
        style::label(),
        if sel { style::DIMW } else { style::DIM },
    );
    let count_w = count_g.size().x;
    let name_w = (row_w - pad * 2.0 - count_w - 8.0).max(40.0); // gap:8px
    let name_color = if sel { style::ON_INK } else { style::INK };
    let name_g = browse::elided(ui, &d.name, style::label(), name_color, name_w);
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
            format!("卡组 {}", d.name),
        )
    });
    if resp.clicked() {
        *selected = Some(d.id.clone());
    }
}

/// 中栏分节题行（A.css `.kz-ag h3`：编号 + 标题同行；可折叠 = 产品 3.8）。
/// 右端小三角为折叠指示（样机 h3 无此标，可折叠交互的最小示意——偏差清单见验收文档）。
fn section_title(ui: &mut egui::Ui, open: &mut [bool; SECTION_N], i: usize, title: &str) {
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

/// 图表占位卡（A.css `.kz-kpi` 结构位）：上边框黑线 + 头区留空（T69 填标题/编号/
/// 读数）+ 图区灰底方块（T69 换自绘图）。
fn chart_placeholder(ui: &mut egui::Ui, rect: egui::Rect) {
    let p = ui.painter();
    // 上边框线落在整物理像素行（y + 0.5 居中，1px 描边不跨两行稀释——坑 #47 口径）。
    let line_y = rect.top() + 0.5;
    p.line_segment(
        [
            egui::pos2(rect.left(), line_y),
            egui::pos2(rect.right(), line_y),
        ],
        egui::Stroke::new(1.0, style::INK),
    );
    let block = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + 1.0 + CARD_HEAD_H + CARD_BODY_GAP),
        egui::pos2(rect.right(), rect.bottom()),
    );
    p.rect_filled(block, 0.0, style::SURFACE2);
    p.rect_stroke(
        block,
        0.0,
        egui::Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
}
