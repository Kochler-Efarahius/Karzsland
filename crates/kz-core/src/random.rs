//! 随机工具（T22，决策 #56）：首页第三屏「今日一卡」每次启动随机取一张可构筑官方卡。
//!
//! 纪律说明（lib.rs「零时钟零随机」）：`Rng` 是**纯确定性结构**——不碰 SystemTime、
//! 不碰线程随机源，种子由调用方注入（kz-app 用系统时间当种子；测试用固定种子），
//! 纯函数属性与可测试性（RNG 注入，决策 #56 明文）都不破。

/// xorshift64* PRNG：约 30 行、无外部依赖（决策 #25 体积目标——不加 rand）。
/// 种子 0 会让 xorshift 锁死在全零态，new 里换成黄金比例常数避坑。
pub struct Rng(u64);

impl Rng {
    /// 显式种子构造（测试注入固定种子；运行时由调用方给熵）。
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15 // 黄金比例常数，仅避开非法的 0
        } else {
            seed
        })
    }

    /// 下一枚 64 位随机数（xorshift 移位 + M_0 乘法混淆）。
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// [0, n) 均匀整数：拒绝采样（`below` 的模偏差用拒绝区消除——
    /// 接受区宽度是 n 的整数倍，取模严格均匀）。n = 0 是调用方 bug，panic。
    pub fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "Rng::below(0) —— 调用方必须先判空");
        let n64 = n as u64;
        let accept_zone = u64::MAX - (u64::MAX % n64); // n 的整数倍上界
        loop {
            let v = self.next_u64();
            if v < accept_zone {
                return (v % n64) as usize;
            }
        }
    }
}

/// 随机取一张**可构筑**官方卡（决策 #32/#33：仅 Official 类别；老兵、衍生物不可构筑）。
/// O(n) 单遍两次（1745 卡微秒级，首页启动一次，不值预建索引）；空集返回 None（防御）。
pub fn random_buildable_card<'a>(data: &'a OfficialData, rng: &mut Rng) -> Option<&'a Card> {
    let total = data.cards.iter().filter(|c| c.buildable()).count();
    if total == 0 {
        return None;
    }
    let pick = rng.below(total);
    data.cards.iter().filter(|c| c.buildable()).nth(pick)
}

/// 随机抽 n 张**可构筑**官方卡，不重复（Fisher-Yates 前缀部分洗牌——只洗前 n 个
/// 位置，O(pool) 起、不整池洗）。n > 池容量时返回全池洗牌序；n = 0 返回空。
/// 首页第三/四屏卡牌墙池（2026-12-11 返工新增）：墙格循环取用 `i % 池长`，
/// 池 ≥ 视口格数时墙内零重复。
pub fn random_buildable_sample<'a>(
    data: &'a OfficialData,
    rng: &mut Rng,
    n: usize,
) -> Vec<&'a Card> {
    let mut pool: Vec<usize> = data
        .cards
        .iter()
        .enumerate()
        .filter(|(_, c)| c.buildable())
        .map(|(i, _)| i)
        .collect();
    let n = n.min(pool.len());
    for i in 0..n {
        let j = i + rng.below(pool.len() - i);
        pool.swap(i, j);
    }
    pool.into_iter()
        .take(n)
        .map(|i| &data.cards[i])
        .collect()
}

use crate::index::OfficialData;
use crate::model::Card;
