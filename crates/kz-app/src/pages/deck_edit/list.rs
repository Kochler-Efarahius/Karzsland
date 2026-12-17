//! 卡组编辑器的清单与费用曲线子模块（C3 拆分：状态机留 mod.rs，右栏自绘独立成文件）。
//! T80：清单行三态 = 官方卡 / DIY 卡（库名 + 缩略）/ 缺卡行（「缺卡 · 码」+ 警告 +
//! 置灰，导出码原样保留）；DIY 行违规同官方口径（同名上限按映射档）。

use super::curve::curve_popup;
use super::*;

/// 清单行卡片视图（T80）：官方卡 / DIY 卡 / 缺卡（官方 + DIY 库都无此码）。
pub(super) enum RowCard<'a> {
    Official(&'a Card),
    Diy(&'a DiyCard),
    Missing,
}

impl<'a> RowCard<'a> {
    fn cost(&self) -> Option<u8> {
        match self {
            Self::Official(c) => c.cost,
            Self::Diy(d) => d.cost,
            Self::Missing => None,
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Official(c) => &c.name,
            Self::Diy(d) => &d.name,
            Self::Missing => "",
        }
    }

    fn nation(&self) -> Option<kz_core::Nation> {
        match self {
            Self::Official(c) => Some(c.nation),
            Self::Diy(d) => Some(d.nation),
            Self::Missing => None,
        }
    }

    fn rarity(&self) -> Option<Rarity> {
        match self {
            Self::Official(c) => Some(c.rarity),
            Self::Diy(d) => Some(d.rarity),
            Self::Missing => None,
        }
    }

    fn kind_rank(&self) -> u8 {
        match self {
            Self::Official(c) => card_kind_rank(&c.card_type),
            Self::Diy(d) => card_kind_rank(&d.card_type),
            Self::Missing => u8::MAX,
        }
    }

    /// 纯卡图缩略纹理键（官方 = id+image_rel；DIY = 码+thumb_rel 绝对路径；缺卡 = 无）。
    fn thumb_key<'k>(&'k self, id: &'k str) -> (&'k str, &'k str) {
        match self {
            Self::Official(c) => (id, &c.image_rel),
            Self::Diy(d) => (&d.code, &d.thumb_rel),
            Self::Missing => ("", ""),
        }
    }
}

/// 右栏（E6–E10）：左费用曲线 / 右卡组清单 n/40；按费用排序的清单行；
/// 保存并退出（T38 接线）+ 主/盟/合计计数。T36：−/＋ 可点，违规行置灰可移除。
#[allow(clippy::too_many_arguments)]
pub(super) fn right_panel(
    ui: &mut egui::Ui,
    deck: &Deck,
    data: &OfficialData,
    diy: &[DiyCard],
    media: &mut CardMedia,
    scroll: &mut f32,
    row_appear: &HashMap<String, f64>,
    drop_line_at: &mut Option<f64>,
    sort: &mut ListSort,
    curve: &mut CurvePopup,
    now: f64,
) -> (Option<RowAction>, Rect) {
    let area = ui.available_rect_before_wrap();
    let total = deck.total_count() as usize + 1; // 总部占位（决策 #30）
    let left = area.left() + PAD;
    let right = area.right() - PAD;

    // 标题行（T35 返工：费用曲线挪左，卡组清单 n/40 挪右）+ 标题下排序循环小字（T39）。
    let head_y = area.top() + 20.0;
    let sort_y = area.top() + 38.0;
    let p = ui.painter_at(Rect::from_min_max(
        Pos2::new(left, area.top() + 8.0),
        Pos2::new(right, area.top() + 48.0),
    ));
    // 「费用曲线」= 可点链接（T39：右栏内浮层开关）。
    p.text(
        Pos2::new(left, head_y),
        Align2::LEFT_CENTER,
        "费用曲线",
        style::label(),
        style::DIM,
    );
    let curve_w = p
        .layout_no_wrap("费用曲线".to_owned(), style::label(), style::DIM)
        .size()
        .x;
    let curve_rect = Rect::from_min_size(Pos2::new(left, head_y - 11.0), Vec2::new(curve_w, 22.0));
    let curve_resp = ui.interact(
        curve_rect,
        egui::Id::unique("kz_curve_link"),
        Sense::click(),
    );
    curve_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "费用曲线"));
    if curve_resp.clicked() {
        curve.open = !curve.open;
        curve.at = now;
    }
    if curve_resp.hovered() {
        pixel::line(
            &p,
            [
                Pos2::new(curve_rect.left(), curve_rect.bottom() - 3.0),
                Pos2::new(curve_rect.right(), curve_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0, style::DIM),
        );
    }
    // 分母 = 卡表上限 + HQ 占位（默认 39+1=40；自定义 main_cap 时自动跟随，不写死 40）。
    let count = format!("{total} / {}", kz_core::deck::cap_cards(deck) as usize + 1);
    let count_w = p
        .layout_no_wrap(count.clone(), style::label(), style::DIM)
        .size()
        .x;
    // 清单行张数对齐到这个「n」列（需求方 2026-12-14：与标题的 n 同一列）。
    let num_w = p
        .layout_no_wrap(total.to_string(), style::label(), style::DIM)
        .size()
        .x;
    let qty_center = right - count_w + num_w * 0.5;
    p.text(
        Pos2::new(right, head_y),
        Align2::RIGHT_CENTER,
        count,
        style::label(),
        style::DIM,
    );
    // 窄栏（两栏按比例收窄时）放不下「卡组清单」四个字就只留 n / 40，避免与「费用曲线」相撞。
    let list_x = right - count_w - 10.0;
    let list_label_w = p
        .layout_no_wrap("卡组清单".to_owned(), style::label_strong(), style::INK)
        .size()
        .x;
    if list_x - list_label_w > left + curve_w + 12.0 {
        p.text(
            Pos2::new(list_x, head_y),
            Align2::RIGHT_CENTER,
            "卡组清单",
            style::label_strong(),
            style::INK,
        );
    }
    // 排序：标题下循环小字（需求方 2026-12-14 拍板「标题下循环小字」）。
    let sort_text = format!("排序 {}", sort.label());
    p.text(
        Pos2::new(left, sort_y),
        Align2::LEFT_CENTER,
        &sort_text,
        style::label_small(),
        style::DIM,
    );
    let sort_w = p
        .layout_no_wrap(sort_text, style::label_small(), style::DIM)
        .size()
        .x;
    let sort_rect = Rect::from_min_size(Pos2::new(left, sort_y - 8.0), Vec2::new(sort_w, 16.0));
    let sort_resp = ui.interact(sort_rect, egui::Id::unique("kz_sort_cycle"), Sense::click());
    sort_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "清单排序"));
    if sort_resp.clicked() {
        *sort = sort.next();
    }
    if sort_resp.hovered() {
        pixel::line(
            &p,
            [
                Pos2::new(sort_rect.left(), sort_rect.bottom() - 1.0),
                Pos2::new(sort_rect.right(), sort_rect.bottom() - 1.0),
            ],
            Stroke::new(1.0, style::DIM),
        );
    }

    // 清单视口（页脚固定）：自绘滚动区，Panel 内 ScrollArea 滚轮失效（坑 #29）。
    let footer_y = area.bottom() - 76.0;
    let list_rect = Rect::from_min_max(
        Pos2::new(left, area.top() + 52.0),
        Pos2::new(right, footer_y - 10.0),
    );
    let rows = sorted_rows(deck, data, diy, *sort);
    let violations = row_violations(deck, data, diy);
    let mut action = None;
    if rows.is_empty() {
        ui.painter_at(list_rect).text(
            list_rect.center(),
            Align2::CENTER_CENTER,
            "空卡组：从左侧搜索加卡，或把候选卡拖进来",
            style::label(),
            style::DIM,
        );
    } else {
        let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
        scroll_region(
            &mut list_ui,
            egui::Id::unique("kz_deck_rows"),
            scroll,
            false,
            true,
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (id, count, card) in &rows {
                    // M-13：新行淡入（数量变化不动画）。
                    let alpha = row_alpha(row_appear.get(*id).copied(), now);
                    if alpha < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    ui.scope(|ui| {
                        ui.set_opacity(alpha);
                        if let Some(a) = draw_row(
                            ui,
                            id,
                            *count,
                            card,
                            deck,
                            data,
                            media,
                            qty_center,
                            violations.get(*id).map(String::as_str),
                        ) {
                            action = Some(a);
                        }
                    });
                }
            },
        );
    }

    // 拖拽落点线（M-14：淡入；清单按费用排序，线只是「会加到这套卡组」的落点提示）。
    let dragging_card =
        egui::DragAndDrop::payload::<DragCard>(ui.ctx()).is_some_and(|p| !p.from_list);
    if dragging_card {
        if let Some(ptr) = ui.ctx().pointer_interact_pos() {
            if list_rect.contains(ptr) {
                let idx = ((ptr.y - list_rect.top() + *scroll) / ROW_H)
                    .round()
                    .clamp(0.0, rows.len() as f32) as usize;
                let y = list_rect.top() + idx as f32 * ROW_H - *scroll;
                let start = *drop_line_at.get_or_insert(now);
                let alpha = drop_line_alpha(Some(start), now);
                if alpha < 1.0 {
                    ui.ctx().request_repaint();
                }
                ui.painter_at(list_rect).line_segment(
                    [Pos2::new(left, y), Pos2::new(right, y)],
                    Stroke::new(
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, (alpha * 255.0) as u8),
                    ),
                );
            } else {
                *drop_line_at = None;
            }
        }
    } else {
        *drop_line_at = None;
    }

    // 页脚：黑底「保存并退出」+ 主国/盟国计数（Y 由底部反推，不随行数走）。
    // 描边/文字用整个页脚矩形做裁剪域——原 painter_at(btn+20) 把计数文字下缘切残。
    let btn = Rect::from_min_max(Pos2::new(left, footer_y), Pos2::new(right, footer_y + 28.0));
    let foot = Rect::from_min_max(Pos2::new(left, footer_y), Pos2::new(right, area.bottom()));
    let p = ui.painter_at(foot);
    p.rect_filled(btn, 0.0, style::INK);
    p.text(
        btn.center(),
        Align2::CENTER_CENTER,
        "保存并退出",
        style::label_strong(),
        style::ON_INK,
    );
    // 「保存并退出」= 立即落库；成功才回卡组库（失败留在编辑器，T38）。
    let save = ui.interact(btn, egui::Id::unique("kz_save_exit"), Sense::click());
    save.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "保存并退出")
    });
    if save.clicked() {
        action = Some(RowAction::SaveExit);
    }
    let (mut main_n, mut ally_n) = kz_core::deck::side_counts(deck, data);
    // T80：DIY / 缺卡码并入页脚计数（官方引擎跳过未知码——§5-5 不混算口径；
    // 显示侧把库内 DIY 按国家归侧，缺卡归主国侧；39 总上限本就含 DIY——
    // deck.total_count）。规则引擎的盟国 12 统计仍只算官方卡（偏差记录）。
    for (code, &n) in &deck.cards {
        if n == 0 || data.card(code).is_some() {
            continue;
        }
        let ally_side = diy
            .iter()
            .find(|d| d.code == *code)
            .is_some_and(|d| d.nation == deck.ally_nation && d.nation != deck.main_nation);
        if ally_side {
            ally_n += u16::from(n);
        } else {
            main_n += u16::from(n);
        }
    }
    // 总数上限写明（旧库口径：39 张卡 + 总部占位 1；HQ 不在卡表）。
    p.text(
        Pos2::new(btn.center().x, btn.bottom() + 18.0),
        Align2::CENTER_CENTER,
        format!(
            "{main_n} + {ally_n} = {} / {}",
            main_n + ally_n,
            kz_core::deck::cap_cards(deck)
        ),
        style::label(),
        style::DIM,
    );

    // 费用曲线浮层（T39）：只盖清单视口；点右侧边栏任意内容 / × / Esc 关
    //（点左栏或中间候选区不关——需求方 2026-12-14）。
    let popup_rect = Rect::from_min_max(
        list_rect.min,
        Pos2::new(
            list_rect.right(),
            (list_rect.top() + CURVE_H).min(list_rect.bottom()),
        ),
    );
    if curve.open {
        let escaped = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        // 只认「右栏内、浮层外」的点击；左栏 / 中间区的点击不影响浮层。
        let outside = ui.ctx().input(|i| i.pointer.any_pressed())
            && ui.ctx().pointer_interact_pos().is_some_and(|pos| {
                area.contains(pos) && !popup_rect.contains(pos) && !curve_rect.contains(pos)
            });
        if escaped || outside {
            curve.open = false;
        }
    }
    if curve.open {
        curve_popup(ui, deck, data, popup_rect, curve, now);
    }
    (action, list_rect)
}
/// 行「还能加」判定（T80 唯一判定点；官方走 card_tile::add_allowed 同口径，
/// DIY = 同名上限（映射档）+ `can_add_entry`，缺卡行恒不可加）。
pub(super) fn row_add_allowed(
    row: &RowCard<'_>,
    id: &str,
    deck: &Deck,
    data: &OfficialData,
    count: u8,
    violation: Option<&str>,
) -> bool {
    if violation.is_some() {
        return false;
    }
    match row {
        RowCard::Official(_) => {
            let card = data.card(id);
            card.is_some_and(|c| {
                count < kz_core::deck::copy_cap(c.rarity)
                    && kz_core::deck::can_add(c, deck, data, count).is_ok()
            })
        }
        RowCard::Diy(d) => {
            count < kz_core::deck::copy_cap(d.rarity)
                && kz_core::deck::can_add_entry(&kz_core::CardEntry::Diy(d), deck, data, count)
                    .is_ok()
        }
        RowCard::Missing => false,
    }
}

/// T37：整行挂拖源（拖出清单 = 移除一张）；−/＋ 点击件注册在拖源之后。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_row(
    ui: &mut egui::Ui,
    id: &str,
    count: u8,
    card: &RowCard<'_>,
    deck: &Deck,
    data: &OfficialData,
    media: &mut CardMedia,
    qty_center: f32,
    violation: Option<&str>,
) -> Option<RowAction> {
    let size = Vec2::new(ui.available_width(), ROW_H);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // 可加判定只算一次：绘制（含拖拽幽灵）与交互注册共用，避免一处置灰一处能点。
    let add_ok = row_add_allowed(card, id, deck, data, count, violation);
    let payload = DragCard {
        card_id: id.to_owned(),
        from_list: true,
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.dnd_drag_source(egui::Id::unique(("kz_deck_row_drag", id)), payload, |ui| {
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            paint_row(
                ui, r, id, count, card, deck, media, qty_center, violation, add_ok,
            );
        });
    });
    let cy = rect.center().y;
    let name = if card.name().is_empty() {
        id
    } else {
        card.name()
    };
    // 数量列与标题的 n 同列；减号在数量左侧，加号贴右缘。
    let minus = Rect::from_center_size(Pos2::new(qty_center - 20.0, cy), Vec2::new(20.0, ROW_H));
    let m = ui.interact(
        minus,
        egui::Id::unique(("kz_row_minus", id)),
        Sense::click(),
    );
    m.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("减少 {name}"))
    });
    let mut plus_clicked = false;
    if add_ok {
        let plus =
            Rect::from_center_size(Pos2::new(rect.right() - 8.0, cy), Vec2::new(18.0, ROW_H));
        let plus_resp = ui.interact(plus, egui::Id::unique(("kz_row_plus", id)), Sense::click());
        plus_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("增加 {name}"))
        });
        plus_clicked = plus_resp.clicked();
    }
    // 违规行悬停原因（Sense::hover 不抢拖拽/点击）。
    if let Some(reason) = violation {
        ui.interact(rect, egui::Id::unique(("kz_row_hover", id)), Sense::hover())
            .on_hover_text(format!("违规：{reason}（可移除）"));
    }
    if plus_clicked {
        Some(RowAction::Add(id.to_owned()))
    } else if m.clicked() {
        Some(RowAction::Remove(id.to_owned()))
    } else {
        None
    }
}

/// 清单行本体（拖拽幽灵复用同一绘制；不含交互注册）。T80：缺卡行 = 红色「!」
/// 警告 + 「缺卡 · 码」置灰名（导出码原样保留在卡表里）。
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_row(
    ui: &mut egui::Ui,
    rect: Rect,
    id: &str,
    count: u8,
    card: &RowCard<'_>,
    deck: &Deck,
    media: &mut CardMedia,
    qty_center: f32,
    violation: Option<&str>,
    add_ok: bool,
) {
    let p = ui.painter_at(rect);
    let cy = rect.center().y;
    let ally = card
        .nation()
        .is_some_and(|n| n == deck.ally_nation && n != deck.main_nation);
    // 盟国行 = 淡灰底块（T35 返工：取消淡字 + 「盟」框）。
    if ally {
        p.rect_filled(rect, 0.0, style::ROW_ALLY);
    }
    // 行内容左缘 = 清单视口左缘（与标题下「排序」同一条竖线）；浮动滚动条悬停时覆盖其上。
    let x0 = rect.left();

    // 1) 纯卡图缩略（T39）：居中正方形、垂直居中；缺图灰底。T80：DIY 行 = 缩略图通道。
    let thumb = Rect::from_center_size(Pos2::new(x0 + THUMB * 0.5, cy), Vec2::splat(THUMB));
    p.rect_filled(thumb, 0.0, style::SURFACE2);
    let (thumb_id, thumb_rel) = card.thumb_key(id);
    if !thumb_rel.is_empty() {
        if let Some(tex) = media.art_texture(thumb_id, thumb_rel) {
            p.image(
                tex.id(),
                thumb,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                style::BG,
            );
        }
    }

    // 2) 费用块：固定槽宽（容「10K」）+ **槽内居中** —— 缩略图↔费用块、费用块↔卡名
    //    两处留白逐行相等（需求方 2026-12-14），卡名起点仍固定。
    let cost_x = thumb.right() + GAP;
    let count_block = COST_SLOT;
    if let Some(c) = card.cost() {
        let num = c.to_string();
        let num_w = p
            .layout_no_wrap(num.clone(), style::label(), style::INK)
            .size()
            .x;
        let k_w = p
            .layout_no_wrap("K".to_owned(), style::label_xs(), style::DIM)
            .size()
            .x;
        let start = cost_x + (count_block - (num_w + 1.0 + k_w)) * 0.5;
        p.text(
            Pos2::new(start, cy),
            Align2::LEFT_CENTER,
            &num,
            style::label(),
            style::INK,
        );
        p.text(
            Pos2::new(start + num_w + 1.0, cy + 1.0),
            Align2::LEFT_CENTER,
            "K",
            style::label_xs(),
            style::DIM,
        );
    } else {
        p.text(
            Pos2::new(cost_x + count_block * 0.5, cy),
            Align2::CENTER_CENTER,
            "—",
            style::label(),
            style::DIM,
        );
    }

    // 3) 卡名（单行省略到数量区前；盟国不再淡字/角标）。缺卡行 = 警告「!」+「缺卡 · 码」。
    let name_x = cost_x + count_block + GAP;
    let qty_left = qty_center - 30.0;
    let name_w = (qty_left - GAP - name_x).max(12.0);
    if matches!(card, RowCard::Missing) {
        let warn_w = 12.0;
        p.text(
            Pos2::new(name_x + warn_w * 0.5, cy),
            Align2::CENTER_CENTER,
            "!",
            style::label_strong(),
            style::DANGER,
        );
        let label = format!("缺卡 · {id}");
        let galley = elided(
            ui,
            &label,
            style::label(),
            style::MUTED,
            name_w - warn_w - 4.0,
        );
        p.galley(
            Pos2::new(name_x + warn_w + 4.0, cy - galley.size().y * 0.5),
            galley,
            style::MUTED,
        );
    } else {
        let name = card.name();
        let name = if name.is_empty() { id } else { name };
        let galley = elided(ui, name, style::label(), style::INK, name_w);
        p.galley(
            Pos2::new(name_x, cy - galley.size().y * 0.5),
            galley,
            style::INK,
        );
    }

    // 违规行：白纱先盖内容，−/＋ 与计数画在纱上看得到（仍可减）。
    if violation.is_some() {
        crate::widgets::card_tile::blocked_mask(&p, rect);
    }

    // − n +（T36 接线；违规行/到上限时「+」隐藏）。n 与标题的「n / 40」同列。
    p.text(
        Pos2::new(qty_center - 20.0, cy),
        Align2::CENTER_CENTER,
        "−",
        style::label(),
        style::DIM,
    );
    p.text(
        Pos2::new(qty_center, cy),
        Align2::CENTER_CENTER,
        count.to_string(),
        style::label_strong(),
        style::INK,
    );
    if add_ok {
        p.text(
            Pos2::new(rect.right() - 8.0, cy),
            Align2::CENTER_CENTER,
            "+",
            style::label(),
            style::DIM,
        );
    }
    // 行底 1px hair。
    pixel::line(
        &p,
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, style::HAIR),
    );
}

/// 清单行淡入不透明度（M-13：微档 120ms；无起点 = 老行恒 1）。
pub(super) fn row_alpha(start: Option<f64>, now: f64) -> f32 {
    let Some(t0) = start else { return 1.0 };
    if now <= t0 {
        return 0.0;
    }
    (((now - t0) / f64::from(style::MOTION_MICRO.open_dur)) as f32).clamp(0.0, 1.0)
}

/// 拖拽落点线淡入（M-14：微档 120ms；无起点 = 不画）。
pub(super) fn drop_line_alpha(start: Option<f64>, now: f64) -> f32 {
    row_alpha(start, now)
}

/// 清单行数据：按当前排序（产品 55 / 旧库 `overviewList` 四种键）。T80 三态视图：
/// 官方卡 / DIY 卡（库名与映射档参与排序）/ 缺卡行（费用与档位记最大 → 恒排末尾，
/// 同缺卡按码序）。类型序 = 单位 → 反制 → 指令（旧库拼音序的固定近似，无拼音库）；
/// 同档内一律费用升序 + 卡名兜底。
pub(super) fn sorted_rows<'a>(
    deck: &'a Deck,
    data: &'a OfficialData,
    diy: &'a [DiyCard],
    sort: ListSort,
) -> Vec<(&'a str, u8, RowCard<'a>)> {
    let diy_by_code: std::collections::HashMap<&str, &DiyCard> =
        diy.iter().map(|d| (d.code.as_str(), d)).collect();
    let mut rows: Vec<(&str, u8, RowCard)> = deck
        .cards
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(id, n)| {
            let view = if let Some(c) = data.card(id) {
                RowCard::Official(c)
            } else {
                match diy_by_code.get(id.as_str()) {
                    Some(d) => RowCard::Diy(d),
                    None => RowCard::Missing,
                }
            };
            (id.as_str(), *n, view)
        })
        .collect();
    rows.sort_by(|a, b| {
        let ca = a.2.cost().unwrap_or(u8::MAX);
        let cb = b.2.cost().unwrap_or(u8::MAX);
        let na = if a.2.name().is_empty() {
            a.0
        } else {
            a.2.name()
        };
        let nb = if b.2.name().is_empty() {
            b.0
        } else {
            b.2.name()
        };
        let cost_asc = ca.cmp(&cb).then_with(|| na.cmp(nb));
        match sort {
            ListSort::CostAsc => cost_asc,
            ListSort::CostDesc => cb.cmp(&ca).then_with(|| na.cmp(nb)),
            ListSort::Type => a.2.kind_rank().cmp(&b.2.kind_rank()).then(cost_asc),
            ListSort::Rarity => {
                a.2.rarity()
                    .map(rarity_rank)
                    .unwrap_or(u8::MAX)
                    .cmp(&b.2.rarity().map(rarity_rank).unwrap_or(u8::MAX))
                    .then(cost_asc)
            }
        }
    });
    rows
}

/// 违规行原因（导入带进的违规卡，product-spec 51）：单卡违规精确到卡；
/// 主/盟超上限时整侧行都标（这些行就是超限来源）。T80：缺 DIY 码行 =「缺失」
/// 标记；DIY 卡行违规同官方口径（同名上限按映射档）。
pub(super) fn row_violations(
    deck: &Deck,
    data: &OfficialData,
    diy: &[DiyCard],
) -> HashMap<String, String> {
    use kz_core::deck::Violation;
    let mut map = HashMap::new();
    for v in kz_core::deck::validate_deck(deck, data) {
        match &v {
            Violation::CopyCap { code, .. }
            | Violation::NotBuildable { code }
            | Violation::NationNotAllowed { code }
            | Violation::AllyGold { code } => {
                map.entry(code.clone()).or_insert_with(|| v.to_string());
            }
            Violation::MainCap { .. } => {
                // 总数超限 = 整册超限：所有行都标（导入 / 旧档才可能超过）。
                for (code, n) in &deck.cards {
                    if *n > 0 {
                        map.entry(code.clone()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Violation::AllyCap { .. } => {
                for (code, n) in &deck.cards {
                    if *n == 0 {
                        continue;
                    }
                    let Some(c) = data.card(code) else { continue };
                    if c.nation == deck.ally_nation && c.nation != deck.main_nation {
                        map.entry(code.clone()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Violation::MainSideCap { .. } => {
                // DIY 主国侧超限（T82b，含总部）：主国 / 中立行整标（盟国行除外）。
                for (code, n) in &deck.cards {
                    if *n == 0 {
                        continue;
                    }
                    let Some(c) = data.card(code) else { continue };
                    if !(c.nation == deck.ally_nation && c.nation != deck.main_nation) {
                        map.entry(code.clone()).or_insert_with(|| v.to_string());
                    }
                }
            }
            Violation::AllyMissing | Violation::AllyEqMain => {}
        }
    }
    // T80：缺卡行（官方 + DIY 库都无）+ DIY 行同名上限（官方引擎跳过未知码）。
    for (code, n) in &deck.cards {
        if *n == 0 || map.contains_key(code) {
            continue;
        }
        if data.card(code).is_none() {
            if let Some(d) = diy.iter().find(|d| &d.code == code) {
                let cap = kz_core::deck::copy_cap(d.rarity);
                if *n > cap {
                    map.entry(code.clone())
                        .or_insert(format!("{code} {n} 张超过同名上限 {cap} 张"));
                }
            } else {
                map.entry(code.clone())
                    .or_insert_with(|| "库中无此 DIY 卡，导出码已保留".to_owned());
            }
        }
    }
    map
}
