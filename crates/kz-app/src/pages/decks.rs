//! 卡组库页（T27）：页头（标题 / 提示 / N·N 套）+ 一行 8 列卡组卡网格（决策 #41）
//! 及「新建卡组」虚线卡（**第一行第一列**，需求方 2026-12-12 拍板修订 K4——
//! 卡组多时入口恒在左上可见，顶栏按钮取消后即新建主入口 #40）。
//!
//! 对照 = 样机 05 交互源 `F.deckCards`（kz-dcard：封面 416:585 + 黑条 = 名称 /
//! 国家行 / n·cap·日期 / 星标位）；国家行默认双名「苏联 + 美国」——只显盟国是
//! 筛选主国后的条件态（#41 条件化拍板，接线在 T49 筛选面板，[kz-core nation_line]）。
//! 悬停 / 选中按 M-04（描边透明度过渡，不位移不缩放）。
//!
//! 纹理加载 = cards.rs 同款机制：未就绪画灰底占位，靠自然重绘捡回（kz-media poll 每帧
//! 全局跑 app.rs:424；零重绘语义 = 稳定态不再请求）——快捷照固化首态（图标占位），实机
//! 一两帧后到位。

use egui::{Align2, Color32, FontId, Id, Pos2, Rect, Stroke, Vec2};

use kz_core::deck::{nation_line, DECK_CAP_TOTAL};
use kz_core::{deck_cover_pick, Deck, OfficialData};

use crate::style;
use crate::widgets::anim;

/// 网格（K5 修订 8 列；列距 32 行距 24 = 样机 `.kz-dcards` gap 实值）。
const COLS: usize = 8;
const GAP_X: f32 = 32.0;
const GAP_Y: f32 = 24.0;
/// 封面比例 = 卡图同款 416:585（样机 `.kz-dcard::before` aspect-ratio 实值）。
const ART_RATIO: f32 = 585.0 / 416.0;
/// 信息条高（黑条；8 列窄卡两行文本 + 内边距）。
const META_H: f32 = 52.0;

/// 卡组库页状态（T27）：选中与定位均为内存态；操作面板随 T47、筛选随 T49。
#[derive(Default)]
pub struct DecksPage {
    /// 选中卡组（边框 INK 常亮，再点取消——样机 is-open 语义的 T27 前身）。
    pub selected: Option<String>,
    /// 搜索跳转定位（product-spec 98）：顶栏点卡组结果 → 跳页 + 该卡描边高亮。
    pub located: Option<String>,
    /// 点「新建卡组」虚线卡 → 请求新建浮层（T28 接管；先 toast 占位同快捷键 N）。
    pub requested_new: bool,
}

impl DecksPage {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
        media: &mut kz_media::CardMedia,
    ) {
        // 页头（K1：标题 + 提示 + 计数；「筛选」按钮随 T49 筛选面板一起上）。
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(
                egui::RichText::new("卡组库")
                    .font(FontId::proportional(20.0))
                    .strong(),
            );
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new("点击卡组查看操作")
                    .font(FontId::proportional(12.0))
                    .color(style::DIM),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                ui.label(
                    egui::RichText::new(format!("{} / {} 套", decks.len(), decks.len()))
                        .font(FontId::proportional(12.0))
                        .color(style::DIM),
                );
            });
        });
        ui.add_space(8.0);

        // 网格：8 列均匀铺满可用宽（无左右侧栏——卡组库无筛选/详情边，全宽内容区）。
        let avail = ui.available_width();
        let tile_w = ((avail - (COLS + 1) as f32 * GAP_X) / COLS as f32).max(80.0);
        let tile_h = tile_w * ART_RATIO + META_H;
        let per_row = (((avail - GAP_X) / (tile_w + GAP_X)).floor() as usize).clamp(1, COLS);

        let located = self.located.clone();
        let icon_dir = crate::app::icon_dir();
        let mut new_request = false;
        egui::Grid::new(Id::unique("decks_grid"))
            .min_col_width(tile_w)
            .max_col_width(tile_w)
            .spacing([GAP_X, GAP_Y])
            .show(ui, |ui| {
                for slot in 0..(decks.len() + 1).next_multiple_of(per_row) {
                    for col in 0..per_row {
                        let idx = slot * per_row + col;
                        let Some(cell) = (match idx {
                            // 新建卡恒第一行第一列（需求方 2026-12-12 修订 K4）。
                            0 => Some(None),
                            i if i <= decks.len() => Some(Some(i - 1)),
                            _ => None,
                        }) else {
                            continue;
                        };
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(tile_w, tile_h), egui::Sense::click());
                        match cell {
                            None => new_request |= paint_new_card(ui, rect, &resp),
                            Some(i) => {
                                paint_deck_card(
                                    ui, rect, &resp, &decks[i], i, data, &icon_dir, media,
                                );
                                let want = &decks[i].id;
                                if resp.clicked() {
                                    // 选中切换（样机 is-open 的 T27 前身；操作面板 T47 接）。
                                    self.selected = if self.selected.as_deref() == Some(want) {
                                        None
                                    } else {
                                        Some(want.clone())
                                    };
                                    self.located = None;
                                }
                                paint_state_border(
                                    ui,
                                    rect,
                                    &resp,
                                    self.selected.as_deref() == Some(want),
                                    located.as_deref() == Some(want),
                                );
                            }
                        }
                    }
                    ui.end_row();
                }
            });

        // 虚线卡点击 → T28 新建浮层（未到前 toast 占位，与快捷键 N 同文案口径）。
        if new_request {
            self.requested_new = true;
        }
    }
}

/// 卡组卡（样机 kz-dcard）：封面 + 底部黑条。
#[allow(clippy::too_many_arguments)]
fn paint_deck_card(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    deck: &Deck,
    index: usize,
    data: &OfficialData,
    icon_dir: &std::path::Path,
    media: &mut kz_media::CardMedia,
) {
    let painter = ui.painter();
    let art = Rect::from_min_size(
        rect.left_top(),
        Vec2::new(rect.width(), rect.width() * ART_RATIO),
    );
    // 封面：显式封面 > 主国卡池循环取（product-spec 42，deck_cover_pick 纯函数）。
    let cover_id = deck.cover_card_id.clone().or_else(|| {
        let mut pool: Vec<String> = data
            .cards
            .iter()
            .filter(|c| c.nation == deck.main_nation)
            .map(|c| c.id.clone())
            .collect();
        pool.sort();
        deck_cover_pick(&pool, index)
    });
    let loaded = cover_id
        .as_deref()
        .and_then(|id| data.by_id.get(id))
        .and_then(|&idx| media.full_texture(&data.cards[idx].id, &data.cards[idx].image_rel))
        .cloned();

    if let Some(tex) = loaded {
        painter.image(
            tex.id(),
            art,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(art, 0.0, style::SURFACE2); // 加载中/空池灰底占位（坑 #35 确定性）
    }

    // 黑色信息条（K3）：名称 / 国家行 / 张数·日期 / 星标位。
    let meta = Rect::from_min_max(art.left_bottom(), rect.right_bottom());
    painter.rect_filled(meta, 0.0, style::INK);
    let pad = 6.0;
    let name_font = FontId::proportional(11.5);
    let galley = painter.layout_no_wrap(deck.name.clone(), name_font, style::ON_INK);
    painter.galley(
        Pos2::new(meta.left() + pad, meta.top() + 4.0),
        galley,
        style::ON_INK,
    );
    // 悬停看全名（8 列窄卡名称过长省略——任务卡步骤 2）。
    if resp.hovered() {
        if let Some(pos) = ui.ctx().input(|i| i.pointer.latest_pos()) {
            painter.text(
                pos + Vec2::new(8.0, -18.0),
                Align2::LEFT_BOTTOM,
                &deck.name,
                FontId::proportional(12.0),
                style::INK,
            );
        }
    }
    let row_y = meta.top() + 22.0; // 国家行；名称 4 / 国家 22 / 计数 38——全 top 起算，不越条
    let mut x = meta.left() + pad;
    // 国家行：主国图标恒保留 + 盟国图标（#45）；文本默认双名（样机口径），
    // 筛选主国后的单名条件态随 T49（nation_line 的 only_ally 参数就绪）。
    for n in [deck.main_nation, deck.ally_nation] {
        let icon_rect = Rect::from_min_size(Pos2::new(x, row_y - 1.0), Vec2::splat(13.0));
        if let Some(tex) = crate::widgets::nation_grid::stem_of(n, icon_dir, "_k", media) {
            painter.image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        x += 15.0;
    }
    let line = nation_line(deck.main_nation, deck.ally_nation, false);
    painter.text(
        Pos2::new(x, row_y + 5.0),
        Align2::LEFT_CENTER,
        line,
        FontId::proportional(10.0),
        style::DIMW,
    );
    if deck.highlighted {
        painter.text(
            Pos2::new(meta.right() - pad, meta.top() + 8.0),
            Align2::RIGHT_TOP,
            "★",
            FontId::proportional(11.0),
            style::ON_INK,
        );
    }
    // n / 40（DECK_CAP_TOTAL）+ 日期（ISO8601 截日期段）。
    let count_g = painter.layout_no_wrap(
        deck.total_count().to_string(),
        FontId::proportional(11.0),
        style::ON_INK,
    );
    painter.galley(
        Pos2::new(meta.left() + pad, row_y + 16.0),
        count_g,
        style::ON_INK,
    );
    let cw = painter
        .layout_no_wrap(
            deck.total_count().to_string(),
            FontId::proportional(11.0),
            style::ON_INK,
        )
        .size()
        .x;
    painter.text(
        Pos2::new(meta.left() + pad + cw + 2.0, row_y + 16.0),
        Align2::LEFT_CENTER,
        format!("/ {}", DECK_CAP_TOTAL),
        FontId::proportional(10.0),
        style::DIMW,
    );
    painter.text(
        Pos2::new(meta.right() - pad, row_y + 16.0),
        Align2::RIGHT_CENTER,
        &deck.updated_at[..deck.updated_at.len().min(10)],
        FontId::proportional(9.5),
        style::DIMW,
    );
}

/// 虚线新建卡（K4 修订：第一行第一列）。虚线 = 4 边分段线段（egui 无原生 dash）。
fn paint_new_card(ui: &mut egui::Ui, rect: Rect, resp: &egui::Response) -> bool {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, style::BG);
    // M-04：悬停描边透明度过渡（hair → ink）。
    let t = anim::toggle(
        ui.ctx(),
        Id::unique("decks_new_hover"),
        resp.hovered(),
        style::MOTION_SMALL,
    );
    let color = blend(style::LINE, style::INK, t);
    dashed_rect(painter, rect.shrink(1.0), color, 6.0, 5.0);
    let cx = rect.center();
    painter.text(
        Pos2::new(cx.x, cx.y - 16.0),
        Align2::CENTER_CENTER,
        "+",
        FontId::proportional(26.0),
        color,
    );
    painter.text(
        Pos2::new(cx.x, cx.y + 10.0),
        Align2::CENTER_CENTER,
        "新建卡组",
        FontId::proportional(12.0),
        style::INK,
    );
    painter.text(
        Pos2::new(cx.x, cx.y + 28.0),
        Align2::CENTER_CENTER,
        "选主国与盟国",
        FontId::proportional(10.0),
        style::DIM,
    );
    resp.clicked()
}

/// 选中 / 定位描边：选中 = INK 常亮；搜索定位 = INK（点击别处清除）。
fn paint_state_border(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    selected: bool,
    located: bool,
) {
    if selected || located {
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, style::INK),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        let t = anim::toggle(
            ui.ctx(),
            Id::unique("decks_card_hover").with(resp.id),
            resp.hovered(),
            style::MOTION_SMALL,
        );
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, blend(style::LINE, style::INK, t)),
            egui::StrokeKind::Inside,
        );
    }
}

/// 两色线性混合（悬停过渡用；sRGB 近似即可——过渡帧肉眼无 banding）。
fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// 虚线矩形：4 边各按 dash/gap 分段画线段。
fn dashed_rect(p: &egui::Painter, rect: Rect, color: Color32, dash: f32, gap: f32) {
    let stroke = Stroke::new(1.0, color);
    let (tl, tr, br, bl) = (
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    );
    let seg = |a: Pos2, b: Pos2| {
        let len = (b - a).length();
        let dir = (b - a) / len;
        let mut d = 0.0;
        while d < len {
            let e = (d + dash).min(len);
            p.line_segment([a + dir * d, a + dir * e], stroke);
            d = e + gap;
        }
    };
    seg(tl, tr);
    seg(tr, br);
    seg(br, bl);
    seg(bl, tl);
}
