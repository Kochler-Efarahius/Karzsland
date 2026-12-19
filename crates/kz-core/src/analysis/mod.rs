//! M8 数据分析引擎：卡组抽牌概率与效率（F1–F36）。
//!
//! 纯函数零 IO，逐任务从旧实现移植；T63 移植基础层（组合数、向量枚举、起手
//! 分布 F1、调度分布 F2/F3/F27 及直接派生 F26/F30-E[d]/hands 排序），T64 移植
//! 调度层单趟 DP 与指标（直方图 F8/F9、DP 层、series_dp、metrics_from_table、
//! core_for_hand），T65 移植检索（F35）、多路线容斥（F36）与 [`compute`]
//! 主入口（参数校验 / 组装 / F20 等三项自检）。
//!
//! # 公式事实源（仓库外只读资料，不入库）
//!
//! - 公式原件（根见本机路径表 `paths.formulas_dir`）下 `计算公式\计算公式_ai使用版.docx`
//!   （公式正文 + 定义域 + 口径说明，给 AI 读的版本）
//! - 同目录 `计算公式_纯公式.docx`（F1–F36 纯公式清单）、`计算公式_详细说明版.docx`、
//!   `计算公式.docx`；`变量说明.md`（记号与易混淆变量的权威）
//! - 旧实现：旧库（根见本机路径表 `paths.legacy_db_dir`）下 `05_KARDS 工作台\backend\analysis.py`
//! - 金样：同仓 `backend` 的 `tests/fixtures/analysis_golden.json`（17 例，已字节级
//!   复制到 `crates/kz-core/tests/fixtures/`）；断言容差 1e-9 相对误差
//!
//! # 公式对照表（F1–F36 → analysis.py → 本模块）
//!
//! | 公式 | 含义 | analysis.py | Rust | 状态 |
//! |---|---|---|---|---|
//! | F1 | 起手构成分布 P(r) | `start_distribution` | [`start::start_distribution`] | T63 ✅ |
//! | F2 | 留牌 lᵢ=min(rᵢ,cᵢ) | `mulligan_distribution` 内联 | [`start::mulligan_distribution`] | T63 ✅ |
//! | F3 | 调度后分布 A_k | `mulligan_distribution` | [`start::mulligan_distribution`] | T63 ✅ |
//! | F4–F7 | 单卡种退化 f_N / E[T_N] | 无独立函数（通用路径承担） | [`dp::series_dp`] 通用路径 | T64 ✅ |
//! | F8/F9 | 达标抽取直方图 | `_completion_hist` | [`hist::completion_hist`]（消费在 F35/T65） | T64 ✅ |
//! | F10/F11 | T_c / 累计净抽牌 L(t) | `core_for_hand` | [`hand::core_for_hand`] + [`metrics::Metrics`] l_series | T64 ✅ |
//! | F12 | f_t = S_t − S_{t−1} | `series_dp` | [`dp::series_dp`] | T64 ✅ |
//! | F13/F14 | E[D] / η_D | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F15–F17 | Z_s / E[Z_s] / η_Z | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F18/F19 | C_b / 分位回合 t_q | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F20 | E[Z_s]=E[D]+H+b+e_p−1 自检 | `compute` 尾部警告 | [`compute`]（warnings） | T65 ✅ |
//! | F21/F22 | 二阶矩 Var σ CV / 窗口 W | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F23/F24 | 风险率 h_t / 条件剩余 R_t^rem | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F25 | 尾部条件期望 CTE_q | `metrics_from_table` | [`metrics::metrics_from_table`] | T64 ✅ |
//! | F26 | S_nat 天胡率 | `compute` 内联 | [`start::natural_rate`] | T63 ✅ |
//! | F27 | 策略 π 调度分布 A_k^π | `mulligan_distribution(strategy)` | [`start::mulligan_distribution`] | T63 ✅ |
//! | F28/F29 | swap/thin 边际、瓶颈 B/β | `compute` margins | [`compute`]（[`compute::Margins`]） | T65 ✅ |
//! | F30 | E[d]；E_Zphys / Cb_phys | `compute` 物理成本段 | [`start::expected_mulligan_draws`] + [`compute`]（[`compute::Kpi`]） | T63/T65 ✅ |
//! | F31 | Δ先−后 E_D / S_t* | `compute` delta | [`compute`]（[`compute::Delta`]） | T65 ✅ |
//! | F32/F33 | 可变速度 L(t)/d(t)、Z_D | `core_for_hand` 的 `draw_of` | [`hand::DrawOf`] + [`hand::core_for_hand`] | T64 ✅ |
//! | F34 | 可变速度达标序列 S_t | `series_dp` | [`dp::series_dp`] | T64 ✅ |
//! | F35 | 检索 | `retrieval_series` + `_completion_hist` | [`retrieval::retrieval_series`] | T65 ✅ |
//! | F36 | 多路线并集 S^any | `compute` routes 容斥 | [`compute`]（[`compute::RoutesOut`]） | T65 ✅ |
//!
//! 对照表基础件：`C` → [`combo::comb`]、`comb_product` → [`combo::comb_product`]、
//! `vectors` → [`combo::vectors`]、`clamp01` → [`combo::clamp01`]（T63 ✅）。
//!
//! # 数值一致性合同（金样 1e-9 相对误差对运算顺序敏感）
//!
//! - 组合数在整数域**精确**计算（u64 乘积链逐项整除），浮点转换只发生在除法点
//!   ——CPython 的 `大整数 / int` 同为「精确整数 → 各转 f64 → IEEE 真除」，
//!   f64 乘除按 IEEE 754 正确舍入，故逐位一致；`comb_product` 不许逐项先转 f64。
//! - DP 层的多因子权重 / 归一分母（[`dp`] 内 `comb_prod_f64`）对应 Python
//!   「大整数精确相乘、使用点一次转 f64」：u128 内精确乘 + 单次转换逐位一致，
//!   超 u128 角退化为 f64 链乘（差 ≤ 数个 ulp，仅越域）。
//! - 浮点运算顺序、结合顺序照抄 analysis.py（如调度概率严格左结合
//!   `(pr·Π C(rem,kk))·C(M−Y,·) / denom`、末态读数 `mass·C·C·C`），不做代数
//!   重排、不合并因子。
//! - 分布容器保持插入序（对应 Python dict 插入序）：同键累加的求和顺序、
//!   E_d / S_nat / 调度分布 / DP 状态表与 E 分布的遍历顺序都依赖它
//!   （[`start::HandDist`]；DP 侧 [`dp`] 内部容器**无** `if p:` 过滤——
//!   Python `tgt[ekey] = tgt.get(...)+w·mass` 无条件插入，与 HandDist 不同）。
//! - 全 f64，无中间有理数；起手/调度入分布的 `if p:` 语义 = `p != 0.0` 才入。
//! - 值域保证：compute 钳制 M ∈ [1,60]、1 ≤ cᵢ ≤ yᵢ 时，一切组合数整数积
//!   在 u128 内精确（T63 路径更在 u64 内），溢出仅在越域发生（饱和防御，
//!   域内行为与 Python 精确一致）。
//!
//! # 金样对拍范围（T63 + T64 + T65 = 全字段）
//!
//! T63：起手/调度分布直接派生字段——`kpi.{p}.E_d`、`kpi.{p}.S_nat`、
//! `hands.{p}`（(−p,k) 排序，金样为前缀：旧版 10 例只存前 6 条）。
//! T64：core_for_hand 链路字段——`series.{p}.{t,L,S,f,h,R}`、
//! `kpi.{p}.{T_c,Z_D,E_D,sigma,CV,E_Zs,eta_D,eta_Z,eta_Zstar,Cb,t_q,CTE,
//! S_tstar,R_tstar,window_prob,miss}`、`strategies.{p}.{st}.{E_D,S_tstar}`。
//! T65：整案例 compute 对拍补齐剩余组装层字段——`kpi.{p}.{E_Zphys,Cb_phys,
//! S_cursor,R_cursor}`、`delta`、`margins`、`retrieval`、`routes_series`
//! （n4_routes3 / n5_ret_routes 两例）。

pub mod combo;
pub mod compute;
pub mod dp;
pub mod hand;
pub mod hist;
pub mod metrics;
pub mod retrieval;
pub mod start;

pub use combo::{clamp01, comb, comb_product, vectors};
pub use compute::{
    compute, AnalysisError, BottleneckRow, ComputeOutput, ComputeParams, DeckSpec, Delta, HandRow,
    HandSide, Kpi, Margins, PerHand, ResolvedParams, RetrievalOut, RetrievalSeries, RoutesOut,
    SeriesOut, Strategies, StrategyPoint, SwapRow, Target, TargetSpec, ThinRow, UnionHand,
};
pub use dp::series_dp;
pub use hand::{core_for_hand, DrawOf, HandCore};
pub use hist::completion_hist;
pub use metrics::{metrics_from_table, Metrics};
pub use retrieval::retrieval_series;
pub use start::{
    expected_kept, expected_mulligan_draws, mulligan_distribution, natural_rate,
    start_distribution, top_hands, HandDist, Strategy,
};
