//! T63 引擎金样对拍：起手分布（F1）与调度分布（F2/F3/F27）产出字段
//! × 旧实现金样 `analysis_golden.json`（字节级复制自旧库 2026-12-04 DP 改造版）。
//!
//! 对拍字段（字段归属以旧实现 analysis.py 实际产出为准）：
//! - `kpi.{first,second}.E_d`（F30 前半，由起手分布派生）
//! - `kpi.{first,second}.S_nat`（F26，由起手分布派生）
//! - `hands.{first,second}`（F27 调度分布按 (−p,k) 排序；金样是旧版截断上限 6 的
//!   前缀——T23 后录值的 6 例上限才是 30，故按「金样 = 本实现排序列表前缀」逐条比）
//!
//! E_Zphys / Cb_phys 混入 T64 的 E_Zs、其余段属 T64/T65，本轮不断言；
//! 整案例 compute 对拍留 T65。容差与旧库 `tests/test_analysis_golden.py` 同式：
//! `|a−b| ≤ 1e-9·max(1, |b|)`（金样 b 为基准）。

use std::fs;

use kz_core::analysis::{
    expected_kept, mulligan_distribution, natural_rate, start_distribution, top_hands, Strategy,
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
