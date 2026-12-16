//! 起手分布与调度分布（F1–F3 / F26 / F27 / F30-E[d]；对应 analysis.py
//! 「F1–F3 起手与调度」节：`start_distribution` / `mulligan_distribution`，
//! 以及 `compute` 内联的 S_nat / E_d / hands 排序）。
//!
//! - **F1 起手分布** P(r) = Πᵢ C(yᵢ, rᵢ)·C(M−Y, H−Σr) / C(M, H)：分子是「各目标
//!   种类各取 rᵢ 张、其余从非目标牌补足」的取法数，分母是整个起手空间
//!   （计算公式_ai使用版.docx §4.1）。域：0≤rᵢ≤yᵢ、Σrᵢ≤H。
//! - **F2 留牌** lᵢ = min(rᵢ, cᵢ)；**F3 调度后分布** A_k = Σ_r P(r)·Πᵢ
//!   C(yᵢ−lᵢ, kᵢ−lᵢ)·C(M−Y, H−Σk) / C(M−Σl, H−Σl)（§4.3；Python 里
//!   C(M−Y, d−Σkk) 与 C(M−Y, H−Σk) 代数恒等，实现照抄 Python 形式）。
//! - **F27 策略 π**：new 取 lᵢ=min(rᵢ,cᵢ)（当前规则）；old 取 lᵢ=rᵢ（旧版全留
//!   目标）；none 不调度（手牌=起手，A_k=P(k)）。
//! - **F26 S_nat** = Σ_{rᵢ≥cᵢ ∀i} P(r)（调度前起手天然达标率，天胡率）。
//! - **F30 前半 E[d]** = H − Σᵢ E[lᵢ] = H − Σ_r P(r)·Σᵢ min(rᵢ,cᵢ)（调度洗回
//!   补抽期望张数）；E_Zphys/Cb_phys 拼接 E[Z_s] 的部分待 T64/T65。
//!
//! Python 侧的 `lru_cache`（按 (M,Y,ys,H) / (…,cs,strategy) 缓存）不移植：
//! 纯函数由调用方按需缓存，语义不变。

use super::combo::{comb, comb_product, vectors};

/// 调度策略 π（analysis.py 字符串 `"none" / "old" / "new"`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// 不调度：手牌 = 起手（A_k = P(k)）。
    None,
    /// 旧版规则：目标全留，lᵢ = rᵢ。
    Old,
    /// 当前规则：lᵢ = min(rᵢ, cᵢ)。
    New,
}

/// 插入序的手牌向量分布：键 = 各目标种类张数向量 k（或起手向量 r），值 = 概率。
///
/// 插入序对应 Python dict 的插入序（先枚举先插入、同键累加）——同键多次累加的
/// 浮点求和顺序、以及 E_d / S_nat / mulligan 的遍历顺序都依赖它，金样 1e-9 对拍
/// 要求逐位一致，故不用无序哈希容器。
#[derive(Debug, Clone, Default)]
pub struct HandDist {
    keys: Vec<Vec<u32>>,
    probs: Vec<f64>,
}

impl HandDist {
    /// 空分布。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 键数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 按插入序遍历（向量, 概率）。
    pub fn iter(&self) -> impl Iterator<Item = (&[u32], f64)> {
        self.keys
            .iter()
            .map(Vec::as_slice)
            .zip(self.probs.iter().copied())
    }

    /// 查某向量的概率（不存在为 None）。
    #[must_use]
    pub fn get(&self, key: &[u32]) -> Option<f64> {
        self.keys
            .iter()
            .position(|k| k == key)
            .map(|i| self.probs[i])
    }

    /// Python `if p: out[r] = out.get(r, 0.0) + p`：p=0 不入分布；同键按插入序累加。
    pub(crate) fn add(&mut self, key: &[u32], p: f64) {
        if p == 0.0 {
            return;
        }
        if let Some(i) = self.keys.iter().position(|k| k == key) {
            self.probs[i] += p;
        } else {
            self.keys.push(key.to_vec());
            self.probs.push(p);
        }
    }
}

/// F1：起手构成 r 的概率分布 P(r)（analysis.py `start_distribution`）。
///
/// 实现照抄 Python：`Π C(yᵢ, rᵢ) · C(M−Y, H−s)` 在整数域精确乘完、除法点一次转
/// f64（与 CPython 大整数真除「精确整数→各转 f64→相除」逐位一致）。
#[must_use]
pub fn start_distribution(m: u32, y: u32, ys: &[u32], h: u32) -> HandDist {
    let mut out = HandDist::new();
    let denom = comb(i64::from(m), i64::from(h));
    if denom == 0 {
        return out;
    }
    for r in vectors(ys, h, 0) {
        let s: u32 = r.iter().sum();
        let pairs: Vec<(u32, u32)> = ys.iter().copied().zip(r.iter().copied()).collect();
        let prod = comb_product(&pairs);
        let numer = prod.saturating_mul(comb(
            i64::from(m) - i64::from(y),
            i64::from(h) - i64::from(s),
        ));
        let p = numer as f64 / denom as f64;
        out.add(&r, p);
    }
    out
}

/// F2/F3/F27：策略 π 下调度后手牌向量 k 的概率分布
/// （analysis.py `mulligan_distribution`）。
///
/// 遍历序照抄 Python：按起手分布插入序取 r，每种 r 内按向量枚举序取补抽 kk，
/// 结果按遇序累加进插入序容器（同键 k 多次累加的求和顺序影响末位浮点，金样
/// 对拍敏感）。浮点表达式严格左结合 `(pr·cp)·C/denom`，不得代数重排。
#[must_use]
pub fn mulligan_distribution(
    m: u32,
    y: u32,
    ys: &[u32],
    cs: &[u32],
    h: u32,
    strategy: Strategy,
) -> HandDist {
    let mut out = HandDist::new();
    for (r, pr) in start_distribution(m, y, ys, h).iter() {
        let l: Vec<u32> = match strategy {
            Strategy::None => {
                out.add(r, pr);
                continue;
            }
            // old：目标全留
            Strategy::Old => r.to_vec(),
            // new：lᵢ = min(rᵢ, cᵢ)
            Strategy::New => r
                .iter()
                .zip(cs.iter())
                .map(|(ri, ci)| (*ri).min(*ci))
                .collect(),
        };
        let sum_l: u32 = l.iter().sum();
        let d = i64::from(h) - i64::from(sum_l);
        if d < 0 {
            continue;
        }
        // lᵢ ≤ rᵢ ≤ yᵢ，相减不溢出；saturating_sub 仅作防御
        let rem: Vec<u32> = ys
            .iter()
            .zip(l.iter())
            .map(|(yi, li)| yi.saturating_sub(*li))
            .collect();
        let denom = comb(i64::from(m) - i64::from(sum_l), d);
        if denom == 0 {
            continue;
        }
        for kk in vectors(&rem, d as u32, 0) {
            let k: Vec<u32> = l.iter().zip(kk.iter()).map(|(li, ki)| li + ki).collect();
            let sum_kk: u32 = kk.iter().sum();
            let pairs: Vec<(u32, u32)> = rem.iter().copied().zip(kk.iter().copied()).collect();
            let cp = comb_product(&pairs);
            let c = comb(i64::from(m) - i64::from(y), d - i64::from(sum_kk));
            // analysis.py：p = pr * comb_product(...) * C(M−Y, d−Σkk) / denom
            let p = pr * cp as f64 * c as f64 / denom as f64;
            out.add(&k, p);
        }
    }
    out
}

/// Σ_r P(r)·Σᵢ min(rᵢ, cᵢ)——保留目标期望（analysis.py `compute` E_d 内联段）。
///
/// 遍历序 = 分布插入序，`ed += pr·Σmin` 的浮点累加顺序与 Python 一致。
#[must_use]
pub fn expected_kept(dist: &HandDist, cs: &[u32]) -> f64 {
    let mut ed = 0.0;
    for (r, pr) in dist.iter() {
        let kept: u32 = r.iter().zip(cs.iter()).map(|(ri, ci)| (*ri).min(*ci)).sum();
        ed += pr * kept as f64;
    }
    ed
}

/// F30 前半：E[d] = H − Σᵢ E[lᵢ]——调度洗回补抽期望张数
/// （analysis.py `compute` 物理成本段的 `m["E_d"] = H − ed`）。
#[must_use]
pub fn expected_mulligan_draws(m: u32, y: u32, ys: &[u32], cs: &[u32], h: u32) -> f64 {
    f64::from(h) - expected_kept(&start_distribution(m, y, ys, h), cs)
}

/// F26：调度前起手天然达标率（天胡率）S_nat = Σ_{rᵢ≥cᵢ ∀i} P(r)
/// （analysis.py `compute` 尾部 S_nat 内联段；遍历序敏感同 [`expected_kept`]）。
#[must_use]
pub fn natural_rate(dist: &HandDist, cs: &[u32]) -> f64 {
    let mut nat = 0.0;
    for (r, pr) in dist.iter() {
        if r.iter().zip(cs.iter()).all(|(ri, ci)| ri >= ci) {
            nat += pr;
        }
    }
    nat
}

/// 调度后分布按 (−p, k) 排序取前 `limit` 个——analysis.py `compute` 起手分布
/// 图表段 `sorted(A.items(), key=lambda kv: (-kv[1], kv[0]))[:30]`。
#[must_use]
pub fn top_hands(dist: &HandDist, limit: usize) -> Vec<(Vec<u32>, f64)> {
    let mut v: Vec<(Vec<u32>, f64)> = dist.iter().map(|(k, p)| (k.to_vec(), p)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(limit);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// n1_y4_c2 金样首例：M=5, Y=4, ys=[4], cs=[2]。
    #[test]
    fn start_distribution_n1_matches_golden_shape() {
        let dist = start_distribution(5, 4, &[4], 4);
        // r=4: C(4,4)·C(1,0)/C(5,4) = 1/5；r=3: C(4,3)·C(1,1)/5 = 4/5
        assert_eq!(dist.get(&[4]), Some(0.2));
        assert_eq!(dist.get(&[3]), Some(0.8));
        assert_eq!(dist.len(), 2);
    }

    /// 概率质量守恒（调度分布 Σ = 1，容差 1e-12）。
    #[test]
    fn distributions_sum_to_one() {
        for strategy in [Strategy::None, Strategy::Old, Strategy::New] {
            let mul = mulligan_distribution(9, 8, &[4, 3, 1], &[2, 1, 1], 5, strategy);
            let total: f64 = mul.iter().map(|(_, p)| p).sum();
            assert!(
                (total - 1.0).abs() < 1e-12,
                "strategy {strategy:?} sum {total}"
            );
        }
    }

    /// F2/F27 语义：none 不改手牌、old 全留目标。
    #[test]
    fn strategy_none_equals_start_distribution() {
        let start = start_distribution(6, 5, &[3, 2], 4);
        let none = mulligan_distribution(6, 5, &[3, 2], &[1, 2], 4, Strategy::None);
        assert_eq!(start.len(), none.len());
        for (k, p) in start.iter() {
            assert_eq!(none.get(k), Some(p), "k={k:?}");
        }
    }

    /// E[d] 语义：cs 全 1 且起手必有目标时 E[d] = H − E[目标数]。
    #[test]
    fn expected_mulligan_draws_basic() {
        // ys=[4], cs=[2], H=4：E[kept] = 0.8·min(3,2)+0.2·min(4,2) = 2.0 → E[d]=2.0
        let e_d = expected_mulligan_draws(5, 4, &[4], &[2], 4);
        assert!((e_d - 2.0).abs() < 1e-12);
    }

    /// top_hands 排序：概率降序、同概率按向量字典序。
    #[test]
    fn top_hands_orders_by_prob_then_key() {
        let mul = mulligan_distribution(5, 4, &[4], &[2], 4, Strategy::New);
        let hands = top_hands(&mul, 30);
        assert_eq!(hands.len(), mul.len());
        for w in hands.windows(2) {
            assert!(w[0].1 >= w[1].1, "概率须降序");
        }
        assert_eq!(top_hands(&mul, 1).len(), 1);
    }
}
