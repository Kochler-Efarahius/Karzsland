# -*- coding: utf-8 -*-
"""T08 字体子集生成(决策 #18/#20 版本基线;数据字符集驱动,新卡换字重跑即可)。

字符集 = data/ 全部 JSONL/JSON 文本字符 + ASCII 可打印 + 常用标点 + kz-app 源码
中文字符串(界面文案)。产出 Regular/Medium 两个子集到 kz-app/assets/fonts/,
附 OFL 许可;并断言「输入字符 100% 被子集 cmap 覆盖」(无豆腐的机械化验收)。

用法(仓库根):
    python tools/data/subset_fonts.py [--font-dir <思源黑体TTF源目录>]
字体源目录三级取值：--font-dir → 环境变量 KZ_SOURCE_HAN_DIR → 仓库根
local/machine.json 的 paths.source_han_dir（键目见 local/machine.md，不入库）。
依赖:fonttools(pip install fonttools)
"""
from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DATA_DIR = REPO / "data"
SRC_DIR = REPO / "crates" / "kz-app" / "src"
OUT_DIR = REPO / "crates" / "kz-app" / "assets" / "fonts"


def resolve_machine_path(cli_val, env_name, key):
    """三级取值：命令行参数 → 环境变量 → 仓库根 local/machine.json 的 paths.<key>；全缺即报错。"""
    if cli_val:
        return Path(cli_val)
    env_val = os.environ.get(env_name)
    if env_val:
        return Path(env_val)
    machine = Path(__file__).resolve().parents[2] / "local" / "machine.json"
    if machine.is_file():
        registered = json.loads(machine.read_text(encoding="utf-8")).get("paths", {}).get(key)
        if registered:
            return Path(registered)
    sys.exit(f"[fail] 思源黑体源目录未配置：用 --font-dir、环境变量 {env_name}，"
             f"或在 local/machine.json 的 paths.{key} 登记（键目见 local/machine.md）")

WEIGHTS = {
    "Regular": "SourceHanSansSC-Regular.ttf",
    "Medium": "SourceHanSansSC-Medium.ttf",
}
# ASCII 可打印 + 常用全角标点与符号(界面/文本会用到;不够时在此追加,不写死在调用处)
BASE_CHARS = (
    "".join(chr(c) for c in range(0x20, 0x7F))
    + "，。：；！？、·—…「」『』（）［］【】〜～￥％°×÷±↑↓←→▴▾▪◦●○◎□■◇◆†‡"
    + "\u3000"  # 全角空格
)


def collect_chars() -> set[str]:
    chars: set[str] = set(BASE_CHARS)
    # 1) data/ 全部文本数据(cards.jsonl / relations.jsonl / hqs.json / 各 md)
    for p in DATA_DIR.rglob("*"):
        if p.suffix.lower() in {".jsonl", ".json", ".md", ".txt"} and p.is_file():
            chars.update(p.read_text(encoding="utf-8", errors="ignore"))
    # 2) kz-app 源码全部非 ASCII 字符(CJK 文案 + ✕ ✓ § ∈ 等界面符号)——T22-④
    #    实证只收 CJK 会漏符号:✕ 不在子集,release 豆腐块、kittest 直接 panic。
    #    注释里的杂字符(− ④ 等)一并收,代价仅几字节,换来整类 bug 绝根。
    for p in SRC_DIR.rglob("*.rs"):
        chars.update(c for c in p.read_text(encoding="utf-8", errors="ignore") if ord(c) > 0x7F)
    return chars


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--font-dir", type=Path, default=None,
                    help="思源黑体 TTF 源目录（默认环境变量 KZ_SOURCE_HAN_DIR，再默认 machine.json paths.source_han_dir）")
    ap.add_argument("--out-dir", type=Path, default=OUT_DIR)
    args = ap.parse_args()
    font_dir = resolve_machine_path(args.font_dir, "KZ_SOURCE_HAN_DIR", "source_han_dir")

    from fontTools.subset import Subsetter, Options
    from fontTools.ttLib import TTFont

    chars = collect_chars()
    text = "".join(sorted(chars))
    print(f"字符集:{len(chars)} 个字符(data + ASCII/标点 + 源码界面文案)")

    args.out_dir.mkdir(parents=True, exist_ok=True)

    ok = True
    for weight, src_name in WEIGHTS.items():
        src = font_dir / src_name
        out = args.out_dir / f"SourceHanSansSC-{weight}.subset.ttf"
        font = TTFont(str(src))
        src_cmap = font.getBestCmap()
        # 断言面 = 字符集 ∩ 源字体 cmap:源字体本来就没有的字(如拉丁扩展 ĆŚŁ、
        # 箭头 ▴▾——坑 #34 已裁定箭头走 painter 画线)不算缺失,全量字体同样没有。
        expect = {c for c in chars if ord(c) in src_cmap and not c.isspace()}
        opt = Options()
        opt.set(layout_features="*", name_IDs=[1, 2, 3, 4, 6], notdef_outline=True)
        opt.recalc_bounds = True
        subsetter = Subsetter(options=opt)
        subsetter.populate(text=text)
        subsetter.subset(font)
        font.save(str(out))
        size_mb = out.stat().st_size / 1024 / 1024

        # 验收 1:大小 ≤ 4MB/字重
        if size_mb > 4.0:
            print(f"[FAIL] {out.name} = {size_mb:.2f} MB > 4MB 上限")
            ok = False
        # 验收 2:断言面 100% 在子集 cmap(无豆腐的机械化断言)
        cmap = font.getBestCmap()
        missing = [c for c in sorted(expect) if ord(c) not in cmap]
        if missing:
            print(f"[FAIL] {out.name} 缺 {len(missing)} 字:{''.join(missing[:50])}")
            ok = False
        print(
            f"[OK] {out.name} = {size_mb:.2f} MB,覆盖 {len(expect) - len(missing)}/{len(expect)}"
            f"(字符集 {len(chars)},源字体无 {len(chars) - len(expect)} 字属正常)"
        )

    # OFL 许可随库提交(查找顺序:字体目录 → 思源 OTF 版兄弟目录)
    lic_candidates = [
        font_dir / "LICENSE-OFL.txt",
        font_dir / "LICENSE.txt",
        font_dir.parent / "source-han-sans-sc" / "LICENSE.txt",
    ]
    lic_src = next((p for p in lic_candidates if p.exists()), None)
    if lic_src:
        (args.out_dir / "LICENSE-SourceHanSans-OFL.txt").write_bytes(lic_src.read_bytes())
        print(f"[OK] 许可已复制:{lic_src} → assets/fonts/LICENSE-SourceHanSans-OFL.txt")
    else:
        print("[WARN] 未找到 OFL 许可文件——需手工补 LICENSE 到 assets/fonts/")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
