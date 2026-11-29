# -*- coding: utf-8 -*-
"""让卡图库的「卡名文件夹」与 数据库 里的 md 一一对应（按 md 名归位）。"""
import os, re, shutil

from paths import DATA, IMAGES

LIB = IMAGES
DB = DATA


def main():
    # 现有图片位置：文件名 -> 路径
    where = {}
    for dp, _d, fs in os.walk(LIB):
        for f in fs:
            if f.lower().endswith(".jpg"):
                where[f] = os.path.join(dp, f)
    print("images", len(where))

    moved = ok = errors = 0
    for dp, _d, fs in os.walk(DB):
        if ".obsidian" in dp:
            continue
        for fn in fs:
            if not fn.endswith(".md") or fn.endswith("索引.md") or fn in ("转录报告.md", "卡牌数据控制.md"):
                continue
            t = open(os.path.join(dp, fn), encoding="utf-8").read()
            m = re.search(r"^来源文件: (.+)$", t, re.M)
            if not m:
                errors += 1
                continue
            img = m.group(1).strip().strip('"')
            rel = os.path.relpath(dp, DB)
            dst_dir = os.path.join(LIB, rel, fn[:-3])
            dst = os.path.join(dst_dir, img)
            cur = where.get(img)
            if cur is None:
                print("MISSING", img)
                errors += 1
                continue
            if os.path.normcase(cur) == os.path.normcase(dst):
                ok += 1
                continue
            os.makedirs(dst_dir, exist_ok=True)
            if os.path.exists(dst):
                os.remove(cur)
            else:
                shutil.move(cur, dst)
            where[img] = dst
            moved += 1
    # 清掉空的卡名文件夹
    removed = 0
    for dp, ds, fs in os.walk(LIB, topdown=False):
        if dp == LIB:
            continue
        if re.match(r"^(\d+费|0费|11费以上)$", os.path.basename(dp)):
            continue  # 费用目录即使暂时为空也保留
        if not os.listdir(dp):
            os.rmdir(dp)
            removed += 1
    print("moved", moved, "already_ok", ok, "errors", errors, "removed_empty_dirs", removed)


if __name__ == "__main__":
    main()
