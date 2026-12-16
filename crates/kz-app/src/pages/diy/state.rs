//! DIY 编辑器状态（T77 批次 a）：工作副本 [`DiyCardFull`]、模式、视图（缩放 / 平移）、
//! 渲染记账（请求 id + 在途）、脏标志 + 保存态、卡列表缓存。
//!
//! 字段口径对齐旧库 `frontend/js/pages/diy.js` 初始 state 块（T73
//! [`kz_core::diy::DiyCardFull`] 已按它建默认值）；视图状态（zoom/pan）对齐
//! diy.js L548-659（VIEW_MIN / VIEW_MAX / VIEW_KEEP 同值）。默认值差异以
//! [`kz_core::diy::DiyCardFull::default`] 为准（rarity 默认「普通」为需求方
//! 2026-12-16 拍板，非旧版「特殊」）。
//!
//! 批次 a 交互面：左栏 Common{Unit|Order}、右栏基础；Location / Flash / Preset
//! 三模式只挂占位钮（批次 b 补左栏）。

use std::sync::Arc;

use egui::Vec2;
use image::RgbaImage;
use kz_core::diy::{DiyCardFull, DiyTemplateKind};

/// 编辑器模式（旧版 MODES 四枚）。批次 a 只 [`Mode::Common`] 可选，
/// 其余三枚占位禁用（批次 b 补）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// 单位 / 指令（内嵌模板二选一；与旧版 common + template unit/order 同构）。
    Common(DiyTemplateKind),
    /// 总部（占位）。
    Location,
    /// 闪卡（占位）。
    Flash,
    /// 模板预设（占位）。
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
    /// DIY 卡列表缓存（右栏 DIY 库节计数用；行 UI 与载入 T78 接）。
    pub cards_cache: Vec<DiyCardFull>,
    /// 保存请求挂起（等最新帧到位；`DiyPage::poll` 消费）。
    pub save_requested: bool,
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
}
