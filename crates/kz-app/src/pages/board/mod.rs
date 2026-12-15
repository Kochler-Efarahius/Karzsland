//! 测评白板：页头（标题 / 板名 / 计数）+ 标签行（B1）+ 左侧工具面板（B2）+
//! 画布区（细边框、平移缩放、对象渲染与命中、选择工具、撤销重做）。
//! T56 = 标签行（新建/切换/重命名/删除软删/缩放比/1:1/导出 PNG 占位）+ 工具面板
//! （九钮切换 + 着色状态）；画布与交互基础是 T55 的，工具行为随 T57–T59。
//!
//! 数据流（仿编辑器 T35 工作副本模式，自动保存随 T60）：改动全落工作副本 `data`；
//! 离开页面（切页 / 关窗）flush 落库一次；标签行的切换 / 新建 / 删除在动作前先
//! flush（tabs.rs）。对象身份 = 数组下标（T54 模型无对象级唯一 id，叠放序即身份）；
//! 撤销 / 删除会令下标失效，此刻清空选中集。

pub mod canvas;
pub mod interact;
pub(crate) mod tabs;
pub mod tools;
pub(crate) mod undo;

pub(crate) use canvas::WHEEL_FACTOR;

use egui::{FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};

use kz_core::{BoardObject, COLOR_BLACK};

use crate::style;
use crate::widgets::{pixel, text};

/// 选中角标边长（样机 09 黑角标形态，T53 探针同值）。
pub(crate) const HANDLE: f32 = 7.0;
/// 画布区与页面左右的留白（左留白同时是工具面板的左缘）。
pub(crate) const CANVAS_MARGIN_X: f32 = 24.0;
/// 页头与标签行 / 画布的间距。
const CANVAS_GAP_TOP: f32 = 8.0;
/// 画布区与页面底缘的留白。
const CANVAS_MARGIN_BOTTOM: f32 = 16.0;
/// 工具面板与画布的间距（样机 09：面板右缘到画布左缘 ≈24px）。
pub(crate) const TOOL_CANVAS_GAP: f32 = 24.0;
/// 画布右上角小钮离画布内缘的留白。
const BTN_MARGIN: f32 = 8.0;
/// 小钮高（侧栏控件同款）。
const BTN_H: f32 = style::CHIP_H;
/// 小钮水平内距。
pub(crate) const BTN_PAD_X: f32 = 10.0;

/// 测评白板页状态。
pub struct BoardPage {
    /// 已加载板 id（None = 未加载：无用户库 / 库读失败；页面仍可用内存态画布）。
    pub loaded_id: Option<String>,
    /// 板标题（选中标签 / 页头显示；「测评白板 N」）。
    pub title: String,
    /// 标签序 + 创建时刻（board_update 全列覆盖要原样带回）。
    sort_order: i64,
    created_at: String,
    /// 工作副本（T35 编辑器同模式）：加 / 删 / 移动 / 撤销重做全改它，离页 flush。
    pub data: kz_core::BoardData,
    /// 有未落库改动。
    pub dirty: bool,
    /// 加载失败信息（页头显示一次，不逐帧重试防刷屏）。
    pub load_error: Option<String>,
    /// 标签行操作失败信息（保存 / 新建 / 重命名 / 删除；页头显示，切换板后清）。
    pub op_error: Option<String>,
    /// 板标签（id + 标题；首载 / 新建 / 改名 / 删除后 reload——tabs.rs）。
    pub(crate) tabs: Vec<tabs::BoardTab>,
    /// 当前工具（B2；默认选择。选择工具 = T55 交互；其余 T57/T58 接行为）。
    pub tool: tools::Tool,
    /// 当前着色（决策 #105：色板当前只黑一格；本任务只存状态，T58+ 工具取色源）。
    pub brush_color: String,
    /// 着色小面板展开中（视觉态，测试可直驱）。
    pub color_open: bool,
    /// 快捷键 W 置位：请求新建便签（坑 #61 三点：App::hotkeys 置位、T57 弹窗
    /// 消费并 take 清除——本任务只置位）。
    pub want_new_note: bool,
    /// 视图（画布变换；渲染与命中共用）。
    pub view: canvas::View,
    /// 选中集（对象下标，叠放序身份）。
    pub selected: Vec<usize>,
    /// 撤销 / 重做栈（对象表快照）。
    hist: undo::History,
    /// 交互态（框选 / 拖动）。
    pub(crate) inter: interact::Interaction,
    /// 重命名浮层外壳（widgets::modal）。
    pub(crate) modal: crate::widgets::modal::Modal,
    /// 删除确认浮层（widgets::confirm）。
    pub(crate) confirm: crate::widgets::confirm::ConfirmDialog,
    /// 挂起的浮层动作（PendingConfirm 模式）。
    pub(crate) pending: Option<tabs::Pending>,
    /// 重命名输入缓冲（浮层开时预填当前标题）。
    pub(crate) rename_buf: String,
}

impl Default for BoardPage {
    fn default() -> Self {
        Self {
            loaded_id: None,
            title: String::new(),
            sort_order: 0,
            created_at: String::new(),
            data: kz_core::BoardData::default(),
            dirty: false,
            load_error: None,
            op_error: None,
            tabs: Vec::new(),
            tool: tools::Tool::default(),
            brush_color: COLOR_BLACK.to_owned(),
            color_open: false,
            want_new_note: false,
            view: canvas::View::default(),
            selected: Vec::new(),
            hist: undo::History::default(),
            inter: interact::Interaction::default(),
            modal: crate::widgets::modal::Modal::new(),
            confirm: crate::widgets::confirm::ConfirmDialog::default(),
            pending: None,
            rename_buf: String::new(),
        }
    }
}

impl BoardPage {
    /// 进页第一步（App 在分发处调用）：无活动白板时经
    /// [`kz_store::Store::ensure_default_board`] 兜底一块（T54「空库自动有一块板」
    /// 的接线）；已有则取标签序第一块。懒加载一次；失败记 [`Self::load_error`]。
    pub fn ensure_board(&mut self, store: &mut kz_store::Store) {
        if self.loaded_id.is_some() || self.load_error.is_some() {
            return;
        }
        match store.ensure_default_board() {
            Ok(b) => {
                self.loaded_id = Some(b.id.clone());
                self.title = b.title;
                self.sort_order = b.sort_order;
                self.created_at = b.created_at;
                self.data = b.data;
                self.dirty = false;
                self.hist.clear();
                self.selected = Vec::new();
                self.reload_tabs(store);
            }
            Err(e) => self.load_error = Some(e.to_string()),
        }
    }

    /// 加一个对象（撤销栈入栈一条；测试同路径）。
    pub fn add_object(&mut self, obj: BoardObject) {
        self.hist.push(self.data.objects.clone());
        self.data.objects.push(obj);
        self.dirty = true;
    }

    /// 待落库的整板（dirty 才有值；updated_at 由落库方填 now——board_update 全列
    /// 覆盖时列值以传入时刻为准）。
    pub fn board_for_save(&self) -> Option<kz_core::Board> {
        if !self.dirty {
            return None;
        }
        Some(kz_core::Board {
            id: self.loaded_id.clone()?,
            title: self.title.clone(),
            data: self.data.clone(),
            sort_order: self.sort_order,
            created_at: self.created_at.clone(),
            updated_at: String::new(),
        })
    }

    /// 落库成功（App 调用）。
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    /// 页面主入口（App 分发调用；`store` 缺失 = 无用户库：标签操作置灰）。
    pub fn show(&mut self, ui: &mut egui::Ui, mut store: Option<&mut kz_store::Store>) {
        let ctx = ui.ctx().clone();

        // 页面底（kittest wgpu 清屏是透明黑——坑 #38：显式铺白底让黄金图与实机一致）。
        let avail = ui.available_rect_before_wrap();
        ui.painter().rect_filled(avail, 0.0, style::BG);

        self.header(ui);

        // 标签行（B1）：左标签 / 右操作钮；占行高后画布再起。
        let row_top = ui.cursor().top();
        let row_rect = Rect::from_min_max(
            Pos2::new(avail.left(), row_top),
            Pos2::new(avail.right(), row_top + tabs::TAB_ROW_H),
        );
        self.tab_row(ui, row_rect, store.as_deref_mut());
        ui.add_space(tabs::TAB_ROW_H);

        // 画布矩形 = 标签行以下、工具面板右侧整块收边（样机 09：面板在画布外）。
        let avail = ui.available_rect_before_wrap();
        let canvas_rect = Rect::from_min_max(
            Pos2::new(
                avail.left() + CANVAS_MARGIN_X + tools::TOOL_PANEL_W + TOOL_CANVAS_GAP,
                avail.top() + CANVAS_GAP_TOP,
            ),
            Pos2::new(
                avail.right() - CANVAS_MARGIN_X,
                avail.bottom() - CANVAS_MARGIN_BOTTOM,
            ),
        );

        // 工具面板（B2；画布顶对齐）。本任务只切状态。
        let panel_origin = Pos2::new(avail.left() + CANVAS_MARGIN_X, canvas_rect.top());
        if let Some(t) = tools::tools_panel(
            ui,
            panel_origin,
            self.tool,
            &mut self.color_open,
            &mut self.brush_color,
        ) {
            self.tool = t;
        }

        // 画布右上角「适应内容」（B1 未画，T55 保留；「1:1」已迁标签行右端）。
        let r_fit = self.fit_button_rect(ui, canvas_rect);
        let clicked_fit = canvas_button(ui, "board_btn_fit", "适应内容", r_fit);
        let over_widget = ctx.pointer_interact_pos().is_some_and(|p| r_fit.contains(p));
        if clicked_fit {
            self.view.fit_content(&self.data.objects, canvas_rect);
        }

        // 浮层开着 → 画布交互与快捷键整帧让位（原始事件不看 widget 消费态，
        // 不让位会在确认钮点击帧穿透到画布命中）。
        let modal_open = self.modal.active() || self.confirm.active();
        if !modal_open {
            // 快捷键 → 指针交互 → 绘制（帧序 = 探针口径）。
            self.handle_keys(&ctx);
            self.step(&ctx, canvas_rect, over_widget);
        }

        let painter = ui.painter_at(canvas_rect);
        let view = self.view;
        canvas::paint_objects(&painter, &self.data.objects, view);
        // 选中四角角标（B4）。
        for &i in &self.selected {
            if let Some(obj) = self.data.objects.get(i) {
                if let Some(g) = canvas::obj_geometry(obj) {
                    let corners = g.corners_screen(view);
                    let mut ring = corners.to_vec();
                    ring.push(corners[0]);
                    painter.add(egui::Shape::line(ring, Stroke::new(1.0, style::INK)));
                    for c in corners {
                        painter.rect_filled(
                            Rect::from_center_size(c, Vec2::splat(HANDLE)),
                            0.0,
                            style::INK,
                        );
                    }
                }
            }
        }
        // 框选矩形（拖动中）。
        if let Some((a, b)) = self.inter.marquee {
            let r = Rect::from_two_pos(view.to_screen(a), view.to_screen(b));
            painter.rect_filled(r, 0.0, egui::Color32::from_black_alpha(20));
            pixel::stroke_rect(
                &painter,
                r,
                Stroke::new(1.0, style::INK),
                StrokeKind::Inside,
            );
        }
        // 画布细边框（B3：方案 A 细线 = hair 色）。
        pixel::stroke_rect(
            &painter,
            canvas_rect,
            Stroke::new(1.0, style::HAIR),
            StrokeKind::Inside,
        );

        // 浮层最后画（页之上）：重命名下划线输入 / 删除确认。
        self.draw_modals(ui, store);
    }

    /// 页头：标题 + 板名 + 加载错误 | 计数（右端手动定位——坑 #27，
    /// 不在 shrink 行里嵌 RTL）。缩放比例已迁标签行右端（B1）。
    fn header(&mut self, ui: &mut egui::Ui) {
        let count_text = format!("{} 对象", self.data.objects.len());
        let load_err = self.load_error.clone();
        let op_err = self.op_error.clone();
        let title = self.title.clone();
        let font = style::side_font();
        let right_w = text::text_w(ui, &count_text, &font) + 24.0;
        ui.horizontal(|ui| {
            ui.add_space(CANVAS_MARGIN_X);
            ui.label(
                RichText::new("测评白板")
                    .font(FontId::proportional(20.0))
                    .strong(),
            );
            if !title.is_empty() {
                ui.add_space(12.0);
                ui.label(RichText::new(&title).font(font.clone()).color(style::DIM));
            }
            if let Some(err) = load_err {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("加载失败：{err}"))
                        .font(font.clone())
                        .color(style::DANGER),
                );
            }
            if let Some(err) = op_err {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(err)
                        .font(font.clone())
                        .color(style::DANGER),
                );
            }
            // 右端计数：撑开剩余宽（shrink 行内先量后让位）。
            let left_used = CANVAS_MARGIN_X
                + text::text_w(ui, "测评白板", &FontId::proportional(20.0))
                + 12.0
                + text::text_w(ui, &title, &font)
                + 12.0;
            let gap = (ui.available_width() - left_used - right_w - 12.0).max(0.0);
            ui.add_space(gap);
            ui.label(RichText::new(count_text).font(font).color(style::DIM));
            ui.add_space(CANVAS_MARGIN_X);
        });
    }

    /// 右上角「适应内容」小钮矩形（右上角；1:1 已迁标签行）。
    fn fit_button_rect(&self, ui: &mut egui::Ui, canvas: Rect) -> Rect {
        let font = style::side_font();
        let w_fit = text::text_w(ui, "适应内容", &font) + BTN_PAD_X * 2.0;
        Rect::from_min_size(
            Pos2::new(canvas.right() - BTN_MARGIN - w_fit, canvas.top() + BTN_MARGIN),
            Vec2::new(w_fit, BTN_H),
        )
    }
}

/// 画布右上角文本小钮（自绘 = 补无障碍标签，坑 #38）。
fn canvas_button(ui: &mut egui::Ui, id: &'static str, label: &'static str, rect: Rect) -> bool {
    let resp = ui.interact(
        rect,
        egui::Id::unique(("board_page", id)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label));
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        0.0,
        if resp.hovered() {
            style::SURFACE2
        } else {
            style::BG
        },
    );
    pixel::stroke_rect(
        &painter,
        rect,
        Stroke::new(1.0, style::HAIR),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        style::side_font(),
        style::INK,
    );
    resp.clicked()
}
