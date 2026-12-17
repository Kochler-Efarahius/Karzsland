//! 首页 = 三屏宣传画面（T22，决策 #56；对照基准 = 草图 v4
//! `用户数据_user/dev/home-sketch/` overview/s3-*）。
//!
//! **T22-② = 一二屏**：M-19 两段入场 + 截图轮播 + 顶栏反相；第一屏加 noth.in 式鼠标墨迹显影（2026-12-11 用户指示）。
//! **T22-③ = 三屏+页底**：今日一卡（随机可构筑官方卡）+ 文本行 + 分类词；页底
//! 三列按键（更多/功能/动态）+ 数据条；M-20 滚轮逐屏吸附（4 点）+ 分类词线性
//! 下滑；外链用户点击才开（`open_url` 通道，app.rs spawn——#21 不破）。
//!
//! 纪律（#56）：首页只出不进——无检索框、无进入大按钮；全局搜索走顶栏。
//! 第一屏特效（2026-12-11 用户指示，#61 定稿）：白底黑英文常驻；鼠标滑过留**纯黑
//! 硬边液体墨带**（0.15× 原尺度、快甩成丝、慢移成淤、1s 后向内消失）；白中文
//! 「卡兹大陆」置于所有层最底（白底隐形）；标题垂直位 = 屏高 0.618；滚离首屏轨迹重置。

use crate::widgets::pixel;
use egui::{Color32, Context, FontId, Painter, Pos2, Rect, Sense, Stroke, TextureHandle, Ui, Vec2};
use kz_media::CardMedia;

use crate::{
    pages::Page,
    state::RecentEntry,
    style,
    widgets::{anim, invert_mask},
};

mod carousel;
mod footer;
mod hero;
mod today;
mod wall;

// ===== 草图 v4 布局参数（用户数据_user/dev/home-sketch/shared.css，1440 基准） =====
/// 第一屏英文 118px / 字距 14px；中文 96px / 字距 30px（.hero .en/.zh——#64 中文
/// 字号从草图 64 上调：汉字字面 ≈ 0.88em × 96 ≈ 84px，与英文大写字面 ≈ 0.72em
/// × 118 ≈ 85px 上下平齐）。中文 = 白字常驻（墨迹黑底上显形——#63 层序）。
const HERO_EN_PX: f32 = 118.0;
const HERO_EN_SPACING: f32 = 14.0;
const HERO_ZH_PX: f32 = 96.0;
const HERO_ZH_SPACING: f32 = 30.0;
/// 白中文伪粗偏移（#64：每方向偏移叠加 ≈ 笔画每侧加粗——项目无 Bold 字重文件
/// （T08 只子集 Regular/Medium），8 方向 + 原位共 9 遍同一 galley，零新资源）。
const HERO_ZH_BOLD_PX: f32 = 1.2;
/// M-19 两段各 ≤320ms：英文自左 80px 滑入 + 淡入；中文 8px 上浮浮现（≤SHIFT_MAX）。
const ENTRANCE_DUR: f32 = 0.320;
const ENTRANCE_SLIDE: f32 = 80.0;
/// #62：标题垂直位 = 屏高黄金分割（0.618 **从底部**量 = 38.2%，上移到上黄金位——
/// #61 从顶部量成了下移被否）。「KARZSLAND」与「卡兹大陆」同高度共用。
const HERO_TITLE_T: f32 = 0.382;

/// 第二屏轮播（.carousel 垂直屏内居中）：中图 780×439 白 50% 描边；侧图 400×225
/// 灰度 32% 亮度（tint 82/255）、负边距压边 190、外侧 38% 渐隐（css mask 62% 点）。
const CENTER_W: f32 = 780.0;
const CENTER_H: f32 = 439.0;
const SIDE_W: f32 = 400.0;
const SIDE_H: f32 = 225.0;
const SIDE_TINT_LUMA: u8 = 82; // 0.32 × 255
const SIDE_OVERLAP: f32 = 190.0;
const SIDE_FADE_FRAC: f32 = 0.38;
/// 第二屏入场动效（#61：滚动到该屏时图片随滚动进度出现——吸附滚动即动效时间轴；
/// 侧图比中图慢一拍：中图先行小滑入，侧图滞后自外侧大位移滑入 = 视差）。
const CAR_ENTER_SLIDE: f32 = 60.0;
const CAR_SIDE_LAG: f32 = 0.25; // 侧图入场进度起点后移 25%
const CAR_SIDE_SLIDE: f32 = 140.0;
/// 截图/卡图未就绪占位底（#161616 与今日一卡卡底同灰；缺卡图不绘卡名，#55③）。
const SHOT_PLACEHOLDER: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);

/// 第三屏（.today）：卡底 259×364 top 84（#60 = 草图原始值不再补偿顶栏——
/// 「top40 太高」实测返工）；文本行 15px 字距 1 卡底下 16px；分类词 19px→
/// 悬停 24px、字距 6、词距 64、底缘 22px。
const TODAY_W: f32 = 259.0;
const TODAY_H: f32 = 364.0;
const TODAY_TOP: f32 = 84.0;
const TODAY_CAP_GAP: f32 = 16.0;
const CAT_PX: f32 = 19.0;
const CAT_PX_HOVER: f32 = 24.0;
const CAT_SPACING: f32 = 6.0;
const CAT_GAP: f32 = 64.0;
const CAT_BOTTOM: f32 = 22.0;

/// 第四屏（页底，footer-cols）：三列总宽 1000 居中 gap 56；列头 18px 字距 4 +
/// 白底线（pb10/mt14）；item 14px 内距 8×14 行距 8；数据条 13px 贴最底缘 8px
/// （2026-12-11 返工「丢到最最下方」，原 20）。
const FOOTER_COLS_W: f32 = 1000.0;
const FOOTER_GAP: f32 = 56.0;
const FOOTER_TOP: f32 = 150.0;
const COL_HEAD_PX: f32 = 18.0;
const COL_HEAD_SPACING: f32 = 4.0;
const ITEM_PX: f32 = 14.0;
const ITEM_PAD_Y: f32 = 8.0;
const ITEM_PAD_X: f32 = 14.0;
const ITEM_GAP: f32 = 8.0;
const DATABAR_BOTTOM: f32 = 8.0;

/// 屏数（4 吸附点，决策 #56/M-20：第一屏 / 第二屏 / 第三屏今日一卡 / 页底按键区）。
const SCREENS: usize = 4;
/// M-20 吸附时长（≤320ms 可打断）；分类词线性下滑同通道（ease 换 linear）。
const SNAP_DUR: f32 = 0.320;
/// 流体泼墨（决策 #61/#62 几何液体带：纯黑**硬边**——#60 metaball 顶点插值必有
/// 晕边被否，改逐滴实心圆 + 相邻滴圆头连接带；快甩变细、远则断连 = 慢移成淤、
/// 快甩成丝溅的液体手感；#62 尺度 ×2、沿扫过路径每采样距补滴 = 快速甩动全覆盖）。
/// 半径 / 采样间距 / 轨迹点上限；溅距随甩速缩放、存活 1s 后二次方向内消失、出生晕开。
const INK_R: f32 = 23.4; // 11.7 × 2（#62）
const INK_SAMPLE_DIST: f32 = 12.8; // ≈ INK_R × 0.55（×2 同步放大）
const INK_MAX_POINTS: usize = 600; // 采样密度 ×寿命配平
const INK_SPLASH_DIST: f32 = 33.0; // 16.5 × 2（#62）
const INK_SPLASH_DUR: f32 = 0.40;
const INK_LIFE: f64 = 1.0; // #61：存活 1s 后向内消失
const INK_FADE_DUR: f64 = 1.0;
/// 泼出速度系数：溅距 = SPLASH × (BASE + SPD × 归一甩速)；出生晕开时长。
const INK_SPD_BASE: f32 = 0.35;
const INK_SPD_FACTOR: f32 = 0.65;
const INK_SPD_REF: f32 = 1600.0; // 甩速归一参考（px/s）
const INK_BLOOM_DUR: f32 = 0.12;
/// 墨迹采样闸门（#64）：滚离吸附位后封锁采样、回屏 0（scroll≤1）再静默 0.2s——
/// 吸附滚动期间鼠标在屏 0 局部系直线平移，会画出「笔直一条线」。
const INK_GATE_SECS: f64 = 0.2;
/// 快甩变细系数（半径 × (1−THIN×spd)：满速细流 = 55% 粗——液体惯性）。
const INK_THIN: f32 = 0.45;
/// 相邻滴断连距离（× 两滴较大半径）：超过即飞溅断点，不画连接带。
const INK_BREAK_F: f32 = 4.0;

/// 第三/四屏背景（决策 #58/#61/#62；自底向上 = 卡牌层 → 淡黑层 → 页面内容）：
/// 卡牌墙 -16° 砖块交错、**固定视口不随滚动移动**、无缝密排；淡黑层 66.6% 纯黑。
/// #62 = 高斯模糊层整层删除（blurw 预模糊纹理退役）——页底 45% 白雾把卡面糊成
/// 发白发虚、彼此难辨，两屏统一为同一观感。
const WALL_ANGLE_DEG: f32 = -16.0;
/// 墙卡尺寸 = 卡牌库网格 `grid_tile_w` 行数 6 的瓦片宽（需求方拍板「绝对像素
/// 大小」——复用同一公式，网格改布局墙自动跟随）；等效布局 = 同窗口卡牌库页
/// （左栏 253 + egui 窗口 margin 运行时取值）；#59 = 无缝密排（原 8px 缝取消）。
const WALL_ROWS: f32 = 6.0;
const WALL_GAP: f32 = 0.0;
/// 淡黑层 = 66.6% 透明度纯黑色块（#61 用户指示，原 50%）。
const WALL_DIM_ALPHA: f32 = 0.666;
/// 墙随机卡池（App 构造时 `random_buildable_sample` 抽好固定序——两次启动墙
/// 不同；墙格按 `i % 池长` 循环取用，池量与 kz-media 瓦片 FIFO 160 配平：墙 +
/// 常规浏览不互相挤爆）。
pub const WALL_POOL: usize = 120;

/// M-20 吸附动画（手动时间插值——坑 #19：animate_value 插绝对位置不稳定，自管）。
struct Snap {
    start: f64,
    from: f32,
    to: f32,
    ease: style::Easing,
}

/// 一滴墨（决策 #61 几何液体带）：出生时刻 / 屏 0 局部坐标（y 相对屏 0 顶——滚动
/// 时墨迹随屏走）/ 泼出方向（单位向量）与溅距系数（随甩速缩放）/ 归一甩速（快甩
/// 变细——液体惯性）/ 半径抖动系数（坐标哈希——粗细不均，确定性无时钟）。
struct InkDrop {
    born: f64,
    pos: Pos2,
    dir: Vec2,
    splash_f: f32,
    spd: f32,
    r_mul: f32,
}

/// 更多列外链（决策 #56 定稿三条；用户点击才开系统浏览器——app.rs spawn，#21 不破）。
const EXTERNAL_LINKS: [(&str, &str); 3] = [
    ("官方网站", "https://www.kards.com/zh"),
    ("官方资讯", "https://space.bilibili.com/2127596945"),
    ("更新", "https://github.com/Kochler-Efarahius/Karzsland"),
];

/// 动态列 5 页配置（决策 #56）：（页 key，过长动词，无数据兜底）。
/// 设置页 = 「账号设置」接官方 API 后才显示、当前隐藏（红注明文），故不入表。
const RECENT_PAGES: [(&str, &str, &str); 5] = [
    ("cards", "查看", "无"),
    ("decks", "编辑", "无"),
    ("board", "测评", "无"),
    ("analysis", "编辑", "无"),
    ("diy", "编辑", "新建卡"),
];

/// 今日一卡文本行「类型」段（决策 #56 以例为准）：单位显子类型（「步兵单位」→
/// 「步兵」），指令显「指令」原样。
fn type_label(card_type: &str) -> &str {
    card_type.strip_suffix("单位").unwrap_or(card_type)
}

/// 顶栏反相 t 映射（0..1）：滚过一屏即完成黑白渐变。app.rs 画顶栏（先于本页绘制）
/// 与本页 show_inner 共用——无滞后帧差异（快照单帧也正确）。
pub fn topbar_t(scroll: f32, view_h: f32) -> f32 {
    if view_h > 0.0 {
        (scroll / view_h).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 顶栏墙色段 t（0..1，#61/#62 衔接动效）：第二→第三屏滚动的**后半程**集中渐变
/// （1.5vh 起、2vh 完成——同一段 320ms 吸附滚动内变化率翻倍，动效可感知，#61
/// 全程渐变被实测否「太弱」）；墙顶恰在进度 1 时升到顶栏底缘，顶栏同刻完成
/// 「纯黑 → 墙观感色」渐变，分界消失。
pub fn topbar_wall_t(scroll: f32, view_h: f32) -> f32 {
    if view_h > 0.0 {
        ((scroll / view_h - 1.5) / 0.5).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 循环链相邻索引（delta ±1；负 mod 用先加 n 消掉——Rust `%` 对负数返回负值）。
fn neighbor(idx: usize, delta: i32, n: usize) -> usize {
    ((idx as i32 + delta + n as i32) % n as i32) as usize
}

/// 首页一帧的外部依赖（收拢参数——show 签名防膨胀；生命周期同帧）。
pub struct HomeDeps<'a> {
    pub media: &'a mut CardMedia,
    pub shots_dir: &'a std::path::Path,
    pub data: &'a kz_core::OfficialData,
    /// 今日一卡 id（App 启动随机好；None = 数据空防御）。
    pub today_card: Option<&'a str>,
    /// 数据条版本号（counts.json official_version，app.rs 启动读）。
    pub official_version: &'a str,
    /// 数据条的卡组数（用户库里未删除的卡组，T33）。
    pub deck_count: usize,
    /// 数据条的 DIY 卡牌数（T81：库内非软删 DIY 卡数——App.diy 索引缓存，G3 四
    /// 勾选里 DIY 一项的首页现状口径；设置勾选随 M10）。
    pub diy_count: usize,
    /// 动态列数据源（state.recents；机制先行——decks/board/analysis/diy 随 M3+ 接入）。
    pub recents: &'a std::collections::BTreeMap<String, RecentEntry>,
    /// 卡牌墙随机卡 id 池（App 构造抽好固定序，WALL_POOL 张；墙格循环取用）。
    pub wall_cards: &'a [String],
}

/// 首页状态。`entered_at = None` = 入场动效已播完（默认/快照/测试；bin 启动落
/// 首页时由 build_app 置 Some 才播 M-19——快照恒终态，确定性不随时钟漂移）。
#[derive(Default)]
pub struct HomePage {
    /// 垂直滚动偏移（0..总高−视口）；自绘（Panel 内 ScrollArea 滚轮失效，坑 #29 同款纪律）。
    pub scroll: f32,
    /// 第二屏中图索引（feature_shots() 下标；初始 = 上次退出功能页，决策 #56）。
    pub center_idx: usize,
    /// 换中动效起始时刻（点侧图换中置位；None = 无动效/已收敛）。
    center_switched_at: Option<f64>,
    /// 推移动画的旧图索引与方向（点左 = +1 右推 / 点右 = −1 左推）。
    prev_center_idx: Option<usize>,
    switch_dir: f32,
    /// 点中图 → 跳页请求（app.rs 取走 switch_to；cards.rs requested_page 同款通道）。
    pub requested_page: Option<Page>,
    /// 上面的跳页请求来自动态列（T33：进卡组库时定位到上一次的卡组）。
    pub requested_from_recent: bool,
    /// 功能列「新建卡组」点击（T28 三入口之三；app.rs 取走后开新建浮层）。
    pub requested_new_deck: bool,
    /// 点今日一卡 → 「查看」请求（product-spec 9：跳卡牌库并选中；app.rs 取走）。
    pub requested_card: Option<String>,
    /// 今日一卡「送入白板」点击（T62 / 产品 9 随 M7 接入部分；app.rs 取走后
    /// 开送入白板浮层，目标卡 = App.today_card）。
    pub requested_card_send: bool,
    /// 点外链 → 系统浏览器请求（用户点击才开，#21 不破；app.rs 取走 spawn）。
    pub open_url: Option<String>,
    pub entered_at: Option<f64>,
    /// M-20 吸附动画（Some = 进行中；滚轮反向可打断，分类词点击复用同通道线性下滑）。
    snap: Option<Snap>,
    /// 上一帧视口高（resize 重吸附用：vh 变化时按屏序换算 scroll，防止屏错位）。
    last_vh: f32,
    /// 入场动效待触发。首页首帧才设钟，避免从其他页面进入时动效已经过期。
    pub entrance_pending: bool,
    /// 第一屏墨迹（#61 几何液体带：纯黑硬边、快甩成丝、存活 1s 后向内消失；首屏
    /// 完全滚出即清空）。坐标 = 屏 0 局部系。
    ink_drops: Vec<InkDrop>,
    /// 上一墨迹采样点（相邻点距离超阈值才落新滴 → 圆融合成连续带）。
    last_ink_pos: Option<Pos2>,
    /// 上一采样时刻（甩速 = 采样距 / Δt——溅距随甩速缩放）。
    last_ink_t: Option<f64>,
    /// 墨迹采样闸门（#64）：滚离吸附位期间持续刷新 = now+0.2s，回屏 0 后静默到时。
    ink_gate_until: Option<f64>,
}

impl HomePage {
    pub fn new() -> Self {
        Self::default()
    }

    /// 测试 / kittest 取证注入墨滴（屏 0 局部坐标；born 由调用方传 `ctx.time()` 偏移
    /// ——born=now−0.5 = 稳定显影态：晕开完成、未收缩）。不破坏采样闸门/锚点语义。
    pub fn inject_ink_for_test(&mut self, born: f64, pos: Pos2) {
        self.ink_drops.push(InkDrop {
            born,
            pos,
            dir: Vec2::ZERO,
            splash_f: 0.0,
            spd: 0.0,
            r_mul: 1.0,
        });
    }

    /// 启动吸附动画（from = 当前插值位置——动画中重定向自然反向）。
    fn start_snap(&mut self, ctx: &Context, to: f32, ease: style::Easing) {
        // 减少动效（产品 106）：吸附位移直接到位，不起动画。
        if anim::reduce_motion(ctx) {
            self.snap = None;
            self.scroll = to;
            return;
        }
        self.snap = Some(Snap {
            start: ctx.time(),
            from: self.scroll,
            to,
            ease,
        });
        ctx.request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, mut deps: HomeDeps<'_>) {
        // CentralPanel 包裹 = 避让顶栏 Panel（T22-② 实拍教训：裸 painter 从 y=0
        // 画屏底会把先画的顶栏整个盖掉）；margin 归零 = 屏底色铺满无缝。
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(0.0))
            .show(ui, |ui| {
                self.show_inner(ui, &mut deps);
            });
    }

    fn show_inner(&mut self, ui: &mut Ui, deps: &mut HomeDeps<'_>) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let (vw, vh) = (rect.width(), rect.height());
        let total = (SCREENS as f32 * vh).max(vh);
        // resize 重吸附：视口高变化 → 保留屏序换算偏移（首帧跳过——启动落点不受影响）。
        if self.last_vh > 0.0 && (vh - self.last_vh).abs() > 0.5 {
            let idx = (self.scroll / self.last_vh)
                .round()
                .clamp(0.0, (SCREENS - 1) as f32);
            self.scroll = idx * vh;
        }
        self.last_vh = vh;

        // M-19 入场钟：首页真正绘制的第一帧才起算。
        if self.entrance_pending {
            self.entrance_pending = false;
            self.entered_at = Some(ctx.time());
        }
        // M-20 吸附动画推进（先于滚轮——打断时 from 取当前插值位置）。
        if let Some(s) = self.snap.take() {
            let p = (((ctx.time() - s.start) as f32) / SNAP_DUR).clamp(0.0, 1.0);
            self.scroll = s.from + (s.to - s.from) * (s.ease)(p);
            if p < 1.0 {
                self.snap = Some(s);
                ctx.request_repaint();
            }
        }
        // 滚轮 = 吸附到相邻屏（决策 #56「普通连续滚动改逐屏吸附」）；smooth_ =
        // cards.rs 左右栏自绘滚动同款先例（坑 #29）。动画中同向连滚被吞（目标相同
        // 即忽略），反向滚 = 从当前插值位置反向（可打断）。
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 && vh > 0.0 {
            // 一格滚轮 = 一屏（用户实测 2026-12-11：smooth 平滑分帧曾致一格连跳多屏）。
            // 动画中：同向滚动忽略（smooth 后续帧全吞）；反向 = 从当前插值位置重定向（可打断）。
            let busy = self
                .snap
                .as_ref()
                .is_some_and(|s| ((ctx.time() - s.start) as f32) < SNAP_DUR);
            let same_dir = self
                .snap
                .as_ref()
                .is_some_and(|s| (s.to - s.from).signum() == (if dy < 0.0 { 1.0 } else { -1.0 }));
            if !busy || !same_dir {
                let base = if busy {
                    self.scroll
                } else {
                    self.snap.as_ref().map_or(self.scroll, |s| s.to)
                };
                let idx = ((base / vh).round() as i32).clamp(0, (SCREENS - 1) as i32);
                let dir: i32 = if dy < 0.0 { 1 } else { -1 };
                let next = (idx + dir).clamp(0, (SCREENS - 1) as i32);
                let to = next as f32 * vh;
                if (to - base).abs() > f32::EPSILON {
                    self.start_snap(&ctx, to, style::MOTION_MID.open_ease);
                } else {
                    self.snap = None; // 已在端点：吞掉本次滚动并停动画
                }
            }
        }
        // 偏移钳制**每帧无条件**（T96「offset 不钳制」同款纪律）：resize / 测试直设
        // 超界初值 / 吸附目标过界都由此收敛。
        self.scroll = self.scroll.clamp(0.0, total - vh);

        let p = ui.painter().clone();
        let s = self.scroll;

        // ── 屏底 ──
        let screen_rect = |i: f32| {
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + i * vh - s),
                Vec2::new(vw, vh),
            )
        };
        // 第一屏白底（noth.in 式鼠标墨迹显影叠其上）；其余屏黑。
        p.rect_filled(screen_rect(0.0), 0.0, style::BG);
        for i in 1..SCREENS as i32 {
            p.rect_filled(screen_rect(i as f32), 0.0, style::INK);
        }

        // ── 第一屏：hero + M-19 入场 + 墨迹显影 ──
        if s > vh && !self.ink_drops.is_empty() {
            // 首屏完全滚出：墨迹重置（noth.in 滚回重新涂抹语义）。
            self.ink_drops.clear();
            self.last_ink_pos = None;
            self.last_ink_t = None;
        }
        self.draw_hero(&p, &ctx, screen_rect(0.0), s);

        // ── 第三/四屏四层背景蒙版（墙固定视口；clip 随滚动裁出屏 2∪屏 3 可见区，
        // 屏 1 轮播区无墙）。画在屏底色之后、页面内容之前。──
        self.draw_wall_bg(ui, &p, deps, rect, s, vh);

        // ── 第二屏：轮播（enter = 第二屏入场进度 0..1，#61 滚动联动动效）──
        let enter = if vh > 0.0 {
            (s / vh).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // 开始向下滚动即加载轮播和今日一卡，保留入场动效的预取时间。
        // 首屏静置不创建后续屏的纹理，也不响应屏外点击。
        if s > 0.0 || self.snap.as_ref().is_some_and(|snap| snap.to > 0.0) {
            self.draw_carousel(
                ui,
                &p,
                deps.media,
                deps.shots_dir,
                screen_rect(1.0),
                &ctx,
                enter,
            );

            // ── 第三屏：今日一卡 + 分类词（吸附点③）──
            self.draw_today(ui, &p, deps, screen_rect(2.0), &ctx, vh, total);
        }

        // ── 第四屏：页底三列 + 数据条（吸附点④）──
        self.draw_footer(ui, &p, deps, screen_rect(3.0), &ctx);
    }

    /// 落一滴墨（坐标哈希抖动 = 粗细不均的流动感；确定性无时钟不引 RNG——
    /// #62 抽方法：鼠标采样与路径插值补滴共用）。
    fn ink_drop_at(&mut self, p: Pos2, dir: Vec2, spd: f32, now: f64) {
        let h = ((p.x as i64).wrapping_mul(0x9E37) ^ (p.y as i64).rotate_left(16)) & 0xFFFF;
        // 两个独立抖动量都取「8 位满量程 / 255」：h 是 16 位，低 8 位给速度、右移 8 位给半径。
        // （原写法 `(h >> 3)/65535` 商恒 < 0.125，fract 取不到小数 = 半径几乎是常数。）
        let j = (h & 0xFF) as f32 / 255.0;
        let r = ((h >> 8) & 0xFF) as f32 / 255.0;
        self.ink_drops.push(InkDrop {
            born: now,
            pos: p,
            dir,
            splash_f: (INK_SPD_BASE + INK_SPD_FACTOR * spd) * (0.55 + 0.45 * j),
            spd,
            r_mul: 0.55 + 0.45 * r,
        });
        if self.ink_drops.len() > INK_MAX_POINTS {
            self.ink_drops.remove(0);
        }
    }
}

/// 字距文本宽度（spaced_text 的量宽侧——布局用；色取 WHITE 仅占位不落笔）。
fn spaced_width(p: &Painter, text: &str, font: &FontId, spacing: f32) -> f32 {
    let mut total = 0.0f32;
    for ch in text.chars() {
        total += p
            .layout_no_wrap(ch.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
            + spacing;
    }
    (total - spacing).max(0.0)
}

/// 字距大字（egui 无 letter-spacing）：逐字符排版顺序绘制，整体按总宽居中。
fn spaced_text(p: &Painter, center: Pos2, text: &str, font: FontId, spacing: f32, color: Color32) {
    let mut total = 0.0f32;
    let mut gals = Vec::with_capacity(text.chars().count());
    for ch in text.chars() {
        let gal = p.layout_no_wrap(ch.to_string(), font.clone(), color);
        total += gal.size().x + spacing;
        gals.push(gal);
    }
    total -= spacing;
    let mut x = center.x - total / 2.0;
    let cy = center.y;
    for gal in &gals {
        let h = gal.size().y;
        p.galley(Pos2::new(x, cy - h / 2.0), gal.clone(), color);
        x += gal.size().x + spacing;
    }
}

/// cover 铺底裁剪（css object-fit: cover + object-position: top——x 居中裁、y 顶对齐）。
fn draw_cover(p: &Painter, tex: &TextureHandle, rect: Rect, tint: Color32) {
    let ts = tex.resolution_vec2();
    let scale = (rect.width() / ts.x).max(rect.height() / ts.y);
    let uv_w = (rect.width() / scale / ts.x).min(1.0);
    let uv_h = (rect.height() / scale / ts.y).min(1.0);
    let uv = Rect::from_min_size(Pos2::new((1.0 - uv_w) / 2.0, 0.0), Vec2::new(uv_w, uv_h));
    p.image(tex.id(), rect, uv, tint);
}

/// premultiplied 色的 alpha 缩放（#61 入场动效 tint/页名共用——egui 顶点色/tint
/// 恒 premultiplied，`anim::fade` 的 unmultiplied 口径不适用）。
fn fade_pm(c: Color32, t: f32) -> Color32 {
    let f = |v: u8| (v as f32 * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), f(c.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 循环链相邻索引：常规、首尾回绕、负 delta 回绕（Rust % 负数陷阱回归）。
    #[test]
    fn neighbor_wraps_both_directions() {
        assert_eq!(neighbor(2, 1, 6), 3);
        assert_eq!(neighbor(5, 1, 6), 0, "尾 → 头回绕");
        assert_eq!(neighbor(0, -1, 6), 5, "头 → 尾回绕（负 mod）");
        assert_eq!(neighbor(0, -1, 1), 0, "单元素不越界");
    }

    /// 今日一卡「类型」段（决策 #56 以例为准）：单位显子类型、指令原样。
    #[test]
    fn type_label_strips_unit_suffix() {
        assert_eq!(type_label("步兵单位"), "步兵");
        assert_eq!(type_label("战斗机单位"), "战斗机");
        assert_eq!(type_label("指令"), "指令");
    }

    /// 顶栏墙色段 t（#61/#62）：前半程恒 0（纯黑稳定），后半程 0..1 集中渐变；
    /// 终点钳 1；防御 0 视口。
    #[test]
    fn topbar_wall_t_maps_second_to_third_screen() {
        assert_eq!(topbar_wall_t(0.0, 868.0), 0.0, "第一屏");
        assert_eq!(topbar_wall_t(868.0, 868.0), 0.0, "第二屏");
        assert_eq!(topbar_wall_t(1302.0, 868.0), 0.0, "1.5vh = 段起点");
        assert_eq!(topbar_wall_t(1519.0, 868.0), 0.5, "后半程中点");
        assert_eq!(topbar_wall_t(1736.0, 868.0), 1.0, "第三屏 = 段终点");
        assert_eq!(topbar_wall_t(3000.0, 868.0), 1.0, "页底钳 1");
        assert_eq!(topbar_wall_t(100.0, 0.0), 0.0, "0 视口防御");
    }
}
