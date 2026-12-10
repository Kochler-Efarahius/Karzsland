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
use crate::widgets::anim;

/// 常态变体（旧库 cards.js:60 国家格口径）。
const VARIANT_NORMAL: &str = "_k";
/// 选中反白变体（样机 04 苏联格 = 黑底白标）。
const VARIANT_SELECTED: &str = "_w";
/// 格尺寸（格宽按可用宽 ÷ 行内格数推导——侧栏宽度改了自动适配；图标按旗比例 26×17）。
const CELL_H: f32 = 66.0;
const CELL_GAP: f32 = 4.0;
const ICON_W: f32 = 26.0;
const ICON_H: f32 = 17.0;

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
        let cell_w = ((avail - (ref_cols - 1.0) * CELL_GAP) / ref_cols).max(40.0);
        for row in &self.rows {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(CELL_GAP, CELL_GAP);
                for n in &row.nations {
                    let clicked = nation_cell(
                        ui,
                        media,
                        icon_dir,
                        *n,
                        self.selected,
                        self.count,
                        self.tag,
                        row.wide,
                        cell_w,
                    );
                    if clicked {
                        on_toggle(*n);
                    }
                }
            });
        }
    }
}

/// 单格（竖排：图标 / 国名 / 数量；wide = 横排整行占两格位）。返回是否被点击。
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
) -> bool {
    let label = nation_label(n);
    let sel = selected.contains(&n);
    let n_count = count(n);
    let (w, h) = if wide {
        (cell_w * 2.0 + CELL_GAP, CELL_H)
    } else {
        (cell_w, CELL_H)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let t = anim::toggle(
        ui.ctx(),
        Id::unique(("nation", label)),
        sel,
        style::MOTION_MICRO,
    );
    let p = ui.painter_at(rect);
    // 选中黑底反白：底色 BG→INK、描边淡出、字色 INK→ON_INK（M-04 微档，元素不位移不缩放）。
    let fill = style::BG.lerp_to_gamma(style::INK, t);
    p.rect_filled(rect, 0.0, fill);
    if t < 1.0 {
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, anim::fade(style::LINE, 1.0 - t)),
            egui::StrokeKind::Inside,
        );
    }
    if resp.hovered() && !sel {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 10));
    }
    let ink = style::INK.lerp_to_gamma(style::ON_INK, t);
    let muted = style::MUTED2.lerp_to_gamma(style::ON_INK, t);

    let slot = |center: egui::Pos2, icon: Option<&egui::TextureHandle>| {
        let r = Rect::from_center_size(center, vec2(ICON_W, ICON_H));
        match icon {
            Some(tex) => {
                // cover：图标比例不一，填满小框裁溢出。第 4 参 = tint（颜色乘法）：
                // 恒白 = 保持图标原色——反白来自 _w 白变体文件本身，不能用黑 tint
                // （把白标乘成黑标、黑底上隐形——实测踩过）。
                let ts = tex.resolution_vec2();
                let scale = (ICON_W / ts.x).max(ICON_H / ts.y);
                let draw = ts * scale;
                p.image(
                    tex.id(),
                    Rect::from_min_size(r.center() - draw * 0.5, draw),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    style::BG,
                );
            }
            None => {
                // 空框（中立 / 图标未就绪）：1px 淡框。
                p.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.0, style::LINE_SOFT),
                    egui::StrokeKind::Inside,
                );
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
        // 横排整行：图标位 / 国名 / 数量（样机 04 中立行同款）。
        let cy = rect.center().y;
        slot(pos2(rect.left() + 14.0 + ICON_W * 0.5, cy), icon);
        p.text(
            pos2(rect.center().x + 8.0, cy),
            Align2::CENTER_CENTER,
            label,
            style::label(),
            ink,
        );
        p.text(
            pos2(rect.right() - 14.0, cy),
            Align2::RIGHT_CENTER,
            n_count.to_string(),
            style::label(),
            muted,
        );
    } else {
        // 竖排：图标上 / 国名中 / 数量下。
        slot(pos2(rect.center().x, rect.top() + 7.0 + ICON_H * 0.5), icon);
        p.text(
            pos2(rect.center().x, rect.top() + 38.0),
            Align2::CENTER_CENTER,
            label,
            style::label(),
            ink,
        );
        p.text(
            pos2(rect.center().x, rect.top() + 54.0),
            Align2::CENTER_CENTER,
            n_count.to_string(),
            style::label(),
            muted,
        );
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

/// 取图标纹理（后台解码，未就绪/缺文件 = None → 空框）。
fn stem_of(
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
