//! random 域单测（T22-①）：真实 `data/` 全量加载——可构筑集基线 1612（决策 #32/#33）、
//! 固定种子确定性（RNG 注入，决策 #56）、均匀性粗检。

use std::fs::File;
use std::path::PathBuf;

use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    random_buildable_card, random_buildable_sample, OfficialData, Rng,
};

fn load_all() -> OfficialData {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let cards = load_official_from_reader(
        File::open(root.join("官方导出_official/cards.jsonl")).expect("打开 cards.jsonl"),
    )
    .expect("解析 cards");
    let relations = load_relations_from_reader(
        File::open(root.join("官方导出_official/relations.jsonl")).expect("打开 relations.jsonl"),
    )
    .expect("解析 relations");
    let hqs =
        load_hq_placeholders_from_reader(File::open(root.join("AI索引_ai-index/hqs.json")).expect("打开 hqs.json"))
            .expect("解析 hqs");
    OfficialData::build(cards, relations, hqs).expect("构建索引")
}

/// 基线：可构筑集 = 1612（决策 #32/#33），随机函数的定义域与之严格一致。
#[test]
fn buildable_domain_is_1612() {
    let data = load_all();
    let buildable = data.cards.iter().filter(|c| c.buildable()).count();
    assert_eq!(buildable, 1612, "可构筑基线变化——更新本测试与决策口径");
}

/// RNG 注入核心语义：同种子序列逐位一致（决策 #56「可测试」的验收面）。
#[test]
fn same_seed_same_sequence() {
    let mut a = Rng::new(42);
    let mut b = Rng::new(42);
    for _ in 0..64 {
        assert_eq!(a.next_u64(), b.next_u64());
    }
}

/// 种子 0 不锁死（xorshift 全零态陷阱，new 内换常数避坑）。
#[test]
fn zero_seed_does_not_stall() {
    let mut r = Rng::new(0);
    let first = r.next_u64();
    assert_ne!(first, 0);
    assert_ne!(r.next_u64(), first, "种子 0 输出序列不应恒定");
}

/// 随机一卡：固定种子确定性 + 结果恒在可构筑集内。
#[test]
fn random_card_deterministic_and_buildable() {
    let data = load_all();
    let mut a = Rng::new(7);
    let mut b = Rng::new(7);
    for _ in 0..16 {
        let ca = random_buildable_card(&data, &mut a).expect("1612 张非空必取到");
        let cb = random_buildable_card(&data, &mut b).expect("同上");
        assert_eq!(ca.id, cb.id, "同种子必须取到同一张");
        assert!(ca.buildable(), "随机结果必须可构筑（老兵/衍生物不可出现）");
    }
}

/// 不同种子确实产生不同卡（两次启动随机不同的机制面——不强求每次必异，16 种子统计）。
#[test]
fn different_seeds_give_variety() {
    let data = load_all();
    let seen: std::collections::HashSet<String> = (0..16)
        .map(|seed| {
            random_buildable_card(&data, &mut Rng::new(seed))
                .expect("非空必取到")
                .id
                .clone()
        })
        .collect();
    assert!(
        seen.len() >= 8,
        "16 个种子只出 {} 张不同卡——均匀性可疑",
        seen.len()
    );
}

/// below 均匀性粗检：n=7 投 7000 次，每桶都该出现（拒绝采样不塌桶）。
#[test]
fn below_covers_all_buckets() {
    let mut r = Rng::new(2026);
    let mut buckets = [0usize; 7];
    for _ in 0..7000 {
        buckets[r.below(7)] += 1;
    }
    for (i, &b) in buckets.iter().enumerate() {
        assert!(b > 0, "桶 {i} 从未被命中——分布塌陷");
    }
}

/// 洗牌前缀抽样（卡牌墙池）：不重复、全可构筑、n 超池 = 全池、固定种子确定。
#[test]
fn sample_buildable_unique_and_deterministic() {
    let data = load_all();
    let mut a = Rng::new(99);
    let mut b = Rng::new(99);
    let sa = random_buildable_sample(&data, &mut a, 120);
    let sb = random_buildable_sample(&data, &mut b, 120);
    assert_eq!(sa.len(), sb.len());
    let ids_a: std::collections::HashSet<&str> = sa.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids_a.len(), sa.len(), "样本内出现重复卡");
    assert!(sa.iter().all(|c| c.buildable()), "样本必须全可构筑");
    for (x, y) in sa.iter().zip(&sb) {
        assert_eq!(x.id, y.id, "同种子洗牌序必须一致");
    }
    // n 超池容量：返回全池洗牌序（1612）。
    let full = random_buildable_sample(&data, &mut Rng::new(1), 9999);
    assert_eq!(full.len(), 1612);
    let full_ids: std::collections::HashSet<&str> = full.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(full_ids.len(), 1612, "全池洗牌也不该有重复");
}
