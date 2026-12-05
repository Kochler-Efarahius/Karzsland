# -*- coding: utf-8 -*-
"""server.py —— 本地 HTTP 服务：JSON API + 静态资源。

P1 范围：/api/health、/api/meta、/api/settings；静态白名单；端口回退；
/runtime.json 供启动脚本读取实际端口；错误统一 JSON 包装。
"""
import argparse
import atexit
import json
import mimetypes
import os
import sys
import threading
import traceback
import urllib.parse
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import base64
import analysis
import analysis_pool
import boards
import diy
import cards
import deck_image
import decks
import hqs
import locations as loc
import maintenance
import packs
import settings as settings_mod
import store

APP = {"name": "卡兹大陆", "version": "0.6.0", "stage": "P9"}
DEFAULT_PORT = 8787
PORT_TRIES = 20
MAX_BODY = 8 * 1024 * 1024

# T23：分析计算常驻子进程（大 n 期间其他 API 不被 GIL 卡住，支持取消）。
# ANALYSIS_SYNC=1 时 compute 走同步回退（测试/排查用）。
_ANALYSIS_POOL = analysis_pool.AnalysisWorker()

STATIC_PREFIXES = (
    ("/css/", loc.FRONTEND / "css"),
    ("/js/", loc.FRONTEND / "js"),
    ("/vendor/", loc.FRONTEND / "vendor"),
    ("/assets/", loc.FRONTEND / "assets"),
    ("/images/", loc.IMAGES),
    ("/thumbs/", loc.THUMBS),
    ("/hq/", loc.HQ_IMAGES),
    ("/art/", loc.CACHE_ART),
    ("/user-images/", loc.USER_IMAGES),
    ("/diy-assets/", loc.DIY_ASSETS),
)

MIME = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
    ".gif": "image/gif",
    ".ico": "image/x-icon",
    ".woff2": "font/woff2",
    ".ttf": "font/ttf",
    ".otf": "font/otf",
    ".map": "application/json; charset=utf-8",
    ".md": "text/markdown; charset=utf-8",
}

_CACHE_IMMUTABLE = {".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".woff2", ".ttf", ".otf"}


_LOG_LOCK = threading.Lock()


def log_line(message):
    try:
        with _LOG_LOCK:
            loc.SERVER_LOG.parent.mkdir(parents=True, exist_ok=True)
            if loc.SERVER_LOG.exists() and loc.SERVER_LOG.stat().st_size > 5 * 1024 * 1024:
                rotated = loc.SERVER_LOG.with_name(loc.SERVER_LOG.name + ".1")
                if rotated.exists():
                    rotated.unlink()
                loc.SERVER_LOG.rename(rotated)
            with open(loc.SERVER_LOG, "a", encoding="utf-8") as fh:
                fh.write(datetime.now().strftime("%Y-%m-%d %H:%M:%S ") + message + "\n")
    except OSError:
        pass


class ApiError(Exception):
    def __init__(self, status, code, message, detail=None):
        super().__init__(message)
        self.status = status
        self.code = code
        self.message = message
        self.detail = detail
        self.allow = None


def _now_iso():
    return datetime.now().strftime("%Y-%m-%dT%H:%M:%S")


class Handler(BaseHTTPRequestHandler):
    server_version = "KardsContinent/" + APP["version"]
    protocol_version = "HTTP/1.1"
    timeout = 15  # 慢客户端不会长期占用线程

    # ---------- 基础输出 ----------
    def log_message(self, fmt, *args):
        log_line("%s %s" % (self.address_string(), fmt % args))

    def _headers(self, status, length, content_type, extra=None):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(length))
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        for key, value in (extra or {}).items():
            self.send_header(key, value)
        self.end_headers()

    def _send_json(self, obj, status=200, extra=None):
        raw = json.dumps(obj, ensure_ascii=False, allow_nan=False).encode("utf-8")
        headers = {"Cache-Control": "no-store"}
        headers.update(extra or {})
        self._headers(status, len(raw), "application/json; charset=utf-8", headers)
        if self.command != "HEAD":
            self.wfile.write(raw)

    def _send_bytes(self, data, content_type, filename=None, extra=None):
        headers = {"Cache-Control": "no-store"}
        headers.update(extra or {})
        if filename:
            headers["Content-Disposition"] = "attachment; filename*=UTF-8''" + urllib.parse.quote(filename)
        self._headers(200, len(data), content_type, headers)
        if self.command != "HEAD":
            self.wfile.write(data)

    def _send_error_json(self, status, code, message, detail=None, headers=None):
        payload = {"error": {"code": code, "message": message}}
        if detail:
            payload["error"]["detail"] = detail
        self._send_json(payload, status, headers)

    def _read_body(self):
        """只读原始字节：无论是否命中路由都要消费，避免 keep-alive 错位。"""
        if (self.headers.get("Transfer-Encoding") or "").lower() == "chunked":
            raise ApiError(411, "length_required", "不支持 chunked 请求体，请提供 Content-Length")
        raw_length = self.headers.get("Content-Length")
        try:
            length = int(raw_length or 0)
        except (TypeError, ValueError):
            raise ApiError(400, "invalid_content_length", "Content-Length 非法")
        if length < 0:
            raise ApiError(400, "invalid_content_length", "Content-Length 非法")
        if length == 0:
            return b""
        if length > MAX_BODY:
            raise ApiError(413, "payload_too_large", "请求体过大（上限 8MB）")
        raw = self.rfile.read(length)
        if len(raw) != length:
            raise ApiError(400, "incomplete_body", "请求体不完整")
        return raw

    @staticmethod
    def _parse_json(raw):
        if not raw:
            return {}
        try:
            return json.loads(raw.decode("utf-8") or "{}")
        except (UnicodeDecodeError, ValueError) as exc:
            raise ApiError(400, "invalid_json", "请求体不是合法 JSON", str(exc))

    # ---------- 静态资源 ----------
    def _static_root(self, path):
        if path in ("/", "/index.html"):
            return loc.FRONTEND / "index.html"
        if path == "/favicon.ico":
            favicon = loc.FRONTEND / "assets" / "app.ico"
            return favicon if favicon.exists() else None
        for prefix, base in STATIC_PREFIXES:
            if path.startswith(prefix):
                # path 已在 _dispatch 解码一次，这里不再二次解码
                rel = path[len(prefix):]
                if not rel or "\x00" in rel or "\\" in rel:
                    return None
                candidate = (base / rel).resolve()
                try:
                    candidate.relative_to(base.resolve())
                except ValueError:
                    return None
                return candidate
        return None

    def _serve_static(self, path, head=False):
        target = self._static_root(path)
        if path == "/favicon.ico" and target is None:
            self._headers(204, 0, "image/x-icon")
            return
        if target is None or not target.is_file():
            self._send_error_json(404, "not_found", "资源不存在: " + path)
            return
        suffix = target.suffix.lower()
        ctype = MIME.get(suffix) or mimetypes.guess_type(str(target))[0] or "application/octet-stream"
        data = target.read_bytes()
        cache = "public, max-age=86400" if suffix in _CACHE_IMMUTABLE else "no-store"
        self._headers(200, len(data), ctype, {"Cache-Control": cache})
        if self.command != "HEAD" and not head:
            self.wfile.write(data)

    # ---------- API ----------
    def _check_host(self):
        host = (self.headers.get("Host") or "").strip()
        if host:
            name = host.split(":")[0].lower()
            if name not in ("127.0.0.1", "localhost"):
                raise ApiError(403, "forbidden_host", "只接受本机访问")
        if self.command in ("POST", "PUT", "PATCH", "DELETE"):
            origin = (self.headers.get("Origin") or "").strip()
            if origin:
                parsed_origin = urllib.parse.urlparse(origin)
                if parsed_origin.scheme != "http" or parsed_origin.hostname not in ("127.0.0.1", "localhost"):
                    raise ApiError(403, "forbidden_origin", "只接受本机来源的写请求")

    def _api_cards(self, query):
        return cards.list_cards(query)

    def _api_card_detail(self, card_id):
        data = cards.detail(card_id)
        if data is None:
            raise ApiError(404, "card_not_found", "卡牌不存在: %s" % card_id)
        return data

    def _api_boards(self, query):
        board_type = (query.get("type") or [None])[-1]
        items = boards.list_boards(board_type)
        return {"items": items, "total": len(items), "limit": len(items), "offset": 0}

    def _api_board_create(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        title = body.get("title")
        if title is not None:
            if not isinstance(title, str) or not title.strip() or len(title) > 100:
                raise ApiError(400, "invalid_title", "白板名称需为 1–100 字")
            title = title.strip()
        board_type = body.get("type") or boards.TYPE_EVAL
        if board_type not in boards.VALID_TYPES:
            raise ApiError(400, "invalid_type", "白板类型非法")
        ids = body.get("cardIds") or []
        if not isinstance(ids, list) or len(ids) > 500 or not all(isinstance(x, str) for x in ids):
            raise ApiError(400, "invalid_cards", "cardIds 需为字符串数组（≤500）")
        try:
            return boards.create_board(title=title, board_type=board_type, card_ids=ids)
        except ValueError as exc:
            raise ApiError(400, "invalid_board", str(exc))

    def _api_board_save(self, board_id, body):
        try:
            data = boards.save_board(board_id, body)
        except ValueError as exc:
            raise ApiError(400, "invalid_board", str(exc))
        if data is None:
            raise ApiError(404, "board_not_found", "白板不存在: %s" % board_id)
        return data

    def _api_board_asset_upload(self, board_id, body):
        try:
            data = boards.upload_asset(board_id, body)
        except ValueError as exc:
            raise ApiError(400, "invalid_asset", str(exc))
        if data is None:
            raise ApiError(404, "board_not_found", "白板不存在")
        return data

    def _api_board_asset_delete(self, board_id, asset_id):
        data = boards.delete_asset(board_id, asset_id)
        if data is None:
            raise ApiError(404, "asset_not_found", "素材不存在")
        return data

    def _api_board_add(self, board_id, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        ids = body.get("cardIds") or []
        if not isinstance(ids, list) or len(ids) > 500 or not all(isinstance(x, str) for x in ids):
            raise ApiError(400, "invalid_cards", "cardIds 需为字符串数组（≤500）")
        result = boards.add_cards(board_id, ids)
        if result is None:
            raise ApiError(404, "board_not_found", "白板不存在: %s" % board_id)
        return result

    def _api_backup_restore(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        try:
            return maintenance.restore_backup(body.get("name"))
        except ValueError as exc:
            raise ApiError(400, "invalid_backup", str(exc))

    def _api_trash_restore(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        try:
            data = maintenance.restore_trash(body.get("type"), body.get("id"))
        except ValueError as exc:
            raise ApiError(400, "invalid_trash", str(exc))
        if data is None:
            raise ApiError(404, "trash_not_found", "回收站项目不存在")
        return data

    def _api_trash_purge(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        try:
            return maintenance.purge_trash(body.get("type"), body.get("id"))
        except ValueError as exc:
            raise ApiError(400, "invalid_trash", str(exc))

    def _api_diy_cards(self, query):
        items = diy.list_cards()
        return {"items": items, "total": len(items), "limit": len(items), "offset": 0}

    def _api_diy_save(self, card_id, body):
        try:
            if card_id:
                return diy.save_card(body, card_id)
            return diy.save_card(body)
        except ValueError as exc:
            raise ApiError(400, "invalid_diy", str(exc))

    def _api_diy_delete(self, card_id):
        data = diy.delete_card(card_id)
        if data is None:
            raise ApiError(404, "diy_not_found", "DIY 卡不存在")
        return data

    def _api_diy_import(self, body):
        if not isinstance(body, dict) or not isinstance(body.get("data"), str):
            raise ApiError(400, "invalid_zip", "需要 base64 zip data")
        try:
            raw = base64.b64decode(body["data"], validate=True)
            return diy.import_zip(raw)
        except ValueError as exc:
            raise ApiError(400, "invalid_zip", str(exc))

    def _api_diy_templates(self, query):
        kind = (query.get("kind") or [""])[-1] or None
        try:
            items = diy.list_templates(kind)
        except ValueError as exc:
            raise ApiError(400, "invalid_template_kind", str(exc))
        return {"items": items, "total": len(items)}

    def _api_diy_template_save(self, template_id, body):
        if template_id and diy.get_template(template_id) is None:
            raise ApiError(404, "template_not_found", "预设不存在")
        try:
            data = diy.save_template(body, template_id)
        except ValueError as exc:
            raise ApiError(400, "invalid_template", str(exc))
        if data is None:
            raise ApiError(404, "template_not_found", "预设不存在")
        return data

    def _api_diy_template_delete(self, template_id):
        data = diy.delete_template(template_id)
        if data is None:
            raise ApiError(404, "template_not_found", "预设不存在")
        return data

    def _api_analysis_compute(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        deck_id = body.get("deckId")
        if not deck_id:
            raise ApiError(400, "missing_deck", "缺少 deckId")
        deck = decks.get_deck(deck_id)
        if deck is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        params = body.get("params") or {}
        try:
            result = None
            if os.environ.get("ANALYSIS_SYNC") != "1":
                # T23：默认走常驻子进程（大 n 不阻塞其他 API，可取消）；
                # 子进程不可用时回退同步路径，行为与旧版一致
                try:
                    result = _ANALYSIS_POOL.compute(deck, params)
                except analysis_pool.AnalysisCancelled:
                    raise ApiError(400, "analysis_cancelled", "计算已取消")
                except analysis_pool.AnalysisUnavailable as exc:
                    log_line("analysis pool unavailable, fallback to sync: %s" % exc)
            if result is None:
                result = analysis.compute(deck, params)
        except ApiError:
            raise
        except ValueError as exc:
            raise ApiError(400, "invalid_params", str(exc))
        except Exception as exc:
            log_line("analysis error deck=%s\n%s" % (deck_id, traceback.format_exc()))
            raise ApiError(400, "analysis_failed", "分析失败：%s" % exc)
        if not result.get("ok"):
            raise ApiError(400, result.get("code") or "invalid_params", result.get("message") or "参数不合法")
        analysis.save_state(deck_id, params)
        return result

    def _api_analysis_cancel(self, body):
        cancelled = _ANALYSIS_POOL.cancel()
        return {"ok": True, "cancelled": cancelled}

    def _api_analysis_get(self, deck_id):
        state = analysis.get_state(deck_id)
        return {"deckId": deck_id, "params": (state or {}).get("params"), "updatedAt": (state or {}).get("updatedAt")}

    def _api_analysis_delete(self, deck_id):
        return analysis.clear_state(deck_id)

    def _api_decks(self, query):
        return decks.list_decks(query)

    def _api_deck_create(self, body):
        try:
            return decks.create_deck(body)
        except ValueError as exc:
            raise ApiError(400, "invalid_deck", str(exc))

    def _api_deck_get(self, deck_id):
        data = decks.get_deck(deck_id)
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在: %s" % deck_id)
        return data

    def _api_deck_save(self, deck_id, body):
        try:
            data = decks.save_deck(deck_id, body)
        except ValueError as exc:
            raise ApiError(400, "invalid_deck", str(exc))
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        return data

    def _api_deck_patch(self, deck_id, body):
        try:
            data = decks.patch_cards(deck_id, body)
        except ValueError as exc:
            raise ApiError(400, "invalid_deck", str(exc))
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        return data

    def _api_deck_clone(self, deck_id):
        data = decks.clone_deck(deck_id)
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        return data

    def _api_deck_delete(self, deck_id):
        data = decks.soft_delete(deck_id)
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        return data

    def _api_deck_import(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        text = body.get("text") or body.get("content") or ""
        if not isinstance(text, str) or not text.strip():
            raise ApiError(400, "invalid_text", "请粘贴卡组代码或文本卡表")
        if len(text) > 200000:
            raise ApiError(413, "payload_too_large", "导入内容过长")
        try:
            result = decks.import_deck(text)
        except ValueError as exc:
            raise ApiError(400, "invalid_import", str(exc))
        if not result.get("ok"):
            return {"ok": False, "errors": result.get("errors") or []}
        return result

    def _api_deck_export(self, deck_id, query):
        fmt = (query.get("format") or ["code"])[-1]
        deck = decks.get_deck(deck_id)
        if deck is None:
            raise ApiError(404, "deck_not_found", "卡组不存在")
        if fmt == "image":
            data = deck_image.render(deck)
            name = (deck.get("name") or "deck") + "-" + datetime.now().strftime("%Y%m%d") + ".png"
            self._send_bytes(data, "image/png", filename=name)
            return None
        return decks.export_deck(deck_id, fmt)

    def _api_deck_pack_export(self, query):
        want_images = (query.get("images") or [""])[-1] in ("1", "true", "yes")
        data = packs.export_zip(include_images=want_images)
        filename = "kards-decks-%s.zip" % datetime.now().strftime("%Y%m%d")
        self._send_bytes(data, "application/zip", filename=filename)
        return None

    def _api_deck_pack_import(self, body):
        if not isinstance(body, dict) or not isinstance(body.get("data"), str):
            raise ApiError(400, "invalid_zip", "需要 base64 zip data")
        try:
            raw = base64.b64decode(body["data"], validate=True)
            return packs.import_zip(raw)
        except ValueError as exc:
            raise ApiError(400, "invalid_zip", str(exc))

    def _api_deck_trash(self, query):
        return decks.list_trash()

    def _api_deck_restore(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        deck_id = body.get("id")
        if not deck_id:
            raise ApiError(400, "invalid_id", "缺少卡组 id")
        data = decks.restore_deck(deck_id)
        if data is None:
            raise ApiError(404, "deck_not_found", "卡组不存在或不在回收站")
        return {"ok": True, "deck": data}

    def _api_hqs(self, query):
        nation = (query.get("nation") or [None])[-1]
        items = hqs.list_hqs(nation)
        default = hqs.default_hq(nation) if nation else None
        return {"items": items, "total": len(items), "limit": len(items), "offset": 0,
                "default": default}

    def _api_stats(self, query):
        meta = cards.meta()

        def count(sql):
            try:
                row = store.one(sql)
                return int(row["n"]) if row else 0
            except Exception:
                return 0

        return {
            "cards": meta["cards"],
            "relations": meta["relations"],
            "diyCards": count("SELECT COUNT(*) AS n FROM diy_cards WHERE deleted_at IS NULL"),
            "decks": count("SELECT COUNT(*) AS n FROM decks WHERE deleted_at IS NULL"),
            "boards": count("SELECT COUNT(*) AS n FROM boards WHERE deleted_at IS NULL"),
        }

    def _api_health(self, query):
        return {
            "ok": True,
            "app": APP,
            "port": self.server.server_address[1],
            "time": _now_iso(),
            "official": cards.official_health(),
            "userDb": store.health(),
        }

    def _api_meta(self, query):
        data = cards.meta()
        data["app"] = APP
        try:
            row = store.one("SELECT COUNT(*) AS n FROM diy_cards WHERE deleted_at IS NULL")
            data["diyCards"] = int(row["n"]) if row else 0
        except Exception:
            data["diyCards"] = 0
        return data

    def _api_settings_get(self, query):
        return {"settings": settings_mod.get_all()}

    def _api_settings_put(self, body):
        if not isinstance(body, dict):
            raise ApiError(400, "invalid_body", "需要 JSON 对象")
        if "settings" in body:
            payload = body["settings"]
            if not isinstance(payload, dict):
                raise ApiError(400, "invalid_settings", "settings 必须是对象")
        else:
            payload = body
        if not payload:
            raise ApiError(400, "empty_settings", "settings 不能为空")
        if len(payload) > 200:
            raise ApiError(400, "too_many_settings", "设置项过多（上限 200）")
        for key in payload:
            if not isinstance(key, str) or not key or len(key) > 100:
                raise ApiError(400, "invalid_key", "设置键非法")
        try:
            values = settings_mod.put(payload)
        except ValueError as exc:
            raise ApiError(400, "invalid_setting_value", str(exc))
        return {"ok": True, "settings": values}

    ROUTES = None

    @classmethod
    def routes(cls):
        if cls.ROUTES is None:
            cls.ROUTES = {
                ("GET", "/api/health"): lambda self, q, b: self._api_health(q),
                ("GET", "/api/meta"): lambda self, q, b: self._api_meta(q),
                ("GET", "/api/stats"): lambda self, q, b: self._api_stats(q),
                ("GET", "/api/cards"): lambda self, q, b: self._api_cards(q),
                ("GET", "/api/diy/cards"): lambda self, q, b: self._api_diy_cards(q),
                ("POST", "/api/diy/cards"): lambda self, q, b: self._api_diy_save(None, b),
                ("GET", "/api/diy/codes/next"): lambda self, q, b: {"code": diy.next_code()},
                ("GET", "/api/diy/nations"): lambda self, q, b: {"items": diy.nations()},
                ("GET", "/api/diy/keywords"): lambda self, q, b: {"items": diy.keywords()},
                ("POST", "/api/import/diy"): lambda self, q, b: self._api_diy_import(b),
                ("GET", "/api/diy/templates"): lambda self, q, b: self._api_diy_templates(q),
                ("POST", "/api/diy/templates"): lambda self, q, b: self._api_diy_template_save(None, b),
                ("POST", "/api/analysis/compute"): lambda self, q, b: self._api_analysis_compute(b),
                ("POST", "/api/analysis/cancel"): lambda self, q, b: self._api_analysis_cancel(b),
                ("GET", "/api/boards"): lambda self, q, b: self._api_boards(q),
                ("POST", "/api/boards"): lambda self, q, b: self._api_board_create(b),
                ("GET", "/api/decks"): lambda self, q, b: self._api_decks(q),
                ("POST", "/api/decks"): lambda self, q, b: self._api_deck_create(b),
                ("POST", "/api/decks/import"): lambda self, q, b: self._api_deck_import(b),
                ("GET", "/api/decks/trash"): lambda self, q, b: self._api_deck_trash(q),
                ("POST", "/api/decks/trash/restore"): lambda self, q, b: self._api_deck_restore(b),
                ("GET", "/api/export/decks"): lambda self, q, b: self._api_deck_pack_export(q),
                ("POST", "/api/import/decks"): lambda self, q, b: self._api_deck_pack_import(b),
                ("GET", "/api/hqs"): lambda self, q, b: self._api_hqs(q),
                ("GET", "/api/backups"): lambda self, q, b: maintenance.list_backups(),
                ("POST", "/api/backups"): lambda self, q, b: maintenance.create_backup(),
                ("POST", "/api/backups/restore"): lambda self, q, b: self._api_backup_restore(b),
                ("GET", "/api/trash"): lambda self, q, b: maintenance.list_trash(),
                ("POST", "/api/trash/restore"): lambda self, q, b: self._api_trash_restore(b),
                ("POST", "/api/trash/purge"): lambda self, q, b: self._api_trash_purge(b),
                ("GET", "/api/data/info"): lambda self, q, b: maintenance.data_info(),
                ("GET", "/api/settings"): lambda self, q, b: self._api_settings_get(q),
                ("PUT", "/api/settings"): lambda self, q, b: self._api_settings_put(b),
            }
        return cls.ROUTES

    def _dispatch(self):
        parsed = urllib.parse.urlparse(self.path)
        path = urllib.parse.unquote(parsed.path)
        query = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
        try:
            self._check_host()
            raw_body = b""
            if self.command in ("POST", "PUT", "PATCH"):
                # 先读完请求体：任何分支都消费掉，避免 keep-alive 反序列化错位
                raw_body = self._read_body()
            if path.startswith("/art/"):
                if self.command not in ("GET", "HEAD"):
                    raise ApiError(405, "method_not_allowed", "卡图裁切只支持 GET")
                card_id = urllib.parse.unquote(path[len("/art/"):])
                if card_id.endswith(".jpg"):
                    card_id = card_id[:-4]
                target = cards.art_crop(card_id)
                if target is None:
                    raise ApiError(404, "art_not_found", "卡图不存在")
                self._send_bytes(target.read_bytes(), "image/jpeg", extra={"Cache-Control": "public, max-age=86400"})
                return
            if path.startswith("/api/"):
                method = "GET" if self.command == "HEAD" else self.command
                if path == "/api/cards/random":
                    if method != "GET":
                        raise ApiError(405, "method_not_allowed", "随机卡只支持 GET")
                    count = (query.get("count") or ["24"])[-1]
                    self._send_json(cards.random_cards(count))
                    return
                if path.startswith("/api/cards/"):
                    if method != "GET":
                        raise ApiError(405, "method_not_allowed", "卡牌详情只支持 GET")
                    card_id = urllib.parse.unquote(path[len("/api/cards/"):])
                    if not card_id or "/" in card_id:
                        raise ApiError(404, "card_not_found", "卡牌不存在")
                    self._send_json(self._api_card_detail(card_id))
                    return
                if path == "/api/export/diy":
                    if method != "GET":
                        raise ApiError(405, "method_not_allowed", "DIY 导出只支持 GET")
                    self._send_bytes(diy.export_zip(), "application/zip", filename="kards-diy.zip")
                    return
                if path.startswith("/api/diy/templates/"):
                    template_id = urllib.parse.unquote(path[len("/api/diy/templates/"):])
                    if not template_id or "/" in template_id:
                        raise ApiError(404, "template_not_found", "预设不存在")
                    if method == "PUT":
                        self._send_json(self._api_diy_template_save(template_id, self._parse_json(raw_body))); return
                    if method == "DELETE":
                        self._send_json(self._api_diy_template_delete(template_id)); return
                    raise ApiError(405, "method_not_allowed", "预设只支持 PUT/DELETE")
                if path.startswith("/api/diy/cards/"):
                    rest = path[len("/api/diy/cards/"):]
                    parts = [x for x in rest.split("/") if x]
                    if len(parts) == 2 and parts[1] in ("versions", "revert"):
                        target = urllib.parse.unquote(parts[0])
                        if parts[1] == "versions":
                            if method != "GET":
                                raise ApiError(405, "method_not_allowed", "版本列表只支持 GET")
                            self._send_json(diy.list_versions(target)); return
                        if method != "POST":
                            raise ApiError(405, "method_not_allowed", "回滚只支持 POST")
                        body = self._parse_json(raw_body)
                        try:
                            version = int(body.get("version") or 0)
                        except (TypeError, ValueError):
                            raise ApiError(400, "invalid_body", "version 必须是整数")
                        data = diy.revert_version(target, version)
                        if data is None:
                            raise ApiError(404, "diy_not_found", "版本不存在")
                        self._send_json(data); return
                    card_id = urllib.parse.unquote(rest)
                    if not card_id or "/" in card_id:
                        raise ApiError(404, "diy_not_found", "DIY 卡不存在")
                    if method == "GET":
                        data = diy.get_card(card_id)
                        if data is None:
                            raise ApiError(404, "diy_not_found", "DIY 卡不存在")
                        self._send_json(data); return
                    if method == "PUT":
                        self._send_json(self._api_diy_save(card_id, self._parse_json(raw_body))); return
                    if method == "DELETE":
                        self._send_json(self._api_diy_delete(card_id)); return
                    raise ApiError(405, "method_not_allowed", "DIY 卡只支持 GET/PUT/DELETE")
                if path.startswith("/api/analysis/") and path not in ("/api/analysis/compute", "/api/analysis/cancel"):
                    rest = path[len("/api/analysis/"):]
                    parts = [x for x in rest.split("/") if x]
                    if len(parts) == 1:
                        deck_id = urllib.parse.unquote(parts[0])
                        if method == "GET":
                            self._send_json(self._api_analysis_get(deck_id))
                            return
                        if method == "DELETE":
                            self._send_json(self._api_analysis_delete(deck_id))
                            return
                        raise ApiError(405, "method_not_allowed", "分析状态只支持 GET/DELETE")
                    raise ApiError(404, "not_found", "接口不存在: %s %s" % (self.command, path))
                if path.startswith("/api/boards/"):
                    rest = path[len("/api/boards/"):]
                    parts = [part for part in rest.split("/") if part]
                    if len(parts) == 2 and parts[1] == "cards":
                        if method != "POST":
                            raise ApiError(405, "method_not_allowed", "加入卡片只支持 POST")
                        board_id = urllib.parse.unquote(parts[0])
                        self._send_json(self._api_board_add(board_id, self._parse_json(raw_body)))
                        return
                    if len(parts) == 1:
                        board_id = urllib.parse.unquote(parts[0])
                        if method == "GET":
                            data = boards.get_board(board_id)
                            if data is None:
                                raise ApiError(404, "board_not_found", "白板不存在")
                            self._send_json(data)
                            return
                        if method == "PUT":
                            self._send_json(self._api_board_save(board_id, self._parse_json(raw_body)))
                            return
                        if method == "DELETE":
                            data = boards.soft_delete(board_id)
                            if data is None:
                                raise ApiError(404, "board_not_found", "白板不存在")
                            self._send_json({"ok": True, "id": board_id})
                            return
                        raise ApiError(405, "method_not_allowed", "白板详情只支持 GET/PUT/DELETE")
                    if len(parts) == 2 and parts[1] == "assets":
                        board_id = urllib.parse.unquote(parts[0])
                        if method != "POST":
                            raise ApiError(405, "method_not_allowed", "上传素材只支持 POST")
                        self._send_json(self._api_board_asset_upload(board_id, self._parse_json(raw_body)))
                        return
                    if len(parts) == 3 and parts[1] == "assets":
                        board_id = urllib.parse.unquote(parts[0])
                        asset_id = urllib.parse.unquote(parts[2])
                        if method != "DELETE":
                            raise ApiError(405, "method_not_allowed", "删除素材只支持 DELETE")
                        self._send_json(self._api_board_asset_delete(board_id, asset_id))
                        return
                    raise ApiError(404, "not_found", "接口不存在: %s %s" % (self.command, path))
                if path.startswith("/api/decks/") and path not in ("/api/decks/import", "/api/decks/trash") and not path.startswith("/api/decks/trash/"):
                    rest = path[len("/api/decks/"):]
                    parts = [part for part in rest.split("/") if part]
                    deck_id = urllib.parse.unquote(parts[0]) if parts else ""
                    if len(parts) == 1 and deck_id:
                        if method == "GET":
                            self._send_json(self._api_deck_get(deck_id)); return
                        if method == "PUT":
                            self._send_json(self._api_deck_save(deck_id, self._parse_json(raw_body))); return
                        if method == "DELETE":
                            self._send_json(self._api_deck_delete(deck_id)); return
                        raise ApiError(405, "method_not_allowed", "卡组只支持 GET/PUT/DELETE")
                    if len(parts) == 2:
                        sub = parts[1]
                        if sub == "clone" and method == "POST":
                            self._send_json(self._api_deck_clone(deck_id)); return
                        if sub == "purge" and method == "DELETE":
                            data = decks.purge_deck(deck_id)
                            if data is None:
                                raise ApiError(404, "deck_not_found", "卡组不存在")
                            self._send_json(data); return
                        if sub == "cards" and method == "PATCH":
                            self._send_json(self._api_deck_patch(deck_id, self._parse_json(raw_body))); return
                        if sub == "export" and method == "GET":
                            payload = self._api_deck_export(deck_id, query)
                            if payload is not None:
                                self._send_json(payload)
                            return
                    raise ApiError(404, "not_found", "接口不存在: %s %s" % (self.command, path))
                routes = self.routes()
                handler = routes.get((method, path))
                if handler is None:
                    allowed = sorted({m for (m, p) in routes if p == path})
                    if allowed:
                        err = ApiError(405, "method_not_allowed", "方法不允许: " + self.command)
                        err.allow = ", ".join(allowed + ["HEAD"])
                        raise err
                    raise ApiError(404, "not_found", "接口不存在: %s %s" % (self.command, path))
                body = self._parse_json(raw_body) if self.command in ("POST", "PUT", "PATCH") else None
                payload = handler(self, query, body)
                # 二进制响应（zip/图片）由 handler 自己写回，返回 None 时不要再补一个 JSON
                if payload is not None:
                    self._send_json(payload)
                return
            if self.command not in ("GET", "HEAD"):
                raise ApiError(405, "method_not_allowed", "静态资源只支持 GET/HEAD")
            self._serve_static(path)
        except ApiError as exc:
            self.close_connection = True
            headers = {}
            allow = getattr(exc, "allow", None)
            if allow:
                headers["Allow"] = allow
            self._send_error_json(exc.status, exc.code, exc.message, exc.detail, headers or None)
        except Exception:  # pragma: no cover - 兜底
            self.close_connection = True
            log_line("500 %s %s\n%s" % (self.command, path, traceback.format_exc()))
            self._send_error_json(500, "internal_error", "服务内部错误")

    def do_GET(self):
        self._dispatch()

    def do_HEAD(self):
        self._dispatch()

    def do_POST(self):
        self._dispatch()

    def do_PUT(self):
        self._dispatch()

    def do_PATCH(self):
        self._dispatch()

    def do_DELETE(self):
        self._dispatch()

    def do_OPTIONS(self):
        self._send_error_json(405, "method_not_allowed", "不支持 OPTIONS", None, {"Allow": "GET, HEAD, POST, PUT, PATCH, DELETE"})

    def do_TRACE(self):
        self._send_error_json(405, "method_not_allowed", "不支持 TRACE", None, {"Allow": "GET, HEAD, POST, PUT, PATCH, DELETE"})


class KardsHTTPServer(ThreadingHTTPServer):
    """单实例：Windows 下 SO_REUSEADDR 会允许重复绑定同一端口，必须显式关闭。"""
    allow_reuse_address = False
    daemon_threads = True
    request_queue_size = 64


def create_server(port):
    return KardsHTTPServer(("127.0.0.1", port), Handler)


def _write_runtime(port):
    loc.RUNTIME_JSON.parent.mkdir(parents=True, exist_ok=True)
    loc.RUNTIME_JSON.write_text(
        json.dumps({"pid": os.getpid(), "port": port, "started_at": _now_iso()}, ensure_ascii=False),
        encoding="utf-8",
    )


def _clear_runtime():
    try:
        if loc.RUNTIME_JSON.exists():
            loc.RUNTIME_JSON.unlink()
    except OSError:
        pass


def main(argv=None):
    parser = argparse.ArgumentParser(description="卡兹大陆 本地服务")
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument("--port-tries", type=int, default=PORT_TRIES)
    args = parser.parse_args(argv)

    loc.ensure_dirs()
    store.init()

    httpd = None
    error = None
    for port in range(args.port, args.port + max(1, args.port_tries)):
        try:
            httpd = create_server(port)
            break
        except OSError as exc:
            error = exc
            continue
    if httpd is None:
        message = "端口 %d–%d 全部占用：%s" % (args.port, args.port + args.port_tries - 1, error)
        print(message)
        log_line(message)
        return 2

    port = httpd.server_address[1]
    _write_runtime(port)
    atexit.register(_clear_runtime)
    print("卡兹大陆 本地服务: http://127.0.0.1:%d  (Ctrl+C 退出)" % port, flush=True)
    log_line("start port=%d pid=%d" % (port, os.getpid()))
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.server_close()
        _clear_runtime()
    return 0


if __name__ == "__main__":
    sys.exit(main())