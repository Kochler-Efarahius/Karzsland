//! 组合数与整数向量枚举（对应 analysis.py「组合数与枚举」节：`C` / `comb_product` /
//! `vectors` / `clamp01`）。
//!
//! 精度合同（金样 1e-9 对拍的运算顺序敏感性，见 [`super`] 模块头）：
//! - [`comb`] 按 u64 乘积链**精确**计算（等价 Python `math.comb`），逐项整除、无舍入；
//! - [`comb_product`] 仍是精确整数积——Python 侧 `comb_product(...) * C(...)` 是大整数
//!   精确相乘后才在除法点一次性转 f64，f64 乘法按 IEEE 754 正确舍入，两者逐位一致；
//! - 越界组合数按公式规定为 0（`变量说明.md` §1：`C(a,b)` 越界时规定为 0）。

/// 组合数 C(a, b)；a<0 / b<0 / b>a 时为 0（analysis.py `C`）。
///
/// 乘积链 `result = result·(a−k+i) / i` 每步结果 = C(a−k+i, i) 为整数，逐项整除
/// 不丢精度；`checked_mul` 溢出时饱和到 u64::MAX（仅当 M 超出 compute 钳制域 1–60
/// 才可能，该域内一切中间值 < 2^63，行为与 Python 精确一致）。
#[must_use]
pub fn comb(a: i64, b: i64) -> u64 {
    if a < 0 || b < 0 || b > a {
        return 0;
    }
    let n = a as u64;
    let k = (b as u64).min(n - b as u64);
    let mut result: u64 = 1;
    for i in 1..=k {
        result = result
            .checked_mul(n - k + i)
            .and_then(|v| v.checked_div(i))
            .unwrap_or(u64::MAX);
    }
    result
}

/// 组合数连乘 Π C(a_j, b_j)（analysis.py `comb_product`）。
///
/// 保持**整数精确**（不得逐项先转 f64 再乘——会在中间舍入，破坏与 Python
/// 大整数精确乘 + 一次转 f64 的逐位一致性）。溢出饱和，域同 [`comb`]。
#[must_use]
pub fn comb_product(vals: &[(u32, u32)]) -> u64 {
    let mut p: u64 = 1;
    for &(a, b) in vals {
        p = p.saturating_mul(comb(i64::from(a), i64::from(b)));
    }
    p
}

/// 枚举 `0 ≤ v_i ≤ limits_i` 且 `min_sum ≤ Σv ≤ max_sum` 的整数向量
/// （analysis.py `vectors`）。
///
/// 输出顺序与 Python 递归同构：按分量下标从左到右、分量值从小到大深度优先，
/// 只按 `max_sum` 剪枝、`min_sum` 仅在叶子处判——顺序影响分布的插入序（浮点累加
/// 顺序），不得改动。
#[must_use]
pub fn vectors(limits: &[u32], max_sum: u32, min_sum: u32) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let mut cur = vec![0u32; limits.len()];
    vectors_rec(limits, max_sum, min_sum, 0, 0, &mut cur, &mut out);
    out
}

/// `vectors` 的深度优先递归（顺序敏感，见 [`vectors`]）。
fn vectors_rec(
    limits: &[u32],
    max_sum: u32,
    min_sum: u32,
    i: usize,
    total: u32,
    cur: &mut Vec<u32>,
    out: &mut Vec<Vec<u32>>,
) {
    if i == limits.len() {
        if total >= min_sum && total <= max_sum {
            out.push(cur.clone());
        }
        return;
    }
    // 剪枝不变量 total ≤ max_sum 保证减法不溢出，saturating_sub 仅作防御
    let hi = limits[i].min(max_sum.saturating_sub(total));
    for v in 0..=hi {
        cur[i] = v;
        vectors_rec(limits, max_sum, min_sum, i + 1, total + v, cur, out);
    }
}

/// 把 `x` 钳到 `[0, 1]`（analysis.py `clamp01`；DP 层 / 序列输出用，T64 起）。
/// NaN 原样返回，与 Python 分支版语义一致。
#[must_use]
pub fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comb_matches_known_values_and_zero_domain() {
        assert_eq!(comb(5, 2), 10);
        assert_eq!(comb(0, 0), 1);
        assert_eq!(comb(4, 4), 1);
        assert_eq!(comb(60, 30), 118_264_581_564_861_424);
        assert_eq!(comb(4, 5), 0);
        assert_eq!(comb(-1, 0), 0);
        assert_eq!(comb(3, -1), 0);
    }

    #[test]
    fn comb_product_multiplies_exactly() {
        assert_eq!(comb_product(&[]), 1);
        assert_eq!(comb_product(&[(4, 2), (3, 1), (1, 1)]), 18);
        assert_eq!(comb_product(&[(4, 5)]), 0);
    }

    #[test]
    fn vectors_enumerates_in_python_order() {
        // analysis.py: vectors([4], 5) → (0)..(4)；sum 上限剪枝
        assert_eq!(
            vectors(&[4], 5, 0),
            [vec![0], vec![1], vec![2], vec![3], vec![4]]
        );
        // DFS 序：第一分量从小到大，第二分量在每个第一分量下从小到大
        assert_eq!(
            vectors(&[2, 2], 2, 0),
            [
                vec![0, 0],
                vec![0, 1],
                vec![0, 2],
                vec![1, 0],
                vec![1, 1],
                vec![2, 0]
            ]
        );
        // min_sum 叶子过滤不改变枚举顺序
        assert_eq!(vectors(&[2, 1], 2, 2), [vec![1, 1], vec![2, 0]]);
        assert_eq!(vectors(&[3], 0, 0), [vec![0]]);
    }

    #[test]
    fn clamp01_edges() {
        assert_eq!(clamp01(-0.5), 0.0);
        assert_eq!(clamp01(0.25), 0.25);
        assert_eq!(clamp01(1.5), 1.0);
    }
}
