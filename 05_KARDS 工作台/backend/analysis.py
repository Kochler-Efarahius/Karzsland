# -*- coding: utf-8 -*-
"""analysis.py — 卡组抽牌概率与效率引擎（F1–F36，纯函数）。

输入：卡组卡表 + 参数；输出：KPI / 序列 / 图表数据。
只使用标准库；官方/DIY 卡表由调用方传入。
"""
import json
import math
from datetime import datetime
from functools import lru_cache

import store


# ---------- 组合数与枚举 ----------

@lru_cache(maxsize=400000)
def C(a, b):
    if a < 0 or b < 0 or b > a:
        return 0
    return math.comb(int(a), int(b))


def clamp01(x):
    return 0.0 if x < 0 else (1.0 if x > 1 else x)


def vectors(limits, max_sum, min_sum=0):
    """枚举 0<=v_i<=limits_i 且 min_sum<=sum<=max_sum 的整数向量。"""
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


def comb_product(vals):
    p = 1
    for a, b in vals:
        p *= C(a, b)
    return p


# ---------- F1–F3 起手与调度 ----------

@lru_cache(maxsize=4096)
def _start_distribution_cached(M, Y, ys, H):
    """F1: 起手构成 r 的概率（T23 阶段一：按 (M,Y,ys,H) 缓存）。

    边际分析的瓶颈扰动只改 c_i，起手分布不变——缓存后 2n 次 bottleneck
    调用共享同一次起手枚举。返回的 dict 只读共享，调用方均不修改。
    """
    denom = C(M, H)
    out = {}
    if denom == 0:
        return out
    for r in vectors(ys, H):
        s = sum(r)
        p = comb_product([(ys[i], r[i]) for i in range(len(ys))]) * C(M - Y, H - s) / denom
        if p:
            out[r] = out.get(r, 0.0) + p
    return out


def start_distribution(M, Y, ys, H):
    return _start_distribution_cached(M, Y, tuple(ys), H)


@lru_cache(maxsize=4096)
def _mulligan_cached(M, Y, ys, cs, H, strategy):
    """F2–F3/F27: 调度后手牌向量 k 的概率（T23 阶段一：按参数缓存）。

    策略对比块对同一 (ys,cs) 连算三种策略、主口径与 series 复用同参——
    缓存后同参调用只枚举一次。
    """
    out = {}
    for r, pr in _start_distribution_cached(M, Y, ys, H).items():
        if strategy == "none":
            out[r] = out.get(r, 0.0) + pr
            continue
        if strategy == "old":
            l = list(r)
        else:
            l = [min(r[i], cs[i]) for i in range(len(r))]
        d = H - sum(l)
        if d < 0:
            continue
        rem = [ys[i] - l[i] for i in range(len(ys))]
        denom = C(M - sum(l), d)
        if denom == 0:
            continue
        for kk in vectors(rem, d):
            k = tuple(l[i] + kk[i] for i in range(len(ys)))
            p = pr * comb_product([(rem[i], kk[i]) for i in range(len(ys))]) * C(M - Y, d - sum(kk)) / denom
            if p:
                out[k] = out.get(k, 0.0) + p
    return out


def mulligan_distribution(M, Y, ys, cs, H, strategy="new"):
    return _mulligan_cached(M, Y, tuple(ys), tuple(cs), H, strategy)


# ---------- F8/F9/F34 达标概率 ----------

@lru_cache(maxsize=200000)
def _completion_hist(remaining, needs):
    """F8/F9 达标抽取直方图：f[s] = Σ Π C(remaining_i, x_i)，x_i ≥ needs_i，Σx = s。

    与旧版逐路径枚举恒等（同一组组合数、同一约束），改为按种类卷积，
    复杂度从 Π(y_i−c_i+1) 指数级降为 O(n·Y)。lru 缓存跨 t / 跨策略共享。
    """
    f = (1.0,)
    for rem_i, need_i in zip(remaining, needs):
        prev = f
        f = [0.0] * (len(prev) + rem_i)
        for s0, p0 in enumerate(prev):
            if not p0:
                continue
            for x in range(need_i, rem_i + 1):
                w = C(rem_i, x)
                if w:
                    f[s0 + x] += p0 * w
    return tuple(f)


def completion_given_state(M, Y, H, ys, cs, k, draws, remaining=None, deck_left=None):
    """给定调度后/检索后手牌 k，再随机抽 draws 张后达标的概率。"""
    n = len(ys)
    if deck_left is None:
        deck_left = M - H
    if draws < 0:
        return 0.0
    if remaining is None:
        remaining = [ys[i] - k[i] for i in range(n)]
    deck_left = min(deck_left, sum(remaining) + (M - Y - H + sum(k)))
    draws = min(draws, deck_left)
    if draws == 0:
        return 1.0 if all(k[i] >= cs[i] for i in range(n)) else 0.0
    denom = C(deck_left, draws)
    if denom == 0:
        return 0.0
    needs = tuple(max(0, cs[i] - k[i]) for i in range(n))
    rem = tuple(remaining)
    if any(needs[i] > rem[i] for i in range(n)):
        return 0.0
    non_target = deck_left - sum(rem)
    f = _completion_hist(rem, needs)
    total = 0.0
    for s in range(0, min(draws, len(f) - 1) + 1):
        if f[s]:
            nt = draws - s
            if nt <= non_target:
                total += f[s] * C(non_target, nt)
    return clamp01(total / denom)


def probability_table(M, Y, H, ys, cs, A, max_t, draw_of):
    """K 分布 A 下，返回 t=1..max_t 的达标/确切概率。

    T23 阶段一：每只手只推导一次 rem/needs/非目标数与组合数行，逐 t 复用；
    逐 t 对每只手的求和顺序与 completion_given_state 完全一致，浮点值不变。
    """
    n = len(ys)
    prepared = []
    for k, pk in A.items():
        deck_left = M - H
        remaining = [ys[i] - k[i] for i in range(n)]
        deck_left = min(deck_left, sum(remaining) + (M - Y - H + sum(k)))
        needs = tuple(max(0, cs[i] - k[i]) for i in range(n))
        rem = tuple(remaining)
        impossible = any(needs[i] > rem[i] for i in range(n))
        non_target = deck_left - sum(rem)
        zero_case = 1.0 if all(k[i] >= cs[i] for i in range(n)) else 0.0
        row_top = max(0, min(non_target, deck_left))
        row = [C(non_target, j) for j in range(row_top + 1)]
        prepared.append((pk, rem, needs, impossible, non_target, deck_left, zero_case, row))
    S = [0.0] * (max_t + 1)
    for t in range(1, max_t + 1):
        draws_raw = draw_of(t)
        total = 0.0
        for pk, rem, needs, impossible, non_target, deck_left, zero_case, row in prepared:
            if draws_raw < 0:
                val = 0.0
            else:
                draws = min(draws_raw, deck_left)
                if draws == 0:
                    val = zero_case
                elif impossible:
                    val = 0.0
                else:
                    denom = C(deck_left, draws)
                    if denom == 0:
                        val = 0.0
                    else:
                        f = _completion_hist(rem, needs)
                        sub = 0.0
                        for s in range(0, min(draws, len(f) - 1) + 1):
                            w = f[s]
                            if w:
                                nt = draws - s
                                if nt <= non_target:
                                    sub += w * row[nt]
                        val = clamp01(sub / denom)
            total += pk * val
        S[t] = clamp01(total)
    if max_t >= 1:
        S[max_t] = 1.0
    f = [0.0] * (max_t + 1)
    if max_t >= 1:
        f[1] = S[1]
        for t in range(2, max_t + 1):
            f[t] = max(0.0, S[t] - S[t - 1])
    return S, f


def metrics_from_table(S, f, draw_of, H, ep, k, b, T_c, q, tstar, t1, t2, C_ref=None):
    Z_D = len(S) - 1
    if Z_D < 1:
        Z_D = 1
        S = [0.0, 1.0]
        f = [0.0, 1.0]
    E_D = 1.0 + sum(1.0 - S[t] for t in range(1, Z_D))
    E2 = sum((t * t) * f[t] for t in range(1, Z_D + 1))
    var = max(0.0, E2 - E_D * E_D)
    sigma = math.sqrt(var)
    cv = sigma / E_D if E_D else 0.0
    L = [H + b + ep + k * (t - 1) for t in range(1, Z_D + 1)]
    E_Zs = sum(L[t - 1] * f[t] for t in range(1, Z_D + 1))
    # F20 自检：E[Z_s] = E[D] + H + b + ep - 1（线性抽牌）
    eta_D = 1.0 if Z_D == 1 else (Z_D - E_D) / (Z_D - 1)
    eta_Z = 1.0 / E_Zs if E_Zs else 0.0
    total_c = C_ref if C_ref is not None else 0
    Cb = (E_Zs - total_c) / total_c if total_c else 0.0
    tq = Z_D
    for t in range(1, Z_D + 1):
        if S[t] >= q:
            tq = t
            break
    CTE = 0.0
    denom = 1.0 - S[tq - 1] if tq >= 1 else 0.0
    if denom > 1e-12:
        CTE = sum(t * f[t] for t in range(tq, Z_D + 1)) / denom
    h = [0.0] * (Z_D + 1)
    Rrem = [0.0] * (Z_D + 1)
    for t in range(1, Z_D + 1):
        prev = S[t - 1] if t >= 1 else 0.0
        h[t] = f[t] / (1.0 - prev) if (1.0 - prev) > 1e-12 else 0.0
        if (1.0 - prev) > 1e-12:
            Rrem[t] = 1.0 + sum(1.0 - S[u] for u in range(t, Z_D)) / (1.0 - prev)
        else:
            Rrem[t] = 1.0
    hi_i = max(0, min(t2, Z_D))
    lo_i = max(0, min(t1 - 1, Z_D))
    window = S[hi_i] - S[lo_i]
    return {
        "Z_D": Z_D, "T_c": T_c, "E_D": E_D, "E2": E2, "var": var, "sigma": sigma, "CV": cv,
        "E_Zs": E_Zs, "eta_D": eta_D, "eta_Z": eta_Z,
        "eta_Zstar": (total_c / E_Zs) if (total_c and E_Zs) else 0.0,
        "Cb": Cb, "t_q": tq, "CTE": CTE, "h": h, "Rrem": Rrem,
        "S_tstar": S[tstar] if 1 <= tstar <= Z_D else 1.0,
        "R_tstar": Rrem[tstar] if 1 <= tstar <= Z_D else 1.0,
        "window_prob": window, "miss": 1.0 - (S[tstar] if 1 <= tstar <= Z_D else 1.0),
        "L": L,
    }


def core_for_hand(M, Y, ys, cs, H, ep, k, b, strategy="new", q=0.9, tstar=4, t1=2, t2=5, C_ref=None):
    if C_ref is None:
        C_ref = sum(cs)
    T_c = max(M - ys[i] + cs[i] for i in range(len(ys))) if ys else M
    A = mulligan_distribution(M, Y, ys, cs, H, strategy)
    if k == 1 and b == 0:
        def draw_of(t):
            return (t - 1) if ep == 0 else t
        Z_D = max(1, (T_c - H + 1) if ep == 0 else (T_c - H))
    else:
        def draw_of(t):
            return max(0, min(H + b + ep + k * (t - 1) - H, M - H))
        Z_D = max(1, 1 + int(math.ceil((T_c - H - b - ep) / float(k))))
    Z_D = max(Z_D, 1)
    S, f = probability_table(M, Y, H, ys, cs, A, Z_D, draw_of)
    met = metrics_from_table(S, f, draw_of, H, ep, k, b, T_c, q, tstar, t1, t2, C_ref)
    met.update({"A": A, "S": S, "f": f, "H": H, "k": k, "b": b, "ep": ep, "Z_D": Z_D})
    return met


# ---------- 检索 F35 ----------

def _completion_after_retrieval(M, Y, H, ys, cs, k, draws_before, post_draws, j):
    """精确枚举检索前抽牌；检索成功则 +1 张第 j 种。"""
    n = len(ys)
    deck_left = M - H
    denom = C(deck_left, draws_before)
    if denom == 0:
        return 0.0
    rem = [ys[i] - k[i] for i in range(n)]
    non_target = deck_left - sum(rem)
    total = 0.0
    for x in vectors(rem, draws_before, 0):
        if sum(x) > draws_before:
            continue
        px = comb_product([(rem[i], x[i]) for i in range(n)]) * C(non_target, draws_before - sum(x)) / denom
        if px <= 0:
            continue
        hand = [k[i] + x[i] for i in range(n)]
        rem_after = [rem[i] - x[i] for i in range(n)]
        ok = False
        if rem_after[j] > 0:
            hand[j] += 1
            rem_after[j] -= 1
            deck2 = deck_left - draws_before - 1
            non2 = deck2 - sum(rem_after)
        else:
            deck2 = deck_left - draws_before
            non2 = non_target - (draws_before - sum(x))
        need = [max(0, cs[i] - hand[i]) for i in range(n)]
        if any(need[i] > rem_after[i] for i in range(n)):
            continue
        if post_draws <= 0:
            p2 = 1.0 if all(hand[i] >= cs[i] for i in range(n)) else 0.0
        else:
            dd = min(post_draws, deck2)
            d2 = C(deck2, dd)
            if d2 == 0:
                p2 = 0.0
            else:
                hist = _completion_hist(tuple(rem_after), tuple(need))
                s2 = 0.0
                for s in range(0, min(dd, len(hist) - 1) + 1):
                    if hist[s] and non2 >= dd - s:
                        s2 += hist[s] * C(non2, dd - s)
                p2 = clamp01(s2 / d2)
        total += px * p2
    return total


def retrieval_series(M, Y, H, ys, cs, A, Z_D, draw_of, ts, j):
    if ts < 1 or j < 0 or j >= len(ys):
        return None
    base_S = [0.0] * (Z_D + 1)
    for t in range(1, Z_D + 1):
        S = 0.0
        for k, pk in A.items():
            S += pk * completion_given_state(M, Y, H, ys, cs, k, draw_of(t))
        base_S[t] = clamp01(S)
    out = list(base_S)
    for t in range(ts, Z_D + 1):
        d0 = draw_of(ts)
        post = max(0, draw_of(t) - d0)
        S = 0.0
        for k, pk in A.items():
            S += pk * _completion_after_retrieval(M, Y, H, ys, cs, k, d0, post, j)
        out[t] = clamp01(S)
    return out


# ---------- 主入口 ----------

def _num(v, default=0, lo=0, hi=10**9, integer=True):
    try:
        x = float(v)
    except (TypeError, ValueError):
        x = float(default)
    if integer:
        x = int(round(x))
    return max(lo, min(hi, x))


def compute(deck, params):
    """deck: get_deck 返回对象；params: 分析参数。"""
    params = params or {}
    cards = deck.get("cards") or []
    by_id = {c.get("cardId"): c for c in cards}
    counts = {cid: int((item.get("count") if isinstance(item, dict) else item) or 0) for cid, item in (deck.get("counts") or {}).items()}
    hq = deck.get("hq") or {}
    has_hq = bool(hq or deck.get("hqCode") or deck.get("hqName") or (deck.get("validation") or {}).get("totalWithHq", 0) > sum(counts.values()))
    M_default = int((deck.get("validation") or {}).get("totalWithHq") or (sum(counts.values()) + (1 if has_hq else 0)))
    M = _num(params.get("M", M_default), M_default, 1, 60)
    raw_targets = params.get("targets") or []
    warnings = []
    targets = []
    for item in raw_targets:
        cid = item.get("cardId") if isinstance(item, dict) else item
        if not cid or cid not in by_id:
            continue
        card = by_id[cid].get("card") or {}
        y = max(1, int(by_id[cid].get("count") or 1))
        # c_i 定义域 1≤c_i≤y_i（变量说明.md）；超出按公式截到 y_i 并告知
        raw_c = (item or {}).get("c", 1) if isinstance(item, dict) else 1
        c = _num(raw_c, 1, 1, y)
        raw_int = _num(raw_c, 1, 1, 10 ** 9)
        if raw_int > c:
            warnings.append("%s 的 c=%d 超过卡组内张数 y=%d，已按公式上限截断" % (card.get("name") or cid, raw_int, y))
        targets.append({"cardId": cid, "name": card.get("name") or cid, "y": y, "c": c})
    if not targets:
        return {"ok": False, "code": "no_targets", "message": "请先点选目标卡牌"}
    ys = [t["y"] for t in targets]
    cs = [max(1, t["c"]) for t in targets]
    n = len(targets)
    if n > 12:
        # n^H 枚举的组合数随 n 急剧增长：n>12 单次计算可达分钟级以上。
        # 功能保留（公式 n 无上界）；只提示，不拒绝。深度提速另立任务。
        warnings.append("目标种类较多（%d 种），计算可能需要数分钟甚至更久" % n)
    Y = sum(ys)
    if Y > M:
        M = Y
        warnings.append("目标总张数 Y=%d 超过 M，M 已按 Y 抬升" % Y)
    elif n > 8:
        warnings.append("目标种类较多（%d 种），计算可能明显变慢" % n)
    x_s = _num(params.get("x_s", 4), 4, 1, M)
    h_s = _num(params.get("h_s", 5), 5, 1, M - 1 if M > 1 else 1)
    k = _num(params.get("k", 1), 1, 1, 10)
    b = _num(params.get("b", 0), 0, 0, 30)
    q = float(params.get("q", 0.9) or 0.9)
    q = max(0.01, min(0.99, q))
    tstar = _num(params.get("tstar", 4), 4, 1, 30)
    cursor = _num(params.get("t", 1), 1, 1, 30)
    t1 = _num(params.get("t1", 2), 2, 1, 30)
    t2 = _num(params.get("t2", 5), 5, 1, 30)
    if t1 > t2:
        t1, t2 = t2, t1
    strategy = params.get("strategy") or "new"
    if strategy not in ("new", "old", "none"):
        strategy = "new"
    routes_enabled = bool(params.get("routesEnabled"))
    routes = []
    if routes_enabled:
        for r in (params.get("routes") or [])[:6]:
            if not isinstance(r, list) or len(r) != n:
                continue
            routes.append([max(0, int(v or 0)) for v in r])
    C_ref = None
    if routes:
        C_ref = max(1, min(sum(r) for r in routes))
    # 主计算：先手 + 后手
    both = {}
    for p, H, ep in (("first", x_s, 0), ("second", h_s, 1)):
        both[p] = core_for_hand(M, Y, ys, cs, H, ep, k, b, strategy, q, tstar, t1, t2, C_ref)
    # 主口径：按所选先后手
    primary = params.get("p") or "first"
    if primary not in ("first", "second"):
        primary = "first"
    # 调度策略对比
    strategies = {}
    for p, H, ep in (("first", x_s, 0), ("second", h_s, 1)):
        strategies[p] = {}
        for st in ("none", "old", "new"):
            m = core_for_hand(M, Y, ys, cs, H, ep, k, b, st, q, tstar, t1, t2, C_ref)
            strategies[p][st] = {"E_D": m["E_D"], "S_tstar": m["S_tstar"]}
    # 起手分布（前 30 个 k）
    hands = {}
    for p, H in (("first", x_s), ("second", h_s)):
        A = both[p]["A"]
        hands[p] = [{"k": list(kk), "p": pp} for kk, pp in sorted(A.items(), key=lambda kv: (-kv[1], kv[0]))[:30]]
    # 边际
    margins = {}
    for p, H, ep in (("first", x_s, 0), ("second", h_s, 1)):
        base = both[p]["E_D"]
        swaps = []
        for i, t in enumerate(targets):
            if M - Y >= 1:
                ys2 = list(ys); ys2[i] += 1
                m2 = core_for_hand(M, Y + 1, ys2, cs, H, ep, k, b, strategy, q, tstar, t1, t2, C_ref)
                swaps.append({"i": i, "delta": base - m2["E_D"], "S_delta": m2["S_tstar"] - both[p]["S_tstar"]})
            else:
                swaps.append({"i": i, "delta": None, "S_delta": None})
        thin = None
        if M - 1 >= Y and M - Y >= 1:
            m3 = core_for_hand(M - 1, Y, ys, cs, H, ep, k, b, strategy, q, tstar, t1, t2, C_ref)
            thin = {"delta": base - m3["E_D"], "S_delta": m3["S_tstar"] - both[p]["S_tstar"]}
        bottlenecks = []
        for i, t in enumerate(targets):
            if cs[i] + 1 <= ys[i]:
                cs2 = list(cs); cs2[i] += 1
                m4 = core_for_hand(M, Y, ys, cs2, H, ep, k, b, strategy, q, tstar, t1, t2, C_ref)
                bottlenecks.append({"i": i, "B": m4["E_D"] - base})
            else:
                bottlenecks.append({"i": i, "B": None})
        total_b = sum(x["B"] for x in bottlenecks if x["B"] is not None)
        for x in bottlenecks:
            x["beta"] = (x["B"] / total_b) if (x["B"] is not None and total_b) else None
        margins[p] = {"swaps": swaps, "thin": thin, "bottlenecks": bottlenecks}
    # 物理成本与先后手
    for p in ("first", "second"):
        m = both[p]
        # E[d] = H - Σ E[min(r_i,c_i)]，直接对起手分布求
        H = x_s if p == "first" else h_s
        ed = 0.0
        for r, pr in start_distribution(M, Y, ys, H).items():
            ed += pr * sum(min(r[i], cs[i]) for i in range(n))
        m["E_d"] = H - ed
        m["E_Zphys"] = m["E_Zs"] + m["E_d"]
        m["Cb_phys"] = (m["E_Zphys"] - sum(cs)) / sum(cs) if sum(cs) else 0.0
    # 检索
    retrieval = {"enabled": bool(params.get("retrievalEnabled"))}
    if retrieval["enabled"]:
        ts = _num(params.get("ts", 3), 3, 1, 30)
        j = _num(params.get("j", 0), 0, 0, n - 1)
        retrieval.update({"ts": ts, "j": j})
        retrieval["series"] = {}
        for p, H, ep in (("first", x_s, 0), ("second", h_s, 1)):
            m = both[p]
            A = m["A"]
            if k == 1 and b == 0:
                draw_of = (lambda t: t - 1) if ep == 0 else (lambda t: t)
            else:
                draw_of = lambda t: max(0, min(H + b + ep + k * (t - 1) - H, M - H))
            base = [0.0] + [m["S"][t] for t in range(1, m["Z_D"] + 1)]
            S2 = retrieval_series(M, Y, H, ys, cs, A, m["Z_D"], draw_of, ts, j)
            retrieval["series"][p] = {"baseline": base, "search": S2}
            reach = 1.0 - m["S"][ts - 1] if 1 <= ts <= m["Z_D"] else 0.0
            m["E_Zphys"] += reach
            m["Cb_phys"] = (m["E_Zphys"] - sum(cs)) / sum(cs) if sum(cs) else 0.0
    # 多路线
    routes_out = None
    if routes:
        c_keep = [max(r[i] for r in routes) for i in range(n)]
        union = {}
        for p, H, ep in (("first", x_s, 0), ("second", h_s, 1)):
            A = mulligan_distribution(M, Y, ys, c_keep, H, strategy)
            T_c = max(M - ys[i] + c_keep[i] for i in range(n))
            Z_D = max(1, (T_c - H + 1) if ep == 0 else (T_c - H)) if (k == 1 and b == 0) else max(1, 1 + int(math.ceil((T_c - H - b - ep) / float(k))))
            def draw_of(t, H=H, ep=ep):
                if k == 1 and b == 0:
                    return (t - 1) if ep == 0 else t
                return max(0, min(b + ep + k * (t - 1), M - H))
            subs = []
            for mask in range(1, 1 << len(routes)):
                cJ = [max(routes[i][idx] for i in range(len(routes)) if mask & (1 << i)) for idx in range(n)]
                S, f = probability_table(M, Y, H, ys, cJ, A, Z_D, draw_of)
                subs.append((mask, cJ, S))
            S_any = [0.0] * (Z_D + 1)
            for mask, cJ, S in subs:
                bits = bin(mask).count("1")
                sign = 1 if bits % 2 else -1
                for t in range(1, Z_D + 1):
                    S_any[t] += sign * S[t]
            S_any = [clamp01(x) for x in S_any]
            f_any = [0.0] * (Z_D + 1)
            f_any[1] = S_any[1]
            for t in range(2, Z_D + 1):
                f_any[t] = max(0.0, S_any[t] - S_any[t - 1])
            met = metrics_from_table(S_any, f_any, draw_of, H, ep, k, b, T_c, q, tstar, t1, t2, C_ref)
            met.update({"S": S_any, "f": f_any, "Z_D": Z_D})
            union[p] = met
        routes_out = {"routes": routes, "C_ref": C_ref, "union": union, "series": {p: {"S": union[p]["S"]} for p in union}}
    # 序列输出
    series = {}
    for p in ("first", "second"):
        m = both[p]
        series[p] = {
            "t": list(range(1, m["Z_D"] + 1)),
            "S": m["S"][1:], "f": m["f"][1:], "h": m["h"][1:],
            "R": m["Rrem"][1:], "L": m["L"],
        }
    for p in ("first", "second"):
        both[p]["S_cursor"] = both[p]["S"][cursor] if 1 <= cursor < len(both[p]["S"]) else 1.0
        both[p]["R_cursor"] = both[p]["Rrem"][cursor] if 1 <= cursor < len(both[p]["Rrem"]) else 1.0
    kpis = {p: {key: both[p][key] for key in (
        "T_c", "Z_D", "E_D", "sigma", "CV", "E_Zs", "E_d", "E_Zphys", "eta_D", "eta_Z",
        "eta_Zstar", "Cb", "Cb_phys", "t_q", "CTE", "S_tstar", "R_tstar", "window_prob", "miss",
        "S_nat", "S_cursor", "R_cursor") if key in both[p]} for p in ("first", "second")}
    # S_nat 不在 core 里，单独补
    for p, H in (("first", x_s), ("second", h_s)):
        nat = 0.0
        for r, pr in start_distribution(M, Y, ys, H).items():
            if all(r[i] >= cs[i] for i in range(n)):
                nat += pr
        kpis[p]["S_nat"] = nat
    # 自检警告（与参数层 warnings 合并，前面的 c 截断 / Y 抬升 / n 较慢提示保留）
    for p in ("first", "second"):
        m = both[p]
        if abs(sum(m["f"][1:]) - 1.0) > 1e-6:
            warnings.append("%s Σf≠1" % p)
        if abs(m["S"][-1] - 1.0) > 1e-9:
            warnings.append("%s S_Z≠1" % p)
        if abs(m["E_Zs"] - (m["H"] + m["b"] + m["ep"] + m["k"] * (m["E_D"] - 1))) > 1e-6:
            warnings.append("%s F20 不成立" % p)
    return {
        "ok": True, "M": M, "Y": Y, "n": n, "ys": ys, "cs": cs, "targets": targets,
        "params": {
            "p": primary, "x_s": x_s, "h_s": h_s, "k": k, "b": b, "q": q,
            "tstar": tstar, "t": cursor, "t1": t1, "t2": t2, "strategy": strategy,
            "retrievalEnabled": bool(params.get("retrievalEnabled")),
            "ts": _num(params.get("ts", 3), 3, 1, 30) if params.get("retrievalEnabled") else None,
            "j": _num(params.get("j", 0), 0, 0, n - 1) if params.get("retrievalEnabled") else None,
            "routesEnabled": routes_enabled,
            "routes": routes,
        },
        "kpi": kpis, "series": series, "strategies": strategies, "hands": hands,
        "delta": {"E_D": kpis["first"]["E_D"] - kpis["second"]["E_D"],
                  "S_tstar": kpis["first"]["S_tstar"] - kpis["second"]["S_tstar"]},
        "margins": margins, "retrieval": retrieval, "routes": routes_out,
        "warnings": warnings,
    }

# ---------- analysis_states 持久化 ----------

def get_state(deck_id):
    row = store.one("SELECT params_json, updated_at FROM analysis_states WHERE deck_id=?", (deck_id,))
    if not row:
        return None
    try:
        return {"params": json.loads(row.get("params_json") or "{}"), "updatedAt": row.get("updated_at")}
    except Exception:
        return {"params": {}, "updatedAt": row.get("updated_at")}


def save_state(deck_id, params):
    payload = json.dumps(params or {}, ensure_ascii=False)
    now = datetime.now().strftime("%Y-%m-%dT%H:%M:%S")
    with store.transaction() as conn:
        conn.execute(
            "INSERT INTO analysis_states(deck_id, params_json, updated_at) VALUES(?,?,?) "
            "ON CONFLICT(deck_id) DO UPDATE SET params_json=excluded.params_json, updated_at=excluded.updated_at",
            (deck_id, payload, now),
        )
    return {"ok": True, "deckId": deck_id, "updatedAt": now}


def clear_state(deck_id):
    with store.transaction() as conn:
        conn.execute("DELETE FROM analysis_states WHERE deck_id=?", (deck_id,))
    return {"ok": True, "deckId": deck_id}