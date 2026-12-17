//! 顶栏（T15）：6 导航（X1）+ 中央品牌（X2，painter 绝对居中）+ 右侧「全局搜索框｜收起」（X3）。
//! 收起/展开 = 高度过渡 + 内容交叉淡（M-02，中档）；收起态保留搜索框（决策 #45）。
//! 贴右走常规布局流 + 弹性空间（坑 #15：不用 ui.put / right_to_left）。
//! T91：搜索框实装——卡牌 / 卡组模式切换、输入即出结果下拉（≤8 条，缩略图+卡名+K 费）、
//! 焦点纪律（输入中全局单键不触发；Esc / 点框外收下拉）、框内右端淡字提示当前快捷键。

use super::pixel;
use egui::{Align2, Color32, Id, Key, Pos2};
use kz_core::{search_hits, OfficialData};
use kz_media::CardMedia;

use crate::{
    pages::Route,
    style,
    widgets::{anim, text::text_w},
};
mod search;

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

/// 顶栏四统计（T84 / 产品 §3.10「顶栏统计四项勾选」）：值 + 勾选（`shown` 顺序 =
/// kz-core `TOPBAR_STAT_KEYS`：cards / diy / decks / boards）。数据源在 app.rs
/// 每帧装配（官方卡 / DIY 缓存 / 卡组缓存 / 库 board_count）——勾选改动即时生效
/// 由 App 缓存同步（settings_after_show），这里只管画。
pub struct TopBarStats {
    pub cards: usize,
    pub diy: usize,
    pub decks: usize,
    pub boards: usize,
    /// 四项各自显示与否（kz-core `topbar_stats_or` 读侧装配）。
    pub shown: [bool; 4],
}

/// 旧版 live.js `TSTAT_DEFS` 同表：统计项 key → 中文标签（渲染序随 TOPBAR_STAT_KEYS）。
const STAT_LABELS: [&str; 4] = ["总卡牌数", "DIY 卡牌数", "卡组数", "白板数"];

impl TopBarStats {
    fn value(&self, i: usize) -> usize {
        [self.cards, self.diy, self.decks, self.boards][i]
    }
}

pub struct TopBar {
    pub expanded: bool,
    /// 收起/展开钮点击后的新状态（T84：App 取走落 `topbar_collapsed` 键——旧版
    /// live.js「切换即 save」口径）。None = 本帧未点。
    pub collapsed_toggled: Option<bool>,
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
            collapsed_toggled: None,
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
    /// `stats`：四统计（T84，展开行计数区按勾选渲染）。
    #[allow(clippy::too_many_arguments)] // 顶栏输入即这十样，包 struct 反增间接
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
        stats: &TopBarStats,
    ) -> TopBarOutput {
        let ctx = ui.ctx().clone();
        // M-02：展开度 0..1（高度与内容透明度共用一条进度，中档 300/180）。
        // 减少动效（产品 106）：高度 remap 直接到位——透明度交叉淡与同一进度同源，
        // 一并直取终值（此点无独立透明度落点，见 T82c 报告）。
        let t = if anim::reduce_motion(&ctx) {
            if self.expanded {
                1.0
            } else {
                0.0
            }
        } else {
            anim::toggle(
                &ctx,
                Id::unique("topbar_expand"),
                self.expanded,
                style::MOTION_MID,
            )
        };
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
        // T84 统计区宽（与 stats_row 同一副尺，见 stats_row_w）。
        let stats_w = stats_row_w(ui, stats);
        let avail = ui.available_width() - 24.0;
        // 展开态：全显 → 超则藏统计（T84 辅助信息最先降级，先于 T6 品牌）→ 再藏搜索（T3）→ 再藏导航（T2）。
        let over = stats_w + nav_w + search_w + fold_w > avail;
        let hide_stats = over;
        let hide_search = over && nav_w + search_w + fold_w > avail;
        let hide_nav = hide_search && nav_w + fold_w > avail;
        // 品牌（T6）：导航右缘与右区左缘之间的空隙装不下品牌 + 安全距 → 藏。
        let left_end = 12.0 + if hide_nav { 0.0 } else { nav_w };
        let right_w = (if hide_stats { 0.0 } else { stats_w })
            + if hide_search {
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
                        hide_stats,
                        hide_search,
                        hide_nav,
                        stats,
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

    /// 展开行：6 导航（X1，无框文字钮）｜弹性空间｜四统计（T84 勾选）｜搜索框｜收起（painter ∧，X3）。
    /// 统计区落位照旧版现行（scheme D `tstats + tsearch`：统计贴搜索框左侧）——
    /// 设置页草图副题「统计显示在顶栏收起前的计数区」同口径。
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
        hide_stats: bool,
        hide_search: bool,
        hide_nav: bool,
        stats: &TopBarStats,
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
              // 弹性空间：把「统计｜搜索框｜收起」推到贴右（坑 #15 规避）；降级后只剩剩余件。
            let right_w = (if hide_stats {
                0.0
            } else {
                stats_row_w(ui, stats)
            }) + if hide_search {
                64.0
            } else {
                SEARCH_W + 8.0 + 64.0
            };
            ui.add_space((ui.available_width() - right_w).max(8.0));
            if !hide_stats {
                stats_row(ui, stats, colors);
                ui.add_space(16.0);
            }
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
                self.collapsed_toggled = Some(true);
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
        // 无障碍名 = 面文（T84：kittest 按名点收起/展开顶栏；读屏同源）。
        let label = text.to_owned();
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label.clone())
        });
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
                self.collapsed_toggled = Some(false);
            }
        })
    }
}

/// 统计区总宽（量宽与 [`stats_row`] 同一副尺——布局预算用；隐藏项不计）。
fn stats_row_w(ui: &egui::Ui, stats: &TopBarStats) -> f32 {
    let label_font = style::label();
    let num_font = style::label_strong();
    let shown = STAT_LABELS
        .iter()
        .enumerate()
        .filter(|(i, _)| stats.shown[*i])
        .collect::<Vec<_>>();
    let pairs: f32 = shown
        .iter()
        .map(|(i, label)| {
            text_w(
                ui,
                &crate::widgets::text::fmt_thousands(stats.value(*i)),
                &num_font,
            ) + 4.0
                + text_w(ui, label, &label_font)
        })
        .sum();
    pairs + 16.0 * shown.len().saturating_sub(1) as f32
}

/// 四统计行（T84）：数（粗）+ 标签（淡）成对；旧版 live.js `.kz-tstat` 的行内版
/// （b=13px 数字 + 灰标签）。allocate_exact_size 占位（painter 文本不进布局流）；
/// 整区注册一个 Label 无障碍节点（坑 #36：painter 画的文本不进树，读屏与
/// kittest 靠它）。
fn stats_row(ui: &mut egui::Ui, stats: &TopBarStats, colors: &BarColors) {
    let label_font = style::label();
    let num_font = style::label_strong();
    let w = stats_row_w(ui, stats);
    let mut a11y = Vec::new();
    let shown = STAT_LABELS
        .iter()
        .enumerate()
        .filter(|(i, _)| stats.shown[*i])
        .collect::<Vec<_>>();
    for (i, label) in &shown {
        a11y.push(format!(
            "{label} {}",
            crate::widgets::text::fmt_thousands(stats.value(*i))
        ));
    }
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
    let joined = a11y.join("，");
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Label,
            true,
            format!("顶栏统计 {joined}"),
        )
    });
    let p = ui.painter().clone();
    let cy = rect.center().y;
    let mut x = rect.left();
    for (n, (i, label)) in shown.iter().enumerate() {
        if n > 0 {
            x += 16.0;
        }
        let num = crate::widgets::text::fmt_thousands(stats.value(*i));
        p.text(
            Pos2::new(x, cy),
            egui::Align2::LEFT_CENTER,
            &num,
            num_font.clone(),
            colors.text,
        );
        x += text_w(ui, &num, &num_font) + 4.0;
        p.text(
            Pos2::new(x, cy),
            egui::Align2::LEFT_CENTER,
            *label,
            label_font.clone(),
            colors.text_dim,
        );
        x += text_w(ui, label, &label_font);
    }
}
