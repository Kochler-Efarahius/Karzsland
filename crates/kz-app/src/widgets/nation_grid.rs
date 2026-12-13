//! 共享国家格组件（T19，设计对照 C11 / 样机 04）：图标 + 国名 + 数量，选中黑底反白。
//!
//! - 图标 = `assets/nations/<词干><变体>.png`（临时资产，整目录可换——目录 README）；
//!   常态 `_k`（旧库 cards.js:60 国家格口径），选中换 `_w` 白变体 = 反白（样机 04 苏联格白标）。
//!   后台解码常驻缓存（kz-media::icon_texture）；换图重启生效。
//! - 中立无图标 → 空框、独占一行（横排：空框 + 国名 + 数量——样机 04 同款）。
//! - 「主国 / 盟国」等角标经 `tag` 回调支持（T28 新建卡组、T49 卡组库筛选复用；卡牌库暂传 None）。
//! - 行布局由调用方给（主国行 / 盟国行 / 中立行 / DIY 行——C11 第 4 行起），不写死。

use std::collections::BTreeSet;
use std::path::Path;

use egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke};
use kz_core::{nation_label, Nation};
use kz_media::CardMedia;

use crate::style;
use crate::widgets::{anim, pixel};

/// 常态变体（旧库 cards.js:60 国家格口径）。
const VARIANT_NORMAL: &str = "_k";
/// 选中反白变体（样机 04 苏联格 = 黑底白标）。
const VARIANT_SELECTED: &str = "_w";
/// 格尺寸（格宽按可用宽 ÷ 行内格数推导——侧栏宽度改了自动适配）。
/// 样机 A.css `.kz-nation`：竖排格 min-height 56、边框 1px hair；图标 22×22 contain 不裁切；
/// 国名 11px / 数量 10px dim；横排 kz-span 行高 32；空框 .kz-none 20×20 虚线 hair。
pub const CELL_H: f32 = 50.0;
const CELL_H_WIDE: f32 = 32.0;
const CELL_GAP: f32 = 4.0;
const ICON_H: f32 = 22.0;
/// 图标放大上限 = 格宽 × 这个比例。
const ICON_MAX_W_FRAC: f32 = 0.5;
/// 空框尺寸（样机 `.kz-none { width: 20px; height: 20px; border: 1px dashed }`）。
const NONE_BOX: f32 = 20.0;

/// 国家 → 图标文件词干（中立无图标 → None = 空框）。
pub fn icon_stem(n: Nation) -> Option<&'static str> {
    match n {
        Nation::Germany => Some("ger"),
        Nation::UnitedKingdom => Some("eng"),
        Nation::Japan => Some("jap"),
        Nation::SovietUnion => Some("sov"),
        Nation::UnitedStates => Some("usa"),
        Nation::France => Some("fra"),
        Nation::Italy => Some("ita"),
        Nation::Poland => Some("pol"),
        Nation::Finland => Some("fin"),
        Nation::Anzac => Some("anz"),
        Nation::Neutral => None,
    }
}

/// 一行国家格（行语义由调用方定：主国行 / 盟国行 / 中立整行 / DIY 行…）。
pub struct NationRow {
    pub nations: Vec<Nation>,
    /// 整行横排单格（中立独占一行——样机 04 同款；DIY 行接入后同款续排）。
    pub wide: bool,
    /// 锁定灰淡（新建浮层 M-10：未选主国时盟国格未解锁；点击由调用方回调再保险）。
    pub locked: bool,
}

/// 国家格组（构造时借调用方数据；`show` 时才碰 media / 修改回调，借用互不交叠）。
pub struct NationGrid<'a> {
    /// 行布局由调用方给定（每行 nation 数 = 行内列数；换页换行排即换布局，不加字段）。
    pub rows: Vec<NationRow>,
    pub selected: &'a BTreeSet<Nation>,
    /// facet 计数（调用方按维度豁免口径给）。
    pub count: &'a dyn Fn(Nation) -> usize,
    /// 角标回调（「主国」「盟国」……；卡牌库传 `|_| None`）。
    pub tag: &'a dyn Fn(Nation) -> Option<&'static str>,
    /// 竖排格高（默认 [`CELL_H`]；新建卡组浮层传更高的值——需求方 2026-12-13：格太矮）。
    /// 格高于 [`CELL_H`] 时图标等比放大（上限 = 格宽一半）、内容整块垂直居中。
    pub cell_h: f32,
    /// 画不画国名下方的数量（卡牌库要；新建卡组浮层不要——需求方 2026-12-13）。
    pub show_count: bool,
}

/// 竖排格宽 = 可用宽减列间距 ÷ 列数（调用方要由格宽推格高时用，和 `show` 同一公式）。
pub const fn cell_width(avail_w: f32, cols: usize) -> f32 {
    let cols = if cols < 1 { 1 } else { cols } as f32;
    ((avail_w - (cols - 1.0) * CELL_GAP) / cols).max(40.0)
}

impl NationGrid<'_> {
    pub fn show(
        &self,
        ui: &mut egui::Ui,
        media: &mut CardMedia,
        icon_dir: &Path,
        on_toggle: &mut dyn FnMut(Nation),
    ) {
        let avail = ui.available_width();
        // 格宽 = 可用宽 ÷ 基准行格数（第一个非 wide 行）；侧栏宽度变了自动适配。
        // wide 行单格只占两格位，不能按自己的 1 格推——否则整行撑爆。
        let ref_cols = self
            .rows
            .iter()
            .find(|r| !r.wide)
            .map(|r| r.nations.len())
            .unwrap_or(5)
            .max(1) as f32;
        let cell_w = cell_width(avail, ref_cols as usize);
        // 整行宽 = 基准列数 × 格宽 + 列间 gap（wide 行拉通到此宽——T96 返工：中立行
        // 左缘对齐第 1 列、右缘对齐末列）。
        let grid_w = ref_cols * cell_w + (ref_cols - 1.0) * CELL_GAP;
        let cell_h = self.cell_h;
        for row in &self.rows {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(CELL_GAP, CELL_GAP);
                for n in &row.nations {
                    let clicked = if row.locked {
                        // 锁定灰淡（M-10 未解锁态）；点击由调用方回调忽略（双保险）。
                        ui.scope(|ui| {
                            ui.set_opacity(0.35);
                            nation_cell(
                                ui,
                                media,
                                icon_dir,
                                *n,
                                self.selected,
                                self.count,
                                self.tag,
                                row.wide,
                                cell_w,
                                grid_w,
                                cell_h,
                                self.show_count,
                            )
                        })
                        .inner
                    } else {
                        nation_cell(
                            ui,
                            media,
                            icon_dir,
                            *n,
                            self.selected,
                            self.count,
                            self.tag,
                            row.wide,
                            cell_w,
                            grid_w,
                            cell_h,
                            self.show_count,
                        )
                    };
                    if clicked {
                        on_toggle(*n);
                    }
                }
            });
        }
    }
}

/// 单格（竖排：图标 / 国名 / 数量；wide = 横排整行拉通 grid_w）。返回是否被点击。
#[allow(clippy::too_many_arguments)]
fn nation_cell(
    ui: &mut egui::Ui,
    media: &mut CardMedia,
    icon_dir: &Path,
    n: Nation,
    selected: &BTreeSet<Nation>,
    count: &dyn Fn(Nation) -> usize,
    tag: &dyn Fn(Nation) -> Option<&'static str>,
    wide: bool,
    cell_w: f32,
    grid_w: f32,
    cell_h: f32,
    show_count: bool,
) -> bool {
    let label = nation_label(n);
    let sel = selected.contains(&n);
    let n_count = count(n);
    let (w, h) = if wide {
        (grid_w, CELL_H_WIDE)
    } else {
        (cell_w, cell_h)
    };
    let (allocated, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    // 无障碍：格名 + 数量（格内文字是 painter 画的，不进树——坑 #36；读屏与 kittest 都靠它）。
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            if show_count {
                format!("{label} {n_count}")
            } else {
                label.to_owned()
            },
        )
    });
    // 边框对齐物理像素（1.25 缩放下上下边发虚，widgets/pixel.rs）。
    let rect = pixel::snap_rect(allocated, ui.ctx().pixels_per_point());
    let t = anim::toggle(
        ui.ctx(),
        Id::unique(("nation", label)),
        sel,
        style::MOTION_MICRO,
    );
    let p = ui.painter_at(rect);
    // 选中黑底反白：底色 BG→INK、字色 INK→ON_INK（M-04 微档，元素不位移不缩放）。
    let fill = style::BG.lerp_to_gamma(style::INK, t);
    p.rect_filled(rect, 0.0, fill);
    // 常态恒有 1px hair 框（样机 `.kz-nation { border: 1px solid var(--hair) }`）；
    // hover 框变 ink（`.kz-nation:hover`）；选中后框同底色黑、视觉消失（`.on` 同值）。
    let border = if (resp.hovered() && !sel) || t > 0.0 {
        style::INK
    } else {
        style::HAIR
    };
    pixel::stroke_rect(&p, rect, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    if resp.hovered() && !sel {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 10));
    }
    let ink = style::INK.lerp_to_gamma(style::ON_INK, t);
    let muted = style::DIM.lerp_to_gamma(style::DIMW, t);
    // 竖排格比基准高时图标等比放大；上限 = 格宽的一半（基准格 22/43 ≈ 这个比例）。
    let icon_side = if wide {
        ICON_H
    } else {
        (ICON_H * (h / CELL_H)).min(w * ICON_MAX_W_FRAC).max(ICON_H)
    };

    let slot = |center: egui::Pos2, icon: Option<&egui::TextureHandle>| {
        match icon {
            Some(tex) => {
                // contain：完整显示不裁切（样机 `object-fit: contain`，图标比例不一）。
                // 第 4 参 = tint（颜色乘法）：恒白 = 保持图标原色——反白来自 _w 白变体
                // 文件本身，不能用黑 tint（把白标乘成黑标、黑底上隐形——实测踩过）。
                let ts = tex.resolution_vec2();
                let scale = (icon_side / ts.x).min(icon_side / ts.y);
                let draw = ts * scale;
                p.image(
                    tex.id(),
                    Rect::from_min_size(center - draw * 0.5, draw),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    style::BG,
                );
            }
            None => {
                // 空框（中立 / 图标未就绪）：20×20 虚线框（样机 `.kz-none`）。
                let r = Rect::from_center_size(center, vec2(NONE_BOX, NONE_BOX));
                let st = Stroke::new(1.0, style::HAIR);
                dashed_line(&p, [r.left_top(), r.right_top()], st);
                dashed_line(&p, [r.right_top(), r.right_bottom()], st);
                dashed_line(&p, [r.right_bottom(), r.left_bottom()], st);
                dashed_line(&p, [r.left_bottom(), r.left_top()], st);
            }
        }
    };

    let variant = if sel {
        VARIANT_SELECTED
    } else {
        VARIANT_NORMAL
    };
    let icon = stem_of(n, icon_dir, variant, media);
    let icon = icon.as_ref();

    if wide {
        // 横排整行：图标位 / 国名 / 数量（样机 `.kz-nation.kz-span` 高 32、padding 0 8）。
        let cy = rect.center().y;
        slot(pos2(rect.left() + 8.0 + NONE_BOX * 0.5, cy), icon);
        p.text(
            pos2(rect.center().x + 8.0, cy),
            Align2::CENTER_CENTER,
            label,
            style::label_small(),
            ink,
        );
        p.text(
            pos2(rect.right() - 8.0, cy),
            Align2::RIGHT_CENTER,
            n_count.to_string(),
            style::label_xs(),
            muted,
        );
    } else {
        // 竖排：图标上 / 国名中 / 数量下（50 高内垂直分布；T96 返工压密自 56）。
        // 格更高（或不出数量）时整块内容垂直居中（dy = 多出来的高度的一半）。
        let block_h = CELL_H + (icon_side - ICON_H) - if show_count { 0.0 } else { 11.0 };
        let dy = ((h - block_h) * 0.5).max(0.0);
        slot(
            pos2(rect.center().x, rect.top() + 3.0 + dy + icon_side * 0.5),
            icon,
        );
        p.text(
            pos2(rect.center().x, rect.top() + 3.0 + dy + icon_side + 8.0),
            Align2::CENTER_CENTER,
            label,
            style::label_small(),
            ink,
        );
        if show_count {
            p.text(
                pos2(rect.center().x, rect.top() + 44.0 + dy),
                Align2::CENTER_CENTER,
                n_count.to_string(),
                style::label_xs(),
                muted,
            );
        }
    }

    // 角标（「主国」「盟国」……T28/T49 用；样式随那时草图细化）。
    if let Some(tag) = tag(n) {
        p.text(
            pos2(rect.right() - 2.0, rect.top() + 2.0),
            Align2::RIGHT_TOP,
            tag,
            style::label_small(),
            if sel { style::ON_INK } else { style::MUTED },
        );
    }

    resp.clicked()
}

/// 虚线段（样机 `.kz-none` 的 dashed 边框；egui painter 无原生虚线，3px 画 3px 空手绘）。
fn dashed_line(p: &egui::Painter, [a, b]: [egui::Pos2; 2], stroke: Stroke) {
    // 端点先对齐物理像素（决策 #73）：虚线由 1px 短段组成，不齐同样摊薄。
    let ppp = p.ctx().pixels_per_point();
    let sp = |q: egui::Pos2| egui::Pos2::new(pixel::snap(q.x, ppp), pixel::snap(q.y, ppp));
    let (a, b) = (sp(a), sp(b));
    let v = b - a;
    let len = v.length();
    let dir = v.normalized(); // 零长向量 = 零方向，段画在同点，无害
    const ON: f32 = 3.0;
    const OFF: f32 = 3.0;
    let mut d = 0.0;
    while d < len {
        let e = (d + ON).min(len);
        p.line_segment([a + dir * d, a + dir * e], stroke);
        d = e + OFF;
    }
}

/// 取图标纹理（后台解码，未就绪/缺文件 = None → 空框）。卡组卡国家行（T27）同源复用。
pub fn stem_of(
    n: Nation,
    icon_dir: &Path,
    variant: &str,
    media: &mut CardMedia,
) -> Option<egui::TextureHandle> {
    let stem = icon_stem(n)?;
    let key = format!("{stem}{variant}");
    let path = icon_dir.join(format!("{stem}{variant}.png"));
    media.icon_texture(&key, &path).cloned()
}

#[cfg(test)]
mod tests {
    //! 图标映射与资产存在性（T19）：10 国有图标、中立无；两变体文件都在 assets/nations/。
    use super::*;

    #[test]
    fn icon_stem_covers_all_flagged_nations() {
        let flagged = [
            Nation::Germany,
            Nation::UnitedKingdom,
            Nation::Japan,
            Nation::SovietUnion,
            Nation::UnitedStates,
            Nation::France,
            Nation::Italy,
            Nation::Poland,
            Nation::Finland,
            Nation::Anzac,
        ];
        let mut stems: Vec<&str> = flagged
            .iter()
            .map(|&n| icon_stem(n).expect("有图标"))
            .collect();
        stems.sort_unstable();
        stems.dedup();
        assert_eq!(stems.len(), 10, "10 国图标映射互不重复");
        assert_eq!(icon_stem(Nation::Neutral), None, "中立无图标 = 空框");
    }

    #[test]
    fn icon_files_exist_for_all_variants() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/nations");
        let mut checked = 0;
        for n in [
            Nation::Germany,
            Nation::UnitedKingdom,
            Nation::Japan,
            Nation::SovietUnion,
            Nation::UnitedStates,
            Nation::France,
            Nation::Italy,
            Nation::Poland,
            Nation::Finland,
            Nation::Anzac,
        ] {
            let stem = icon_stem(n).expect("有图标");
            for variant in [VARIANT_NORMAL, VARIANT_SELECTED] {
                let p = dir.join(format!("{stem}{variant}.png"));
                assert!(p.exists(), "图标文件缺失: {}", p.display());
                checked += 1;
            }
        }
        assert_eq!(checked, 20, "10 国 × 2 变体全部在场");
    }
}
