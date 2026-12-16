//! 达标抽取直方图（F8/F9；对应 analysis.py「F8/F9/F34 达标概率」节
//! `_completion_hist`）。
//!
//! f[s] = Σ_{xᵢ ≥ needsᵢ, Σx = s} Π C(remainingᵢ, xᵢ)：与旧版逐路径枚举恒等
//! （同一组组合数、同一约束），按种类逐个卷积——复杂度从 Π(yᵢ−cᵢ+1) 指数级
//! 降为 O(n·Y)。未归一（存组合数计数，非概率），归一除法在消费方（检索层
//! F35 / T65）做。
//!
//! Python 侧 `lru_cache(maxsize=200000)`（跨 t / 跨策略共享）不移植：纯函数由
//! 调用方按需缓存，语义不变。
//!
//! 精度合同：累加项 `p0·C(rem,x)` = f64 × 精确整数 → 整数一次转 f64 再乘
//! （与 CPython `float * int` 逐位一致）；卷积顺序、枚举顺序照抄 analysis.py。

use super::combo::comb;

/// F8/F9：从 `remaining` 张各卡种里抽到全部达标所需 `needs` 张的抽取构成直方图
/// ——f[s] = 各卡种各抽 xᵢ（xᵢ ≥ needsᵢ）且 Σx = s 的组合数计数之和
/// （analysis.py `_completion_hist`）。
///
/// `zip` 语义与 Python 一致：`needs` 较短时只卷积前缀种类。卷积后数组长度 =
/// 前一长度 + remainingᵢ（与 Python `f = [0.0] * (len(prev) + rem_i)` 一致）。
#[must_use]
pub fn completion_hist(remaining: &[u32], needs: &[u32]) -> Vec<f64> {
    let mut f: Vec<f64> = vec![1.0];
    for (&rem_i, &need_i) in remaining.iter().zip(needs.iter()) {
        let prev = std::mem::take(&mut f);
        let mut cur = vec![0.0; prev.len() + rem_i as usize];
        for (s0, &p0) in prev.iter().enumerate() {
            // Python `if not p0:`——零项跳过（不影响求和序，只省零乘）
            if p0 == 0.0 {
                continue;
            }
            for x in need_i..=rem_i {
                let w = comb(i64::from(rem_i), i64::from(x));
                if w != 0 {
                    cur[s0 + x as usize] += p0 * w as f64;
                }
            }
        }
        f = cur;
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hist_empty_is_one() {
        assert_eq!(completion_hist(&[], &[]), vec![1.0]);
    }

    #[test]
    fn hist_single_kind_counts_comb() {
        // remaining=[4], needs=[2]：f[s] = C(4,s)，s<2 为 0；长度 = 1 + 4
        assert_eq!(completion_hist(&[4], &[2]), vec![0.0, 0.0, 6.0, 4.0, 1.0]);
        // needs=0：全量 C(4,s)（含 s=0）
        assert_eq!(completion_hist(&[4], &[0]), vec![1.0, 4.0, 6.0, 4.0, 1.0]);
    }

    #[test]
    fn hist_two_kinds_convolve() {
        // remaining=[2,2], needs=[1,1]：s=2: C(2,1)²=4；s=3: 2·1+1·2=4；s=4: 1
        assert_eq!(
            completion_hist(&[2, 2], &[1, 1]),
            vec![0.0, 0.0, 4.0, 4.0, 1.0]
        );
    }

    #[test]
    fn hist_zip_stops_at_shorter_needs() {
        // Python zip(remaining, needs) 语义：needs 短则只卷前缀
        assert_eq!(
            completion_hist(&[4, 2], &[2]),
            vec![0.0, 0.0, 6.0, 4.0, 1.0]
        );
    }
}
