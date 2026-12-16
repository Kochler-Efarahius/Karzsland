//! 引擎金样对拍 × 旧实现金样 `analysis_golden.json`（字节级复制自旧库
//! 2026-12-04 DP 改造版）。
//!
//! T63 段（`golden_start_and_mulligan_fields_match`）——起手分布（F1）与调度
//! 分布（F2/F3/F27）产出字段：
//! - `kpi.{first,second}.E_d`（F30 前半，由起手分布派生）
//! - `kpi.{first,second}.S_nat`（F26，由起手分布派生）
//! - `hands.{first,second}`（F27 调度分布按 (−p,k) 排序；金样是旧版截断上限 6 的
//!   前缀——T23 后录值的 6 例上限才是 30，故按「金样 = 本实现排序列表前缀」逐条比）
//!
//! T64 段（`golden_series_dp_metrics_and_core_match`）——core_for_hand 链路
//! （series_dp F12/F34 + metrics_from_table F13–F25 + core_for_hand F10/F32）：
//! - `series.{p}.S`（S_t 序列）、`series.{p}.f`（f_t，全部 17 例）
//! - `series.{p}.h`（h_t 风险率）、`series.{p}.R`（R_t^rem 条件剩余）、
//!   `series.{p}.t` / `series.{p}.L`（整数段）——仅旧版 10 例有录值，T23 后
//!   录值的 7 例金样只存了 S/f
//! - `kpi.{p}` 的 metrics/core 直产 16 字段：T_c / Z_D / t_q（整数）+ E_D /
//!   sigma / CV / E_Zs / eta_D / eta_Z / eta_Zstar / Cb / CTE / S_tstar /
//!   R_tstar / window_prob / miss
//! - `strategies.{p}.{none,old,new}.{E_D,S_tstar}`（core_for_hand 换策略复算）
//!
//! 不锚定（compute 组装层，T65）：kpi.E_Zphys / Cb_phys（含检索 reach 修正）、
//! kpi.S_cursor / R_cursor（cursor 段）、delta、margins、retrieval、routes。
//! 容差与旧库 `tests/test_analysis_golden.py` 同式：`|a−b| ≤ 1e-9·max(1, |b|)`
//! （金样 b 为基准）。

use std::fs;

use kz_core::analysis::{
    compute, core_for_hand, expected_kept, mulligan_distribution, natural_rate, start_distribution,
    top_hands, ComputeParams, DeckSpec, HandSide, Kpi, Strategy, TargetSpec,
};

const GOLDEN_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/analysis_golden.json"
);

/// 用例行类型（收口批消 clippy type_complexity 警告的别名，结构原样）。
type GoldenCase = (
    &'static str,
    &'static [u32],
    &'static [u32],
    Strategy,
    Option<u32>,
);

/// 用例表（与旧库 `tests/test_analysis_golden.py` 的 CASES 一致）：
/// (金样键, 牌组各卡张数, 各目标原始阈值, 调度策略, M 参数覆盖)。
/// 旧实现 compute 的预处理照抄：目标 = 牌组前 raw_cs.len() 种；c 钳到 [1, y]；
/// M 默认 = Σ牌组张数 + 1（validation.totalWithHq），且 M = max(M, Y)。
const CASES: &[GoldenCase] = &[
    ("n1_y4_c2", &[4], &[2], Strategy::New, None),
    ("n2_k2b1", &[3, 2], &[1, 2], Strategy::New, None),
    ("n3_q95_t6_old", &[4, 3, 1], &[2, 1, 1], Strategy::Old, None),
    ("n3_none", &[2, 2, 2], &[1, 1, 1], Strategy::None, None),
    (
        "n4_c_clamp",
        &[4, 4, 2, 1],
        &[5, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n4_c_max",
        &[4, 4, 2, 1],
        &[4, 4, 2, 1],
        Strategy::New,
        None,
    ),
    (
        "n4_k3b2_second",
        &[3, 3, 2, 1],
        &[2, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n4_retrieval",
        &[4, 4, 2, 1],
        &[1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n4_routes3",
        &[2, 3, 2, 1],
        &[1, 2, 1, 1],
        Strategy::New,
        None,
    ),
    ("y_gt_m", &[4, 4], &[2, 2], Strategy::New, Some(5)),
    (
        "n6_y_mix",
        &[1, 2, 1, 2, 1, 2],
        &[1, 1, 1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n6_c2_mix",
        &[3, 2, 1, 2, 1, 2],
        &[2, 1, 1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n7_k2_y123",
        &[1, 2, 3, 1, 2, 3, 1],
        &[1, 1, 1, 1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n5_ret_routes",
        &[2, 2, 1, 1, 1],
        &[1, 1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    (
        "n6_old_second",
        &[2, 2, 2, 2, 2, 2],
        &[1, 1, 1, 1, 1, 1],
        Strategy::Old,
        None,
    ),
    (
        "n8_y2",
        &[2, 2, 2, 2, 2, 2, 2, 2],
        &[1, 1, 1, 1, 1, 1, 1, 1],
        Strategy::New,
        None,
    ),
    ("n2_ret_d0clamp", &[4, 2], &[1, 1], Strategy::New, Some(6)),
];

/// 旧库同式容差：|a−b| ≤ 1e-9·max(1, |b|)（b = 金样值）。
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * f64::max(1.0, b.abs())
}

fn f(v: &serde_json::Value, what: &str) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| panic!("金样 {what} 不是数值: {v}"))
}

#[test]
fn golden_start_and_mulligan_fields_match() {
    let raw = fs::read_to_string(GOLDEN_PATH).expect("读金样 fixtures/analysis_golden.json");
    let golden: serde_json::Value = serde_json::from_str(&raw).expect("解析金样 JSON");
    let obj = golden.as_object().expect("金样顶层是 dict");
    assert_eq!(obj.len(), CASES.len(), "金样例数与本测试用例表不一致");

    let mut assertions = 0usize;
    for &(name, deck_ys, raw_cs, strategy, m_override) in CASES {
        let g = &golden[name];
        let n = raw_cs.len();
        let ys: Vec<u32> = deck_ys[..n].to_vec();
        let cs: Vec<u32> = raw_cs
            .iter()
            .enumerate()
            .map(|(i, &c)| c.clamp(1, ys[i]))
            .collect();
        let y_total: u32 = ys.iter().sum();
        let m = m_override
            .unwrap_or(deck_ys.iter().sum::<u32>() + 1)
            .max(y_total);

        // M / Y（compute 预处理后）
        assert_eq!(u64::from(m), g["M"].as_u64().expect("M"), "{name} M");
        assert_eq!(u64::from(y_total), g["Y"].as_u64().expect("Y"), "{name} Y");
        assertions += 2;

        // targets 段（y/c 预处理结果）
        let g_targets = g["targets"].as_array().expect("targets");
        assert_eq!(g_targets.len(), n, "{name} targets 数");
        assertions += 1;
        for (i, t) in g_targets.iter().enumerate() {
            assert_eq!(
                t["y"].as_u64().expect("y"),
                u64::from(ys[i]),
                "{name} targets[{i}].y"
            );
            assert_eq!(
                t["c"].as_u64().expect("c"),
                u64::from(cs[i]),
                "{name} targets[{i}].c"
            );
            assertions += 2;
        }

        // 起手张数参数钳制照抄 compute：x_s = clamp(4, 1, M)；h_s = clamp(5, 1, M−1)
        // （n1_y4_c2 等小 M 例 h_s 被 M−1 钳到 4，不能硬编码 5）
        let x_s = 4u32.clamp(1, m);
        let h_s = 5u32.clamp(1, m.saturating_sub(1).max(1));
        for &(p, h) in [("first", x_s), ("second", h_s)].iter() {
            let kpi = &g["kpi"][p];

            // F30 前半 E_d 与 F26 S_nat：均由起手分布按插入序派生
            let start = start_distribution(m, y_total, &ys, h);
            let e_d = f64::from(h) - expected_kept(&start, &cs);
            let g_e_d = f(&kpi["E_d"], &format!("{name} kpi.{p}.E_d"));
            assert!(
                close(e_d, g_e_d),
                "{name} kpi.{p}.E_d: got {e_d:?} want {g_e_d:?}"
            );
            let s_nat = natural_rate(&start, &cs);
            let g_s_nat = f(&kpi["S_nat"], &format!("{name} kpi.{p}.S_nat"));
            assert!(
                close(s_nat, g_s_nat),
                "{name} kpi.{p}.S_nat: got {s_nat:?} want {g_s_nat:?}"
            );
            assertions += 2;

            // F27 调度分布 → hands 段（(−p, k) 排序取前 30）。
            // 金样 hands 是同算法更早版本的输出、截断上限 6（T23 后录值的 6 例上限
            // 才是 30；旧库现行测试亦不断言 hands）——旧库现行引擎同例输出的前缀与
            // 金样逐位一致（实测 n3_q95_t6_old），故按「金样 = 本实现排序列表前缀」
            // 对拍：金样有多少条就逐条比多少条，全部比对到 1e-9。
            let mul = mulligan_distribution(m, y_total, &ys, &cs, h, strategy);
            let hands = top_hands(&mul, 30);
            let g_hands = g["hands"][p].as_array().expect("hands");
            assert!(
                g_hands.len() <= hands.len(),
                "{name} hands.{p} 金样 {} 条超出本实现 {} 条（前缀应一致）",
                g_hands.len(),
                hands.len()
            );
            assertions += 1;
            for (i, (hand, g_hand)) in hands.iter().zip(g_hands.iter()).enumerate() {
                let g_k: Vec<u32> = g_hand["k"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{name} hands.{p}[{i}].k"))
                    .iter()
                    .map(|v| v.as_u64().expect("k 是整数") as u32)
                    .collect();
                assert_eq!(hand.0, g_k, "{name} hands.{p}[{i}].k");
                let g_p = f(&g_hand["p"], &format!("{name} hands.{p}[{i}].p"));
                assert!(
                    close(hand.1, g_p),
                    "{name} hands.{p}[{i}].p: got {:?} want {g_p:?}",
                    hand.1
                );
                assertions += 2;
            }
        }
    }
    println!("T63 金样对拍：{} 例、{assertions} 条断言全绿", CASES.len());
}

/// T64 段用例行类型（收口批消 clippy type_complexity 警告的别名，结构原样）。
type T64Case = (usize, u32, u32, f64, u32, Option<u32>);

/// T64 段逐例引擎参数（与旧库 `run_case` 的 params/extra 一致）：
/// (CASES 下标, k, b, q, tstar, C_ref)。t1/t2 恒为默认 2/5；C_ref 仅 routes 例
/// 非 None = max(1, min(Σroute))（compute 路线段规则；只作 core_for_hand 入参，
/// 路线容斥本体是 T65）；retrieval 例不影响本链路（检索段属 T65）。
const T64_CASES: &[T64Case] = &[
    (0, 1, 0, 0.9, 4, None),     // n1_y4_c2
    (1, 2, 1, 0.9, 4, None),     // n2_k2b1
    (2, 1, 0, 0.95, 6, None),    // n3_q95_t6_old
    (3, 1, 0, 0.9, 4, None),     // n3_none
    (4, 1, 0, 0.9, 4, None),     // n4_c_clamp
    (5, 1, 0, 0.9, 4, None),     // n4_c_max
    (6, 3, 2, 0.9, 4, None),     // n4_k3b2_second
    (7, 1, 0, 0.9, 4, None),     // n4_retrieval
    (8, 1, 0, 0.9, 4, Some(4)),  // n4_routes3: Σ=[5,4,5] → min 4
    (9, 1, 0, 0.9, 4, None),     // y_gt_m
    (10, 1, 0, 0.9, 4, None),    // n6_y_mix
    (11, 1, 0, 0.9, 4, None),    // n6_c2_mix
    (12, 2, 0, 0.9, 4, None),    // n7_k2_y123
    (13, 1, 0, 0.9, 4, Some(3)), // n5_ret_routes: Σ=[5,3] → min 3
    (14, 1, 0, 0.9, 4, None),    // n6_old_second
    (15, 1, 0, 0.9, 4, None),    // n8_y2
    (16, 1, 0, 0.9, 4, None),    // n2_ret_d0clamp
];

/// 金样数值数组 → f64 向量。
fn fvec(v: &serde_json::Value, what: &str) -> Vec<f64> {
    v.as_array()
        .unwrap_or_else(|| panic!("金样 {what} 不是数组"))
        .iter()
        .enumerate()
        .map(|(i, x)| {
            x.as_f64()
                .unwrap_or_else(|| panic!("金样 {what}[{i}] 不是数值"))
        })
        .collect()
}

/// 金样整数标量。
fn iv(v: &serde_json::Value, what: &str) -> i64 {
    v.as_i64()
        .unwrap_or_else(|| panic!("金样 {what} 不是整数: {v}"))
}

/// 金样整数数组。
fn ivec(v: &serde_json::Value, what: &str) -> Vec<i64> {
    v.as_array()
        .unwrap_or_else(|| panic!("金样 {what} 不是数组"))
        .iter()
        .enumerate()
        .map(|(i, x)| {
            x.as_i64()
                .unwrap_or_else(|| panic!("金样 {what}[{i}] 不是整数"))
        })
        .collect()
}

/// 序列段逐元素对拍：先锁长度（防 zip 静默截断），再 1e-9 逐条比。
fn assert_series(got: &[f64], want: &[f64], what: &str, assertions: &mut usize) {
    assert_eq!(got.len(), want.len(), "{what} 长度");
    *assertions += 1;
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert!(
            (g - w).abs() <= 1e-9 * f64::max(1.0, w.abs()),
            "{what}[{i}]: got {g:?} want {w:?}"
        );
        *assertions += 1;
    }
}

/// T64 引擎金样对拍：core_for_hand 链路（series_dp + metrics_from_table）
/// 产出字段 × 金样 series / kpi / strategies 段。
#[test]
fn golden_series_dp_metrics_and_core_match() {
    let raw = fs::read_to_string(GOLDEN_PATH).expect("读金样 fixtures/analysis_golden.json");
    let golden: serde_json::Value = serde_json::from_str(&raw).expect("解析金样 JSON");
    assert_eq!(
        golden.as_object().expect("金样顶层是 dict").len(),
        CASES.len(),
        "金样例数与本测试用例表不一致"
    );

    let mut assertions = 0usize;
    for &(idx, k, b, q, tstar, c_ref) in T64_CASES {
        let (name, deck_ys, raw_cs, strategy, m_override) = CASES[idx];
        let g = &golden[name];
        let n = raw_cs.len();
        let ys: Vec<u32> = deck_ys[..n].to_vec();
        let cs: Vec<u32> = raw_cs
            .iter()
            .enumerate()
            .map(|(i, &c)| c.clamp(1, ys[i]))
            .collect();
        let y_total: u32 = ys.iter().sum();
        let m = m_override
            .unwrap_or(deck_ys.iter().sum::<u32>() + 1)
            .max(y_total);
        // 参数预处理同 compute：x_s = clamp(4,1,M)、h_s = clamp(5,1,M−1)
        let x_s = 4u32.clamp(1, m);
        let h_s = 5u32.clamp(1, m.saturating_sub(1).max(1));

        // strategies 段：core_for_hand 换策略复算（need_hands=False 同 compute）
        for &(st, st_name) in [
            (Strategy::None, "none"),
            (Strategy::Old, "old"),
            (Strategy::New, "new"),
        ]
        .iter()
        {
            for &(p, h, ep) in [("first", x_s, 0u32), ("second", h_s, 1u32)].iter() {
                let m2 = core_for_hand(
                    m, y_total, &ys, &cs, h, ep, k, b, st, q, tstar, 2, 5, c_ref, false,
                );
                let gs = &g["strategies"][p][st_name];
                let g_e_d = f(&gs["E_D"], &format!("{name} strategies.{p}.{st_name}.E_D"));
                assert!(
                    close(m2.met.e_d_completion, g_e_d),
                    "{name} strategies.{p}.{st_name}.E_D: got {:?} want {g_e_d:?}",
                    m2.met.e_d_completion
                );
                let g_s_ts = f(
                    &gs["S_tstar"],
                    &format!("{name} strategies.{p}.{st_name}.S_tstar"),
                );
                assert!(
                    close(m2.met.s_tstar, g_s_ts),
                    "{name} strategies.{p}.{st_name}.S_tstar: got {:?} want {g_s_ts:?}",
                    m2.met.s_tstar
                );
                assertions += 2;
            }
        }

        for &(p, h, ep) in [("first", x_s, 0u32), ("second", h_s, 1u32)].iter() {
            // 主口径：core_for_hand 全链（T_c → draw_of/Z_D → series_dp → metrics）
            let core = core_for_hand(
                m, y_total, &ys, &cs, h, ep, k, b, strategy, q, tstar, 2, 5, c_ref, false,
            );
            let met = &core.met;

            // ---- kpi 段（metrics_from_table / core_for_hand 直产 16 字段）----
            let kpi = &g["kpi"][p];
            assert_eq!(iv(&kpi["T_c"], "{name} T_c"), met.t_c, "{name} kpi.{p}.T_c");
            assert_eq!(
                iv(&kpi["Z_D"], "{name} Z_D") as usize,
                met.z_d,
                "{name} kpi.{p}.Z_D"
            );
            assert_eq!(
                iv(&kpi["t_q"], "{name} t_q") as usize,
                met.t_q,
                "{name} kpi.{p}.t_q"
            );
            assertions += 3;
            for (key, got) in [
                ("E_D", met.e_d_completion),
                ("sigma", met.sigma),
                ("CV", met.cv),
                ("E_Zs", met.e_zs),
                ("eta_D", met.eta_d),
                ("eta_Z", met.eta_z),
                ("eta_Zstar", met.eta_z_star),
                ("Cb", met.cb),
                ("CTE", met.cte),
                ("S_tstar", met.s_tstar),
                ("R_tstar", met.r_tstar),
                ("window_prob", met.window_prob),
                ("miss", met.miss),
            ] {
                let want = f(&kpi[key], &format!("{name} kpi.{p}.{key}"));
                assert!(
                    close(got, want),
                    "{name} kpi.{p}.{key}: got {got:?} want {want:?}"
                );
                assertions += 1;
            }

            // ---- series 段：S_t / f_t 全 17 例；h_t / R_t / t / L 仅旧版 10 例有录值 ----
            let ser = &g["series"][p];
            let g_s = fvec(&ser["S"], &format!("{name} series.{p}.S"));
            let g_f = fvec(&ser["f"], &format!("{name} series.{p}.f"));
            assert_eq!(met.z_d + 1, core.s.len(), "{name} {p} S 表长度");
            assert_series(
                &core.s[1..],
                &g_s,
                &format!("{name} series.{p}.S"),
                &mut assertions,
            );
            assert_series(
                &core.f[1..],
                &g_f,
                &format!("{name} series.{p}.f"),
                &mut assertions,
            );
            if let Some(g_h) = ser.get("h") {
                assert_series(
                    &met.hazard[1..],
                    &fvec(g_h, &format!("{name} series.{p}.h")),
                    &format!("{name} series.{p}.h"),
                    &mut assertions,
                );
                assert_series(
                    &met.r_rem[1..],
                    &fvec(&ser["R"], &format!("{name} series.{p}.R")),
                    &format!("{name} series.{p}.R"),
                    &mut assertions,
                );
                // t / L 为整数字段，精确相等
                let g_t = ivec(&ser["t"], &format!("{name} series.{p}.t"));
                let want_t: Vec<i64> = (1..=met.z_d as u64).map(|t| t as i64).collect();
                assert_eq!(g_t, want_t, "{name} series.{p}.t");
                let g_l = ivec(&ser["L"], &format!("{name} series.{p}.L"));
                assert_eq!(g_l, met.l_series, "{name} series.{p}.L");
                assertions += 2;
            }
        }
    }
    println!(
        "T64 金样对拍：{} 例、{assertions} 条断言全绿",
        T64_CASES.len()
    );
}

// ===================== T65 段：整案例 compute 对拍 =====================

/// T65 段逐例 compute 参数（与旧库 `run_case` 的 params/extra 一致）。
/// 未写字段 = 旧库默认值（x_s 4 / h_s 5 / t1 2 / t2 5，与 compute 内部缺省
/// 相同，走 None 路径）；retrieval = (ts, j)；routes 为空切片 = 未启用。
struct T65Case {
    /// [`CASES`] 下标。
    idx: usize,
    k: u32,
    b: u32,
    q: f64,
    tstar: u32,
    strategy: Strategy,
    /// M 覆盖（Python `params["M"]`）。
    m: Option<u32>,
    /// 游标回合 t（Python `params["t"]`）。
    cursor: u32,
    /// 主口径先后手 p（只影响 params 回显，两手恒全算）。
    primary: HandSide,
    /// 检索 (ts, j)；None = 未启用。
    retrieval: Option<(u32, u32)>,
    /// 路线表；空 = 未启用。
    routes: &'static [&'static [u32]],
}

const T65_CASES: &[T65Case] = &[
    T65Case {
        idx: 0,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n1_y4_c2
    T65Case {
        idx: 1,
        k: 2,
        b: 1,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n2_k2b1
    T65Case {
        idx: 2,
        k: 1,
        b: 0,
        q: 0.95,
        tstar: 6,
        strategy: Strategy::Old,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n3_q95_t6_old
    T65Case {
        idx: 3,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::None,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n3_none
    T65Case {
        idx: 7,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: Some((2, 0)),
        routes: &[],
    }, // n4_retrieval
    T65Case {
        idx: 8,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[&[1, 2, 1, 1], &[2, 1, 1, 0], &[1, 1, 2, 1]],
    }, // n4_routes3
    T65Case {
        idx: 4,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n4_c_clamp（raw c=5 → 截断警告）
    T65Case {
        idx: 5,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n4_c_max
    T65Case {
        idx: 6,
        k: 3,
        b: 2,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 3,
        primary: HandSide::Second,
        retrieval: None,
        routes: &[],
    }, // n4_k3b2_second（k=3、b=2、t=3、p=second）
    T65Case {
        idx: 9,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: Some(5),
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // y_gt_m（M=5 → Y 抬升警告）
    T65Case {
        idx: 10,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n6_y_mix
    T65Case {
        idx: 11,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n6_c2_mix
    T65Case {
        idx: 12,
        k: 2,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n7_k2_y123
    T65Case {
        idx: 13,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: Some((2, 0)),
        routes: &[&[1, 1, 1, 1, 1], &[1, 1, 1, 0, 0]],
    }, // n5_ret_routes
    T65Case {
        idx: 14,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::Old,
        m: None,
        cursor: 3,
        primary: HandSide::Second,
        retrieval: None,
        routes: &[],
    }, // n6_old_second
    T65Case {
        idx: 15,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: None,
        cursor: 1,
        primary: HandSide::First,
        retrieval: None,
        routes: &[],
    }, // n8_y2
    T65Case {
        idx: 16,
        k: 1,
        b: 0,
        q: 0.9,
        tstar: 4,
        strategy: Strategy::New,
        m: Some(6),
        cursor: 1,
        primary: HandSide::First,
        retrieval: Some((3, 0)),
        routes: &[],
    }, // n2_ret_d0clamp（M=6 → 首手 deck_left=2 钳制语义）
];

/// kpi 浮点键 → 字段（整数键 T_c/Z_D/t_q 走精确比较，不在此表）。
fn kpi_float(kpi: &Kpi, key: &str) -> f64 {
    match key {
        "E_d" => kpi.e_d,
        "E_D" => kpi.e_d_completion,
        "sigma" => kpi.sigma,
        "CV" => kpi.cv,
        "E_Zs" => kpi.e_zs,
        "E_Zphys" => kpi.e_zphys,
        "eta_D" => kpi.eta_d,
        "eta_Z" => kpi.eta_z,
        "eta_Zstar" => kpi.eta_z_star,
        "Cb" => kpi.cb,
        "Cb_phys" => kpi.cb_phys,
        "CTE" => kpi.cte,
        "S_tstar" => kpi.s_tstar,
        "R_tstar" => kpi.r_tstar,
        "window_prob" => kpi.window_prob,
        "miss" => kpi.miss,
        "S_nat" => kpi.s_nat,
        "S_cursor" => kpi.s_cursor,
        "R_cursor" => kpi.r_cursor,
        _ => panic!("未知 kpi 键 {key}"),
    }
}

/// margins / bottleneck 的 Option 数值字段：JSON null ↔ None、数值走 1e-9。
fn assert_opt_close(
    got: Option<f64>,
    want: &serde_json::Value,
    what: &str,
    assertions: &mut usize,
) {
    match got {
        Some(v) => {
            let w = f(want, what);
            assert!(close(v, w), "{what}: got {v:?} want {w:?}");
        }
        None => {
            assert!(
                want.is_null(),
                "{what}: 本实现为 null（无值），金样为 {want}"
            );
        }
    }
    *assertions += 1;
}

/// T65 引擎金样对拍：整案例 compute（17 例全字段）+ 每例耗时记录。
///
/// 覆盖段：M / Y / targets / kpi（22 键 × 双手）/ series（S、f 全例 +
/// h、R、t、L 金样有则比）/ strategies（3 策略 × 双手 × 2 字段）/ hands
/// （金样 = 排序前缀，同 T63）/ margins（swaps、thin、bottlenecks 全字段，
/// JSON null ↔ None）/ delta / retrieval（enabled、ts、j、双手 baseline 与
/// search）/ routes_series（n4_routes3、n5_ret_routes）。warnings 金样未录值，
/// 按旧库测试语义断言关键词（截断 / 抬升 / 其余为空）。
#[test]
fn golden_compute_whole_case_matches() {
    let raw = fs::read_to_string(GOLDEN_PATH).expect("读金样 fixtures/analysis_golden.json");
    let golden: serde_json::Value = serde_json::from_str(&raw).expect("解析金样 JSON");
    assert_eq!(
        golden.as_object().expect("金样顶层是 dict").len(),
        T65_CASES.len(),
        "金样例数与 T65 用例表不一致"
    );

    let mut assertions = 0usize;
    let mut timings: Vec<(&str, std::time::Duration)> = Vec::new();

    for case in T65_CASES {
        let (name, deck_ys, raw_cs, _, _) = CASES[case.idx];
        let g = &golden[name];
        let n = raw_cs.len();

        let deck = DeckSpec {
            m_default: deck_ys.iter().sum::<u32>() + 1,
            targets: (0..n)
                .map(|i| TargetSpec {
                    label: format!("牌{i:03}"),
                    y: deck_ys[i],
                    raw_c: raw_cs[i],
                })
                .collect(),
        };
        let params = ComputeParams {
            m: case.m,
            k: Some(case.k),
            b: Some(case.b),
            q: Some(case.q),
            tstar: Some(case.tstar),
            strategy: Some(case.strategy),
            cursor: Some(case.cursor),
            primary: Some(case.primary),
            retrieval_enabled: case.retrieval.is_some(),
            ts: case.retrieval.map(|(ts, _)| ts),
            j: case.retrieval.map(|(_, j)| j),
            routes_enabled: !case.routes.is_empty(),
            routes: case.routes.iter().map(|r| r.to_vec()).collect(),
            ..ComputeParams::default()
        };

        let t0 = std::time::Instant::now();
        let out = compute(&deck, &params).expect("compute ok");
        let elapsed = t0.elapsed();
        timings.push((name, elapsed));

        // ---- M / Y ----
        assert_eq!(u64::from(out.m), g["M"].as_u64().expect("M"), "{name} M");
        assert_eq!(u64::from(out.y), g["Y"].as_u64().expect("Y"), "{name} Y");
        assertions += 2;

        // ---- targets（y/c 整数精确）----
        let g_targets = g["targets"].as_array().expect("targets");
        assert_eq!(g_targets.len(), out.targets.len(), "{name} targets 数");
        assertions += 1;
        for (i, (t, gt)) in out.targets.iter().zip(g_targets.iter()).enumerate() {
            assert_eq!(
                u64::from(t.y),
                gt["y"].as_u64().expect("y"),
                "{name} targets[{i}].y"
            );
            assert_eq!(
                u64::from(t.c),
                gt["c"].as_u64().expect("c"),
                "{name} targets[{i}].c"
            );
            assertions += 2;
        }

        // ---- warnings（金样未录值；按旧库测试语义断言关键词）----
        match name {
            "n4_c_clamp" => assert!(
                out.warnings.iter().any(|w| w.contains("截断")),
                "{name} 应有截断警告: {:?}",
                out.warnings
            ),
            "y_gt_m" => assert!(
                out.warnings.iter().any(|w| w.contains("抬升")),
                "{name} 应有抬升警告: {:?}",
                out.warnings
            ),
            _ => assert!(
                out.warnings.is_empty(),
                "{name} warnings 应为空（含三项自检）: {:?}",
                out.warnings
            ),
        }
        assertions += 1;

        for (p, side) in [("first", HandSide::First), ("second", HandSide::Second)] {
            // ---- kpi（22 键 × 双手；T_c / Z_D / t_q 整数精确，余 1e-9）----
            let kpi = out.kpi.get(side);
            let gk = g["kpi"][p].as_object().expect("kpi 对象");
            assert_eq!(gk.len(), 22, "{name} kpi.{p} 键数");
            assertions += 1;
            for (key, want) in gk {
                match key.as_str() {
                    "T_c" => {
                        assert_eq!(kpi.t_c, iv(want, "{name} T_c"), "{name} kpi.{p}.T_c");
                    }
                    "Z_D" => {
                        assert_eq!(
                            kpi.z_d,
                            iv(want, "{name} Z_D") as usize,
                            "{name} kpi.{p}.Z_D"
                        );
                    }
                    "t_q" => {
                        assert_eq!(
                            kpi.t_q,
                            iv(want, "{name} t_q") as usize,
                            "{name} kpi.{p}.t_q"
                        );
                    }
                    _ => {
                        let got = kpi_float(kpi, key);
                        let w = f(want, &format!("{name} kpi.{p}.{key}"));
                        assert!(
                            close(got, w),
                            "{name} kpi.{p}.{key}: got {got:?} want {w:?}"
                        );
                    }
                }
                assertions += 1;
            }

            // ---- series 段（S / f 全例；h / R / t / L 金样有则比）----
            let ser = out.series.get(side);
            let gser = &g["series"][p];
            assert_series(
                &ser.s,
                &fvec(&gser["S"], &format!("{name} series.{p}.S")),
                &format!("{name} series.{p}.S"),
                &mut assertions,
            );
            assert_series(
                &ser.f,
                &fvec(&gser["f"], &format!("{name} series.{p}.f")),
                &format!("{name} series.{p}.f"),
                &mut assertions,
            );
            if gser.get("h").is_some() {
                assert_series(
                    &ser.h,
                    &fvec(&gser["h"], &format!("{name} series.{p}.h")),
                    &format!("{name} series.{p}.h"),
                    &mut assertions,
                );
                assert_series(
                    &ser.r,
                    &fvec(&gser["R"], &format!("{name} series.{p}.R")),
                    &format!("{name} series.{p}.R"),
                    &mut assertions,
                );
                let g_t = ivec(&gser["t"], &format!("{name} series.{p}.t"));
                let want_t: Vec<i64> = (1..=ser.t.len() as i64).collect();
                assert_eq!(g_t, want_t, "{name} series.{p}.t");
                let g_l = ivec(&gser["L"], &format!("{name} series.{p}.L"));
                assert_eq!(g_l, ser.l, "{name} series.{p}.L");
                assertions += 2;
            }

            // ---- strategies（3 策略 × 2 字段）----
            let st = out.strategies.get(side);
            for (st_name, pt) in [("none", &st.none), ("old", &st.old), ("new", &st.new)] {
                let gs = &g["strategies"][p][st_name];
                let ge_d = f(&gs["E_D"], &format!("{name} strategies.{p}.{st_name}.E_D"));
                assert!(
                    close(pt.e_d, ge_d),
                    "{name} strategies.{p}.{st_name}.E_D: got {:?} want {ge_d:?}",
                    pt.e_d
                );
                let gsts = f(
                    &gs["S_tstar"],
                    &format!("{name} strategies.{p}.{st_name}.S_tstar"),
                );
                assert!(
                    close(pt.s_tstar, gsts),
                    "{name} strategies.{p}.{st_name}.S_tstar: got {:?} want {gsts:?}",
                    pt.s_tstar
                );
                assertions += 2;
            }

            // ---- hands（金样 = 本实现 (−p,k) 排序列表前缀，同 T63）----
            let g_hands = g["hands"][p].as_array().expect("hands");
            let ours = out.hands.get(side);
            assert!(
                g_hands.len() <= ours.len(),
                "{name} hands.{p} 金样 {} 条超出本实现 {} 条（前缀应一致）",
                g_hands.len(),
                ours.len()
            );
            assertions += 1;
            for (i, (hand, gh)) in ours.iter().zip(g_hands.iter()).enumerate() {
                let g_k: Vec<u32> = gh["k"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{name} hands.{p}[{i}].k"))
                    .iter()
                    .map(|v| v.as_u64().expect("k 是整数") as u32)
                    .collect();
                assert_eq!(hand.k, g_k, "{name} hands.{p}[{i}].k");
                let gp = f(&gh["p"], &format!("{name} hands.{p}[{i}].p"));
                assert!(close(hand.p, gp), "{name} hands.{p}[{i}].p");
                assertions += 2;
            }

            // ---- margins（swaps / thin / bottlenecks 全字段，null ↔ None）----
            let marg = out.margins.get(side);
            let gm = &g["margins"][p];
            let g_swaps = gm["swaps"].as_array().expect("swaps");
            assert_eq!(
                g_swaps.len(),
                marg.swaps.len(),
                "{name} margins.{p}.swaps 数"
            );
            assertions += 1;
            for (i, (s, gs)) in marg.swaps.iter().zip(g_swaps.iter()).enumerate() {
                assert_eq!(
                    s.i,
                    gs["i"].as_u64().expect("i") as usize,
                    "{name} margins.{p}.swaps[{i}].i"
                );
                assert_opt_close(
                    s.delta,
                    &gs["delta"],
                    &format!("{name} margins.{p}.swaps[{i}].delta"),
                    &mut assertions,
                );
                assert_opt_close(
                    s.s_delta,
                    &gs["S_delta"],
                    &format!("{name} margins.{p}.swaps[{i}].S_delta"),
                    &mut assertions,
                );
                assertions += 1;
            }
            match (&marg.thin, gm["thin"].is_null()) {
                (None, true) => {}
                (Some(t), false) => {
                    let gth = &gm["thin"];
                    let gd = f(&gth["delta"], &format!("{name} margins.{p}.thin.delta"));
                    assert!(
                        close(t.delta, gd),
                        "{name} margins.{p}.thin.delta: got {:?} want {gd:?}",
                        t.delta
                    );
                    let gsd = f(&gth["S_delta"], &format!("{name} margins.{p}.thin.S_delta"));
                    assert!(
                        close(t.s_delta, gsd),
                        "{name} margins.{p}.thin.S_delta: got {:?} want {gsd:?}",
                        t.s_delta
                    );
                    assertions += 2;
                }
                _ => panic!("{name} margins.{p}.thin null 性不一致"),
            }
            assertions += 1;
            let g_bt = gm["bottlenecks"].as_array().expect("bottlenecks");
            assert_eq!(
                g_bt.len(),
                marg.bottlenecks.len(),
                "{name} margins.{p}.bottlenecks 数"
            );
            assertions += 1;
            for (i, (brow, gb)) in marg.bottlenecks.iter().zip(g_bt.iter()).enumerate() {
                assert_eq!(
                    brow.i,
                    gb["i"].as_u64().expect("i") as usize,
                    "{name} margins.{p}.bottlenecks[{i}].i"
                );
                assert_opt_close(
                    brow.b,
                    &gb["B"],
                    &format!("{name} margins.{p}.bottlenecks[{i}].B"),
                    &mut assertions,
                );
                assert_opt_close(
                    brow.beta,
                    &gb["beta"],
                    &format!("{name} margins.{p}.bottlenecks[{i}].beta"),
                    &mut assertions,
                );
                assertions += 1;
            }
        }

        // ---- delta（F31）----
        let gd = &g["delta"];
        let got_ed = out.delta.e_d;
        let want_ed = f(&gd["E_D"], &format!("{name} delta.E_D"));
        assert!(
            close(got_ed, want_ed),
            "{name} delta.E_D: got {got_ed:?} want {want_ed:?}"
        );
        let got_sts = out.delta.s_tstar;
        let want_sts = f(&gd["S_tstar"], &format!("{name} delta.S_tstar"));
        assert!(
            close(got_sts, want_sts),
            "{name} delta.S_tstar: got {got_sts:?} want {want_sts:?}"
        );
        assertions += 2;

        // ---- retrieval（enabled / ts / j / 双手 baseline + search）----
        if let Some(gret) = g.get("retrieval") {
            let gret = gret.as_object().expect("retrieval 对象");
            assert_eq!(
                gret.get("enabled").and_then(|v| v.as_bool()),
                Some(out.retrieval.enabled),
                "{name} retrieval.enabled"
            );
            assertions += 1;
            if out.retrieval.enabled {
                let ts = out.retrieval.ts.expect("启用应有 ts");
                let j = out.retrieval.j.expect("启用应有 j");
                assert_eq!(
                    gret.get("ts").and_then(|v| v.as_u64()),
                    Some(u64::from(ts)),
                    "{name} retrieval.ts"
                );
                assert_eq!(
                    gret.get("j").and_then(|v| v.as_u64()),
                    Some(u64::from(j)),
                    "{name} retrieval.j"
                );
                assertions += 2;
                let gseries = gret.get("series").expect("检索序列");
                let rseries = out.retrieval.series.as_ref().expect("检索序列（本实现）");
                for (p, side) in [("first", HandSide::First), ("second", HandSide::Second)] {
                    let rs = rseries.get(side);
                    let gp = &gseries[p];
                    assert_series(
                        &rs.baseline,
                        &fvec(&gp["baseline"], &format!("{name} retrieval.{p}.baseline")),
                        &format!("{name} retrieval.{p}.baseline"),
                        &mut assertions,
                    );
                    let search = rs.search.as_ref().expect("search（防御分支不可达）");
                    assert_series(
                        search,
                        &fvec(&gp["search"], &format!("{name} retrieval.{p}.search")),
                        &format!("{name} retrieval.{p}.search"),
                        &mut assertions,
                    );
                }
            } else {
                assert_eq!(gret.len(), 1, "{name} 关闭时金样只应有 enabled 键");
                assertions += 1;
            }
        }

        // ---- routes_series（容斥并集 S；金样只在两路线例有键）----
        if let Some(groutes) = g.get("routes_series") {
            let r = out
                .routes
                .as_ref()
                .expect("金样有 routes_series，本实现应有 routes 输出");
            for (p, side) in [("first", HandSide::First), ("second", HandSide::Second)] {
                assert_series(
                    r.series.get(side),
                    &fvec(&groutes[p], &format!("{name} routes_series.{p}")),
                    &format!("{name} routes_series.{p}"),
                    &mut assertions,
                );
            }
        } else {
            assert!(
                out.routes.is_none(),
                "{name} 金样无 routes_series，本实现不应有 routes 输出"
            );
            assertions += 1;
        }
    }

    println!(
        "T65 金样对拍：{} 例、{assertions} 条断言全绿",
        T65_CASES.len()
    );
    for (name, t) in &timings {
        println!("  耗时 {name}: {t:?}");
    }
    let total: std::time::Duration = timings.iter().map(|(_, t)| *t).sum();
    println!("  总耗时（17 例 compute 合计）: {total:?}");
}
