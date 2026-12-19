//! 白板导出 PNG（T60 / 产品 72）：全部内容包围盒 + 40px 留白 → 独立 egui pass
//! 只画画布内容层（不含工具栏 / 选中框 / 框选框）→ sw 内存光栅化出口 → PNG。
//!
//! 落点说明（任务卡原写 kz-media/src/board_export.rs）：sw 光栅化器在 kz-app，
//! kz-media 不能依赖 kz-app（架构手册 §2 依赖方向）→ 按 T60 口径实现落 kz-app
//! 侧（`pages/board/export.rs` 编排 + `sw/export.rs` 内存光栅入口），PNG 编码
//! 复用 kz-render 的 image 依赖（[`kz_render::encode_png_rgba`]）——零新依赖、
//! 不把 sw 下沉 kz-media。
//!
//! 旧版口径对照（boards.js `exportPng`）：bbox = 可见对象 `getBoundingRect(true,true)`
//! （旋转 AABB）+ 链接线；margin = 40；空板 toast「白板为空，无法导出」不导；
//! 文件名 = `(title || 白板)-YYYY-MM-DD.png`（app.rs 落）；旧版 multiplier 2 在本
//! 程序不沿用（sw 光栅 1x，产品 72「四周留 40 像素」字面口径，见 T60 验收文档）。

use std::collections::HashMap;
use std::path::Path;

use egui::{Pos2, Rect, Vec2};

use kz_core::{BoardData, BoardObject, OfficialData};

use kz_media::CardMedia;

use super::canvas::{self, PaintOpts, View};
use crate::style;
use crate::sw::{rasterize_prims_rgba, TexMap};

/// 导出四周留白（产品 72 / 旧版 margin=40）。
pub const EXPORT_MARGIN: f32 = 40.0;

/// 外部图片路径解析上下文（透传给 [`PaintOpts`]；BoardPage 持有缓存）。
pub struct ImagePaths<'a> {
    pub root: &'a Path,
    pub board_id: &'a str,
    pub exts: &'a HashMap<String, String>,
}

/// 导出包围盒（旧版 exportPng 口径）：全部对象的**旋转精确 AABB**（四角 min/max）
/// + 链接曲线控制点（曲线出直线段 bbox 的弯出部分不截）。空板 / 全空对象 = None。
pub(crate) fn export_bbox(objects: &[BoardObject]) -> Option<Rect> {
    let mut min = Pos2::new(f32::MAX, f32::MAX);
    let mut max = Pos2::new(f32::MIN, f32::MIN);
    let mut grow = |p: Pos2| {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    };
    let mut any = false;
    for obj in objects {
        if let Some(g) = canvas::obj_geometry(obj) {
            for c in g.corners_canvas() {
                grow(c);
            }
            any = true;
        }
        if let BoardObject::Link(l) = obj {
            if let Some(ctrl) = canvas::link_curve_ctrl(objects, l) {
                grow(ctrl);
                any = true;
            }
        }
    }
    any.then(|| Rect::from_min_max(min, max))
}

/// 导出 PNG 字节（产品 72）。`media`/`images` = 纹理来源（None = 无库测试环境：
/// 卡牌 / 图片对象按灰块口径渲染，快照确定性同屏显 no-media）。`tex_seed` = 实机
/// 传 sw 的纹理表（卡图像素唯一来源），测试传空表（无卡图纹理引用即灰块 mesh）。
/// 返回 PNG 文件字节；空板 = Err（调用方 toast，旧版同文案）。
pub fn render_board_png(
    data: &BoardData,
    media: Option<&mut CardMedia>,
    official: &OfficialData,
    images: Option<ImagePaths<'_>>,
    tex_seed: &TexMap,
) -> Result<Vec<u8>, String> {
    let Some(bbox) = export_bbox(&data.objects) else {
        return Err("白板为空，无法导出".to_owned());
    };
    // 包围盒 + 40px×2 留白；尺寸下限 1（旧版 Math.max(1, ...) 同口径）。
    let w = ((bbox.width().ceil() as i64) + 2 * EXPORT_MARGIN as i64).max(1) as u32;
    let h = ((bbox.height().ceil() as i64) + 2 * EXPORT_MARGIN as i64).max(1) as u32;

    // 独立 egui pass：fresh Context（1x ppp——字体图集按 1x 栅格化，与 tessellate
    // 的 ppp 一致；同 ctx 二次 pass 会受实机 ppp 影响导致文字错采样）。
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(1.0);
    style::install(&ctx, crate::app::dev_fonts());
    // 视图：内容 bbox 左上角平移到 (40, 40)，zoom = 1（导出恒 1:1 逻辑像素）。
    let view = View {
        pan: Vec2::new(EXPORT_MARGIN - bbox.left(), EXPORT_MARGIN - bbox.top()),
        zoom: 1.0,
    };
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32));
    // 导出 = 常态内容层：链接视图关（淡色垫底）、相位 0（静止虚线）、无链接工具态。
    let mut opts = PaintOpts::new(media, official);
    opts.images = images;
    let objects = &data.objects;
    let raw = egui::RawInput {
        screen_rect: Some(full),
        ..egui::RawInput::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        ui.painter().rect_filled(full, 0.0, style::BG);
        let painter = ui.painter_at(full);
        // 垫底链接层 + 内容层（链接视图关态的常规层序，屏显同构；选中框 /
        // 框选框 / 工具栏不在本 pass ——产品 72「不含工具栏和选中框」）。
        canvas::paint_links(&painter, objects, view, &opts);
        canvas::paint_objects(&painter, objects, view, &mut opts);
    });
    let prims = ctx.tessellate(out.shapes, 1.0);
    let rgba = rasterize_prims_rgba(tex_seed, out.textures_delta, prims, w, h, 1.0, style::BG);
    kz_render::encode_png_rgba(&rgba, w, h).ok_or_else(|| "PNG 编码失败".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::board::{LinkObj, NoteObj, Pt, ShapeObj, Size};
    use kz_core::{ShapeKind, COLOR_BLACK};

    fn rect(pos: (f32, f32), size: (f32, f32)) -> BoardObject {
        BoardObject::Shape(ShapeObj {
            shape: ShapeKind::Rect,
            pos: Pt { x: pos.0, y: pos.1 },
            size: Size {
                w: size.0,
                h: size.1,
            },
            rotation: 0.0,
            color: COLOR_BLACK.to_owned(),
        })
    }

    /// 导出包围盒：轴对齐矩形 = 自身几何；旋转 45° 对象 = 角点 min/max（精确
    /// AABB，非外接圆余量——content_bbox 与它口径不同）。
    #[test]
    fn export_bbox_exact_rotated_aabb() {
        let objs = vec![rect((100.0, 100.0), (60.0, 40.0))];
        let b = export_bbox(&objs).unwrap();
        assert_eq!(
            (b.left(), b.top(), b.right(), b.bottom()),
            (100.0, 100.0, 160.0, 140.0)
        );

        // 45° 旋转：角点 (±30,±20) 旋转后 x 极值 = (30+20)/√2 = 35.36 →
        // AABB 边长 = (w+h)/√2 ≈ 70.71（半对角 36.06 只是上界，45° 时未触达）。
        let mut rot = rect((100.0, 100.0), (60.0, 40.0));
        if let BoardObject::Shape(s) = &mut rot {
            s.rotation = 45.0;
        }
        let b = export_bbox(&[rot]).unwrap();
        let d = (60.0 + 40.0) / core::f32::consts::SQRT_2;
        assert!(
            (b.width() - d).abs() < 0.5,
            "45° AABB 宽 = (w+h)/√2，实测 {}",
            b.width()
        );
        assert!(
            (b.height() - d).abs() < 0.5,
            "45° AABB 高 = (w+h)/√2，实测 {}",
            b.height()
        );
    }

    /// 链接计入导出包围盒（旧版 bbox 含链接线；曲线控制点弯出段入盒）。
    #[test]
    fn export_bbox_includes_links() {
        let objs = vec![
            BoardObject::Note(NoteObj {
                note_id: "n_a".to_owned(),
                pos: Pt { x: 100.0, y: 100.0 },
                ..NoteObj::default()
            }),
            BoardObject::Note(NoteObj {
                note_id: "n_b".to_owned(),
                pos: Pt { x: 500.0, y: 300.0 },
                ..NoteObj::default()
            }),
            BoardObject::Link(LinkObj {
                from_note: "n_a".to_owned(),
                to_note: "n_b".to_owned(),
                bidirectional: false,
            }),
        ];
        let b = export_bbox(&objs).unwrap();
        // 两便签中心 (220,180)/(620,380) 在盒内；曲线控制点（垂向弯出）在直线
        // bbox 之外——盒右缘/下缘应比纯端点 AABB 更大。
        assert!(b.contains(Pos2::new(220.0, 180.0)));
        assert!(b.contains(Pos2::new(620.0, 380.0)));
        let straight = Rect::from_min_max(Pos2::new(220.0, 180.0), Pos2::new(620.0, 380.0));
        assert!(
            b.width() > straight.width() || b.height() > straight.height(),
            "控制点弯出应撑大 bbox"
        );
    }

    /// 空板 = None（调用方 toast 不导出，旧版同口径）。
    #[test]
    fn export_bbox_empty() {
        assert!(export_bbox(&[]).is_none());
        // 只有悬空链接（两端便签不在）= 无可画内容 → None。
        let dangling = vec![BoardObject::Link(LinkObj {
            from_note: "x".to_owned(),
            to_note: "y".to_owned(),
            bidirectional: false,
        })];
        assert!(export_bbox(&dangling).is_none());
    }

    /// 产品 72 像素口径（纯函数级）：导出图尺寸 = bbox + 80、四周留白 = 纸底、
    /// 对象内容在盒内、无选中框。真渲染走 kittest 用例（board_page.rs）。
    #[test]
    fn render_png_size_and_margin() {
        // OfficialData 仅卡牌对象消费（无卡对象场景零读）——Default 桩即可。
        let data = BoardData {
            version: 1,
            objects: vec![rect((50.0, 60.0), (120.0, 80.0))],
        };
        let png = render_board_png(&data, None, &OfficialData::default(), None, &TexMap::new())
            .expect("无媒体环境渲染（对象 = 描边矩形）");
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!(
            (img.width(), img.height()),
            (120 + 80, 80 + 80),
            "尺寸 = bbox + 40×2"
        );
        // 四角留白 = 纸底（style::BG）。
        let rgba = img.to_rgba8();
        let bg = style::BG;
        for (x, y) in [(2, 2), (197, 2), (2, 137), (197, 137)] {
            let px = rgba.get_pixel(x, y).0;
            assert!(
                px[..3]
                    .iter()
                    .zip([bg.r(), bg.g(), bg.b()])
                    .all(|(g, w)| g.abs_diff(w) <= 2),
                "角点 (x={x},y={y}) 应为纸底，实测 {px:?}"
            );
        }
        // 内容在盒内：矩形顶边描边（画布 (110,60) → 图内 (100,40)，2px 黑线中央）
        // 显著暗于纸底；再探内部 15% 填充点（画布 (110,100) → 图内 (100,80)）≈ 221 灰。
        let stroke = rgba.get_pixel(100, 40).0;
        assert!(
            stroke[..3].iter().all(|g| *g < 128),
            "对象描边应落在导出图内，实测 {stroke:?}"
        );
        let fill = rgba.get_pixel(100, 80).0;
        assert!(
            fill[..3].iter().all(|g| (*g as i32 - 221).abs() <= 6),
            "对象 15% 填充应落在导出图内，实测 {fill:?}"
        );
    }

    // 官方数据桩在用例内 Default 构造（无卡对象零消费）。
}
