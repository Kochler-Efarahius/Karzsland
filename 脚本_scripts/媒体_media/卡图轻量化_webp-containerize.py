# -*- coding: utf-8 -*-
"""卡图轻量化：JPEG → WebP q80（保文件名保后缀，内容换）+ 单容器 cards.zip。

- 正源保障：data/卡牌图片_images 来源 = 旧库 02_卡牌图片库（data/README 来源映射），
  转换前校验正源存在（转换事故可从正源重拷，不另做备份）。
- 文件名与 .jpg 后缀不变（卡 ID 禁改名；cards.jsonl imageRel 零改动），
  程序侧按内容嗅探解码（kz-media decode_bytes）。
- 容器条目 = 相对 imageRel 路径，ZIP_STORED（图已压缩不二次压），
  版本条目 _kz_cards_v1（kz-media CardSource::open 校验，不匹配即回落目录）。
- thumbs.zip 缓存：源图内容变了，运行时预热按版本条目自动重建（_kz_thumbs_v2），
  本脚本不管 thumbs（属 用户数据_user/）。

用法：python 脚本_scripts/媒体_media/卡图轻量化_webp-containerize.py
"""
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
SOURCE_OF_TRUTH = Path(r"D:\桌面\卡兹陆\卡牌数据库\02_卡牌图片库")
MAGICK = Path(r"D:\ai-tools\runtime\imagemagick\magick.exe")
QUALITY = "80"
WORKERS = 8
CONTAINER_VERSION = "_kz_cards_v1"


def main() -> int:
    if not MAGICK.is_file():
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
            [str(MAGICK), str(src), "-quality", QUALITY, f"webp:{dst}"],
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
            [str(MAGICK), "identify", "-format", "%wx%h", str(tmp / rel)],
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
