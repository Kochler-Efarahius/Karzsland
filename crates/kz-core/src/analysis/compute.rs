//! 主入口 `compute`（对应 analysis.py「主入口」节）：参数校验、双口径主计算、
//! 组装与自检。
//!
//! 移植面（与 Python 返回 dict 一一对应）：
//! - 参数校验：M ∈ [1,60]（缺省 = validation.totalWithHq，调用方解析为
//!   [`DeckSpec::m_default`]）、cᵢ 钳 [1,yᵢ]（超界写 warnings）、Y > M 抬升、
//!   x_s = clamp(4,1,M)、h_s = clamp(5,1,M−1)、k ∈ [1,10]、b ∈ [0,30]、
//!   q ∈ [0.01,0.99]（Python `or` 语义：0 视为缺省 0.9）、tstar/t/t1/t2 ∈
//!   [1,30] 且 t1>t2 交换、策略 ∈ {new,old,none}、路线**硬上限 6** 条且
//!   len = n、C_ref = max(1, min Σroute)；
//! - 组装：kpi（22 字段）/ series / strategies（F27 换策略复算）/ hands
//!   （(−p,k) 排序前 30）/ margins（F28/F29 swap·thin·bottleneck·β）/
//!   retrieval（F35 + reach 修正 E_Zphys/Cb_phys）/ routes（F36 容斥并集）/
//!   delta（F31）/ 物理成本（F30 E[d]·E_Zphys·Cb_phys）/ S_nat（F26）/
//!   S_cursor·R_cursor；
//! - 三项自检：Σf = 1、S_Z = 1、F20 恒等式 E[Z_s] = H+b+ep+k·(E[D]−1)——
//!   失败**写 warnings 不 panic**（Python 行为："%s Σf≠1" / "%s S_Z≠1" /
//!   "%s F20 不成立"），计算照常返回。
//!
//! Python `deck` 对象解析（cardId→count、卡名、M_default）属调用方职责：本层
//! 输入 [`DeckSpec`]（已按牌组序解析的目标 y 与原始 c）与 [`ComputeParams`]
//! （typed 参数；Python `_num` 的 try/float 兜底对应 `Option::None` → 缺省值，
//! 钳制语义逐调用点照抄）。n > 12 / n > 8 的「计算可能慢」提示照抄 warnings。
//!
//! Python 侧 `lru_cache` 不移植（调用方按需缓存；任务卡原文：性能不够再加）。

use super::combo::clamp01;
use super::dp::series_dp;
use super::hand::{core_for_hand, DrawOf, HandCore};
use super::metrics::{metrics_from_table, Metrics};
use super::retrieval::retrieval_series;
use super::start::{
    expected_mulligan_draws, natural_rate, start_distribution, top_hands, Strategy,
};

/// compute 层错误（对应 Python `{"ok": False, "code": ...}` 提前返回）。
#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    /// 目标为空（Python `"no_targets"`）。
    #[error("请先点选目标卡牌")]
    NoTargets,
}

/// 先后手（Python `"first" / "second"`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandSide {
    /// 先手（H = x_s，ep = 0）。
    First,
    /// 后手（H = h_s，ep = 1）。
    Second,
}

impl HandSide {
    /// Python 侧键名。
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }
}

/// 双口径容器：first / second 各一份（Python `both` / `kpis` 等的键组）。
#[derive(Debug, Clone)]
pub struct PerHand<T> {
    /// 先手（x_s）。
    pub first: T,
    /// 后手（h_s）。
    pub second: T,
}

impl<T> PerHand<T> {
    /// 按先后手取引用。
    #[must_use]
    pub fn get(&self, side: HandSide) -> &T {
        match side {
            HandSide::First => &self.first,
            HandSide::Second => &self.second,
        }
    }

    /// 按先后手取可变引用。
    pub fn get_mut(&mut self, side: HandSide) -> &mut T {
        match side {
            HandSide::First => &mut self.first,
            HandSide::Second => &mut self.second,
        }
    }
}

/// 输入：牌组解析结果（调用方从 deck 对象算好；Python `compute` 的 deck 段）。
#[derive(Debug, Clone)]
pub struct DeckSpec {
    /// M 缺省值（Python `M_default`：validation.totalWithHq 或 Σcounts+hq）。
    pub m_default: u32,
    /// 目标卡牌（已按牌组序解析；顺序 = Python raw_targets 遍历序）。
    pub targets: Vec<TargetSpec>,
}

/// 单个目标卡牌的原始输入（Python targets 循环里的 `item` + 卡牌张数）。
#[derive(Debug, Clone)]
pub struct TargetSpec {
    /// 展示名（Python `card.get("name") or cid`，进 warnings 与 targets 输出）。
    pub label: String,
    /// 卡组内张数 y（Python `max(1, int(count or 1))` 的输入）。
    pub y: u32,
    /// 原始阈值 c（未钳制；Python `item.get("c", 1)`）。
    pub raw_c: u32,
}

/// 输入：分析参数（typed；`None` = Python 缺省路径）。
#[derive(Debug, Clone, Default)]
pub struct ComputeParams {
    /// 牌组总张数覆盖（Python `params["M"]`；缺省用 [`DeckSpec::m_default`]）。
    pub m: Option<u32>,
    /// 先手手牌数（缺省 4）。
    pub x_s: Option<u32>,
    /// 后手手牌数（缺省 5）。
    pub h_s: Option<u32>,
    /// 每回合额外抽 k（缺省 1）。
    pub k: Option<u32>,
    /// 起手附加抽 b（缺省 0）。
    pub b: Option<u32>,
    /// 分位数 q（缺省 0.9；Python `or` 语义：Some(0.0) 亦回缺省）。
    pub q: Option<f64>,
    /// 目标回合 t*（缺省 4）。
    pub tstar: Option<u32>,
    /// 游标回合 t（缺省 1；S_cursor / R_cursor 读数位）。
    pub cursor: Option<u32>,
    /// 窗口左端 t1（缺省 2；> t2 时交换）。
    pub t1: Option<u32>,
    /// 窗口右端 t2（缺省 5）。
    pub t2: Option<u32>,
    /// 调度策略（缺省 new）。
    pub strategy: Option<Strategy>,
    /// 主口径先后手（缺省 first；只影响 params 回显，两手恒全算）。
    pub primary: Option<HandSide>,
    /// 是否启用检索段（Python `retrievalEnabled`）。
    pub retrieval_enabled: bool,
    /// 检索发生回合 ts（缺省 3；启用时钳 [1,30]）。
    pub ts: Option<u32>,
    /// 检索拿取的目标种类 j（缺省 0；启用时钳 [0, n−1]）。
    pub j: Option<u32>,
    /// 是否启用多路线（Python `routesEnabled`）。
    pub routes_enabled: bool,
    /// 路线（各目标种的配额向量；**硬上限 6** 条，len ≠ n 丢弃）。
    pub routes: Vec<Vec<u32>>,
}

/// 钳制后的单目标（Python targets 列表条目的 y/c 部分；label 进 warnings）。
#[derive(Debug, Clone)]
pub struct Target {
    /// 展示名。
    pub label: String,
    /// 卡组内张数 y（≥ 1）。
    pub y: u32,
    /// 钳制后阈值 c ∈ [1, y]。
    pub c: u32,
}

/// kpi 读数（Python `kpis[p]` 的 22 键，字段名对应见各 docstring）。
#[derive(Debug, Clone, Default)]
pub struct Kpi {
    /// 完成回合阈值（`T_c`）。
    pub t_c: i64,
    /// 序列长度（`Z_D`）。
    pub z_d: usize,
    /// 调度补抽期望（`E_d` = H − Σ E[min(rᵢ,cᵢ)]；F30 前半）。
    pub e_d: f64,
    /// 完成回合期望（`E_D`；F13）。
    pub e_d_completion: f64,
    /// σ（`sigma`）。
    pub sigma: f64,
    /// CV。
    pub cv: f64,
    /// 完成时累计净抽牌期望（`E_Zs`；F16）。
    pub e_zs: f64,
    /// 物理成本期望（`E_Zphys` = E_Zs + E_d [+ 检索 reach]；F30 后半）。
    pub e_zphys: f64,
    /// η_D。
    pub eta_d: f64,
    /// η_Z。
    pub eta_z: f64,
    /// η_Z*。
    pub eta_z_star: f64,
    /// C_b（对 C_ref）。
    pub cb: f64,
    /// 物理成本膨胀（`Cb_phys` = (E_Zphys − Σcs)/Σcs）。
    pub cb_phys: f64,
    /// 分位回合（`t_q`）。
    pub t_q: usize,
    /// 尾部条件期望（`CTE`）。
    pub cte: f64,
    /// S_t*。
    pub s_tstar: f64,
    /// R_t*。
    pub r_tstar: f64,
    /// 窗口概率。
    pub window_prob: f64,
    /// miss = 1 − S_t*。
    pub miss: f64,
    /// 天胡率（`S_nat`；F26）。
    pub s_nat: f64,
    /// 游标处达标率（`S_cursor`）。
    pub s_cursor: f64,
    /// 游标处条件剩余（`R_cursor`）。
    pub r_cursor: f64,
}

/// 序列输出（Python `series[p]`；S/f/h/R 均自下标 1 起，长度 = Z_D）。
#[derive(Debug, Clone, Default)]
pub struct SeriesOut {
    /// 回合序号 1..=Z_D（`t`）。
    pub t: Vec<i64>,
    /// 累计达标率 S_t。
    pub s: Vec<f64>,
    /// 单回合达标率 f_t。
    pub f: Vec<f64>,
    /// 风险率 h_t。
    pub h: Vec<f64>,
    /// 条件剩余 R_t^rem。
    pub r: Vec<f64>,
    /// 累计净抽牌 L(t)（整数字段）。
    pub l: Vec<i64>,
}

/// 策略对比单点（Python `strategies[p][st]`）。
#[derive(Debug, Clone, Copy, Default)]
pub struct StrategyPoint {
    /// 完成回合期望 E_D。
    pub e_d: f64,
    /// S_t*。
    pub s_tstar: f64,
}

/// 三策略对比（Python `strategies[p]`，键 none/old/new）。
#[derive(Debug, Clone, Copy, Default)]
pub struct Strategies {
    /// 不调度。
    pub none: StrategyPoint,
    /// 旧版全留。
    pub old: StrategyPoint,
    /// 当前规则。
    pub new: StrategyPoint,
}

/// 起手分布图表条目（Python `hands[p]`）。
#[derive(Debug, Clone)]
pub struct HandRow {
    /// 手牌向量 k。
    pub k: Vec<u32>,
    /// 概率 p。
    pub p: f64,
}

/// 换牌边际单行（Python `margins[p].swaps[i]`；None = JSON null）。
#[derive(Debug, Clone, Copy)]
pub struct SwapRow {
    /// 目标下标。
    pub i: usize,
    /// E_D 改善（base − 加一张后）。
    pub delta: Option<f64>,
    /// S_t* 变化（加一张后 − base）。
    pub s_delta: Option<f64>,
}

/// 减薄边际（Python `margins[p].thin`；M−1 < Y 或 M−Y < 1 时 None）。
#[derive(Debug, Clone, Copy)]
pub struct ThinRow {
    /// E_D 改善（base − M−1 后）。
    pub delta: f64,
    /// S_t* 变化（M−1 后 − base）。
    pub s_delta: f64,
}

/// 瓶颈单行（Python `margins[p].bottlenecks[i]`）。
#[derive(Debug, Clone, Copy)]
pub struct BottleneckRow {
    /// 目标下标。
    pub i: usize,
    /// E_D 恶化（cᵢ+1 后 − base；cᵢ = yᵢ 时 None）。
    pub b: Option<f64>,
    /// 归一化瓶颈 β = B/ΣB（B None 或 ΣB = 0 时 None）。
    pub beta: Option<f64>,
}

/// 边际分析（Python `margins[p]`；F28/F29）。
#[derive(Debug, Clone)]
pub struct Margins {
    /// 逐目标 +1 张换牌边际。
    pub swaps: Vec<SwapRow>,
    /// 全局减一张薄牌边际。
    pub thin: Option<ThinRow>,
    /// 逐目标提阈值瓶颈。
    pub bottlenecks: Vec<BottleneckRow>,
}

/// 检索单手序列（Python `retrieval.series[p]`）。
#[derive(Debug, Clone)]
pub struct RetrievalSeries {
    /// 无检索基线（= 主口径 S，含下标 0 占位）。
    pub baseline: Vec<f64>,
    /// 检索后序列（Python `"search"`；ts/j 防御分支不可达，恒 Some）。
    pub search: Option<Vec<f64>>,
}

/// 检索段输出（Python `retrieval`；关闭时仅 `enabled = false`，其余 None）。
#[derive(Debug, Clone)]
pub struct RetrievalOut {
    /// 是否启用。
    pub enabled: bool,
    /// 钳制后 ts（启用时 Some）。
    pub ts: Option<u32>,
    /// 钳制后 j（启用时 Some）。
    pub j: Option<u32>,
    /// 双手序列（启用时 Some）。
    pub series: Option<PerHand<RetrievalSeries>>,
}

/// 单手路线并集结果（Python `routes.union[p]` = met + S/f 回填）。
#[derive(Debug, Clone)]
pub struct UnionHand {
    /// 并集序列指标（C_ref 口径）。
    pub met: Metrics,
    /// 容斥并集 S^any（下标 0 恒 0）。
    pub s: Vec<f64>,
    /// 并集单回合增量 f^any。
    pub f: Vec<f64>,
}

/// 多路线段输出（Python `routes_out`；F36 容斥）。
#[derive(Debug, Clone)]
pub struct RoutesOut {
    /// 生效路线（截断/过滤后）。
    pub routes: Vec<Vec<u32>>,
    /// 配额参考 = max(1, min Σroute)。
    pub c_ref: u32,
    /// 双手并集指标。
    pub union: PerHand<UnionHand>,
    /// Python `routes.series` 视图（= union.s 的镜像，键 first/second）。
    pub series: PerHand<Vec<f64>>,
}

/// 先后手差（Python `delta`；F31）。
#[derive(Debug, Clone, Copy, Default)]
pub struct Delta {
    /// E_D（先 − 后）。
    pub e_d: f64,
    /// S_t*（先 − 后）。
    pub s_tstar: f64,
}

/// 钳制后参数回显（Python 返回 dict 的 `params` 键）。
#[derive(Debug, Clone)]
pub struct ResolvedParams {
    /// 主口径先后手。
    pub primary: HandSide,
    /// 先手手牌数。
    pub x_s: u32,
    /// 后手手牌数。
    pub h_s: u32,
    /// k。
    pub k: u32,
    /// b。
    pub b: u32,
    /// q。
    pub q: f64,
    /// t*。
    pub tstar: u32,
    /// 游标 t。
    pub cursor: u32,
    /// t1。
    pub t1: u32,
    /// t2。
    pub t2: u32,
    /// 策略。
    pub strategy: Strategy,
    /// 检索开关。
    pub retrieval_enabled: bool,
    /// 钳制后 ts（未启用为 None，Python 同）。
    pub ts: Option<u32>,
    /// 钳制后 j（未启用为 None）。
    pub j: Option<u32>,
    /// 路线开关。
    pub routes_enabled: bool,
    /// 生效路线。
    pub routes: Vec<Vec<u32>>,
}

/// `compute` 的完整产出（Python 返回 dict；`ok: true` 由 `Ok` 变体承担）。
#[derive(Debug, Clone)]
pub struct ComputeOutput {
    /// 钳制/抬升后牌组总张数（`M`）。
    pub m: u32,
    /// 目标总张数（`Y`）。
    pub y: u32,
    /// 钳制后目标（`targets`；label = 卡名/卡号，y/c 为钳制值）。
    pub targets: Vec<Target>,
    /// 参数回显（`params`）。
    pub params: ResolvedParams,
    /// 双手 kpi（`kpi`）。
    pub kpi: PerHand<Kpi>,
    /// 双手序列（`series`）。
    pub series: PerHand<SeriesOut>,
    /// 策略对比（`strategies`）。
    pub strategies: PerHand<Strategies>,
    /// 起手分布图表（`hands`，各前 30）。
    pub hands: PerHand<Vec<HandRow>>,
    /// 先后手差（`delta`）。
    pub delta: Delta,
    /// 边际（`margins`）。
    pub margins: PerHand<Margins>,
    /// 检索（`retrieval`）。
    pub retrieval: RetrievalOut,
    /// 多路线（`routes`；未启用/全被过滤为 None）。
    pub routes: Option<RoutesOut>,
    /// warnings（c 截断 / Y 抬升 / n 较慢 / 三项自检失败）。
    pub warnings: Vec<String>,
}

/// 复算共用的引擎参数包（compute 内部；对应 Python 局部变量组）。
struct EngineCfg {
    m: u32,
    y: u32,
    ys: Vec<u32>,
    cs: Vec<u32>,
    k: u32,
    b: u32,
    q: f64,
    tstar: u32,
    t1: u32,
    t2: u32,
    strategy: Strategy,
    c_ref: Option<u32>,
}

/// 回合抽牌曲线（core_for_hand / 检索 / 路线三处同款构造）。
fn draw_of_for(k: u32, b: u32, ep: u32, hand_h: u32, m: u32) -> DrawOf {
    if k == 1 && b == 0 {
        DrawOf::Linear { ep }
    } else {
        DrawOf::Cumulative {
            b,
            ep,
            k,
            cap: m.saturating_sub(hand_h),
        }
    }
}

/// 完成回合阈值 Z_D（[`core_for_hand`] 内联公式；路线段需先算 Z_D 再调
/// series_dp，故抽出同款逻辑——两处必须保持一致）。
fn z_d_of(t_c: i64, hand_h: u32, ep: u32, k: u32, b: u32) -> usize {
    let raw = if k == 1 && b == 0 {
        let v = if ep == 0 {
            t_c - i64::from(hand_h) + 1
        } else {
            t_c - i64::from(hand_h)
        };
        v.max(1)
    } else {
        // float 除法 + ceil 照抄（1 + ceil((T_c−H−b−ep)/k)）
        let v = 1
            + ((t_c - i64::from(hand_h) - i64::from(b) - i64::from(ep)) as f64
                / i64::from(k) as f64)
                .ceil() as i64;
        v.max(1)
    };
    raw.max(1) as usize
}

/// 主入口：参数校验 + 双口径计算 + 组装 + 自检（analysis.py `compute`）。
///
/// # Errors
/// 目标列表为空时返回 [`AnalysisError::NoTargets`]（Python `"no_targets"`）。
pub fn compute(deck: &DeckSpec, params: &ComputeParams) -> Result<ComputeOutput, AnalysisError> {
    let mut warnings: Vec<String> = Vec::new();

    // ---- 目标解析（c 钳 [1, y]，超界警告；空 → no_targets）----
    if deck.targets.is_empty() {
        return Err(AnalysisError::NoTargets);
    }
    let mut targets: Vec<Target> = Vec::with_capacity(deck.targets.len());
    for t in &deck.targets {
        let y = t.y.max(1);
        let c = t.raw_c.clamp(1, y);
        if t.raw_c > c {
            warnings.push(format!(
                "{} 的 c={} 超过卡组内张数 y={}，已按公式上限截断",
                t.label, t.raw_c, y
            ));
        }
        targets.push(Target {
            label: t.label.clone(),
            y,
            c,
        });
    }
    let ys: Vec<u32> = targets.iter().map(|t| t.y).collect();
    let cs: Vec<u32> = targets.iter().map(|t| t.c).collect();
    let n = targets.len();
    let y_total: u32 = ys.iter().sum();

    // ---- M 钳制与 Y 抬升（顺序照抄：n>12 → Y>M 抬升 | n>8 提示）----
    let mut m = params.m.unwrap_or(deck.m_default).clamp(1, 60);
    if n > 12 {
        warnings.push(format!(
            "目标种类较多（{n} 种），计算可能需要数分钟甚至更久"
        ));
    }
    if y_total > m {
        m = y_total;
        warnings.push(format!("目标总张数 Y={y_total} 超过 M，M 已按 Y 抬升"));
    } else if n > 8 {
        warnings.push(format!("目标种类较多（{n} 种），计算可能明显变慢"));
    }

    // ---- 参数钳制（_num 各调用点缺省值/上下界照抄）----
    let x_s = params.x_s.unwrap_or(4).clamp(1, m);
    let h_s = params.h_s.unwrap_or(5).clamp(1, m.saturating_sub(1).max(1));
    let k = params.k.unwrap_or(1).clamp(1, 10);
    let b = params.b.unwrap_or(0).clamp(0, 30);
    // Python `float(params.get("q", 0.9) or 0.9)`：0 为 falsy 回缺省
    let q = params
        .q
        .filter(|&v| v != 0.0)
        .unwrap_or(0.9)
        .clamp(0.01, 0.99);
    let tstar = params.tstar.unwrap_or(4).clamp(1, 30);
    let cursor = params.cursor.unwrap_or(1).clamp(1, 30);
    let mut t1 = params.t1.unwrap_or(2).clamp(1, 30);
    let mut t2 = params.t2.unwrap_or(5).clamp(1, 30);
    if t1 > t2 {
        std::mem::swap(&mut t1, &mut t2);
    }
    let strategy = params.strategy.unwrap_or(Strategy::New);
    let primary = params.primary.unwrap_or(HandSide::First);

    // ---- 多路线入参（硬上限 6；len ≠ n 丢弃；0 值分量合法）----
    let mut routes: Vec<Vec<u32>> = Vec::new();
    if params.routes_enabled {
        for r in params.routes.iter().take(6) {
            if r.len() != n {
                continue;
            }
            routes.push(r.clone());
        }
    }
    let c_ref: Option<u32> = if routes.is_empty() {
        None
    } else {
        Some(
            routes
                .iter()
                .map(|r| r.iter().sum::<u32>())
                .min()
                .unwrap_or(0)
                .max(1),
        )
    };

    let cfg = EngineCfg {
        m,
        y: y_total,
        ys: ys.clone(),
        cs: cs.clone(),
        k,
        b,
        q,
        tstar,
        t1,
        t2,
        strategy,
        c_ref,
    };

    // ---- 主计算：先手 + 后手（need_hands=true：hands / 检索层要 A）----
    let both = PerHand {
        first: core_for_hand(
            m, y_total, &ys, &cs, x_s, 0, k, b, strategy, q, tstar, t1, t2, c_ref, true,
        ),
        second: core_for_hand(
            m, y_total, &ys, &cs, h_s, 1, k, b, strategy, q, tstar, t1, t2, c_ref, true,
        ),
    };

    // ---- 调度策略对比（need_hands=false）----
    let strategies = PerHand {
        first: strategies_for(&cfg, x_s, 0),
        second: strategies_for(&cfg, h_s, 1),
    };

    // ---- 起手分布图表（(−p, k) 排序前 30）----
    let hands = PerHand {
        first: hands_rows(&both.first),
        second: hands_rows(&both.second),
    };

    // ---- 边际（F28/F29；base = 主口径 E_D / S_t*）----
    let margins = PerHand {
        first: margins_for(
            &cfg,
            x_s,
            0,
            both.first.met.e_d_completion,
            both.first.met.s_tstar,
        ),
        second: margins_for(
            &cfg,
            h_s,
            1,
            both.second.met.e_d_completion,
            both.second.met.s_tstar,
        ),
    };

    // ---- 物理成本（F30 后半）：E_d → E_Zphys = E_Zs + E_d → Cb_phys ----
    let cs_sum = cs.iter().sum::<u32>();
    let mut phys = PerHand {
        first: phys_row(m, y_total, &ys, &cs, x_s, &both.first, cs_sum),
        second: phys_row(m, y_total, &ys, &cs, h_s, &both.second, cs_sum),
    };

    // ---- 检索（F35）：序列 + reach 修正 E_Zphys / Cb_phys ----
    let mut retrieval = RetrievalOut {
        enabled: params.retrieval_enabled,
        ts: None,
        j: None,
        series: None,
    };
    if params.retrieval_enabled {
        let ts = params.ts.unwrap_or(3).clamp(1, 30);
        let j = params.j.unwrap_or(0).clamp(0, (n - 1) as u32);
        let series = PerHand {
            first: retrieval_for_hand(&cfg, x_s, 0, &both.first, ts, j),
            second: retrieval_for_hand(&cfg, h_s, 1, &both.second, ts, j),
        };
        for side in [HandSide::First, HandSide::Second] {
            let core = both.get(side);
            // reach = 1 − S[ts−1]（1 ≤ ts ≤ Z_D；越界 0）
            let reach = if ts >= 1 && (ts as usize) <= core.met.z_d {
                1.0 - core.s[(ts - 1) as usize]
            } else {
                0.0
            };
            let p = phys.get_mut(side);
            p.e_zphys += reach;
            p.cb_phys = if cs_sum != 0 {
                (p.e_zphys - f64::from(cs_sum)) / f64::from(cs_sum)
            } else {
                0.0
            };
        }
        retrieval.ts = Some(ts);
        retrieval.j = Some(j);
        retrieval.series = Some(series);
    }

    // ---- 多路线容斥（F36）----
    let routes_out = if routes.is_empty() {
        None
    } else {
        // c_keep = 各维在全部路线内的最大值（调度保留规则）
        let c_keep: Vec<u32> = (0..n)
            .map(|i| routes.iter().map(|r| r[i]).max().unwrap_or(0))
            .collect();
        let c_ref_v = c_ref.unwrap_or(0); // routes 非空 ⇒ c_ref 必为 Some
        let union = PerHand {
            first: routes_union(&cfg, &routes, &c_keep, x_s, 0),
            second: routes_union(&cfg, &routes, &c_keep, h_s, 1),
        };
        let series = PerHand {
            first: union.first.s.clone(),
            second: union.second.s.clone(),
        };
        Some(RoutesOut {
            routes,
            c_ref: c_ref_v,
            union,
            series,
        })
    };

    // ---- 序列输出 / 游标 / kpi ----
    let series = PerHand {
        first: series_out(&both.first),
        second: series_out(&both.second),
    };
    let kpi = PerHand {
        first: kpi_row(
            m,
            y_total,
            &ys,
            &cs,
            x_s,
            &both.first,
            &phys.first,
            cursor as usize,
        ),
        second: kpi_row(
            m,
            y_total,
            &ys,
            &cs,
            h_s,
            &both.second,
            &phys.second,
            cursor as usize,
        ),
    };

    // ---- 自检（失败写 warnings，不 panic）----
    for (side, hand_h) in [(HandSide::First, x_s), (HandSide::Second, h_s)] {
        let core = both.get(side);
        let p = side.key();
        let sum_f: f64 = core.f[1..].iter().sum();
        if (sum_f - 1.0).abs() > 1e-6 {
            warnings.push(format!("{p} Σf≠1"));
        }
        if let Some(&s_z) = core.s.last() {
            if (s_z - 1.0).abs() > 1e-9 {
                warnings.push(format!("{p} S_Z≠1"));
            }
        }
        // F20：E[Z_s] = H + b + ep + k·(E[D] − 1)（线性抽牌恒等式）
        let f20 = f64::from(hand_h)
            + f64::from(core.b)
            + f64::from(core.ep)
            + f64::from(core.k) * (core.met.e_d_completion - 1.0);
        if (core.met.e_zs - f20).abs() > 1e-6 {
            warnings.push(format!("{p} F20 不成立"));
        }
    }

    // ---- delta（F31）----
    let delta = Delta {
        e_d: kpi.first.e_d_completion - kpi.second.e_d_completion,
        s_tstar: kpi.first.s_tstar - kpi.second.s_tstar,
    };

    let params_out = ResolvedParams {
        primary,
        x_s,
        h_s,
        k,
        b,
        q,
        tstar,
        cursor,
        t1,
        t2,
        strategy,
        retrieval_enabled: params.retrieval_enabled,
        ts: retrieval.ts,
        j: retrieval.j,
        routes_enabled: params.routes_enabled,
        routes: routes_out
            .as_ref()
            .map_or_else(Vec::new, |r| r.routes.clone()),
    };

    Ok(ComputeOutput {
        m,
        y: y_total,
        targets,
        params: params_out,
        kpi,
        series,
        strategies,
        hands,
        delta,
        margins,
        retrieval,
        routes: routes_out,
        warnings,
    })
}

/// 策略对比（Python strategies 段：none/old/new 各跑一遍 core_for_hand）。
fn strategies_for(cfg: &EngineCfg, hand_h: u32, ep: u32) -> Strategies {
    let run = |st: Strategy| {
        let m2 = core_for_hand(
            cfg.m, cfg.y, &cfg.ys, &cfg.cs, hand_h, ep, cfg.k, cfg.b, st, cfg.q, cfg.tstar, cfg.t1,
            cfg.t2, cfg.c_ref, false,
        );
        StrategyPoint {
            e_d: m2.met.e_d_completion,
            s_tstar: m2.met.s_tstar,
        }
    };
    Strategies {
        none: run(Strategy::None),
        old: run(Strategy::Old),
        new: run(Strategy::New),
    }
}

/// 起手分布图表行（Python hands 段：sorted(A)[:30]）。
fn hands_rows(core: &HandCore) -> Vec<HandRow> {
    match core.a.as_ref() {
        Some(a) => top_hands(a, 30)
            .into_iter()
            .map(|(kk, pp)| HandRow { k: kk, p: pp })
            .collect(),
        // 主口径恒 need_hands=true；防御式空表
        None => Vec::new(),
    }
}

/// 边际分析（Python margins 段；`base_ed`/`base_sts` = 主口径 E_D / S_t*）。
fn margins_for(cfg: &EngineCfg, hand_h: u32, ep: u32, base_ed: f64, base_sts: f64) -> Margins {
    let n = cfg.ys.len();
    // swap：逐目标 ysᵢ+1（需 M − Y ≥ 1）
    let mut swaps = Vec::with_capacity(n);
    for i in 0..n {
        if i64::from(cfg.m) - i64::from(cfg.y) >= 1 {
            let mut ys2 = cfg.ys.clone();
            ys2[i] += 1;
            let m2 = core_for_hand(
                cfg.m,
                cfg.y + 1,
                &ys2,
                &cfg.cs,
                hand_h,
                ep,
                cfg.k,
                cfg.b,
                cfg.strategy,
                cfg.q,
                cfg.tstar,
                cfg.t1,
                cfg.t2,
                cfg.c_ref,
                false,
            );
            swaps.push(SwapRow {
                i,
                delta: Some(base_ed - m2.met.e_d_completion),
                s_delta: Some(m2.met.s_tstar - base_sts),
            });
        } else {
            swaps.push(SwapRow {
                i,
                delta: None,
                s_delta: None,
            });
        }
    }
    // thin：M−1 ≥ Y 且 M − Y ≥ 1（整数比较 ⟺ M > Y 且 M − Y ≥ 1）
    let thin = if i64::from(cfg.m) > i64::from(cfg.y) && i64::from(cfg.m) - i64::from(cfg.y) >= 1 {
        let m3 = core_for_hand(
            cfg.m - 1,
            cfg.y,
            &cfg.ys,
            &cfg.cs,
            hand_h,
            ep,
            cfg.k,
            cfg.b,
            cfg.strategy,
            cfg.q,
            cfg.tstar,
            cfg.t1,
            cfg.t2,
            cfg.c_ref,
            false,
        );
        Some(ThinRow {
            delta: base_ed - m3.met.e_d_completion,
            s_delta: m3.met.s_tstar - base_sts,
        })
    } else {
        None
    };
    // bottleneck：逐目标 csᵢ+1（需 cᵢ+1 ≤ yᵢ，整数比较 ⟺ cᵢ < yᵢ）
    let mut bottlenecks = Vec::with_capacity(n);
    for i in 0..n {
        if cfg.cs[i] < cfg.ys[i] {
            let mut cs2 = cfg.cs.clone();
            cs2[i] += 1;
            let m4 = core_for_hand(
                cfg.m,
                cfg.y,
                &cfg.ys,
                &cs2,
                hand_h,
                ep,
                cfg.k,
                cfg.b,
                cfg.strategy,
                cfg.q,
                cfg.tstar,
                cfg.t1,
                cfg.t2,
                cfg.c_ref,
                false,
            );
            bottlenecks.push(BottleneckRow {
                i,
                b: Some(m4.met.e_d_completion - base_ed),
                beta: None,
            });
        } else {
            bottlenecks.push(BottleneckRow {
                i,
                b: None,
                beta: None,
            });
        }
    }
    let total_b: f64 = bottlenecks.iter().filter_map(|x| x.b).sum();
    for x in &mut bottlenecks {
        x.beta = match x.b {
            Some(bv) if total_b != 0.0 => Some(bv / total_b),
            _ => None,
        };
    }
    Margins {
        swaps,
        thin,
        bottlenecks,
    }
}

/// 物理成本行（Python compute 物理成本段；参数面对照 Python 段落变量）。
#[allow(clippy::too_many_arguments)]
fn phys_row(
    m: u32,
    y: u32,
    ys: &[u32],
    cs: &[u32],
    hand_h: u32,
    core: &HandCore,
    cs_sum: u32,
) -> PhysRow {
    let e_d = expected_mulligan_draws(m, y, ys, cs, hand_h);
    let e_zphys = core.met.e_zs + e_d;
    let cb_phys = if cs_sum != 0 {
        (e_zphys - f64::from(cs_sum)) / f64::from(cs_sum)
    } else {
        0.0
    };
    PhysRow {
        e_d,
        e_zphys,
        cb_phys,
    }
}

/// 物理成本中间行（E_d / E_Zphys / Cb_phys；检索段会改写后两者）。
struct PhysRow {
    e_d: f64,
    e_zphys: f64,
    cb_phys: f64,
}

/// 检索单手序列（Python retrieval 段循环体；主口径恒有 A，None 分支防御）。
fn retrieval_for_hand(
    cfg: &EngineCfg,
    hand_h: u32,
    ep: u32,
    core: &HandCore,
    ts: u32,
    j: u32,
) -> RetrievalSeries {
    // baseline = [0.0] + S[1..]（= series_dp 产出的整表，含下标 0 占位）
    let baseline = core.s.clone();
    let search = core.a.as_ref().and_then(|a| {
        let draw = draw_of_for(cfg.k, cfg.b, ep, hand_h, cfg.m);
        retrieval_series(
            cfg.m,
            hand_h,
            &cfg.ys,
            &cfg.cs,
            a,
            core.met.z_d,
            &draw,
            ts,
            j as usize,
        )
    });
    RetrievalSeries { baseline, search }
}

/// 单手路线容斥并集（Python routes 段循环体；F36）。
fn routes_union(
    cfg: &EngineCfg,
    routes: &[Vec<u32>],
    c_keep: &[u32],
    hand_h: u32,
    ep: u32,
) -> UnionHand {
    let n = cfg.ys.len();
    // 并集口径 T_c = max(M − yᵢ + c_keepᵢ)
    let t_c: i64 = (0..n)
        .map(|i| i64::from(cfg.m) - i64::from(cfg.ys[i]) + i64::from(c_keep[i]))
        .max()
        .unwrap_or(i64::from(cfg.m));
    let z_d = z_d_of(t_c, hand_h, ep, cfg.k, cfg.b);
    let draw = draw_of_for(cfg.k, cfg.b, ep, hand_h, cfg.m);
    // 容斥：mask 1..2^r（routes ≤ 6，安全）；cJ = 各维在选中路线内的最大值；
    // 调度保留层恒 c_keep（cs_sched）
    let mut subs: Vec<(u32, Vec<f64>)> = Vec::new();
    for mask in 1u32..(1u32 << routes.len()) {
        let c_j: Vec<u32> = (0..n)
            .map(|idx| {
                routes
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1u32 << i) != 0)
                    .map(|(_, r)| r[idx])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let (s, _f) = series_dp(
            cfg.m,
            cfg.y,
            &cfg.ys,
            &c_j,
            hand_h,
            cfg.strategy,
            &draw,
            z_d,
            Some(c_keep),
        );
        subs.push((mask, s));
    }
    // ±S 累加（mask 升序，t 升序），再逐项钳制
    let mut s_any = vec![0.0; z_d + 1];
    for (mask, s) in &subs {
        let sign = if mask.count_ones() % 2 == 1 {
            1.0
        } else {
            -1.0
        };
        for (t, slot) in s_any.iter_mut().enumerate().skip(1) {
            *slot += sign * s[t];
        }
    }
    let s_any: Vec<f64> = s_any.into_iter().map(clamp01).collect();
    let mut f_any = vec![0.0; z_d + 1];
    if z_d >= 1 {
        f_any[1] = s_any[1];
        for t in 2..=z_d {
            f_any[t] = (s_any[t] - s_any[t - 1]).max(0.0);
        }
    }
    let met = metrics_from_table(
        &s_any, &f_any, hand_h, ep, cfg.k, cfg.b, t_c, cfg.q, cfg.tstar, cfg.t1, cfg.t2, cfg.c_ref,
    );
    UnionHand {
        met,
        s: s_any,
        f: f_any,
    }
}

/// 序列输出（Python series 段：t/S/f/h/R 自下标 1 起 + L）。
fn series_out(core: &HandCore) -> SeriesOut {
    let z_d = core.met.z_d;
    SeriesOut {
        t: (1..=z_d).map(|t| t as i64).collect(),
        s: core.s[1..].to_vec(),
        f: core.f[1..].to_vec(),
        h: core.met.hazard[1..].to_vec(),
        r: core.met.r_rem[1..].to_vec(),
        l: core.met.l_series.clone(),
    }
}

/// kpi 组装（Python kpis 段 + S_nat 补充 + 游标读数；参数面同上）。
#[allow(clippy::too_many_arguments)]
fn kpi_row(
    m: u32,
    y: u32,
    ys: &[u32],
    cs: &[u32],
    hand_h: u32,
    core: &HandCore,
    phys: &PhysRow,
    cursor: usize,
) -> Kpi {
    let met = &core.met;
    // Python：S[cursor] if 1 <= cursor < len(S) else 1.0（cursor 已钳 ≥ 1）
    let s_cursor = if cursor < core.s.len() {
        core.s[cursor]
    } else {
        1.0
    };
    let r_cursor = if cursor < met.r_rem.len() {
        met.r_rem[cursor]
    } else {
        1.0
    };
    let s_nat = natural_rate(&start_distribution(m, y, ys, hand_h), cs);
    Kpi {
        t_c: met.t_c,
        z_d: met.z_d,
        e_d: phys.e_d,
        e_d_completion: met.e_d_completion,
        sigma: met.sigma,
        cv: met.cv,
        e_zs: met.e_zs,
        e_zphys: phys.e_zphys,
        eta_d: met.eta_d,
        eta_z: met.eta_z,
        eta_z_star: met.eta_z_star,
        cb: met.cb,
        cb_phys: phys.cb_phys,
        t_q: met.t_q,
        cte: met.cte,
        s_tstar: met.s_tstar,
        r_tstar: met.r_tstar,
        window_prob: met.window_prob,
        miss: met.miss,
        s_nat,
        s_cursor,
        r_cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(ys: &[u32], raw_cs: &[u32]) -> DeckSpec {
        DeckSpec {
            m_default: ys.iter().sum::<u32>() + 1,
            targets: (0..raw_cs.len())
                .map(|i| TargetSpec {
                    label: format!("牌{i:03}"),
                    y: ys[i],
                    raw_c: raw_cs[i],
                })
                .collect(),
        }
    }

    /// 目标为空 → NoTargets（Python no_targets）。
    #[test]
    fn empty_targets_error() {
        let d = DeckSpec {
            m_default: 5,
            targets: vec![],
        };
        assert!(matches!(
            compute(&d, &ComputeParams::default()),
            Err(AnalysisError::NoTargets)
        ));
    }

    /// c 钳制 + 截断警告（旧库 test_c_above_y_gets_warning_and_clamped）。
    #[test]
    fn c_above_y_clamped_with_warning() {
        let out = compute(&deck(&[4, 3], &[7, 1]), &ComputeParams::default()).expect("compute ok");
        assert_eq!(out.targets.iter().map(|t| t.c).collect::<Vec<_>>(), [4, 1]);
        assert!(
            out.warnings.iter().any(|w| w.contains("截断")),
            "warnings = {:?}",
            out.warnings
        );
    }

    /// Y > M 抬升 + 抬升警告（旧库 test_y_over_m_gets_warning）。
    #[test]
    fn y_over_m_lifted_with_warning() {
        let p = ComputeParams {
            m: Some(5),
            ..ComputeParams::default()
        };
        let out = compute(&deck(&[4, 4], &[2, 2]), &p).expect("compute ok");
        assert_eq!(out.m, 8);
        assert!(
            out.warnings.iter().any(|w| w.contains("抬升")),
            "warnings = {:?}",
            out.warnings
        );
    }

    /// 正常算例：warnings 为空、双手 kpi 齐备、Σf = 1、S_Z = 1（自检通过）。
    #[test]
    fn healthy_case_no_warnings() {
        let out =
            compute(&deck(&[4, 3, 1], &[2, 1, 1]), &ComputeParams::default()).expect("compute ok");
        assert!(out.warnings.is_empty(), "warnings = {:?}", out.warnings);
        assert_eq!(out.m, 9);
        assert_eq!(out.y, 8);
        assert_eq!(out.kpi.first.z_d, out.series.first.s.len());
        for side in [HandSide::First, HandSide::Second] {
            let ser = out.series.get(side);
            let total: f64 = ser.f.iter().sum();
            assert!((total - 1.0).abs() < 1e-9, "Σf = {total}");
            assert_eq!(*ser.s.last().expect("非空"), 1.0);
        }
        // delta = 先 − 后
        assert_eq!(
            out.delta.e_d,
            out.kpi.first.e_d_completion - out.kpi.second.e_d_completion
        );
        // params 回显缺省值
        assert_eq!(out.params.x_s, 4);
        assert_eq!(out.params.h_s, 5);
        assert_eq!(out.params.strategy, Strategy::New);
        assert!(!out.params.retrieval_enabled);
        assert!(out.routes.is_none());
        assert!(!out.retrieval.enabled);
        assert!(out.retrieval.series.is_none());
    }

    /// 路线硬上限 6：传入 7 条只取前 6；len ≠ n 的被丢弃。
    #[test]
    fn routes_hard_cap_six() {
        let routes: Vec<Vec<u32>> = (0..7).map(|i| vec![1, 1, i, 1]).collect();
        let p = ComputeParams {
            routes_enabled: true,
            routes,
            ..ComputeParams::default()
        };
        let out = compute(&deck(&[4, 4, 2, 1], &[1, 1, 1, 1]), &p).expect("compute ok");
        let r = out.routes.expect("routes 启用应有输出");
        assert_eq!(r.routes.len(), 6);
        assert_eq!(r.routes[0], [1, 1, 0, 1]);
        // C_ref = max(1, min Σroute)：各路线 Σ = 3+i，i=0..5 → min 3
        assert_eq!(r.c_ref, 3);
        // 双手并集 S 形状：首项 0、末项 1
        for side in [HandSide::First, HandSide::Second] {
            let s = &r.series.get(side);
            assert_eq!(*s.first().expect("非空"), 0.0);
            assert_eq!(*s.last().expect("非空"), 1.0);
        }
    }

    /// t1 > t2 自动交换。
    #[test]
    fn t1_t2_swapped() {
        let p = ComputeParams {
            t1: Some(5),
            t2: Some(2),
            ..ComputeParams::default()
        };
        let out = compute(&deck(&[4, 3], &[2, 1]), &p).expect("compute ok");
        assert_eq!(out.params.t1, 2);
        assert_eq!(out.params.t2, 5);
    }

    /// q = 0 按 Python `or` 语义回缺省 0.9。
    #[test]
    fn q_zero_falls_back_to_default() {
        let p = ComputeParams {
            q: Some(0.0),
            ..ComputeParams::default()
        };
        let out = compute(&deck(&[4, 3], &[2, 1]), &p).expect("compute ok");
        assert_eq!(out.params.q, 0.9);
    }
}
