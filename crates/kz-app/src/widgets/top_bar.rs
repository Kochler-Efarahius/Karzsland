//! 顶栏（T15）：6 导航（X1）+ 中央品牌（X2，painter 绝对居中）+ 右侧「全局搜索框外壳｜收起」（X3）。
//! 收起/展开 = 高度过渡 + 内容交叉淡（M-02，中档）；收起态保留搜索框（决策 #45）。
//! 贴右走常规布局流 + 弹性空间（坑 #15：不用 ui.put / right_to_left）。

use egui::{Align2, Id};

use crate::{pages::Route, style, widgets::anim};

/// 展开态高度 / 收起态一行高度（px）。
pub const BAR_H_EXPANDED: f32 = 44.0;
pub const BAR_H_COLLAPSED: f32 = 30.0;
/// 搜索框外壳宽（按样机「新建卡组」按钮带估，T91 接内容后按实际结果下拉调）。
const SEARCH_W: f32 = 200.0;

pub struct TopBar {
    pub expanded: bool,
    pub search_buf: String,
    /// Ctrl+K 置位 → 本帧对搜索框 request_focus，用后自清。
    pub focus_search: bool,
}

impl Default for TopBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TopBar {
    pub fn new() -> Self {
        Self { expanded: true, search_buf: String::new(), focus_search: false }
    }

    /// 画顶栏；返回本帧点击的导航页（None = 不切换）。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        hit_count: usize,
        hit_label: &str,
    ) -> Option<crate::pages::Page> {
        let ctx = ui.ctx().clone();
        // M-02：展开度 0..1（高度与内容透明度共用一条进度，中档 300/180）。
        let t = anim::toggle(&ctx, Id::unique("topbar_expand"), self.expanded, style::MOTION_MID);
        let height = egui::remap_clamp(t, 0.0..=1.0, BAR_H_COLLAPSED..=BAR_H_EXPANDED);

        let mut clicked = None;
        egui::Panel::top("kz_top_bar")
            .exact_size(height)
            .show_separator_line(false)
            .show(ui, |ui| {
                let rect = ui.clip_rect();
                // 交叉淡：展开行在 t>0.5 侧淡入（(t-0.5)*2），收起行在 t<0.5 侧淡入（1-t*2）。
                if t > 0.5 {
                    ui.set_opacity((t - 0.5) * 2.0);
                    clicked = self.expanded_row(ui, route);
                } else {
                    ui.set_opacity(1.0 - t * 2.0);
                    self.collapsed_row(ui, route, hit_count, hit_label);
                }
                // 品牌：绝对居中画在可视面板中线（X2 已有；0.38 Panel 闭包内用 clip_rect，坑 #15）。
                ui.painter().text(
                    egui::pos2(rect.center().x, rect.center().y),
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
        clicked
    }

    /// 展开行：6 导航（X1）｜弹性空间｜搜索框外壳｜收起 ▴（X3）。
    fn expanded_row(&mut self, ui: &mut egui::Ui, route: &Route) -> Option<crate::pages::Page> {
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            for page in crate::pages::Page::ALL {
                let selected = route.current == page;
                let text = if selected {
                    egui::RichText::new(page.label()).font(style::label_strong())
                } else {
                    egui::RichText::new(page.label()).font(style::label()).color(style::MUTED)
                };
                let resp = ui.add(egui::Button::new(text));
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
            self.search_shell(ui);
            ui.add_space(8.0);
            if ui
                .button(egui::RichText::new("收起 ▴").font(style::label()).color(style::MUTED))
                .clicked()
            {
                self.expanded = false;
            }
        });
        clicked
    }

    /// 收起态一行（X4，搜索框保留 #45）：品牌｜当前页｜计数｜弹性｜搜索框｜展开顶栏 ▾。
    fn collapsed_row(
        &mut self,
        ui: &mut egui::Ui,
        route: &Route,
        hit_count: usize,
        hit_label: &str,
    ) {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(route.current.label()).font(style::label_strong()));
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!("{} {}", crate::pages::cards::fmt_thousands(hit_count), hit_label))
                    .font(style::label())
                    .color(style::MUTED),
            );
            let right_w = SEARCH_W + 8.0 + 84.0;
            ui.add_space((ui.available_width() - right_w).max(8.0));
            self.search_shell(ui);
            ui.add_space(8.0);
            if ui
                .button(egui::RichText::new("展开顶栏 ▾").font(style::label()).color(style::MUTED))
                .clicked()
            {
                self.expanded = true;
            }
        });
    }

    /// 搜索框外壳（X3）：框内左端黑底模式按钮「卡牌」+ 下划线输入框。内容与模式切换在 T91。
    fn search_shell(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let btn = egui::Button::new(
                egui::RichText::new("卡牌").color(style::ON_INK).font(style::label()),
            )
            .fill(style::INK);
            let mode = ui.add(btn);
            mode.on_hover_text("搜索模式（卡牌 / 卡组）——T91 接入");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_buf)
                    .desired_width(SEARCH_W - 56.0)
                    .id(Id::unique("topbar_search"))
                    .hint_text(egui::RichText::new("搜索").color(style::MUTED2)),
            );
            let focus = self.focus_search;
            if focus {
                resp.request_focus();
            }
            underline(ui, &resp);
        });
        self.focus_search = false;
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
