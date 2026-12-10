//! 卡牌库页（方案 A）：左筛选栏（pill+计数 / 费用柱状图 / 国家格）+ 筛选 chips +
//! 真卡图瓦片网格 / 列表双形式（舒展 / 紧凑，T17 + 需求方 2026-12-10 返工）+ 右详情面板。
//! 数据源 = 官方 + DIY 列表按模式合成（T18；DIY 列表 M9 前为空，App 层传入）。
//! 事实源：旧库 redesign/shots/A/02-cards.png、04-cards-filter.png + schemes/A.css（决策 #34）；
//! 列表样式 = 旧库 live.css 中性表 + 需求方拍板（核心三列 + 次要列按优先级收起；舒展 / 紧凑）。
//! 筛选 / 排序 / 搜索逻辑在 kz-core::filter（T16 下沉，T91 / T22 复用）。

use egui::{vec2, Align2, Id, Rect, ScrollArea, Sense, Stroke, Vec2};

use super::Page;
use crate::style;
use crate::widgets::anim;
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::overlay::{centered_target, Overlay};
use kz_core::{
    cost_bucket, has_relation_flag, nation_label, rarity_label, sort_entry_hits,
    sort_series_newest_first, CardEntry, Category, CategoryFilter, Dim, DiyCard, FilterState,
    Nation, OfficialData, Rarity, SortKey, RELATION_LABELS,
};
use kz_media::CardMedia;

/// 左右侧栏等宽（需求方 2026-12-10 返工：宽 = 详情卡图 208 + 内边距 36，图满框无灰边；
/// 单一常量 = 单一事实源，左右同步）。
// 侧栏宽度 = style::SIDE_FILTER_W（左 253）/ style::SIDE_DETAIL_W（右 340）——决策 #49，
// 左右不再共用一个常量（T19 返工二曾并为单一 SIDE_W=244，与样机 .side.detail 340 冲突）。
const GAP: f32 = 8.0;
/// 卡图原始比例（416×585）。
const IMG_RATIO: f32 = 585.0 / 416.0;
/// 露出行可见高度占整卡高的比例（第 n+1 行顶部露出 + 渐变——需求方 2026-12-10）。
const PEEK_FRACTION: f32 = 0.3;

/// ===== 列表视图参数（T17；样式口径 = 旧库 live.css 中性表：列距 10、缩略图 26×37）=====
const LIST_ROW_PAD_H: f32 = 10.0;
const LIST_COL_GAP: f32 = 10.0;
const LIST_THUMB_W: f32 = 26.0;
const LIST_THUMB_H: f32 = 37.0;
/// 行间距（需求方 2026-12-10 返工：图片大小不变，行距缩到图片上下留白 ≈ 7px）。
const LIST_ROW_GAP_V: f32 = 7.0;
/// 行高 = 缩略图高 + 行距；表头与行同高（舒展表头是滚动区第一行，随内容滚动——旧版同构）。
const LIST_ROW_H: f32 = LIST_THUMB_H + LIST_ROW_GAP_V;
/// 名称列最小宽（极端窄窗允许压到 6 成，仍不收列）。
const LIST_NAME_MIN_W: f32 = 120.0;
/// 核心列数：K 费 / 缩略图 / 名称（需求方 2026-12-10 拍板，永不收起）。
const LIST_CORE_COLS: usize = 3;
/// 页面列数上限（需求方 2026-12-10 返工：列表视图 ∈[1,4]，按钮 2 行 2 列）。
const LIST_TILED_COLS_MAX: usize = 4;
/// 紧凑单元格最小宽（名称区还剩省略号兜底，极端窄窗不崩）。
const COMPACT_CELL_MIN_W: f32 = 140.0;

/// 视图（C1：「卡片」「列表」两枚按钮，选中黑底）。内存态（任务卡：本次运行内记住），持久化随 T26。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum CardView {
    #[default]
    Grid,
    List,
}

/// 模式三态（C2 / T18）：官方 / 混合 / DIY。DIY 列表 M9 前为空（产品文档 14：空态 + 入口）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum CardMode {
    #[default]
    Official,
    Mixed,
    Diy,
}

/// 列表形式（需求方 2026-12-10 返工）：舒展 = 现行 8 列带表头（定名「舒展」）；
/// 紧凑 = 无表头三列（图 / K / 名称 + 池标记行）。设置项随 T82（本页先内存态）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum ListForm {
    #[default]
    Spacious,
    Compact,
}

/// 列表列键（渲染分发用；加列改 `LIST_COLS` 一张表，T18 DIY 字段、T44 导出列表可复用）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListColKey {
    Cost,
    Thumb,
    Name,
    Type,
    Nation,
    Rarity,
    Series,
    AtkDef,
}

/// 列表列定义：标题、最小宽、收起优先级（越大越先收；0 = 核心列永不收）。
#[derive(Clone, Copy, Debug)]
struct ListCol {
    key: ListColKey,
    title: &'static str,
    min_w: f32,
    collapse_prio: u8,
}

/// 列表列定义表（需求方 2026-12-10 拍板）：核心 = K 费 / 缩略图 / 名称（行貌「图片 / 5K /
/// T-34 1942」）；次要列宽窗口显示、窄窗口按优先级收起（攻/防 → 套装 → 稀有度 → 国家 → 类型）。
const LIST_COLS: [ListCol; 8] = [
    ListCol {
        key: ListColKey::Cost,
        title: "K",
        min_w: 28.0,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Thumb,
        title: "",
        min_w: LIST_THUMB_W,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Name,
        title: "名称",
        min_w: LIST_NAME_MIN_W,
        collapse_prio: 0,
    },
    ListCol {
        key: ListColKey::Type,
        title: "类型",
        min_w: 52.0,
        collapse_prio: 1,
    },
    ListCol {
        key: ListColKey::Nation,
        title: "国家",
        min_w: 44.0,
        collapse_prio: 2,
    },
    ListCol {
        key: ListColKey::Rarity,
        title: "稀有度",
        min_w: 44.0,
        collapse_prio: 3,
    },
    ListCol {
        key: ListColKey::Series,
        title: "套装",
        min_w: 64.0,
        collapse_prio: 4,
    },
    ListCol {
        key: ListColKey::AtkDef,
        title: "攻 / 防",
        min_w: 56.0,
        collapse_prio: 5,
    },
];

/// 按可用宽收起次要列：总最小宽装不下时，从 `collapse_prio` 最大的列开始收，直到只剩核心列。
fn visible_cols(avail_w: f32) -> Vec<ListCol> {
    let needed = |cols: &[ListCol]| {
        cols.iter().map(|c| c.min_w).sum::<f32>()
            + 2.0 * LIST_ROW_PAD_H
            + (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP
    };
    let mut cols: Vec<ListCol> = LIST_COLS.to_vec();
    while needed(&cols) > avail_w && cols.len() > LIST_CORE_COLS {
        let drop = cols
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| c.collapse_prio)
            .map(|(i, _)| i)
            .expect("列表列非空");
        cols.remove(drop);
    }
    cols
}

/// 列布局：返回 (列, 相对行左缘的 x, 宽)。名称列吃剩余宽度，其余列按最小宽。
fn list_layout(cols: &[ListCol], avail_w: f32) -> Vec<(ListCol, f32, f32)> {
    let fixed: f32 = cols
        .iter()
        .filter(|c| c.key != ListColKey::Name)
        .map(|c| c.min_w)
        .sum();
    let gaps = (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP;
    let name_w = (avail_w - 2.0 * LIST_ROW_PAD_H - fixed - gaps).max(LIST_NAME_MIN_W * 0.6);
    let mut x = LIST_ROW_PAD_H;
    cols.iter()
        .map(|c| {
            let w = if c.key == ListColKey::Name {
                name_w
            } else {
                c.min_w
            };
            let pos = (*c, x, w);
            x += w + LIST_COL_GAP;
            pos
        })
        .collect()
}

#[derive(Default)]
pub struct CardsPage {
    pub filter: FilterState,
    sort: SortKey,
    /// 页面行数 n∈[1,6]（仅网格视图）：完全可读行数；瓦片宽按可视高反推，不写死。
    rows: usize,
    /// 页面列数 ∈[1,4]（仅列表视图，需求方 2026-12-10 返工）：并列列表份数，2 行 2 列按钮。
    list_cols: usize,
    /// 列表形式（舒展 / 紧凑，需求方 2026-12-10 返工）。
    list_form: ListForm,
    /// 模式三态（C2 / T18）。
    mode: CardMode,
    /// 视图（C1：卡片 / 列表，内存态）。
    view: CardView,
    /// 本次视图 / 模式切换时刻（M-08 内容区淡入起点；0 = 启动即满透明度）。
    content_switched_at: f64,
    selected: Option<String>,
    /// 详情面板当前卡键（打开 / 换卡 → M-05 内容淡入起点）。
    detail_key: Option<String>,
    detail_switched_at: f64,
    /// 页面 → App 提示（复制成功 / 「后续里程碑接入」）：main.rs 每帧取走并 toast。
    pub notice: Option<(crate::widgets::toast::Kind, String)>,
    /// 放大浮层（T21，M-07：从网格瓦片长到大卡；`from = None` → M-06 淡入上移）。
    zoom: Option<Overlay>,
    /// 选中卡的网格瓦片 rect（放大动效起点；网格渲染时刷新，滚出视野即 None → M-06 兜底）。
    selected_tile_rect: Option<Rect>,
    /// T91：全局搜索点选后要滚动到的卡（用后即清）。
    scroll_to_id: Option<String>,
    /// 页面间跳转请求（DIY 空态「去 DIY 编辑器」等）；main.rs 每帧取走并清空。
    pub requested_page: Option<Page>,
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
        // 费用列 = 费用桶（≥12 并入「12+」，未来更高费用自动并入不加列）。
        let mut cost_opts: Vec<u8> = data
            .cards
            .iter()
            .filter_map(|c| cost_bucket(c.cost))
            .collect();
        cost_opts.sort_unstable();
        cost_opts.dedup();
        Self {
            branch_opts,
            series_opts,
            cost_opts,
            rows: 4,
            list_cols: 1,
            ..Default::default()
        }
    }

    /// 页数据源（T18 步骤 2）：官方 + DIY 列表按模式合成（零拷贝借用；DIY 列表由 App 层传入，
    /// M9 前为空）。不借 `self`——返回值生命周期只挂在 data / diy 上，后续 &mut self 不冲突。
    fn entries<'a>(&self, data: &'a OfficialData, diy: &'a [DiyCard]) -> Vec<CardEntry<'a>> {
        let official = data.cards.iter().map(CardEntry::Official);
        match self.mode {
            CardMode::Official => official.collect(),
            CardMode::Mixed => official.chain(diy.iter().map(CardEntry::Diy)).collect(),
            CardMode::Diy => diy.iter().map(CardEntry::Diy).collect(),
        }
    }

    /// 当前筛选命中数（顶栏收起态计数用，跟随模式）。
    pub fn hit_count(&self, data: &OfficialData, diy: &[DiyCard]) -> usize {
        let entries = self.entries(data, diy);
        entries
            .iter()
            .filter(|e| self.filter.matches_entry(e))
            .count()
    }

    /// 顶栏收起态计数后缀（X4「N 张 · 官方」），跟随当前模式。
    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            CardMode::Official => "张 · 官方",
            CardMode::Mixed => "张 · 混合",
            CardMode::Diy => "张 · DIY",
        }
    }

    /// 关闭详情面板 / 浮层（Esc，快捷键 Action::CloseOverlay 分发进来）。
    /// Esc / 关闭入口（Action::CloseOverlay 分发进来）：放大浮层开着 → 原路缩回（可打断）；
    /// 否则关详情面板。
    pub fn close_overlay(&mut self, now: f64) {
        if let Some(z) = &mut self.zoom {
            let (t, _) = z.progress_at(
                now,
                style::MOTION_FOCUS.open_dur,
                style::MOTION_FOCUS.close_dur,
            );
            z.close(now, t);
        } else {
            self.selected = None;
        }
    }

    /// T91：全局搜索点选一条 → 带入关键词、选中该卡并滚动到它。
    pub fn jump_to(&mut self, query: &str, card_id: &str) {
        self.filter.search = query.to_owned();
        self.selected = Some(card_id.to_owned());
        self.scroll_to_id = Some(card_id.to_owned());
    }

    /// debug 取证钩子（dev-shot 双门）：选中当前条目域第一张卡，供自动快照
    /// 拍详情面板态（`KARZS_DEV_SHOT=select:<名>`，零键盘零前台竞争）。
    #[cfg(all(debug_assertions, feature = "dev-shot"))]
    pub fn debug_select_first(&mut self, data: &OfficialData, diy: &[DiyCard]) {
        if let Some(first) = self.entries(data, diy).first() {
            self.selected = Some(first.id().to_owned());
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        diy: &[DiyCard],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
        let entries = self.entries(data, diy);
        egui::Panel::left("kz_filters")
            .size_range(style::SIDE_FILTER_W..=style::SIDE_FILTER_W)
            .resizable(false)
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // 组内行距 4px（A.css .fgroup；组间 12 由 section() 前置——决策 #49）。
                    ui.spacing_mut().item_spacing = vec2(6.0, style::ROW_GAP);
                    self.sidebar(ui, &entries, icon_dir, media)
                });
            });
        if self.selected.is_some() {
            // M-05：面板打开 / 换卡 → 内容淡入起点（手动时间插值，坑 #19 对策）。
            if self.selected != self.detail_key {
                self.detail_key = self.selected.clone();
                self.detail_switched_at = ui.ctx().time();
            }
            let mut close = false;
            egui::Panel::right("kz_detail")
                .size_range(style::SIDE_DETAIL_W..=style::SIDE_DETAIL_W)
                .resizable(false)
                .show(ui, |ui| {
                    close = self.detail_panel(ui, data, media);
                });
            if close {
                self.selected = None;
            }
        }
        egui::CentralPanel::default().show(ui, |ui| self.content(ui, media, &entries));

        // T21 放大浮层（M-07 焦点动效）：遮罩变暗 + 大卡白边从网格瓦片长到中央；
        // 遮罩 / × / Esc 走同一关闭链（close_overlay），关闭原路缩回、网格选中不变。
        if let Some(z) = self.zoom.as_mut() {
            let (t, done) = z.progress(
                ui.ctx(),
                style::MOTION_FOCUS.open_dur,
                style::MOTION_FOCUS.close_dur,
            );
            let mut finished = done;
            let sel = self.selected.clone();
            if let Some((id, card)) = sel.as_deref().and_then(|i| data.card(i).map(|c| (i, c))) {
                // 遮罩（点击关闭）
                let mask_clicked = Overlay::mask(ui, t);
                // 目标位（居中大卡带白边，按可用区推导）+ 当前位（从瓦片长大 / M-06 上移淡入兜底）
                let target = centered_target(ui.max_rect(), IMG_RATIO, 10.0);
                let cur = match z.from {
                    Some(f) => anim::lerp_rect(f, target, t),
                    None => {
                        let dy = Overlay::rise_offset(t);
                        egui::Rect::from_min_max(
                            egui::pos2(target.min.x, target.min.y + dy),
                            egui::pos2(target.max.x, target.max.y + dy),
                        )
                    }
                };
                let p = ui.painter_at(cur);
                p.rect_filled(cur, 0.0, style::BG); // 白边
                let img = cur.shrink(10.0);
                p.rect_filled(img, 0.0, style::SURFACE2);
                // 全尺寸优先（就绪后无缝替换）；未就绪以半尺寸放大兜底。
                let full = media.full_texture(id, &card.image_rel).cloned();
                let tex = match full {
                    Some(t) => Some(t),
                    None => media.grid_texture(id, &card.image_rel).cloned(),
                };
                if let Some(tex) = tex {
                    let ts = tex.resolution_vec2();
                    let scale = (img.width() / ts.x).min(img.height() / ts.y);
                    let draw = ts * scale;
                    let pos = img.center() - draw * 0.5;
                    p.image(
                        tex.id(),
                        egui::Rect::from_min_size(pos, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
                // 右上 ×
                let x_rect = egui::Rect::from_center_size(
                    egui::pos2(cur.right() - 4.0, cur.top() + 4.0),
                    vec2(30.0, 30.0),
                );
                let xr = ui.allocate_rect(x_rect, Sense::click());
                ui.painter_at(x_rect).text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    "✕",
                    style::label_strong(),
                    style::ON_INK,
                );
                // 底部说明行（C23：卡名 K 费 · 兵种）；黑底条增强对比（toast 同款观感）。
                let cap = format!(
                    "{}  {} · {}",
                    card.name,
                    card.cost
                        .map_or_else(|| "—".to_owned(), |c| format!("{c}K")),
                    card.card_type.trim_end_matches("单位")
                );
                let cap_galley =
                    ui.painter()
                        .layout_no_wrap(cap, style::label_strong(), style::ON_INK);
                let cap_size = cap_galley.size();
                let cap_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        cur.center().x,
                        (cur.bottom() + 24.0).min(ui.max_rect().bottom() - 14.0),
                    ),
                    vec2(cap_size.x + 36.0, cap_size.y + 14.0),
                );
                ui.painter_at(cap_rect).rect_filled(
                    cap_rect,
                    6.0,
                    egui::Color32::from_black_alpha((255.0 * 0.92 * t.clamp(0.0, 1.0)) as u8),
                );
                ui.painter_at(cap_rect).galley(
                    egui::pos2(
                        cap_rect.center().x - cap_size.x * 0.5,
                        cap_rect.center().y - cap_size.y * 0.5,
                    ),
                    cap_galley,
                    style::ON_INK,
                );
                if xr.clicked() || mask_clicked {
                    z.close(ui.ctx().time(), t);
                }
            } else {
                finished = true;
            }
            if finished {
                self.zoom = None;
            }
        }
    }

    // ---------- 筛选逻辑（facet 按维度豁免；实现 = kz-core::filter 条目域） ----------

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

    fn sidebar(
        &mut self,
        ui: &mut egui::Ui,
        entries: &[CardEntry<'_>],
        icon_dir: &std::path::Path,
        media: &mut CardMedia,
    ) {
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
                        if pill(
                            ui,
                            Id::unique(("pill", "view", label)),
                            label,
                            None,
                            selected,
                        )
                        .clicked()
                        {
                            view_clicked = Some(v);
                        }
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
                        if pill(
                            ui,
                            Id::unique(("pill", "mode", label)),
                            label,
                            None,
                            selected,
                        )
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
        // C3：排序下拉（费用 / 名称 / 推出时间——推出时间 = 系列顺序，kz-core SERIES_ORDER）。
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("排序").color(style::MUTED));
            egui::ComboBox::from_id_salt("kz_sort")
                .selected_text(self.sort.label())
                .width(88.0)
                .show_ui(ui, |ui| {
                    for k in SortKey::ALL {
                        let resp = ui.selectable_label(self.sort == k, k.label());
                        if resp.clicked() {
                            self.sort = k;
                        }
                    }
                });
        });
        // 页面行数（网格）/ 列表形式 + 页面列数（列表）——需求方 2026-12-10 返工：
        // 列表视图不显示「页面行数」，换「页面列数」∈[1,4]，按钮 2 行 2 列。内存态，持久化随 T26。
        match self.view {
            CardView::Grid => {
                // 3 列 × 2 行、左对齐；n = 完全可读行数（末行下露第 n+1 行渐变）。
                ui.label(egui::RichText::new("页面行数").color(style::MUTED));
                egui::Grid::new("kz_rows")
                    .num_columns(3)
                    .spacing([6.0, style::ROW_GAP])
                    .show(ui, |ui| {
                        for n in 1..=6usize {
                            let selected = self.rows == n;
                            if pill(
                                ui,
                                Id::unique(("pill", "rows", n)),
                                &n.to_string(),
                                None,
                                selected,
                            )
                            .clicked()
                            {
                                self.rows = n;
                            }
                            if n % 3 == 0 {
                                ui.end_row();
                            }
                        }
                    });
            }
            CardView::List => {
                // 列表形式（舒展 = 现行 8 列带表头；紧凑 = 无表头三列 + 池标记行）。
                // 设置可选「舒展 / 紧凑」随 T82（产品文档 §3.10），本页先内存态。
                ui.label(egui::RichText::new("列表形式").color(style::MUTED));
                ui.horizontal_wrapped(|ui| {
                    for (f, label) in [(ListForm::Spacious, "舒展"), (ListForm::Compact, "紧凑")]
                    {
                        let selected = self.list_form == f;
                        if pill(
                            ui,
                            Id::unique(("pill", "form", label)),
                            label,
                            None,
                            selected,
                        )
                        .clicked()
                        {
                            self.list_form = f;
                        }
                    }
                });
                ui.label(egui::RichText::new("页面列数").color(style::MUTED));
                egui::Grid::new("kz_list_cols")
                    .num_columns(2)
                    .spacing([6.0, style::ROW_GAP])
                    .show(ui, |ui| {
                        for n in 1..=LIST_TILED_COLS_MAX {
                            let selected = self.list_cols == n;
                            if pill(
                                ui,
                                Id::unique(("pill", "lcols", n)),
                                &n.to_string(),
                                None,
                                selected,
                            )
                            .clicked()
                            {
                                self.list_cols = n;
                            }
                            if n % 2 == 0 {
                                ui.end_row();
                            }
                        }
                    });
            }
        }
        ui.checkbox(&mut self.filter.invert, "反选（排除所选）");
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.filter.search)
                .desired_width(style::SIDE_FILTER_W - 28.0)
                .hint_text(egui::RichText::new("搜卡名 / 英文 / 卡牌文本").color(style::MUTED2)),
        );
        underline(ui, &resp, style::LINE);
        // 搜索框 → 命中数 = 组间距（样机 02 口径：命中数是独立块）。
        ui.add_space(style::GROUP_GAP);

        let total = entries
            .iter()
            .filter(|e| self.filter.matches_entry(e))
            .count();
        ui.label(
            egui::RichText::new(format!("{} 张命中", fmt_thousands(total)))
                .font(style::label_strong()),
        );
        ui.add_space(4.0);

        // 类别
        if section(ui, "类别", self.filter.category != CategoryFilter::All) {
            self.filter.category = CategoryFilter::All;
        }
        ui.horizontal_wrapped(|ui| {
            for cat in CategoryFilter::ALL {
                let selected = self.filter.category == cat;
                if pill(
                    ui,
                    Id::unique(("pill", "cat", cat.label())),
                    cat.label(),
                    None,
                    selected,
                )
                .clicked()
                {
                    self.filter.category = cat;
                }
            }
        });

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
        egui::Grid::new("kz_branch")
            .num_columns(2)
            .spacing([6.0, style::ROW_GAP])
            .show(ui, |ui| {
                for (i, (label, full)) in ordered.iter().enumerate() {
                    let n =
                        self.facet_count(entries, Dim::Branch, |e| e.card_type() == full.as_str());
                    let selected = self.filter.branches.contains(full);
                    if pill(
                        ui,
                        Id::unique(("pill", "branch", full)),
                        label,
                        Some(n),
                        selected,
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

        // 费用柱状图
        if section(ui, "费用", !self.filter.costs.is_empty()) {
            self.filter.costs.clear();
        }
        let opts = self.cost_opts.clone();
        self.histogram(ui, entries, &opts);

        // 国家（C11 / T19：主国 5 + 盟国 5 各一行 5 列，中立独占一行；DIY 国家随 M9 数据源
        // 从第 4 行起接—— NationGrid 行布局由调用方给，不写死）。图标走 kz-media 后台解码。
        if section(ui, "国家", !self.filter.nations.is_empty()) {
            self.filter.nations.clear();
        }
        // facet 计数先算进局部表、选中集克隆：count/selected 持局部借用，
        // on_toggle 才能拿到 &mut self.filter（借位互不交叠）。
        let nations_all = [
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
            rows: vec![
                NationRow {
                    nations: nations_all[..5].to_vec(),
                    wide: false,
                },
                NationRow {
                    nations: nations_all[5..10].to_vec(),
                    wide: false,
                },
                NationRow {
                    nations: vec![Nation::Neutral],
                    wide: true,
                },
            ],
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

        // 稀有度（需求方 2026-12-10）：2 行 2 列——第一列 金卡 / 银卡，第二列 铜卡 / 铁卡。
        if section(ui, "稀有度", !self.filter.rarities.is_empty()) {
            self.filter.rarities.clear();
        }
        let rarities = [Rarity::Gold, Rarity::Iron, Rarity::Silver, Rarity::Bronze];
        egui::Grid::new("kz_rarity")
            .num_columns(2)
            .spacing([6.0, style::ROW_GAP])
            .show(ui, |ui| {
                for (i, r) in rarities.into_iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Rarity, |e| e.rarity() == r);
                    let selected = self.filter.rarities.contains(&r);
                    if pill(
                        ui,
                        Id::unique(("pill", "rarity", rarity_label(r))),
                        rarity_label(r),
                        Some(n),
                        selected,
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

        // 套装（需求方 2026-12-10）：2 列排布、正式系列按推出时间新 → 旧（衍生物 / 中立垫底）。
        if section(ui, "套装", !self.filter.series.is_empty()) {
            self.filter.series.clear();
        }
        let mut opts = self.series_opts.clone();
        sort_series_newest_first(&mut opts);
        egui::Grid::new("kz_series")
            .num_columns(2)
            .spacing([6.0, style::ROW_GAP])
            .show(ui, |ui| {
                for (i, s) in opts.iter().enumerate() {
                    let n = self.facet_count(entries, Dim::Series, |e| e.series() == s.as_str());
                    let selected = self.filter.series.contains(s);
                    if pill(ui, Id::unique(("pill", "series", s)), s, Some(n), selected).clicked() {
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

        // 现役状态（决策 #33：活跃/预备均可构筑，仅作筛选项）
        if section(ui, "现役状态", !self.filter.status.is_empty()) {
            self.filter.status.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["活跃", "预备"] {
                let n = self.facet_count(entries, Dim::Status, |e| e.status_key() == key);
                let selected = self.filter.status.contains(key);
                if pill(
                    ui,
                    Id::unique(("pill", "status", key)),
                    key,
                    Some(n),
                    selected,
                )
                .clicked()
                {
                    if selected {
                        self.filter.status.remove(key);
                    } else {
                        self.filter.status.insert(key.to_owned());
                    }
                }
            }
        });

        // 卡池
        if section(ui, "卡池", !self.filter.pools.is_empty()) {
            self.filter.pools.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for key in ["可构筑", "老兵", "衍生物"] {
                let n = self.facet_count(entries, Dim::Pool, |e| e.pool_key() == key);
                let selected = self.filter.pools.contains(key);
                if pill(
                    ui,
                    Id::unique(("pill", "pool", key)),
                    key,
                    Some(n),
                    selected,
                )
                .clicked()
                {
                    if selected {
                        self.filter.pools.remove(key);
                    } else {
                        self.filter.pools.insert(key.to_owned());
                    }
                }
            }
        });

        // 关系（C10：从属 / 老兵 / 衍生物——mirror 旧库 RELATION_ORDER，T16 步骤 6）
        if section(ui, "关系", !self.filter.relations.is_empty()) {
            self.filter.relations.clear();
        }
        ui.horizontal_wrapped(|ui| {
            for label in RELATION_LABELS {
                let n = self.facet_count(entries, Dim::Relation, |e| match e {
                    CardEntry::Official(c) => has_relation_flag(c, label),
                    CardEntry::Diy(_) => false,
                });
                let selected = self.filter.relations.contains(label);
                if pill(
                    ui,
                    Id::unique(("pill", "rel", label)),
                    label,
                    Some(n),
                    selected,
                )
                .clicked()
                {
                    if selected {
                        self.filter.relations.remove(label);
                    } else {
                        self.filter.relations.insert((*label).to_owned());
                    }
                }
            }
        });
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
        const BAR_AREA: f32 = 44.0;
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
                        if *cost == kz_core::COST_BUCKET_MAX {
                            "12+".to_owned()
                        } else {
                            cost.to_string()
                        },
                        style::label(),
                        style::MUTED2,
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

    fn active_chips(&self) -> Vec<(Dim, String, String)> {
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

    /// 当前筛选命中（排序后，条目域）。grid / list 两个视图共用同一份结果（只换渲染）。
    fn hits(&self, entries: &[CardEntry<'_>]) -> Vec<usize> {
        let mut hits: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.filter.matches_entry(e))
            .map(|(i, _)| i)
            .collect();
        sort_entry_hits(entries, &mut hits, self.sort);
        hits
    }

    /// 中央内容：chips 行 + 空态 + 视图分发（M-08：视图 / 模式切换后内容区淡入）。
    fn content(&mut self, ui: &mut egui::Ui, media: &mut CardMedia, entries: &[CardEntry<'_>]) {
        // M-08（T17 起）：视图 / 模式切换后内容区淡入（小档 180ms cubic_out）。手动时间插值——
        // 坑 #19：换盐动画 id 直达目标值会整段跳切；子 Ui 继承 painter opacity
        // （egui 0.38 Ui::new_child 克隆父 painter），ScrollArea 内容一并淡入。可打断：再切一次即重启。
        let ctx = ui.ctx();
        let elapsed = (ctx.time() - self.content_switched_at) as f32;
        let t = (elapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(t));

        // DIY 空态（产品文档 14 / T18 步骤 3）：DIY 模式且库为空 → 空态 + 去 DIY 编辑器入口。
        if self.mode == CardMode::Diy && entries.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("DIY 库为空").color(style::MUTED));
                ui.label(
                    egui::RichText::new("做出第一张 DIY 卡后，它会出现在这里").color(style::MUTED2),
                );
                ui.add_space(8.0);
                if ui.button("去 DIY 编辑器").clicked() {
                    self.requested_page = Some(Page::Diy);
                }
            });
            return;
        }

        let hits = self.hits(entries);

        // chips 行
        let chips = self.active_chips();
        if !chips.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (dim, label, value) in &chips {
                    if chip(ui, label).clicked() {
                        self.filter.remove_value(*dim, value);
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
                    self.filter.clear();
                }
            });
            ui.add_space(2.0);
        }

        if hits.is_empty() {
            ui.add_space(48.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("没有匹配的卡牌").color(style::MUTED));
                if ui.button("清空筛选与搜索").clicked() {
                    self.filter.clear();
                }
            });
            return;
        }

        match self.view {
            CardView::Grid => self.grid_view(ui, media, entries, &hits),
            CardView::List => self.list_view(ui, media, entries, &hits),
        }
    }

    /// 卡片网格视图（原有渲染；条目域，hits 由 content 传入）。
    fn grid_view(
        &mut self,
        ui: &mut egui::Ui,
        media: &mut CardMedia,
        entries: &[CardEntry<'_>],
        hits: &[usize],
    ) {
        // 页面行数（需求方 2026-12-10）：n = 完全可读行数。
        // ①瓦片宽按「可视高 ÷ (n + 露出比)」估；②列数 = 宽度装得下的整数列 + 1，瓦片收窄到正好
        // 铺满——最右列右缘与最左列左缘同样贴边（消除右侧空白）；③末行下第 n+1 行顶部露出并渐变淡出。
        // 若收窄后 n 行放不下（极端窗口），加一列重算，直到 n 行必可完全可读。
        let rows_n = self.rows.clamp(1, 6) as f32;
        let budget_h = ui.available_height();
        let avail_w = ui.available_width();
        let target_w = ((budget_h / (rows_n + PEEK_FRACTION)) - GAP) / IMG_RATIO;
        let mut cols = (((avail_w + GAP) / (target_w + GAP)).floor().max(1.0) as usize) + 1;
        let mut tile_w;
        loop {
            tile_w = ((avail_w - (cols as f32 + 1.0) * GAP) / cols as f32).max(40.0);
            if cols >= 60 || rows_n * (tile_w * IMG_RATIO + GAP) + GAP <= budget_h {
                break;
            }
            cols += 1;
        }
        let row_h = tile_w * IMG_RATIO + GAP;
        let total_rows = hits.len().div_ceil(cols);

        // T91：全局搜索点选 → 滚动到目标卡所在行（用后即清）。
        let mut scroll_row: Option<usize> = None;
        if let Some(id) = self.scroll_to_id.as_deref() {
            if let Some(pos) = hits.iter().position(|&i| entries[i].id() == id) {
                scroll_row = Some(pos / cols);
            }
            self.scroll_to_id = None;
        }

        let mut clicked: Option<String> = None;
        // T21：选中卡瓦片 rect（放大动效起点，滚出视野 = None → M-06 兜底）。
        let mut sel_rect: Option<Rect> = None;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if let Some(r) = scroll_row {
            area = area.scroll_offset(vec2(0.0, r as f32 * row_h));
        }
        let out = area.show_rows(ui, row_h, total_rows, |ui, row_range| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for row in row_range {
                // 顶对齐（horizontal 默认垂直居中，行内元素高度不同会让列间基准错位）
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    let start = row * cols;
                    let end = (start + cols).min(hits.len());
                    for &idx in &hits[start..end] {
                        let (id, crect, was_clicked) =
                            tile(ui, media, &entries[idx], &self.selected, tile_w);
                        if self.selected.as_deref() == Some(id.as_str()) {
                            sel_rect = Some(crect);
                        }
                        if was_clicked {
                            clicked = Some(id);
                        }
                    }
                });
            }
        });
        self.selected_tile_rect = sel_rect;

        // 末行下渐变：透明 → 纸底，盖在露出行顶部之上（提示下方还有卡）。
        let peek = (budget_h - rows_n * row_h)
            .clamp(0.0, tile_w * IMG_RATIO * 0.45)
            .min(out.inner_rect.height() * 0.5);
        if peek > 4.0 {
            let rect = out.inner_rect;
            let top = rect.bottom() - peek;
            let mut m = egui::Mesh::default();
            let fade = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 0);
            m.colored_vertex(egui::pos2(rect.left(), top), fade);
            m.colored_vertex(egui::pos2(rect.right(), top), fade);
            m.colored_vertex(egui::pos2(rect.right(), rect.bottom()), style::BG);
            m.colored_vertex(egui::pos2(rect.left(), rect.bottom()), style::BG);
            let v = m.vertices.len() as u32;
            m.add_triangle(v - 4, v - 3, v - 2);
            m.add_triangle(v - 4, v - 2, v - 1);
            ui.painter().add(egui::Shape::Mesh(m.into()));
        }

        if clicked.is_some() {
            self.selected = clicked;
        }
    }

    /// 列表视图（T17，C15；需求方 2026-12-10 返工双形式）：
    /// 舒展 = 表头（第 0 行，随内容滚动——旧版 .kz-live-rows 同构）+ 8 列可收表格；
    /// 紧凑 = 无表头三列（图 / K / 名称，池标记行置名称下方）。
    /// 「页面列数」∈[1,4] 把列表并排铺 c 份（每份独立按自身列宽收列）；只画可见行。
    fn list_view(
        &mut self,
        ui: &mut egui::Ui,
        media: &mut CardMedia,
        entries: &[CardEntry<'_>],
        hits: &[usize],
    ) {
        let cols_n = self.list_cols.clamp(1, LIST_TILED_COLS_MAX);
        let header_rows = usize::from(self.list_form == ListForm::Spacious);

        // T91：全局搜索点选 → 滚动到目标卡所在可视行（用后即清）。
        let mut scroll_row: Option<usize> = None;
        if let Some(id) = self.scroll_to_id.as_deref() {
            if let Some(pos) = hits.iter().position(|&i| entries[i].id() == id) {
                scroll_row = Some(header_rows + pos / cols_n);
            }
            self.scroll_to_id = None;
        }
        let total_rows = header_rows + hits.len().div_ceil(cols_n);

        let mut clicked: Option<String> = None;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if let Some(r) = scroll_row {
            area = area.scroll_offset(vec2(0.0, r as f32 * LIST_ROW_H));
        }
        area.show_rows(ui, LIST_ROW_H, total_rows, |ui, row_range| {
            // 行高已含间距（LIST_ROW_GAP_V）；egui 默认 item_spacing 会再叠加 6px，
            // 并列列也会被水平间距推开——清零，列距由 cell_w 显式分配（同网格视图做法）。
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let avail = ui.available_width();
            let cell_w =
                (avail - (cols_n - 1) as f32 * GAP).max(COMPACT_CELL_MIN_W) / cols_n as f32;
            for row in row_range {
                // 顶对齐（同网格：行内元素高度不同会让列间基准错位）
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    if row < header_rows {
                        // 舒展：表头（每列一份，按各自列宽收起）；紧凑无表头。
                        let layout = list_layout(&visible_cols(cell_w), cell_w);
                        for _ in 0..cols_n {
                            list_header_row(ui, &layout, cell_w);
                        }
                        return;
                    }
                    let start = (row - header_rows) * cols_n;
                    // 舒展的列布局每可视行算一次（cell_w 恒定，收列结果一致）。
                    let spacious = match self.list_form {
                        ListForm::Spacious => Some(list_layout(&visible_cols(cell_w), cell_w)),
                        ListForm::Compact => None,
                    };
                    for col in 0..cols_n {
                        let Some(&hi) = hits.get(start + col) else {
                            break; // 末行不满：空位不画
                        };
                        let clicked_id = if let Some(layout) = &spacious {
                            list_row(ui, media, &entries[hi], &self.selected, layout, cell_w)
                        } else {
                            compact_row(ui, media, &entries[hi], &self.selected, cell_w)
                        };
                        if let Some(id) = clicked_id {
                            clicked = Some(id);
                        }
                    }
                });
            }
        });
        if clicked.is_some() {
            self.selected = clicked;
        }
    }

    // ---------- 右详情面板 ----------

    fn detail_panel(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
    ) -> bool {
        let mut close = false;
        let Some(id) = self.selected.clone() else {
            return false;
        };
        let Some(card) = data.card(&id) else {
            return false;
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("✕").color(style::MUTED)).frame(false))
                .clicked()
            {
                close = true;
            }
        });
        // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
        // ✕ 与面板本体即时出现，关闭直接消失不淡出。
        let dctx = ui.ctx().clone();
        let delapsed = (dctx.time() - self.detail_switched_at) as f32;
        let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if dt < 1.0 {
            dctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
        // 内容超下缘可滚（T20 挂账项）：✕ 固定在滚动区外，其余（图 → 动作按钮）在 ScrollArea 内。
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                // 卡图（半尺寸纹理 208×293 原尺寸 1:1 显示；灰框 = 图本尺寸，无灰边——需求方
                // 2026-12-10「缩小边框到卡牌图合适填充背景」；未加载 = 灰底占位）。
                // 卡图 = 半尺寸纹理原生 208px 1:1、居中四周留白（样机 03 口径——面板 340 而图
                // 不满框；极窄窗口按可用宽收，防溢出）。
                let img_w = style::DETAIL_IMG_W
                    .min(ui.available_width() - 32.0)
                    .max(120.0);
                let img_h = img_w * IMG_RATIO;
                let rect = ui
                    .vertical_centered(|ui| {
                        ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover())
                            .0
                    })
                    .inner;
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
                // C16：右下「放大」黑底小按钮（T21 放大浮层入口；起点 = 网格瓦片 rect，滚出视野
                // 则 M-06 兜底）。必须画在图**之后**——图 fit 后盖满 rect，先画会被盖住。
                let zoom_btn = Rect::from_min_size(
                    egui::pos2(rect.right() - 64.0, rect.bottom() - 32.0),
                    vec2(58.0, 26.0),
                );
                if ui.allocate_rect(zoom_btn, Sense::click()).clicked() {
                    self.zoom = Some(Overlay::open(self.selected_tile_rect, dctx.time()));
                }
                let zpainter = ui.painter_at(zoom_btn);
                zpainter.rect_filled(zoom_btn, 0.0, style::INK);
                zpainter.text(
                    zoom_btn.center(),
                    Align2::CENTER_CENTER,
                    "放大",
                    style::label(),
                    style::ON_INK,
                );
                ui.add_space(8.0);
                // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
                // ✕ 与面板本体即时出现，关闭直接消失不淡出。
                let dctx = ui.ctx();
                let delapsed = (dctx.time() - self.detail_switched_at) as f32;
                let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
                if dt < 1.0 {
                    dctx.request_repaint();
                }
                ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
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
                    // 英文名（C18 / 验收 24：中英文名齐全）。
                    ui.label(
                        egui::RichText::new(&card.english)
                            .font(style::label_small())
                            .color(style::MUTED2),
                    );
                    ui.label(egui::RichText::new(&card.text_flat).color(style::INK2));
                });
                // 关键词行（任务卡 T20 步骤 2）。
                if !card.keywords.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(card.keywords.join(" · "))
                                .font(style::label_small())
                                .color(style::MUTED),
                        );
                    });
                }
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
                // 手写两列（样机 02：标签左对齐 + 值贴列右缘，行底 1px 细线）。
                // 不用 Grid：列宽吃 interact_size 下限、且旧「horizontal 嵌 RTL」写法
                // 实测值叠回长标签（「导入码 9s」重叠，R4 放大复核发现——坑 #22 同族）。
                let pair_w = (ui.available_width() - style::GROUP_GAP) / 2.0;
                for (l1, v1, l2, v2) in &attrs {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = style::GROUP_GAP;
                        attr_pair(ui, pair_w, l1, v1);
                        attr_pair(ui, pair_w, l2, v2);
                    });
                    ui.add_space(8.0); // 行距（原 Grid spacing y 同值）
                }
                // 复制导入码（任务卡 T20 步骤 4 / 验收 26）：egui 自带剪贴板。
                if let Some(code) = &card.import_code {
                    ui.vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("复制导入码")
                                        .color(style::MUTED)
                                        .font(style::label()),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(code.clone());
                            self.notice = Some((
                                crate::widgets::toast::Kind::Success,
                                "导入码已复制".to_owned(),
                            ));
                        }
                    });
                }
                // 关联卡（任务卡 T20 步骤 3 / 验收 25）：入边 + 出边去重，角色按对方卡类别标注；
                // 点一张 → 网格选中并滚动定位（列表视图同样生效）。
                let mut related: Vec<(&str, &'static str)> = Vec::new();
                for (rid, _) in card.from_relations.iter().chain(card.to_relations.iter()) {
                    if related.iter().any(|(id, _)| *id == rid.as_str()) {
                        continue;
                    }
                    if let Some(rc) = data.card(rid) {
                        let tag = match rc.category {
                            Category::Veteran => "老兵",
                            Category::Derivative => "衍生物",
                            Category::Official => "基础",
                        };
                        related.push((rid.as_str(), tag));
                    }
                }
                if !related.is_empty() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("关联卡").font(style::label_strong()));
                    for (rid, tag) in &related {
                        if let Some(rc) = data.card(rid) {
                            let btn = egui::Button::new(
                                egui::RichText::new(format!("{tag} · {}", rc.official_name))
                                    .color(style::INK)
                                    .font(style::label()),
                            )
                            .frame(false);
                            if ui.add(btn).clicked() {
                                self.selected = Some((*rid).to_owned());
                                self.scroll_to_id = Some((*rid).to_owned());
                            }
                        }
                    }
                }
                ui.add_space(12.0);
                let join = egui::Button::new(
                    egui::RichText::new("加入卡组")
                        .color(style::ON_INK)
                        .font(style::label()),
                )
                .fill(style::INK);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 30.0), join)
                    .clicked()
                {
                    self.notice = Some((
                        crate::widgets::toast::Kind::Warn,
                        "加入卡组——后续里程碑接入".to_owned(),
                    ));
                }
                ui.vertical_centered(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("送入白板")
                                    .color(style::MUTED)
                                    .font(style::label()),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.notice = Some((
                            crate::widgets::toast::Kind::Warn,
                            "送入白板——后续里程碑接入".to_owned(),
                        ));
                    }
                });
            });

        close
    }
}

// ---------- 组件 ----------

fn section(ui: &mut egui::Ui, title: &str, active: bool) -> bool {
    let mut cleared = false;
    // 组间距 12px（A.css `.filter-groups { gap: 12px }`，决策 #49）——统一在组题前加，
    // 不逐组手写；组内行距由 sidebar 滚动区的 item_spacing.y = ROW_GAP 承担。
    ui.add_space(style::GROUP_GAP);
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

/// pill 按钮：选中 = 黑底白字，常态 = 白底 1px line 描边；切换带微档过渡
/// （M-04：120ms 线性，只过渡底色 / 字色 / 描边透明度，不位移不缩放——决策 #48 免连续帧）。
/// `id` 必须逐颗稳定（Id::unique 元组源，组前缀区分——pool:老兵 与 rel:老兵 是两颗 pill）。
fn pill(
    ui: &mut egui::Ui,
    id: Id,
    label: &str,
    count: Option<usize>,
    selected: bool,
) -> egui::Response {
    let text = match count {
        Some(n) => format!("{label} {}", n),
        None => label.to_owned(),
    };
    let t = anim::toggle(ui.ctx(), id, selected, style::MOTION_MICRO);
    let fill = style::BG.lerp_to_gamma(style::INK, t);
    let text_color = style::INK.lerp_to_gamma(style::ON_INK, t);
    let stroke = Stroke::new(1.0, anim::fade(style::LINE, 1.0 - t));
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .color(text_color)
            .font(style::pill_font()),
    )
    .fill(fill)
    .stroke(stroke);
    // 小 chip 尺寸（决策 #49：components.css `.pill` = 9.5px 字 + padding 1×6，高 ≈17px）——
    // egui Button 无 per-button padding，局部覆写 spacing、不外泄到调用方 Ui。
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = style::PILL_PAD;
        ui.add(btn)
    })
    .inner
}

/// 筛选 chip：「组 值 ×」，点击整颗移除（小 chip 尺寸随 pill，决策 #49）。
fn chip(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(format!("{label} ✕"))
            .color(style::INK)
            .font(style::pill_font()),
    )
    .fill(style::BG)
    .stroke(Stroke::new(1.0, style::LINE));
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = style::PILL_PAD;
        ui.add(btn)
    })
    .inner
}

/// 单张卡瓦片（条目域，T18）：纯卡图（后台加载，未就绪 = 灰底）+ 四角 BG 圆遮黑点 +
/// 选中粗描边与 ✓ 角标。返回 (卡键, 瓦片 rect, 是否被点击)——rect 供 T21 放大动效取起点。
/// 宽度按页面行数动态反推（T16 步骤 8），不再用常量。
fn tile(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    tile_w: f32,
) -> (String, Rect, bool) {
    let img_h = tile_w * IMG_RATIO;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, img_h), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, style::SURFACE2);
    let (id, image_rel) = entry.image();
    if let Some(tex) = media.grid_texture(id, image_rel) {
        let ts = tex.resolution_vec2();
        let draw = ts * (tile_w / ts.x);
        painter.image(
            tex.id(),
            egui::Rect::from_min_size(rect.min, draw),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            style::BG,
        );
    }
    if selected.as_deref() == Some(entry.id()) {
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
            [
                egui::pos2(c.x - 5.0, c.y + 1.0),
                egui::pos2(c.x - 1.5, c.y + 5.0),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(c.x - 1.5, c.y + 5.0),
                egui::pos2(c.x + 5.5, c.y - 4.5),
            ],
            stroke,
        );
    }
    // 四角柔和：BG 色小圆盖住卡图四角的黑色角标（egui 无圆角裁剪，遮角近似圆角）。
    let r = 3.0;
    for corner in [
        rect.min,
        egui::pos2(rect.right(), rect.top()),
        egui::pos2(rect.left(), rect.bottom()),
        rect.max,
    ] {
        painter.circle_filled(corner, r, style::BG);
    }
    (entry.id().to_owned(), rect, resp.clicked())
}

// ---------- 列表视图组件（T17 + 2026-12-10 返工；样式口径 = 旧库 live.css 中性表） ----------

/// 表头行（仅舒展形式）：加粗标题 + 1px 底线；空标题列（缩略图）跳过。
/// 宽度由调用方给（「页面列数」并列时每份各自一个表头）。
fn list_header_row(ui: &mut egui::Ui, layout: &[(ListCol, f32, f32)], w: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, LIST_ROW_H), Sense::hover());
    let p = ui.painter_at(rect);
    for (col, x, w) in layout {
        if col.title.is_empty() {
            continue;
        }
        let g = elided(ui, col.title, style::label_strong(), style::INK2, *w);
        p.galley(
            egui::pos2(rect.left() + x, rect.center().y - g.size().y * 0.5),
            g,
            style::INK2,
        );
    }
    p.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
}

/// 舒展列表行：可见列逐格绘制；选中 = 左缘 3px 黑条（旧版 inset box-shadow 同款）；
/// 悬停淡黑底（与国家格同参数）；整行可点 → 选中该卡（右详情面板复用）。
fn list_row(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    layout: &[(ListCol, f32, f32)],
    w: f32,
) -> Option<String> {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, LIST_ROW_H), Sense::click());
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if resp.hovered() && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    // 行分隔线（旧版 1px currentColor 10% ≈ LINE_SOFT #E6E6E6）
    p.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
    if is_sel {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            0.0,
            style::INK,
        );
    }
    let cy = rect.center().y;
    for (col, x, w) in layout {
        match col.key {
            ListColKey::Cost => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                &cost_text(entry),
                style::label(),
                style::INK,
            ),
            ListColKey::Thumb => {
                let tr = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + x, cy - LIST_THUMB_H * 0.5),
                    vec2(LIST_THUMB_W, LIST_THUMB_H),
                );
                draw_thumb(ui, media, entry, tr);
            }
            ListColKey::Name => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.name(),
                style::label_strong(),
                style::INK,
            ),
            ListColKey::Type => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.card_type().trim_end_matches("单位"),
                style::label(),
                style::INK,
            ),
            ListColKey::Nation => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                nation_label(entry.nation()),
                style::label(),
                style::INK,
            ),
            ListColKey::Rarity => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                rarity_label(entry.rarity()),
                style::label(),
                style::INK,
            ),
            ListColKey::Series => list_text_cell(
                ui,
                &p,
                rect.left() + x,
                cy,
                *w,
                entry.series(),
                style::label(),
                style::INK,
            ),
            ListColKey::AtkDef => {
                let text = if entry.attack().is_none() && entry.defense().is_none() {
                    "—".to_owned()
                } else {
                    format!("{} / {}", opt_str(entry.attack()), opt_str(entry.defense()))
                };
                list_text_cell(
                    ui,
                    &p,
                    rect.left() + x,
                    cy,
                    *w,
                    &text,
                    style::label(),
                    style::INK,
                );
            }
        }
    }
    resp.clicked().then(|| entry.id().to_owned())
}

/// 舒展行文本格：单行垂直居中，超宽「…」截断。
/// （8 参数 = 布局三元组 x/cy/w + 文本三件 + 画布两件，收拢反而加间接层——allow。）
#[allow(clippy::too_many_arguments)]
fn list_text_cell(
    ui: &egui::Ui,
    p: &egui::Painter,
    x: f32,
    cy: f32,
    w: f32,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
) {
    let g = elided(ui, text, font, color, w);
    p.galley(egui::pos2(x, cy - g.size().y * 0.5), g, color);
}

/// 紧凑行（需求方 2026-12-10 返工）：无表头三列——图片 / K 费 / 名称；池标记
/// 「（衍生物）/（老兵）」换行置名称下方，灰色小号、左对齐名称，名称左缘与上沿位置不变。
fn compact_row(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    w: f32,
) -> Option<String> {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, LIST_ROW_H), Sense::click());
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if resp.hovered() && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    p.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
    if is_sel {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            0.0,
            style::INK,
        );
    }
    let cy = rect.center().y;
    let x0 = rect.left() + LIST_ROW_PAD_H;
    draw_thumb(
        ui,
        media,
        entry,
        egui::Rect::from_min_size(
            egui::pos2(x0, cy - LIST_THUMB_H * 0.5),
            vec2(LIST_THUMB_W, LIST_THUMB_H),
        ),
    );
    // K 费：单行垂直居中。
    let kx = x0 + LIST_THUMB_W + LIST_COL_GAP;
    let g = elided(ui, &cost_text(entry), style::label(), style::INK, 28.0);
    p.galley(egui::pos2(kx, cy - g.size().y * 0.5), g, style::INK);
    // 名称（+ 池标记两行）。
    let nx = kx + 28.0 + LIST_COL_GAP;
    let name_w = (rect.right() - LIST_ROW_PAD_H - nx).max(40.0);
    let marker = entry.pool_marker();
    let name = entry.name();
    let main = marker.and_then(|m| name.strip_suffix(m)).unwrap_or(name);
    let g1 = elided(ui, main, style::label_strong(), style::INK, name_w);
    let h1 = g1.size().y;
    match marker {
        Some(m) => {
            let g2 = elided(ui, m, style::label_small(), style::MUTED, name_w);
            let h2 = g2.size().y;
            let top = cy - (h1 + h2) * 0.5;
            p.galley(egui::pos2(nx, top), g1, style::INK);
            p.galley(egui::pos2(nx, top + h1), g2, style::MUTED);
        }
        None => {
            p.galley(egui::pos2(nx, cy - h1 * 0.5), g1, style::INK);
        }
    }
    resp.clicked().then(|| entry.id().to_owned())
}

/// 费用文本（列表 K 列 / 紧凑行共用）：无费用 → 「—」。
fn cost_text(entry: &CardEntry<'_>) -> String {
    entry
        .cost()
        .map_or_else(|| "—".to_owned(), |c| format!("{c}K"))
}

/// 缩略图（cover 填满小框、溢出裁掉 = 旧版 object-fit: cover；未就绪 = SURFACE2 底）。
fn draw_thumb(ui: &mut egui::Ui, media: &mut CardMedia, entry: &CardEntry<'_>, tr: egui::Rect) {
    let tp = ui.painter_at(tr);
    tp.rect_filled(tr, 0.0, style::SURFACE2);
    let (id, rel) = entry.image();
    if let Some(tex) = media.grid_texture(id, rel) {
        let ts = tex.resolution_vec2();
        let scale = (LIST_THUMB_W / ts.x).max(LIST_THUMB_H / ts.y);
        let draw = ts * scale;
        tp.image(
            tex.id(),
            egui::Rect::from_min_size(tr.center() - draw * 0.5, draw),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            style::BG,
        );
    }
}

/// 单行省略 galley：宽到 `max_w` 截断加「…」（`max_rows = 1`，CJK 名称无空格、
/// break_anywhere 允许任意点截断；epaint text_layout_types.rs 实查）。
fn elided(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat::simple(font, color));
    job.wrap.max_width = max_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// 属性行（样机 02 口径）：标签左对齐 + 值贴列右缘，行底 1px 细线。
/// horizontal(shrink) 嵌 RTL 的旧写法会把值叠回 3 字标签上（「导入码 9s」实测重叠）——
/// 改整行 allocate 后 painter 两端定位，宽由调用方（属性表两列）分配。
fn attr_pair(ui: &mut egui::Ui, w: f32, label: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, style::ATTR_ROW_H), egui::Sense::hover());
    let cy = rect.center().y;
    ui.painter().text(
        egui::pos2(rect.left(), cy),
        egui::Align2::LEFT_CENTER,
        label,
        style::label(),
        style::MUTED,
    );
    ui.painter().text(
        egui::pos2(rect.right(), cy),
        egui::Align2::RIGHT_CENTER,
        value,
        style::label_strong(),
        style::INK,
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::LINE_SOFT),
    );
}

fn underline(ui: &egui::Ui, resp: &egui::Response, color: egui::Color32) {
    let r = resp.rect;
    ui.painter()
        .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, color));
}

fn opt_str(v: Option<u8>) -> String {
    v.map_or_else(|| "—".to_owned(), |k| k.to_string())
}

pub fn fmt_thousands(mut n: usize) -> String {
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
    //! 领域侧覆盖在 kz-core/tests/filter_tests.rs；这里只保 CardsPage 装配路径。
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
        data.cards.iter().filter(|c| page.filter.matches(c)).count()
    }

    #[test]
    fn filter_counts_match_data_facts() {
        let data = data();
        let mut page = CardsPage::new(&data);
        assert_eq!(hit_count(&page, &data), 1745, "无筛选=全部");
        page.filter.pools.insert("可构筑".into());
        assert_eq!(hit_count(&page, &data), 1612, "卡池=可构筑 → 官方卡");
        page.filter.pools.clear();
        page.filter.pools.insert("老兵".into());
        assert_eq!(hit_count(&page, &data), 44, "卡池=老兵");
        page.filter.pools.clear();
        page.filter.pools.insert("衍生物".into());
        assert_eq!(hit_count(&page, &data), 89, "卡池=衍生物");
        page.filter.pools.clear();
        page.filter.status.insert("预备".into());
        assert_eq!(hit_count(&page, &data), 712, "现役=预备（决策 #33）");
        page.filter.status.clear();
        page.filter.category = CategoryFilter::Unit;
        let units = data
            .cards
            .iter()
            .filter(|c| c.card_type.ends_with("单位"))
            .count();
        assert_eq!(hit_count(&page, &data), units, "类别=单位");
        page.filter.category = CategoryFilter::All;
        page.filter.branches.insert("步兵单位".into());
        let inf = data
            .cards
            .iter()
            .filter(|c| c.card_type == "步兵单位")
            .count();
        assert_eq!(hit_count(&page, &data), inf, "兵种=步兵单位");
        page.filter.branches.clear();
        page.filter.nations.insert(Nation::Germany);
        page.filter.invert = true;
        assert_eq!(
            hit_count(&page, &data),
            1745 - 293,
            "反选德国 = 排除 293 张"
        );
        page.filter.clear();
        page.filter.relations.insert("老兵".into());
        let vet = hit_count(&page, &data);
        assert_eq!(
            vet,
            data.cards
                .iter()
                .filter(|c| has_relation_flag(c, "老兵"))
                .count(),
            "关系=老兵（含类别兜底）"
        );
    }

    #[test]
    fn search_matches_name_and_text() {
        let data = data();
        let mut page = CardsPage::new(&data);
        page.filter.search = "T-34".into();
        let n = hit_count(&page, &data);
        assert!(n > 0 && n < 1745, "搜索 T-34 应有命中且非全量（实得 {n}）");
        page.filter.search = "绝不出现这个词组xyzq".into();
        assert_eq!(hit_count(&page, &data), 0, "无结果空态前置条件");
        // 英文名三路搜索（T16 步骤 5：搜索扩到英文名）。
        page.filter.search = "warramunga".into();
        assert!(
            hit_count(&page, &data) >= 1,
            "英文名（小写）应命中瓦拉孟加号"
        );
    }

    #[test]
    fn list_columns_collapse_by_priority() {
        // T17（需求方 2026-12-10 拍板）：核心三列永不收；次要列按优先级收起。
        let needed = |cols: &[ListCol]| {
            cols.iter().map(|c| c.min_w).sum::<f32>()
                + 2.0 * LIST_ROW_PAD_H
                + (cols.len().saturating_sub(1)) as f32 * LIST_COL_GAP
        };
        // 全宽（8 列最小总宽恰好装下）：全部列可见。
        assert_eq!(
            visible_cols(needed(&LIST_COLS)).len(),
            8,
            "宽度足够时 8 列齐全"
        );
        // 前 3 列（K 费 / 缩略图 / 名称）是核心列。
        assert!(
            LIST_COLS
                .iter()
                .take(LIST_CORE_COLS)
                .all(|c| c.collapse_prio == 0),
            "核心列 collapse_prio 必须为 0"
        );
        // 收起顺序 = 攻/防 → 套装 → 稀有度 → 国家 → 类型。
        let mut dropped: Vec<ListColKey> = Vec::new();
        let mut w = needed(&LIST_COLS);
        loop {
            let cols = visible_cols(w);
            if cols.len() <= LIST_CORE_COLS {
                break;
            }
            dropped.push(cols.last().expect("可见列非空").key);
            w = needed(&cols) - 1.0; // 每收一列后把宽度压到当前最小总宽之下
        }
        assert_eq!(
            dropped,
            [
                ListColKey::AtkDef,
                ListColKey::Series,
                ListColKey::Rarity,
                ListColKey::Nation,
                ListColKey::Type
            ],
            "收起顺序 = 攻/防 → 套装 → 稀有度 → 国家 → 类型"
        );
        // 极窄：只剩核心三列，顺序稳定。
        let core = visible_cols(0.0);
        assert_eq!(core.len(), LIST_CORE_COLS, "极窄时只剩核心列");
        let core_keys: Vec<ListColKey> = core.iter().map(|c| c.key).collect();
        assert_eq!(
            core_keys,
            [ListColKey::Cost, ListColKey::Thumb, ListColKey::Name]
        );
    }

    /// 三模式命中数（T18 / 产品文档 14 / 任务卡验收）：官方 1745、混合 = 官方 + DIY、DIY = 库内数。
    /// 合成一张 DIY 卡证明数据源抽象真的合入了 DIY 列表（M9 前真实列表为空）。
    #[test]
    fn mode_hit_counts_match_product_spec() {
        let data = data();
        let mut page = CardsPage::new(&data);
        let diy_empty: Vec<DiyCard> = Vec::new();

        page.mode = CardMode::Official;
        assert_eq!(page.hit_count(&data, &diy_empty), 1745, "官方模式 = 1745");
        page.mode = CardMode::Mixed;
        assert_eq!(
            page.hit_count(&data, &diy_empty),
            1745,
            "混合模式（DIY 空）= 1745"
        );
        page.mode = CardMode::Diy;
        assert_eq!(page.hit_count(&data, &diy_empty), 0, "DIY 模式（库空）= 0");

        // 合成 DIY 卡：混合 +1、DIY = 1，且搜索 / 筛选在 DIY 域同样生效。
        let diy_card = DiyCard {
            code: "2026121012000ABC".to_owned(),
            name: "试作一号战车".to_owned(),
            nation: Nation::Germany,
            cost: Some(5),
            action_cost: None,
            attack: Some(3),
            defense: Some(4),
            rarity: Rarity::Silver,
            card_type: "坦克单位".to_owned(),
            series: "DIY".to_owned(),
            text: "测试正文".to_owned(),
            keywords: vec![],
            thumb_rel: String::new(),
            layout: serde_json::Value::Null,
        };
        let diy_one = vec![diy_card];
        page.mode = CardMode::Mixed;
        assert_eq!(page.hit_count(&data, &diy_one), 1746, "混合 = 1745 + 1");
        page.mode = CardMode::Diy;
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 模式 = 库内 1 张");
        page.filter.search = "试作".into();
        assert_eq!(page.hit_count(&data, &diy_one), 1, "DIY 卡按名搜索命中");
        page.filter.search.clear();
        page.filter.pools.insert("可构筑".into());
        assert_eq!(
            page.hit_count(&data, &diy_one),
            0,
            "DIY 卡不属于三池（决策 #32 口径）"
        );
    }
}
