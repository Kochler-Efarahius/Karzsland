#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""check_repo.py —— 卡兹大陆仓库文档门禁（Python 3 纯标准库、单文件）。
七组检查：budget 预算 / links 断链 / anchors 锚点 / placeholders 占位符 / naming 命名 / skeleton 三区骨架 / decisions 决策目录。
不重复 check_sync.ps1 已管的隐私路径、个人数据、体积、密钥；不联网、不写缓存。
用法：1) 门禁（默认）——全部组，任一失败末行 FAILED N、退出码 1，全过输出 OK；
2) --report ——只报告不判失败，退出码 0，末尾输出按组统计表；
3) --only budget,links 选组（组名即开关名），--no-anchors 关闭锚点检查；
4) --ci ——CI 克隆语义：plan/archive/local 三个不入库区在克隆里不存在——skeleton 跳过三区
   索引文件（目录缺失时 check-ignore 也记 skip），budget 跳过 plan/ 两条预算，其余照查。
占位符豁免 docs/decisions/：ADR 正文是原表逐字保留的历史表述，其中「待补」不是本仓库占位符。
--selftest 在临时仓库构造坏/好/CI 语义样例逐组断言，失败退出码 3。
找不到 git 报错并以退出码 2 结束；环境变量 GIT 覆盖 git 可执行文件路径。
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
import urllib.parse
from pathlib import Path

GROUPS = ("budget", "links", "anchors", "placeholders", "naming", "skeleton", "decisions")
# 预算：路径 -> (行上限, 字节上限或 None)；行数口径 = str.splitlines()
BUDGET = {"AGENTS.md": (120, None), "docs/INDEX.md": (120, None),
          "docs/current-state.md": (200, 25600), "docs/decisions/INDEX.md": (300, None)}
# plan/ 不入库：这两条只在非 --ci（本机）按文件系统检查，CI 克隆无此目录
BUDGET_LOCAL = {"plan/INDEX.md": (200, 25600), "plan/roadmap.md": (300, None)}
MUST_READ = ("docs/INDEX.md", "docs/current-state.md")  # 新会话必读合计 ≤200 行
BOOK_LIMIT = 500  # 任务分册 / 单条决策行上限（要求严格小于）
EXACT = {"README.md", "AGENTS.md", "LICENSE", "INDEX.md", "Cargo.toml", "Cargo.lock", "CODEOWNERS"}
EXEMPT = ("docs/reference/", "data/diy-assets/", "crates/kz-app/assets/")  # 整段路径豁免
NO_TRACK = ("plan/", "archive/", "local/")  # 不入库区：入库即违规
INDEXES = ("docs/INDEX.md", "plan/INDEX.md", "archive/INDEX.md", "local/INDEX.md",
           "tools/INDEX.md", "data/INDEX.md", "crates/INDEX.md", "clients/INDEX.md")
PLACEHOLDER_RE = re.compile(r"(?<![A-Za-z0-9_])(?:TODO|TBD|FIXME|XXX|待补充|待补|<占位>)(?![A-Za-z0-9_])")
LINK_RE = re.compile(r"(!?)\[([^\]]*)\]\(([^)]*)\)")
REFDEF_RE = re.compile(r"^\s{0,3}\[([^\]]+)\]:\s*(.+?)\s*$")  # [id]: target
INLINE_CODE_RE = re.compile(r"`([^`]*)`")
FENCE_RE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")
HEADING_RE = re.compile(r"^\s{0,3}#{1,6}\s+(.*?)\s*$")
# 决策目录（decisions 组）：ADR 文件名、front matter 键、合法状态、必备二级标题
DEC_DIR = "docs/decisions"
DEC_FILE_RE = re.compile(r"\d{4}-[a-z0-9-]+\.md")
DEC_FM_RE = re.compile(r"([A-Za-z][A-Za-z-]*):\s*(.*)")
DEC_STATUS = ("accepted", "superseded", "rejected")
DEC_HEAD_RE = re.compile(r"^(#{1,6})\s+(.*?)\s*$")
DEC_HEADINGS = ("决定", "理由", "放弃的方案")


class GateError(Exception):
    """环境级错误（git 缺失、git 命令失败）。"""


def run_git(*args, cwd, check=True):
    exe = os.environ.get("GIT", "git")
    try:
        proc = subprocess.run([exe, *args], cwd=str(cwd), capture_output=True)
    except FileNotFoundError:
        raise GateError(f"找不到 git 可执行文件（{exe!r}）；请确认 git 在 PATH 中，"
                        "或用环境变量 GIT 指定其完整路径")
    if check and proc.returncode != 0:
        raise GateError(f"git {' '.join(args)} 失败：{proc.stderr.decode('utf-8', 'replace').strip()}")
    return proc


def repo_root():
    out = run_git("rev-parse", "--show-toplevel", cwd=Path.cwd()).stdout
    return Path(out.decode("utf-8", "replace").strip())


def tracked_files(root):
    proc = run_git("-c", "core.quotepath=false", "ls-files", "-z", cwd=root)
    return sorted(l.decode("utf-8", "replace") for l in proc.stdout.split(b"\x00") if l)


class Report:
    """失败明细 + 每组 [失败, 通过, 跳过] 计数。"""
    def __init__(self, groups=GROUPS):
        self.groups = tuple(groups)
        self.stats = {g: [0, 0, 0] for g in GROUPS}
        self.items = []  # (组, 路径, 行号, 说明)
    def fail(self, g, path, line, msg):
        self.stats.setdefault(g, [0, 0, 0])[0] += 1
        self.items.append((g, path, line or 0, msg))
    def ok(self, g, n=1):
        self.stats.setdefault(g, [0, 0, 0])[1] += n
    def skip(self, g, n=1):
        self.stats.setdefault(g, [0, 0, 0])[2] += n
    @property
    def failures(self):
        return sum(v[0] for v in self.stats.values())
    def dump(self):
        order = {g: i for i, g in enumerate(GROUPS)}
        for g, p, ln, msg in sorted(self.items, key=lambda t: (order.get(t[0], 9), t[1], t[2])):
            print(f"{g} {p}:{ln} {msg}")
    def table(self):
        print(f"{'组':<14}{'失败':>6}{'通过':>6}{'跳过':>6}")
        total = [0, 0, 0]
        for g in self.groups:
            s = self.stats[g]
            total = [x + y for x, y in zip(total, s)]
            print(f"{g:<14}{s[0]:>6}{s[1]:>6}{s[2]:>6}")
        print(f"{'合计':<14}{total[0]:>6}{total[1]:>6}{total[2]:>6}")


def read_text(path):
    try:
        return path.read_text(encoding="utf-8-sig", errors="replace")
    except OSError:
        return ""


def prepare(text, keep_code=False):
    """剥 front matter 与围栏代码块；行内代码默认删除（keep_code=True 则保留内容）。返回 [(行号, 清理后一行)]。"""
    lines = text.splitlines()
    start = 0
    if lines and lines[0].strip() == "---":
        end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
        start = len(lines) if end is None else end + 1
    out, fence = [], None
    sub = (lambda m: m.group(1)) if keep_code else (lambda m: "")
    for i in range(start, len(lines)):
        m = FENCE_RE.match(lines[i])
        if m:
            f = m.group(1)[0]
            fence = None if fence == f else (f if fence is None else fence)
            continue
        if fence is None:
            out.append((i + 1, INLINE_CODE_RE.sub(sub, lines[i])))
    return out


def _slug_one(title):
    """GitHub 风格 slug：小写、空格转 -、ASCII 标点删（保留字母数字 - _）、非 ASCII 保留。"""
    return "".join("-" if c.isspace() else c for c in title.strip().lower() if not c.isascii() or c.isalnum() or c in "-_")


def heading_slugs(root, rel):
    """标题 slug 集合；同名标题依次加 -1、-2。"""
    slugs, seen = set(), {}
    for _, ln in prepare(read_text(root / rel), keep_code=True):
        m = HEADING_RE.match(ln)
        if not m:
            continue
        base = _slug_one(re.sub(r"\s+#+\s*$", "", m.group(1)))
        n = seen.get(base, 0); seen[base] = n + 1
        slugs.add(base if n == 0 else f"{base}-{n}")
    return slugs


def check_links(rep, root, docs, want_anchors):
    """断链 + 锚点：目标必须存在；带 #片断且目标为 .md 时标题须可对上。"""
    cache = {}
    for rel in docs:
        for no, ln in prepare(read_text(root / rel)):
            targets = [m.group(3) for m in LINK_RE.finditer(ln)]  # 行内链接与图片
            if rd := REFDEF_RE.match(ln):  # 引用式定义 [id]: target
                targets.append(rd.group(2))
            for raw in targets:
                target = raw.strip()
                if target.startswith("<") and target.endswith(">"):
                    target = target[1:-1].strip()
                parts = target.split()
                if parts:  # 丢弃 [text](url "title") 的标题部分
                    target = parts[0]
                low = target.lower()
                if (not target or low.startswith(("http://", "https://", "mailto:"))
                        or target.startswith("#")):
                    continue  # 外链与纯锚点不在断链范围
                body, _, frag = target.partition("#")
                frag = frag or None
                body = urllib.parse.unquote(body.split("?", 1)[0])
                if not body.strip("/"):
                    continue
                root_rel = body.startswith("/")
                base = Path(body.lstrip("/")) if root_rel else Path(rel).parent / body
                resolved = Path(os.path.normpath(root / base))
                if not resolved.exists():
                    note = "（根相对/）" if root_rel else ""
                    rep.fail("links", rel, no, f"[link] 目标不存在：{target}{note}")
                    continue
                rep.ok("links")
                if frag is None or resolved.suffix.lower() != ".md" or not want_anchors:
                    rep.skip("anchors")
                    continue
                key = str(resolved)
                if key not in cache:
                    cache[key] = heading_slugs(root, key)
                frag = urllib.parse.unquote(frag)
                if frag in cache[key]:
                    rep.ok("anchors")
                else:
                    rep.fail("anchors", rel, no, f"[anchor] 锚点 #{frag} 在 {os.path.relpath(resolved, root)} 无对应标题")


def check_placeholders(rep, root, tracked):
    """入库文档整词（大小写敏感）查占位符；豁免 docs/reference/ 与 docs/decisions/
    （ADR 正文逐字保留历史原表，其中的「待补」是历史表述，不是本仓库的占位符）。"""
    for rel in tracked:
        if not rel.lower().endswith(".md") or rel.startswith(EXEMPT + ("docs/decisions/",)):
            continue
        hits = [(no, m.group(0)) for no, ln in prepare(read_text(root / rel))
                for m in [PLACEHOLDER_RE.search(ln)] if m]
        for no, tok in hits:
            rep.fail("placeholders", rel, no, f"占位符 {tok}")
        if not hits:
            rep.ok("placeholders")


def check_budget(rep, root, tset, ci=False):
    def lines(rel):
        return len(read_text(root / rel).splitlines())
    def books(rels):  # 任务分册/单条决策要求 < BOOK_LIMIT 行
        for rel in rels:
            n = len(read_text(root / rel).splitlines())
            rep.fail("budget", rel, 0, f"{n} 行 ≥ 上限 {BOOK_LIMIT}") if n >= BOOK_LIMIT else rep.ok("budget")
    def limits(rel, max_ln, max_bytes, exists):  # 行/字节双上限；不存在记 skip
        if not exists:
            rep.skip("budget")
            return
        n, bad = lines(rel), []
        if n > max_ln:
            bad.append(f"{n} 行 > 上限 {max_ln}")
        if max_bytes is not None and (root / rel).stat().st_size > max_bytes:
            bad.append(f"{(root / rel).stat().st_size} 字节 > 上限 {max_bytes}")
        if bad:
            rep.fail("budget", rel, 0, "；".join(bad))
        else:
            rep.ok("budget")

    for rel, lim in BUDGET.items():
        limits(rel, *lim, rel in tset)
    if all(r in tset for r in MUST_READ):  # 必读合计 ≤200 行
        total = sum(lines(r) for r in MUST_READ)
        rep.fail("budget", "+".join(MUST_READ), 0, f"必读合计 {total} 行 > 200") if total > 200 else rep.ok("budget")
    else:
        rep.skip("budget")
    if ci:  # --ci：CI 克隆无 plan/，两条 plan 预算与 tasks 分册记 skip
        rep.skip("budget", 3)
    else:
        for rel, lim in BUDGET_LOCAL.items():  # plan/ 不入库，按文件系统存在性检查
            limits(rel, *lim, (root / rel).exists())
        tasks = root / "plan" / "tasks"  # plan/ 不入库，按文件系统遍历
        if tasks.is_dir():
            books(sorted(p.relative_to(root).as_posix() for p in tasks.rglob("*.md")))
        else:
            rep.skip("budget")
    dec = [p for p in tset if p.startswith("docs/decisions/")
           and p.lower().endswith(".md") and Path(p).name != "INDEX.md"]
    if dec:
        books(dec)
    else:
        rep.skip("budget")


def check_naming(rep, root, tracked):
    """每段须 ASCII；自建内容名须 [a-z0-9._-]+；精确名与豁免前缀放行。"""
    for rel in tracked:
        if rel.startswith(EXEMPT):
            rep.skip("naming")
            continue
        bad = []
        for seg in rel.split("/"):
            if seg in EXACT:
                continue
            if not all(ord(c) < 128 for c in seg):
                bad.append((seg, "含非 ASCII 字符"))
            elif seg.startswith("."):
                continue  # 点开头文件（.gitignore 等）只查 ASCII
            elif not re.fullmatch(r"[a-z0-9._-]+", seg):
                bad.append((seg, "不匹配 [a-z0-9._-]"))
        for seg, why in bad:
            rep.fail("naming", rel, 0, f"段「{seg}」{why}")
        if not bad:
            rep.ok("naming")


def check_skeleton(rep, root, tracked, ci=False):
    zone = [p for p in tracked if p.startswith(NO_TRACK)]
    bats = [p for p in tracked if p.lower().endswith(".bat")]
    bad = [(p, "不入库区（plan/archive/local）路径被 git 跟踪") for p in zone]
    bad += [(p, ".bat 文件被 git 跟踪") for p in bats]
    for p, why in bad:
        rep.fail("skeleton", p, 0, why)
    if not zone:
        rep.ok("skeleton")
    if not bats:
        rep.ok("skeleton")
    for d in ("plan", "archive", "local"):
        if ci and not (root / d).exists():  # --ci：克隆里没有不入库目录，无可查记 skip
            rep.skip("skeleton")
            continue
        if run_git("check-ignore", "-q", d, cwd=root, check=False).returncode == 0:
            rep.ok("skeleton")
        else:
            rep.fail("skeleton", d, 0, "未被 .gitignore 忽略")
    for rel in INDEXES:  # 索引文件按文件系统存在性检查
        if ci and rel.startswith(NO_TRACK):  # --ci：不入库区索引在克隆里不存在，跳过
            rep.skip("skeleton")
            continue
        if (root / rel).exists():
            rep.ok("skeleton")
        else:
            rep.fail("skeleton", rel, 0, "索引文件在文件系统中缺失")


def _front_matter(text):
    """返回 (键值 dict 或 None, 正文行列表)。front matter = 首个 --- 与下一个 --- 之间。"""
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return None, lines
    end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
    if end is None:
        return None, lines
    keys = {}
    for ln in lines[1:end]:
        m = DEC_FM_RE.match(ln.strip())
        if m:
            keys.setdefault(m.group(1), m.group(2).strip())
    return keys, lines[end + 1:]


def check_decisions(rep, root, tracked):
    """决策目录：对已跟踪的 docs/decisions/*.md（除 INDEX.md）查
    文件名格式、编号自 0001 起连续无重复、front matter 四键、正文三个二级标题、
    INDEX.md 一一对应（每条恰好一行、状态列与编号列一致、无指向不存在文件的链接）。
    docs/decisions/ 全部入库（CI 克隆也在），无 --ci 分支。INDEX 行数预算归 budget 组。"""
    rels = [p for p in tracked if p.startswith(DEC_DIR + "/")
            and p.lower().endswith(".md") and Path(p).name != "INDEX.md"]
    index_rel = DEC_DIR + "/INDEX.md"
    by_num = {}
    for rel in rels:
        name = Path(rel).name
        if DEC_FILE_RE.fullmatch(name):
            by_num.setdefault(int(name[:4]), []).append(rel)
        else:
            rep.fail("decisions", rel, 0, f"[命名] 文件名须为 NNNN-slug.md（实际 {name}）")
    missing = [n for n in range(1, max(by_num) + 1 if by_num else 1) if n not in by_num]
    if missing:
        rep.fail("decisions", index_rel, 0,
                 "[编号] 编号空洞：" + "、".join(f"{n:04d}" for n in missing))
    for n, same in sorted(by_num.items()):
        if len(same) > 1:
            for rel in same:
                rep.fail("decisions", rel, 0, f"[编号] 编号 {n:04d} 重复登记")
    fm_status = {}
    for rel in sorted(rels):
        name = Path(rel).name
        if not DEC_FILE_RE.fullmatch(name):
            rep.skip("decisions")
            continue
        num = int(name[:4])
        errs = []
        keys, body = _front_matter(read_text(root / rel))
        if keys is None:
            errs.append("[front] 缺 front matter 或未以 --- 闭合")
        else:
            sid, sdate = keys.get("id"), keys.get("date")
            status, sup = keys.get("status"), keys.get("superseded-by")
            fm_status[rel] = status
            if sid is None:
                errs.append("[front] 缺 id")
            elif not sid.isdigit() or int(sid) != num:
                errs.append(f"[front] id「{sid}」≠ 文件名编号 {num:04d}")
            if sdate is None:
                errs.append("[front] 缺 date")
            elif not re.fullmatch(r"\d{4}-\d{2}-\d{2}", sdate):
                errs.append(f"[front] date「{sdate}」不是 YYYY-MM-DD")
            if status is None:
                errs.append("[front] 缺 status")
            elif status not in DEC_STATUS:
                errs.append(f"[front] status「{status}」不在 {'/'.join(DEC_STATUS)}")
            if "superseded-by" not in keys:
                errs.append("[front] 缺 superseded-by 键")
            elif status == "superseded":
                if not sup:
                    errs.append("[front] status=superseded 但 superseded-by 为空")
                else:
                    for tok in sup.replace("，", ",").split(","):
                        tok = tok.strip().lstrip("#")
                        if not tok.isdigit() or int(tok) not in by_num:
                            errs.append(f"[front] superseded-by 指向不存在的编号「{tok}」")
            elif sup:
                errs.append(f"[front] status={status} 但 superseded-by 非空（{sup}）")
            heads = {m.group(2) for _, ln in prepare("\n".join(body), keep_code=True)
                     if (m := DEC_HEAD_RE.match(ln)) and m.group(1) == "##"}
            for h in DEC_HEADINGS:
                if h not in heads:
                    errs.append(f"[正文] 缺二级标题「{h}」")
        for msg in errs:
            rep.fail("decisions", rel, 0, msg)
        if not errs:
            rep.ok("decisions")
    if index_rel not in tracked:
        rep.fail("decisions", index_rel, 0, "INDEX.md 未入库或缺失")
        return
    rows = {}
    for no, ln in prepare(read_text(root / index_rel)):
        for m in LINK_RE.finditer(ln):
            parts = m.group(3).split()
            target = urllib.parse.unquote(parts[0].partition("#")[0]) if parts else ""
            if not target or target.startswith("#") or target.lower().startswith(
                    ("http://", "https://", "mailto:")):
                continue
            if (Path(os.path.normpath(root / DEC_DIR / target))).exists():
                rep.ok("decisions")
            else:
                rep.fail("decisions", index_rel, no, f"[索引] 链接目标不存在：{target}")
            base = Path(target).name
            if base.lower().endswith(".md"):
                if base in rows:
                    rep.fail("decisions", index_rel, no, f"[索引] {base} 登记了多行")
                else:
                    cells = [c.strip() for c in ln.split("|")]
                    num_cell = next((c for c in cells if c.isdigit()), "")
                    st_cell = next((c for c in cells if c in DEC_STATUS), "")
                    rows[base] = (no, num_cell, st_cell)
    for rel in sorted(rels):
        name = Path(rel).name
        if name not in rows:
            rep.fail("decisions", rel, 0, "[索引] INDEX 漏登记本条")
            continue
        no, num_cell, st_cell = rows[name]
        num = int(name[:4])
        if num_cell and num_cell != str(num):
            rep.fail("decisions", index_rel, no, f"[索引] 编号列「{num_cell}」≠ {num:04d}")
        st = fm_status.get(rel)
        if st and st_cell != st:
            rep.fail("decisions", index_rel, no, f"[索引] 状态列「{st_cell}」≠ front matter {st}")


def analyze(root, groups, no_anchors, ci=False):
    tracked = tracked_files(root)
    rep = Report(groups)
    docs = [p for p in tracked if p.lower().endswith(".md")]
    if "budget" in groups:
        check_budget(rep, root, set(tracked), ci)
    if "links" in groups or "anchors" in groups:
        check_links(rep, root, docs, "anchors" in groups and not no_anchors)
    if "placeholders" in groups:
        check_placeholders(rep, root, tracked)
    if "naming" in groups:
        check_naming(rep, root, tracked)
    if "skeleton" in groups:
        check_skeleton(rep, root, tracked, ci)
    if "decisions" in groups:
        check_decisions(rep, root, tracked)
    return rep


def _selftest_repos():
    """坏样例七组各至少一处（decisions 组含编号空洞 / superseded 空 by / INDEX 漏登记三反例）；
    全绿样例应 OK。"""
    bad = {
        ".gitignore": "/plan/\n/archive/\n/local/\n",
        "AGENTS.md": "\n".join(f"第{i}行" for i in range(130)) + "\n",  # budget 130>120
        "README.md": "# 好\n\n正文。\n",
        "docs/current-state.md":  # links 断链 + anchors 坏锚点 + 占位符三种；外链应跳过
            "---\nstatus: draft\n---\n\n# 现状\n\n[断链](missing-file.md)\n"
            "[坏锚点](../README.md#不存在的标题)\n外链 [z](https://example.com/x)\n"
            "TODO 待办\nFIXME 修\n待补\n",
        "docs/中文目录/笔记.md": "# 笔记\n",  # naming 非 ASCII 段
        "run.bat": "@echo off\n",             # skeleton .bat 入库
        "plan/tasks/big.md": "\n".join(["x"] * 501) + "\n",  # budget 501 行
        # decisions：0002 缺（编号空洞）；0003 superseded 却没填 superseded-by；两者 INDEX 均漏登记；
        # 0001 行状态列与 front matter 不一致；ghost 行指向不存在的文件
        "docs/decisions/0001-a.md":
            "---\nid: 1\ndate: 2026-12-01\nstatus: accepted\nsuperseded-by:\n---\n\n"
            "# 1 · 好\n\n## 决定\n\n好。\n\n## 理由\n\n好。\n\n## 放弃的方案\n\n无。\n",
        "docs/decisions/0003-b.md":
            "---\nid: 3\ndate: 2026-12-03\nstatus: superseded\nsuperseded-by:\n---\n\n"
            "# 3 · 旧\n\n## 决定\n\n旧。\n\n## 理由\n\n旧。\n\n## 放弃的方案\n\n无。\n",
        "docs/decisions/INDEX.md":
            "# 决策\n\n| # | 日期 | 标题 | 状态 | 文件 |\n| --- | --- | --- | --- | --- |\n"
            "| 1 | 2026-12-01 | 好 | superseded | [0001-a.md](0001-a.md) |\n"
            "| 9 | 2026-12-09 | 幽灵 | accepted | [9999-ghost.md](9999-ghost.md) |\n",
    }
    good = {
        ".gitignore": "/plan/\n/archive/\n/local/\n",
        "AGENTS.md": "# AGENTS\n\n命令与红线见 README。\n",
        "README.md": "# 好\n\n正文。\n",
        "docs/INDEX.md": "# 文档索引\n\n[现状](current-state.md)\n",
        "docs/current-state.md": "# 现状\n\n[返回索引](INDEX.md)　[锚点](../README.md#好)\n",
        "plan/tasks/ok.md": "# 任务\n\n进行中。\n",
        # (b) 决策 ADR 含「待补」——docs/decisions/ 豁免，不得报占位符
        "docs/decisions/0001-x.md":
            "---\nid: 1\ndate: 2026-12-01\nstatus: accepted\nsuperseded-by:\n---\n\n"
            "# 1 · 好\n\n## 决定\n\n好。\n\n## 理由\n\n原表逐字保留：此处待补。\n\n## 放弃的方案\n\n无。\n",
        "docs/decisions/INDEX.md":
            "# 决策\n\n| # | 日期 | 标题 | 状态 | 文件 |\n| --- | --- | --- | --- | --- |\n"
            "| 1 | 2026-12-01 | 好 | accepted | [0001-x.md](0001-x.md) |\n",
    }
    for r in INDEXES:  # 骨架组要求的索引文件全部就位
        good.setdefault(r, "# 索引\n")
    return bad, good


def selftest():
    bad, good = _selftest_repos()
    good_ci = {k: v for k, v in good.items() if not k.startswith(NO_TRACK)}
    ok, notes = True, []
    scenarios = (("坏样例", bad, False, False), ("全绿样例", good, True, False),
                 ("CI样例", good_ci, True, True))  # (a) --ci 下缺 plan/INDEX.md 不失败
    for label, files, expect_ok, ci in scenarios:
        with tempfile.TemporaryDirectory(prefix="cr_st_", ignore_cleanup_errors=True) as td:
            root = Path(td) / "repo"
            root.mkdir()
            for rel, text in files.items():
                (root / rel).parent.mkdir(parents=True, exist_ok=True)
                (root / rel).write_text(text, encoding="utf-8", newline="\n")
            run_git("init", "-q", cwd=root)
            run_git("add", "-A", cwd=root)
            rep = analyze(root, list(GROUPS), False, ci)
            if expect_ok:
                if rep.failures:
                    ok = False
                    notes.append(f"{label}仍有失败 {rep.failures} 处：")
                    rep.dump()
                else:
                    notes.append(f"{label}: OK（通过 {sum(v[1] for v in rep.stats.values())} 项）")
            else:
                for g in GROUPS:
                    hit = rep.stats[g][0]
                    notes.append(f"{label} {g}: " + (f"抓到 {hit} 处" if hit else "漏检"))
                    ok = ok and hit > 0
                msgs = " | ".join(msg for g, _, _, msg in rep.items if g == "decisions")
                for token in ("编号空洞", "superseded-by 为空", "漏登记"):
                    if token not in msgs:
                        ok = False
                        notes.append(f"{label} decisions 缺反例「{token}」")
                if not ok:
                    notes.append(f"{label}明细：")
                    rep.dump()
    print("\n".join(notes))
    print("SELFTEST OK" if ok else "SELFTEST FAILED")
    return 0 if ok else 3


def main(argv=None):
    for s in (sys.stdout, sys.stderr):
        try:
            s.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, OSError):
            pass
    ap = argparse.ArgumentParser(description="卡兹大陆仓库文档门禁（" + "/".join(GROUPS) + "）")
    ap.add_argument("--report", action="store_true", help="只报告不判失败，退出码 0")
    ap.add_argument("--only", default="", metavar="组1,组2", help="只跑指定检查组")
    ap.add_argument("--no-anchors", action="store_true", help="关闭锚点检查")
    ap.add_argument("--ci", action="store_true", help="CI 克隆语义：无 plan/archive/local 不入库区")
    ap.add_argument("--selftest", action="store_true", help="临时仓库自测，失败退出码 3")
    args = ap.parse_args(argv)
    if args.selftest:
        return selftest()
    groups = list(GROUPS)
    if args.only:
        want = [g.strip() for g in args.only.split(",") if g.strip()]
        if unknown := [g for g in want if g not in GROUPS]:
            print(f"未知检查组：{'、'.join(unknown)}（可选：{'/'.join(GROUPS)}）", file=sys.stderr)
            return 2
        groups = [g for g in GROUPS if g in want]
    try:
        rep = analyze(repo_root(), groups, args.no_anchors, args.ci)
    except GateError as exc:
        print(f"错误：{exc}", file=sys.stderr)
        return 2
    rep.dump()
    if args.report:
        rep.table()
        return 0
    if rep.failures:
        print(f"FAILED {rep.failures}")
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
