# -*- coding: utf-8 -*-
"""集中路径，迁到 00–06 结构后所有脚本从这里取路径。"""
import os

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
AI = os.path.join(ROOT, "00_AI速读")
DATA = os.path.join(ROOT, "01_卡牌数据库")
IMAGES = os.path.join(ROOT, "02_卡牌图片库")
SYSTEM = os.path.join(ROOT, "03_系统")
TRANSCRIPTS = os.path.join(SYSTEM, "转录")
OFFICIAL = os.path.join(TRANSCRIPTS, "data", "official")
EXPORT = os.path.join(ROOT, "04_导出")
SOFTWARE = os.path.join(ROOT, "05_KARDS 工作台")
ARCHIVE = os.path.join(ROOT, "06_归档")
