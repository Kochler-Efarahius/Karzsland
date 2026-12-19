"""Windows P0，先执行 perf_build.py。所有测量子进程都使用新建的隔离用户目录。"""
import argparse
import ctypes as c
from ctypes import wintypes
import json
import math
import os
from pathlib import Path
import sqlite3
import statistics as st
import subprocess
import tempfile
import time
from threading import Thread, Timer

ROOT = Path(__file__).resolve().parents[2]
EXE = ROOT / "target/perf-probe/build/release/karzsland.exe"
BASE = ROOT / "local/userdata/dev"
BASE.mkdir(parents=True, exist_ok=True)
RUN = Path(tempfile.mkdtemp(dir=BASE, prefix="P0-"))
print(RUN, flush=True)
MIB = 1024 ** 2


class Memory(c.Structure):
    _fields_ = [("size", c.c_ulong), ("faults", c.c_ulong)] + [
        (name, c.c_size_t) for name in
        "peak_ws ws peak_pp pp peak_np np page peak_page private".split()]


def memory(proc):
    m = Memory()
    m.size = c.sizeof(m)
    if not c.windll.psapi.GetProcessMemoryInfo(c.c_void_p(int(proc._handle)), c.byref(m), m.size):
        raise c.WinError()
    return [round(n / MIB, 2) for n in [m.private, m.ws, m.peak_ws, m.peak_page]]


def cpu_ms(proc):
    times = [c.c_ulonglong() for _ in range(4)]
    if not c.windll.kernel32.GetProcessTimes(c.c_void_p(int(proc._handle)),
                                            *[c.byref(t) for t in times]):
        raise c.WinError()
    return (times[2].value + times[3].value) / 10000


def close_test_window(proc):
    @c.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def visit(hwnd, param):
        pid = wintypes.DWORD()
        win = wintypes.HWND(hwnd)
        c.windll.user32.GetWindowThreadProcessId(win, c.byref(pid))
        if pid.value == proc.pid and c.windll.user32.IsWindowVisible(win):
            c.windll.user32.PostMessageW(win, 0x10, 0, 0)
            return False
        return True
    c.windll.user32.EnumWindows(visit, 0)


def seed(db):
    cards = [json.loads(t) for t in (ROOT / "data/official/cards.jsonl")
             .read_text(encoding="utf8").splitlines()]
    ids = [r["id"] for r in cards if r["playable"] and r["nation"].endswith("德国")]
    assert len(ids) >= 94
    date = "2026-12-17T00:00:00Z"
    with sqlite3.connect(db) as con:
        for i in range(56):
            con.execute("""INSERT INTO decks
              (id,name,mode,main_nation,ally_nation,cards_json,cover_card_id,created_at,updated_at)
              VALUES(?,?,?,?,?,?,?,?,?)""",
                        (f"d{i}", f"基准 {i:02}", "normal", "德国", "日本",
                         json.dumps(dict.fromkeys(ids[i:i+39], 1)), ids[i], date, date))
        objects = [dict(kind="card", card_id=ids[i], size=dict(w=120, h=168),
                        pos=dict(x=i % 6 * 130, y=i // 6 * 180), rotation=i % 3 * 5)
                   for i in range(18)]
        con.execute("""INSERT INTO boards(id,title,data_json,created_at,updated_at)
                       VALUES(?,?,?,?,?)""",
                    ("b1", "基准", json.dumps(dict(version=1, objects=objects)), date, date))


def frame_budget(dt, stages):
    """dt 和阶段用时均为 ms。按后一个提交帧归类，间隔还包含事件循环等待。"""
    late = [i for i, ms in enumerate(dt) if ms > 1000 / 144]
    result = {"over_budget": len(late), "intervals": len(dt)}
    if stages and late:
        assert len(stages) == len(dt)
        result["late_segments"] = [
            round(st.mean(col), 3) for col in zip(*(stages[i] for i in late))]
    return result


def measure(label, user, page="home", frames=1, *, exe=None):
    exe = exe or EXE  # 调用时读全局，main 里 --exe 重指后才生效（默认值在 def 时已绑定）。
    user.mkdir(exist_ok=True)
    if label != "fresh":
        (user / "state.json").write_text(json.dumps(dict(schema=1, last_page=page)))
    env = {k: v for k, v in os.environ.items() if not k.startswith("KARZS_")}
    env.update(KARZS_USER_DIR=str(user), KARZS_DATA_DIR=str(ROOT / "data"), KZ_SAMPLE=str(frames))
    assets = ROOT / "crates/kz-app/assets"
    env.update(KARZS_SHOT_DIR=str(assets / "home-shots"), KARZS_ICON_DIR=str(assets / "nations"))
    start = time.perf_counter()
    proc = subprocess.Popen([exe], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    guard = Timer(90, proc.kill)
    guard.start()
    result = {"label": label, "page": page}
    samples, raw, mem, stages = [], [], [], []
    def watch():
        while proc.poll() is None:
            try:
                mem.append(memory(proc))
            except OSError:
                break
            time.sleep(.02)
    monitor = Thread(target=watch)
    if frames > 1:
        monitor.start()
    try:
        for b in proc.stdout:
            line = b.decode("utf8", "replace").strip()
            raw.append(line)
            if line.startswith("READY "):
                result["launch_ms"] = round((time.perf_counter() - start) * 1000, 2)
                _, us, actual, *size = line.split()
                assert actual == page, line
                result.update(main_ms=int(us)/1000, size=size)
                if label == "preheat" and not frames:
                    # 首帧已计时。等到后台原子发布，避免把后续十次测成反复冷建。
                    cache = user / "cache/thumbs.zip"
                    while not cache.is_file():
                        if proc.poll() is not None or time.perf_counter() - start > 80:
                            raise RuntimeError("后台缩略图缓存未完成")
                        time.sleep(.05)
                    result["cache_ready_ms"] = round((time.perf_counter() - start) * 1000, 2)
                    close_test_window(proc)
                elif not frames:
                    time.sleep(4)
                    cpu = cpu_ms(proc)
                    time.sleep(5)
                    result.update(idle_cpu_ms=cpu_ms(proc)-cpu, idle_memory=memory(proc))
                    close_test_window(proc)
            elif line.startswith("STAGES "):
                stages.append(tuple(map(float, line.split()[1:])))
            elif line.startswith("FRAME "):
                samples.append(tuple(map(int, line.split()[1:])))
            elif frames > 1 and line.startswith("SUMMARY "):
                result["segments"] = [round(float(x)/frames, 3) for x in line.split()[1:6]]
                result["textures"] = line.split()[6:]
        assert proc.wait() == 0 and len(samples) == frames, raw[-6:]
        assert not any("解码失败" in s for s in raw), raw[:12]
    finally:
        guard.cancel()
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        (RUN / f"{label}.txt").write_text("\n".join(raw), encoding="utf8")
    if frames > 1:
        monitor.join()
        assert mem
        dt = [(b[0]-a[0])/1000 for a,b in zip(samples[79:], samples[80:])]
        draw = [s[1]/1000 for s in samples[80:]]
        result.update(frame_budget(dt, stages[80:]))
        result.update(fps=round(1000/st.mean(dt), 1),
                      ms=[sorted(dt)[math.ceil(len(dt)*p)-1] for p in (.5,.95,.99)],
                      draw_ms=round(st.mean(draw), 3), worst_ms=max(dt),
                      private_ws_peak=[max(col) for col in zip(*mem)])
    print(result, flush=True)
    with (RUN / "results.jsonl").open("a", encoding="utf8") as out:
        print(json.dumps(result), file=out)


def multi_size(work, baseline):
    """P8 通过隔离用户库设置逻辑窗口大小。实际物理尺寸以 READY 日志为准。"""
    sizes = [(1024, 576), (1280, 720), (1440, 900)]
    builds = [("new", EXE)]
    if baseline:
        builds.insert(0, ("base", baseline))
    for n in range(4):
        for size in sizes[n % 3:] + sizes[:n % 3]:
            for page in ("cards", "home"):
                for tag, exe in (reversed(builds) if n % 2 else builds):
                    with sqlite3.connect(work / "user.db") as db:
                        db.execute("INSERT OR REPLACE INTO settings(key,value_json) VALUES(?,?)",
                                   ("window_size", json.dumps(size)))
                    measure(f"{page}-{size[0]}-{tag}-{n}", work, page, 400, exe=exe)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--multi-size", action="store_true", help="单独复测三种窗口大小")
    parser.add_argument("--baseline", type=Path, help="多尺寸模式下交替运行的旧版计时程序")
    parser.add_argument("--exe", type=Path, help="被测 exe 路径（默认 target/perf-probe/build/release/karzsland.exe）")
    args = parser.parse_args()
    global EXE
    if args.exe is not None:
        EXE = args.exe
    if args.baseline and (not args.multi_size or not args.baseline.is_file()):
        parser.error("--baseline 需要同时指定 --multi-size 和有效的旧版探针路径")
    if not args.multi_size:
        measure("fresh", RUN / "fresh")
    work = RUN / "test"
    (work / "cache").mkdir(parents=True)
    measure("preheat", work, frames=0)
    seed(work / "user.db")
    if args.multi_size:
        multi_size(work, args.baseline)
        return
    for n in range(10):
        measure(f"warm{n}", work)
    measure("idle", work, frames=0)
    for n in range(3):
        for page in ["home", "cards", "decks", "board", "analysis", "diy"]:
            measure(f"{page}{n}", work, page, 400)


if __name__ == "__main__":
    main()
