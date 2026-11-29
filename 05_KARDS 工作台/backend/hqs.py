# -*- coding: utf-8 -*-
"""hqs.py —— 总部只读数据（部署在 03_系统/数据/hqs.json）。"""
import json

import locations as loc

_cache = None


def _load():
    global _cache
    if _cache is None:
        with open(loc.HQS_JSON, encoding="utf-8") as f:
            _cache = json.load(f).get("hqs", [])
    return _cache


def all_hqs():
    return list(_load())


def list_hqs(nation=None):
    items = _load()
    if nation:
        items = [h for h in items if h.get("nation") == nation]
    return items


def get_hq(code):
    return next((h for h in _load() if h.get("code") == code), None)


def default_hq(nation):
    items = [h for h in _load() if h.get("nation") == nation]
    for h in items:
        if h.get("is_default"):
            return h
    return items[0] if items else None
