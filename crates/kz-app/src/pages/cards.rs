//! 卡牌库页（方案 A）：左筛选栏（pill+计数 / 费用柱状图 / 国家格）+ 筛选 chips +
//! 真卡图瓦片网格 + 右详情面板。
//! 事实源：旧库 redesign/shots/A/02-cards.png、04-cards-filter.png + schemes/A.css（决策 #34）。

use std::collections::BTreeSet;

use egui::{vec2, Align2, ScrollArea, Sense, Stroke, Vec2};

use crate::style;
use kz_core::{Card, Category, Nation, OfficialData, Rarity};
use kz_media::CardMedia;

const SIDEBAR_W: f32 = 236.0;
const DETAIL_W: f32 = 324.0;
/// 一屏 4 行密集排布（需求方 2026-12-09 定）：按最大化窗口网格可视高 ≈780 逻辑 px 反推。
const TILE_W: f32 = 96.0;
const GAP: f32 = 8.0;
/// 图区下方文字区高（卡名最多两行 + K 费行）。
const TEXT_H: f32 = 56.0;

#[derive(Clone, Copy, PartialEq, Default)]
enum CatFilter {
    #[default]
    All,
    Unit,
    Order,
    Counter,
}

impl CatFilter {
    const ALL: [Self; 4] = [Self::All, Self::Unit, Self::Order, Self::Counter];
    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Unit => "单位",
            Self::Order => "指令",
            Self::Counter => "反制",
        }
    }
    fn matches(self, c: &Card) -> bool {
        match self {
            Self::All => true,
            Self::Unit => c.card_type.ends_with("单位"),
            Self::Order => c.card_type == "指令",
            Self::Counter => c.card_type == "反制",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum SortKey {
    #[default]
    Cost,
    Name,
}

/// 筛选维度（facet 计数时按维度豁免）。
#[derive(Clone, Copy, PartialEq)]
enum Dim {
    Search,
    Category,
    Branch,
    Cost,
    Nation,
    Rarity,
    Series,
    Status,
    Pool,
}

#[derive(Default)]
pub struct CardsPage {
    search: String,
    invert: bool,
    sort: SortKey,
    category: CatFilter,
    branches: BTreeSet<String>,
    costs: BTreeSet<u8>,
    nations: BTreeSet<Nation>,
    rarities: BTreeSet<Rarity>,
    series: BTreeSet<String>,
    status: BTreeSet<String>,
    pools: BTreeSet<String>,
    selected: Option<String>,
    branch_opts: Vec<(String, String)>,
    series_opts: Vec<String>,
    cost_opts: Vec<u8>,
}

impl CardsPage {
    pub fn new(data: &OfficialData) -> Self {
        let mut types: Vec<String> = data.cards.iter().map(|c| c.card_type.clone()).collect();
        types.sort();
        types.dedup();
        let branch_opts: Vec<(String, String)> = types
            .iter()
            .filter(|t| t.ends_with("单位"))
            .map(|t| (t.trim_end_matches("单位").to_owned(), t.clone()))
            .collect();
        let mut series_opts: Vec<String> = data.cards.iter().map(|c| c.series.clone()).collect();
        series_opts.sort();
        series_opts.dedup();
        let mut cost_opts: Vec<u8> = data.cards.iter().filter_map(|c| c.cost).collect();
        cost_opts.sort_unstable();
        cost_opts.dedup();
        Self {
            branch_opts,
            series_opts,
            cost_opts,
            ..Default::default()
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, data: &OfficialData, media: &mut CardMedia) {
        egui::Panel::left("kz_filters")
            .size_range(SIDEBAR_W..=SIDEBAR_W)
            .resizable(false)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.sidebar(ui, data));
            });
        if self.selected.is_some() {
            let mut close = false;
            egui::Panel::right("kz_detail")
                .size_range(DETAIL_W..=DETAIL_W)
                .resizable(false)
                .show(ui, |ui| {
                    close = self.detail_panel(ui, data, media);
                });
            if close {
                self.selected = None;
            }
        }
        egui::CentralPanel::default().show(ui, |ui| self.grid(ui, data, media));
    }

    // ---------- 筛选逻辑（facet 按维度豁免） ----------

    fn passes_excluding(&self, c: &Card, skip: Option<Dim>) -> bool {
        let on = |d: Dim| skip != Some(d);
        if on(Dim::Search)
            && !self.search.is_empty()
            && !c.name.contains(&self.search)
            && !c.text_flat.contains(&self.search)
        {
            return false;
        }
        if on(Dim::Category) && !self.category.matches(c) {
            return false;
        }
        if on(Dim::Branch) && !passes_str(&self.branches, &c.card_type, self.invert) {
            return false;
        }
        if on(Dim::Cost) && !passes_opt(&self.costs, c.cost, self.invert) {
            return false;
        }
        if on(Dim::Nation) && !passes(&self.nations, &c.nation, self.invert) {
            return false;
        }
        if on(Dim::Rarity) && !passes(&self.rarities, &c.rarity, self.invert) {
            return false;
        }
        if on(Dim::Series) && !passes_str(&self.series, &c.series, self.invert) {
            return false;
        }
        if on(Dim::Status) && !passes_str(&self.status, &c.pool, self.invert) {
            return false;
        }
        if on(Dim::Pool) {
            let pool = match c.category {
                Category::Official => "可构筑",
                Category::Veteran => "老兵",
                Category::Derivative => "衍生物",
            };
            if !passes_str(&self.pools, pool, self.invert) {
                return false;
            }
        }
        true
    }

    fn matches(&self, c: &Card) -> bool {
        self.passes_excluding(c, None)
    }

    fn facet_count(&self, data: &OfficialData, skip: Dim, keep: impl Fn(&Card) -> bool) -> usize {
        data.cards
            .iter()
            .filter(|c| self.passes_excluding(c, Some(skip)) && keep(c))
            .count()
    }

    // ---------- 左筛选栏 ----------

    fn sidebar(&mut self, ui: &mut egui::Ui, data: &OfficialData) {
        ui.label(egui::RichText::new("视图与排序").font(style::label_strong()));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("排序").color(style::MUTED));
            for (k, name) in [(SortKey::Cost, "费用"), (SortKey::Name, "名称")] {
                if pill(ui, name, None, self.sort == k).clicked() {
                    self.sort = k;
                }
            }
        });
        ui.checkbox(&mut self.invert, "反选（排除所选）");
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .desired_width(SIDEBAR_W - 28.0)
                .hint_text(egui::RichText::new("搜卡名 / 英文 / 卡牌文本").color(style::MUTED2)),
        );
        underline(ui, &resp, style::LINE);
        ui.add_space(6.0);

        let total = data.cards.iter().filter(|c| self.matches(c)).count();
        ui.label(
            egui::RichText::new(format!("{} 张命中", fmt_thousands(total)))
                .font(style::label_strong()),
        );
        ui.add_space(4.0);

        // 类别
        if section(ui, "类别", self.category != CatFilter::All) {
            self.category = CatFilter::All;
        }
        ui.horizontal_wrapped(|ui| {
            for cat in CatFilter::ALL {
                if pill(ui, cat.label(), None, self.category == cat).clicked() {
                    self.category = cat;
                }
            }
        });

        // 兵种
        if section(ui, "兵种", !self.branches.is_empty()) {
            self.branches.clear();
        }
        let opts = self.branch_opts.clone();
        ui.horizontal_wrapped(|ui| {
            for (label, full) in &opts {
                let n = self.facet_count(data, Dim::Branch, |c| &c.card_type == full);
                let selected = self.branches.contains(full);
                if pill(ui, label, Some(n), selected).clicked() {
                    if selected {
                        self.branches.remove(full);
                    } else {
                        self.branches.insert(full.clone());
                    }
                }
            }
        });

        // 费用柱状图
        if section(ui, "费用", !self.costs.is_empty()) {
            self.costs.clear();
        }
        let opts = self.cost_opts.clone();
        self.histogram(ui, data, &opts);

        // 国家
        if section(ui, "国家", !self.nations.is_empty()) {
            self.nations.clear();
        }
        self.nation_grid(ui, data);

        // 稀有度
        if section(ui, "稀有度", !self.rarities.is_empty()) {
            self.rarities.clear();
        }
        let rarities = [Rarity::Iron, Rarity::Bronze, Rarity::Silver, Rarity::Gold];
        ui.horizontal_wrapped(|ui| {
            for r in rarities {
                let n = self.facet_count(data, Dim::Rarity, |c| c.rarity == r);
                let selected = self.rarities.contains(&r);
                if pill(ui, rarity_label(r), Some(n), selected).clicked() {
                    if selected {
                        self.rarities.remove(&r);
                    } else {
                        self.rarities.insert(r);
                    }
                }
            }
        });

        // 套装
        if section(ui, "套装", !self.series.is_empty()) {
            self.series.clear();
        }
        let opts = self.series_opts.clone();
        ui.horizontal_wrapped(|ui| {
            for s in &opts {
                let n = self.facet_count(data, Dim::Series, |c| &c.series == s);
                let selected = self.series.contains(s);
                if pill(ui, s, Some(n), selected).clicked() {
                    if selected {
                        self.series.remove(s);
                    } else {
                        self.series.insert(s.clone());
                    }
                }
            }
        });

        // 现役状态（决策 #33：活跃/预备均可构筑，仅作筛选项）
        if section(ui, "现役状态", !self.status.is_empty()) {
            self.status.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["活跃", "预备"] {
                let n = self.facet_count(data, Dim::Status, |c| c.pool == key);
                let selected = self.status.contains(key);
                if pill(ui, key, Some(n), selected).clicked() {
                    if selected {
                        self.status.remove(key);
                    } else {
                        self.status.insert(key.to_owned());
                    }
                }
            }
        });

        // 卡池
        if section(ui, "卡池", !self.pools.is_empty()) {
            self.pools.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["可构筑", "老兵", "衍生物"] {
                let n = self.facet_count(data, Dim::Pool, |c| match c.category {
                    Category::Official => key == "可构筑",
                    Category::Veteran => key == "老兵",
                    Category::Derivative => key == "衍生物",
                });
                let selected = self.pools.contains(key);
                if pill(ui, key, Some(n), selected).clicked() {
                    if selected {
                        self.pools.remove(key);
                    } else {
                        self.pools.insert(key.to_owned());
                    }
                }
            }
        });
    }

    fn histogram(&mut self, ui: &mut egui::Ui, data: &OfficialData, opts: &[u8]) {
        let counts: Vec<(u8, usize)> = opts
            .iter()
            .map(|&k| (k, self.facet_count(data, Dim::Cost, |c| c.cost == Some(k))))
            .collect();
        let max = counts.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
        const COL_W: f32 = 26.0;
        const BAR_AREA: f32 = 44.0;
        ui.horizontal_wrapped(|ui| {
            for (cost, n) in &counts {
                let selected = self.costs.contains(cost);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(COL_W, BAR_AREA + 32.0), Sense::click());
                let painter = ui.painter_at(rect);
                // 柱：底对齐，高度∝计数；选中 = ink，常态 = line。
                let bar_h = if *n > 0 {
                    3.0 + (BAR_AREA - 3.0) * (*n as f32 / max as f32)
                } else {
                    0.0
                };
                let bar = egui::Rect::from_min_size(
                    egui::pos2(rect.center().x - 11.0, rect.top() + BAR_AREA - bar_h),
                    Vec2::new(22.0, bar_h),
                );
                painter.rect_filled(bar, 0.0, if selected { style::INK } else { style::LINE });
                painter.text(
                    egui::pos2(rect.center().x, rect.top() + BAR_AREA + 8.0),
                    Align2::CENTER_CENTER,
                    n.to_string(),
                    style::label(),
                    if selected { style::INK } else { style::MUTED },
                );
                painter.text(
                    egui::pos2(rect.center().x, rect.top() + BAR_AREA + 24.0),
                    Align2::CENTER_CENTER,
                    cost.to_string(),
                    style::label(),
                    style::MUTED2,
                );
                if resp.clicked() {
                    if selected {
                        self.costs.remove(cost);
                    } else {
                        self.costs.insert(*cost);
                    }
                }
            }
        });
    }

    fn nation_grid(&mut self, ui: &mut egui::Ui, data: &OfficialData) {
        let nations = [
            Nation::Germany,
            Nation::UnitedKingdom,
            Nation::Japan,
            Nation::SovietUnion,
            Nation::UnitedStates,
            Nation::France,
            Nation::Italy,
            Nation::Poland,
            Nation::Finland,
            Nation::Anzac,
            Nation::Neutral,
        ];
        // 国家格（图标资源未定，先 国名+计数 两行格；选中 = 黑底反白）。
        egui::Grid::new("kz_nations")
            .num_columns(5)
            .spacing([6.0, 6.0])
            .show(ui, |ui| {
                for (i, n) in nations.into_iter().enumerate() {
                    let label = nation_label(n);
                    let n_count = self.facet_count(data, Dim::Nation, |c| c.nation == n);
                    let selected = self.nations.contains(&n);
                    let (fill, text, stroke) = if selected {
                        (style::INK, style::ON_INK, Stroke::NONE)
                    } else {
                        (style::BG, style::INK, Stroke::new(1.0, style::LINE))
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(format!("{label}\n{}", n_count))
                            .color(text)
                            .font(style::label()),
                    )
                    .fill(fill)
                    .stroke(stroke);
                    if ui.add_sized(Vec2::new(38.0, 36.0), btn).clicked() {
                        if selected {
                            self.nations.remove(&n);
                        } else {
                            self.nations.insert(n);
                        }
                    }
                    if (i + 1) % 5 == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    // ---------- chips + 网格 ----------

    fn active_chips(&self) -> Vec<(Dim, String, String)> {
        let mut chips = Vec::new();
        if !self.search.is_empty() {
            let v = self.search.clone();
            chips.push((Dim::Search, format!("搜索 {v}"), v));
        }
        if self.category != CatFilter::All {
            chips.push((
                Dim::Category,
                format!("类别 {}", self.category.label()),
                String::new(),
            ));
        }
        for b in &self.branches {
            chips.push((
                Dim::Branch,
                format!("兵种 {}", b.trim_end_matches("单位")),
                b.clone(),
            ));
        }
        for c in &self.costs {
            chips.push((Dim::Cost, format!("费用 {c}"), c.to_string()));
        }
        for n in &self.nations {
            chips.push((
                Dim::Nation,
                format!("国家 {}", nation_label(*n)),
                nation_label(*n).to_owned(),
            ));
        }
        for r in &self.rarities {
            chips.push((
                Dim::Rarity,
                format!("稀有度 {}", rarity_label(*r)),
                rarity_label(*r).to_owned(),
            ));
        }
        for s in &self.series {
            chips.push((Dim::Series, format!("套装 {s}"), s.clone()));
        }
        for s in &self.status {
            chips.push((Dim::Status, format!("现役 {s}"), s.clone()));
        }
        for s in &self.pools {
            chips.push((Dim::Pool, format!("卡池 {s}"), s.clone()));
        }
        chips
    }

    fn remove_filter(&mut self, dim: Dim, value: &str) {
        match dim {
            Dim::Search => self.search.clear(),
            Dim::Category => self.category = CatFilter::All,
            Dim::Branch => {
                self.branches.remove(value);
            }
            Dim::Cost => {
                if let Ok(k) = value.parse::<u8>() {
                    self.costs.remove(&k);
                }
            }
            Dim::Nation => {
                if let Some(n) = nation_from_label(value) {
                    self.nations.remove(&n);
                }
            }
            Dim::Rarity => {
                if let Some(r) = rarity_from_label(value) {
                    self.rarities.remove(&r);
                }
            }
            Dim::Series => {
                self.series.remove(value);
            }
            Dim::Status => {
                self.status.remove(value);
            }
            Dim::Pool => {
                self.pools.remove(value);
            }
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, data: &OfficialData, media: &mut CardMedia) {
        let mut hits: Vec<usize> = data
            .cards
            .iter()
            .enumerate()
            .filter(|(_, c)| self.matches(c))
            .map(|(i, _)| i)
            .collect();
        match self.sort {
            SortKey::Cost => hits.sort_by_key(|&i| {
                (
                    data.cards[i].cost.unwrap_or(u8::MAX),
                    data.cards[i].name.clone(),
                    data.cards[i].id.clone(),
                )
            }),
            SortKey::Name => {
                hits.sort_by_key(|&i| (data.cards[i].name.clone(), data.cards[i].id.clone()))
            }
        }

        // chips 行
        let chips = self.active_chips();
        if !chips.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (dim, label, value) in &chips {
                    if chip(ui, label).clicked() {
                        self.remove_filter(*dim, value);
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("清空全部")
                                .color(style::MUTED)
                                .font(style::label()),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.clear_filters();
                }
            });
            ui.add_space(2.0);
        }

        // （搜索入口在左栏「视图与排序」区，网格区不重复放置）

        if hits.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("没有匹配的卡牌").color(style::MUTED));
                if ui.button("清空筛选与搜索").clicked() {
                    self.clear_filters();
                }
            });
            return;
        }

        let cols = (((ui.available_width() + GAP) / (TILE_W + GAP)).floor() as usize).max(1);
        let rows = hits.len().div_ceil(cols);
        let mut clicked: Option<String> = None;
        ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            TILE_W * 585.0 / 416.0 + TEXT_H + GAP,
            rows,
            |ui, row_range| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                for row in row_range {
                    // 顶对齐（horizontal 默认垂直居中，行内图区/占位高度不同会让列间基准错位）
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        let start = row * cols;
                        let end = (start + cols).min(hits.len());
                        for &idx in &hits[start..end] {
                            if let Some(id) = tile(ui, media, &data.cards[idx], &self.selected) {
                                clicked = Some(id);
                            }
                        }
                    });
                }
            },
        );
        if clicked.is_some() {
            self.selected = clicked;
        }
    }

    fn clear_filters(&mut self) {
        self.search.clear();
        self.invert = false;
        self.category = CatFilter::All;
        self.branches.clear();
        self.costs.clear();
        self.nations.clear();
        self.rarities.clear();
        self.series.clear();
        self.status.clear();
        self.pools.clear();
    }

    // ---------- 右详情面板 ----------

    fn detail_panel(&self, ui: &mut egui::Ui, data: &OfficialData, media: &mut CardMedia) -> bool {
        let mut close = false;
        let Some(id) = self.selected.clone() else {
            return false;
        };
        let Some(card) = data.card(&id) else {
            return false;
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("✕").color(style::MUTED)).frame(false))
                .clicked()
            {
                close = true;
            }
        });
        // 卡图（沿用半尺寸纹理；未加载 = 灰底）。
        let img_w = DETAIL_W - 36.0;
        let img_h = img_w * 585.0 / 416.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, style::SURFACE2);
        if let Some(tex) = media.grid_texture(&id, &card.image_rel) {
            let tex_size = tex.resolution_vec2();
            let scale = (img_w / tex_size.x).min(1.0);
            let draw = tex_size * scale;
            let pos = rect.center() - draw * 0.5;
            painter.image(
                tex.id(),
                egui::Rect::from_min_size(pos, draw),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                style::BG,
            );
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} · {} · {} · {}",
                    nation_label(card.nation),
                    card.card_type.trim_end_matches("单位"),
                    card.series,
                    rarity_label(card.rarity)
                ))
                .color(style::MUTED),
            );
            ui.label(egui::RichText::new(&card.name).font(style::label_strong()));
            ui.label(egui::RichText::new(&card.text_flat).color(style::INK2));
        });
        ui.add_space(10.0);

        // 属性两列表（费用/攻击、防御/行动、导入码/卡池），每行 1px 底线。
        let attrs: [(&str, String, &str, String); 3] = [
            ("费用", opt_str(card.cost), "攻击", opt_str(card.attack)),
            (
                "防御",
                opt_str(card.defense),
                "行动",
                opt_str(card.action_cost),
            ),
            (
                "导入码",
                card.import_code.clone().unwrap_or_else(|| "—".into()),
                "卡池",
                card.pool.clone(),
            ),
        ];
        egui::Grid::new("kz_attrs")
            .num_columns(4)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for (l1, v1, l2, v2) in attrs {
                    attr_pair(ui, l1, &v1);
                    attr_pair(ui, l2, &v2);
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        let join = egui::Button::new(
            egui::RichText::new("加入卡组")
                .color(style::ON_INK)
                .font(style::label()),
        )
        .fill(style::INK);
        let resp = ui.add_sized(Vec2::new(ui.available_width(), 30.0), join);
        resp.on_hover_text("T09 卡组域接入后启用");
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("送入白板").color(style::MUTED));
        });
        close
    }
}

// ---------- 组件 ----------

fn section(ui: &mut egui::Ui, title: &str, active: bool) -> bool {
    let mut cleared = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(style::label_strong()));
        if active {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("清除").color(style::MUTED))
                            .frame(false),
                    )
                    .clicked()
                {
                    cleared = true;
                }
            });
        }
    });
    ui.add_space(2.0);
    cleared
}

/// pill 按钮：选中 = 黑底白字无边；常态 = 白底 1px line 描边。
fn pill(ui: &mut egui::Ui, label: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let text = match count {
        Some(n) => format!("{label} {}", n),
        None => label.to_owned(),
    };
    let (fill, color, stroke) = if selected {
        (style::INK, style::ON_INK, Stroke::NONE)
    } else {
        (style::BG, style::INK, Stroke::new(1.0, style::LINE))
    };
    let btn = egui::Button::new(egui::RichText::new(text).color(color).font(style::label()))
        .fill(fill)
        .stroke(stroke);
    ui.add(btn)
}

/// 筛选 chip：「组 值 ×」，点击整颗移除。
fn chip(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(format!("{label} ✕"))
            .color(style::INK)
            .font(style::label()),
    )
    .fill(style::BG)
    .stroke(Stroke::new(1.0, style::LINE));
    ui.add(btn)
}

/// 单张卡瓦片：真卡图（后台加载，未就绪 = 灰底）+ 选中粗描边 + 左上 ✓ 角标 + 下方卡名/K费。返回点击的卡 id。
fn tile(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    card: &Card,
    selected: &Option<String>,
) -> Option<String> {
    let img_h = TILE_W * 585.0 / 416.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(TILE_W, img_h), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, style::SURFACE2);
    if let Some(tex) = media.grid_texture(&card.id, &card.image_rel) {
        let ts = tex.resolution_vec2();
        let draw = ts * (TILE_W / ts.x);
        painter.image(
            tex.id(),
            egui::Rect::from_min_size(rect.min, draw),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            style::BG,
        );
    }
    if selected.as_deref() == Some(card.id.as_str()) {
        // C14：粗黑边框 + 左上角黑底白勾小方块
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, style::INK),
            egui::StrokeKind::Inside,
        );
        let mark = egui::Rect::from_min_size(rect.min, Vec2::splat(14.0));
        painter.rect_filled(mark, 0.0, style::INK);
        let c = mark.center();
        let stroke = Stroke::new(2.0, style::BG);
        painter.line_segment(
            [egui::pos2(c.x - 5.0, c.y + 1.0), egui::pos2(c.x - 1.5, c.y + 5.0)],
            stroke,
        );
        painter.line_segment(
            [egui::pos2(c.x - 1.5, c.y + 5.0), egui::pos2(c.x + 5.5, c.y - 4.5)],
            stroke,
        );
    }
    // 文字画在图区下方，用 ui.painter()（不受图区矩形裁剪）；卡名按像素宽折行（epaint 有 CJK 断点），
    // 整块居中——单行名与样机一致，两行短行略偏左（样机无两行样式，可接受）。
    let cx = rect.center().x;
    let name_gal =
        ui.painter()
            .layout(card.name.clone(), style::label(), style::INK, TILE_W - 8.0);
    let name_top = rect.bottom() + 6.0;
    ui.painter().galley(
        egui::pos2(cx - name_gal.size().x / 2.0, name_top),
        name_gal.clone(),
        style::INK,
    );
    ui.painter().text(
        egui::pos2(cx, name_top + name_gal.size().y + 9.0),
        Align2::CENTER_CENTER,
        format!(
            "K {}",
            card.cost.map_or_else(|| "—".to_owned(), |k| k.to_string())
        ),
        style::label(),
        style::MUTED,
    );
    // 撑满行高（show_rows 行高 = 图区 + 文字区）；0 宽不占水平空间。
    ui.allocate_exact_size(Vec2::new(0.0, img_h + TEXT_H), Sense::hover());
    resp.clicked().then(|| card.id.clone())
}

fn attr_pair(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(style::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).font(style::label_strong()));
        });
    });
    let r = ui.min_rect();
    ui.painter().line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0, style::LINE_SOFT),
    );
}

fn underline(ui: &egui::Ui, resp: &egui::Response, color: egui::Color32) {
    let r = resp.rect;
    ui.painter()
        .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, color));
}

fn passes_str(sel: &BTreeSet<String>, key: &str, invert: bool) -> bool {
    sel.is_empty() || sel.contains(key) != invert
}

fn passes<T: Ord>(sel: &BTreeSet<T>, key: &T, invert: bool) -> bool {
    sel.is_empty() || sel.contains(key) != invert
}

fn passes_opt(sel: &BTreeSet<u8>, key: Option<u8>, invert: bool) -> bool {
    match key {
        Some(k) => passes(sel, &k, invert),
        None => sel.is_empty(),
    }
}

fn nation_label(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "德国",
        Nation::UnitedKingdom => "英国",
        Nation::Japan => "日本",
        Nation::SovietUnion => "苏联",
        Nation::UnitedStates => "美国",
        Nation::France => "法国",
        Nation::Italy => "意大利",
        Nation::Poland => "波兰",
        Nation::Finland => "芬兰",
        Nation::Anzac => "澳新",
        Nation::Neutral => "中立",
    }
}

fn nation_from_label(s: &str) -> Option<Nation> {
    [
        (Nation::Germany, "德国"),
        (Nation::UnitedKingdom, "英国"),
        (Nation::Japan, "日本"),
        (Nation::SovietUnion, "苏联"),
        (Nation::UnitedStates, "美国"),
        (Nation::France, "法国"),
        (Nation::Italy, "意大利"),
        (Nation::Poland, "波兰"),
        (Nation::Finland, "芬兰"),
        (Nation::Anzac, "澳新"),
        (Nation::Neutral, "中立"),
    ]
    .into_iter()
    .find(|(_, l)| *l == s)
    .map(|(n, _)| n)
}

fn rarity_label(r: Rarity) -> &'static str {
    match r {
        Rarity::Iron => "铁卡",
        Rarity::Bronze => "铜卡",
        Rarity::Silver => "银卡",
        Rarity::Gold => "金卡",
    }
}

fn rarity_from_label(s: &str) -> Option<Rarity> {
    [
        (Rarity::Iron, "铁卡"),
        (Rarity::Bronze, "铜卡"),
        (Rarity::Silver, "银卡"),
        (Rarity::Gold, "金卡"),
    ]
    .into_iter()
    .find(|(_, l)| *l == s)
    .map(|(r, _)| r)
}

fn opt_str(v: Option<u8>) -> String {
    v.map_or_else(|| "—".to_owned(), |k| k.to_string())
}

fn fmt_thousands(mut n: usize) -> String {
    let mut parts = Vec::new();
    loop {
        if n < 1000 {
            parts.push(n.to_string());
            break;
        }
        parts.push(format!("{:03}", n % 1000));
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

#[cfg(test)]
mod tests {
    //! 筛选逻辑单测：真实 data/ 全量加载，断言各条件组口径（含决策 #32/#33）。
    use super::*;
    use kz_core::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    };

    fn data() -> OfficialData {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let cards = load_official_from_reader(
            std::fs::File::open(root.join("官方导出_official/cards.jsonl")).expect("cards"),
        )
        .expect("解析 cards");
        let relations = load_relations_from_reader(
            std::fs::File::open(root.join("官方导出_official/relations.jsonl")).expect("rels"),
        )
        .expect("解析 relations");
        let hqs = load_hq_placeholders_from_reader(
            std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs"),
        )
        .expect("解析 hqs");
        OfficialData::build(cards, relations, hqs).expect("索引")
    }

    fn hit_count(page: &CardsPage, data: &OfficialData) -> usize {
        data.cards.iter().filter(|c| page.matches(c)).count()
    }

    #[test]
    fn filter_counts_match_data_facts() {
        let data = data();
        let mut page = CardsPage::new(&data);
        assert_eq!(hit_count(&page, &data), 1745, "无筛选=全部");
        page.pools.insert("可构筑".into());
        assert_eq!(hit_count(&page, &data), 1612, "卡池=可构筑 → 官方卡");
        page.pools.clear();
        page.pools.insert("老兵".into());
        assert_eq!(hit_count(&page, &data), 44, "卡池=老兵");
        page.pools.clear();
        page.pools.insert("衍生物".into());
        assert_eq!(hit_count(&page, &data), 89, "卡池=衍生物");
        page.pools.clear();
        page.status.insert("预备".into());
        assert_eq!(hit_count(&page, &data), 712, "现役=预备（决策 #33）");
        page.status.clear();
        page.category = CatFilter::Unit;
        let units = data
            .cards
            .iter()
            .filter(|c| c.card_type.ends_with("单位"))
            .count();
        assert_eq!(hit_count(&page, &data), units, "类别=单位");
        page.category = CatFilter::All;
        page.branches.insert("步兵单位".into());
        let inf = data
            .cards
            .iter()
            .filter(|c| c.card_type == "步兵单位")
            .count();
        assert_eq!(hit_count(&page, &data), inf, "兵种=步兵单位");
        page.branches.clear();
        page.nations.insert(Nation::Germany);
        page.invert = true;
        assert_eq!(
            hit_count(&page, &data),
            1745 - 293,
            "反选德国 = 排除 293 张"
        );
    }

    #[test]
    fn search_matches_name_and_text() {
        let data = data();
        let mut page = CardsPage::new(&data);
        page.search = "T-34".into();
        let n = hit_count(&page, &data);
        assert!(n > 0 && n < 1745, "搜索 T-34 应有命中且非全量（实得 {n}）");
        page.search = "绝不出现这个词组xyzq".into();
        assert_eq!(hit_count(&page, &data), 0, "无结果空态前置条件");
    }
}
