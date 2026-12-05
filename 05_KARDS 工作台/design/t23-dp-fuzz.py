# -*- coding: utf-8 -*-
"""T23 阶段二对拍：series_dp（调度层单趟 DP）vs 逐向量枚举参考实现（本文件内聚）。

用法（任意目录）：
    python design/t23-dp-fuzz.py [迭代数] [seed]
覆盖：
  - 主口径：三策略 × y 混合 1-4 × c 1..y × k/b 变体 × M=Y..Y+15（含 Y 抬升边界）
  - 多路线语义：cs_sched=c_keep（调度保留）/ cs_comp=cJ（完成配额）分离
  - heavy：每 25 例抽一个 n=8..13 的重例
判定：S/f 逐项相对误差 ≤ 1e-9；退出码非 0 = 对拍不过（DP 不得留在引擎）。
参考实现 _mulligan_ref/_probability_table_ref 与引擎 T23 前旧版（逐向量枚举）
同一组合数账本，行为以 2026-12-04 T21 验收为准。
"""
import random
import sys
from math import comb as _c
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "backend"))
import analysis  # noqa: E402

REL_TOL = 1e-9


def _C(a, b):
    if a < 0 or b < 0 or b > a:
        return 0
    return _c(int(a), int(b))


def _comb_prod(pairs):
    r = 1
    for a, b in pairs:
        r *= _C(a, b)
    return r


def _vectors(limits, max_sum, min_sum=0):
    n = len(limits)
    out = []
    cur = [0] * n

    def rec(i, total):
        if i == n:
            if min_sum <= total <= max_sum:
                out.append(tuple(cur))
            return
        hi = min(limits[i], max_sum - total)
        for v in range(hi + 1):
            cur[i] = v
            rec(i + 1, total + v)
    rec(0, 0)
    return out


def _mulligan_ref(M, Y, ys, c_sched, H, strategy):
    """旧引擎调度层（逐向量枚举）：none=整手保留无重抽；old=全保留目标+重抽非目标；new=保留至 c_sched。"""
    out = {}
    if strategy == "none":
        for r in _vectors(ys, H):
            p = _comb_prod([(y_i, r[i]) for i, y_i in enumerate(ys)]) * _C(M - Y, H - sum(r)) / _C(M, H)
            if p:
                out[r] = out.get(r, 0.0) + p
        return out
    for r in _vectors(ys, H):
        s = sum(r)
        p = _comb_prod([(y_i, r[i]) for i, y_i in enumerate(ys)]) * _C(M - Y, H - s) / _C(M, H)
        if not p:
            continue
        l = list(r) if strategy == "old" else [min(r[i], c_sched[i]) for i in range(len(r))]
        d = H - sum(l)
        if d < 0:
            continue
        denom2 = _C(M - sum(l), d)
        if denom2 == 0:
            continue
        rem = [ys[i] - l[i] for i in range(len(ys))]
        for kk in _vectors(rem, d):
            k = tuple(l[i] + kk[i] for i in range(len(ys)))
            px = p * _comb_prod([(rem[i], kk[i]) for i, rem_i in enumerate(rem)]) * _C(M - Y, d - sum(kk)) / denom2
            if px:
                out[k] = out.get(k, 0.0) + px
    return out


def _completion_ref(M, Y, H, ys, cs_comp, k, draws):
    n = len(ys)
    deck_left = M - H
    if draws < 0:
        return 0.0
    rem = [ys[i] - k[i] for i in range(n)]
    deck_left = min(deck_left, sum(rem) + (M - Y - H + sum(k)))
    draws = min(draws, deck_left)
    if draws == 0:
        return 1.0 if all(k[i] >= cs_comp[i] for i in range(n)) else 0.0
    denom = _C(deck_left, draws)
    if denom == 0:
        return 0.0
    needs = [max(0, cs_comp[i] - k[i]) for i in range(n)]
    if any(needs[i] > rem[i] for i in range(n)):
        return 0.0
    non_target = deck_left - sum(rem)
    f = (1.0,)
    for rem_i, need_i in zip(rem, needs):
        prev = f
        f = [0.0] * (len(prev) + rem_i)
        for s0, p0 in enumerate(prev):
            if not p0:
                continue
            for x in range(need_i, rem_i + 1):
                w = _C(rem_i, x)
                if w:
                    f[s0 + x] += p0 * w
    total = 0.0
    for s in range(0, min(draws, len(f) - 1) + 1):
        if f[s]:
            nt = draws - s
            if nt <= non_target:
                total += f[s] * _C(non_target, nt)
    r = total / denom
    return 0.0 if r < 0 else (1.0 if r > 1 else r)


def _probability_table_ref(M, Y, H, ys, cs_comp, A, max_t, draw_of):
    S = [0.0] * (max_t + 1)
    for t in range(1, max_t + 1):
        total = 0.0
        for k, pk in A.items():
            total += pk * _completion_ref(M, Y, H, ys, cs_comp, k, draw_of(t))
        S[t] = 0.0 if total < 0 else (1.0 if total > 1 else total)
    if max_t >= 1:
        S[max_t] = 1.0
    f = [0.0] * (max_t + 1)
    if max_t >= 1:
        f[1] = S[1]
        for t in range(2, max_t + 1):
            f[t] = max(0.0, S[t] - S[t - 1])
    return S, f


def close(a, b):
    return abs(a - b) <= REL_TOL * max(1.0, abs(b))


def draw_shapes(M, H, k, b, ep):
    deck_left = max(0, M - H)
    if k == 1 and b == 0 and ep == 0:
        return lambda t: max(0, t - 1)
    if k == 1 and b == 0:
        return lambda t: max(0, t)
    return lambda t: max(0, min(H + b + ep + k * (t - 1) - H, deck_left))


def run_case(rng, heavy=False):
    n = rng.randint(8, 13) if heavy else rng.randint(1, 8)
    ys = [rng.randint(1, 4) for _ in range(n)]
    cs = [rng.randint(1, y) for y in ys]
    Y = sum(ys)
    M = Y + rng.randint(0, 15)
    H = rng.randint(1, min(5, M))
    strategy = rng.choice(["new", "old", "none"])
    k = rng.choice([1, 1, 1, 2, 3])
    b = rng.choice([0, 0, 1, 2])
    ep = rng.choice([0, 1])
    draw_of = draw_shapes(M, H, k, b, ep)
    max_t = min(rng.randint(3, 30), max(0, M - H) + 1)
    if max_t < 1:
        return None
    bad = []
    # 主口径（c_sched = c_comp = cs）
    A_ref = _mulligan_ref(M, Y, ys, cs, H, strategy)
    ref_S, ref_f = _probability_table_ref(M, Y, H, ys, cs, A_ref, max_t, draw_of)
    new_S, new_f = analysis.series_dp(M, Y, ys, cs, H, strategy, draw_of, max_t)
    for t in range(1, max_t + 1):
        if not close(new_S[t], ref_S[t]):
            bad.append(("S", t, new_S[t], ref_S[t]))
        if not close(new_f[t], ref_f[t]):
            bad.append(("f", t, new_f[t], ref_f[t]))
    # 多路线语义：调度保留 c_keep=1 上界，完成配额 cJ 随机
    c_keep = [min(y_i, 1) for y_i in ys]
    cJ = [rng.randint(1, y_i) for y_i in ys]
    if rng.random() < 0.25:  # E3-P2：覆盖越界配额（c_sched>c、c_sched=0、c_comp>y）
        c_keep = [rng.randint(0, 2) for _ in ys]
        cJ = [rng.randint(0, y_i + 2) for y_i in ys]
    A_ck = _mulligan_ref(M, Y, ys, c_keep, H, strategy)
    ref2_S, ref2_f = _probability_table_ref(M, Y, H, ys, cJ, A_ck, max_t, draw_of)
    new2_S, new2_f = analysis.series_dp(M, Y, ys, cJ, H, strategy, draw_of, max_t, cs_sched=c_keep)
    for t in range(1, max_t + 1):
        if not close(new2_S[t], ref2_S[t]):
            bad.append(("R-S", t, new2_S[t], ref2_S[t]))
        if not close(new2_f[t], ref2_f[t]):
            bad.append(("R-f", t, new2_f[t], ref2_f[t]))
    meta = dict(n=n, ys=ys, cs=cs, M=M, H=H, strategy=strategy, k=k, b=b, ep=ep, max_t=max_t)
    return dict(meta=meta, bad=bad[:4], nbad=len(bad))


def main():
    iters = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 7
    rng = random.Random(seed)
    heavy_every = 25
    fails = 0
    for i in range(iters):
        r = run_case(rng, heavy=(i % heavy_every == 0))
        if r is None:
            continue
        if r["nbad"]:
            fails += 1
            print("FAIL #%d %s" % (i, r["meta"]))
            print("      ", r["bad"])
        if fails >= 8:
            print("... 停止：已累计 8 个失败用例")
            break
    print("结果: %d 例, 失败 %d" % (iters, fails))
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
