//! 检索序列（F35；对应 analysis.py「检索 F35」节 `retrieval_series`）。
//!
//! 语义：第 `ts` 回合用一次检索（从牌库直接拿一张第 `j` 类目标）后，各回合的
//! 达标概率序列。三条流水线照抄 Python：
//! 1. **按手预取**（`prepared`）：对调度后手牌分布 A 的每个手向量 k，算剩余
//!    目标 `rem`、缺口 `needs`、非目标池 `non_target`、是否已无解 `impossible`、
//!    基线直方图 `hist`、零抽达标 `zero_case`，以及「检索前 d0 张抽取」的枚举
//!    路径（每手只枚举一次，跨回合复用）；
//! 2. **基线序列** `base_S`：无检索时逐回合按直方图 × 非目标组合数计达标；
//! 3. **检索后序列**：`t ≥ ts` 的回合以「检索前抽 d0 张 → 检索拿 1 张 → 剩余
//!    `post = draw(t) − d0` 张补抽」的条件链重算（每条枚举路径的补抽直方图
//!    `hist2` 按路径预取，对应 Python `_completion_hist` 的 lru 共享）。
//!
//! d0 钳制语义（T23 阶段二 E3-P1，n2_ret_d0clamp 例钉住）：`d0 =
//! clamp(draw(ts), 0, M−H)`——检索前抽取与基线口径一致，`draw(ts)` 超出牌库
//! 剩余时按牌库剩余计。
//!
//! 精度合同（见 [`super`] 模块头）：`comb_product·C` 保持整数精确、除法点一次
//! 转 f64（u128 承载两因子积，域内精确）；`hist[s]·C(·)` = f64 × 精确整数一次
//! 转换；求和一律按枚举/插入序左结合累加。Python 侧 `lru_cache` 不移植——
//! 每条枚举路径的补抽直方图在预取阶段算好（纯函数，逐位同值）。
//!
//! 注：Python 版签名里的 `Y` 参数在函数体内从未使用（死参），未移植（同
//! T64 对 `metrics_from_table` 死参 draw_of 的处理）。

use super::combo::{clamp01, comb, comb_product, vectors};
use super::hand::DrawOf;
use super::hist::completion_hist;
use super::start::HandDist;

/// 「检索前 d0 张抽取」的一条枚举路径：抽取构成 x、检索后的手牌状态。
#[derive(Debug, Clone)]
struct EnumPath {
    /// 该抽取构成的概率 px（已除以 C(deck_left, d0) 归一）。
    px: f64,
    /// 检索后当即达标（1.0 / 0.0）。
    ok_now: f64,
    /// 检索后牌库剩余张数 deck2（可为负：d0 = deck_left 且检索再拿 1 张）。
    deck2: i64,
    /// 检索后牌库剩余里的非目标张数 non2。
    non2: i64,
    /// 补抽直方图 `_completion_hist(rem_after, need)`（按路径预取，lru 等价）。
    hist2: Vec<f64>,
}

/// 按手预取的基线数据（Python `prepared` 元组；`k`/`needs`/`deck_left` 在两条
/// 消费循环里未被读取，不携带）。
struct PreparedHand {
    /// 手向量 k 的调度后概率 pk。
    pk: f64,
    /// `needs[i] > rem[i]`：起手后已不可能达标。
    impossible: bool,
    /// 牌库剩余中的非目标张数（可为负：Y > M 时）。
    non_target: i64,
    /// 基线达标抽取直方图 `_completion_hist(rem, needs)`。
    hist: Vec<f64>,
    /// 起手即刻达标（1.0 / 0.0）。
    zero_case: f64,
    /// 检索前枚举路径（denom0 = 0 时为空）。
    paths: Vec<EnumPath>,
}

/// F35：检索后的达标概率序列（analysis.py `retrieval_series`）。
///
/// - `m`/`h`：牌组总张数 / 本手手牌数；
/// - `ys`/`cs`：各目标种类张数 / 达成阈值；
/// - `a`：本手调度后手牌分布（[`super::start::mulligan_distribution`]，
///   compute 主口径 `need_hands=true` 的产物）；
/// - `z_d`：完成回合阈值（序列长度 = z_d + 1，下标 0 恒 0）；
/// - `draw_of`：回合抽牌曲线（与 core_for_hand 同款构造）；
/// - `ts`：检索发生回合（≥ 1）；`j`：检索拿取的目标种类下标。
///
/// `ts < 1` 或 `j` 越界时返回 `None`（Python 原样）；此防御在 compute 调用
/// 路径不可达（ts/j 已钳制）。
#[must_use]
#[allow(clippy::too_many_arguments)] // 参数面照抄 analysis.py retrieval_series（死参 Y 不移植）
pub fn retrieval_series(
    m: u32,
    h: u32,
    ys: &[u32],
    cs: &[u32],
    a: &HandDist,
    z_d: usize,
    draw_of: &DrawOf,
    ts: u32,
    j: usize,
) -> Option<Vec<f64>> {
    if ts < 1 || j >= ys.len() {
        return None;
    }
    // Python：deck_left = M − H（钳制域内 ≥ 0；i64 保留防御空间）
    let deck_left = i64::from(m) - i64::from(h);
    // d0 = min(max(0, draw_of(ts)), deck_left)——钳制顺序照抄
    let d0 = draw_of.at(ts).max(0).min(deck_left);

    // ---- 按手预取（A 插入序）----
    let mut prepared: Vec<PreparedHand> = Vec::with_capacity(a.len());
    for (k, pk) in a.iter() {
        let rem: Vec<u32> = ys
            .iter()
            .zip(k.iter())
            .map(|(yi, ki)| yi.saturating_sub(*ki))
            .collect();
        let needs: Vec<u32> = cs
            .iter()
            .zip(k.iter())
            .map(|(ci, ki)| ci.saturating_sub(*ki))
            .collect();
        let sum_rem: u32 = rem.iter().sum();
        let non_target = deck_left - i64::from(sum_rem);
        let impossible = needs.iter().zip(rem.iter()).any(|(ni, ri)| ni > ri);
        let hist = completion_hist(&rem, &needs);
        let zero_case = if k.iter().zip(cs.iter()).all(|(ki, ci)| ki >= ci) {
            1.0
        } else {
            0.0
        };
        // 检索前枚举（draws_before = d0 固定，跨回合共享）；denom0 = 0 时整段跳过
        let mut paths: Vec<EnumPath> = Vec::new();
        let denom0 = comb(deck_left, d0);
        if denom0 != 0 && d0 >= 0 {
            for x in vectors(&rem, d0 as u32, 0) {
                let sx: u32 = x.iter().sum();
                if i64::from(sx) > d0 {
                    continue;
                }
                // comb_product·C 保持整数精确（u128 承载两因子积），除法点一次转 f64
                let pairs: Vec<(u32, u32)> = rem.iter().copied().zip(x.iter().copied()).collect();
                let numer = u128::from(comb_product(&pairs))
                    .saturating_mul(u128::from(comb(non_target, d0 - i64::from(sx))));
                let px = numer as f64 / denom0 as f64;
                if px <= 0.0 {
                    continue;
                }
                let mut hand: Vec<u32> = k.iter().zip(x.iter()).map(|(ki, xi)| ki + xi).collect();
                let mut rem_after: Vec<u32> = rem
                    .iter()
                    .zip(x.iter())
                    .map(|(ri, xi)| ri - xi) // vectors 保证 xᵢ ≤ remᵢ
                    .collect();
                let mut retrieved = 0u32;
                if rem_after[j] > 0 {
                    hand[j] += 1;
                    rem_after[j] -= 1;
                    retrieved = 1;
                }
                let deck2 = deck_left - d0 - i64::from(retrieved);
                let sum_rem_after: u32 = rem_after.iter().sum();
                let non2 = deck2 - i64::from(sum_rem_after);
                let need: Vec<u32> = cs
                    .iter()
                    .zip(hand.iter())
                    .map(|(ci, hi)| ci.saturating_sub(*hi))
                    .collect();
                if need.iter().zip(rem_after.iter()).any(|(ni, ri)| ni > ri) {
                    continue;
                }
                let ok_now = if hand.iter().zip(cs.iter()).all(|(hi, ci)| hi >= ci) {
                    1.0
                } else {
                    0.0
                };
                let hist2 = completion_hist(&rem_after, &need);
                paths.push(EnumPath {
                    px,
                    ok_now,
                    deck2,
                    non2,
                    hist2,
                });
            }
        }
        prepared.push(PreparedHand {
            pk,
            impossible,
            non_target,
            hist,
            zero_case,
            paths,
        });
    }

    // ---- 基线序列（无检索）----
    let mut base_s = vec![0.0; z_d + 1];
    for (t, slot) in base_s.iter_mut().enumerate().take(z_d + 1).skip(1) {
        let draws_raw = draw_of.at(t as u32);
        if draws_raw < 0 {
            continue;
        }
        let draws = draws_raw.min(deck_left);
        let mut s = 0.0;
        for ph in &prepared {
            let val = if draws == 0 {
                ph.zero_case
            } else if ph.impossible {
                0.0
            } else {
                let denom = comb(deck_left, draws);
                if denom == 0 {
                    0.0
                } else {
                    let mut sub = 0.0;
                    // range(0, min(draws, len(hist)−1) + 1)；draws ≥ 1、hist.len() ≥ 1
                    let hi = draws.min(ph.hist.len() as i64 - 1);
                    for (s_idx, &h_s) in ph.hist.iter().enumerate().take(hi as usize + 1) {
                        if h_s != 0.0 && ph.non_target >= draws - s_idx as i64 {
                            sub += h_s * comb(ph.non_target, draws - s_idx as i64) as f64;
                        }
                    }
                    clamp01(sub / denom as f64)
                }
            };
            s += ph.pk * val;
        }
        *slot = clamp01(s);
    }

    // ---- 检索后序列（t ≥ ts 重算）----
    let mut out = base_s;
    for (t, slot) in out.iter_mut().enumerate().take(z_d + 1).skip(ts as usize) {
        let post = (draw_of.at(t as u32) - d0).max(0);
        let mut s = 0.0;
        for ph in &prepared {
            let mut s_hand = 0.0;
            for path in &ph.paths {
                let p2 = if post <= 0 {
                    path.ok_now
                } else {
                    let dd = post.min(path.deck2);
                    let d2 = comb(path.deck2, dd);
                    if d2 == 0 {
                        0.0
                    } else {
                        let mut s2 = 0.0;
                        // range(0, min(dd, len(hist2)−1) + 1)；dd 可为负（deck2 < 0
                        // 的越域角），Python range 语义下循环为空
                        let hi = dd.min(path.hist2.len() as i64 - 1);
                        if hi >= 0 {
                            for (s_idx, &h_s) in path.hist2.iter().enumerate().take(hi as usize + 1)
                            {
                                if h_s != 0.0 && path.non2 >= dd - s_idx as i64 {
                                    s2 += h_s * comb(path.non2, dd - s_idx as i64) as f64;
                                }
                            }
                        }
                        clamp01(s2 / d2 as f64)
                    }
                };
                s_hand += path.px * p2;
            }
            s += ph.pk * s_hand;
        }
        *slot = clamp01(s);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::start::{mulligan_distribution, Strategy};

    /// 参数越界防御：ts < 1 / j 越界返回 None（Python 原样）。
    #[test]
    fn invalid_ts_or_j_returns_none() {
        let a = mulligan_distribution(9, 8, &[4, 3, 1], &[2, 1, 1], 5, Strategy::New);
        let draw = DrawOf::Linear { ep: 0 };
        assert_eq!(
            retrieval_series(9, 5, &[4, 3, 1], &[2, 1, 1], &a, 5, &draw, 0, 0),
            None
        );
        // ys.len() = 3，j = 3 越界
        assert_eq!(
            retrieval_series(9, 5, &[4, 3, 1], &[2, 1, 1], &a, 5, &draw, 2, 3),
            None
        );
    }

    /// 牌库抽空（M = H）的退化分支：baseline（ts > Z_D 直通）与 search（ts=1）
    /// 全 1——唯一手 k=[4] 即刻达标；t=2 的 post=1 分支里 deck2=0、dd=0、
    /// hist2[0]·C(non2,0)/C(0,0) = 1（零补抽维持达标），与 Python 逐行同构。
    #[test]
    fn deck_exactly_hand_degenerates() {
        // M=4, H=4, ys=[4], cs=[1]：调度后唯一手向量 k=[4]（概率 1.0，已达标）
        let a = mulligan_distribution(4, 4, &[4], &[1], 4, Strategy::New);
        assert_eq!(a.len(), 1);
        let draw = DrawOf::Linear { ep: 0 };
        // ts=5 > Z_D=2：post 循环空转，out 即 base_S
        let baseline = retrieval_series(4, 4, &[4], &[1], &a, 2, &draw, 5, 0).expect("有效参数");
        assert_eq!(baseline, vec![0.0, 1.0, 1.0]);
        let search = retrieval_series(4, 4, &[4], &[1], &a, 2, &draw, 1, 0).expect("有效参数");
        assert_eq!(search, vec![0.0, 1.0, 1.0]);
    }

    /// ts > Z_D：检索后循环为空，search == baseline，与 ts/j 取值无关
    /// （n2_ret_d0clamp 例的实际路径：ts=3 超出两手各自的 Z_D）。
    #[test]
    fn ts_beyond_zd_returns_baseline() {
        let a = mulligan_distribution(6, 6, &[4, 2], &[1, 1], 4, Strategy::New);
        let draw = DrawOf::Linear { ep: 0 };
        let out = retrieval_series(6, 4, &[4, 2], &[1, 1], &a, 2, &draw, 3, 0).expect("有效参数");
        let out2 = retrieval_series(6, 4, &[4, 2], &[1, 1], &a, 2, &draw, 4, 1).expect("有效参数");
        assert_eq!(out, out2);
        assert_eq!(out.len(), 3);
        // 序列值域合同：[0, 1] 且首项 0
        assert_eq!(out[0], 0.0);
        for v in &out {
            assert!((0.0..=1.0).contains(v));
        }
    }
}
