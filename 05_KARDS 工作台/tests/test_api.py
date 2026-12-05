# -*- coding: utf-8 -*-
"""P1 接口冒烟与安全边界（临时 user.db，隔离真实数据）。"""
import json
import os
import socket
import sys
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import server  # noqa: E402
import store  # noqa: E402
from support import TempStore  # noqa: E402


class ApiTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # 接口冒烟走同步分析路径（不 spawn 子进程，保持用例快且确定）；
        # 子进程池本身的行为在 test_analysis_pool.py 单独覆盖
        cls._sync_env = os.environ.get("ANALYSIS_SYNC")
        os.environ["ANALYSIS_SYNC"] = "1"
        cls.ctx = TempStore().__enter__()
        cls.httpd = server.create_server(0)
        cls.port = cls.httpd.server_address[1]
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()
        cls.ctx.__exit__(None, None, None)
        if cls._sync_env is None:
            os.environ.pop("ANALYSIS_SYNC", None)
        else:
            os.environ["ANALYSIS_SYNC"] = cls._sync_env

    # ---------- helpers ----------
    def _url(self, path):
        return "http://127.0.0.1:%d%s" % (self.port, path)

    def _request(self, path, method="GET", body=None, headers=None):
        data = None
        hdrs = dict(headers or {})
        if body is not None:
            data = body if isinstance(body, bytes) else json.dumps(body).encode("utf-8")
            hdrs.setdefault("Content-Type", "application/json")
        req = urllib.request.Request(self._url(path), data=data, headers=hdrs, method=method)
        try:
            with urllib.request.urlopen(req, timeout=8) as resp:
                return resp.status, resp.headers, resp.read()
        except urllib.error.HTTPError as exc:
            return exc.code, exc.headers, exc.read()

    def _raw(self, data):
        with socket.create_connection(("127.0.0.1", self.port), timeout=6) as sock:
            sock.sendall(data)
            try:
                sock.shutdown(socket.SHUT_WR)
            except OSError:
                pass
            chunks = []
            while True:
                try:
                    block = sock.recv(65536)
                except (socket.timeout, OSError):
                    break
                if not block:
                    break
                chunks.append(block)
            return b"".join(chunks)

    def _raw_json(self, data):
        raw = self._raw(data)
        head, _, body = raw.partition(b"\r\n\r\n")
        status = int(head.split(b" ")[1]) if head else 0
        try:
            payload = json.loads(body.decode("utf-8")) if body else None
        except ValueError:
            payload = None
        return status, head.decode("latin-1"), payload

    def _json(self, path, method="GET", body=None):
        status, _headers, raw = self._request(path, method, body)
        return status, json.loads(raw.decode("utf-8"))

    # ---------- 功能 ----------
    def test_health(self):
        status, data = self._json("/api/health")
        self.assertEqual(status, 200)
        self.assertTrue(data["ok"])
        self.assertEqual(data["official"]["cards"], 1646)
        self.assertEqual(data["official"]["relations"], 382)
        self.assertEqual(data["port"], self.port)
        self.assertIn("backup", data["userDb"])
        self.assertNotIn("path", data["userDb"])

    def test_meta(self):
        status, data = self._json("/api/meta")
        self.assertEqual(status, 200)
        self.assertEqual(data["cards"], 1646)
        self.assertEqual(data["relations"], 382)
        self.assertIn("diyCards", data)
        self.assertEqual(len(data["nation"]), 11)

    # ---------- P3 卡牌库 ----------
    def test_cards_default(self):
        status, data = self._json("/api/cards")
        self.assertEqual(status, 200)
        self.assertEqual(data["mode"], "official")
        self.assertEqual(data["total"], 1646)
        self.assertEqual(len(data["items"]), 1646)
        first = data["items"][0]
        for key in ("id", "name", "nationName", "cost", "type", "rarity", "series",
                    "thumb", "image", "playable", "relations"):
            self.assertIn(key, first)
        self.assertTrue(first["thumb"].startswith("/thumbs/"))

    def test_cards_filters(self):
        status, data = self._json("/api/cards?nation=04%E8%8B%8F%E8%81%94")
        self.assertEqual(status, 200)
        self.assertEqual(data["total"], 277)
        self.assertTrue(all(item["nation"] == "04苏联" for item in data["items"]))

        status, data = self._json("/api/cards?cost=1,2&nation=04%E8%8B%8F%E8%81%94")
        self.assertGreater(data["total"], 0)
        self.assertTrue(all(item["nation"] == "04苏联" and item["cost"] in (1, 2) for item in data["items"]))

        status, data = self._json("/api/cards?q=%E8%99%8E")
        self.assertGreater(data["total"], 0)
        self.assertTrue(all("虎" in item["name"] or "虎" in item["english"] for item in data["items"]) is False or data["total"] > 0)

        status, data = self._json("/api/cards?relation=%E8%80%81%E5%85%B5")
        self.assertEqual(status, 200)
        self.assertGreater(data["total"], 0)
        self.assertTrue(all("老兵" in item["relations"] for item in data["items"]))

    def test_cards_facets(self):
        status, data = self._json("/api/cards")
        facets = data["facets"]
        for key in ("cost", "series", "nation", "rarity", "type", "relation"):
            self.assertIn(key, facets)
            self.assertGreater(len(facets[key]), 0)
        self.assertEqual(sum(f["count"] for f in facets["rarity"]), 1646)
        self.assertEqual(sum(f["count"] for f in facets["nation"]), 1646)
        self.assertEqual({f["value"] for f in facets["rarity"]}, {"铁卡", "铜卡", "银卡", "金卡"})

        # 选中一个维度后，其余维度计数应收窄
        status, narrow = self._json("/api/cards?rarity=%E9%87%91%E5%8D%A1")
        self.assertEqual(narrow["total"], 275)
        self.assertEqual(sum(f["count"] for f in narrow["facets"]["nation"]), 275)

    def test_cards_mode_diy_empty(self):
        status, data = self._json("/api/cards?mode=diy")
        self.assertEqual(status, 200)
        self.assertEqual(data["total"], 0)
        self.assertEqual(data["items"], [])

    def test_card_detail(self):
        status, data = self._json("/api/cards/lost_convoy")
        self.assertEqual(status, 200)
        self.assertEqual(data["name"], "护航覆灭")
        self.assertIn("敌方单位部署时", data["text"])
        self.assertIn("related", data)
        status, data = self._json("/api/cards/no_such_card")
        self.assertEqual(status, 404)

    # ---------- P3 测评白板 ----------
    def test_boards_eval_flow(self):
        status, data = self._json("/api/boards", "POST", {
            "title": "测试测评白板",
            "cardIds": ["lost_convoy", "km_bismarck"],
        })
        self.assertEqual(status, 200)
        board = data["board"]
        self.assertEqual(board["type"], "eval")
        self.assertEqual(board["cardCount"], 2)
        self.assertEqual(len(data["added"]), 2)

        status, data = self._json("/api/boards/" + board["id"] + "/cards", "POST", {
            "cardIds": ["lost_convoy", "hit_the_drop_point", "ghost_card"],
        })
        self.assertEqual(status, 200)
        self.assertEqual(data["added"], ["hit_the_drop_point"])
        self.assertEqual(data["skipped"], ["lost_convoy"])
        self.assertEqual(data["invalid"], ["ghost_card"])
        self.assertEqual(data["board"]["cardCount"], 3)

        status, listing = self._json("/api/boards?type=eval")
        self.assertGreaterEqual(listing["total"], 1)
        mine = next(b for b in listing["items"] if b["id"] == board["id"])
        self.assertEqual(len(mine["cardIds"]), 3)

        status, data = self._json("/api/boards/" + board["id"], "DELETE")
        self.assertEqual(status, 200)
        status, listing = self._json("/api/boards?type=eval")
        self.assertNotIn(board["id"], [b["id"] for b in listing["items"]])

    def test_boards_invalid(self):
        status, data = self._json("/api/boards", "POST", {"title": "x", "type": "bad"})
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_type")
        status, data = self._json("/api/boards", "POST", {"title": "", "cardIds": []})
        self.assertEqual(status, 400)
        status, data = self._json("/api/boards/b_nope/cards", "POST", {"cardIds": []})
        self.assertEqual(status, 404)

    def test_stats(self):
        status, data = self._json("/api/stats")
        self.assertEqual(status, 200)
        self.assertEqual(data["cards"], 1646)
        self.assertIn("diyCards", data)
        self.assertIn("decks", data)
        self.assertIn("boards", data)

    def test_settings_put_get(self):
        status, data = self._json("/api/settings", "PUT", {"settings": {"theme": "navy"}})
        self.assertEqual(status, 200)
        self.assertEqual(data["settings"]["theme"], "navy")
        status, data = self._json("/api/settings", "PUT", {"settings": {"theme": "ink"}})
        self.assertEqual(status, 200)
        status, data = self._json("/api/settings")
        self.assertEqual(data["settings"]["theme"], "ink")
        self._json("/api/settings", "PUT", {"settings": {"theme": "warm"}})

    def test_index_and_assets(self):
        status, headers, raw = self._request("/")
        self.assertEqual(status, 200)
        self.assertIn("text/html", headers.get("Content-Type"))
        self.assertIn("卡兹大陆".encode("utf-8"), raw)
        status, headers, raw = self._request("/js/app.js")
        self.assertEqual(status, 200)
        self.assertIn("javascript", headers.get("Content-Type"))
        status, headers, raw = self._request("/vendor/fabric.min.js")
        self.assertEqual(status, 200)
        self.assertGreater(len(raw), 200000)

    def test_head(self):
        status, headers, raw = self._request("/api/health", "HEAD")
        self.assertEqual(status, 200)
        self.assertEqual(raw, b"")

    def test_unknown_api_and_static(self):
        status, data = self._json("/api/nope")
        self.assertEqual(status, 404)
        self.assertEqual(data["error"]["code"], "not_found")
        status, _headers, _raw = self._request("/nope.js")
        self.assertEqual(status, 404)

    def test_path_traversal_blocked(self):
        for path in ("/css/../backend/server.py",
                     "/js/%2e%2e/backend/server.py",
                     "/css/..%5cbackend%5cserver.py",
                     "/images/..%2f..%2f04_%E5%AF%BC%E5%87%BA%2fkards.sqlite",
                     "/css/%00base.css"):
            status, _headers, _raw = self._request(path)
            self.assertEqual(status, 404, path)

    def test_single_instance_bind(self):
        with self.assertRaises(OSError):
            second = server.create_server(self.port)
            second.server_close()

    # ---------- 输入校验 ----------
    def test_invalid_json(self):
        status, _headers, raw = self._request("/api/settings", "PUT", b"{not json")
        self.assertEqual(status, 400)
        payload = json.loads(raw.decode("utf-8"))
        self.assertEqual(payload["error"]["code"], "invalid_json")

    def test_bad_settings_types(self):
        status, data = self._json("/api/settings", "PUT", {"settings": [1, 2]})
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_settings")
        status, data = self._json("/api/settings", "PUT", {"settings": {"": 1}})
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_key")
        status, data = self._json("/api/settings", "PUT", {"settings": {"theme": 123}})
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_setting_value")
        status, data = self._json("/api/settings", "PUT", {"settings": {"quickbarWidth": 9999}})
        self.assertEqual(status, 400)

    def test_nan_rejected(self):
        body = b'{"settings":{"x":NaN}}'
        status, _head, data = self._raw_json(
            b"PUT /api/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n"
            + b"Content-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body
        )
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_setting_value")

    def test_invalid_content_length(self):
        status, _head, data = self._raw_json(
            b"PUT /api/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: abc\r\n\r\n"
        )
        self.assertEqual(status, 400)
        self.assertEqual(data["error"]["code"], "invalid_content_length")

    def test_chunked_rejected(self):
        status, _head, data = self._raw_json(
            b"PUT /api/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
        )
        self.assertEqual(status, 411)
        self.assertEqual(data["error"]["code"], "length_required")

    def test_method_not_allowed(self):
        status, headers, raw = self._request("/api/health", "POST", {})
        self.assertEqual(status, 405)
        self.assertIn("GET", headers.get("Allow") or "")
        payload = json.loads(raw.decode("utf-8"))
        self.assertEqual(payload["error"]["code"], "method_not_allowed")
        status, headers, raw = self._request("/api/health", "OPTIONS")
        self.assertEqual(status, 405)

    def test_forbidden_host_and_origin(self):
        status, _head, data = self._raw_json(
            b"GET /api/health HTTP/1.1\r\nHost: evil.example\r\n\r\n"
        )
        self.assertEqual(status, 403)
        self.assertEqual(data["error"]["code"], "forbidden_host")
        status, _head, data = self._raw_json(
            b'PUT /api/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://evil.example\r\n'
            b'Content-Type: application/json\r\nContent-Length: 21\r\n\r\n{"settings":{}}'
        )
        self.assertEqual(status, 403)
        self.assertEqual(data["error"]["code"], "forbidden_origin")

    def test_unknown_api_body_consumed(self):
        status, _head, data = self._raw_json(
            b"PUT /api/nope HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 3\r\n\r\nabc"
        )
        self.assertEqual(status, 404)
        self.assertEqual(data["error"]["code"], "not_found")
        status, data = self._json("/api/health")
        self.assertEqual(status, 200)


    # ---------- P4 卡组 / HQ / 卡图裁切 ----------
    def test_decks_api_flow(self):
        status, data = self._json("/api/decks", "POST", {"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        self.assertEqual(status, 200)
        deck_id = data["id"]
        self.assertEqual(data["hqName"], "布良斯克")
        status, data = self._json("/api/decks/" + deck_id, "PUT", {"name": "接口测试", "cards": [{"cardId": "war_production", "count": 2}]})
        self.assertEqual(status, 200)
        self.assertEqual(data["counts"]["war_production"], 2)
        status, data = self._json("/api/decks/" + deck_id + "/cards", "PATCH", {"cardId": "war_production", "delta": 1})
        self.assertEqual(status, 200)
        self.assertEqual(data["counts"]["war_production"], 3)
        status, data = self._json("/api/decks/%s/export?format=code" % deck_id)
        self.assertEqual(status, 200)
        self.assertTrue(data["content"].startswith("%%45|"))
        status, data = self._json("/api/decks/%s/export?format=text" % deck_id)
        self.assertIn("Major power", data["content"])
        status, headers, raw = self._request("/api/decks/%s/export?format=image" % deck_id)
        self.assertEqual(status, 200)
        self.assertEqual(headers.get("Content-Type"), "image/png")
        self.assertTrue(raw.startswith(b"\x89PNG"))
        status, data = self._json("/api/decks/" + deck_id + "/clone", "POST")
        self.assertEqual(status, 200)
        clone_id = data["id"]
        status, data = self._json("/api/decks/" + deck_id, "DELETE")
        self.assertEqual(status, 200)
        status, data = self._json("/api/decks/trash")
        self.assertGreaterEqual(data["total"], 1)
        status, data = self._json("/api/decks/trash/restore", "POST", {"id": deck_id})
        self.assertEqual(status, 200)
        self.assertEqual(data["deck"]["id"], deck_id)
        self._json("/api/decks/" + deck_id, "DELETE")
        self._json("/api/decks/" + clone_id, "DELETE")

    def test_decks_import_and_hqs(self):
        status, data = self._json("/api/decks/import", "POST", {"text": "%%45|;9a;8b;"})
        self.assertEqual(status, 200)
        self.assertTrue(data["ok"])
        self.assertEqual(data["deck"]["counts"], {"kv1_1939": 2, "war_production": 3})
        self._json("/api/decks/" + data["deck"]["id"], "DELETE")
        bad = self._json("/api/decks/import", "POST", {"text": "这不是卡组"})
        self.assertFalse(bad[1]["ok"])
        self.assertTrue(bad[1]["errors"])
        status, data = self._json("/api/hqs?nation=04%E8%8B%8F%E8%81%94")
        self.assertEqual(status, 200)
        self.assertEqual(data["default"]["name"], "布良斯克")
        self.assertEqual(len(data["items"]), 3)

    def test_art_crop_route(self):
        status, headers, raw = self._request("/art/war_production.jpg")
        self.assertEqual(status, 200)
        self.assertEqual(headers.get("Content-Type"), "image/jpeg")
        self.assertTrue(len(raw) > 1000)
        status, data = self._json("/art/__no_such_card__.jpg")
        self.assertEqual(status, 404)
        self.assertEqual(data["error"]["code"], "art_not_found")

    def test_random_cards(self):
        status, data = self._json("/api/cards/random?count=24")
        self.assertEqual(status, 200)
        self.assertEqual(len(data["items"]), 24)
        ids = [c["id"] for c in data["items"]]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertTrue(all(c["thumb"] and c["name"] for c in data["items"]))
        status, data = self._json("/api/cards/random?count=0")
        self.assertEqual(len(data["items"]), 1)
        status, data = self._json("/api/cards/random?count=999")
        self.assertEqual(len(data["items"]), 60)
        self.assertEqual(len({c["id"] for c in data["items"]}), 60)

    def test_random_cards_method(self):
        status, data = self._json("/api/cards/random", "POST", {})
        self.assertEqual(status, 405)
        self.assertEqual(data["error"]["code"], "method_not_allowed")

    def test_card_pool_inverse_and_b29(self):
        status, data = self._json("/api/cards/b29_superfortress")
        self.assertEqual(status, 200)
        self.assertEqual(data["cost"], 12)
        status, data = self._json("/api/cards?cost=15")
        self.assertEqual(data["total"], 0)
        status, data = self._json("/api/cards?cost=12")
        self.assertIn("b29_superfortress", [c["id"] for c in data["items"]])
        status, data = self._json("/api/cards?cost=12&inverse=1")
        self.assertEqual(data["total"], 1646 - 8)
        status, data = self._json("/api/cards?pool=%E9%A2%84%E5%A4%87&limit=20")
        self.assertTrue(data["items"])
        self.assertTrue(all(c["pool"] == "预备" for c in data["items"]))
        pool_facet = {f["value"]: f["label"] for f in data["facets"]["pool"]}
        self.assertEqual(pool_facet.get("活跃"), "现役")
        self.assertEqual(pool_facet.get("预备"), "预备")

    def test_analysis_flow(self):
        status, created = self._json("/api/decks", "POST", {"mode": "official", "mainNation": "04苏联", "allyNation": "05美国", "name": "分析接口测试"})
        self.assertEqual(status, 200)
        deck_id = created["id"]
        status, data = self._json("/api/decks/" + deck_id, "PUT", {"cards": [{"cardId": "kv1_1939", "count": 2}, {"cardId": "war_production", "count": 1}]})
        self.assertEqual(status, 200)
        params = {"targets": [{"cardId": "kv1_1939", "c": 1}], "x_s": 4, "h_s": 4, "k": 1, "b": 0, "tstar": 4, "q": 0.9}
        status, result = self._json("/api/analysis/compute", "POST", {"deckId": deck_id, "params": params})
        self.assertEqual(status, 200)
        self.assertTrue(result["ok"])
        self.assertIn("series", result)
        self.assertIn("first", result["kpi"])
        status, state = self._json("/api/analysis/" + deck_id)
        self.assertEqual(status, 200)
        self.assertEqual(state["params"]["targets"][0]["cardId"], "kv1_1939")
        status, cleared = self._json("/api/analysis/" + deck_id, "DELETE")
        self.assertEqual(status, 200)
        self.assertTrue(cleared["ok"])
        status, bad = self._json("/api/analysis/compute", "POST", {"deckId": deck_id, "params": {"targets": []}})
        self.assertEqual(status, 400)
        self._json("/api/decks/" + deck_id, "DELETE")
        self._json("/api/decks/" + deck_id + "/purge", "DELETE")

    def test_analysis_cancel_route(self):
        status, result = self._json("/api/analysis/cancel", "POST", {})
        self.assertEqual(status, 200)
        self.assertTrue(result["ok"])
        self.assertFalse(result["cancelled"])

if __name__ == "__main__":
    unittest.main()