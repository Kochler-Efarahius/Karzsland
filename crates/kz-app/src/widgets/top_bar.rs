//! 顶栏（T15）：6 导航（X1）+ 中央品牌（X2，painter 绝对居中）+ 右侧「全局搜索框｜收起」（X3）。
//! 收起/展开 = 高度过渡 + 内容交叉淡（M-02，中档）；收起态保留搜索框（决策 #45）。
//! 贴右走常规布局流 + 弹性空间（坑 #15：不用 ui.put / right_to_left）。
//! T91：搜索框实装——卡牌 / 卡组模式切换、输入即出结果下拉（≤8 条，缩略图+卡名+K 费）、
//! 焦点纪律（输入中全局单键不触发；Esc / 点框外收下拉）、框内右端淡字提示当前快捷键。

use egui::{Align2, Id, Key};
use kz_core::{search_hits, OfficialData};
use kz_media::CardMedia;

use crate::{pages::Route, style, widgets::anim};

/// 展开态高度 / 收起态一行高度（px）——T96 返工：需求方「尽可能使顶栏占比小」。
pub const BAR_H_EXPANDED: f32 = 32.0;
pub const BAR_H_COLLAPSED: f32 = 24.0;
/// 搜索框宽。
const SEARCH_W: f32 = 200.0;
/// 结果下拉最多条数（决策 #45）。
const MAX_RESULTS: usize = 8;

/// 搜索模式（卡组域数据 T27 接入前，卡组模式恒空态）。
#[derive(Clone, Copy, PartialEq)]
enum SearchMode {
    Cards,
    Decks,
}

impl SearchMode {
    fn label(self) -> &'static str {
        match self {
            Self::Cards => "卡牌",
            Self::Decks => "卡组",
        }
    }
}

/// 顶栏一帧的输出：导航点选 / 卡牌搜索点选。
#[derive(Default)]
pub struct TopBarOutput {
    pub page: Option<crate::pages::Page>,
    /// (卡 id, 关键词)——main 转跳卡牌库并定位。
    pub card_pick: Option<(String, String)>,
}

pub struct TopBar {
    pub expanded: bool,
    pub search_buf: String,
    /// Ctrl+S 置位 → 本帧对搜索框 request_focus，用后自清。
    pub focus_search: bool,
    /// 本帧下拉是否展开（main 据此抑制全局快捷键——含 Esc，任务卡 T91 步骤 4）。
    pub search_open: bool,
    /// 下拉可见性（latched——失焦不关，仅 Esc / 点框外 / 清空关闭，见 search_shell 注释）。
    dropdown_visible: bool,
    /// 上一帧下拉矩形（「点框外」判定用）。
    dropdown_rect: Option<egui::Rect>,
    mode: SearchMode,
    /// search_shell 在行闭包内暂存点选结果，show() 收尾取走。
    pending_pick: Option<(String, String)>,
}

impl Default for TopBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TopBar {
    pub fn new() -> Self {
        Self {
            expanded: true,
            search_buf: String::new(),
            focus_search: false,
            search_open: false,
            dropdown_visible: false,
            dropdown_rect: None,
            mode: SearchMode::Cards,
            pending_pick: None,
        }
    }

    /// debug 测试钩子：直接填充查询并展开下拉（F8 触发，验「点行→跳转」链路；不入 release）。
    /// 先例 = T90 的 F9 动效试验页（debug-only）。
    #[cfg(debug_assertions)]
    pub fn debug_prime_search(&mut self, query: &str) {
        self.search_buf = query.to_owned();
        self.focus_search = true;
        self.dropdown_visible = true;
    }

    /// 画顶栏。
    #[allow(clippy::too_many_arguments)] // 顶栏输入即这八样，包 struct 反增间接
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        hit_count: usize,
        hit_label: &str,
        data: &OfficialData,
        media: &mut CardMedia,
        hotkey_hint: &str,
    ) -> TopBarOutput {
        let ctx = ui.ctx().clone();
        // M-02：展开度 0..1（高度与内容透明度共用一条进度，中档 300/180）。
        let t = anim::toggle(
            &ctx,
            Id::unique("topbar_expand"),
            self.expanded,
            style::MOTION_MID,
        );
        let height = egui::remap_clamp(t, 0.0..=1.0, BAR_H_COLLAPSED..=BAR_H_EXPANDED);

        let mut out = TopBarOutput::default();
        self.search_open = false;
        self.pending_pick = None;
        egui::Panel::top("kz_top_bar")
            .exact_size(height)
            .show_separator_line(false)
            .show(ui, |ui| {
                let rect = ui.clip_rect();
                // 交叉淡：展开行在 t>0.5 侧淡入（(t-0.5)*2），收起行在 t<0.5 侧淡入（1-t*2）。
                // 行中线记下来画品牌——品牌此前画在整面板中线，而内容行从顶部起排，两条
                // 中线差 ~6px = 需求方「文字高度不齐」根因（T96 返工实证）。
                let row_center_y;
                if t > 0.5 {
                    ui.set_opacity((t - 0.5) * 2.0);
                    let resp = self.expanded_row(ui, route, data, media, hotkey_hint);
                    row_center_y = resp.response.rect.center().y;
                    out.page = resp.inner;
                } else {
                    ui.set_opacity(1.0 - t * 2.0);
                    let resp = self.collapsed_row(
                        ui,
                        route,
                        hit_count,
                        hit_label,
                        data,
                        media,
                        hotkey_hint,
                    );
                    row_center_y = resp.response.rect.center().y;
                }
                // 品牌：水平绝对居中（X2）+ 垂直对齐内容行中线（同上根因修正）。
                ui.painter().text(
                    egui::pos2(rect.center().x, row_center_y),
                    Align2::CENTER_CENTER,
                    "KARZSLAND  卡兹大陆",
                    style::brand(),
                    style::INK,
                );
                // 顶栏 1px 底线（line-soft）。
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    egui::Stroke::new(1.0, style::LINE_SOFT),
                );
            });
        out.card_pick = self.pending_pick.take();
        out
    }

    /// 展开行：6 导航（X1，无框文字钮）｜弹性空间｜搜索框｜收起（painter ∧，X3）。
    #[allow(clippy::too_many_arguments)]
    fn expanded_row(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        data: &OfficialData,
        media: &mut CardMedia,
        hotkey_hint: &str,
    ) -> egui::InnerResponse<Option<crate::pages::Page>> {
        let mut clicked = None;
        let resp = ui.horizontal(|ui| {
            ui.add_space(12.0);
            for page in crate::pages::Page::ALL {
                let selected = route.current == page;
                let text = if selected {
                    egui::RichText::new(page.label()).font(style::label_strong())
                } else {
                    egui::RichText::new(page.label())
                        .font(style::label())
                        .color(style::MUTED)
                };
                // 无框文字钮（样机 X1：文字导航、选中加粗 + 底线；框体徒增顶栏高度）。
                let resp = ui.add(egui::Button::new(text).frame(false));
                if resp.clicked() {
                    clicked = Some(page);
                }
                if selected {
                    let r = resp.rect;
                    ui.painter().line_segment(
                        [
                            r.left_bottom() + egui::vec2(0.0, 2.0),
                            r.right_bottom() + egui::vec2(0.0, 2.0),
                        ],
                        egui::Stroke::new(1.5, style::INK),
                    );
                }
                ui.add_space(12.0);
            }
            // 弹性空间：把「搜索框｜收起」推到贴右（坑 #15 规避）。
            let right_w = SEARCH_W + 8.0 + 64.0;
            ui.add_space((ui.available_width() - right_w).max(8.0));
            if let Some(pick) = self.search_shell(ui, data, media, hotkey_hint) {
                self.pending_pick = Some(pick);
            }
            ui.add_space(8.0);
            if Self::tri_button(ui, "收起", true) {
                self.expanded = false;
            }
        });
        egui::InnerResponse {
            inner: clicked,
            response: resp.response,
        }
    }

    /// 文本 + painter 小三角按钮（X3/X4 的收起/展开）：▴/▾ 字形不在思源黑体与 egui 回退链
    /// （坑 #34——T15 顶栏此前靠 eframe system_fonts 兜底，#54 裁 feature 后变豆腐块），
    /// 按 T14 ✓ 角标先例改 painter 画线，不依赖任何字体字形。hover = 文字与三角转 INK。
    fn tri_button(ui: &mut egui::Ui, text: &str, up: bool) -> bool {
        let gal_muted =
            ui.painter()
                .layout_no_wrap(text.to_owned(), style::label().clone(), style::MUTED);
        let tri_w = 9.0;
        let size = egui::vec2(gal_muted.size().x + tri_w, gal_muted.size().y.max(16.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let color = if resp.hovered() {
            style::INK
        } else {
            style::MUTED
        };
        let gal = if resp.hovered() {
            ui.painter()
                .layout_no_wrap(text.to_owned(), style::label().clone(), color)
        } else {
            gal_muted
        };
        ui.painter().galley(rect.left_top(), gal, color);
        // 小三角：∧（收起，上指）/ ∨（展开顶栏，下指），黑白灰 1.2px 线。
        let cx = rect.right() - tri_w * 0.5;
        let cy = rect.center().y;
        let (base_y, apex_y) = if up {
            (cy + 1.8, cy - 1.8)
        } else {
            (cy - 1.8, cy + 1.8)
        };
        let stroke = egui::Stroke::new(1.2, color);
        ui.painter().line_segment(
            [egui::pos2(cx - 3.2, base_y), egui::pos2(cx, apex_y)],
            stroke,
        );
        ui.painter().line_segment(
            [egui::pos2(cx, apex_y), egui::pos2(cx + 3.2, base_y)],
            stroke,
        );
        resp.clicked()
    }

    /// 收起态一行（X4，搜索框保留 #45）：品牌｜当前页｜计数｜弹性｜搜索框｜展开顶栏（painter ∨）。
    #[allow(clippy::too_many_arguments)]
    fn collapsed_row(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        hit_count: usize,
        hit_label: &str,
        data: &OfficialData,
        media: &mut CardMedia,
        hotkey_hint: &str,
    ) -> egui::InnerResponse<()> {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(route.current.label()).font(style::label_strong()));
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} {}",
                    crate::pages::cards::fmt_thousands(hit_count),
                    hit_label
                ))
                .font(style::label())
                .color(style::MUTED),
            );
            let right_w = SEARCH_W + 8.0 + 84.0;
            ui.add_space((ui.available_width() - right_w).max(8.0));
            if let Some(pick) = self.search_shell(ui, data, media, hotkey_hint) {
                self.pending_pick = Some(pick);
            }
            ui.add_space(8.0);
            if Self::tri_button(ui, "展开顶栏", false) {
                self.expanded = true;
            }
        })
    }

    /// 搜索框（T91）：框内左端黑底模式钮「卡牌 / 卡组」+ 下划线输入框 + 右端快捷键淡字；
    /// 输入 ≥1 字符出结果下拉（缩略图 + 卡名 + K 费，≤8 条）；Esc / 点框外收起。
    fn search_shell(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        media: &mut CardMedia,
        hotkey_hint: &str,
    ) -> Option<(String, String)> {
        let mut pick = None;
        ui.horizontal(|ui| {
            // 模式钮：点一下切换（X3 修订——黑底钮在框内左端）。
            let btn = egui::Button::new(
                egui::RichText::new(self.mode.label())
                    .color(style::ON_INK)
                    .font(style::label()),
            )
            .fill(style::INK);
            if ui.add(btn).clicked() {
                self.mode = match self.mode {
                    SearchMode::Cards => SearchMode::Decks,
                    SearchMode::Decks => SearchMode::Cards,
                };
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_buf)
                    .desired_width(SEARCH_W - 56.0)
                    .id(Id::unique("topbar_search"))
                    .hint_text(egui::RichText::new("搜索").color(style::MUTED2)),
            );
            let focused = resp.has_focus();
            // 框内右端淡字：当前搜索快捷键（跟随键位表，T92 换表自动变）。
            if self.search_buf.is_empty() {
                ui.painter().text(
                    egui::pos2(resp.rect.right() - 6.0, resp.rect.center().y),
                    Align2::RIGHT_CENTER,
                    hotkey_hint,
                    style::label(),
                    style::MUTED2,
                );
            }
            underline(ui, &resp);

            // 下拉可见性规则（T91 实测两轮修正）：进入 = 聚焦且非空；**失焦不关闭**——点行的
            // 那一帧 TextEdit 必然已失焦，靠焦点判定会在 Area 消失后永远收不到行点击。
            // 关闭只走三条路：Esc、点框外（搜索框 ∪ 下拉矩形之外）、清空关键词。
            // 本帧 search_open 让 main 跳过全局快捷键（焦点纪律，任务卡 T91 步骤 4）。
            let esc = ui.ctx().input(|i| i.key_pressed(Key::Escape));
            if focused && !self.search_buf.is_empty() {
                self.dropdown_visible = true;
            }
            let dd_rect = self.dropdown_rect.unwrap_or(egui::Rect::NOTHING);
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .hover_pos()
                        .is_some_and(|p| !resp.rect.contains(p) && !dd_rect.contains(p))
            });
            if focused && self.search_buf.is_empty() {
                self.dropdown_visible = false;
            }
            let mut esc_consumed = false;
            if self.dropdown_visible && (esc || clicked_outside) {
                resp.surrender_focus();
                self.dropdown_visible = false;
                // Esc 帧保持 search_open=true：同帧压住全局 Esc（详情面板不被误关），下一帧恢复。
                esc_consumed = esc;
            }
            self.search_open = self.dropdown_visible || esc_consumed;

            if self.dropdown_visible {
                // 卡组域数据 T27 接入前，卡组模式恒空态（空态分支可见）。
                let results = match self.mode {
                    SearchMode::Cards => search_hits(data, &self.search_buf, MAX_RESULTS),
                    SearchMode::Decks => Vec::new(),
                };
                // 回车选首条（T91 挂账闭环，M1 收口）：下拉开着且有结果时 Enter = 点第一行
                // （点选 / 回车两条路同参——任务卡 T91 步骤 3；卡组模式空态不响应）。
                let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
                if enter && !results.is_empty() {
                    let card = &data.cards[results[0]];
                    pick = Some((card.id.clone(), self.search_buf.clone()));
                    resp.surrender_focus();
                    self.dropdown_visible = false;
                }
                let mode = self.mode;
                let area = egui::Area::new(Id::unique("topbar_search_dd"))
                    .fixed_pos(egui::pos2(resp.rect.left(), resp.rect.bottom() + 4.0))
                    .order(egui::Order::Foreground);
                // Area 的 response rect 是整屏——「点框外」判定必须用 Frame 实绘矩形（闭包内取回）。
                let dd_out = area.show(ui.ctx(), |ui| {
                    let frame_out = egui::Frame::default()
                        .fill(style::BG)
                        .stroke(egui::Stroke::new(1.0, style::LINE))
                        .show(ui, |ui| {
                            ui.set_min_width(resp.rect.width());
                            if results.is_empty() {
                                let empty = match mode {
                                    SearchMode::Cards => "没有匹配的卡牌",
                                    SearchMode::Decks => "没有匹配的卡组（卡组域 T27 接入）",
                                };
                                ui.label(
                                    egui::RichText::new(empty)
                                        .color(style::MUTED)
                                        .font(style::label()),
                                );
                                return;
                            }
                            for &idx in &results {
                                let card = &data.cards[idx];
                                let row_resp = ui
                                    .allocate_ui(egui::vec2(resp.rect.width(), 44.0), |ui| {
                                        ui.horizontal(|ui| {
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(31.0, 44.0),
                                                egui::Sense::hover(),
                                            );
                                            let p = ui.painter_at(rect);
                                            p.rect_filled(rect, 0.0, style::SURFACE2);
                                            if let Some(tex) =
                                                media.grid_texture(&card.id, &card.image_rel)
                                            {
                                                let ts = tex.resolution_vec2();
                                                let draw = ts * (rect.width() / ts.x);
                                                p.image(
                                                    tex.id(),
                                                    egui::Rect::from_min_size(rect.min, draw),
                                                    egui::Rect::from_min_max(
                                                        egui::pos2(0.0, 0.0),
                                                        egui::pos2(1.0, 1.0),
                                                    ),
                                                    style::BG,
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new(&card.name)
                                                    .font(style::label()),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "K{}",
                                                            card.cost.unwrap_or(0)
                                                        ))
                                                        .color(style::MUTED)
                                                        .font(style::label()),
                                                    );
                                                },
                                            );
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click());
                                let hover = row_resp.hovered();
                                if hover {
                                    ui.painter().rect_filled(
                                        row_resp.rect,
                                        0.0,
                                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 12),
                                    );
                                }
                                if row_resp.clicked() {
                                    pick = Some((card.id.clone(), self.search_buf.clone()));
                                    resp.surrender_focus();
                                    self.dropdown_visible = false;
                                }
                            }
                        });
                    frame_out.response.rect
                });
                self.dropdown_rect = Some(dd_out.inner);
            }
        });
        self.focus_search = false;
        pick
    }
}

/// 输入框下划线（与卡牌库左栏同款）。
fn underline(ui: &egui::Ui, resp: &egui::Response) {
    let r = resp.rect;
    ui.painter().line_segment(
        [r.left_bottom(), r.right_bottom()],
        egui::Stroke::new(1.0, style::INK),
    );
}
