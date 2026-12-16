//! 序列指标层（F13/F14 E[D]/η_D、F15–F17 E[Z_s]/η_Z、F18/F19 C_b/t_q、
//! F21/F22 二阶矩/窗口、F23/F24 h_t/R_t^rem、F25 CTE_q；对应 analysis.py
//! `metrics_from_table`）。
//!
//! 输入 = [`super::dp::series_dp`] 的 (S, f) 表，全部指标按表一次读出；L(t)
//! = H+b+ep+k·(t−1) 为第 t 回合累计净抽牌（F10/F11 的线性引擎解析式）。
//!
//! 精度合同：求和一律从 0 起按 t 升序左结合累加（Python `sum(gen)` 语义）；
//! Python 侧 `int·float` 一律「整数先转 f64 再乘」（[`Metrics::l_series`] 存
//! i64、乘点转换）；F20 自检式 E[Z_s] = E[D]+H+b+ep−1 属 compute 组装层（T65）
//! 不在本函数。
//!
//! 注：Python 版签名里的 `draw_of` 参数在函数体内从未使用（死参），未移植。

/// `metrics_from_table` 的一次完整读数（键名对应 analysis.py 返回 dict）。
#[derive(Debug, Clone, Default)]
pub struct Metrics {
    /// 序列长度 Z_D（`"Z_D"`）。
    pub z_d: usize,
    /// 完成回合阈值 T_c（`"T_c"`，core_for_hand 传入原样带出）。
    pub t_c: i64,
    /// 完成回合期望 E[D] = 1 + Σ_{t<Z_D}(1−S_t)（`"E_D"`；区别于 kpi 的
    /// E_d = 调度补抽期望）。
    pub e_d_completion: f64,
    /// 完成回合二阶矩 E2 = Σ t²·f_t（`"E2"`；kpi 不出、测试锚用）。
    pub e2: f64,
    /// 方差 max(0, E2−E_D²)（`"var"`）。
    pub variance: f64,
    /// σ = √var（`"sigma"`）。
    pub sigma: f64,
    /// CV = σ/E_D（`"CV"`；E_D=0 时 0）。
    pub cv: f64,
    /// 完成时累计净抽牌期望 E[Z_s] = Σ L(t)·f_t（`"E_Zs"`）。
    pub e_zs: f64,
    /// η_D = (Z_D−E_D)/(Z_D−1)；Z_D=1 时 1.0（`"eta_D"`）。
    pub eta_d: f64,
    /// η_Z = 1/E_Zs；E_Zs=0 时 0.0（`"eta_Z"`）。
    pub eta_z: f64,
    /// η_Z* = C_ref/E_Zs；两者任一为 0 时 0.0（`"eta_Zstar"`）。
    pub eta_z_star: f64,
    /// C_b = (E_Zs−C_ref)/C_ref；C_ref=0 时 0.0（`"Cb"`）。
    pub cb: f64,
    /// 分位回合 t_q = 首 个 S_t ≥ q 的 t，否则 Z_D（`"t_q"`）。
    pub t_q: usize,
    /// 尾部条件期望 CTE_q = Σ_{t≥t_q} t·f_t / (1−S_{t_q−1})；分母 ≤ 1e-12 时 0.0
    /// （`"CTE"`）。
    pub cte: f64,
    /// 风险率 h_t = f_t/(1−S_{t−1})；存活 ≤ 1e-12 时 0.0。下标 0 恒 0，1..=Z_D
    /// 有效（`"h"`）。
    pub hazard: Vec<f64>,
    /// 条件剩余 R_t^rem = 1 + Σ_{u=t}^{Z_D−1}(1−S_u)/(1−S_{t−1})；存活 ≤ 1e-12
    /// 时 1.0。下标 0 恒 0（`"Rrem"`）。
    pub r_rem: Vec<f64>,
    /// S_t*（t* 越界 [1,Z_D] 时 1.0）（`"S_tstar"`）。
    pub s_tstar: f64,
    /// R_t*（越界时 1.0）（`"R_tstar"`）。
    pub r_tstar: f64,
    /// 窗口概率 S[min(t2,Z_D)] − S[min(t1−1,Z_D)]（`"window_prob"`）。
    pub window_prob: f64,
    /// miss = 1 − S_t*（`"miss"`）。
    pub miss: f64,
    /// 累计净抽牌序列 L(t) = H+b+ep+k·(t−1)，t = 1..=Z_D（`"L"`，整数字段）。
    pub l_series: Vec<i64>,
}

/// 从 (S, f) 表一次读出全部指标（analysis.py `metrics_from_table`）。
///
/// - `h_size`/`ep`/`k`/`b`：手牌数 / 先后手附加抽 / 每回合额外抽 / 起手附加
///   （L(t) 的线性参数）；
/// - `t_c`：完成回合阈值（原样带出）；
/// - `q`/`tstar`/`t1`/`t2`：分位数 / 目标回合 / 窗口端点；
/// - `c_ref`：路线配额参考（None 记 0 → [`Metrics::cb`] 与
///   [`Metrics::eta_z_star`] 取 0；core_for_hand 已先按 Σcs 解析）。
///
/// S/f 传入长度 < 2 时按 Python 语义本地替换为 [0,1]（Z_D 兜底为 1）。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn metrics_from_table(
    s_in: &[f64],
    f_in: &[f64],
    h_size: u32,
    ep: u32,
    k: u32,
    b: u32,
    t_c: i64,
    q: f64,
    tstar: u32,
    t1: u32,
    t2: u32,
    c_ref: Option<u32>,
) -> Metrics {
    let mut z_d = s_in.len().saturating_sub(1);
    let mut s = s_in.to_vec();
    let mut f = f_in.to_vec();
    if z_d < 1 {
        z_d = 1;
        s = vec![0.0, 1.0];
        f = vec![0.0, 1.0];
    }
    // E_D = 1.0 + Σ_{t=1}^{Z_D−1}(1−S_t)——sum 从 0 起升序左结合，再 1.0+
    let e_d_completion = 1.0 + (1..z_d).map(|t| 1.0 - s[t]).sum::<f64>();
    let e2: f64 = (1..=z_d).map(|t| (t * t) as f64 * f[t]).sum();
    let variance = (e2 - e_d_completion * e_d_completion).max(0.0);
    let sigma = variance.sqrt();
    let cv = if e_d_completion != 0.0 {
        sigma / e_d_completion
    } else {
        0.0
    };
    // L(t) = H + b + ep + k·(t−1)（Python int 列表；乘点转 f64）
    let l_series: Vec<i64> = (1..=z_d)
        .map(|t| i64::from(h_size) + i64::from(b) + i64::from(ep) + i64::from(k) * (t as i64 - 1))
        .collect();
    let e_zs: f64 = (1..=z_d).map(|t| l_series[t - 1] as f64 * f[t]).sum();
    let eta_d = if z_d == 1 {
        1.0
    } else {
        (z_d as f64 - e_d_completion) / (z_d as f64 - 1.0)
    };
    let eta_z = if e_zs != 0.0 { 1.0 / e_zs } else { 0.0 };
    let total_c = i64::from(c_ref.unwrap_or(0));
    let cb = if total_c != 0 {
        (e_zs - total_c as f64) / total_c as f64
    } else {
        0.0
    };
    // t_q：首个 S_t ≥ q；全不满足保持 Z_D
    let t_q = (1..=z_d).find(|&t| s[t] >= q).unwrap_or(z_d);
    let mut cte = 0.0;
    let denom = if t_q >= 1 { 1.0 - s[t_q - 1] } else { 0.0 };
    if denom > 1e-12 {
        cte = (t_q..=z_d).map(|t| t as f64 * f[t]).sum::<f64>() / denom;
    }
    let mut hazard = vec![0.0; z_d + 1];
    let mut r_rem = vec![0.0; z_d + 1];
    for t in 1..=z_d {
        // 循环域 t ≥ 1，Python 的 `prev = S[t-1] if t >= 1 else 0.0` 后支不可达
        let prev = s[t - 1];
        let surv = 1.0 - prev;
        if surv > 1e-12 {
            hazard[t] = f[t] / surv;
            let rem: f64 = (t..z_d).map(|u| 1.0 - s[u]).sum();
            r_rem[t] = 1.0 + rem / surv;
        } else {
            r_rem[t] = 1.0;
        }
    }
    let hi_i = (t2 as usize).min(z_d);
    let lo_i = (t1 as usize).saturating_sub(1).min(z_d);
    let window_prob = s[hi_i] - s[lo_i];
    let in_star = tstar >= 1 && (tstar as usize) <= z_d;
    let s_tstar = if in_star { s[tstar as usize] } else { 1.0 };
    let r_tstar = if in_star { r_rem[tstar as usize] } else { 1.0 };
    Metrics {
        z_d,
        t_c,
        e_d_completion,
        e2,
        variance,
        sigma,
        cv,
        e_zs,
        eta_d,
        eta_z,
        eta_z_star: if total_c != 0 && e_zs != 0.0 {
            total_c as f64 / e_zs
        } else {
            0.0
        },
        cb,
        t_q,
        cte,
        hazard,
        r_rem,
        s_tstar,
        r_tstar,
        window_prob,
        miss: 1.0 - s_tstar,
        l_series,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手算全覆盖：S=[0,0.5,1.0]、f=[0,0.5,0.5]、H=4,b=0,ep=0,k=1,q=0.9,
    /// tstar=4（越界）、t1=2,t2=5、C_ref=None。
    #[test]
    fn metrics_hand_computed() {
        let met = metrics_from_table(
            &[0.0, 0.5, 1.0],
            &[0.0, 0.5, 0.5],
            4,
            0,
            1,
            0,
            6,
            0.9,
            4,
            2,
            5,
            None,
        );
        assert_eq!(met.z_d, 2);
        assert_eq!(met.t_c, 6);
        assert_eq!(met.e_d_completion, 1.5); // 1 + (1−0.5)
        assert_eq!(met.e2, 2.5); // 1·0.5 + 4·0.5
        assert_eq!(met.variance, 0.25); // 2.5 − 1.5²
        assert_eq!(met.sigma, 0.5);
        assert!((met.cv - 0.5 / 1.5).abs() < 1e-15);
        assert_eq!(met.l_series, vec![4, 5]);
        assert_eq!(met.e_zs, 4.5); // 4·0.5 + 5·0.5
        assert_eq!(met.eta_d, 0.5); // (2−1.5)/1
        assert!((met.eta_z - 1.0 / 4.5).abs() < 1e-15);
        assert_eq!(met.cb, 0.0); // C_ref None → 0
        assert_eq!(met.eta_z_star, 0.0);
        assert_eq!(met.t_q, 2); // S[1]=0.5 < 0.9，S[2]=1.0 ≥ 0.9
        assert_eq!(met.cte, 2.0); // (2·0.5)/(1−0.5)
        assert_eq!(met.hazard, vec![0.0, 0.5, 1.0]); // 0.5/1, 0.5/0.5
        assert_eq!(met.r_rem, vec![0.0, 1.5, 1.0]); // 1+(1−0.5)/1；1+0/0.5
        assert_eq!(met.s_tstar, 1.0); // tstar=4 > Z_D=2 → 兜底 1.0
        assert_eq!(met.r_tstar, 1.0);
        assert_eq!(met.window_prob, 0.5); // S[min(5,2)] − S[min(1,2)] = 1 − 0.5
        assert_eq!(met.miss, 0.0);
    }

    /// C_ref 解析路径：Cb = (E_Zs−C_ref)/C_ref、eta_Zstar = C_ref/E_Zs。
    #[test]
    fn metrics_with_c_ref() {
        let met = metrics_from_table(
            &[0.0, 0.5, 1.0],
            &[0.0, 0.5, 0.5],
            4,
            0,
            1,
            0,
            6,
            0.9,
            4,
            2,
            5,
            Some(3),
        );
        assert_eq!(met.cb, (4.5 - 3.0) / 3.0);
        assert!((met.eta_z_star - 3.0 / 4.5).abs() < 1e-15);
    }

    /// 短表兜底：len < 2 时本地替换 [0,1]（Z_D = 1）。
    #[test]
    fn metrics_short_table_falls_back() {
        let met = metrics_from_table(&[0.0], &[0.0], 4, 1, 1, 0, 6, 0.9, 4, 2, 5, None);
        assert_eq!(met.z_d, 1);
        assert_eq!(met.e_d_completion, 1.0); // Σ_{t<1} 空
        assert_eq!(met.e2, 1.0); // 1·f[1] = 1
        assert_eq!(met.l_series, vec![5]); // H+ep = 4+1
        assert_eq!(met.t_q, 1); // S[1] = 1 ≥ 0.9
        assert_eq!(met.hazard, vec![0.0, 1.0]); // f[1]/(1−S[0]) = 1
        assert_eq!(met.r_rem, vec![0.0, 1.0]); // 1 + 空/1
    }
}
