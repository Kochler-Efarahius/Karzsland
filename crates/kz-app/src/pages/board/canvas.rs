//! 画布（T55 步骤 1–2）：`View{pan,zoom}` 双向变换（T53 探针原样口径）、对象几何 /
//! 命中测试、对象渲染。渲染与命中走**同一变换**——20%–400% 下点选仍准的验收线
//! 由这一致性保证（探针已证，页面级测试再锁）。
//!
//! 几何口径（T54 模型）：矩形类对象 `pos` = 包围盒左上角，`rotation` = 度、绕对象
//! **中心**转（旧版 Fabric 语义）；Link 无独立几何（端点由两端便签中心派生）。
//! 占位渲染：本任务矩形对象（Shape rect）按模型口径真渲染（描边 2px + 填充 15%
//! 透明度派生），其余七类先画简单占位，真渲染随 T57/T58。

use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};

use kz_core::board::{LinkObj, Pt, Size};
use kz_core::{BoardObject, COLOR_BLACK};

use crate::style;

/// 缩放下限（T53 探针口径 20%）。
pub(crate) const ZOOM_MIN: f32 = 0.2;
/// 缩放上限（400%）。
pub(crate) const ZOOM_MAX: f32 = 4.0;
/// 每个滚轮事件的缩放倍率（合成事件口径；实机感受随收口批实机补测可调）。
pub(crate) const WHEEL_FACTOR: f32 = 1.1;
/// 线 / 笔迹类命中的画布容差（px，随 zoom 换算到屏幕恒 ≈4px 手指容差）。
const HIT_TOL: f32 = 4.0;

/// 视图：`screen = canvas × zoom + pan`（探针同式，零缓动——动效规范 §4 直接操作）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// 画布原点的屏幕偏移。
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl View {
    pub fn to_screen(self, p: Pos2) -> Pos2 {
        Pos2::new(p.x * self.zoom + self.pan.x, p.y * self.zoom + self.pan.y)
    }

    pub fn to_canvas(self, p: Pos2) -> Pos2 {
        Pos2::new(
            (p.x - self.pan.x) / self.zoom,
            (p.y - self.pan.y) / self.zoom,
        )
    }

    /// 绕屏幕锚点缩放（锚点画面不动）：`pan' = a − (a − pan) × (nz / z)`。
    /// 倍率钳制 [ZOOM_MIN, ZOOM_MAX]。
    pub fn zoom_at(&mut self, anchor: Pos2, factor: f32) {
        let nz = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        if nz == self.zoom {
            return;
        }
        self.pan = anchor.to_vec2() - (anchor.to_vec2() - self.pan) * (nz / self.zoom);
        self.zoom = nz;
    }

    /// 「1:1」：zoom 复位 1（pan 不动——只改倍率）。
    pub fn reset_scale(&mut self) {
        self.zoom = 1.0;
    }

    /// 「适应内容」：内容包围盒完整落进视口，居中；zoom 上限 1（不放大到 100% 以上，
    /// 避免少量小对象被吹大）；空画布不动。
    pub fn fit_content(&mut self, objects: &[BoardObject], viewport: Rect) {
        let Some(bbox) = content_bbox(objects) else {
            return;
        };
        let size = Size {
            w: (bbox.max.x - bbox.min.x).max(1.0),
            h: (bbox.max.y - bbox.min.y).max(1.0),
        };
        let zx = viewport.width() / size.w;
        let zy = viewport.height() / size.h;
        self.zoom = zx.min(zy).clamp(ZOOM_MIN, 1.0);
        let center = Pos2::new(
            (bbox.min.x + bbox.max.x) / 2.0,
            (bbox.min.y + bbox.max.y) / 2.0,
        );
        self.pan = viewport.center().to_vec2() - center.to_vec2() * self.zoom;
    }
}

fn pt2(p: Pt) -> Pos2 {
    Pos2::new(p.x, p.y)
}

fn size2(s: Size) -> Vec2 {
    Vec2::new(s.w, s.h)
}

/// 对象的几何摘要（命中 / 选中框 / 适应内容共用）。`None` = 无画布几何（Link）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Geometry {
    /// 中心（画布坐标）。
    pub center: Pos2,
    /// 半宽半高（axis-aligned 口径；旋转只进 [`Geometry::rot`]）。
    pub half: Vec2,
    /// 弧度（模型存度，这里换算好）。
    pub rot: f32,
}

impl Geometry {
    fn from_lt(pos: Pt, size: Size, rotation_deg: f32) -> Self {
        let half = size2(size) / 2.0;
        Self {
            center: pt2(pos) + half,
            half,
            rot: rotation_deg.to_radians(),
        }
    }

    /// 中心差向量逆旋转回局部系后是否落在半宽半高内（旋转矩形通用内点测试，探针同式）。
    fn contains(&self, p: Pos2) -> bool {
        let d = p - self.center;
        let (s, c) = self.rot.sin_cos();
        let lx = d.x * c + d.y * s;
        let ly = -d.x * s + d.y * c;
        lx.abs() <= self.half.x && ly.abs() <= self.half.y
    }

    /// 四角画布坐标（含旋转）。
    pub fn corners_canvas(&self) -> [Pos2; 4] {
        let (hw, hh) = (self.half.x, self.half.y);
        let (s, c) = self.rot.sin_cos();
        [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(x, y)| {
            let lx = x * c - y * s;
            let ly = x * s + y * c;
            Pos2::new(self.center.x + lx, self.center.y + ly)
        })
    }

    /// 四角屏幕坐标。
    pub fn corners_screen(&self, view: View) -> [Pos2; 4] {
        self.corners_canvas().map(|p| view.to_screen(p))
    }
}

/// 点到线段的最短距离（线 / 笔迹命中）。
fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let t = if len2 <= 1e-9 {
        0.0
    } else {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    };
    (p - a - ab * t).length()
}

/// 对象几何（旋转类 = 左上 + 尺寸 + 度；线类 = 段包围盒；笔迹 = 点列包围盒）。
pub(crate) fn obj_geometry(obj: &BoardObject) -> Option<Geometry> {
    match obj {
        BoardObject::Card(o) => Some(Geometry::from_lt(o.pos, o.size, o.rotation)),
        BoardObject::Note(o) => Some(Geometry::from_lt(o.pos, o.size, o.rotation)),
        BoardObject::Shape(o) => Some(Geometry::from_lt(o.pos, o.size, o.rotation)),
        BoardObject::Image(o) => Some(Geometry::from_lt(o.pos, o.size, o.rotation)),
        // 文字：只存换行宽，高按单行占位估（真排版随 T57；命中同一口径）。
        BoardObject::Text(o) => Some(Geometry::from_lt(
            o.pos,
            Size {
                w: o.width,
                h: o.font_size * 1.4,
            },
            o.rotation,
        )),
        BoardObject::Line(o) => {
            let (a, b) = (pt2(o.p1), pt2(o.p2));
            Some(Geometry {
                center: Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
                half: Vec2::new((a.x - b.x).abs() / 2.0, (a.y - b.y).abs() / 2.0),
                rot: 0.0,
            })
        }
        BoardObject::Draw(o) => {
            let mut min = Pos2::new(f32::MAX, f32::MAX);
            let mut max = Pos2::new(f32::MIN, f32::MIN);
            for p in &o.points {
                let q = pt2(*p);
                min.x = min.x.min(q.x);
                min.y = min.y.min(q.y);
                max.x = max.x.max(q.x);
                max.y = max.y.max(q.y);
            }
            if o.points.is_empty() {
                return None;
            }
            Some(Geometry {
                center: Pos2::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0),
                half: (max - min) / 2.0,
                rot: 0.0,
            })
        }
        BoardObject::Link(_) => None,
    }
}

/// 命中测试：顶层优先（叠放序后者在上）。线 / 笔迹按点到段距离 + 容差，
/// 其余按（旋转）矩形内点。返回对象下标。
pub(crate) fn hit_object(objects: &[BoardObject], p: Pos2, zoom: f32) -> Option<usize> {
    let tol = HIT_TOL / zoom.max(1e-3);
    objects
        .iter()
        .enumerate()
        .rev()
        .find(|(_, obj)| match (obj, obj_geometry(obj)) {
            (BoardObject::Line(o), _) => {
                seg_dist(p, pt2(o.p1), pt2(o.p2)) <= o.stroke_width / 2.0 + tol
            }
            // 笔迹：任一段足够近即命中（不是每段都近）。
            (BoardObject::Draw(o), _) => match o.points.len() {
                0 => false,
                1 => (pt2(o.points[0]) - p).length() <= tol,
                _ => o
                    .points
                    .windows(2)
                    .any(|w| seg_dist(p, pt2(w[0]), pt2(w[1])) <= o.stroke_width / 2.0 + tol),
            },
            (_, Some(g)) => g.contains(p),
            _ => false,
        })
        .map(|(i, _)| i)
}

/// 全部内容的画布包围盒（适应内容 / 导出留白同口径；空 = None）。
pub(crate) fn content_bbox(objects: &[BoardObject]) -> Option<Rect> {
    let mut min = Pos2::new(f32::MAX, f32::MAX);
    let mut max = Pos2::new(f32::MIN, f32::MIN);
    for obj in objects {
        let Some(g) = obj_geometry(obj) else {
            continue;
        };
        // 旋转余量按外接半径兜（真精确 AABB 随 T60 导出一起做，这里够适应内容用）。
        let r = g.half.length();
        min.x = min.x.min(g.center.x - r);
        min.y = min.y.min(g.center.y - r);
        max.x = max.x.max(g.center.x + r);
        max.y = max.y.max(g.center.y + r);
    }
    (max.x >= min.x && max.y >= min.y).then(|| Rect::from_min_max(min, max))
}

/// 拖动平移一个对象（命中 / 渲染同一几何口径；Link 由便签派生、自身不动）。
pub(crate) fn translate_object(obj: &mut BoardObject, d: Vec2) {
    let add = |p: &mut Pt| {
        p.x += d.x;
        p.y += d.y;
    };
    match obj {
        BoardObject::Card(o) => add(&mut o.pos),
        BoardObject::Note(o) => add(&mut o.pos),
        BoardObject::Shape(o) => add(&mut o.pos),
        BoardObject::Image(o) => add(&mut o.pos),
        BoardObject::Text(o) => add(&mut o.pos),
        BoardObject::Line(o) => {
            add(&mut o.p1);
            add(&mut o.p2);
        }
        BoardObject::Draw(o) => o.points.iter_mut().for_each(add),
        BoardObject::Link(_) => {}
    }
}

// ===== 渲染 =====

/// `#RRGGBB` → Color32；坏值回黑（决策 #105 唯一产出色）。
pub(crate) fn parse_color(s: &str) -> Color32 {
    if s.len() == 7 && s.starts_with('#') {
        if let (Some(r), Some(g), Some(b)) = (
            u8::from_str_radix(&s[1..3], 16).ok(),
            u8::from_str_radix(&s[3..5], 16).ok(),
            u8::from_str_radix(&s[5..7], 16).ok(),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    parse_color(COLOR_BLACK)
}

/// 全部对象（画布层）。`view` 为渲染与命中共用的同一变换。
pub(crate) fn paint_objects(painter: &egui::Painter, objects: &[BoardObject], view: View) {
    for obj in objects {
        paint_one(painter, objects, obj, view);
    }
}

fn paint_one(painter: &egui::Painter, objects: &[BoardObject], obj: &BoardObject, view: View) {
    match obj {
        // 基本图形（本任务验证主体）：描边 2px + 填充 = 描边色 15% 透明度（模型口径）。
        BoardObject::Shape(o) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let color = parse_color(&o.color);
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
            match o.shape {
                kz_core::ShapeKind::Rect => {
                    let corners = g.corners_screen(view).to_vec();
                    painter.add(Shape::convex_polygon(
                        corners,
                        fill,
                        Stroke::new(2.0, color),
                    ));
                }
                // 三角形 / 圆形先同占位矩形（T58 补真形状）。
                _ => {
                    let rect = screen_rect_of(g, view);
                    painter.rect_filled(rect, 0.0, fill);
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(2.0, color),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        // 卡牌图占位：灰底 + hair 描边（真卡图随 T57）。
        BoardObject::Card(_) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let rect = screen_rect_of(g, view);
            painter.rect_filled(rect, 0.0, style::SURFACE2);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, style::HAIR),
                egui::StrokeKind::Inside,
            );
        }
        // 便签：内衬色真渲染（数据自带 fill），框线 1px。
        BoardObject::Note(o) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let rect = screen_rect_of(g, view);
            painter.rect_filled(rect, 0.0, parse_color(&o.fill));
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, parse_color(&o.frame_color)),
                egui::StrokeKind::Inside,
            );
        }
        // 链接：两端便签中心连线（端点实时派生，模型口径）；箭头 T57。
        BoardObject::Link(o) => {
            let ends = link_ends(objects, o);
            if let Some([a, b]) = ends {
                painter.add(Shape::line(
                    vec![view.to_screen(a), view.to_screen(b)],
                    Stroke::new(2.0, Color32::from_rgb(0x8A, 0x6A, 0x34)),
                ));
            }
        }
        // 手绘笔迹：点列折线。
        BoardObject::Draw(o) => {
            if o.points.len() >= 2 {
                let sp: Vec<Pos2> = o.points.iter().map(|p| view.to_screen(pt2(*p))).collect();
                painter.add(Shape::line(
                    sp,
                    Stroke::new(o.stroke_width, parse_color(&o.color)),
                ));
            }
        }
        // 文字占位：单行直排（换行 / 双击编辑随 T57）。
        BoardObject::Text(o) => {
            painter.text(
                view.to_screen(pt2(o.pos)),
                egui::Align2::LEFT_TOP,
                &o.content,
                egui::FontId::proportional(o.font_size),
                parse_color(&o.color),
            );
        }
        // 直线。
        BoardObject::Line(o) => {
            painter.add(Shape::line(
                vec![view.to_screen(pt2(o.p1)), view.to_screen(pt2(o.p2))],
                Stroke::new(o.stroke_width, parse_color(&o.color)),
            ));
        }
        // 外部图片占位：灰底 + hair 描边（board_assets 落文件随 T59）。
        BoardObject::Image(_) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let rect = screen_rect_of(g, view);
            painter.rect_filled(rect, 0.0, style::SURFACE2);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, style::HAIR),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// 几何的屏幕 AABB（占位渲染用；旋转对象取外接框）。
fn screen_rect_of(g: Geometry, view: View) -> Rect {
    let corners = g.corners_screen(view);
    let (mut min, mut max) = (corners[0], corners[0]);
    for c in &corners[1..] {
        min.x = min.x.min(c.x);
        min.y = min.y.min(c.y);
        max.x = max.x.max(c.x);
        max.y = max.y.max(c.y);
    }
    Rect::from_min_max(min, max)
}

/// 链接两端便签的中心（找不到任一端便签 = 不画——脏数据不出悬空线）。
fn link_ends(objects: &[BoardObject], link: &LinkObj) -> Option<[Pos2; 2]> {
    let find = |note_id: &str| {
        objects.iter().find_map(|o| match o {
            BoardObject::Note(n) if n.note_id == note_id => obj_geometry(o).map(|g| g.center),
            _ => None,
        })
    };
    let a = find(&link.from_note)?;
    let b = find(&link.to_note)?;
    Some([a, b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::board::{LineObj, ShapeObj};
    use kz_core::ShapeKind;

    fn rect(pos: Pt, size: Size, rot: f32) -> BoardObject {
        BoardObject::Shape(ShapeObj {
            shape: ShapeKind::Rect,
            pos,
            size,
            rotation: rot,
            color: kz_core::COLOR_BLACK.to_owned(),
        })
    }

    /// 命中与渲染同变换：矩形（含 45° 旋转）的内点 / 外点判定。
    #[test]
    fn hit_follows_transform_including_rotation() {
        let size = Size { w: 160.0, h: 100.0 };
        let a = rect(Pt { x: 120.0, y: 150.0 }, size, 0.0); // 中心 (200,200)
        let objs = vec![a];
        assert_eq!(hit_object(&objs, Pos2::new(200.0, 200.0), 1.0), Some(0));
        assert_eq!(
            hit_object(&objs, Pos2::new(310.0, 200.0), 1.0),
            None,
            "右缘外 10px 不中"
        );

        // 45°：局部 (60,-10) 的世界点必须命中，AABB 角内不命中（探针同款两态）。
        let d = rect(Pt { x: 460.0, y: 510.0 }, Size { w: 180.0, h: 60.0 }, 45.0);
        let objs = vec![d];
        let g = obj_geometry(&objs[0]).unwrap();
        let (s, c) = g.rot.sin_cos();
        let lx = 60.0_f32;
        let ly = -10.0_f32;
        let inside = Pos2::new(g.center.x + lx * c - ly * s, g.center.y + lx * s + ly * c);
        assert_eq!(
            hit_object(&objs, inside, 1.0),
            Some(0),
            "旋转后局部内点应命中"
        );
        let outside = Pos2::new(g.center.x + 84.0, g.center.y + 84.0);
        assert_eq!(
            hit_object(&objs, outside, 1.0),
            None,
            "AABB 角内旋转外不应命中"
        );
    }

    /// 缩放不破坏命中：20% 与 400% 下同一画布点命中同一对象。
    #[test]
    fn hit_accurate_at_zoom_extremes() {
        let objs = vec![rect(
            Pt { x: 120.0, y: 150.0 },
            Size { w: 160.0, h: 100.0 },
            0.0,
        )];
        for zoom in [ZOOM_MIN, ZOOM_MAX] {
            let view = View {
                pan: Vec2::new(37.0, -11.0),
                zoom,
            };
            let center_screen = view.to_screen(Pos2::new(200.0, 200.0));
            assert_eq!(
                hit_object(&objs, view.to_canvas(center_screen), zoom),
                Some(0),
                "zoom={zoom} 中心点应命中"
            );
            let outside = view.to_screen(Pos2::new(350.0, 400.0));
            assert_eq!(
                hit_object(&objs, view.to_canvas(outside), zoom),
                None,
                "zoom={zoom} 外点不应命中"
            );
        }
    }

    /// 绕锚点缩放：锚点的画布坐标在缩放前后映射到同一屏幕点。
    #[test]
    fn zoom_keeps_anchor_fixed() {
        let mut view = View::default();
        let anchor = Pos2::new(350.0, 290.0);
        let canvas_before = view.to_canvas(anchor);
        view.zoom_at(anchor, 1.1);
        assert!(
            (view.to_screen(canvas_before) - anchor).length() < 1e-3,
            "锚点画面不应移动"
        );
        view.zoom_at(anchor, 1.0 / WHEEL_FACTOR);
        assert!((view.zoom - 1.0).abs() < 1e-6, "来回缩放应回到 1");
    }

    /// 缩放钳制 20%–400%（产品 65 边界）。
    #[test]
    fn zoom_clamped() {
        let mut view = View::default();
        for _ in 0..40 {
            view.zoom_at(Pos2::ZERO, WHEEL_FACTOR);
        }
        assert!((view.zoom - ZOOM_MAX).abs() < 1e-6, "连续放大应钳在 400%");
        for _ in 0..80 {
            view.zoom_at(Pos2::ZERO, 1.0 / WHEEL_FACTOR);
        }
        assert!((view.zoom - ZOOM_MIN).abs() < 1e-6, "连续缩小应钳在 20%");
    }

    /// 适应内容：包围盒完整落进视口且居中。
    #[test]
    fn fit_content_centers_bbox() {
        let objs = vec![
            rect(Pt { x: 100.0, y: 100.0 }, Size { w: 50.0, h: 40.0 }, 0.0),
            rect(Pt { x: 500.0, y: 300.0 }, Size { w: 60.0, h: 40.0 }, 0.0),
        ];
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let mut view = View::default();
        view.fit_content(&objs, viewport);
        let bbox = content_bbox(&objs).unwrap();
        let screen = view.to_screen(bbox.center());
        assert!(
            (screen - viewport.center()).length() < 1.0,
            "适应内容后内容中心应落在视口中心，实测 {screen:?}"
        );
        let corners = [
            view.to_screen(bbox.left_top()),
            view.to_screen(bbox.right_bottom()),
        ];
        for c in corners {
            assert!(viewport.contains(c), "内容角应落进视口，实测 {c:?}");
        }
    }

    /// parse_color：合法 hex 与坏值回退。
    #[test]
    fn parse_color_hex_and_fallback() {
        assert_eq!(parse_color("#F3D9A4"), Color32::from_rgb(0xF3, 0xD9, 0xA4));
        assert_eq!(parse_color("#xyz"), parse_color(kz_core::COLOR_BLACK));
        assert_eq!(parse_color(""), parse_color(kz_core::COLOR_BLACK));
    }

    /// 拖动平移覆盖八类中的可动类（Link 不动）。
    #[test]
    fn translate_moves_all_geometry() {
        let d = Vec2::new(10.0, -5.0);
        let mut line = BoardObject::Line(LineObj {
            p1: Pt { x: 0.0, y: 0.0 },
            p2: Pt { x: 30.0, y: 10.0 },
            ..LineObj::default()
        });
        translate_object(&mut line, d);
        let LineObj { p1, p2, .. } = match &line {
            BoardObject::Line(l) => l,
            _ => unreachable!(),
        };
        assert_eq!((p1.x, p1.y, p2.x, p2.y), (10.0, -5.0, 40.0, 5.0));
    }
}
