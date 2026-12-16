//! 测评白板数据模型（T54）。白板 = 八类对象的数组，整存整取 `boards.data_json`
//! （§9.2：链接存在 data_json 里，不单设表）。对象字段语义对齐旧版 Fabric 实现
//! （旧库 `backend/boards.py` + `frontend/js/pages/boards.js`，决策 #105「完全沿用
//! 旧版设计」）；顶层序列化格式按本模型走，不与旧版 JSON 字节级互通。
//!
//! 着色口径（决策 #105）：颜色字段保留 `#RRGGBB` 字符串值空间（= 旧版 11 色
//! DRAW_COLORS / 6 色便签内衬的同一表示），当前程序只产黑色 [`COLOR_BLACK`]；
//! 11 色色板的 UI 与逻辑不在本层（T56 才做）。

use serde::{Deserialize, Serialize};

/// data_json 顶层格式版本（≠ 库结构 `meta.schema_version`）。以后字段演进 +1 走迁移。
pub const DATA_VERSION: u32 = 1;

/// 当前唯一产出的着色值（旧版 DRAW_COLORS 末位「黑色」）。
pub const COLOR_BLACK: &str = "#1B1D19";

/// 画布坐标点（原点 = 画布左上，单位 = 画布逻辑像素，T53 探针同口径）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

/// 宽 × 高。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

/// 白板内容 = `boards.data_json` 的结构。`version` 必填（缺版本的数据一律拒绝，
/// 交给以后的迁移函数）；objects 缺省按空画布（旧版 `Array.isArray(data.objects)`
/// 判空同义）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardData {
    pub version: u32,
    /// 对象数组顺序 = 叠放次序（先 = 底层，后 = 顶层；旧版 Fabric `getObjects` 同义）。
    #[serde(default)]
    pub objects: Vec<BoardObject>,
}

impl Default for BoardData {
    fn default() -> Self {
        Self {
            version: DATA_VERSION,
            objects: Vec::new(),
        }
    }
}

/// 一块白板 = `boards` 表一行。title / sort_order / 时间戳落列（标签栏要显示与排序，
/// §9.2「只有跨聚合查询要用的字段才设列」）；内容 data_json 整存整取。
/// serde 供回收站快照（T61 接入）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub title: String,
    pub data: BoardData,
    /// 标签栏顺序（升序）。
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 八类画布对象（任务卡步骤 1），内部 tag `kind`（= 旧版 Fabric 对象的 `kind`
/// 扩展属性，JSON 形如 `{"kind":"note",...}`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum BoardObject {
    /// 卡牌图（旧版 kind="card"）。
    #[serde(rename = "card")]
    Card(CardObj),
    /// 便签（旧版 kind="note"）。
    #[serde(rename = "note")]
    Note(NoteObj),
    /// 便签间链接（旧版 kind="link"；端点 = 两端便签中心，渲染时重算）。
    #[serde(rename = "link")]
    Link(LinkObj),
    /// 手绘笔迹（旧版 kind="draw"）。
    #[serde(rename = "draw")]
    Draw(DrawObj),
    /// 文字（旧版 kind="text"）。
    #[serde(rename = "text")]
    Text(TextObj),
    /// 直线（旧版 kind="line"）。
    #[serde(rename = "line")]
    Line(LineObj),
    /// 基本图形（旧版 kind="shape"：矩形 / 三角形 / 圆形）。
    #[serde(rename = "shape")]
    Shape(ShapeObj),
    /// 外部图片（旧版 kind="image"；按内容 sha256 引用 board_assets，T59 落文件）。
    #[serde(rename = "image")]
    Image(ImageObj),
}

/// 卡牌对象。旧版 = Fabric 图片 `scaleToWidth(220)` + `cardId`，默认无描边；
/// 旋转为新增（M7 收口验收「4 张卡（含倾斜）」，T53 已验证旋转口径：度）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CardObj {
    /// 官方卡 id（data/ 只读区，卡图文件名 = 卡 id）。
    pub card_id: String,
    pub pos: Pt,
    /// 旧版落板宽 220；高默认按 1:1.4 卡面比例，实际落板按卡图实比重设。
    pub size: Size,
    /// 旋转角，单位 = 度（旧版 Fabric `angle`、T53 探针同单位）。
    pub rotation: f32,
    /// 着色描边（旧版 `setDrawColor` 对 card 生效的 stroke）；None = 不描边（导入默认）。
    pub color: Option<String>,
}

/// 便签对象。旧版 = Fabric Group（圆角矩形 + 文本框），字段 `noteId` / `color`
/// （内衬）/ `frameColor`（框线）/ 内容 / 宽高；字号 14 固定（渲染常量，不进数据）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteObj {
    /// 便签 id：链接的端点引用它（旧版 `noteId`，`uid("n")` 同职责）。
    pub note_id: String,
    /// 正文（旧版默认「便签」）。
    pub content: String,
    pub pos: Pt,
    /// 旧版默认 240×160，可调范围 120–600 × 90–500（钳制在 UI，T57 弹窗）。
    pub size: Size,
    /// 内衬色（旧版 NOTE_COLORS 6 选一，弹窗默认第 2 个 #F3D9A4）。
    pub fill: String,
    /// 框线色（旧版 `frameColor`，= 「着色」11 色空间；决策 #105 当前只产黑）。
    pub frame_color: String,
    pub rotation: f32,
}

impl Default for NoteObj {
    fn default() -> Self {
        Self {
            note_id: String::new(),
            content: "便签".to_owned(),
            pos: Pt::default(),
            size: Size { w: 240.0, h: 160.0 },
            fill: "#F3D9A4".to_owned(),
            frame_color: COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }
    }
}

/// 链接对象。旧版 = Fabric Line（`linkFrom` / `linkTo` / `bidirectional`，端点坐标
/// x1y1x2y2 存的是两端便签中心，且每次移动/载入都按便签实时重算 `updateLinks`）——
/// 新模型只存两端便签 id，端点由渲染派生（旧版运行时行为一致）。箭头是旧版的独立
/// `linkArrow` 渲染对象，不进数据。线色旧版固定 #8A6A34 且从不参与着色 → 样式归渲染层。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LinkObj {
    /// 起点便签（旧版 `linkFrom` = noteId）。
    pub from_note: String,
    /// 终点便签（旧版 `linkTo` = noteId）。
    pub to_note: String,
    /// 双向（旧版勾选框；true = 两端都画箭头）。
    pub bidirectional: bool,
}

/// 手绘笔迹。旧版 = PencilBrush 路径（宽 4，色 = 当前着色）；点列用画布绝对坐标
/// （T53 探针同口径：起点 = `to_canvas(按下点)`）。位置/尺寸由点列包围盒派生。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawObj {
    /// 点列（≥2 点成线；收笔不足 2 点由工具层丢弃，旧版同义）。
    pub points: Vec<Pt>,
    /// 线宽（旧版 PencilBrush 固定 4）。
    pub stroke_width: f32,
    pub color: String,
}

impl Default for DrawObj {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            stroke_width: 4.0,
            color: COLOR_BLACK.to_owned(),
        }
    }
}

/// 文字对象。旧版 = Fabric Textbox（默认文案「双击编辑文字」，宽 240，字号 18）；
/// 高度随内容换行自动变化（旧版 Textbox 行为）→ 只存宽，高由渲染派生。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextObj {
    pub content: String,
    pub pos: Pt,
    /// 换行宽度（旧版 240）。
    pub width: f32,
    pub font_size: f32,
    /// 字色（旧版 fill，默认 #1B1D19）。
    pub color: String,
    pub rotation: f32,
}

impl Default for TextObj {
    fn default() -> Self {
        Self {
            content: "双击编辑文字".to_owned(),
            pos: Pt::default(),
            width: 240.0,
            font_size: 18.0,
            color: COLOR_BLACK.to_owned(),
            rotation: 0.0,
        }
    }
}

/// 直线对象。旧版 = Fabric Line（拖出两点，宽 3，色 = 当前着色；<8px 视为误触丢弃，
/// 阈值在工具层）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LineObj {
    pub p1: Pt,
    pub p2: Pt,
    pub stroke_width: f32,
    pub color: String,
}

impl Default for LineObj {
    fn default() -> Self {
        Self {
            p1: Pt::default(),
            p2: Pt::default(),
            stroke_width: 3.0,
            color: COLOR_BLACK.to_owned(),
        }
    }
}

/// 基本图形种类（旧版图形面板三键 `data-shape`：矩形 / 三角形 / 圆形）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Rect,
    Triangle,
    Circle,
}

/// 基本图形。旧版 = 拖拽包围盒（left/top = 包围盒左上角，宽高 = 拖拽绝对值），
/// 描边 2px、填充 = 描边色 15% 透明度（`hexToRgba(color, 0.15)`，渲染派生不进数据）；
/// 圆 = 外接正方形（旧版 radius×2 同义，size.w = size.h）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeObj {
    pub shape: ShapeKind,
    /// 包围盒左上角（旧版 left/top = `min(起点, 当前)`）。
    pub pos: Pt,
    pub size: Size,
    pub rotation: f32,
    /// 描边色（填充按 15% 透明度派生）。
    pub color: String,
}

impl Default for ShapeObj {
    fn default() -> Self {
        Self {
            shape: ShapeKind::Rect,
            pos: Pt::default(),
            size: Size::default(),
            rotation: 0.0,
            color: COLOR_BLACK.to_owned(),
        }
    }
}

/// 外部图片。旧版 = Fabric 图片（`assetId` 引用 board_assets，默认 4px 白描边，
/// 落板宽 ≤320 保比例）。新模型按内容 sha256 引用（board_assets.sha256，T59 落文件）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageObj {
    /// 图片内容 sha256（hex 小写；文件 = `用户数据_user/images/<boardId>/<sha256>.<ext>`）。
    pub sha256: String,
    pub pos: Pt,
    /// 落板尺寸（保原图比例，落板必按解码实比重设；默认 0 = 未落板占位）。
    pub size: Size,
    pub rotation: f32,
    /// 描边色（旧版默认白 #FFFFFF；「着色」可改，决策 #105 当前只产黑）。
    pub color: Option<String>,
}

impl Default for ImageObj {
    fn default() -> Self {
        Self {
            sha256: String::new(),
            pos: Pt::default(),
            size: Size::default(),
            rotation: 0.0,
            color: Some("#FFFFFF".to_owned()),
        }
    }
}

/// 对齐模式（T56r 对齐面板六键 = 旧版 `alignPanel` 的 `data-align`：
/// left / center / right / top / middle / bottom）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignMode {
    /// 左：各对象左缘对齐选中集包围盒左缘。
    Left,
    /// 中（横向）：各对象中心 x 对齐包围盒中心 x。
    HCenter,
    /// 右：各对象右缘对齐包围盒右缘。
    Right,
    /// 上：各对象顶缘对齐包围盒顶缘。
    Top,
    /// 中（纵向）：各对象中心 y 对齐包围盒中心 y。
    VCenter,
    /// 下：各对象底缘对齐包围盒底缘。
    Bottom,
}

/// 对象的画布 AABB =（min 角，max 角），含旋转外接（旋转对象用其轴对齐包围盒，
/// kz-app canvas.rs `Geometry::aabb_canvas` 同口径）；Link 无画布几何 = None。
fn object_aabb(obj: &BoardObject) -> Option<(Pt, Pt)> {
    let (pos, size, rot_deg) = match obj {
        BoardObject::Card(o) => (o.pos, o.size, o.rotation),
        BoardObject::Note(o) => (o.pos, o.size, o.rotation),
        BoardObject::Shape(o) => (o.pos, o.size, o.rotation),
        BoardObject::Image(o) => (o.pos, o.size, o.rotation),
        BoardObject::Text(o) => (
            o.pos,
            Size {
                w: o.width,
                h: o.font_size * 1.4,
            },
            o.rotation,
        ),
        BoardObject::Line(o) => {
            return Some((
                Pt {
                    x: o.p1.x.min(o.p2.x),
                    y: o.p1.y.min(o.p2.y),
                },
                Pt {
                    x: o.p1.x.max(o.p2.x),
                    y: o.p1.y.max(o.p2.y),
                },
            ));
        }
        BoardObject::Draw(o) => {
            let mut min = Pt {
                x: f32::MAX,
                y: f32::MAX,
            };
            let mut max = Pt {
                x: f32::MIN,
                y: f32::MIN,
            };
            for p in &o.points {
                min.x = min.x.min(p.x);
                min.y = min.y.min(p.y);
                max.x = max.x.max(p.x);
                max.y = max.y.max(p.y);
            }
            return Some((min, max));
        }
        BoardObject::Link(_) => return None,
    };
    let (s, c) = rot_deg.to_radians().sin_cos();
    let cx = pos.x + size.w / 2.0;
    let cy = pos.y + size.h / 2.0;
    let (hw, hh) = (size.w / 2.0, size.h / 2.0);
    // 四角（旋转绕中心，canvas.rs corners_canvas 同式）→ min/max。
    let mut min = Pt {
        x: f32::MAX,
        y: f32::MAX,
    };
    let mut max = Pt {
        x: f32::MIN,
        y: f32::MIN,
    };
    for (lx, ly) in [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)] {
        let x = cx + lx * c - ly * s;
        let y = cy + lx * s + ly * c;
        min.x = min.x.min(x);
        min.y = min.y.min(y);
        max.x = max.x.max(x);
        max.y = max.y.max(y);
    }
    Some((min, max))
}

/// 平移一个对象（对齐 = 整体位移：pos 系对象移 pos，直线移两端，笔迹移点列；
/// 旋转绕中心不变式下整体位移后几何关系不变）。
fn translate_object(obj: &mut BoardObject, dx: f32, dy: f32) {
    let shift = |p: &mut Pt| {
        p.x += dx;
        p.y += dy;
    };
    match obj {
        BoardObject::Card(o) => shift(&mut o.pos),
        BoardObject::Note(o) => shift(&mut o.pos),
        BoardObject::Shape(o) => shift(&mut o.pos),
        BoardObject::Image(o) => shift(&mut o.pos),
        BoardObject::Text(o) => shift(&mut o.pos),
        BoardObject::Line(o) => {
            shift(&mut o.p1);
            shift(&mut o.p2);
        }
        BoardObject::Draw(o) => {
            for p in &mut o.points {
                shift(p);
            }
        }
        BoardObject::Link(_) => {}
    }
}

/// 对齐选中集（T56r 对齐面板；旧版 align 面板同职责）：参照 = **选中集整体包围盒**
/// （各选中对象 AABB 的并集）——左 = 各对象左缘对齐包围盒左缘、中 = 各对象中心 x
/// 对齐包围盒中心 x、右同理；上 / 中 / 下为 y 向。返回**新对象数组**（不动传入）；
/// 空选 / 单选（包围盒 = 自身 AABB，位移为零）/ 无几何对象（Link）原样。
pub fn align_selection(
    objects: &[BoardObject],
    selected: &[usize],
    mode: AlignMode,
) -> Vec<BoardObject> {
    let mut out = objects.to_vec();
    // 选中集整体包围盒 = 各选中对象 AABB 的并集。
    let mut bbox: Option<(Pt, Pt)> = None;
    for &i in selected {
        let Some(aabb) = objects.get(i).and_then(object_aabb) else {
            continue;
        };
        bbox = Some(match bbox {
            None => aabb,
            Some((bmin, bmax)) => (
                Pt {
                    x: bmin.x.min(aabb.0.x),
                    y: bmin.y.min(aabb.0.y),
                },
                Pt {
                    x: bmax.x.max(aabb.1.x),
                    y: bmax.y.max(aabb.1.y),
                },
            ),
        });
    }
    let Some((bmin, bmax)) = bbox else {
        return out;
    };
    let bcx = (bmin.x + bmax.x) / 2.0;
    let bcy = (bmin.y + bmax.y) / 2.0;
    for &i in selected {
        let Some(obj) = out.get_mut(i) else {
            continue;
        };
        let Some((amin, amax)) = object_aabb(obj) else {
            continue;
        };
        let acx = (amin.x + amax.x) / 2.0;
        let acy = (amin.y + amax.y) / 2.0;
        let (dx, dy) = match mode {
            AlignMode::Left => (bmin.x - amin.x, 0.0),
            AlignMode::HCenter => (bcx - acx, 0.0),
            AlignMode::Right => (bmax.x - amax.x, 0.0),
            AlignMode::Top => (0.0, bmin.y - amin.y),
            AlignMode::VCenter => (0.0, bcy - acy),
            AlignMode::Bottom => (0.0, bmax.y - amax.y),
        };
        if dx != 0.0 || dy != 0.0 {
            translate_object(obj, dx, dy);
        }
    }
    out
}

/// 下一个默认标题「测评白板 N」：已有标题里同前缀最大 N + 1。旧版
/// `create_board` 规则为「测评白板 %d」递增（板数 +1）；这里按 kz-core 默认名
/// 惯例取最大号 +1——删板/改名后板数 +1 会重号，最大号 +1 不会。
pub fn next_default_title(existing: &[String]) -> String {
    const PREFIX: &str = "测评白板 ";
    let max = existing
        .iter()
        .filter_map(|n| n.strip_prefix(PREFIX))
        .filter_map(|tail| tail.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{PREFIX}{}", max + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一组覆盖八类、全带非默认值的对象。
    fn sample_objects() -> Vec<BoardObject> {
        vec![
            BoardObject::Card(CardObj {
                card_id: "K1".to_owned(),
                pos: Pt { x: 40.0, y: 40.0 },
                size: Size { w: 220.0, h: 308.0 },
                rotation: 15.0,
                color: Some(COLOR_BLACK.to_owned()),
            }),
            BoardObject::Note(NoteObj {
                note_id: "n_abc".to_owned(),
                content: "测评估注".to_owned(),
                pos: Pt { x: 300.0, y: 60.0 },
                size: Size { w: 240.0, h: 160.0 },
                fill: "#D9E6D3".to_owned(),
                frame_color: COLOR_BLACK.to_owned(),
                rotation: 0.0,
            }),
            BoardObject::Note(NoteObj {
                note_id: "n_def".to_owned(),
                ..NoteObj::default()
            }),
            BoardObject::Link(LinkObj {
                from_note: "n_abc".to_owned(),
                to_note: "n_def".to_owned(),
                bidirectional: true,
            }),
            BoardObject::Draw(DrawObj {
                points: vec![
                    Pt { x: 1.5, y: 2.5 },
                    Pt { x: 3.5, y: 4.5 },
                    Pt { x: 10.0, y: 0.25 },
                ],
                stroke_width: 4.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Text(TextObj {
                content: "结论：可构筑".to_owned(),
                pos: Pt { x: 20.0, y: 400.0 },
                width: 240.0,
                font_size: 18.0,
                color: COLOR_BLACK.to_owned(),
                rotation: -30.0,
            }),
            BoardObject::Line(LineObj {
                p1: Pt { x: 0.0, y: 0.0 },
                p2: Pt { x: 100.5, y: 60.25 },
                stroke_width: 3.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Shape(ShapeObj {
                shape: ShapeKind::Circle,
                pos: Pt { x: 500.0, y: 300.0 },
                size: Size { w: 80.0, h: 80.0 },
                rotation: 0.0,
                color: COLOR_BLACK.to_owned(),
            }),
            BoardObject::Image(ImageObj {
                sha256: "deadbeef".to_owned(),
                pos: Pt { x: 10.0, y: 10.0 },
                size: Size { w: 320.0, h: 240.0 },
                rotation: 45.0,
                color: Some("#FFFFFF".to_owned()),
            }),
        ]
    }

    /// 验收：序列化往返——八类对象全走一遍，逐字段无损。
    #[test]
    fn board_data_roundtrip_all_kinds() {
        let data = BoardData {
            version: DATA_VERSION,
            objects: sample_objects(),
        };
        let json = serde_json::to_string(&data).unwrap();
        let back: BoardData = serde_json::from_str(&json).unwrap();
        assert_eq!(back, data);

        // 内部 tag 形如 {"kind":"card",...}（= 旧版 Fabric 对象的 kind 属性）
        for kind in [
            "card", "note", "link", "draw", "text", "line", "shape", "image",
        ] {
            assert!(
                json.contains(&format!(r#""kind":"{kind}""#)),
                "序列化缺 tag kind={kind}"
            );
        }
    }

    /// objects 缺省 = 空画布（旧版 Array.isArray 判空同义）；version 缺失一律拒绝。
    #[test]
    fn board_data_defaults_and_strict_version() {
        let data: BoardData = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!(data, BoardData::default());
        assert!(serde_json::from_str::<BoardData>(r#"{"objects":[]}"#).is_err());
        assert!(serde_json::from_str::<BoardData>(r#"{"version":1,"objects":[]}"#).is_ok());
    }

    /// 默认标题「测评白板 N」：空库从 1 起；取最大号 +1；非默认标题不参与。
    #[test]
    fn next_default_title_max_plus_one() {
        assert_eq!(next_default_title(&[]), "测评白板 1");
        let one = vec!["测评白板 1".to_owned()];
        assert_eq!(next_default_title(&one), "测评白板 2");
        let gap = vec!["测评白板 1".to_owned(), "测评白板 3".to_owned()];
        assert_eq!(next_default_title(&gap), "测评白板 4");
        let mixed = vec!["欧靶 01".to_owned(), "测评白板x".to_owned()];
        assert_eq!(next_default_title(&mixed), "测评白板 1");
    }

    // ===== align_selection（T56r 对齐面板）=====

    fn rect_obj(x: f32, y: f32, w: f32, h: f32) -> BoardObject {
        BoardObject::Shape(ShapeObj {
            shape: ShapeKind::Rect,
            pos: Pt { x, y },
            size: Size { w, h },
            ..ShapeObj::default()
        })
    }

    fn shape_pos(obj: &BoardObject) -> (f32, f32, f32, f32) {
        match obj {
            BoardObject::Shape(s) => (s.pos.x, s.pos.y, s.size.w, s.size.h),
            _ => panic!("应为图形对象"),
        }
    }

    /// 三个不重叠矩形：A(0,0,100,50) B(300,200,80,40) C(600,500,60,30)。
    fn align_scene() -> Vec<BoardObject> {
        vec![
            rect_obj(0.0, 0.0, 100.0, 50.0),
            rect_obj(300.0, 200.0, 80.0, 40.0),
            rect_obj(600.0, 500.0, 60.0, 30.0),
        ]
    }

    /// 六模式几何断言（选中 [0,1,2]；参照 = 并集包围盒 (0,0)-(660,530)）。
    #[test]
    fn align_selection_six_modes() {
        let sel = [0usize, 1, 2];

        // 左：全部左缘 = 0；宽度不变、y 不动。
        let scene = align_scene();
        let out = align_selection(&scene, &sel, AlignMode::Left);
        for (i, obj) in out.iter().enumerate() {
            let (x, _y, w, _h) = shape_pos(obj);
            assert_eq!(x, 0.0, "左对齐后 x 应全等");
            assert_eq!(w, shape_pos(&scene[i]).2, "左对齐不应改宽");
        }
        let ys: Vec<f32> = out.iter().map(|o| shape_pos(o).1).collect();
        assert_eq!(ys, vec![0.0, 200.0, 500.0], "左对齐不动 y");

        // 右：全部右缘 = 660（x = 660 − w）。
        let out = align_selection(&align_scene(), &sel, AlignMode::Right);
        let xs: Vec<f32> = out
            .iter()
            .map(|o| shape_pos(o).0 + shape_pos(o).2)
            .collect();
        assert!(
            xs.iter().all(|&x| (x - 660.0).abs() < 1e-4),
            "右对齐后右缘应全等 660，实测 {xs:?}"
        );

        // 横中：全部中心 x = 330。
        let out = align_selection(&align_scene(), &sel, AlignMode::HCenter);
        let cxs: Vec<f32> = out
            .iter()
            .map(|o| shape_pos(o).0 + shape_pos(o).2 / 2.0)
            .collect();
        assert!(
            cxs.iter().all(|&c| (c - 330.0).abs() < 1e-4),
            "横中对齐后中心 x 应全等 330，实测 {cxs:?}"
        );

        // 上：全部顶缘 = 0，y 全等。
        let out = align_selection(&align_scene(), &sel, AlignMode::Top);
        let ys: Vec<f32> = out.iter().map(|o| shape_pos(o).1).collect();
        assert!(ys.iter().all(|&y| y.abs() < 1e-4), "上对齐后 y 应全等 0");

        // 下：全部底缘 = 530。
        let out = align_selection(&align_scene(), &sel, AlignMode::Bottom);
        let ys: Vec<f32> = out
            .iter()
            .map(|o| shape_pos(o).1 + shape_pos(o).3)
            .collect();
        assert!(
            ys.iter().all(|&y| (y - 530.0).abs() < 1e-4),
            "下对齐后底缘应全等 530，实测 {ys:?}"
        );

        // 纵中：全部中心 y = 265。
        let out = align_selection(&align_scene(), &sel, AlignMode::VCenter);
        let cys: Vec<f32> = out
            .iter()
            .map(|o| shape_pos(o).1 + shape_pos(o).3 / 2.0)
            .collect();
        assert!(
            cys.iter().all(|&c| (c - 265.0).abs() < 1e-4),
            "纵中对齐后中心 y 应全等 265，实测 {cys:?}"
        );
    }

    /// 旋转对象用其 AABB（45° 旋转的正方形 AABB = 对角外接，参照盒含它）。
    #[test]
    fn align_selection_uses_rotated_aabb() {
        let mut objs = align_scene();
        if let BoardObject::Shape(s) = &mut objs[2] {
            s.rotation = 45.0; // 60×30 @45° → AABB ≈ 63.6×63.6
        }
        let out = align_selection(&objs, &[0, 2], AlignMode::Left);
        // 对象 2 左缘（旋转 AABB 左缘）应贴 0：pos.x = 0 − (aabb_w/2 − w/2 − …)
        // 直接验：旋转 AABB 左缘 = 0。
        let (amin, amax) = object_aabb(&out[2]).expect("旋转对象应有 AABB");
        assert!(
            (amin.x - 0.0).abs() < 1e-3,
            "旋转对象左缘应对齐 0，实测 {}",
            amin.x
        );
        assert!((amax.x - amin.x - 63.64).abs() < 0.1, "AABB 宽 ≈ 63.64");
    }

    /// 空选 / 单选 / 越界下标 = 原样；直线 / 笔迹平移端点与点列。
    #[test]
    fn align_selection_edges_and_line_draw() {
        // 空选。
        let scene = align_scene();
        assert_eq!(align_selection(&scene, &[], AlignMode::Left), scene);
        // 单选：包围盒 = 自身 AABB，位移为零。
        let out = align_selection(&scene, &[1], AlignMode::Left);
        assert_eq!(out, scene, "单选左对齐应无位移");
        // 越界下标安全跳过。
        let out = align_selection(&scene, &[0, 99], AlignMode::Left);
        assert_eq!(shape_pos(&out[0]), shape_pos(&scene[0]));

        // 直线（AABB 左缘 100）+ 笔迹（左缘 150）：并集左缘 = 100 →
        // 左对齐 = 直线不动、笔迹整体移 −50。
        let objs = vec![
            BoardObject::Line(LineObj {
                p1: Pt { x: 100.0, y: 0.0 },
                p2: Pt { x: 200.0, y: 50.0 },
                ..LineObj::default()
            }),
            BoardObject::Draw(DrawObj {
                points: vec![Pt { x: 150.0, y: 0.0 }, Pt { x: 250.0, y: 30.0 }],
                ..DrawObj::default()
            }),
        ];
        let out = align_selection(&objs, &[0, 1], AlignMode::Left);
        match &out[0] {
            BoardObject::Line(l) => {
                assert!((l.p1.x - 100.0).abs() < 1e-4 && (l.p2.x - 200.0).abs() < 1e-4);
            }
            _ => panic!("应为直线"),
        }
        match &out[1] {
            BoardObject::Draw(d) => {
                assert!(
                    (d.points[0].x - 100.0).abs() < 1e-4 && (d.points[1].x - 200.0).abs() < 1e-4
                );
            }
            _ => panic!("应为笔迹"),
        }
        // Link（无几何）不参与：全 Link 选中 = 包围盒 None → 原样。
        let links = vec![BoardObject::Link(LinkObj::default())];
        assert_eq!(align_selection(&links, &[0], AlignMode::Left), links);
    }
}
