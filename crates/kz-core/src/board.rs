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
}
