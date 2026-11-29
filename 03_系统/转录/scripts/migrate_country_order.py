# -*- coding: utf-8 -*-
"""migrate_country_order.py —— 把国家目录编号按 karsenal 顺序重排。

旧 -> 新:
    03苏联 -> 04苏联
    04美国 -> 05美国
    05日本 -> 03日本
其余不变。

Windows 上目录可能被资源管理器/预览占用，直接 Rename 目录会 Access Denied。
这里用“把子项搬到暂存区，再搬到新目录”的方式，避免重命名被占用的目录本身。
"""
import argparse, os, shutil, sys

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
DB = os.path.join(ROOT, "Kards丨数据库")
LIB = os.path.join(ROOT, "Kards丨卡牌库")
SKILL = os.path.join(ROOT, "转录skill")
STAGE = os.path.join(ROOT, "归档", "_migrate_country_order_2026-11-25")
MAP = {"03苏联": "04苏联", "04美国": "05美国", "05日本": "03日本"}


def move_contents(src, dst):
    """把 src 下所有子项搬到 dst；对仍被占用的子目录递归搬文件。"""
    os.makedirs(dst, exist_ok=True)
    moved = 0
    for name in list(os.listdir(src)):
        s = os.path.join(src, name)
        d = os.path.join(dst, name)
        if os.path.exists(d):
            raise RuntimeError("目标子项已存在: " + d)
        try:
            shutil.move(s, d)
            moved += 1
        except PermissionError:
            if os.path.isdir(s):
                os.makedirs(d, exist_ok=True)
                moved += move_contents(s, d)
                try:
                    os.rmdir(s)
                except OSError:
                    pass
            else:
                raise
    return moved


def migrate_group(label, base, pairs, suffix=""):
    """pairs: [(old, new), ...]；先把旧目录内容搬到暂存，再搬到新目录。"""
    staging = os.path.join(STAGE, label)
    os.makedirs(staging, exist_ok=True)
    for old, new in pairs:
        src = os.path.join(base, old + suffix)
        if not os.path.isdir(src):
            print("SKIP missing", src)
            continue
        tmp = os.path.join(staging, old)
        if os.path.exists(tmp):
            raise RuntimeError("暂存已存在: " + tmp)
        n = move_contents(src, tmp)
        print("STAGED", src, "->", tmp, "items", n)
    for old, new in pairs:
        tmp = os.path.join(staging, old)
        if not os.path.isdir(tmp):
            continue
        dst = os.path.join(base, new + suffix)
        if os.path.exists(dst):
            raise RuntimeError("目标已存在: " + dst)
        os.makedirs(dst, exist_ok=True)
        n = move_contents(tmp, dst)
        print("PLACED", tmp, "->", dst, "items", n)
        try:
            os.rmdir(tmp)
        except OSError:
            pass
        oldp = os.path.join(base, old + suffix)
        try:
            os.rmdir(oldp)
        except OSError:
            print("NOTE old dir not empty/locked, left:", oldp)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--apply", action="store_true")
    a = ap.parse_args()
    print("root", ROOT)
    if not a.apply:
        for base in (DB, LIB):
            for old, new in MAP.items():
                print("WOULD move", os.path.join(base, old), "->", os.path.join(base, new))
        return 0

    pairs = list(MAP.items())
    migrate_group("db", DB, pairs)
    migrate_group("lib", LIB, pairs)
    migrate_group("transcripts", os.path.join(SKILL, "data", "transcripts"), pairs)
    # data/sheets/*.json
    sheets = os.path.join(SKILL, "data", "sheets")
    for old, new in pairs:
        src = os.path.join(sheets, old + ".json")
        dst = os.path.join(sheets, new + ".json")
        if os.path.exists(src):
            if os.path.exists(dst):
                raise RuntimeError("目标已存在: " + dst)
            os.makedirs(os.path.join(STAGE, "sheets"), exist_ok=True)
            tmp = os.path.join(STAGE, "sheets", old + ".json")
            shutil.move(src, tmp)
            shutil.move(tmp, dst)
            print("MOVED", src, "->", dst)
    # work/sheets/{country}
    migrate_group("work_sheets", os.path.join(SKILL, "work", "sheets"), pairs)

    # 删除旧索引，交给 ingest 重新生成
    for country in MAP.values():
        d = os.path.join(DB, country)
        if not os.path.isdir(d):
            continue
        for fn in os.listdir(d):
            if fn.endswith("索引.md"):
                p = os.path.join(d, fn)
                os.remove(p)
                print("REMOVED old index", p)
    print("done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
