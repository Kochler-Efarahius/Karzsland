# -*- coding: utf-8 -*-
"""analysis_pool —— 分析引擎常驻子进程（T23：GIL 隔离 + 可取消）。

大 n 计算是纯 Python 单线程（分钟级），与 HTTP 服务同进程时会借住 GIL
拖慢全部 API。本模块把 compute 放进常驻单工作子进程：
  - 主进程在等待期间照常响应其他请求；
  - cancel() 终止在途任务（terminate + 换代），下一个任务自动重建 worker；
  - worker 崩溃 / 环境不支持时抛 AnalysisUnavailable，调用方回退同步路径；
  - 环境变量 ANALYSIS_SYNC=1 时由调用方直接走同步路径，不实例化本模块。

单飞行语义：同一时刻只有一个 compute 在途（与前端 260ms 防抖单槽一致），
第二个 compute 会排队等待；取消只作用于在途任务。
"""
import multiprocessing
import os
import queue
import sys
import threading


class AnalysisCancelled(Exception):
    """任务被 cancel() 终止。"""


class AnalysisJobError(Exception):
    """worker 内 compute 抛出异常（原文随异常携带）。"""


class AnalysisUnavailable(Exception):
    """子进程不可用（spawn 失败/意外死亡），调用方应回退同步。"""


def _worker_loop(job_q, out_q):
    """worker 主循环：spawn 子进程入口，只依赖 analysis 模块，不碰数据库。"""
    here = os.path.dirname(os.path.abspath(__file__))
    if here not in sys.path:
        sys.path.insert(0, here)
    import analysis

    while True:
        job = job_q.get()
        if job is None:
            break
        try:
            _, deck, params = job
            out_q.put(("ok", analysis.compute(deck, params)))
        except ValueError as exc:
            # 参数类错误单独回传，主进程映射为 invalid_params（与同步路径同码）
            out_q.put(("value_error", str(exc)))
        except Exception as exc:  # noqa: BLE001 - 错误原文回传主进程
            out_q.put(("err", str(exc)))


class AnalysisWorker:
    """常驻单工作子进程；compute 单飞行，cancel 终止在途任务。"""

    def __init__(self):
        self._ctl = threading.Lock()
        self._flight = threading.Lock()
        self._ctx = multiprocessing.get_context("spawn")
        self._proc = None
        self._job_q = None
        self._out_q = None
        self._busy = False
        self._gen = 0
        self._cancel = threading.Event()

    # ---- 内部 ----
    def _ensure_locked(self):
        if self._proc is not None and self._proc.is_alive():
            return
        self._job_q = self._ctx.Queue()
        self._out_q = self._ctx.Queue()
        self._proc = self._ctx.Process(
            target=_worker_loop, args=(self._job_q, self._out_q), daemon=True)
        self._proc.start()

    def _reset_locked(self):
        self._proc = None
        self._job_q = None
        self._out_q = None
        self._busy = False
        self._gen += 1

    # ---- 对外 ----
    def compute(self, deck, params):
        """在子进程里跑 analysis.compute；被取消抛 AnalysisCancelled。"""
        with self._flight:
            with self._ctl:
                self._cancel.clear()
                self._busy = True
                gen = self._gen
                try:
                    # _ensure 也在 try 内：spawn 失败映射为 Unavailable，调用方回退同步
                    self._ensure_locked()
                    self._job_q.put(("compute", deck, params))
                except Exception as exc:
                    self._reset_locked()
                    raise AnalysisUnavailable(str(exc))
            try:
                while True:
                    if self._cancel.is_set() or gen != self._gen:
                        raise AnalysisCancelled()
                    try:
                        kind, payload = self._out_q.get(timeout=0.5)
                    except queue.Empty:
                        continue
                    if kind == "ok":
                        return payload
                    if kind == "value_error":
                        raise ValueError(payload)
                    raise AnalysisJobError(payload)
            except (EOFError, OSError):
                # worker 意外死亡：若是刚被取消，按取消处理；否则回退同步
                with self._ctl:
                    cancelled = self._cancel.is_set() or gen != self._gen
                    self._reset_locked()
                if cancelled:
                    raise AnalysisCancelled()
                raise AnalysisUnavailable("analysis worker died")
            finally:
                with self._ctl:
                    self._busy = False

    def cancel(self):
        """终止在途任务。返回是否有任务被终止。"""
        with self._ctl:
            if not self._busy:
                return False
            self._cancel.set()
            if self._proc is not None and self._proc.is_alive():
                self._proc.terminate()
                self._proc.join(timeout=2)
                if self._proc.is_alive():
                    self._proc.kill()
            self._reset_locked()
            return True
