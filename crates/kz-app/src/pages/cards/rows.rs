//! 卡牌库列表视图（C2b 拆分：列表渲染 + 行组件；网格 / 页面装配留在 mod.rs）。
//!
//! 归属：`CardsPage::list_view` 与其全部绘制辅助（表头 / 舒展行 / 紧凑行 / 缩略图 / 角标）。

use super::*;

impl CardsPage {
    /// 列表视图（T17，C15；需求方 2026-12-10 返工双形式）：
    /// 舒展 = 表头（第 0 行，随内容滚动——旧版 .kz-live-rows 同构）+ 8 列可收表格；
    /// 紧凑 = 无表头三列（图 / K / 名称，池标记行置名称下方）。
    /// 「页面列数」∈[1,4] 把列表并排铺 c 份（每份独立按自身列宽收列）；只画可见行。
    pub(super) fn list_view(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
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
            // 编辑器：右侧让出 20px 角标槽（「+」/ 张数），列宽按让位后的宽度收列。
            let text_w = cell_w
                - if self.deck_add.is_some() {
                    ADD_SLOT
                } else {
                    0.0
                };
            for row in row_range {
                // 顶对齐（同网格：行内元素高度不同会让列间基准错位）
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    if row < header_rows {
                        // 舒展：表头（每列一份，按各自列宽收起）；紧凑无表头。
                        let layout = list_layout(&visible_cols(text_w), text_w);
                        for _ in 0..cols_n {
                            list_header_row(ui, &layout, text_w);
                        }
                        return;
                    }
                    let start = (row - header_rows) * cols_n;
                    // 舒展的列布局每可视行算一次（cell_w 恒定，收列结果一致）。
                    let spacious = match self.list_form {
                        ListForm::Spacious => Some(list_layout(&visible_cols(text_w), text_w)),
                        ListForm::Compact => None,
                    };
                    for col in 0..cols_n {
                        let Some(&hi) = hits.get(start + col) else {
                            break; // 末行不满：空位不画
                        };
                        let add = self.entry_add(data, &entries[hi]);
                        let draggable = self.deck_add.as_ref().is_some_and(|c| c.drag)
                            && add.as_ref().is_some_and(|a| a.blocked.is_none());
                        let payload = draggable.then(|| DragCard {
                            card_id: entries[hi].id().to_owned(),
                            from_list: false,
                        });
                        let clicked_id = if let Some(layout) = &spacious {
                            list_row(
                                ui,
                                media,
                                &entries[hi],
                                &self.selected,
                                layout,
                                cell_w,
                                add.as_ref(),
                                payload.as_ref(),
                            )
                        } else {
                            compact_row(
                                ui,
                                media,
                                &entries[hi],
                                &self.selected,
                                cell_w,
                                add.as_ref(),
                                payload.as_ref(),
                            )
                        };
                        if let Some(id) = clicked_id {
                            if self.deck_add.is_some() {
                                self.request_add(&id);
                            } else {
                                clicked = Some(id);
                            }
                        }
                    }
                });
            }
        });
        if clicked.is_some() {
            self.selected = clicked;
        }
    }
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
    pixel::line(
        &p,
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, style::LINE_SOFT),
    );
}

/// 舒展列表行：可见列逐格绘制；选中 = 左缘 3px 黑条（旧版 inset box-shadow 同款）；
/// 悬停淡黑底（与国家格同参数）；整行可点 → 选中该卡（右详情面板复用）。
#[allow(clippy::too_many_arguments)]
fn list_row(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    layout: &[(ListCol, f32, f32)],
    w: f32,
    add: Option<&TileAdd>,
    drag: Option<&DragCard>,
) -> Option<String> {
    let size = vec2(w, LIST_ROW_H);
    let (rect, resp) = match drag {
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            paint_list_row(ui, rect, media, entry, selected, layout);
            (rect, resp)
        }
        Some(payload) => {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.dnd_drag_source(
                    egui::Id::unique(("kz_cand_row_drag", entry.id())),
                    payload.clone(),
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        paint_list_row(ui, r, media, entry, selected, layout);
                    },
                );
            });
            // 点击件在拖源之后（T34 结论：后注册命中优先）。
            let resp = ui.interact(
                rect,
                egui::Id::unique(("kz_cand_row_click", entry.id())),
                Sense::click(),
            );
            (rect, resp)
        }
    };
    let p = ui.painter_at(rect);
    let clickable = paint_blocked_row(&resp, &p, rect, entry, add);
    if let Some(add) = add {
        paint_add_slot(&p, rect, rect.center().y, add);
    }
    (resp.clicked() && clickable).then(|| entry.id().to_owned())
}

/// 舒展行本体（拖拽幽灵复用同一绘制；不含交互注册）。
fn paint_list_row(
    ui: &mut egui::Ui,
    rect: Rect,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    layout: &[(ListCol, f32, f32)],
) {
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if ui.rect_contains_pointer(rect) && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    // 行分隔线（旧版 1px currentColor 10% ≈ LINE_SOFT #E6E6E6）
    pixel::line(
        &p,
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
}

/// 编辑器候选行右侧角标：未入组「+」/ 已入组张数（置灰且 0 张时不画）。
fn paint_add_slot(p: &egui::Painter, rect: Rect, cy: f32, add: &TileAdd) {
    if add.count == 0 && add.blocked.is_some() && add.dim {
        return;
    }
    let slot = Rect::from_center_size(
        egui::pos2(rect.right() - ADD_SLOT * 0.5, cy),
        Vec2::splat(14.0),
    );
    p.rect_filled(slot, 0.0, style::INK);
    let text = if add.count > 0 {
        add.count.to_string()
    } else {
        "+".to_owned()
    };
    p.text(
        slot.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        style::ON_INK,
    );
}

/// 置灰遮罩 + 悬停原因 + 无障碍名（T36：不可点，但读屏 / 测试能读到原因）。
/// 返回 false = 置灰（调用方据此吞掉点击）。
fn paint_blocked_row(
    resp: &egui::Response,
    p: &egui::Painter,
    rect: Rect,
    entry: &CardEntry<'_>,
    add: Option<&TileAdd>,
) -> bool {
    let Some(add) = add else {
        return true;
    };
    let Some(reason) = add.blocked.as_deref() else {
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("加入 {}", entry.name()),
            )
        });
        return true;
    };
    // 正常模式（dim=false）只取消置灰；原因与点击拦截照旧。
    if add.dim {
        blocked_mask(p, rect);
    }
    resp.clone().on_hover_text(reason);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            false,
            format!("不可加入 {}：{reason}", entry.name()),
        )
    });
    false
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
    add: Option<&TileAdd>,
    drag: Option<&DragCard>,
) -> Option<String> {
    let size = vec2(w, LIST_ROW_H);
    let (rect, resp) = match drag {
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            paint_compact_row(ui, rect, media, entry, selected, add);
            (rect, resp)
        }
        Some(payload) => {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.dnd_drag_source(
                    egui::Id::unique(("kz_cand_row_drag", entry.id())),
                    payload.clone(),
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        paint_compact_row(ui, r, media, entry, selected, add);
                    },
                );
            });
            let resp = ui.interact(
                rect,
                egui::Id::unique(("kz_cand_row_click", entry.id())),
                Sense::click(),
            );
            (rect, resp)
        }
    };
    let p = ui.painter_at(rect);
    let clickable = paint_blocked_row(&resp, &p, rect, entry, add);
    if let Some(add) = add {
        paint_add_slot(&p, rect, rect.center().y, add);
    }
    (resp.clicked() && clickable).then(|| entry.id().to_owned())
}

/// 紧凑行本体（拖拽幽灵复用；不含交互注册）。
fn paint_compact_row(
    ui: &mut egui::Ui,
    rect: Rect,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    add: Option<&TileAdd>,
) {
    let is_sel = selected.as_deref() == Some(entry.id());
    let p = ui.painter_at(rect);
    if ui.rect_contains_pointer(rect) && !is_sel {
        p.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
        );
    }
    pixel::line(
        &p,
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
    let name_w =
        (rect.right() - LIST_ROW_PAD_H - nx - if add.is_some() { ADD_SLOT } else { 0.0 }).max(40.0);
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

pub(super) fn opt_str(v: Option<u8>) -> String {
    v.map_or_else(|| "—".to_owned(), |k| k.to_string())
}
