"""P1 离线实验。只读 data，转码仅在内存中进行，对照图只写本机 shots。"""
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO
from pathlib import Path
from statistics import mean
from time import perf_counter
from zipfile import ZipFile, ZIP_STORED
import hashlib
import numpy as np
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data"
SHOTS = ROOT / "docs/07-验收/shots"
SHOTS.mkdir(exist_ok=True)
OPTIONS = ("webp60", "webp35", "webp30", "webp20", "webp55_80pct", "avif40")
FULL = ("webp30", "webp20", "avif40")
POOL = 4


def encode(im, name):
    out = BytesIO()
    if name == "exact":
        im.save(out, "WEBP", lossless=True, exact=True, method=4)
    elif name.startswith("avif"):
        im.save(out, "AVIF", quality=int(name[4:]), speed=7, max_threads=1)
    else:
        if name.endswith("_80pct"):
            im = im.resize(tuple(round(n * .8) for n in im.size), Image.Resampling.LANCZOS)
        im.save(out, "WEBP", quality=int(name[4:6]), method=4, exact=True)
    return out.getvalue()


def ssim(ref, candidate):
    # 在 8×8 不重叠亮度块上计算 SSIM。分别返回全图均值、下部 40% 均值。
    def blocks(im):
        v = np.asarray(im.convert("L"), dtype=np.float32)
        h, w = v.shape[0] // 8, v.shape[1] // 8
        return v[:h*8, :w*8].reshape(h, 8, w, 8).transpose(0, 2, 1, 3).reshape(h, w, 64)
    x, y = blocks(ref), blocks(candidate)
    a, b = x.mean(2), y.mean(2)
    x -= a[:, :, None]
    y -= b[:, :, None]
    score = ((2*a*b + 6.5025) * (2*(x*y).mean(2) + 58.5225) /
             ((a*a + b*b + 6.5025) * ((x*x).mean(2) + (y*y).mean(2) + 58.5225)))
    return float(score.mean()), float(score[int(len(score)*.6):].mean())


def sheet(rows, path):
    w, h = rows[0][0][1].size
    result = Image.new("RGB", ((w+6)*len(rows[0]), (h+26)*len(rows)), "#efefef")
    draw = ImageDraw.Draw(result)
    for i, row in enumerate(rows):
        for j, (title, img) in enumerate(row):
            x, y = j*(w+6), i*(h+26)
            draw.text((x+3, y+2), title, fill="black", font_size=16)
            result.paste(img, (x, y+23))
    result.save(SHOTS / path)


def cards():
    with ZipFile(DATA / "cards.zip") as src:
        assert src.testzip() is None
        names = sorted([p for p in src.infolist() if p.filename.endswith(".jpg")],
                       key=lambda p: (p.file_size, p.filename))
        assert len(names) == 1762
        sample = {int((i+.5)*len(names)/64): i for i in range(64)}
        def convert(i):
            original = Image.open(BytesIO(src.read(names[i]))).convert("RGB")
            encoded = {k: encode(original, k) for k in (OPTIONS if i in sample else FULL)}
            if i not in sample:
                return encoded, None
            metrics = {}
            row = [("source WebP 80", original)]
            for k, buf in encoded.items():
                t = perf_counter()
                im = Image.open(BytesIO(buf)).convert("RGB")
                dt = perf_counter() - t
                if im.size != original.size:
                    im = im.resize(original.size, Image.Resampling.LANCZOS)
                metrics[k] = (*ssim(original, im), dt*1000, len(buf))
                row.append((k, im))
            return encoded, (metrics, row if sample[i] in (12, 32, 54) else None)
        samples, rows, blobs = [], [], {k: BytesIO() for k in FULL}
        archives = {k: ZipFile(b, "w", compression=ZIP_STORED) for k,b in blobs.items()}
        for archive in archives.values():
            archive.writestr("_kz_cards_v1", src.read("_kz_cards_v1"))
        with ThreadPoolExecutor(POOL) as pool:
            for i, (encoded, stats) in enumerate(pool.map(convert, range(len(names)))):
                for k, archive in archives.items():
                    archive.writestr(names[i].filename, encoded[k])
                if stats:
                    samples.append(stats[0])
                    if stats[1]:
                        rows.append(stats[1])
        for k, archive in archives.items():
            archive.close()
            with ZipFile(blobs[k]) as check:
                assert check.testzip() is None and set(check.namelist()) == set(src.namelist())
        overhead = (DATA / "cards.zip").stat().st_size - sum(p.file_size for p in names)
        for k in OPTIONS:
            full, low, decode, size = zip(*(s[k] for s in samples))
            n = len(blobs[k].getbuffer()) if k in FULL else round(mean(size)*len(names)+overhead)
            print(k, "actual" if k in FULL else "estimate", n, "SSIM/low/min_low/decode_ms",
                  *(round(x, 5) for x in (mean(full), mean(low), min(low), mean(decode))), flush=True)
        sheet(rows, "P1-cards.png")


def diy():
    root = DATA / "diy-assets/CardMake"
    paths = sorted(root.rglob("*.png"))
    other = sum(f.stat().st_size for f in root.rglob("*") if f.is_file() and f.suffix != ".png")
    main = max(paths, key=lambda f: f.stat().st_size)
    def convert(p):
        original = Image.open(p).convert("RGBA")
        size = []
        def white(im):
            bg = Image.new("RGB", im.size, "white")
            bg.paste(im, mask=im.getchannel("A"))
            return bg
        row = [("source PNG", white(original).crop((0, 0, 460, 340)))] if p == main else []
        for k in ("exact", "webp80", "webp50"):
            buf = encode(original, k)
            decoded = Image.open(BytesIO(buf)).convert("RGBA")
            assert decoded.getchannel("A").tobytes() == original.getchannel("A").tobytes()
            if k == "exact":
                assert original.tobytes() == decoded.tobytes()
            if row:
                row.append((k, white(decoded).crop((0, 0, 460, 340))))
            size.append(len(buf))
        return size, row
    with ThreadPoolExecutor(POOL) as pool:
        result = list(pool.map(convert, paths))
    print("DIY", len(paths), "other", other, "exact/80/50 including other",
          [sum(col)+other for col in zip(*(item[0] for item in result))], flush=True)
    mixed = other
    for path, (size, _) in zip(paths, result):
        with Image.open(path) as im:
            mixed += size[1] if im.width * im.height >= 1_000_000 else size[0]
    print("q80 for >=1MP only, exact otherwise", mixed)
    print("duplicate png", len(paths)-len({hashlib.sha256(f.read_bytes()).digest() for f in paths}))
    sheet([row for _, row in result if row], "P1-diy.png")


if __name__ == "__main__":
    cards()
    diy()
