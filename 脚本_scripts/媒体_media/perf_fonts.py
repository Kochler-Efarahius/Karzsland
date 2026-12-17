"""P1 字体和数据体积实验，仅内存编码。需要 fontTools，不写入 data。"""
from pathlib import Path
from io import BytesIO
import runpy
from zipfile import ZipFile, ZIP_DEFLATED
from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data"
FONTS = DATA / "diy-assets/fonts"
BASE = runpy.run_path(str(ROOT / "脚本_scripts/subset-fonts.py"))["collect_chars"]()
CJK = {ord(c) for c in BASE if "\u4e00" <= c <= "\u9fff"}
# GB 2312 汉字区，一级字 16–55 区，二级字 56–87 区。
GB = {ord(c) for i in range(0xb0, 0xf8) for j in range(0xa1, 0xff)
      for c in bytes([i, j]).decode("gb2312", errors="ignore")}
assert len(GB) == 6763


def archive(files):
    b = BytesIO()
    with ZipFile(b, "w", compression=ZIP_DEFLATED, compresslevel=9) as z:
        for f in files:
            z.writestr(f.relative_to(ROOT).as_posix(), f.read_bytes())
    with ZipFile(b) as check:
        assert check.testzip() is None
    print("zip", len(files), sum(f.stat().st_size for f in files), b.tell(), flush=True)


def fonts():
    for mode in ("project", "project+GB"):
        total = (FONTS / "Roboto-Black.ttf").stat().st_size
        for p in sorted(FONTS.glob("*.otf")):
            f = TTFont(p)
            original = set(f.getBestCmap())
            keep = {ord(c) for c in BASE} | (GB if mode != "project" else set())
            ss = subset.Subsetter()
            ss.populate(unicodes=keep)
            ss.subset(f)
            buf = BytesIO()
            f.save(buf)
            total += buf.tell()
            check = TTFont(buf)
            kept = set(check.getBestCmap())
            assert not (original & keep) - kept
            print(mode, p.name, buf.tell(), "source/kept/GB lost/project CJK missing",
                  len(original), len(kept), len((GB & original)-kept), len(CJK-kept), flush=True)
        print(mode, "including Roboto", total, flush=True)


if __name__ == "__main__":
    archive([f for folder in ("官方导出_official", "AI索引_ai-index")
             for f in (DATA/folder).iterdir() if f.is_file()])
    archive([f for f in FONTS.iterdir() if f.is_file()])
    fonts()
