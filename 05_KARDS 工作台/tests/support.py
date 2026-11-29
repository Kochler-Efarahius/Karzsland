# -*- coding: utf-8 -*-
"""测试隔离：把 user.db / backups 指到临时目录，避免污染真实数据。"""
import shutil
import sys
import tempfile
from pathlib import Path

BACKEND = Path(__file__).resolve().parents[1] / "backend"
if str(BACKEND) not in sys.path:
    sys.path.insert(0, str(BACKEND))

import locations as loc  # noqa: E402
import store  # noqa: E402


class TempStore:
    def __enter__(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="kz-test-"))
        self._saved = {
            "USER_DB": loc.USER_DB,
            "BACKUPS": loc.BACKUPS,
            "CACHE_ART": loc.CACHE_ART,
            "USER_IMAGES": loc.USER_IMAGES,
            "EXPORTS_USER": loc.EXPORTS_USER,
            "DATA": loc.DATA,
            "SERVER_LOG": loc.SERVER_LOG,
            "RUNTIME_JSON": loc.RUNTIME_JSON,
        }
        loc.DATA = self.tmp
        loc.USER_DB = self.tmp / "user.db"
        loc.BACKUPS = self.tmp / "backups"
        loc.CACHE_ART = self.tmp / "cache" / "art"
        loc.USER_IMAGES = self.tmp / "user-images"
        loc.EXPORTS_USER = self.tmp / "exports"
        loc.SERVER_LOG = self.tmp / "server.log"
        loc.RUNTIME_JSON = self.tmp / "runtime.json"
        store._initialized = False
        store.init()
        return self

    def __exit__(self, exc_type, exc, tb):
        for key, value in self._saved.items():
            setattr(loc, key, value)
        store._initialized = False
        shutil.rmtree(self.tmp, ignore_errors=True)
