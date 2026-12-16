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
    core_for_hand, expected_kept, mulligan_distribution, natural_rate, start_distribution,
    top_hands, Strategy,
};

const GOLDEN_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/analysis_golden.json"
);

/// 用例表（与旧库 `tests/test_analysis_golden.py` 的 CASES 一致）：
/// (金样键, 牌组各卡张数, 各目标原始阈值, 调度策略, M 参数覆盖)。
/// 旧实现 compute 的预处理照抄：目标 = 牌组前 raw_cs.len() 种；c 钳到 [1, y]；
/// M 默认 = Σ牌组张数 + 1（validation.totalWithHq），且 M = max(M, Y)。
const CASES: &[(&str, &[u32], &[u32], Strategy, Option<u32>)] = &[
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

/// T64 段逐例引擎参数（与旧库 `run_case` 的 params/extra 一致）：
/// (CASES 下标, k, b, q, tstar, C_ref)。t1/t2 恒为默认 2/5；C_ref 仅 routes 例
/// 非 None = max(1, min(Σroute))（compute 路线段规则；只作 core_for_hand 入参，
/// 路线容斥本体是 T65）；retrieval 例不影响本链路（检索段属 T65）。
const T64_CASES: &[(usize, u32, u32, f64, u32, Option<u32>)] = &[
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
