//! DIY 编辑器状态（T77）：工作副本 [`DiyCardFull`]、模式、视图（缩放 / 平移）、
//! 渲染记账（请求 id + 在途）、脏标志 + 保存态、卡列表 / 版本 / 预设缓存、
//! 自定义种类图与角标、模板预设编辑器（批次 b）。
//!
//! 字段口径对齐旧库 `frontend/js/pages/diy.js` 初始 state 块（T73
//! [`kz_core::diy::DiyCardFull`] 已按它建默认值）；视图状态（zoom/pan）对齐
//! diy.js L548-659（VIEW_MIN / VIEW_MAX / VIEW_KEEP 同值）。默认值差异以
//! [`kz_core::diy::DiyCardFull::default`] 为准（rarity 默认「普通」为需求方
//! 2026-12-16 拍板，非旧版「特殊」）。
//!
//! 模式语义（旧版 setMode L768-778，批次 b 落）：**单 state 切模板**——切
//! location / flash 即改 `template` 字段（同一张卡换渲染模板，非四份草稿）；
//! preset 不动 template；切回 common 恒 unit（旧版判据「当前 template 是否
//! order」，切过总部 / 闪卡后 template 已是 location / flash）。

use std::sync::Arc;

use egui::Vec2;
use image::RgbaImage;
use kz_core::diy::{DiyCardFull, DiyTemplateKind, DiyTemplatePreset};

/// 编辑器模式（旧版 MODES 四枚，批次 b 全部可选）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// 单位 / 指令（内嵌模板二选一；与旧版 common + template unit/order 同构）。
    Common(DiyTemplateKind),
    /// 总部。
    Location,
    /// 闪卡。
    Flash,
    /// 模板预设（右栏本地模板库；左栏为预设编辑器）。
    Preset,
}

impl Default for Mode {
    fn default() -> Self {
        Self::Common(DiyTemplateKind::Unit)
    }
}

impl Mode {
    /// 面包屑 / 页头文案（Y1 / diy.js MODES.label）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Common(DiyTemplateKind::Order) => "单位 · 指令",
            Self::Common(_) => "单位 · 指令",
            Self::Location => "总部",
            Self::Flash => "闪卡",
            Self::Preset => "模板预设",
        }
    }
}

/// 模式行按钮目标（左栏四枚段钮的上报；common 按钮不带子模板——落点由
/// [`apply_mode`] 按旧版判据推导）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModeTarget {
    Common,
    Location,
    Flash,
    Preset,
}

/// 模式切换落点（旧版 setMode L768-778 语义）：**单 state 切模板**——非 preset
/// 目标把 `template` 一并改掉（同一张卡换渲染模板，非多份草稿）；preset 不动
/// template（切回 common 恢复原 unit / order——「common 内记忆」）。切回 common
/// 恒 unit：旧版判据是「当前 template 是否 order」，而切过总部 / 闪卡后
/// template 已是 location / flash，判据必假。返回新 mode（调用方写入 state）。
pub fn apply_mode(template: &mut DiyTemplateKind, target: ModeTarget) -> Mode {
    match target {
        ModeTarget::Common => {
            let k = if *template == DiyTemplateKind::Order {
                DiyTemplateKind::Order
            } else {
                DiyTemplateKind::Unit
            };
            *template = k;
            Mode::Common(k)
        }
        ModeTarget::Location => {
            *template = DiyTemplateKind::Location;
            Mode::Location
        }
        ModeTarget::Flash => {
            *template = DiyTemplateKind::Flash;
            Mode::Flash
        }
        ModeTarget::Preset => Mode::Preset,
    }
}

/// 视图档位（Y5：适应 / 100% / 200%；滚轮 / 拖动 = 直接操作转自由档）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ZoomMode {
    /// 适应窗口（进入页面初值；窗口变化时重算——onViewportResize 同语义）。
    #[default]
    Fit,
    /// 100%。
    P100,
    /// 200%。
    P200,
    /// 自由（滚轮缩放 / 拖动平移后的档位；旧版此时档位灯仍亮，本实现熄灭——偏差留审）。
    Free,
}

/// 保存态（旧版 statusOverride 三态口径；保存失败回未保存）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SaveState {
    /// 本地已保存 / 无改动。
    #[default]
    Saved,
    /// 有未保存改动。
    Dirty,
    /// 保存进行中（等最新帧出缩略图 + 落库）。
    Saving,
}

/// 视图常量（diy.js L548-552 原值）。
/// 最小缩放 = 适应 × 0.25；最大 = 400%；与旧 padding 一致的内距；平移时至少
/// 留在视口内的像素（卡面至少 80px 可见）。
pub const VIEW_MIN_FACTOR: f32 = 0.25;
pub const VIEW_MAX: f32 = 4.0;
pub const VIEW_INSET: f32 = 16.0;
pub const VIEW_KEEP: f32 = 80.0;

/// 卡面原生尺寸（kz-media diy_render CANVAS_W/H 同值；本层视图几何用）。
pub const CANVAS_W: u32 = 1000;
pub const CANVAS_H: u32 = 1404;

/// 已上传的预设输入图（rfd 选件 → data URL + 解码位图；解码失败仅存 URL——
/// 保存链 [`kz_core::diy::decode_image`] 会再校验拒收）。
#[derive(Clone, Debug)]
pub struct UploadedImg {
    pub name: String,
    pub data_url: String,
    pub rgba: Option<Arc<RgbaImage>>,
}

impl UploadedImg {
    pub fn new(name: String, data_url: String, rgba: Option<Arc<RgbaImage>>) -> Self {
        Self {
            name,
            data_url,
            rgba,
        }
    }
}

/// 预设输入图槽位（左栏上传钮 → rfd 回填目标）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PresetSlot {
    /// 01 国标底色图。
    Bar,
    /// 02 种类图（type 型必备）。
    Type,
    /// 03 词条图。
    Keyword,
    /// 04 角标图（corner 型必备）。
    Corner,
}

/// 总部模板芯片（样机 location.png 01 节五枚 + 自定义）：国名 / 国家 / 英文名
/// 占位（芯片点击 = 套国家 + 英文名预填；字体键随国家派生，T76 渲染口径）。
/// 前缀以 kz-media nation.rs NATIONS 表为准（任务书笔误伦敦=02英国、阿登=01德国
/// 已核对修正）。
pub const LOC_CHIPS: [(&str, kz_core::Nation, &str); 5] = [
    ("莫斯科", kz_core::Nation::SovietUnion, "MOSCOW"),
    ("华盛顿", kz_core::Nation::UnitedStates, "WASHINGTON"),
    ("伦敦", kz_core::Nation::UnitedKingdom, "LONDON"),
    ("阿登", kz_core::Nation::Germany, "ARDENNES"),
    ("仰光", kz_core::Nation::Japan, "RANGOON"),
];

/// 模板预设编辑器（Preset 模式左栏输入集；T78 任务书 4 节结构——与旧版
/// presetKind 单选不同，本版四节并列，保存时在命名浮层选类型，偏差留审）。
#[derive(Debug, Default)]
pub struct PresetEditor {
    /// 01 国标底色图（bar 型可选图；旧版 bar 只有 RGB）。
    pub bar_img: Option<UploadedImg>,
    /// 02 种类图（type 型必备）。
    pub type_img: Option<UploadedImg>,
    /// 03 词条图（keyword 型可选图；应用链不消费 keyword 图——旧版同口径）。
    pub kw_img: Option<UploadedImg>,
    /// 04 角标图（corner 型必备）。
    pub corner_img: Option<UploadedImg>,
    /// 02 种类 H / V / 缩放（应用 type 预设时写 categoryOffsetX/Y/Scale）。
    pub type_h: f64,
    pub type_v: f64,
    pub type_scale: f64,
    /// 04 角标 H / V / 缩放（应用 corner 预设时写 setIconOffsetX/Y/Scale）。
    pub corner_h: f64,
    pub corner_v: f64,
    pub corner_scale: f64,
    /// 03 词条名（≤80；keyword 型必备，应用时追加词条去重）。
    pub kw_text: String,
    /// 03 英文 / 缩写（≤40；模型无列，会话态——偏差留审）。
    pub kw_abbr: String,
}

impl PresetEditor {
    /// 缩放默认 1（旧版 presetScale 初值口径）。
    fn new() -> Self {
        Self {
            type_scale: 1.0,
            corner_scale: 1.0,
            ..Self::default()
        }
    }

    /// 回填上传图（rfd 选件；app.rs 读字节后调）。解码失败 rgba = None 仍收
    /// （保存链 decode_image 再校验）。
    pub fn set_img(&mut self, slot: PresetSlot, img: UploadedImg) {
        match slot {
            PresetSlot::Bar => self.bar_img = Some(img),
            PresetSlot::Type => self.type_img = Some(img),
            PresetSlot::Keyword => self.kw_img = Some(img),
            PresetSlot::Corner => self.corner_img = Some(img),
        }
    }

    /// 取槽位图（保存校验用）。
    pub fn img(&self, slot: PresetSlot) -> Option<&UploadedImg> {
        match slot {
            PresetSlot::Bar => self.bar_img.as_ref(),
            PresetSlot::Type => self.type_img.as_ref(),
            PresetSlot::Keyword => self.kw_img.as_ref(),
            PresetSlot::Corner => self.corner_img.as_ref(),
        }
    }
}

/// 总部芯片选中态（0 = 自定义；1..=5 = [`LOC_CHIPS`] 序）。
pub type LocChipSel = usize;

/// 编辑器纯数据状态（App 挂 [`super::DiyPage`]，本结构在其内）。
pub struct DiyEditorState {
    /// 工作副本（保存 = 整卡进 store；字段即左栏各控件的绑定目标）。
    pub card: DiyCardFull,
    /// 当前模式。
    pub mode: Mode,
    /// 视图档位。
    pub zoom_mode: ZoomMode,
    /// 当前实际缩放（档位切换动画的插值落点；滚轮直改）。
    pub zoom: f32,
    /// M-17 过渡起点缩放（gen 推进时捕获；动画目标 = 档位对应值，见 canvas.rs）。
    pub zoom_from: f32,
    /// M-17 过浪潮（gen 计数；滚轮 / 拖动转自由档不推进——进度模型见 canvas.rs）。
    pub zoom_gen: u64,
    /// 卡面左上角的屏幕平移（= 旧版 translate；档位切换时每帧按居中式重算，
    /// 自由档由拖拽直改）。
    pub pan: Vec2,
    /// 脏标志（任一输入改动置位；渲染请求发出即清——「改了」与「待画」分开记）。
    pub dirty: bool,
    /// 保存态指示。
    pub save: SaveState,
    /// 已发出的渲染请求号（自增；回包 id 不等号 = 过期丢弃，T70 同式）。
    pub render_seq: u64,
    /// 已完成并上传纹理的请求号。
    pub done_seq: u64,
    /// 防抖到点时刻（35ms，diy.js scheduleRender 口径）；None = 无待发请求。
    pub render_due: Option<f64>,
    /// 插画位图（选中即解码；渲染 job 共享 Arc 零拷贝）。
    pub art: Option<Arc<RgbaImage>>,
    /// 插画文件名（灰字回显；保存过的卡回「已保存插画」——loadCard 同语义，T78）。
    pub art_name: String,
    /// 插画 base64 data URL（保存时原样进 [`kz_store::Store::diy_image_put`]；
    /// 校验入口 [`kz_core::diy::decode_image`] 与落库共用同一串）。
    pub art_data_url: Option<String>,
    /// DIY 卡列表缓存（右栏 DIY 库行；载入 / 删除 / 新卡 T78 接）。
    pub cards_cache: Vec<DiyCardFull>,
    /// 保存请求挂起（等最新帧到位；`DiyPage::poll` 消费）。
    pub save_requested: bool,
    /// 版本历史缓存（右栏版本列表；保存 / 回滚 / 载入 / 新卡后刷新）。
    pub versions: Vec<kz_store::diy::DiyVersionEntry>,
    /// 自定义种类图位图（渲染输入；type 预设应用 / 载入卡时入栈）。
    pub type_image: Option<Arc<RgbaImage>>,
    /// 自定义种类图 data URL（保存时进 diy_side_image_put(Type)）。
    pub type_image_data_url: Option<String>,
    /// 自定义种类图文件名（灰字回显）。
    pub type_image_name: String,
    /// 自定义角标 data URL（保存时进 diy_side_image_put(Corner)；kz-media 渲染
    /// 器无自定义角标入口——图落盘不画，偏差留审）。
    pub corner_image_data_url: Option<String>,
    /// 自定义角标文件名（灰字回显）。
    pub corner_image_name: String,
    /// 模板预设列表缓存（右栏本地模板库；保存 / 删除 / 导入后刷新）。
    pub presets: Vec<DiyTemplatePreset>,
    /// 预设编辑器（Preset 模式左栏输入集）。
    pub preset: PresetEditor,
    /// 总部芯片选中态（0 = 自定义）。
    pub loc_chip: LocChipSel,
}

impl Default for DiyEditorState {
    /// 旧版初始 state（diy.js L55-74）逐字段对齐 + T73 默认拍板差异（rarity 普通）。
    fn default() -> Self {
        Self {
            card: DiyCardFull {
                name: "新制卡".to_owned(),
                // 旧版怪癖（diy.js 初值 60、钳位区间 [8,40]）：kz-core 模型默认保留
                // 60（normalized 落 40），编辑器工作副本直接落 40——滑杆区间装不下
                // 60，渲染 / 保存结果与旧版一致（60 经钳位也是 40）。
                layout: kz_core::diy::DiyLayout {
                    footer_size: 40.0,
                    ..kz_core::diy::DiyLayout::default()
                },
                ..DiyCardFull::default()
            },
            mode: Mode::default(),
            zoom_mode: ZoomMode::Fit,
            zoom: 1.0,
            zoom_from: 1.0,
            zoom_gen: 0,
            pan: Vec2::ZERO,
            dirty: false,
            save: SaveState::Saved,
            render_seq: 0,
            done_seq: 0,
            render_due: None,
            art: None,
            art_name: String::new(),
            art_data_url: None,
            cards_cache: Vec::new(),
            save_requested: false,
            versions: Vec::new(),
            type_image: None,
            type_image_data_url: None,
            type_image_name: String::new(),
            corner_image_data_url: None,
            corner_image_name: String::new(),
            presets: Vec::new(),
            preset: PresetEditor::new(),
            loc_chip: 0,
        }
    }
}

impl DiyEditorState {
    /// 任一输入改动：置脏 + 排 35ms 防抖渲染请求（diy.js scheduleRender 同构）。
    /// 到点前由调用方 `request_repaint_after` 唤醒一帧发请求；静止期零重绘。
    pub fn mark_dirty(&mut self, now: f64) {
        self.dirty = true;
        self.save = SaveState::Dirty;
        self.render_due = Some(now + super::RENDER_DEBOUNCE);
    }

    /// 渲染请求是否待发。
    pub fn render_pending(&self) -> bool {
        self.render_due.is_some() || self.render_seq != self.done_seq
    }

    /// 保存态行文案（旧版 statusOverride：`DIY · 导入码 xxx · 三态`）。
    pub fn status_line(&self) -> String {
        let code = if self.card.code.is_empty() {
            "-"
        } else {
            &self.card.code
        };
        let tail = match self.save {
            SaveState::Saving => "保存中…",
            SaveState::Dirty => "未保存",
            SaveState::Saved => "本地保存",
        };
        format!("DIY · 导入码 {code} · {tail}")
    }

    /// 模板字段 → DIY 库行标签（旧版 renderLibrary i 位：总部 / 闪卡 / 指令 / 单位）。
    pub fn template_label(t: DiyTemplateKind) -> &'static str {
        match t {
            DiyTemplateKind::Location => "总部",
            DiyTemplateKind::Flash => "闪卡",
            DiyTemplateKind::Order => "指令",
            DiyTemplateKind::Unit => "单位",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_states() {
        let mut st = DiyEditorState::default();
        st.card.code = "202612161200ABCD".to_owned();
        assert_eq!(st.status_line(), "DIY · 导入码 202612161200ABCD · 本地保存");
        st.mark_dirty(0.0);
        assert_eq!(st.status_line(), "DIY · 导入码 202612161200ABCD · 未保存");
        st.save = SaveState::Saving;
        assert!(st.status_line().ends_with("保存中…"));
        st.card.code.clear();
        assert!(st.status_line().starts_with("DIY · 导入码 - · "));
    }

    #[test]
    fn mark_dirty_schedules_and_pending() {
        let mut st = DiyEditorState::default();
        assert!(!st.render_pending());
        st.mark_dirty(10.0);
        assert_eq!(st.render_due, Some(10.0 + super::super::RENDER_DEBOUNCE));
        assert!(st.render_pending());
    }

    #[test]
    fn mode_labels_match_y1() {
        assert_eq!(Mode::default().label(), "单位 · 指令");
        assert_eq!(Mode::Location.label(), "总部");
        assert_eq!(Mode::Preset.label(), "模板预设");
    }

    /// 旧版 setMode L768-778：单 state 切模板；preset 不动 template；回 common
    /// 恒 unit（判据「当前 template 是否 order」，切过总部 / 闪卡后必假）。
    #[test]
    fn apply_mode_matches_legacy_set_mode() {
        let mut t = DiyTemplateKind::Unit;
        let m = apply_mode(&mut t, ModeTarget::Location);
        assert_eq!(m, Mode::Location);
        assert_eq!(t, DiyTemplateKind::Location, "切总部即改 template");
        let m = apply_mode(&mut t, ModeTarget::Common);
        assert_eq!(t, DiyTemplateKind::Unit, "从总部回 common 恒单位");
        assert_eq!(m, Mode::Common(DiyTemplateKind::Unit));
        // 指令 → 总部 → 指令：common 按钮回指令（template=location 判据假 →
        // unit——与旧版一致；指令记忆仅 preset 往返保留）。
        let mut t = DiyTemplateKind::Order;
        apply_mode(&mut t, ModeTarget::Location);
        let m = apply_mode(&mut t, ModeTarget::Common);
        assert_eq!(t, DiyTemplateKind::Unit);
        assert_eq!(m, Mode::Common(DiyTemplateKind::Unit));
        // preset 往返：template 不动（common unit/order 记忆）。
        let mut t = DiyTemplateKind::Order;
        let m = apply_mode(&mut t, ModeTarget::Preset);
        assert_eq!(m, Mode::Preset);
        assert_eq!(t, DiyTemplateKind::Order, "preset 不改 template");
        let m = apply_mode(&mut t, ModeTarget::Common);
        assert_eq!(m, Mode::Common(DiyTemplateKind::Order), "切预设回指令恢复");
        apply_mode(&mut t, ModeTarget::Flash);
        assert_eq!(t, DiyTemplateKind::Flash);
    }

    #[test]
    fn template_labels_match_library() {
        use DiyTemplateKind::{Flash, Location, Order, Unit};
        assert_eq!(DiyEditorState::template_label(Location), "总部");
        assert_eq!(DiyEditorState::template_label(Flash), "闪卡");
        assert_eq!(DiyEditorState::template_label(Order), "指令");
        assert_eq!(DiyEditorState::template_label(Unit), "单位");
    }

    #[test]
    fn loc_chips_nations_match_nation_table() {
        // 芯片国家前缀以 kz-media nation.rs NATIONS 表为准（任务书笔误已核对）。
        assert_eq!(kz_core::diy::diy_nation_code(LOC_CHIPS[0].1), "04苏联");
        assert_eq!(kz_core::diy::diy_nation_code(LOC_CHIPS[1].1), "05美国");
        assert_eq!(kz_core::diy::diy_nation_code(LOC_CHIPS[2].1), "02英国");
        assert_eq!(kz_core::diy::diy_nation_code(LOC_CHIPS[3].1), "01德国");
        assert_eq!(kz_core::diy::diy_nation_code(LOC_CHIPS[4].1), "03日本");
    }
}
