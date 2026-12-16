//! 数据分析页 · 参数面持久化（T71，产品 81「每个卡组的参数保存，重开恢复」）。
//!
//! 存档 = **纯参数面**（[`PanelParams`] 全字段 + 目标牌行的可变面 `y/c` + 路线数），
//! 序列化为一张 `SavedState` JSON 存进 user.db `analysis_states`（每卡组一行，
//! kz-store [`kz_store::Store::analysis_state_put`]）。**运行态一律不落库**
//! （`in_flight` / `result` / `gen` / `zoom` / 滚动 / 折叠——T70 交接红线）：恢复 =
//! 写回字段即可，签名 diff 自动后台重算，无需手触发。
//!
//! 形状（与接口契约第 6 册 state 端点同形——GUI 与 HTTP 写同一份 JSON）：
//! ```json
//! {"version":1,"params":{…全字段…},"targets":[{"card_id":"7Z","y":12,"c":1}],"routes_n":1}
//! ```
//! 缺字段按缺省补（`serde(default)`——接口写入的子集 / 未来加字段向后兼容）；
//! `version` ≠ 1 视为不可解析（落默认播种，不 panic）。目标牌只存 `card_id`（=
//! deck.cards 卡码）与 y/c，名称 / 兵种 / 缩略图恢复时按官方数据现解析——卡组改过
//! 之后存档里的 stale 码在恢复时剔除（码不在卡表 = 丢弃该行）。

use serde::{Deserialize, Serialize};

use kz_core::{HandSide, Strategy};

use super::params::{PanelParams, PanelTarget};

/// 存档形状版本（现 = 1；读到更高版本按不可解析处理——落默认播种）。
pub(crate) const STATE_VERSION: u32 = 1;

/// 存档顶层（`analysis_states.params_json` 的形状）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SavedState {
    /// 形状版本（[`STATE_VERSION`]）。
    pub version: u32,
    /// 面板参数（缺省补齐）。
    #[serde(default)]
    pub params: SavedParams,
    /// 目标牌行（只存码 + y/c；缺省 = 无目标）。
    #[serde(default)]
    pub targets: Vec<SavedTarget>,
    /// 路线数（1–6）。
    #[serde(default)]
    pub routes_n: u32,
}

impl SavedState {
    /// 从面板当前态取存档。
    pub(crate) fn from_panel(params: &PanelParams, targets: &[PanelTarget], routes_n: u32) -> Self {
        Self {
            version: STATE_VERSION,
            params: SavedParams::from_panel(params),
            targets: targets
                .iter()
                .map(|t| SavedTarget {
                    card_id: t.code.clone(),
                    y: t.y,
                    c: t.c,
                })
                .collect(),
            routes_n,
        }
    }

    /// 解析存档 JSON（坏 JSON / 版本不符 = None → 调用方落默认播种）。
    pub(crate) fn parse(json: &str) -> Option<Self> {
        let state: Self = serde_json::from_str(json).ok()?;
        (state.version == STATE_VERSION).then_some(state)
    }
}

/// 目标牌行的存档面（码 + 张数 + 阈值；展示字段恢复时按官方数据现解析）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SavedTarget {
    /// 卡码（deck.cards 键；GUI `PanelTarget.code` 同域）。
    pub card_id: String,
    /// 卡组内张数 y。
    pub y: u32,
    /// 阈值 c。
    pub c: u32,
}

/// 面板参数的存档面（字段名 = 接口契约第 6 册 `AnalysisParams` 同表；调度策略 /
/// 先后手存 kz-core 键名字符串 `none|old|new` / `first|second`）。全字段
/// `serde(default)` = 读旧档 / 读接口子集都补缺省。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SavedParams {
    pub m: u32,
    pub x_s: u32,
    pub h_s: u32,
    pub k: u32,
    pub b: u32,
    pub q: f64,
    pub tstar: u32,
    pub cursor: u32,
    pub t1: u32,
    pub t2: u32,
    /// `none` / `old` / `new`。
    pub strategy: String,
    /// `first` / `second`。
    pub primary: String,
    pub retrieval_enabled: bool,
    pub ts: u32,
    pub j: usize,
    pub routes_enabled: bool,
    pub routes: Vec<Vec<u32>>,
}

impl Default for SavedParams {
    fn default() -> Self {
        Self::from_panel(&PanelParams::default())
    }
}

impl SavedParams {
    /// 面板 → 存档（枚举转 kz-core 键名字符串）。
    pub(crate) fn from_panel(p: &PanelParams) -> Self {
        Self {
            m: p.m,
            x_s: p.x_s,
            h_s: p.h_s,
            k: p.k,
            b: p.b,
            q: p.q,
            tstar: p.tstar,
            cursor: p.cursor,
            t1: p.t1,
            t2: p.t2,
            strategy: match p.strategy {
                Strategy::None => "none",
                Strategy::Old => "old",
                Strategy::New => "new",
            }
            .to_owned(),
            primary: match p.primary {
                HandSide::First => "first",
                HandSide::Second => "second",
            }
            .to_owned(),
            retrieval_enabled: p.retrieval_enabled,
            ts: p.ts,
            j: p.j,
            routes_enabled: p.routes_enabled,
            routes: p.routes.clone(),
        }
    }

    /// 存档 → 面板（未知键名 / 越界值按缺省或钳制兜底，不 panic）。
    pub(crate) fn to_panel(&self) -> PanelParams {
        PanelParams {
            m: self.m.clamp(1, 60),
            x_s: self.x_s.clamp(1, 10),
            h_s: self.h_s.clamp(1, 10),
            k: self.k.clamp(1, 10),
            b: self.b.clamp(0, 30),
            q: if (0.01..=0.99).contains(&self.q) {
                self.q
            } else {
                0.9
            },
            tstar: self.tstar.clamp(1, 30),
            cursor: self.cursor.clamp(1, 30),
            t1: self.t1.clamp(1, 30),
            t2: self.t2.clamp(1, 30),
            strategy: match self.strategy.as_str() {
                "none" => Strategy::None,
                "old" => Strategy::Old,
                _ => Strategy::New,
            },
            primary: match self.primary.as_str() {
                "second" => HandSide::Second,
                _ => HandSide::First,
            },
            retrieval_enabled: self.retrieval_enabled,
            ts: self.ts.clamp(1, 30),
            j: self.j,
            routes_enabled: self.routes_enabled,
            routes: self.routes.clone(),
        }
    }
}
