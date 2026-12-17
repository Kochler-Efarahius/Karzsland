//! 卡牌瓦片（T35 从 cards.rs 抽出）：卡牌库与编辑器候选网格共用同一绘制，
//! 保证两处选中态 / 遮角 / 纹理口径一致。编辑器传入 [`TileAdd`]：右上角
//! 「+」/ 已入组张数角标 + 置灰（决策 #81 / T36），卡牌库不传（纯卡图 + 选中态）。
//! T37：编辑器候选挂 [`DragCard`] 拖源（幽灵 = 内置 Tooltip 层重绘瓦片本体）。

use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};

use kz_core::{CardEntry, OfficialData};
use kz_media::CardMedia;

use crate::style;
use crate::widgets::pixel;

/// 整卡比例 = 卡牌 416:585（样机 `.kz-dcard::before` aspect-ratio 实值）。
pub const IMG_RATIO: f32 = 585.0 / 416.0;

/// 候选区加卡状态（卡牌库不传）。
pub struct TileAdd {
    /// 已入组张数（0 = 未入组，右上角画「+」）。
    pub count: u8,
    /// 不可加原因（Some = 不响应点击，悬停显示）。
    pub blocked: Option<String>,
    /// 是否置灰显示（限制模式 = true；正常模式 = false，规则仍拦点击）。
    pub dim: bool,
}

/// 拖拽载荷（T37）：卡码 + 来源（候选区 / 卡组清单）。
#[derive(Clone, Debug)]
pub struct DragCard {
    pub card_id: String,
    pub from_list: bool,
}

/// 置灰白纱透明度（候选瓦片 / 清单行 / 违规行共用；YSL 黑白灰口径，不另造色）。
pub const MASK_ALPHA: u8 = 165;

/// 置灰 / 违规白纱：盖在内容之上（调用方决定盖在哪些元素之前/之后）。
pub fn blocked_mask(p: &egui::Painter, rect: Rect) {
    p.rect_filled(
        rect,
        0.0,
        Color32::from_rgba_unmultiplied(255, 255, 255, MASK_ALPHA),
    );
}

/// 候选「还能加」判定（唯一判定点）：违规行 / 到同名上限 / 规则拒绝，任一条即不可加。
/// `draw_row`（交互注册）与 `paint_row`（绘制与拖拽幽灵）都从这里取，避免「一处能点、
/// 一处置灰」互相打架。`card = None`（未知卡码行）= 不可加。
pub fn add_allowed(
    card: Option<&kz_core::Card>,
    deck: &kz_core::Deck,
    data: &OfficialData,
    count: u8,
    violation: Option<&str>,
) -> bool {
    violation.is_none()
        && card.is_some_and(|c| {
            count < kz_core::deck::copy_cap(c.rarity)
                && kz_core::deck::can_add(c, deck, data, count).is_ok()
        })
}

/// 一张卡瓦片：纯卡图 + 选中粗描边 / ✓ 角标 +（可选）右上「+」/ 张数角标。
/// `drag = Some` 时整张是拖源，「+」点击件注册在拖源之后（T34 结论：后注册命中优先）。
/// 返回 (卡键, 瓦片 rect, 是否被点击)——rect 供 T21 放大动效取起点；
/// 置灰时 clicked 恒 false（T36：不可点）。
pub fn tile(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    tile_w: f32,
    add: Option<&TileAdd>,
    drag: Option<&DragCard>,
) -> (String, Rect, bool) {
    let size = Vec2::new(tile_w, tile_w * IMG_RATIO);
    let (rect, resp) = match drag {
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            paint_tile(ui, rect, media, entry, selected, add);
            (rect, resp)
        }
        Some(payload) => {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.dnd_drag_source(
                    egui::Id::unique(("kz_tile_drag", entry.id())),
                    payload.clone(),
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                        paint_tile(ui, r, media, entry, selected, add);
                    },
                );
            });
            let resp = ui.interact(
                rect,
                egui::Id::unique(("kz_tile_click", entry.id())),
                Sense::click(),
            );
            (rect, resp)
        }
    };
    let mut clicked = resp.clicked();
    if let Some(add) = add {
        if let Some(reason) = add.blocked.as_deref() {
            clicked = false;
            resp.clone().on_hover_text(reason);
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    false,
                    format!("不可加入 {}：{reason}", entry.name()),
                )
            });
        } else {
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    true,
                    format!("加入 {}", entry.name()),
                )
            });
        }
    }
    (entry.id().to_owned(), rect, clicked)
}

/// 瓦片本体（拖拽幽灵复用同一绘制；不含任何交互注册）。
fn paint_tile(
    ui: &mut egui::Ui,
    rect: Rect,
    media: &mut CardMedia,
    entry: &CardEntry<'_>,
    selected: &Option<String>,
    add: Option<&TileAdd>,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, style::SURFACE2);
    let (id, image_rel) = entry.image();
    if let Some(tex) = media.grid_texture(id, image_rel) {
        let ts = tex.resolution_vec2();
        let draw = ts * (rect.width() / ts.x);
        painter.image(
            tex.id(),
            Rect::from_min_size(rect.min, draw),
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            style::BG,
        );
    }
    if selected.as_deref() == Some(entry.id()) {
        // C14：粗黑边框 + 左上角黑底白勾小方块
        pixel::stroke_rect(
            &painter,
            rect,
            Stroke::new(2.0, style::INK),
            egui::StrokeKind::Inside,
        );
        let mark = Rect::from_min_size(rect.min, Vec2::splat(14.0));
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
    if let Some(add) = add {
        if add.dim && add.blocked.is_some() {
            // 置灰：白纱盖住卡图（YSL 黑白灰口径，不另造色）。
            blocked_mask(&painter, rect);
        }
        // 右上角：未入组「+」/ 已入组张数（样机 `.kz-cand.in .kz-plus{display:none}`
        // ——数徽与「+」同位互换）。正常模式即使不可加也照画「+」（仅显示不置灰）。
        if add.count > 0 || add.blocked.is_none() || !add.dim {
            let slot = Rect::from_min_size(
                egui::pos2(rect.right() - 16.0, rect.top() + 2.0),
                Vec2::splat(14.0),
            );
            painter.rect_filled(slot, 0.0, style::INK);
            let text = if add.count > 0 {
                add.count.to_string()
            } else {
                "+".to_owned()
            };
            painter.text(
                slot.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(12.0),
                style::ON_INK,
            );
        }
    }
}

/// 今日一卡文本行「类型」段（决策 #56 以例为准）：单位显子类型（「步兵单位」→
/// 「步兵」），指令显「指令」原样。
fn type_label(card_type: &str) -> &str {
    card_type.strip_suffix("单位").unwrap_or(card_type)
}

/// 首页今日一卡与卡牌库放大图共用同一条说明。
pub(crate) fn caption(c: &kz_core::Card, max_width: f32) -> egui::text::LayoutJob {
    let cap = format!(
        "{}k  {}{}{}",
        c.cost.unwrap_or(0),
        kz_core::nation_label(c.nation),
        kz_core::rarity_label(c.rarity),
        type_label(&c.card_type),
    );
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &cap,
        0.0,
        egui::TextFormat::simple(FontId::proportional(15.0), style::ON_INK),
    );
    job.append(
        &c.name,
        12.0,
        egui::TextFormat::simple(style::medium_font(15.0), style::ON_INK),
    );
    job.wrap.max_width = max_width.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job
}

#[cfg(test)]
mod caption_tests {
    use super::type_label;

    /// 今日一卡「类型」段（决策 #56 以例为准）：单位显子类型、指令原样。
    #[test]
    fn type_label_strips_unit_suffix() {
        assert_eq!(type_label("步兵单位"), "步兵");
        assert_eq!(type_label("战斗机单位"), "战斗机");
        assert_eq!(type_label("指令"), "指令");
    }
}
