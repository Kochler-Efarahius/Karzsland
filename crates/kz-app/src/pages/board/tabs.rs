//! 标签行（T56 / B1，样机 09）：左 = 板标签横排（选中加粗 + 底线）；右 = 新建 /
//! 重命名 / 删除 / 缩放比例（只读） / 1:1 / 导出 PNG。新建 / 切换 / 重命名 / 删除
//! 直接走用户库（`board_insert` / `board_update` / `board_delete` 软删，T61 接回收站
//! 快照）；删除按 [`kz_core::settings::keys::CONFIRM_DELETE_BOARD`]（默认开）弹确认
//! 浮层（`widgets::confirm` 外壳 + PendingConfirm 模式），重命名 = 浮层下划线输入
//! （T38 名称输入模式）。
//!
//! 「导出 PNG」T60 转正：点击上报 `requested_export`（app.rs 空板检查 + rfd 保存
//! 对话框 + sw 渲染）；未载板（无库环境）保持置灰。板列表 [`BoardTab`] 只留 id +
//! 标题（渲染用；整板数据按需 `board_get`，避免逐帧克隆 data_json）。新建
//! sort_order = max+1（T54 留给本任务的接尾规则）。

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use kz_core::Board;

use crate::style;
use crate::widgets::{pixel, text};

use super::BoardPage;

/// 标签行高（样机 09：页头下一行 ≈32px）。
pub(crate) const TAB_ROW_H: f32 = 32.0;
/// 标签水平内距。
const TAB_PAD_X: f32 = 12.0;
/// 标签间距。
const TAB_GAP: f32 = 24.0;
/// 右侧钮间距。
const BTN_GAP: f32 = 16.0;
/// 行内钮高（点击热区）。
const ROW_BTN_H: f32 = 22.0;

/// 一条标签（渲染只用 id + 标题；整板数据按需从库取）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoardTab {
    pub(crate) id: String,
    pub(crate) title: String,
}

/// 挂起的标签行操作（PendingConfirm 模式：点钮先立案，浮层确认后执行）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pending {
    /// 重命名浮层开着。
    Rename,
    /// 删除确认浮层开着。
    Delete,
}

/// 标签行右侧一项（枚举而非字符串——文案要区分「可点钮 / 只读文本 / 置灰占位」）。
enum RowItem {
    New,
    Rename,
    Delete,
    /// 缩放比例只读文本（B1：显示用）。
    Zoom(String),
    OneToOne,
    /// 链接视图开关（T57 / M-15；旧版 tab 栏「链接视图：关/开」同位 = 1:1 与
    /// 导出 PNG 之间，文案同款）。携带当前开关态（拼文案用）。
    LinkView(bool),
    /// 导出 PNG 占位（置灰，T60 接出图）。
    Export,
}

impl RowItem {
    /// 文案（Zoom / LinkView 动态）。
    fn label(&self) -> String {
        match self {
            RowItem::New => "新建".to_owned(),
            RowItem::Rename => "重命名".to_owned(),
            RowItem::Delete => "删除".to_owned(),
            RowItem::Zoom(s) => s.clone(),
            RowItem::OneToOne => "1:1".to_owned(),
            RowItem::LinkView(on) => format!("链接视图：{}", if *on { "开" } else { "关" }),
            RowItem::Export => "导出 PNG".to_owned(),
        }
    }

    /// 是否文字钮（可点，带水平内距热区）；Zoom 是只读文本。Export 可点但保持
    /// 原占位同宽（无内距）——不扰既有关键图（T56 基线像素零移位）。
    fn is_button(&self) -> bool {
        matches!(
            self,
            RowItem::New
                | RowItem::Rename
                | RowItem::Delete
                | RowItem::OneToOne
                | RowItem::LinkView(_)
        )
    }
}

impl BoardPage {
    /// 标签行整行（B1）。`row` = 行矩形（页头以下）；`store` 缺失时
    /// 新建 / 重命名 / 删除置灰（画布仍可用内存态，T55 口径）。
    pub(crate) fn tab_row(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        mut store: Option<&mut kz_store::Store>,
    ) {
        let ppp = ui.ctx().pixels_per_point();
        let font = style::side_font();
        let font_sel = style::side_font_strong();
        let cy = row.center().y;

        // ── 左：板标签（选中加粗 + 底线）。
        let mut x = row.left() + super::CANVAS_MARGIN_X;
        let tabs = self.tabs.clone();
        for b in &tabs {
            let selected = Some(&b.id) == self.loaded_id.as_ref();
            let w = text::text_w(ui, &b.title, if selected { &font_sel } else { &font })
                + TAB_PAD_X * 2.0;
            let r = pixel::snap_rect(
                Rect::from_min_size(Pos2::new(x, cy - ROW_BTN_H / 2.0), Vec2::new(w, ROW_BTN_H)),
                ppp,
            );
            let resp = ui.interact(r, egui::Id::unique(("board_tab", &b.id)), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::accesskit::Role::Tab,
                    true,
                    selected,
                    b.title.clone(),
                )
            });
            let painter = ui.painter_at(r);
            if !selected && resp.hovered() {
                painter.rect_filled(r, 0.0, style::SURFACE2);
            }
            painter.text(
                Pos2::new(r.left() + TAB_PAD_X, cy),
                Align2::LEFT_CENTER,
                &b.title,
                if selected {
                    font_sel.clone()
                } else {
                    font.clone()
                },
                if selected { style::INK } else { style::MUTED },
            );
            if selected {
                // 底线（样机 09 / 顶栏导航同语言：文字底 2px、1.5pt 实线，坑 #47 走 pixel）。
                pixel::line(
                    &painter,
                    [
                        Pos2::new(r.left() + TAB_PAD_X, r.bottom() + 2.0),
                        Pos2::new(r.right() - TAB_PAD_X, r.bottom() + 2.0),
                    ],
                    Stroke::new(1.5, style::INK),
                );
            }
            if resp.clicked() && !selected {
                if let Some(st) = store.as_deref_mut() {
                    self.switch_tab(st, &b.id);
                }
            }
            x += w + TAB_GAP;
        }

        // ── 右：新建 / 重命名 / 删除 / 缩放比例 / 1:1 / 导出 PNG（右对齐，从右往左放）。
        let has_store = store.is_some() && self.loaded_id.is_some();
        let items = [
            RowItem::New,
            RowItem::Rename,
            RowItem::Delete,
            RowItem::Zoom(format!("{}%", (self.view.zoom * 100.0).round() as i32)),
            RowItem::OneToOne,
            RowItem::LinkView(self.link_view),
            RowItem::Export,
        ];
        let mut rx = row.right() - super::CANVAS_MARGIN_X;
        for item in items.iter().rev() {
            let label = item.label();
            let w = text::text_w(ui, &label, &font)
                + if item.is_button() {
                    2.0 * super::BTN_PAD_X
                } else {
                    0.0
                };
            rx -= w;
            let r = pixel::snap_rect(
                Rect::from_min_size(Pos2::new(rx, cy - ROW_BTN_H / 2.0), Vec2::new(w, ROW_BTN_H)),
                ppp,
            );
            match item {
                RowItem::New => {
                    let clicked = row_text_button(ui, r, &label, has_store);
                    if clicked && has_store {
                        if let Some(st) = store.as_deref_mut() {
                            self.board_new(st, ui.ctx().time());
                        }
                    }
                }
                RowItem::Rename => {
                    let clicked = row_text_button(ui, r, &label, has_store);
                    if clicked && has_store {
                        self.open_rename(ui.ctx().time());
                    }
                }
                RowItem::Delete => {
                    let clicked = row_text_button(ui, r, &label, has_store);
                    if clicked && has_store {
                        if let Some(st) = store.as_deref_mut() {
                            self.request_delete(st, ui.ctx().time());
                        }
                    }
                }
                RowItem::OneToOne => {
                    if row_text_button(ui, r, &label, true) {
                        self.view.reset_scale();
                    }
                }
                RowItem::LinkView(_) => {
                    // M-15 开关：切态即生效（渲染层按本标志分层；关 = 停止重绘请求
                    // 回静止零重绘）。widget_info 选中态 = 链接视图开着。
                    let resp = ui.interact(r, egui::Id::unique("board_link_view"), Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::accesskit::Role::Button,
                            true,
                            self.link_view,
                            label.clone(),
                        )
                    });
                    let painter = ui.painter_at(r);
                    if resp.hovered() {
                        painter.rect_filled(r, 0.0, style::SURFACE2);
                    }
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        &label,
                        style::side_font(),
                        style::INK,
                    );
                    if resp.clicked() {
                        self.link_view = !self.link_view;
                    }
                }
                RowItem::Zoom(_) => {
                    // 只读文本也进无障碍树（产品 64 六件套断言齐）。
                    let resp = ui.interact(r, egui::Id::unique("board_zoom_label"), Sense::hover());
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, label.clone())
                    });
                    let painter = ui.painter_at(r);
                    painter.text(
                        Pos2::new(r.center().x, cy),
                        Align2::CENTER_CENTER,
                        &label,
                        font.clone(),
                        style::DIM,
                    );
                }
                RowItem::Export => {
                    // T60 转正：载板即可点（点击上报 app.rs 出图）；无板（无库环境）
                    // 保持置灰——与新建 / 重命名 / 删除同灰态口径。
                    let clicked = row_text_button(ui, r, &label, has_store);
                    if clicked && has_store {
                        self.requested_export = true;
                    }
                }
            }
            rx -= BTN_GAP;
        }
    }

    // ===== 浮层（重命名 / 删除确认）=====

    /// 帧末画浮层（重命名下划线输入 / 删除确认；便签 / 选卡在 mod.rs 页内直画）。
    /// 打开中每帧都要画——遮罩与关闭动画在壳里；确认动作直接落库（`store` = 本帧库句柄）。
    pub(crate) fn draw_modals(
        &mut self,
        ui: &mut egui::Ui,
        mut store: Option<&mut kz_store::Store>,
    ) {
        // 删除确认（widgets::confirm 外壳）。
        if self.confirm.active() {
            if self.confirm.show(ui) {
                if let Some(st) = store.as_deref_mut() {
                    self.board_delete(st);
                }
            }
            if !self.confirm.active() && self.pending == Some(Pending::Delete) {
                self.pending = None;
            }
        }
        // 重命名浮层（modal 外壳 + 下划线输入）。
        if self.pending == Some(Pending::Rename) {
            let Some((t, done)) = self.modal.progress(ui.ctx()) else {
                self.pending = None;
                return;
            };
            if done {
                self.modal.finish();
                self.pending = None;
                return;
            }
            if self.modal.mask_clicked(ui, t) {
                self.pending = None;
                return;
            }
            if !self.modal.live() {
                return;
            }
            let mut commit = false;
            let mut buf = std::mem::take(&mut self.rename_buf);
            crate::widgets::modal::panel(
                ui,
                "board_rename",
                Vec2::new(360.0, 168.0),
                t,
                |ui, panel, p| {
                    p.text(
                        Pos2::new(panel.center().x, panel.top() + 26.0),
                        Align2::CENTER_CENTER,
                        "重命名白板",
                        FontId::proportional(14.0),
                        style::INK,
                    );
                    let ir = Rect::from_min_max(
                        Pos2::new(panel.left() + 40.0, panel.top() + 62.0),
                        Pos2::new(panel.right() - 40.0, panel.top() + 86.0),
                    );
                    let resp = ui.put(
                        ir,
                        egui::TextEdit::singleline(&mut buf)
                            .font(style::label())
                            .text_color(style::INK)
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::ZERO),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::TextInput,
                            true,
                            "白板名称",
                        )
                    });
                    {
                        let painter = ui.painter_at(ir);
                        pixel::line(
                            &painter,
                            [ir.left_bottom(), ir.right_bottom()],
                            Stroke::new(1.0, style::INK),
                        );
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit = true;
                    }
                    // 两钮（confirm.rs 同版式：取消 | 确认）。
                    let ppp = ui.ctx().pixels_per_point();
                    let bw = 108.0;
                    let cancel = pixel::snap_rect(
                        Rect::from_min_size(
                            Pos2::new(panel.center().x - bw - 12.0, panel.bottom() - 44.0),
                            Vec2::new(bw, 28.0),
                        ),
                        ppp,
                    );
                    let ok = pixel::snap_rect(
                        Rect::from_min_size(
                            Pos2::new(panel.center().x + 12.0, panel.bottom() - 44.0),
                            Vec2::new(bw, 28.0),
                        ),
                        ppp,
                    );
                    let no = ui.interact(cancel, egui::Id::unique("br_no"), Sense::click());
                    no.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消")
                    });
                    if no.clicked() {
                        self.modal.close(ui.ctx().time());
                    }
                    pixel::stroke_rect(
                        p,
                        cancel,
                        Stroke::new(1.0, style::INK),
                        egui::StrokeKind::Inside,
                    );
                    p.text(
                        cancel.center(),
                        Align2::CENTER_CENTER,
                        "取消",
                        FontId::proportional(12.0),
                        style::INK,
                    );
                    let yes = ui.interact(ok, egui::Id::unique("br_yes"), Sense::click());
                    yes.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "确认")
                    });
                    if yes.clicked() {
                        commit = true;
                    }
                    p.rect_filled(ok, 0.0, style::INK);
                    p.text(
                        ok.center(),
                        Align2::CENTER_CENTER,
                        "确认",
                        FontId::proportional(12.0),
                        style::ON_INK,
                    );
                },
            );
            self.rename_buf = buf;
            if commit {
                self.modal.close(ui.ctx().time());
                if let Some(st) = store {
                    self.board_rename(st);
                }
            }
        }
    }

    /// 点「重命名」：预填当前标题开浮层。
    fn open_rename(&mut self, now: f64) {
        self.rename_buf = self.title.clone();
        self.pending = Some(Pending::Rename);
        self.modal.open(now);
    }

    /// 点「删除」：按 CONFIRM_DELETE_BOARD（默认开）决定是否先弹确认。
    fn request_delete(&mut self, store: &mut kz_store::Store, now: f64) {
        let confirm_first = store
            .setting_get_typed::<bool>(kz_core::settings::keys::CONFIRM_DELETE_BOARD)
            .ok()
            .unwrap_or(true);
        if confirm_first {
            self.pending = Some(Pending::Delete);
            // 旧版口径：题「删除白板」、文「确定删除「X」？」——钮文案用「确认删除」
            // 避免与标签行「删除」重名（读屏 / kittest 均按名定位）。
            self.confirm.ask_detail(
                now,
                "删除白板",
                format!("确定删除「{}」？", self.title),
                Vec::new(),
                "确认删除",
            );
        } else {
            self.board_delete(store);
        }
    }

    // ===== 库操作 =====

    /// 工作副本落库（dirty 才写；语义同 app.rs `persist_board`，这里供切标签 /
    /// 新建 / 删除前的落盘——自动保存随 T60）。
    fn flush_working_copy(&mut self, store: &mut kz_store::Store) -> bool {
        if !self.dirty {
            return true;
        }
        let Some(id) = self.loaded_id.clone() else {
            return true;
        };
        let now = kz_store::now_iso();
        let board = Board {
            id,
            title: self.title.clone(),
            data: self.data.clone(),
            sort_order: self.sort_order,
            created_at: self.created_at.clone(),
            updated_at: now.clone(),
        };
        match store.board_update(&board, &now) {
            Ok(()) => {
                self.dirty = false;
                self.save_due = None;
                true
            }
            Err(e) => {
                self.op_error = Some(format!("保存失败：{e}"));
                false
            }
        }
    }

    /// 新建板：默认标题（`next_default_title`）+ sort_order 接尾 max+1，落库并切换。
    fn board_new(&mut self, store: &mut kz_store::Store, _now: f64) {
        if !self.flush_working_copy(store) {
            return;
        }
        let title = match store.board_next_default_title() {
            Ok(t) => t,
            Err(e) => {
                self.op_error = Some(format!("新建失败：{e}"));
                return;
            }
        };
        let sort_order = store
            .board_list()
            .map(|list| list.last().map_or(0, |b| b.sort_order + 1))
            .unwrap_or(0);
        let now = kz_store::now_iso();
        let board = Board {
            id: kz_store::new_board_id(),
            title,
            data: kz_core::BoardData::default(),
            sort_order,
            created_at: now.clone(),
            updated_at: now,
        };
        match store.board_insert(&board) {
            Ok(()) => {
                self.reload_tabs(store);
                self.load_board(board);
            }
            Err(e) => self.op_error = Some(format!("新建失败：{e}")),
        }
    }

    /// 切标签：先落当前工作副本，再从库载入目标板。
    fn switch_tab(&mut self, store: &mut kz_store::Store, id: &str) {
        if self.loaded_id.as_deref() == Some(id) {
            return;
        }
        if !self.flush_working_copy(store) {
            return;
        }
        match store.board_get(id) {
            Ok(Some(b)) => self.load_board(b),
            Ok(None) => self.op_error = Some(format!("白板 {id} 不存在")),
            Err(e) => self.op_error = Some(format!("加载失败：{e}")),
        }
    }

    /// 重命名提交（确认钮 / 回车）：新名非空且不同才落库；全列覆盖 = 工作副本原样带回。
    fn board_rename(&mut self, store: &mut kz_store::Store) {
        let new_title = self.rename_buf.trim().to_owned();
        if new_title.is_empty() || new_title == self.title {
            return;
        }
        let Some(id) = self.loaded_id.clone() else {
            return;
        };
        let now = kz_store::now_iso();
        let board = Board {
            id,
            title: new_title.clone(),
            data: self.data.clone(),
            sort_order: self.sort_order,
            created_at: self.created_at.clone(),
            updated_at: now.clone(),
        };
        match store.board_update(&board, &now) {
            Ok(()) => {
                self.title = new_title;
                self.reload_tabs(store);
            }
            Err(e) => self.op_error = Some(format!("重命名失败：{e}")),
        }
    }

    /// 软删当前板 → 切到剩余第一块；全删光走 `ensure_default_board` 兜底重建。
    fn board_delete(&mut self, store: &mut kz_store::Store) {
        let Some(id) = self.loaded_id.clone() else {
            return;
        };
        let now = kz_store::now_iso();
        if let Err(e) = store.board_delete(&id, &now) {
            self.op_error = Some(format!("删除失败：{e}"));
            return;
        }
        self.reload_tabs(store);
        // 切到剩余第一块；全删光兜底自动建一块（任务卡步骤 1）。
        let first_id = self.tabs.first().map(|t| t.id.clone());
        match first_id {
            Some(id2) => match store.board_get(&id2) {
                Ok(Some(b)) => self.load_board(b),
                Ok(None) => self.op_error = Some(format!("白板 {id2} 不存在")),
                Err(e) => self.op_error = Some(format!("加载失败：{e}")),
            },
            None => match store.ensure_default_board() {
                Ok(b) => {
                    self.reload_tabs(store);
                    self.load_board(b);
                }
                Err(e) => self.op_error = Some(format!("删除失败：{e}")),
            },
        }
    }

    /// 重读板列表（首载 / 新建 / 改名 / 删除后调用；读失败保留旧表）。
    pub(crate) fn reload_tabs(&mut self, store: &kz_store::Store) {
        if let Ok(list) = store.board_list() {
            self.tabs = list
                .into_iter()
                .map(|b| BoardTab {
                    id: b.id,
                    title: b.title,
                })
                .collect();
        }
    }

    /// 载入一块板为工作副本（切换 / 新建 / 删除后共用）：清选中 / 撤销栈 /
    /// 交互态，视图回默认（新板从 100% 看起）；T59 顺带重扫图片扩展名缓存。
    fn load_board(&mut self, b: Board) {
        self.loaded_id = Some(b.id);
        self.title = b.title;
        self.sort_order = b.sort_order;
        self.created_at = b.created_at;
        self.data = b.data;
        self.dirty = false;
        self.save_due = None;
        self.hist.clear();
        self.selected = Vec::new();
        self.inter = Default::default();
        self.view = Default::default();
        self.op_error = None;
        self.scan_image_exts();
    }
}

/// 行内文字钮：白底无边框、悬停淡底；`enabled=false` 置灰不可点。返回是否点中。
fn row_text_button(ui: &mut egui::Ui, rect: Rect, label: &str, enabled: bool) -> bool {
    let resp = if enabled {
        ui.interact(rect, egui::Id::unique(("board_row", label)), Sense::click())
    } else {
        ui.interact(rect, egui::Id::unique(("board_row", label)), Sense::hover())
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let painter = ui.painter_at(rect);
    if enabled && resp.hovered() {
        painter.rect_filled(rect, 0.0, style::SURFACE2);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::side_font(),
        if enabled { style::INK } else { style::DIM },
    );
    enabled && resp.clicked()
}
