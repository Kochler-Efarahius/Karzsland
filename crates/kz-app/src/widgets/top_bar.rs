//! 顶栏（T15）：6 导航（X1）+ 中央品牌（X2，painter 绝对居中）+ 右侧「全局搜索框｜收起」（X3）。
//! 收起/展开 = 高度过渡 + 内容交叉淡（M-02，中档）；收起态保留搜索框（决策 #45）。
//! 贴右走常规布局流 + 弹性空间（坑 #15：不用 ui.put / right_to_left）。
//! T91：搜索框实装——卡牌 / 卡组模式切换、输入即出结果下拉（≤8 条，缩略图+卡名+K 费）、
//! 焦点纪律（输入中全局单键不触发；Esc / 点框外收下拉）、框内右端淡字提示当前快捷键。

use super::pixel;
use egui::{Align2, Color32, Id, Key};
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

/// 顶栏配色（T22-① 参数化；决策 #56②「颜色随屏区反相」——黑屏区黑底白字，动效渐变）。
/// 色值一律引 style:: 常量（tokens 唯一落点纪律，#49）；下拉浮层恒白底黑字
/// （浮层不随屏区反相，任何屏区可读），不入本结构。
pub struct BarColors {
    /// 顶栏填充：功能页 = 页面白底同色（视觉与旧透明实现一致，快照基线不破）；
    /// Home 黑屏区 = INK。全 Some 化是为 [`BarColors::lerp`] 渐变可插值。
    pub bg: Color32,
    /// 品牌 / 选中导航 / 输入文字。
    pub text: Color32,
    /// 未选中导航 / 计数 / 快捷键淡字。
    pub text_dim: Color32,
    /// 选中底线 / 输入下划线。
    pub accent: Color32,
    /// 顶栏 1px 底线。
    pub line: Color32,
    /// 搜索模式钮（正常 = 黑底白字；反相 = 白底黑字）。
    pub chip_bg: Color32,
    pub chip_text: Color32,
}

/// 白 16% hair（HAIR 的反相版；from_white_alpha 非 const → premultiplied 替身，同 style::DIMW 先例）。
const WHITE_HAIR: Color32 = Color32::from_rgba_premultiplied(41, 41, 41, 41);

impl BarColors {
    /// 功能页常规（= 方案 A 现状）。
    pub const NORMAL: Self = Self {
        bg: style::BG,
        text: style::INK,
        text_dim: style::MUTED,
        accent: style::INK,
        line: style::LINE_SOFT,
        chip_bg: style::INK,
        chip_text: style::ON_INK,
    };

    /// 黑屏区反相（决策 #56②；#61 = **不透明纯黑**——原 #60 半透明黑底下无墙可透
    /// （墙 clip 止于顶栏底缘），透出白清屏成灰，用户实测「顶栏应该是纯黑」）。
    pub const INVERTED: Self = Self {
        bg: style::INK,
        text: style::ON_INK,
        text_dim: style::DIMW, // 白 55%（A.css --dimw）
        accent: style::ON_INK,
        line: WHITE_HAIR,
        chip_bg: style::ON_INK,
        chip_text: style::INK,
    };

    /// 第三/四屏墙观感色（#61/#62 衔接动效终点）：顶栏滚入第三屏时自纯黑渐变到
    /// 此色，与卡牌墙 + 66.6% 罩的顶部观感融合；#62 = #333→#404040 加大色差
    /// （用户实测「渐变太弱」）——实测偏差大直接改此值，参数化不写死在渐变链里。
    pub const WALL: Self = Self {
        bg: Color32::from_rgb(0x40, 0x40, 0x40),
        text: style::ON_INK,
        text_dim: style::DIMW,
        accent: style::ON_INK,
        line: WHITE_HAIR,
        chip_bg: style::ON_INK,
        chip_text: style::INK,
    };

    /// 屏区滚动渐变（T22-② 接入；本轮 Home 骨架恒传 INVERTED）。premultiplied 通道直插。
    #[must_use]
    pub fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        fn mix(x: Color32, y: Color32, t: f32) -> Color32 {
            let f = |p: u8, q: u8| {
                (p as f32 + (q as f32 - p as f32) * t)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            Color32::from_rgba_premultiplied(
                f(x.r(), y.r()),
                f(x.g(), y.g()),
                f(x.b(), y.b()),
                f(x.a(), y.a()),
            )
        }
        Self {
            bg: mix(a.bg, b.bg, t),
            text: mix(a.text, b.text, t),
            text_dim: mix(a.text_dim, b.text_dim, t),
            accent: mix(a.accent, b.accent, t),
            line: mix(a.line, b.line, t),
            chip_bg: mix(a.chip_bg, b.chip_bg, t),
            chip_text: mix(a.chip_text, b.chip_text, t),
        }
    }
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
    /// 卡组 id——转跳卡组库并定位（product-spec 98，T27）。
    pub deck_pick: Option<String>,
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
    /// 卡组搜索点选（T27）：中转 out.deck_pick（对齐 pending_pick 通道）。
    pending_deck: Option<String>,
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
            pending_deck: None,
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

    /// 画顶栏。`colors`：配色（决策 #56② 反相——app.rs 按屏区分发，Home 黑屏区传 INVERTED）。
    #[allow(clippy::too_many_arguments)] // 顶栏输入即这九样，包 struct 反增间接
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        hit_count: usize,
        hit_label: &str,
        data: &OfficialData,
        decks: &[kz_core::Deck],
        media: &mut CardMedia,
        hotkey_hint: &str,
        colors: &BarColors,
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
        self.pending_deck = None;
        // T97 优先级隐藏（决策 #56⑥）：可用宽不足按 T6 品牌 → T3 搜索 → T2 导航
        // 逐级隐藏（T1 收起/展开永不藏）。量宽制——先测各段，预算不够降级。
        let label_font = style::label();
        let strong_font = style::label_strong();
        // 导航钮宽含 Button padding（scheme_a button_padding 10×2——运行时取值不写死；
        // 漏算它预算低估 ~120px，实测搜索被推出视口而非按 T97 隐藏）。
        let btn_pad = ui.style().spacing.button_padding.x * 2.0;
        let nav_w: f32 = crate::pages::Page::ALL
            .iter()
            .map(|pg| text_w(ui, pg.label(), &strong_font) + btn_pad)
            .sum::<f32>()
            + 24.0 * crate::pages::Page::ALL.len() as f32; // 每项前后 add_space(12)
        let fold_w = text_w(ui, "收起", &label_font) + 9.0 + 20.0;
        let search_w = SEARCH_W + 8.0 + 12.0;
        let avail = ui.available_width() - 24.0;
        // 展开态：全显 → 超则藏搜索（T3）→ 再超藏导航（T2）。
        let hide_search = nav_w + search_w + fold_w > avail;
        let hide_nav = hide_search && nav_w + fold_w > avail;
        // 品牌（T6）：导航右缘与右区左缘之间的空隙装不下品牌 + 安全距 → 藏。
        let left_end = 12.0 + if hide_nav { 0.0 } else { nav_w };
        let right_w = if hide_search {
            fold_w
        } else {
            search_w + fold_w
        };
        let right_start = ui.available_width() - 12.0 - right_w;
        let brand_w = text_w(ui, "KARZSLAND  卡兹大陆", &style::brand());
        // 顺序制（决策 #56⑥）：一旦进入降级（藏搜索/导航）品牌必先隐——T6 < T3 < T2。
        let hide_brand = hide_search || hide_nav || right_start - left_end < brand_w + 24.0;
        // 收起态预算（X4 行）：当前页 + 计数（T4）→ 搜索（T3）逐级；T1 永不藏。
        let page_w = text_w(ui, route.current.label(), &strong_font);
        let count_text = format!(
            "{} {}",
            crate::widgets::text::fmt_thousands(hit_count),
            hit_label
        );
        let count_w = text_w(ui, &count_text, &label_font) + 10.0;
        let fold_w2 = text_w(ui, "展开顶栏", &label_font) + 9.0 + 20.0;
        let hide_count = page_w + count_w + search_w + fold_w2 > avail;
        let hide_search_c = hide_count && page_w + search_w + fold_w2 > avail;
        egui::Panel::top("kz_top_bar")
            .exact_size(height)
            .show_separator_line(false)
            .show(ui, |ui| {
                let rect = ui.clip_rect();
                // 配色底（#56②）：功能页画页面同色白底（视觉 = 旧透明实现），黑屏区画黑。
                ui.painter().rect_filled(rect, 0.0, colors.bg);
                // 交叉淡：展开行在 t>0.5 侧淡入（(t-0.5)*2），收起行在 t<0.5 侧淡入（1-t*2）。
                // 行中线记下来画品牌——品牌此前画在整面板中线，而内容行从顶部起排，两条
                // 中线差 ~6px = 需求方「文字高度不齐」根因（T96 返工实证）。
                let row_center_y;
                if t > 0.5 {
                    ui.set_opacity((t - 0.5) * 2.0);
                    let resp = self.expanded_row(
                        ui,
                        route,
                        data,
                        decks,
                        media,
                        hotkey_hint,
                        colors,
                        hide_search,
                        hide_nav,
                    );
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
                        decks,
                        media,
                        hotkey_hint,
                        colors,
                        hide_count,
                        hide_search_c,
                    );
                    row_center_y = resp.response.rect.center().y;
                }
                // 品牌：水平绝对居中（X2）+ 垂直对齐内容行中线；T6 = 最先隐（T97）。
                if !hide_brand {
                    ui.painter().text(
                        egui::pos2(rect.center().x, row_center_y),
                        Align2::CENTER_CENTER,
                        "KARZSLAND  卡兹大陆",
                        style::brand(),
                        colors.text,
                    );
                }
                // 顶栏 1px 底线（line-soft / 反相白 hair）。
                pixel::line(
                    ui.painter(),
                    [rect.left_bottom(), rect.right_bottom()],
                    egui::Stroke::new(1.0, colors.line),
                );
            });
        out.card_pick = self.pending_pick.take();
        out.deck_pick = self.pending_deck.take();
        out
    }

    /// 展开行：6 导航（X1，无框文字钮）｜弹性空间｜搜索框｜收起（painter ∧，X3）。
    #[allow(clippy::too_many_arguments)]
    fn expanded_row(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        data: &OfficialData,
        decks: &[kz_core::Deck],
        media: &mut CardMedia,
        hotkey_hint: &str,
        colors: &BarColors,
        hide_search: bool,
        hide_nav: bool,
    ) -> egui::InnerResponse<Option<crate::pages::Page>> {
        let mut clicked = None;
        let resp = ui.horizontal(|ui| {
            ui.add_space(12.0);
            if !hide_nav {
                for page in crate::pages::Page::ALL {
                    // 编辑器归属卡组库（决策 #80）：顶栏高亮落在「卡组库」。
                    let selected = route.current.nav_page() == page;
                    // 选中显式用 colors.text：override_text_color 恒 INK（scheme_a），反相区
                    // 不显式覆盖会黑字黑底（#56②）。
                    let text = if selected {
                        egui::RichText::new(page.label())
                            .font(style::label_strong())
                            .color(colors.text)
                    } else {
                        egui::RichText::new(page.label())
                            .font(style::label())
                            .color(colors.text_dim)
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
                            egui::Stroke::new(1.5, colors.accent),
                        );
                    }
                    ui.add_space(12.0);
                }
            } // !hide_nav（T2 整级隐藏——当前页名在收起态仍可达，全局搜索兜底）
              // 弹性空间：把「搜索框｜收起」推到贴右（坑 #15 规避）；T3 藏搜索时只剩收起钮。
            let right_w = if hide_search {
                64.0
            } else {
                SEARCH_W + 8.0 + 64.0
            };
            ui.add_space((ui.available_width() - right_w).max(8.0));
            if !hide_search {
                if let Some(pick) = self.search_shell(ui, data, decks, media, hotkey_hint, colors) {
                    self.pending_pick = Some(pick);
                }
            } else {
                self.dropdown_visible = false; // 框被藏 → 下拉同步收（不残留悬浮层）
            }
            ui.add_space(8.0);
            if Self::tri_button(ui, "收起", true, colors) {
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
    /// 按 T14 ✓ 角标先例改 painter 画线，不依赖任何字体字形。hover = 文字与三角转主文字色。
    fn tri_button(ui: &mut egui::Ui, text: &str, up: bool, colors: &BarColors) -> bool {
        let gal_muted =
            ui.painter()
                .layout_no_wrap(text.to_owned(), style::label().clone(), colors.text_dim);
        let tri_w = 9.0;
        let size = egui::vec2(gal_muted.size().x + tri_w, gal_muted.size().y.max(16.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let color = if resp.hovered() {
            colors.text
        } else {
            colors.text_dim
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
        decks: &[kz_core::Deck],
        media: &mut CardMedia,
        hotkey_hint: &str,
        colors: &BarColors,
        hide_count: bool,
        hide_search: bool,
    ) -> egui::InnerResponse<()> {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(route.current.label())
                    .font(style::label_strong())
                    .color(colors.text),
            );
            // T4 统计：窄宽最先藏（T97；卡牌库命中数在页内仍可见）。
            if !hide_count {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}",
                        crate::widgets::text::fmt_thousands(hit_count),
                        hit_label
                    ))
                    .font(style::label())
                    .color(colors.text_dim),
                );
            }
            let right_w = if hide_search {
                84.0
            } else {
                SEARCH_W + 8.0 + 84.0
            };
            ui.add_space((ui.available_width() - right_w).max(8.0));
            if !hide_search {
                if let Some(pick) = self.search_shell(ui, data, decks, media, hotkey_hint, colors) {
                    self.pending_pick = Some(pick);
                }
            } else {
                self.dropdown_visible = false;
            }
            ui.add_space(8.0);
            if Self::tri_button(ui, "展开顶栏", false, colors) {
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
        decks: &[kz_core::Deck],
        media: &mut CardMedia,
        hotkey_hint: &str,
        colors: &BarColors,
    ) -> Option<(String, String)> {
        let mut pick = None;
        ui.horizontal(|ui| {
            // 模式钮：点一下切换（X3 修订——黑底钮在框内左端；反相区白底黑字 #56②）。
            let btn = egui::Button::new(
                egui::RichText::new(self.mode.label())
                    .color(colors.chip_text)
                    .font(style::label()),
            )
            .fill(colors.chip_bg);
            if ui.add(btn).clicked() {
                self.mode = match self.mode {
                    SearchMode::Cards => SearchMode::Decks,
                    SearchMode::Decks => SearchMode::Cards,
                };
            }
            let resp = ui
                .add(
                    egui::TextEdit::singleline(&mut self.search_buf)
                        .desired_width(SEARCH_W - 56.0)
                        .id(Id::unique("topbar_search"))
                        .text_color(colors.text)
                        // 反相区输入框随顶栏底色（#56②）：默认 visuals 是白底（scheme_a），
                        // 黑屏区白底白字 = hint 与输入文字双双不可见（home_skeleton 快照实拍定位）。
                        .background_color(colors.bg),
                )
                // 无障碍名显式补上（原由 hint_text 兼职——撤 hint 后 kittest 缺名 panic 抓出）。
                .accessible_name("搜索");
            // 快捷键「聚焦搜索」（键位表 FocusSearch）：置位后本帧 request_focus 即自清。
            // 顶栏收起 / T97 隐藏搜索段时不进这里，标志留到下次展开再用（不丢）。
            if std::mem::take(&mut self.focus_search) {
                resp.request_focus();
            }
            // 框内左端淡字「搜索」：egui 0.38 的 hint_text 强制走 widget style 的
            // weak_text_color（override_text_color = INK → 黑 hint），显式色被无视
            // （builder.rs 743「users won't be able to override it」）——黑屏区不可见，
            // 改自画可控色（hint 只剩视觉语义，无行为差异）。
            if self.search_buf.is_empty() {
                ui.painter().text(
                    egui::pos2(resp.rect.left() + 8.0, resp.rect.center().y),
                    Align2::LEFT_CENTER,
                    "搜索",
                    style::label(),
                    colors.text_dim,
                );
            }
            let focused = resp.has_focus();
            // 框内右端淡字：当前搜索快捷键（跟随键位表，T92 换表自动变）。
            if self.search_buf.is_empty() {
                ui.painter().text(
                    egui::pos2(resp.rect.right() - 6.0, resp.rect.center().y),
                    Align2::RIGHT_CENTER,
                    hotkey_hint,
                    style::label(),
                    colors.text_dim,
                );
            }
            underline(ui, &resp, colors.accent);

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
                    SearchMode::Decks => kz_core::deck::deck_search_hits(decks, &self.search_buf)
                        .into_iter()
                        .take(MAX_RESULTS)
                        .collect::<Vec<_>>(),
                };
                // 回车选首条（T91 挂账闭环，M1 收口）：下拉开着且有结果时 Enter = 点第一行
                // （点选 / 回车两条路同参——任务卡 T91 步骤 3；卡组模式空态不响应）。
                // 回车选首条（T91 挂账闭环，M1 收口）：下拉开着且有结果时 Enter = 点第一行
                // （点选 / 回车两条路同参——任务卡 T91 步骤 3；卡组模式空态不响应）。
                // 两条路的下标域不同：卡牌 = data.cards 下标，卡组 = decks 下标——必须按模式分支。
                let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
                if enter && !results.is_empty() {
                    match self.mode {
                        SearchMode::Cards => {
                            let card = &data.cards[results[0]];
                            pick = Some((card.id.clone(), self.search_buf.clone()));
                        }
                        SearchMode::Decks => {
                            self.pending_deck = Some(decks[results[0]].id.clone());
                        }
                    }
                    resp.surrender_focus();
                    self.dropdown_visible = false;
                }
                let mode = self.mode;
                let area = egui::Area::new(Id::unique("topbar_search_dd"))
                    .fixed_pos(egui::pos2(resp.rect.left(), resp.rect.bottom() + 4.0))
                    .order(egui::Order::Foreground);
                // Area 的 response rect 是整屏——「点框外」判定必须用 Frame 实绘矩形（闭包内取回）。
                let dd_out = area.show(ui.ctx(), |ui| {
                    // egui 内部绘制的边框：宽度物理像素化（0.8pt@1.25 = 一行实，
                    // 1.25pt 摊两行各 60% = 上下边线缺失，决策 #79）。
                    let frame_out = egui::Frame::default()
                        .fill(style::BG)
                        .stroke(egui::Stroke::new(
                            pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
                            style::LINE,
                        ))
                        .show(ui, |ui| {
                            ui.set_min_width(resp.rect.width());
                            if results.is_empty() {
                                let empty = match mode {
                                    SearchMode::Cards => "没有匹配的卡牌",
                                    SearchMode::Decks => "没有匹配的卡组",
                                };
                                ui.label(
                                    egui::RichText::new(empty)
                                        .color(style::MUTED)
                                        .font(style::label()),
                                );
                                return;
                            }
                            if matches!(mode, SearchMode::Decks) {
                                // 卡组行（product-spec 98）：名称 + 国家行 + n/cap。
                                for &idx in &results {
                                    let d = &decks[idx];
                                    let row_resp = ui
                                        .allocate_ui(egui::vec2(resp.rect.width(), 32.0), |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(&d.name)
                                                        .font(style::label()),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{} · {} / {}",
                                                                kz_core::deck::nation_line(
                                                                    d.main_nation,
                                                                    d.ally_nation,
                                                                    false
                                                                ),
                                                                d.total_count(),
                                                                kz_core::deck::DECK_CAP_TOTAL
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
                                    if row_resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_resp.rect,
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 12),
                                        );
                                    }
                                    if row_resp.clicked() {
                                        self.pending_deck = Some(d.id.clone());
                                        resp.surrender_focus();
                                        self.dropdown_visible = false;
                                    }
                                }
                            } else {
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
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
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

/// 文本量宽（T97 预算制：先测各段宽再定隐藏级）。
fn text_w(ui: &egui::Ui, text: &str, font: &egui::FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// 输入框下划线（与卡牌库左栏同款；色随顶栏配色——反相区白下划线）。
fn underline(ui: &egui::Ui, resp: &egui::Response, color: Color32) {
    let r = resp.rect;
    pixel::line(
        ui.painter(),
        [r.left_bottom(), r.right_bottom()],
        egui::Stroke::new(1.0, color),
    );
}
