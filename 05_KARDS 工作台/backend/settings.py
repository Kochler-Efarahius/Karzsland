# -*- coding: utf-8 -*-
"""settings.py —— key/value 设置：默认值、类型校验、读写。"""
import math
import numbers

import store

DEFAULTS = {
    "theme": "warm",
    "topbarCollapsed": False,
    "quickbarWidth": 196,
    "quickbarHidden": False,
    "topbarStats": ["cards", "diy"],
    "confirmDeleteDeck": True,
    "confirmDeleteBoard": True,
    "exportDefault": "code",
    "diyMainCap": 28,
    "diyAllyCap": 12,
    "diyAllyGoldAllowed": False,
    "window": {"width": 1400, "height": 900},
}

THEMES = {"warm", "ink", "sand", "navy", "teal", "clay", "charcoal",
          "violet", "retro", "iron", "oxblood", "champagne"}
EXPORT_MODES = {"code", "image", "both"}

# 已知键的校验器：返回 True 表示合法
def _is_bool(v):
    return isinstance(v, bool)


def _in_01(v):
    return isinstance(v, numbers.Real) and not isinstance(v, bool)


def _validate_one(key, value):
    if key == "theme":
        return isinstance(value, str) and value in THEMES
    if key in ("topbarCollapsed", "quickbarHidden", "confirmDeleteDeck", "confirmDeleteBoard", "diyAllyGoldAllowed"):
        return _is_bool(value)
    if key == "quickbarWidth":
        return isinstance(value, numbers.Integral) and not isinstance(value, bool) and 160 <= int(value) <= 280
    if key == "exportDefault":
        return isinstance(value, str) and value in EXPORT_MODES
    if key in ("diyMainCap", "diyAllyCap"):
        return isinstance(value, numbers.Integral) and not isinstance(value, bool) and 0 <= int(value) <= 40
    if key == "topbarStats":
        return isinstance(value, list) and all(isinstance(x, str) for x in value) and len(value) <= 8
    if key == "window":
        return isinstance(value, dict) and all(
            isinstance(value.get(k), numbers.Integral) and not isinstance(value.get(k), bool)
            for k in ("width", "height")
        )
    # 未知键：允许扩展，但值必须是 JSON 安全的基本类型/容器

    def json_safe(node, depth=0):
        if depth > 6:
            return False
        if node is None or isinstance(node, (bool, str)):
            return True
        if isinstance(node, numbers.Real):
            return _in_01(node) and math.isfinite(float(node))
        if isinstance(node, list):
            return len(node) <= 200 and all(json_safe(x, depth + 1) for x in node)
        if isinstance(node, dict):
            return len(node) <= 200 and all(isinstance(k, str) and json_safe(v, depth + 1) for k, v in node.items())
        return False

    return json_safe(value)


def validate(values):
    """返回 (ok, error)。已知键做类型/范围校验；未知键要求 JSON 安全。"""
    for key, value in values.items():
        if not _validate_one(key, value):
            return False, "设置项 %s 的值非法" % key
    return True, None


def get_all():
    values = dict(DEFAULTS)
    values.update(store.get_settings())
    return values


def put(values):
    ok, error = validate(values)
    if not ok:
        raise ValueError(error)
    return store.put_settings(values)