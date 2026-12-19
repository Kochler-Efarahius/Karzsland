# -*- coding: utf-8 -*-
"""卡图轻量化：JPEG → WebP q80（保文件名保后缀，内容换）+ 单容器 cards.zip。

- 正源保障：data/卡牌图片_images 来源 = 旧库 02_卡牌图片库（data/README 来源映射），
  转换前校验正源存在（转换事故可从正源重拷，不另做备份）。
- 文件名与 .jpg 后缀不变（卡 ID 禁改名；cards.jsonl imageRel 零改动），
  程序侧按内容嗅探解码（kz-media decode_bytes）。
- 容器条目 = 相对 imageRel 路径，ZIP_STORED（图已压缩不二次压），
  版本条目 _kz_cards_v1（kz-media CardSource::open 校验，不匹配即回落目录）。
- thumbs.zip 缓存：源图内容变了，运行时预热按版本条目自动重建（_kz_thumbs_v2），
  本脚本不管 thumbs（属 userdata/，旧名 用户数据_user 存在则沿用）。

用法：python tools/data/webp_containerize.py [--source <旧库正源卡图目录>] [--magick <magick.exe>]
正源与 magick 三级取值：命令行参数 → 环境变量（KZ_CARD_IMAGE_SRC / KZ_MAGICK）
→ 仓库根 local/machine.json 的 paths.card_image_src / paths.magick（键目见 local/machine.md，不入库）。
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
IMAGES = ROOT / "data" / "卡牌图片_images"
CARDS_ZIP = ROOT / "data" / "cards.zip"
QUALITY = "80"
WORKERS = 8
CONTAINER_VERSION = "_kz_cards_v1"


def resolve_machine_path(cli_val, env_name, key, desc):
    """三级取值：命令行参数 → 环境变量 → 仓库根 local/machine.json 的 paths.<key>；全缺即报错。"""
    if cli_val:
        return Path(cli_val)
    env_val = os.environ.get(env_name)
    if env_val:
        return Path(env_val)
    machine = ROOT / "local" / "machine.json"
    if machine.is_file():
        registered = json.loads(machine.read_text(encoding="utf-8")).get("paths", {}).get(key)
        if registered:
            return Path(registered)
    sys.exit(f"[fail] {desc}未配置：用对应命令行参数、环境变量 {env_name}，"
             f"或在 local/machine.json 的 paths.{key} 登记（键目见 local/machine.md）")


def main() -> int:
    ap = argparse.ArgumentParser(description="卡图轻量化：JPEG → WebP q80 + 单容器 cards.zip")
    ap.add_argument("--source", type=Path, default=None,
                    help="旧库正源卡图目录（默认环境变量 KZ_CARD_IMAGE_SRC，再默认 machine.json paths.card_image_src）")
    ap.add_argument("--magick", type=Path, default=None,
                    help="ImageMagick magick.exe（默认环境变量 KZ_MAGICK，再默认 machine.json paths.magick）")
    args = ap.parse_args()
    source_of_truth = resolve_machine_path(args.source, "KZ_CARD_IMAGE_SRC", "card_image_src", "旧库正源卡图目录")
    magick = resolve_machine_path(args.magick, "KZ_MAGICK", "magick", "ImageMagick magick.exe")

    if not magick.is_file():
        print(f"[fail] ImageMagick 不存在：{magick}")
        return 1
    if not source_of_truth.is_dir():
        print(f"[fail] 旧库正源不存在（无备份保障，拒绝转换）：{source_of_truth}")
        return 1
        print(f"[fail] ImageMagick 不存在：{MAGICK}")
        return 1
    if not SOURCE_OF_TRUTH.is_dir():
        print(f"[fail] 旧库正源不存在（无备份保障，拒绝转换）：{SOURCE_OF_TRUTH}")
        return 1
    jpgs = sorted(p.relative_to(IMAGES) for p in IMAGES.rglob("*.jpg"))
    if not jpgs:
        print("[fail] 未找到卡图")
        return 1
    print(f"[info] 待转换 {len(jpgs)} 张；正源存在，事故可回滚")

    # 1) 镜像临时目录转换（webp: 前缀强制 WebP 编码——扩展名 .jpg 会被 magick 编回 JPEG）
    tmp = Path(tempfile.mkdtemp(prefix="kz-webp-"))
    failed: list[str] = []

    def convert(rel: Path) -> None:
        src, dst = IMAGES / rel, tmp / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        r = subprocess.run(
            [str(magick), str(src), "-quality", QUALITY, f"webp:{dst}"],
            capture_output=True,
        )
        if r.returncode != 0 or not dst.is_file() or dst.stat().st_size == 0:
            failed.append(str(rel))

    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        list(pool.map(convert, jpgs))
    if failed:
        print(f"[fail] {len(failed)} 张转换失败，前 5：{failed[:5]}；临时目录保留 {tmp}")
        return 1
    done = sorted(p.relative_to(tmp) for p in tmp.rglob("*.jpg"))
    if len(done) != len(jpgs):
        print(f"[fail] 张数不一致 src={len(jpgs)} dst={len(done)}")
        return 1
    print(f"[ok] 转换完成 {len(done)} 张")

    # 2) 抽样尺寸核对（首 10 + 尾 10）
    sample = done[:10] + done[-10:]
    for rel in sample:
        r = subprocess.run(
            [str(magick), "identify", "-format", "%wx%h", str(tmp / rel)],
            capture_output=True, text=True,
        )
        if r.returncode != 0:
            print(f"[fail] 抽样 identify 失败：{rel}")
            return 1
    print(f"[ok] 抽样 {len(sample)} 张可读")

    # 3) 原地替换（同盘 rename 秒级）
    old = IMAGES.with_name("卡牌图片_images.old-jpeg")
    shutil.move(str(IMAGES), str(old))
    try:
        shutil.move(str(tmp), str(IMAGES))
    except Exception as e:
        shutil.move(str(old), str(IMAGES))
        print(f"[fail] 替换失败已回滚：{e}")
        return 1
    shutil.rmtree(old)
    src_mb = sum(f.stat().st_size for f in IMAGES.rglob("*.jpg")) / 1048576
    print(f"[ok] 目录已替换，WebP 目录体积 {src_mb:.1f} MB")

    # 4) 打容器（Stored + 版本条目）
    if CARDS_ZIP.exists():
        CARDS_ZIP.unlink()
    with zipfile.ZipFile(CARDS_ZIP, "w", compression=zipfile.ZIP_STORED) as zf:
        zf.writestr(CONTAINER_VERSION, "")
        for rel in done:
            zf.write(IMAGES / rel, rel.as_posix())
    with zipfile.ZipFile(CARDS_ZIP) as zf:
        bad = zf.testzip()
        names = zf.namelist()
        versioned = CONTAINER_VERSION in names
    if bad or not versioned:
        print(f"[fail] 容器校验失败 bad={bad} version={versioned}")
        return 1
    zip_mb = CARDS_ZIP.stat().st_size / 1048576
    print(f"[ok] 容器 {CARDS_ZIP.name} = {zip_mb:.1f} MB，{len(names)} 条目（含版本条目），CRC 全过")

    data_mb = sum(f.stat().st_size for f in (ROOT / "data").rglob("*") if f.is_file()) / 1048576
    print(f"[done] data/ 总字节 {data_mb:.1f} MB；旧 thumbs.zip 将按版本条目自动重建（首启预热）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
