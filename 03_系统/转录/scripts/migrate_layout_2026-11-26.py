# -*- coding: utf-8 -*-
"""把旧根目录整理为 00–06 结构。先备份；本脚本按子项搬迁，避免目录被占用。"""
import os, shutil, sys

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
STAGE = os.path.join(ROOT, "06_归档", "_layout_stage")
MOVES = [
    ("Kards丨数据库", "01_卡牌数据库"),
    ("Kards丨卡牌库", "02_卡牌图片库"),
    ("转录skill", "03_系统/转录"),
    ("使用说明", "03_系统/说明"),
    ("模板", "03_系统/模板"),
    ("视图", "03_系统/视图"),
    ("归档", "06_归档"),
]


def move_children(src, dst):
    os.makedirs(dst, exist_ok=True)
    n = 0
    for name in list(os.listdir(src)):
        s = os.path.join(src, name)
        d = os.path.join(dst, name)
        if os.path.exists(d):
            raise RuntimeError("目标已存在: " + d)
        try:
            shutil.move(s, d)
            n += 1
        except PermissionError:
            if os.path.isdir(s):
                os.makedirs(d, exist_ok=True)
                n += move_children(s, d)
                try: os.rmdir(s)
                except OSError: pass
            else:
                raise
    return n


def main():
    print("ROOT", ROOT)
    for old, new in MOVES:
        src = os.path.join(ROOT, old)
        dst = os.path.join(ROOT, new)
        if not os.path.isdir(src):
            print("SKIP", old)
            continue
        if os.path.exists(dst) and os.path.isdir(dst) and os.listdir(dst):
            print("DEST NONEMPTY", dst)
        n = move_children(src, dst)
        try: os.rmdir(src)
        except OSError: print("NOTE old dir left", src)
        print("MOVED", old, "->", new, "items", n)
    for d in ["00_AI速读", "04_导出", "05_KARDS 工作台", "03_系统/数据",
              "01_卡牌数据库/DIY", "01_卡牌数据库/卡组", "02_卡牌图片库/DIY"]:
        os.makedirs(os.path.join(ROOT, d), exist_ok=True)
    print("done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
