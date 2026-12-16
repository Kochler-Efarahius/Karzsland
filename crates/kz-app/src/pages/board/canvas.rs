//! 画布（T55 步骤 1–2）：`View{pan,zoom}` 双向变换（T53 探针原样口径）、对象几何 /
//! 命中测试、对象渲染。渲染与命中走**同一变换**——20%–400% 下点选仍准的验收线
//! 由这一致性保证（探针已证，页面级测试再锁）。
//!
//! 几何口径（T54 模型）：矩形类对象 `pos` = 包围盒左上角，`rotation` = 度、绕对象
//! **中心**转（旧版 Fabric 语义）；Link 无独立几何（端点由两端便签中心派生）。
//! T57 真渲染：卡牌 = kz-media 多卡纹理池（grid_texture 语义——full_texture 是单槽
//! 逐出，多对象互逐恒灰底）+ 旋转 mesh（首页卡牌墙 wall_tile 同式）；便签 = 内衬
//! 填充 + 框线（链接工具下全线 #D8B45E 高亮 = 旧版 setTool("link")）+ 标题（首行
//! 粗，B5 / 样机 09）+ 正文；链接 = 细虚线曲线（B6，端点实时派生），链接视图开 =
//! 加粗虚线流动（M-15 全程序唯一循环动效）+ 箭头，关 = 淡色垫底（旧版 sendToBack
//! 同效、淡色 0.25 同值）。

use egui::emath::Rot2;
use egui::{Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

use kz_core::board::{LinkObj, Pt, Size};
use kz_core::{BoardObject, OfficialData, COLOR_BLACK};

use kz_media::CardMedia;

use crate::style;

/// 缩放下限（T53 探针口径 20%）。
pub(crate) const ZOOM_MIN: f32 = 0.2;
/// 缩放上限（400%）。
pub(crate) const ZOOM_MAX: f32 = 4.0;
/// 每个滚轮事件的缩放倍率（合成事件口径；实机感受随收口批实机补测可调）。
pub(crate) const WHEEL_FACTOR: f32 = 1.1;
/// 线 / 笔迹类命中的画布容差（px，随 zoom 换算到屏幕恒 ≈4px 手指容差）。
const HIT_TOL: f32 = 4.0;

/// 链接线色（旧版固定 #8A6A34，从不参与着色 → 样式归渲染层，T54 模型口径）。
const LINK_COLOR: Color32 = Color32::from_rgb(0x8A, 0x6A, 0x34);
/// 链接工具下便签高亮框色（旧版 setTool("link")：stroke #D8B45E 宽 3；T59 拖入
/// 悬停预览同语言复用）。
pub(crate) const LINK_NOTE_HIGHLIGHT: Color32 = Color32::from_rgb(0xD8, 0xB4, 0x5E);
/// 链接视图关 = 淡色垫底：旧版 opacity 0.25 / 线宽 1.5（applyLinkView 同值）。
const LINK_FADE: f32 = 0.25;
/// 链接视图关时箭头透明度（旧版 0.2）。
const LINK_FADE_ARROW: f32 = 0.2;
/// 链接虚线口径（旧版 strokeDashArray [8,4]，画布单位随 zoom 缩放）。
const DASH_LEN: f32 = 8.0;
const DASH_GAP: f32 = 4.0;
/// 虚线流速：旧版每 90ms 推进 1 画布 px（applyLinkView setInterval）。
const DASH_SPEED: f64 = 1000.0 / 90.0;
/// 链接曲线的垂向弯度（B6「细虚线曲线」= 二次贝塞尔，垂向偏移 = 距离 × 此比例；
/// 旧版实现是直线，样机 09 / 设计对照 B6 画曲线——视觉口径取样机）。
const LINK_BEND: f32 = 0.12;
/// 链接箭头几何（旧版 makeArrow：三角 14×16，尖端超出端点 10px）。
const ARROW_OUT: f32 = 10.0;
const ARROW_HALF_W: f32 = 7.0;
/// 链接视图开 = 其它内容变淡的层数值（产品 68；旧版无此效果无参照值——取与链接
/// 淡色同档的 0.35，链接满色浮顶层足够突出）。
pub(crate) const LINK_VIEW_CONTENT_ALPHA: f32 = 0.35;
/// 旋转柄离选中对象顶边中点的屏幕距离（旧版 Fabric mtr 控件 ~24px 同量级）。
pub(crate) const ROTATE_HANDLE_OFF: f32 = 24.0;
/// 旋转柄命中半径（屏幕 px）。
pub(crate) const ROTATE_HANDLE_HIT: f32 = 8.0;
/// 角柄（四角缩放）命中半径（屏幕 px；角标方块 + 手指容差）。
pub(crate) const CORNER_HANDLE_HIT: f32 = 9.0;

/// 外部图片路径解析上下文（T59；定义在 [`super::export`]，渲染 / 导出共用）：
/// 图片目录根 + 当前板 id + sha256 → 扩展名缓存（BoardPage 载入板时扫目录建
/// 缓存，导入时增量补——渲染不查库不读目录）。
pub(crate) use super::export::ImagePaths;

/// 渲染上下文（T57）：纹理池 / 官方数据（卡图 rel）/ 链接视图态 / 虚线相位 /
/// 链接工具态（便签高亮 + 起点光晕）。命中不消费它——命中走纯几何。
pub(crate) struct PaintOpts<'a> {
    pub media: Option<&'a mut CardMedia>,
    pub data: &'a OfficialData,
    /// 链接视图开关（开 = 加粗虚线流动 + 箭头满色；关 = 淡色）。
    pub link_view: bool,
    /// 虚线相位（画布 px；M-15 流动 = 随时间推进，[`link_dash_phase`]）。
    pub dash_phase: f32,
    /// 当前是否链接工具（便签全线高亮 = 旧版 setTool("link")）。
    pub link_tool: bool,
    /// 链接起点便签 note_id（旧版 linkStart 光晕）。
    pub link_start: Option<String>,
    /// 外部图片上下文（T59；None = 无库环境：图片对象走灰块占位）。
    pub images: Option<ImagePaths<'a>>,
}

impl<'a> PaintOpts<'a> {
    pub(crate) fn new(media: Option<&'a mut CardMedia>, data: &'a OfficialData) -> PaintOpts<'a> {
        PaintOpts {
            media,
            data,
            link_view: false,
            dash_phase: 0.0,
            link_tool: false,
            link_start: None,
            images: None,
        }
    }
}

/// M-15 虚线相位：纯时间函数（旧版 strokeDashOffset 每 90ms −1 画布 px）。
/// 周期 = 虚线节长 12px；静止零状态、随钟推进，测试直接断言相位差。
pub(crate) fn link_dash_phase(t: f64) -> f32 {
    ((t * DASH_SPEED) % (DASH_LEN + DASH_GAP) as f64) as f32
}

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

    /// 旋转外接的画布 AABB（橡皮命中口径 = 旧版 `getBoundingRect(true,true)`：
    /// 含旋转的轴对齐包围盒，T58）。pub(crate) = 框选相交结算（R1-③）同用。
    pub(crate) fn aabb_canvas(&self) -> Rect {
        let cs = self.corners_canvas();
        let (mut min, mut max) = (cs[0], cs[0]);
        for c in &cs[1..] {
            min.x = min.x.min(c.x);
            min.y = min.y.min(c.y);
            max.x = max.x.max(c.x);
            max.y = max.y.max(c.y);
        }
        Rect::from_min_max(min, max)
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

/// 橡皮命中（产品 69 / T58）：**只对四类可擦对象**（笔迹 / 文字 / 直线 / 图形；
/// 便签、卡牌、图片、链接不受影响），命中口径 = 旧版 `eraseAt`——对象画布 AABB
/// 的最近点距离 ≤ 半径（对象级删除，不截断笔迹）。返回升序下标。
pub(crate) fn eraser_hits(objects: &[BoardObject], p: Pos2, radius: f32) -> Vec<usize> {
    objects
        .iter()
        .enumerate()
        .filter(|(_, obj)| {
            matches!(
                obj,
                BoardObject::Draw(_)
                    | BoardObject::Text(_)
                    | BoardObject::Line(_)
                    | BoardObject::Shape(_)
            )
        })
        .filter(|(_, obj)| {
            obj_geometry(obj).is_some_and(|g| {
                let r = g.aabb_canvas();
                let q = Pos2::new(
                    p.x.clamp(r.left(), r.right()),
                    p.y.clamp(r.top(), r.bottom()),
                );
                (q - p).length() <= radius
            })
        })
        .map(|(i, _)| i)
        .collect()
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

/// 全部对象（画布层，**不含链接**——链接的垫底 / 顶层由 [`paint_links`] 按
/// 链接视图态单独一层画，旧版 sendToBack / bringToFront 同效）。`view` 为渲染
/// 与命中共用的同一变换。
pub(crate) fn paint_objects(
    painter: &egui::Painter,
    objects: &[BoardObject],
    view: View,
    opts: &mut PaintOpts<'_>,
) {
    for obj in objects {
        if matches!(obj, BoardObject::Link(_)) {
            continue;
        }
        paint_one(painter, obj, view, opts);
    }
}

/// 单个图形对象（T58；已入板对象与拖出中的预览共用）：描边 2px + 填充 = 描边色
/// 15% 透明度（模型口径 = 旧版 `hexToRgba(color, 0.15)`）。三角形 = 旧版 Fabric
/// `Triangle` 等腰形态（顶边中点 + 底两角）；圆形 = 包围盒内切（旧版 radius×2）。
pub(crate) fn paint_shape_obj(painter: &egui::Painter, o: &kz_core::board::ShapeObj, view: View) {
    let g = Geometry::from_lt(o.pos, o.size, o.rotation);
    if g.half.x <= 0.0 || g.half.y <= 0.0 {
        return;
    }
    let color = parse_color(&o.color);
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
    match o.shape {
        kz_core::ShapeKind::Rect => {
            painter.add(Shape::convex_polygon(
                g.corners_screen(view).to_vec(),
                fill,
                Stroke::new(2.0, color),
            ));
        }
        kz_core::ShapeKind::Triangle => {
            // 顶点（上边中点）与底两角，随旋转落位。
            let c = view.to_screen(g.center);
            let (hw, hh) = (g.half.x * view.zoom, g.half.y * view.zoom);
            let (s, co) = g.rot.sin_cos();
            let rot = |lx: f32, ly: f32| Pos2::new(c.x + lx * co - ly * s, c.y + lx * s + ly * co);
            painter.add(Shape::convex_polygon(
                vec![rot(0.0, -hh), rot(hw, hh), rot(-hw, hh)],
                fill,
                Stroke::new(2.0, color),
            ));
        }
        kz_core::ShapeKind::Circle => {
            // 旧版圆存 radius×2 正方形包围盒 → 半径 = half.x（= half.y）。
            painter.circle(
                view.to_screen(g.center),
                g.half.x * view.zoom,
                fill,
                Stroke::new(2.0, color),
            );
        }
    }
}

fn paint_one(painter: &egui::Painter, obj: &BoardObject, view: View, opts: &mut PaintOpts<'_>) {
    match obj {
        // 基本图形：矩形 / 三角形 / 圆形（T58 真形状，见 paint_shape_obj）。
        BoardObject::Shape(o) => paint_shape_obj(painter, o, view),
        // 卡牌图（T57）：多卡纹理池（grid_texture 语义）+ 旋转 mesh（首页卡牌墙
        // wall_tile 同式——纹理未就绪 = 旋转灰块，布局可见、快照确定性口径）。
        BoardObject::Card(o) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let tex = opts.media.as_deref_mut().and_then(|m| {
                let rel = opts
                    .data
                    .card(&o.card_id)
                    .map_or("", |c| c.image_rel.as_str());
                m.grid_texture(&o.card_id, rel).cloned()
            });
            paint_rotated_quad(
                painter,
                tex.as_ref(),
                view.to_screen(g.center),
                o.size.w * view.zoom,
                o.size.h * view.zoom,
                Rot2::from_angle(g.rot),
                style::SURFACE2,
            );
            // 着色描边（旧版 setDrawColor 对 card 生效；默认 None 不描边）。
            if let Some(stroke) = &o.color {
                painter.add(Shape::line(
                    g.corners_screen(view).to_vec(),
                    Stroke::new(2.0, parse_color(stroke)),
                ));
            }
        }
        // 便签（T57 / B5）：内衬填充 + 框线（旧版组 rect strokeWidth 2；链接工具下
        // 全部便签框线换 #D8B45E 宽 3 = 旧版 setTool("link")，起点便签再加金色光晕
        // = 旧版 shadow rgba(216,180,94,.8) 的免模糊近似）。标题 = 内容首行粗体 +
        // 正文（B5 / 样机 09；旧版数据只有一段内容，首行粗是样机视觉口径）。
        BoardObject::Note(o) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let corners = g.corners_screen(view).to_vec();
            let is_start = opts.link_start.as_deref() == Some(o.note_id.as_str());
            if is_start {
                // 旧版 Fabric Shadow(color rgba(216,180,94,.8) blur 12) 的两级近似。
                painter.add(Shape::convex_polygon(
                    corners.clone(),
                    Color32::TRANSPARENT,
                    Stroke::new(8.0, LINK_NOTE_HIGHLIGHT.gamma_multiply(0.35)),
                ));
            }
            let frame = if opts.link_tool {
                LINK_NOTE_HIGHLIGHT
            } else {
                parse_color(&o.frame_color)
            };
            let frame_w = if opts.link_tool { 3.0 } else { 2.0 };
            painter.add(Shape::convex_polygon(
                corners.clone(),
                parse_color(&o.fill),
                Stroke::new(frame_w, frame),
            ));
            // 文本：首行标题（粗）+ 正文，内边距 10（旧版 Textbox left/top 10）、
            // 行宽 = 宽 −20（旧版 width: w−20），字号 14 随 zoom（旧版组内文本等比）。
            let zoom = view.zoom;
            let origin = view.to_screen(Pos2::new(o.pos.x + 10.0, o.pos.y + 10.0));
            let wrap_w = ((o.size.w - 20.0) * zoom).max(20.0);
            let ink = Color32::from_rgb(0x1B, 0x1D, 0x19);
            let (title, body) = match o.content.split_once('\n') {
                Some((t, b)) => (t, Some(b)),
                None => (o.content.as_str(), None),
            };
            let title_g = painter.layout(
                title.to_owned(),
                FontId::new(14.0 * zoom, egui::FontFamily::Name(style::MEDIUM.into())),
                ink,
                wrap_w,
            );
            painter.galley(origin, title_g.clone(), ink);
            if let Some(b) = body {
                let y = origin.y + title_g.rect.height().max(14.0 * zoom * 1.35);
                let body_g =
                    painter.layout(b.to_owned(), FontId::proportional(14.0 * zoom), ink, wrap_w);
                painter.galley(Pos2::new(origin.x, y), body_g, ink);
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
        // 外部图片（T59）：board_assets 文件纹理（icons 通道异步加载，就绪前 =
        // 旋转灰块，卡牌同口径）+ 4px 描边（旧版 addImageUrl：stroke #FFFFFF、
        // strokeWidth 4，着色可改色——色板 11 色值空间）。
        BoardObject::Image(o) => {
            let Some(g) = obj_geometry(obj) else {
                return;
            };
            let tex = match (&mut opts.media, &opts.images) {
                (Some(m), Some(im)) => im.exts.get(&o.sha256).and_then(|ext| {
                    let (root, board, sha) = (im.root, im.board_id, o.sha256.as_str());
                    let fname = format!("{sha}.{ext}");
                    let key = format!("boardimg:{board}:{sha}");
                    let path = root.join(board).join(fname);
                    m.icon_texture(&key, &path).cloned()
                }),
                _ => None,
            };
            paint_rotated_quad(
                painter,
                tex.as_ref(),
                view.to_screen(g.center),
                o.size.w * view.zoom,
                o.size.h * view.zoom,
                Rot2::from_angle(g.rot),
                style::SURFACE2,
            );
            if let Some(stroke) = &o.color {
                painter.add(Shape::line(
                    g.corners_screen(view).to_vec(),
                    Stroke::new(4.0, parse_color(stroke)),
                ));
            }
        }
        BoardObject::Link(_) => {}
    }
}

/// 旋转矩形贴图（wall_tile 同式）：纹理就绪 = 全图 UV mesh；未就绪 = 单色灰块
/// （no-media 环境恒走灰块——快照确定性，坑 #58 口径）。共享对角线 TL-BR。
fn paint_rotated_quad(
    painter: &egui::Painter,
    tex: Option<&egui::TextureHandle>,
    center: Pos2,
    w: f32,
    h: f32,
    rot: Rot2,
    fallback: Color32,
) {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let off = [
        rot * Vec2::new(-hw, -hh),
        rot * Vec2::new(hw, -hh),
        rot * Vec2::new(hw, hh),
        rot * Vec2::new(-hw, hh),
    ];
    let pos = |i: usize| Pos2::new(center.x + off[i].x, center.y + off[i].y);
    let mut m = match tex {
        Some(t) => {
            let mut m = egui::Mesh::with_texture(t.id());
            let uvs = [
                Pos2::ZERO,
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
            ];
            for (i, uv) in uvs.into_iter().enumerate() {
                m.vertices.push(egui::epaint::Vertex {
                    pos: pos(i),
                    uv,
                    color: Color32::WHITE,
                });
            }
            m
        }
        None => {
            let mut m = egui::Mesh::default();
            for i in 0..4 {
                m.colored_vertex(pos(i), fallback);
            }
            m
        }
    };
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(m);
}

/// 链接层（T57）：B6 细虚线曲线 + 箭头。端点 = 两端便签中心实时派生（模型口径，
/// 不存坐标）；链接视图开 = 宽 3 虚线流动满色 + 顶层（旧版 bringToFront），关 =
/// 宽 1.5 淡色 0.25（旧版同值）+ 垫底。两端便签缺失的脏数据不出悬空线（旧版
/// visible=false 同义）。
pub(crate) fn paint_links(
    painter: &egui::Painter,
    objects: &[BoardObject],
    view: View,
    opts: &PaintOpts<'_>,
) {
    for obj in objects {
        let BoardObject::Link(o) = obj else {
            continue;
        };
        let Some([a, b]) = link_ends(objects, o) else {
            continue;
        };
        let (width, fade, arrow_fade) = if opts.link_view {
            (3.0, 1.0, 1.0)
        } else {
            (1.5, LINK_FADE, LINK_FADE_ARROW)
        };
        let color = LINK_COLOR.gamma_multiply(fade);
        // 二次贝塞尔：控制点 = 中点沿垂向偏移（B6 曲线形态；固定左侧 = 确定性）。
        let d = b - a;
        let len = d.length().max(1.0);
        let ctrl = Pos2::new(
            (a.x + b.x) / 2.0 - d.y / len * len * LINK_BEND,
            (a.y + b.y) / 2.0 + d.x / len * len * LINK_BEND,
        );
        let n = 24;
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let p = Pos2::new(
                u * u * a.x + 2.0 * u * t * ctrl.x + t * t * b.x,
                u * u * a.y + 2.0 * u * t * ctrl.y + t * t * b.y,
            );
            pts.push(view.to_screen(p));
        }
        dashed_polyline(
            painter,
            &pts,
            width * view.zoom,
            color,
            DASH_LEN * view.zoom,
            DASH_GAP * view.zoom,
            opts.dash_phase * view.zoom,
        );
        // 箭头：to 端恒有；双向时 from 端也有（旧版 makeArrow：尖端超出端点 10px）。
        let dir_a = (pts[1] - pts[0]).normalized();
        let dir_b = (pts[pts.len() - 1] - pts[pts.len() - 2]).normalized();
        let ac = LINK_COLOR.gamma_multiply(arrow_fade);
        arrow(painter, pts[pts.len() - 1], dir_b, ac);
        if o.bidirectional {
            arrow(painter, pts[0], dir_a, ac);
        }
    }
}

/// 箭头（旧版 makeArrow 形态：尖端超出端点 [`ARROW_OUT`]，底宽 [`ARROW_HALF_W`]×2）。
fn arrow(painter: &egui::Painter, end: Pos2, dir: Vec2, color: Color32) {
    let tip = end + dir * ARROW_OUT;
    let perp = Vec2::new(-dir.y, dir.x);
    let base = end + dir * 2.0;
    painter.add(Shape::convex_polygon(
        vec![tip, base + perp * ARROW_HALF_W, base - perp * ARROW_HALF_W],
        color,
        Stroke::NONE,
    ));
}

/// 沿折线画虚线段（dash/gap/phase 单位 = 屏幕 px；M-15 流动 = phase 随时间推进，
/// 相位前移 = 虚线沿路径前移）。每段虚线 = 独立 2 点线。T59 拖入悬停预览共用。
pub(crate) fn dashed_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    width: f32,
    color: Color32,
    dash_len: f32,
    gap_len: f32,
    phase: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let period = (dash_len + gap_len).max(1.0);
    let mut dist = 0.0_f32;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = (b - a).length();
        if seg <= 1e-6 {
            continue;
        }
        let dir = (b - a) / seg;
        let mut t = 0.0_f32;
        while t < seg {
            let cycle = (dist + t - phase).rem_euclid(period);
            let run = if cycle < dash_len {
                let run = (dash_len - cycle).min(seg - t);
                painter.add(Shape::line(
                    vec![a + dir * t, a + dir * (t + run)],
                    Stroke::new(width, color),
                ));
                run
            } else {
                (period - cycle).min(seg - t)
            };
            // 浮点保护：cycle 舍入到周期边界时 run 可能为 0——零步进会死循环
            // （实测两个测试进程各烧 800s CPU），此处直接推进一小步跳出。
            if run <= 1e-6 {
                t += 1e-3;
                continue;
            }
            t += run;
        }
        dist += seg;
    }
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

/// 链接曲线控制点（画布坐标；[`paint_links`] 的贝塞尔同式：中点沿垂向偏移
/// `len × LINK_BEND`）。导出包围盒用（旧版 bbox 含链接线——曲线控制点一并入盒
/// 防截断）。两端便签缺失 = None。
pub(crate) fn link_curve_ctrl(objects: &[BoardObject], link: &LinkObj) -> Option<Pos2> {
    let [a, b] = link_ends(objects, link)?;
    let d = b - a;
    Some(Pos2::new(
        (a.x + b.x) / 2.0 - d.y * LINK_BEND,
        (a.y + b.y) / 2.0 + d.x * LINK_BEND,
    ))
}

/// 是否存在「两端便签都在」的可画链接（M-15 重绘请求的门：链接视图开着且真有
/// 链接在画 = 才请求，无链接开着不开循环——省电三原则）。
pub(crate) fn has_drawable_link(objects: &[BoardObject]) -> bool {
    objects.iter().any(|obj| match obj {
        BoardObject::Link(l) => link_ends(objects, l).is_some(),
        _ => false,
    })
}

/// 命中便签（链接工具点选口径：旧版链接工具下只有便签可点 evented=true）。
/// 顶层优先。返回 (下标, note_id)。
pub(crate) fn hit_note(objects: &[BoardObject], p: Pos2) -> Option<(usize, String)> {
    objects
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, obj)| match obj {
            BoardObject::Note(n) if obj_geometry(obj).is_some_and(|g| g.contains(p)) => {
                Some((i, n.note_id.clone()))
            }
            _ => None,
        })
}

/// 选中对象的旋转柄屏幕位置（顶边中点上方 [`ROTATE_HANDLE_OFF`] px，随旋转走）。
/// 旧版 = Fabric mtr 旋转控件。
pub(crate) fn rotate_handle_screen(g: &Geometry, view: View) -> Pos2 {
    let cs = g.corners_screen(view);
    let top_mid = Pos2::new((cs[0].x + cs[1].x) / 2.0, (cs[0].y + cs[1].y) / 2.0);
    Pos2::new(top_mid.x, top_mid.y - ROTATE_HANDLE_OFF)
}

/// 角标四角的符号（canvas 坐标系：0=TL 1=TR 2=BR 3=BL，与 [`Geometry::corners_canvas`]
/// 同序）；对角 = (i+2)%4，符号取反。
pub(crate) const CORNER_SIGNS: [(f32, f32); 4] =
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

/// 绕对象中心旋转的角柄缩放（旧版 Fabric 角柄口径：拖角 = 对角锚定、尺寸 = 指针
/// 到锚点的局部轴分量；`rot` = 按下时刻的旋转角，缩放不改旋转）。返回新 (pos, size)。
pub(crate) fn resized_pos_size(
    anchor: Pos2,
    anchor_sign: (f32, f32),
    rot_deg: f32,
    p: Pos2,
    min_side: f32,
) -> (Pt, Size) {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let d = p - anchor;
    // 指针差逆旋回局部轴：局部宽高 = |d| 在对象轴上的分量（各钳最小边）。
    let hw = ((d.x * c + d.y * s).abs()).max(min_side) / 2.0;
    let hh = ((-d.x * s + d.y * c).abs()).max(min_side) / 2.0;
    // 锚角固定：center' = anchor − R·(ax·hw, ay·hh)；pos = center' − (hw, hh)。
    let (ax, ay) = anchor_sign;
    let rx = ax * hw * c - ay * hh * s;
    let ry = ax * hw * s + ay * hh * c;
    let center = Pos2::new(anchor.x - rx, anchor.y - ry);
    (
        Pt {
            x: center.x - hw,
            y: center.y - hh,
        },
        Size {
            w: hw * 2.0,
            h: hh * 2.0,
        },
    )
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
