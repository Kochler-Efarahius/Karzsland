//! 单手链路组装：抽牌曲线 draw_of、完成回合阈值 Z_D 与 core_for_hand
//! （F10/F11 T_c 与 L(t)、F32/F33 可变速度 draw_of、F34 序列入口；对应
//! analysis.py `core_for_hand`）。
//!
//! 职责 = 把 [`super::dp::series_dp`] 与 [`super::metrics::metrics_from_table`]
//! 按旧实现参数规则接成一条链：T_c → draw_of/Z_D → (S, f) → Metrics(+S/f 回填)。
//! 策略对比 / 边际 / 检索 / 路线等多口径复算只是同一函数换参调用，属 compute
//! 组装层（T65）。
//!
//! Python 侧 `A = mulligan_distribution(...) if need_hands else None` 照抄：
//! 调度后分布只在主口径需要（起手分布图表 / 检索层 F35）时计算。

use super::dp::series_dp;
use super::metrics::{metrics_from_table, Metrics};
use super::start::{mulligan_distribution, HandDist, Strategy};

/// 回合抽牌数曲线 draw_of（analysis.py `core_for_hand` / compute routes 内联
/// 定义的 lambda，两种形态覆盖全部口径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawOf {
    /// 线性引擎（k == 1 且 b == 0）：ep == 0（先手）第 t 回合抽 t−1 张，否则
    /// （后手）t 张。
    Linear { ep: u32 },
    /// 可变速度引擎：draw(t) = max(0, min(b + ep + k·(t−1), M−H))
    /// （cap = M−H 为牌库剩余；Python 式 `H+b+ep+k(t−1)−H` 已约去 H）。
    Cumulative { b: u32, ep: u32, k: u32, cap: u32 },
}

impl DrawOf {
    /// 第 t 回合的抽牌数（t ≥ 1；结果可为 0，不会为负——除 Linear 的先手
    /// t=1 返回 0 外均为非负，series_dp 的 `<0` 分支仅作合同防御）。
    #[must_use]
    pub fn at(&self, t: u32) -> i64 {
        match *self {
            Self::Linear { ep } => {
                if ep == 0 {
                    i64::from(t) - 1
                } else {
                    i64::from(t)
                }
            }
            Self::Cumulative { b, ep, k, cap } => {
                (i64::from(b) + i64::from(ep) + i64::from(k) * (i64::from(t) - 1))
                    .min(i64::from(cap))
                    .max(0)
            }
        }
    }
}

/// `core_for_hand` 的一次完整产出（Python met dict + S/f/H/k/b/ep/A 回填）。
#[derive(Debug, Clone, Default)]
pub struct HandCore {
    /// 指标读数（Python `met`）。
    pub met: Metrics,
    /// 达标序列 S_t（含下标 0 的 0.0 占位，有效域 0..=Z_D）。
    pub s: Vec<f64>,
    /// 单回合达标序列 f_t（f[t] = max(0, S[t]−S[t−1])，f[1] = S[1]）。
    pub f: Vec<f64>,
    /// 本手手牌数 H（Python 回填键 `"H"`）。
    pub hand_h: u32,
    /// 每回合额外抽 k（`"k"`）。
    pub k: u32,
    /// 起手附加抽 b（`"b"`）。
    pub b: u32,
    /// 先后手附加抽 ep（`"ep"`；first=0 / second=1）。
    pub ep: u32,
    /// 调度后手牌分布 A——仅 `need_hands` 时 Some（Python `"A"`）。
    pub a: Option<HandDist>,
}

/// 单手全链：T_c → draw_of/Z_D → series_dp → metrics_from_table
/// （analysis.py `core_for_hand`；参数含义见 [`Metrics`] 与 [`super::dp::series_dp`]）。
///
/// - `c_ref`：None 时按 Python 解析为 Σcs（影响 [`Metrics::cb`] /
///   [`Metrics::eta_z_star`]）；路线口径（T65）由 compute 显式传入。
/// - `need_hands`：true 才计算调度后分布 A（策略对比 / 边际块跳过最贵的枚举层）。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn core_for_hand(
    m: u32,
    y: u32,
    ys: &[u32],
    cs: &[u32],
    hand_h: u32,
    ep: u32,
    k: u32,
    b: u32,
    strategy: Strategy,
    q: f64,
    tstar: u32,
    t1: u32,
    t2: u32,
    c_ref: Option<u32>,
    need_hands: bool,
) -> HandCore {
    let c_ref_resolved = c_ref.unwrap_or_else(|| cs.iter().sum());
    // T_c = max(M − yᵢ + cᵢ)；ys 空（域外防御）时 = M（Python 条件表达式）
    let t_c: i64 = if ys.is_empty() {
        i64::from(m)
    } else {
        (0..ys.len())
            .map(|i| i64::from(m) - i64::from(ys[i]) + i64::from(cs[i]))
            .max()
            .unwrap_or(i64::from(m))
    };
    let a = if need_hands {
        Some(mulligan_distribution(m, y, ys, cs, hand_h, strategy))
    } else {
        None
    };
    let draw_of = if k == 1 && b == 0 {
        DrawOf::Linear { ep }
    } else {
        DrawOf::Cumulative {
            b,
            ep,
            k,
            cap: m.saturating_sub(hand_h),
        }
    };
    // Z_D = max(1, T_c−H+1 (ep=0) | T_c−H)——线性；可变速度 =
    // max(1, 1 + ceil((T_c−H−b−ep)/k))（float 除法 + ceil 照抄）
    let z_d = if k == 1 && b == 0 {
        let raw = if ep == 0 {
            t_c - i64::from(hand_h) + 1
        } else {
            t_c - i64::from(hand_h)
        };
        raw.max(1)
    } else {
        let raw = 1
            + ((t_c - i64::from(hand_h) - i64::from(b) - i64::from(ep)) as f64
                / i64::from(k) as f64)
                .ceil() as i64;
        raw.max(1)
    };
    let z_d = z_d.max(1); // Python 再 max 一遍（冗余照抄）
    let (s, f) = series_dp(m, y, ys, cs, hand_h, strategy, &draw_of, z_d as usize, None);
    let met = metrics_from_table(
        &s,
        &f,
        hand_h,
        ep,
        k,
        b,
        t_c,
        q,
        tstar,
        t1,
        t2,
        Some(c_ref_resolved),
    );
    HandCore {
        met,
        s,
        f,
        hand_h,
        k,
        b,
        ep,
        a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DrawOf 两种形态的逐点语义（含 cap 钳制与先手 t=1 的 0 张）。
    #[test]
    fn draw_of_semantics() {
        assert_eq!(DrawOf::Linear { ep: 0 }.at(1), 0);
        assert_eq!(DrawOf::Linear { ep: 0 }.at(3), 2);
        assert_eq!(DrawOf::Linear { ep: 1 }.at(1), 1);
        assert_eq!(DrawOf::Linear { ep: 1 }.at(3), 3);
        let cum = DrawOf::Cumulative {
            b: 1,
            ep: 1,
            k: 2,
            cap: 10,
        };
        assert_eq!(cum.at(1), 2); // 1+1+0
        assert_eq!(cum.at(4), 8); // 1+1+6
        assert_eq!(cum.at(6), 10); // cap 钳制
        let zero_cap = DrawOf::Cumulative {
            b: 1,
            ep: 1,
            k: 2,
            cap: 0,
        };
        assert_eq!(zero_cap.at(5), 0); // M−H ≤ 0 时恒 0
    }

    /// 线性引擎（k=1,b=0）：Z_D = T_c−H+1（先手）且 S[Z_D] = 1。
    #[test]
    fn core_for_hand_linear_engine() {
        // M=9, ys=[4,3,1], cs=[2,1,1], H=5：T_c = max(7,7,9) = 9
        let hand = core_for_hand(
            9,
            8,
            &[4, 3, 1],
            &[2, 1, 1],
            5,
            0,
            1,
            0,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            None,
            false,
        );
        assert_eq!(hand.met.t_c, 9);
        assert_eq!(hand.met.z_d, 5); // 9−5+1
        assert_eq!(hand.s.len(), 6);
        assert_eq!(hand.s[5], 1.0);
        assert!(hand.a.is_none());
        // Z_D 兜底：T_c−H+1 ≤ 0 时 = 1
        let tiny = core_for_hand(
            5,
            4,
            &[4],
            &[2],
            4,
            0,
            1,
            0,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            None,
            false,
        );
        assert_eq!(tiny.met.t_c, 3); // 5−4+2
        assert_eq!(tiny.met.z_d, 1); // max(1, 3−4+1=0)
        assert_eq!(tiny.s, vec![0.0, 1.0]);
        // E_Zs 一致性：Σ L(t)·f_t 重算一致（L(t) = H+b+ep+k(t−1) = t+3）
        let ez: f64 = (1..=tiny.met.z_d)
            .map(|t| (t as f64 + 3.0) * tiny.f[t])
            .sum();
        assert_eq!(tiny.met.e_zs, ez);
    }

    /// 可变速度引擎（k=2,b=1）：Z_D = 1+ceil((T_c−H−b−ep)/k)。
    #[test]
    fn core_for_hand_cumulative_engine() {
        // T_c=9, H=5, b=1, ep=0, k=2 → 1+ceil(3/2)=3
        let hand = core_for_hand(
            9,
            8,
            &[4, 3, 1],
            &[2, 1, 1],
            5,
            0,
            2,
            1,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            None,
            false,
        );
        assert_eq!(hand.met.z_d, 3);
        assert_eq!(hand.k, 2);
        assert_eq!(hand.b, 1);
        // 后手 ep=1：1+ceil(2/2)=2
        let second = core_for_hand(
            9,
            8,
            &[4, 3, 1],
            &[2, 1, 1],
            5,
            1,
            2,
            1,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            None,
            false,
        );
        assert_eq!(second.met.z_d, 2);
    }

    /// need_hands 与 c_ref 解析：A 按需计算；C_ref 缺省 = Σcs（影响 Cb）。
    #[test]
    fn core_for_hand_needs_and_c_ref() {
        let with_a = core_for_hand(
            9,
            8,
            &[4, 3, 1],
            &[2, 1, 1],
            5,
            0,
            1,
            0,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            None,
            true,
        );
        let a = with_a.a.as_ref().expect("need_hands=true 应有 A");
        let direct = mulligan_distribution(9, 8, &[4, 3, 1], &[2, 1, 1], 5, Strategy::New);
        assert_eq!(a.len(), direct.len());
        // C_ref 缺省 = Σcs = 4：Cb = (E_Zs−4)/4
        let cs_sum: u32 = [2, 1, 1].iter().sum();
        assert_eq!(
            with_a.met.cb,
            (with_a.met.e_zs - f64::from(cs_sum)) / f64::from(cs_sum)
        );
        // 显式 C_ref 覆盖缺省
        let ref5 = core_for_hand(
            9,
            8,
            &[4, 3, 1],
            &[2, 1, 1],
            5,
            0,
            1,
            0,
            Strategy::New,
            0.9,
            4,
            2,
            5,
            Some(5),
            false,
        );
        assert_eq!(ref5.met.cb, (ref5.met.e_zs - 5.0) / 5.0);
    }
}
