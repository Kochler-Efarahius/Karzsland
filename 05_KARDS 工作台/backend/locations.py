# -*- coding: utf-8 -*-
"""locations.py —— 统一路径（相对本文件推导，避免硬编码盘符）。"""
from pathlib import Path

BACKEND = Path(__file__).resolve().parent
SOFTWARE = BACKEND.parent                 # 05_KARDS 工作台/
ROOT = SOFTWARE.parent                    # 卡牌数据库/

SCRIPTS = ROOT / "03_系统" / "转录" / "scripts"
SYSTEM = ROOT / "03_系统"
HQS_JSON = SYSTEM / "数据" / "hqs.json"
EXPORTS = ROOT / "04_导出"
OFFICIAL_DB = EXPORTS / "kards.sqlite"
CARDS_JSONL = EXPORTS / "cards.jsonl"
THUMBS = EXPORTS / "thumbs"
IMAGES = ROOT / "02_卡牌图片库"
HQ_IMAGES = IMAGES / "总部"

DATA = SOFTWARE / "data"
USER_DB = DATA / "user.db"
BACKUPS = DATA / "backups"
CACHE_ART = DATA / "cache" / "art"
USER_IMAGES = DATA / "user-images"
EXPORTS_USER = DATA / "exports"
RUNTIME_JSON = DATA / "runtime.json"
SERVER_LOG = DATA / "server.log"

FRONTEND = SOFTWARE / "frontend"
ASSETS = SOFTWARE / "assets"
DIY_ASSETS = ASSETS / "diy"


def ensure_dirs():
    """创建运行期需要的目录（幂等）。"""
    for p in (DATA, BACKUPS, CACHE_ART, USER_IMAGES, EXPORTS_USER, DIY_ASSETS):
        p.mkdir(parents=True, exist_ok=True)