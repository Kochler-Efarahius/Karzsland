//! 调度层单趟 DP 与达标序列（F4–F7 通用路径 / F12 f_t / F34 可变速度 S_t；
//! 对应 analysis.py「F8/F9/F34 达标概率」节：`_dp_layer` / `series_dp`）。
//!
//! 「起手→保留→重抽→回合抽牌」整条链折叠为按目标种类顺序的状态推进：
//! 状态 (L, X, Sx, E)——L=保留目标数、X=重抽目标数、Sx=饱和溢出（仅 new：
//! lᵢ=c_schedᵢ 时 rᵢ−c_schedᵢ 之和）、E=回合阶段抽到的目标数分布。每类的
//! 完成配额约束 l+x+e ≥ c_comp 在该类自己的转移处强制，无需容斥；非目标
//! 坐标全部由末态导出（r_u=H−L−Sx、x_u=H−L−X、回合 e_u=E_t−E），三个非目标
//! 组合数因子与分母（只依赖 L）在末态一次乘除。与「逐向量枚举 + 逐 (t,手)
//! 完成度求和」数学恒等（同一组合数账本、同一约束），仅求和顺序不同。
//!
//! # 插入序合同（金样 1e-9 对拍敏感，见 [`super`] 模块头）
//!
//! - 状态表与 E 分布都是 Python dict 语义：**首次触碰即建条目**（哪怕后续
//!   e 循环全被配额跳过、留空分布），同键累加按遇序——求和顺序决定末位浮点。
//! - E 分布**没有** `if p:` 过滤（analysis.py `tgt[ekey] = tgt.get(...)+w·mass`
//!   无条件累加），与 [`super::start::HandDist`] 的过滤语义不同，勿混用。
//!
//! # 精度合同
//!
//! - DP 转移权重 w = C(y,l)·C(rem_y,x)·C(rem_y−x,e) 与归一 norm =
//!   C(M,H)·C(M−H,E_t)·[·C(M−L,H−L)] 在 Python 是大整数精确相乘、使用点
//!   一次转 f64；本实现按 [`comb_prod_f64`] 在 u128 内精确乘、单次转换
//!   （两个 u64 因子恒可精确；三因子在金样与实际卡域内可精确）。
//! - 末态读数 `mass·C·C·C` 与 `total += sub/norm` 严格左结合照抄。

use super::combo::{clamp01, comb};
use super::hand::DrawOf;
use super::start::Strategy;

/// E 分布：键 = 回合阶段已抽到的目标数 e（插入序），值 = 概率质量。
///
/// Python dict 语义——**无条件**插入/累加（无 `if p:` 过滤），见模块头。
#[derive(Debug, Clone, Default)]
struct EDist {
    keys: Vec<u32>,
    probs: Vec<f64>,
}

impl EDist {
    /// 初始分布 {0: 1.0}（analysis.py `states = {(0,0,0): {0: 1.0}}`）。
    fn single() -> Self {
        Self {
            keys: vec![0],
            probs: vec![1.0],
        }
    }

    /// Python `d[ekey] = d.get(ekey, 0.0) + v`：首次触碰建条目，同键遇序累加。
    fn add(&mut self, key: u32, v: f64) {
        if let Some(i) = self.keys.iter().position(|&k| k == key) {
            self.probs[i] += v;
        } else {
            self.keys.push(key);
            self.probs.push(v);
        }
    }

    fn iter(&self) -> impl Iterator<Item = (u32, f64)> + '_ {
        self.keys.iter().copied().zip(self.probs.iter().copied())
    }
}

/// DP 状态表：键 (L, X, Sx) → E 分布。Vec 保插入序（= Python dict 遍历序）。
type States = Vec<((u32, u32, u32), EDist)>;

/// 首次触碰建空条目、已存在则返回下标（Python `new_states.get/setdefault`）。
fn state_index(states: &mut States, key: (u32, u32, u32)) -> usize {
    if let Some(pos) = states.iter().position(|(k, _)| *k == key) {
        pos
    } else {
        states.push((key, EDist::default()));
        states.len() - 1
    }
}

/// 组合数整数积 → 使用点一次 f64 转换（对应 Python「大整数精确相乘、
/// 使用时 float(int) 正确舍入」）。
///
/// 因子积在 u128 内精确（任意两个 u64 因子恒可；三因子在 compute 钳制域的
/// 实际卡域内可）；超 u128 时退化为「中间积一次转 f64 后链乘」——与 Python
/// 的单次舍入差 ≤ 数个 ulp（约 1e-16 相对），仅越域角发生，远低于金样
/// 1e-9 容差。
fn comb_prod_f64(parts: &[u64]) -> f64 {
    let mut acc: u128 = 1;
    for (i, &p) in parts.iter().enumerate() {
        match acc.checked_mul(u128::from(p)) {
            Some(v) => acc = v,
            None => {
                let mut acc_f = acc as f64;
                for &q in &parts[i..] {
                    acc_f *= q as f64;
                }
                return acc_f;
            }
        }
    }
    acc as f64
}

/// 单类转移（analysis.py `_dp_layer`）。
///
/// - `c_sched` = 调度保留规则（lᵢ = min(rᵢ, c_schedᵢ)，仅 new 的饱和维用它）；
/// - `c_comp` = 完成配额（l+x+e ≥ c_comp 在该类转移处强制）；
/// - 主口径两者相同；多路线 mask 的调度层是 c_keep、完成层是各 mask 的 cJ（T65）。
///
/// 遍历序照抄 Python：状态按插入序、l 从小到大、extras 按构造序、x/e 从 0 起、
/// E 分布按插入序累加；`new_states` 首次触碰建条目（含空分布）。
fn dp_layer(
    states: &States,
    y: u32,
    c_comp: u32,
    c_sched: u32,
    h: u32,
    strategy: Strategy,
    max_e: u32,
) -> States {
    let mut new_states: States = Vec::new();
    for ((l0, x0, sx0), edist) in states {
        let l_top = match strategy {
            Strategy::New => c_sched.min(y),
            // old / none：l ≤ H−L（L ≤ H 为不变量，saturating 仅防御）
            Strategy::Old | Strategy::None => y.min(h.saturating_sub(*l0)),
        };
        for l in 0..=l_top {
            let n_l = l0 + l;
            if n_l > h {
                continue;
            }
            // 该类定型后的重抽总预算（目标+非目标）；n_l ≤ h 已保证非负
            let dd = h - n_l;
            if dd < *x0 {
                continue;
            }
            // extras：(饱和溢出增量 e2, C(y, c_sched+e2))；非饱和/非 new 单项
            let extras: Vec<(u32, u64)> = match strategy {
                // l == c_sched 蕴含 c_sched ≤ l_top ≤ y，减法不溢出
                Strategy::New if l == c_sched => (0..=(y - c_sched))
                    .map(|e2| (e2, comb(i64::from(y), i64::from(c_sched + e2))))
                    .collect(),
                _ => vec![(0, comb(i64::from(y), i64::from(l)))],
            };
            let rem_y = y - l;
            let x_top = if strategy != Strategy::None {
                rem_y.min(dd - *x0)
            } else {
                0
            };
            for (extra, w0) in &extras {
                let n_sx = sx0 + extra;
                // r_u = H−L−Sx ≥ 0
                if n_l + n_sx > h {
                    continue;
                }
                for x in 0..=x_top {
                    let n_x = x0 + x;
                    let c_rx = comb(i64::from(rem_y), i64::from(x));
                    let base = (n_l, n_x, n_sx);
                    // Python：进入 e 循环前即建条目（可能留空分布）
                    let tgt = state_index(&mut new_states, base);
                    let lim_e = (rem_y - x).min(max_e);
                    for e in 0..=lim_e {
                        // 完成配额：该类转移处强制
                        if l + x + e < c_comp {
                            continue;
                        }
                        // w = w0 · C(rem_y, x) · C(rem_y−x, e)：大整数精确后一次转 f64
                        let w =
                            comb_prod_f64(&[*w0, c_rx, comb(i64::from(rem_y - x), i64::from(e))]);
                        let ed = &mut new_states[tgt].1;
                        for (e_old, mass) in edist.iter() {
                            ed.add(e_old + e, w * mass);
                        }
                    }
                }
            }
        }
    }
    new_states
}

/// 调度层单趟 DP：一次状态推进同时给出全部回合的达标序列
/// （analysis.py `series_dp`）。
///
/// 返回 (S, f)：S[t] = 到第 t 回合累计达标概率，S[max_t] 恒置 1.0（与旧
/// probability_table 同口径）；f[t] = max(0, S[t]−S[t−1])（f[1] = S[1]）。
///
/// `cs_sched` = 多路线的调度保留规则（None 时用 `cs`；T65 routes 用）。
/// `draw_of` 见 [`DrawOf`]（core_for_hand / routes 同款语义）。
#[must_use]
#[allow(clippy::too_many_arguments)] // 参数面照抄 analysis.py series_dp(M, Y, ys, cs, H, strategy, draw_of, max_t, cs_sched)
pub fn series_dp(
    m: u32,
    y: u32,
    ys: &[u32],
    cs: &[u32],
    h: u32,
    strategy: Strategy,
    draw_of: &DrawOf,
    max_t: usize,
    cs_sched: Option<&[u32]>,
) -> (Vec<f64>, Vec<f64>) {
    let deck_left = m.saturating_sub(h); // Python：M−H，<0 记 0
    let max_e = ys.iter().sum::<u32>().min(deck_left);
    let sched: &[u32] = cs_sched.unwrap_or(cs);
    let mut states: States = vec![((0, 0, 0), EDist::single())];
    for i in 0..ys.len() {
        states = dp_layer(&states, ys[i], cs[i], sched[i], h, strategy, max_e);
    }
    // ---- 末态读数：全部回合一次产出 ----
    let mut s = vec![0.0; max_t + 1];
    for (t, slot) in s.iter_mut().enumerate().take(max_t + 1).skip(1) {
        let draws_raw = draw_of.at(t as u32);
        if draws_raw < 0 {
            continue;
        }
        let et = draws_raw.min(i64::from(deck_left)) as u32;
        let mut total = 0.0;
        for ((l, x, sx), edist) in &states {
            let d = i64::from(h) - i64::from(*l);
            let r_u = d - i64::from(*sx);
            // none 无重抽层（x_u=0）；回合抽牌的非目标池：none 的手牌非目标
            // 不再回流（只有 r_u 出库），new/old 的 r_u 已随重抽回流
            let x_u = if strategy == Strategy::None {
                0
            } else {
                d - i64::from(*x)
            };
            if r_u < 0 || x_u < 0 {
                continue;
            }
            let nt_turn = if strategy == Strategy::None {
                i64::from(m) - i64::from(y) - r_u
            } else {
                i64::from(m) - i64::from(y) - x_u
            };
            let norm_c1 = comb(i64::from(m), i64::from(h));
            let norm_c2 = comb(i64::from(m) - i64::from(h), i64::from(et));
            let norm = if strategy != Strategy::None {
                comb_prod_f64(&[norm_c1, norm_c2, comb(i64::from(m) - i64::from(*l), d)])
            } else {
                comb_prod_f64(&[norm_c1, norm_c2])
            };
            // Python `if norm == 0`：任一因子为 0 ⇔ 整数积为 0（域内无浮点溢出）
            if norm == 0.0 {
                continue;
            }
            let mut sub = 0.0;
            for (e, mass) in edist.iter() {
                if i64::from(e) > i64::from(et) || nt_turn < i64::from(et) - i64::from(e) {
                    continue;
                }
                // mass·C·C·C 严格左结合，与 Python 一致
                sub += mass
                    * comb(i64::from(m) - i64::from(y), r_u) as f64
                    * comb(i64::from(m) - i64::from(y), x_u) as f64
                    * comb(nt_turn, i64::from(et) - i64::from(e)) as f64;
            }
            total += sub / norm;
        }
        *slot = clamp01(total);
    }
    if max_t >= 1 {
        s[max_t] = 1.0;
    }
    let mut f = vec![0.0; max_t + 1];
    if max_t >= 1 {
        f[1] = s[1];
        for t in 2..=max_t {
            f[t] = (s[t] - s[t - 1]).max(0.0);
        }
    }
    (s, f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comb_prod_f64_exact_then_fallback() {
        // u128 内精确：单次转换，与 Python float(int) 一致
        let a = comb(60, 30); // 118264581564861424 > 2^56
        assert_eq!(comb_prod_f64(&[a, 3]), a as f64 * 3.0);
        assert_eq!(comb_prod_f64(&[]), 1.0);
        assert_eq!(comb_prod_f64(&[0]), 0.0);
        // 巨积（> u128）走 f64 链：仅损失数个 ulp
        let big = comb_prod_f64(&[a, a, a]);
        assert!((big - (a as f64) * (a as f64) * (a as f64)).abs() <= 1.0e-3);
    }

    /// 手算单层：states={(0,0,0):{0:1}}, y=2, c_comp=1, c_sched=1, H=2, new,
    /// maxE=2（与移植注释里的逐项推导一致，含插入序）。
    #[test]
    fn dp_layer_hand_computed() {
        let mut states: States = Vec::new();
        states.push(((0, 0, 0), EDist::single()));
        let out = dp_layer(&states, 2, 1, 1, 2, Strategy::New, 2);
        // 插入序 = 首次触碰序：(0,0,0) 在 l=0,x=0 触碰、(0,1,0) 在 x=1、
        // (0,2,0) 在 x=2；l=1 饱和 extras 先 (0,C(2,1)) 后 (1,C(2,2))
        let keys: Vec<(u32, u32, u32)> = out.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            keys,
            [
                (0, 0, 0),
                (0, 1, 0),
                (0, 2, 0),
                (1, 0, 0),
                (1, 1, 0),
                (1, 0, 1),
                (1, 1, 1)
            ]
        );
        let get = |k: (u32, u32, u32), e: u32| -> f64 {
            let (_, ed) = out.iter().find(|(kk, _)| *kk == k).expect("state");
            ed.keys
                .iter()
                .position(|&ek| ek == e)
                .map(|i| ed.probs[i])
                .expect("e key")
        };
        // l=0 全不饱和：w = C(2,0)·C(2,x)·C(2−x,e)，配额 e ≥ 1−x
        // x=0: e=1→C(2,0)C(2,1)=2、e=2→C(2,2)=1
        assert_eq!(get((0, 0, 0), 1), 2.0);
        assert_eq!(get((0, 0, 0), 2), 1.0);
        // x=1: w01x=C(2,1)=2，e=0→2·C(1,0)=2、e=1→2·C(1,1)=2
        assert_eq!(get((0, 1, 0), 0), 2.0);
        assert_eq!(get((0, 1, 0), 1), 2.0);
        // x=2: w01x=C(2,2)=1，e=0→1·C(0,0)=1
        assert_eq!(get((0, 2, 0), 0), 1.0);
        // l=1 饱和：extras (0, C(2,1)=2), (1, C(2,2)=1)
        assert_eq!(get((1, 0, 0), 0), 2.0);
        assert_eq!(get((1, 0, 0), 1), 2.0);
        assert_eq!(get((1, 1, 0), 0), 2.0);
        assert_eq!(get((1, 0, 1), 0), 1.0);
        assert_eq!(get((1, 0, 1), 1), 1.0);
        assert_eq!(get((1, 1, 1), 0), 1.0);
    }

    /// 调度层单趟 DP 的序列形状合同：S 单调不减、S[max_t]=1、f[1]=S[1]、
    /// Σf=1（f 的非负截断在 clamp01 单调 S 下不裁剪）。
    #[test]
    fn series_dp_shape_contract() {
        let m = 9;
        let ys = [4, 3, 1];
        let cs = [2, 1, 1];
        let draw = DrawOf::Linear { ep: 0 };
        let (s, f) = series_dp(m, 11, &ys, &cs, 5, Strategy::New, &draw, 5, None);
        assert_eq!(s.len(), 6);
        assert_eq!(f.len(), 6);
        assert_eq!(s[5], 1.0);
        assert!((f[1] - s[1]).abs() < 1e-15);
        let total: f64 = f.iter().sum();
        assert!((total - 1.0).abs() < 1e-12, "Σf={total}");
        for w in s.windows(2) {
            assert!(w[0] <= w[1] + 1e-15, "S 须单调不减");
        }
        // cs_sched = cs 与 None 逐位一致（调度保留规则即主口径）
        let (s2, f2) = series_dp(m, 11, &ys, &cs, 5, Strategy::New, &draw, 5, Some(&cs));
        assert_eq!(s, s2);
        assert_eq!(f, f2);
    }

    /// 状态收缩合同（Python 实际强制的两条）：L+X ≤ H（重抽预算 dd=X 上限）
    /// 与 L+Sx ≤ H（手牌数 r_u = H−L−Sx ≥ 0）——注意 L+X+Sx 无联合约束
    /// （Sx 在留牌里、X 在重抽里，不共用手牌槽位）。
    #[test]
    fn dp_states_bounded_by_h() {
        let m = 9;
        let ys = [4, 3, 1];
        let cs = [2, 1, 1];
        let h = 4u32;
        let deck_left = m - h;
        let max_e = ys.iter().sum::<u32>().min(deck_left);
        let mut states: States = Vec::new();
        states.push(((0, 0, 0), EDist::single()));
        for i in 0..ys.len() {
            states = dp_layer(&states, ys[i], cs[i], cs[i], h, Strategy::New, max_e);
        }
        for ((l, x, sx), _) in &states {
            assert!(l + x <= h, "L+X=({l}+{x}) 超 H={h}");
            assert!(l + sx <= h, "L+Sx=({l}+{sx}) 超 H={h}");
        }
    }
}
