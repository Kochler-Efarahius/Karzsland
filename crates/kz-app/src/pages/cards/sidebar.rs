//! 卡牌库左筛选栏（C2 拆分：8 个筛选组 + 费用直方图 + 已选 chips 与它们的小控件）。
//!
//! 归属： 的筛选交互与自绘控件；页面装配（show / 内容区 / 列表行）留在 mod.rs。

use egui::{vec2, Color32, Id, Sense, Stroke};

use crate::style;
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::pixel;
use kz_core::{
    cost_bucket, has_relation_flag, rarity_label, sort_series_newest_first, CardEntry,
    CategoryFilter, Dim, Nation, Rarity, RELATION_LABELS,
};

use super::*;

impl CardsPage {
    fn facet_count(
        &self,
        entries: &[CardEntry<'_>],
        skip: Dim,
        keep: impl Fn(&CardEntry<'_>) -> bool,
    ) -> usize {
        entries
            .iter()
            .filter(|e| self.filter.passes_entry_excluding(e, Some(skip)) && keep(e))
            .count()
    }

    // ---------- 左筛选栏 ----------

    pub(super) fn sidebar(
        &mut self,
        ui: &mut egui::Ui,
        entries: &[CardEntry<'_>],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
        // bottom:/bottom2: 取证模式（debug+dev-shot 双门）：跳过前 n 组让折叠线下组块
        // 进入视口。**需求方知情的临时绕过**——egui 0.38 各滚动通道实测到不了底
        // （坑 #29 追记），本模式只服务取证截图，正式运行零影响。
        // 视图与排序组（样机 `.kz-fg.kz-fg-view` 块式：上留白 → 题 → 内容 → 组底线）。
        ui.add_space(style::GROUP_PAD_V);
        ui.label(egui::RichText::new("视图与排序").font(style::label_strong()));
        // C1 + C2（需求方 2026-12-10「两行内容对齐」）：同一 Grid 共享列 x——「列表」左缘
        // 对齐「混合」左缘、「DIY」接第 3 列（样机 02 同构）；按钮 = 自然宽，行 1 第 3 格留空。
        let mut view_clicked: Option<CardView> = None;
        let mut mode_clicked: Option<CardMode> = None;
        egui::Grid::new("kz_view_mode")
            .num_columns(3)
            .spacing([8.0, style::ROW_GAP])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for (v, label) in [(CardView::Grid, "卡片"), (CardView::List, "列表")] {
                        let selected = self.view == v;
                        if seg_btn(ui, Id::unique(("pill", "view", label)), label, selected)
                            .clicked()
                        {
                            view_clicked = Some(v);
                        }
                    }
                    // 编辑器专属：正常 / 限制（置灰）切换；同款无框钮，与下一行 DIY 同一列。
                    if self.show_limit_toggle && limit_toggle(ui, self.limit_mode).clicked() {
                        self.limit_mode = !self.limit_mode;
                    }
                });
                ui.end_row();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    for (m, label) in [
                        (CardMode::Official, "官方"),
                        (CardMode::Mixed, "混合"),
                        (CardMode::Diy, "DIY"),
                    ] {
                        let selected = self.mode == m;
                        if seg_btn(ui, Id::unique(("pill", "mode", label)), label, selected)
                            .clicked()
                        {
                            mode_clicked = Some(m);
                        }
                    }
                });
                ui.end_row();
            });
        if let Some(v) = view_clicked {
            if self.view != v {
                self.view = v;
                self.content_switched_at = ui.ctx().time(); // M-08 淡入起点
            }
        }
        if let Some(m) = mode_clicked {
            if self.mode != m {
                self.mode = m;
                self.content_switched_at = ui.ctx().time();
            }
        }
        // C3：排序（费用 / 名称 / 推出时间——推出时间 = 系列顺序，kz-core SERIES_ORDER）。
        // 样机 `.kz-field.kz-sort`：灰标签 + 下划线式值文本，点击弹选单（egui Popup::menu）。
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("排序")
                    .color(style::DIM)
                    .font(style::side_font()),
            );
            let resp = ui.add(
                egui::Button::new(
                    egui::RichText::new(self.sort.label())
                        .color(style::INK)
                        .font(style::side_font()),
                )
                .frame(false),
            );
            underline(ui, &resp, style::INK);
            egui::Popup::menu(&resp).show(|ui| {
                for k in SortKey::ALL {
                    if ui.selectable_label(self.sort == k, k.label()).clicked() {
                        self.sort = k;
                        ui.close();
                    }
                }
            });
        });
        // 页面行数（网格）/ 列表形式 + 页面列数（列表）——需求方 2026-12-10 返工：
        // 列表视图不显示「页面行数」，换「页面列数」∈[1,4]。内存态，持久化随 T26。
        // T96 返工：数字钮改单行排列 + 无框（需求方；页面列数同款——拍板「同样处理」）。
        match self.view {
            CardView::Grid => {
                // 编辑器（grid_cols_max）按列数自适应，不显示「页面行数」。
                if !self.hide_rows_control {
                    // 单行 6 钮、无框；n = 完全可读行数（末行下露第 n+1 行渐变）。
                    ui.label(
                        egui::RichText::new("页面行数")
                            .color(style::MUTED)
                            .font(style::side_font()),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        for n in 1..=6usize {
                            let selected = self.rows == n;
                            if seg_btn(
                                ui,
                                Id::unique(("pill", "rows", n)),
                                &n.to_string(),
                                selected,
                            )
                            .clicked()
                            {
                                self.rows = n;
                            }
                        }
                    });
                }
            }
            CardView::List => {
                // 列表形式（舒展 = 现行 8 列带表头；紧凑 = 无表头三列 + 池标记行）。
                // 设置可选「舒展 / 紧凑」随 T82（产品文档 §3.10），本页先内存态。
                ui.label(
                    egui::RichText::new("列表形式")
                        .color(style::MUTED)
                        .font(style::side_font()),
                );
                ui.horizontal_wrapped(|ui| {
                    for (f, label) in [(ListForm::Spacious, "舒展"), (ListForm::Compact, "紧凑")]
                    {
                        let selected = self.list_form == f;
                        if seg_btn(ui, Id::unique(("pill", "form", label)), label, selected)
                            .clicked()
                        {
                            self.list_form = f;
                        }
                    }
                });
                ui.label(
                    egui::RichText::new("页面列数")
                        .color(style::MUTED)
                        .font(style::side_font()),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    for n in 1..=LIST_TILED_COLS_MAX {
                        let selected = self.list_cols == n;
                        if seg_btn(
                            ui,
                            Id::unique(("pill", "lcols", n)),
                            &n.to_string(),
                            selected,
                        )
                        .clicked()
                        {
                            self.list_cols = n;
                        }
                    }
                });
            }
        }
        // 反选（功能不动：egui checkbox → 样机分段钮同款开关视觉）。
        if seg_btn(
            ui,
            Id::unique(("toggle", "invert")),
            "反选（排除所选）",
            self.filter.invert,
        )
        .clicked()
        {
            self.filter.invert = !self.filter.invert;
        }
        ui.add_space(2.0);
        // 搜索框 11px（T96 返工「缩小整个字号」）——scope 覆写 Body 字号，不外泄。
        let resp = ui
            .scope(|ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, style::side_font());
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter.search)
                        .desired_width(style::SIDE_FILTER_W - 28.0)
                        .hint_text(
                            egui::RichText::new("搜卡名 / 英文 / 卡牌文本")
                                .color(style::MUTED2)
                                .font(style::side_font()),
                        ),
                )
            })
            .inner;
        underline(ui, &resp, style::INK);
        // 视图与排序组收线（样机视图块 border-bottom hair）。
        group_rule(ui);

        // 命中数（样机 `.kz-fcount`：13px 粗数字 + 「张命中」，块底 hair 线）。
        let total = entries
            .iter()
            .filter(|e| self.filter.matches_entry(e))
            .count();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(fmt_thousands(total)).font(style::count_font()));
            ui.label(egui::RichText::new("张命中").font(style::side_font()));
        });
        group_rule(ui);

        // 类别
        if section(ui, "类别", self.filter.category != CategoryFilter::All) {
            self.filter.category = CategoryFilter::All;
        }
        ui.horizontal_wrapped(|ui| {
            for cat in CategoryFilter::ALL {
                let selected = self.filter.category == cat;
                if seg_btn(
                    ui,
                    Id::unique(("pill", "cat", cat.label())),
                    cat.label(),
                    selected,
                )
                .clicked()
                {
                    self.filter.category = cat;
                }
            }
        });
        group_rule(ui);

        // 兵种（需求方 2026-12-10）：2 列排布——第一列 步兵 / 坦克 / 火炮，第二列 战斗机 / 轰炸机；
        // 未来新增兵种按列序接在后。
        if section(ui, "兵种", !self.filter.branches.is_empty()) {
            self.filter.branches.clear();
        }
        let opts = self.branch_opts.clone();
        const BRANCH_ORDER: [&str; 5] = [
            "步兵单位",
            "战斗机单位",
            "坦克单位",
            "轰炸机单位",
            "火炮单位",
        ];
        let mut ordered: Vec<_> = BRANCH_ORDER
            .iter()
            .filter_map(|p| opts.iter().find(|(_, f)| f == p))
            .cloned()
            .collect();
        for o in &opts {
            if !ordered.iter().any(|(_, f)| f == &o.1) {
                ordered.push(o.clone());
            }
        }
        // T96 返工：样式换套装行模样（无框文本行、计数右贴；需求方拍板），列序保持今早 2 列。
        let branch_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_branch")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, (label, full)) in ordered.iter().enumerate() {
                    let n =
                        self.facet_count(entries, Dim::Branch, |e| e.card_type() == full.as_str());
                    let selected = self.filter.branches.contains(full);
                    if series_row(
                        ui,
                        Id::unique(("pill", "branch", full)),
                        branch_cell_w,
                        label,
                        n,
                        selected,
                        None,
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.branches.remove(full);
                        } else {
                            self.filter.branches.insert(full.clone());
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 费用柱状图
        if section(ui, "费用", !self.filter.costs.is_empty()) {
            self.filter.costs.clear();
        }
        let opts = self.cost_opts.clone();
        self.histogram(ui, entries, &opts);
        group_rule(ui);

        // 国家（C11 / T19：主国 5 + 盟国 5 各一行 5 列，中立独占一行；DIY 国家随 M9 数据源
        // 从第 4 行起接—— NationGrid 行布局由调用方给，不写死）。图标走 kz-media 后台解码。
        // T35：编辑器用 `nation_rows` 覆盖成主/盟/中立一行（决策 #81）。
        if section(ui, "国家", !self.filter.nations.is_empty()) {
            self.filter.nations.clear();
        }
        // facet 计数先算进局部表、选中集克隆：count/selected 持局部借用，
        // on_toggle 才能拿到 &mut self.filter（借位互不交叠）。
        let rows = self.nation_rows.clone().unwrap_or_else(|| {
            vec![
                NationRow {
                    nations: vec![
                        Nation::Germany,
                        Nation::UnitedKingdom,
                        Nation::Japan,
                        Nation::SovietUnion,
                        Nation::UnitedStates,
                    ],
                    wide: false,
                    locked: false,
                },
                NationRow {
                    nations: vec![
                        Nation::France,
                        Nation::Italy,
                        Nation::Poland,
                        Nation::Finland,
                        Nation::Anzac,
                    ],
                    wide: false,
                    locked: false,
                },
                NationRow {
                    nations: vec![Nation::Neutral],
                    wide: true,
                    locked: false,
                },
            ]
        });
        let nations_all: Vec<Nation> = rows
            .iter()
            .flat_map(|r| r.nations.iter().copied())
            .collect();
        let counts: std::collections::HashMap<Nation, usize> = nations_all
            .iter()
            .map(|&n| {
                (
                    n,
                    self.facet_count(entries, Dim::Nation, |e| e.nation() == n),
                )
            })
            .collect();
        let selected = self.filter.nations.clone();
        NationGrid {
            cell_h: crate::widgets::nation_grid::CELL_H,
            show_count: true,
            rows,
            selected: &selected,
            count: &|n| counts.get(&n).copied().unwrap_or(0),
            tag: &|_| None,
        }
        .show(ui, media, icon_dir, &mut |n| {
            if self.filter.nations.contains(&n) {
                self.filter.nations.remove(&n);
            } else {
                self.filter.nations.insert(n);
            }
        });
        group_rule(ui);

        // 稀有度（需求方 2026-12-10）：2 行 2 列——第一列 金卡 / 银卡，第二列 铜卡 / 铁卡。
        if section(ui, "稀有度", !self.filter.rarities.is_empty()) {
            self.filter.rarities.clear();
        }
        // T96 返工：样式换套装行模样（无框行 + 色点 + 计数右贴；需求方拍板），列序保持今早 2 列。
        let rarities = [Rarity::Gold, Rarity::Iron, Rarity::Silver, Rarity::Bronze];
        let rarity_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_rarity")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, r) in rarities.into_iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Rarity, |e| e.rarity() == r);
                    let selected = self.filter.rarities.contains(&r);
                    if series_row(
                        ui,
                        Id::unique(("pill", "rarity", rarity_label(r))),
                        rarity_cell_w,
                        rarity_label(r),
                        n,
                        selected,
                        rarity_dot(r),
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.rarities.remove(&r);
                        } else {
                            self.filter.rarities.insert(r);
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 套装（需求方 2026-12-10）：2 列排布、正式系列按推出时间新 → 旧。
        // 样机口径（需求方拍板按图）：衍生物 / 中立不进套装组——它们在关系 / 国家组仍可筛。
        if section(ui, "套装", !self.filter.series.is_empty()) {
            self.filter.series.clear();
        }
        let mut opts = self.series_opts.clone();
        sort_series_newest_first(&mut opts);
        opts.retain(|s| s != "衍生物" && s != "中立");
        let cell_w = (ui.available_width() - 8.0) / 2.0; // setlist 列距 8
        egui::Grid::new("kz_series")
            .num_columns(2)
            .spacing([8.0, 2.0]) // 样机 `.kz-setlist { gap: 2px 8px }`
            .show(ui, |ui| {
                for (i, s) in opts.iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Series, |e| e.series() == s.as_str());
                    let selected = self.filter.series.contains(s);
                    if series_row(
                        ui,
                        Id::unique(("pill", "series", s)),
                        cell_w,
                        s,
                        n,
                        selected,
                        None,
                        i == 0, // 推出时间最新（排序首位）→「最新」标
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.series.remove(s);
                        } else {
                            self.filter.series.insert(s.clone());
                        }
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);

        // 现役状态（决策 #33：活跃/预备均可构筑，仅作筛选项）。组名 / 语义 / 多选逻辑不动；
        // 皮 = 样机分段钮（kz-tg，无计数——样机口径）。
        if section(ui, "现役状态", !self.filter.status.is_empty()) {
            self.filter.status.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["活跃", "预备"] {
                let selected = self.filter.status.contains(key);
                if seg_btn(ui, Id::unique(("pill", "status", key)), key, selected).clicked() {
                    if selected {
                        self.filter.status.remove(key);
                    } else {
                        self.filter.status.insert(key.to_owned());
                    }
                }
            }
        });
        group_rule(ui);

        // 卡池。同上：结构不动，皮 = 分段钮。
        if section(ui, "卡池", !self.filter.pools.is_empty()) {
            self.filter.pools.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["可构筑", "老兵", "衍生物"] {
                let selected = self.filter.pools.contains(key);
                if seg_btn(ui, Id::unique(("pill", "pool", key)), key, selected).clicked() {
                    if selected {
                        self.filter.pools.remove(key);
                    } else {
                        self.filter.pools.insert(key.to_owned());
                    }
                }
            }
        });
        group_rule(ui);

        // 关系（C10：从属 / 老兵 / 衍生物——mirror 旧库 RELATION_ORDER，T16 步骤 6）。
        // 皮 = 套装行模样（T96 返工：需求方拍板「做 A2 模样的替换」= 左侧栏第 2 条的套装模样）。
        if section(ui, "关系", !self.filter.relations.is_empty()) {
            self.filter.relations.clear();
        }
        let rel_cell_w = (ui.available_width() - 8.0) / 2.0;
        egui::Grid::new("kz_relation")
            .num_columns(2)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                for (i, label) in RELATION_LABELS.into_iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Relation, |e| match e {
                        CardEntry::Official(c) => has_relation_flag(c, label),
                        CardEntry::Diy(_) => false,
                    });
                    let selected = self.filter.relations.contains(label);
                    if series_row(
                        ui,
                        Id::unique(("pill", "rel", label)),
                        rel_cell_w,
                        label,
                        n,
                        selected,
                        None,
                        false,
                    )
                    .clicked()
                    {
                        if selected {
                            self.filter.relations.remove(label);
                        } else {
                            self.filter.relations.insert((*label).to_owned());
                        }
                    }
                    // 与兵种/稀有度/套装同款：偶数序换行（尾行由 Grid 收尾——不写 end_row
                    // 时所有格子挤进第 1 行、超出 num_columns 的格子不可见，bottom2 实拍抓到）。
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        group_rule(ui);
    }

    fn histogram(&mut self, ui: &mut egui::Ui, entries: &[CardEntry<'_>], opts: &[u8]) {
        let counts: Vec<(u8, usize)> = opts
            .iter()
            .map(|&k| {
                (
                    k,
                    self.facet_count(entries, Dim::Cost, |e| cost_bucket(e.cost()) == Some(k)),
                )
            })
            .collect();
        let max = counts.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
        const COL_W: f32 = 26.0;
        const BAR_AREA: f32 = 24.0;
        /// 柱色 rgba(0,0,0,.2)（样机 `.kz-fbar i`）。
        const BAR_COLOR: egui::Color32 = egui::Color32::from_black_alpha(51);
        // 需求方 2026-12-10：费用 = 2 行 6 列（现数据 12 桶正好；未来新桶自动落到第 3 行）。
        // 不用 Grid：其列宽吃 interact_size.x（默认 40）下限，6 列超出侧栏会裁掉末列——
        // 用 horizontal 行 + chunks(6)，间距改在行闭包内不外泄。
        for chunk in counts.chunks(6) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (cost, n) in chunk {
                    let selected = self.filter.costs.contains(cost);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(COL_W, BAR_AREA + 32.0), Sense::click());
                    let painter = ui.painter_at(rect);
                    // 柱（样机 `.kz-fbar`）：宽 18、底对齐、高度∝计数；选中 = ink。
                    let bar_h = if *n > 0 {
                        3.0 + (BAR_AREA - 3.0) * (*n as f32 / max as f32)
                    } else {
                        0.0
                    };
                    let bar = egui::Rect::from_min_size(
                        egui::pos2(rect.center().x - 9.0, rect.top() + BAR_AREA - bar_h),
                        Vec2::new(18.0, bar_h),
                    );
                    painter.rect_filled(bar, 0.0, if selected { style::INK } else { BAR_COLOR });
                    // 标注顺序 = 需求方 2026-12-10 拍板「按图」：费用在上（选中加粗 ink）、
                    // 张数在下（10px 小字）——样机 `.kz-fbar` 的 `<b>费用</b><small>张数</small>`。
                    painter.text(
                        egui::pos2(rect.center().x, rect.top() + BAR_AREA + 8.0),
                        Align2::CENTER_CENTER,
                        if *cost == kz_core::COST_BUCKET_MAX {
                            "12+".to_owned()
                        } else {
                            cost.to_string()
                        },
                        if selected {
                            style::side_font_strong()
                        } else {
                            style::side_font()
                        },
                        if selected { style::INK } else { style::DIM },
                    );
                    painter.text(
                        egui::pos2(rect.center().x, rect.top() + BAR_AREA + 24.0),
                        Align2::CENTER_CENTER,
                        n.to_string(),
                        style::label_xs(),
                        style::DIM,
                    );
                    if resp.clicked() {
                        if selected {
                            self.filter.costs.remove(cost);
                        } else {
                            self.filter.costs.insert(*cost);
                        }
                    }
                }
            });
        }
    }

    // ---------- chips + 内容区（视图分发） ----------

    pub(super) fn active_chips(&self) -> Vec<(Dim, String, String)> {
        let f = &self.filter;
        let mut chips = Vec::new();
        if !f.search.is_empty() {
            let v = f.search.clone();
            chips.push((Dim::Search, format!("搜索 {v}"), v));
        }
        if f.category != CategoryFilter::All {
            chips.push((
                Dim::Category,
                format!("类别 {}", f.category.label()),
                String::new(),
            ));
        }
        for b in &f.branches {
            chips.push((
                Dim::Branch,
                format!("兵种 {}", b.trim_end_matches("单位")),
                b.clone(),
            ));
        }
        for c in &f.costs {
            let label = if *c == kz_core::COST_BUCKET_MAX {
                "12+".to_owned()
            } else {
                c.to_string()
            };
            chips.push((Dim::Cost, format!("费用 {label}"), c.to_string()));
        }
        for n in &f.nations {
            chips.push((
                Dim::Nation,
                format!("国家 {}", nation_label(*n)),
                nation_label(*n).to_owned(),
            ));
        }
        for r in &f.rarities {
            chips.push((
                Dim::Rarity,
                format!("稀有度 {}", rarity_label(*r)),
                rarity_label(*r).to_owned(),
            ));
        }
        for s in &f.series {
            chips.push((Dim::Series, format!("套装 {s}"), s.clone()));
        }
        for s in &f.status {
            chips.push((Dim::Status, format!("现役 {s}"), s.clone()));
        }
        for s in &f.pools {
            chips.push((Dim::Pool, format!("卡池 {s}"), s.clone()));
        }
        for s in &f.relations {
            chips.push((Dim::Relation, format!("关系 {s}"), s.clone()));
        }
        chips
    }
}

/// 筛选组题（样机 `.kz-fg h4`）：粗题 + 「清除」**恒显**（灰字 hover 下划线；未激活时点了
/// 是空操作）。组块结构 = 本函数（上留白 + 题行 + 题下距）→ 组内容 → `group_rule()`（组底线）。
fn section(ui: &mut egui::Ui, title: &str, active: bool) -> bool {
    let mut cleared = false;
    ui.add_space(style::GROUP_PAD_V);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(style::side_font_strong()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let clear = ui.add(
                egui::Button::new(
                    egui::RichText::new("清除")
                        .color(style::DIM)
                        .font(style::side_font()),
                )
                .frame(false),
            );
            if clear.hovered() {
                underline(ui, &clear, style::INK);
            }
            if clear.clicked() && active {
                cleared = true;
            }
        });
    });
    ui.add_space(style::GROUP_TITLE_GAP);
    cleared
}

/// 组底 1px hair 分隔线（样机 `.kz-fg { border-bottom: 1px solid var(--hair) }`）。
/// 每组内容渲染完后调用一次（命中数块同样收线）。
fn group_rule(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, style::HAIR);
}

/// 分段钮（样机 `.kz-tg`）：22px 高（T96 返工压密）、无边框、hover 内底线、选中黑底白字。
/// 视图 / 模式 / 类别 / 现役状态 / 卡池 / 反选 / 列表形式 / 页面行数 / 页面列数用。
fn seg_btn(ui: &mut egui::Ui, id: Id, label: &str, selected: bool) -> egui::Response {
    let t = anim::toggle(ui.ctx(), id, selected, style::MOTION_MICRO);
    let font = style::side_font();
    let text_color = style::INK.lerp_to_gamma(style::ON_INK, t);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text_color);
    let w = galley.size().x + 24.0; // padding 0 12（样机 .kz-tg）
    let (rect, resp) = ui.allocate_exact_size(vec2(w, style::CHIP_H), egui::Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, style::BG.lerp_to_gamma(style::INK, t));
    if resp.hovered() && t < 1.0 {
        // hover = 内底 1px ink 线（样机 `box-shadow: inset 0 -1px 0 var(--ink)`）。
        let y = rect.bottom() - 1.0;
        pixel::line(
            &p,
            [pos2(rect.left() + 6.0, y), pos2(rect.right() - 6.0, y)],
            Stroke::new(1.0, anim::fade(style::INK, 1.0 - t)),
        );
    }
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    resp
}

/// 限制钮左右内边距（= 让色块与下一行 3 字母「DIY」钮同宽；见 [`limit_toggle`]）。
const LIMIT_PAD: f32 = 8.5;

/// 「正常 / 限制」切换钮（编辑器候选区）：与所在行「卡片 / 列表」同款无框钮，
/// 只保留特殊色——限制 = 黄底白字（默认，违规置灰），正常 = 白底黑字（取消置灰）；
/// 颜色随切换微档过渡，hover 底线同款。规则仍在点击时拦截——本钮只影响显示（决策 #90）。
fn limit_toggle(ui: &mut egui::Ui, limit: bool) -> egui::Response {
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("kz_limit_toggle"),
        limit,
        style::MOTION_MICRO,
    );
    let bg = style::BG.lerp_to_gamma(style::DECK_GOLD, t);
    let fg = style::INK.lerp_to_gamma(style::ON_INK, t);
    let label = if limit { "限制" } else { "正常" };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), style::side_font(), fg);
    // 内边距 8.5（同排 seg_btn 是 12）：色块宽度与下一行「DIY」钮等宽、左右对称罩住它
    //（需求方 2026-12-14；实测 46 → 39，与 DIY 盒 39 对齐）。
    let w = galley.size().x + LIMIT_PAD * 2.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, style::CHIP_H), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, bg);
    if resp.hovered() {
        let y = rect.bottom() - 1.0;
        pixel::line(
            &p,
            [pos2(rect.left() + 6.0, y), pos2(rect.right() - 6.0, y)],
            Stroke::new(1.0, fg),
        );
    }
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("正常/限制（当前{}）", if limit { "限制" } else { "正常" }),
        )
    });
    resp
}

/// 套装行（样机 `.kz-srow` + `.kz-setlist` 2 列网格）：无边框文本行、[色点] 名称左 +
/// 「最新」黑底小标（首行）+ 计数右贴 dim；hover 1px ink 框；选中黑底白字（标反白）。
/// T96 返工：兵种 / 稀有度 / 关系统一换此模样（需求方拍板「做 A2 模样的替换」）；
/// 稀有度色点随行（`.kz-dot` 9×9 四档黑白灰）。
#[allow(clippy::too_many_arguments)]
fn series_row(
    ui: &mut egui::Ui,
    id: Id,
    cell_w: f32,
    label: &str,
    count: usize,
    selected: bool,
    dot: Option<(Color32, Option<Color32>)>,
    is_new: bool,
) -> egui::Response {
    let t = anim::toggle(ui.ctx(), id, selected, style::MOTION_MICRO);
    let name_color = style::INK.lerp_to_gamma(style::ON_INK, t);
    let count_color = style::DIM.lerp_to_gamma(style::DIMW, t);
    let name_g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), style::side_font(), name_color);
    let count_g = ui
        .painter()
        .layout_no_wrap(count.to_string(), style::label_xs(), count_color);
    let (rect, resp) = ui.allocate_exact_size(vec2(cell_w, style::CHIP_H), egui::Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, style::BG.lerp_to_gamma(style::INK, t));
    if resp.hovered() && t < 1.0 {
        pixel::stroke_rect(
            &p,
            rect,
            Stroke::new(1.0, style::INK),
            egui::StrokeKind::Inside,
        );
    }
    let cy = rect.center().y;
    let mut name_x = rect.left() + 8.0;
    if let Some((fill, ring)) = dot {
        let c = pos2(name_x + 4.5, cy);
        p.circle_filled(c, 4.5, fill);
        if let Some(ring) = ring {
            p.circle_stroke(c, 4.5, Stroke::new(1.0, ring));
        }
        name_x += 9.0 + 5.0;
    }
    p.galley(
        pos2(name_x, rect.top() + (style::CHIP_H - name_g.size().y) * 0.5),
        name_g.clone(),
        name_color,
    );
    let x = name_x + name_g.size().x + 5.0;
    if is_new {
        // 「最新」标（样机 `.kz-srow em`：10px 黑底白字 padding 1px 4px；选中行反白——
        // 底 INK→BG、字 BG→INK，两处 lerp 方向相反，T96 实拍曾写同向致黑底黑字不可见）。
        let tag_g = ui.painter().layout_no_wrap(
            "最新".to_owned(),
            style::label_xs(),
            style::BG.lerp_to_gamma(style::INK, t),
        );
        let tag_rect = Rect::from_min_size(pos2(x, cy - 8.0), vec2(tag_g.size().x + 8.0, 16.0));
        p.rect_filled(tag_rect, 0.0, style::INK.lerp_to_gamma(style::BG, t));
        p.galley(
            pos2(tag_rect.left() + 4.0, cy - tag_g.size().y * 0.5),
            tag_g,
            style::BG,
        );
    }
    p.galley(
        pos2(
            rect.right() - 8.0 - count_g.size().x,
            rect.top() + (style::CHIP_H - count_g.size().y) * 0.5,
        ),
        count_g,
        count_color,
    );
    resp
}

/// 稀有度点（样机 `.kz-dot` 四档黑白灰：铁=黑 / 铜=黑 62% / 银=黑 34% / 金=白底黑圈）。
fn rarity_dot(r: Rarity) -> Option<(Color32, Option<Color32>)> {
    match r {
        Rarity::Iron => Some((style::INK, None)),
        Rarity::Bronze => Some((Color32::from_black_alpha(158), None)),
        Rarity::Silver => Some((Color32::from_black_alpha(87), None)),
        Rarity::Gold => Some((style::BG, Some(style::INK))),
    }
}
