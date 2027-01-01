"""Run a real Smooth --try process on a new, non-input Windows desktop. No global input.

Usage on Windows (Python 3.11+): python -B qa-opaline-desktop.py path/to/smooth.exe scratch_dir [--widgets | --idle | --menus | --perf | --soak | --dock]
Use --dock for regular and fast drags of three nonexistent shortcuts.
Use --menus for layouts, the window shelf, quick actions and Smart Dock settings.
Use --perf for process CPU and memory samples with and without desktop cards (requires psutil).
Use --soak to repeat 144 cycles with the same four cards in one process (requires psutil).
Use --widgets for a separate pair of launches exercising drag, cancellation, DPI and locking.
Use --idle to check the eight-second Activities timeout once on each edge.
Pass an existing writable scratch directory. Uses a new disposable profile for both launches.
All input goes to the test process. For Python installations registered in Start,
set OPALINE_QA_APP to the Python interpreter's AppID from Get-StartApps.
This desktop has no Explorer. The privacy probe posts its own shell notifications.
"""

import ctypes as C
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import uuid
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes as W
from pathlib import Path

widget_run = sys.argv[3:] == ["--widgets"]
idle_run = sys.argv[3:] == ["--idle"]
menu_run = sys.argv[3:] == ["--menus"]
soak_run = sys.argv[3:] == ["--soak"]
perf_run = soak_run or sys.argv[3:] == ["--perf"]
dock_run = sys.argv[3:] == ["--dock"]
if not __debug__ or sys.platform != "win32" or not (len(sys.argv) == 3 or widget_run or idle_run or menu_run or perf_run or dock_run):
    raise SystemExit(__doc__)

sys.stdout.reconfigure(line_buffering=True)
exe = Path(sys.argv[1]).resolve(strict=True)
base = Path(sys.argv[2]).resolve(strict=True)
if not base.is_dir() or not exe.is_file() or exe.name.lower() != "smooth.exe":
    raise SystemExit(__doc__)
name = "SmoothQA" + uuid.uuid4().hex
u = C.WinDLL("user32", use_last_error=True)
k = C.WinDLL("kernel32", use_last_error=True)
P, D, S, B, Int = C.c_void_p, W.DWORD, W.LPWSTR, W.BOOL, C.c_int


def api(lib, fn, restype, *args):
    f = getattr(lib, fn)
    f.restype, f.argtypes = restype, args
    return f


class Startup(C.Structure):
    _fields_ = (
        [("size", D), ("reserved", S), ("desktop", S), ("title", S)]
        + [(key, D) for key in ("x", "y", "width", "height", "cols", "rows", "fill", "flags")]
        + [("show", W.WORD), ("count", W.WORD), ("stuff", P), ("inp", P), ("out", P), ("err", P)]
    )


class Process(C.Structure):
    _fields_ = [("proc", P), ("thread", P), ("pid", D), ("tid", D)]


create = api(k, "CreateProcessW", B, S, S, P, P, B, D, P, S, P, P)
wait = api(k, "WaitForSingleObject", D, P, D)
close = api(k, "CloseHandle", B, P)
stop = api(k, "TerminateProcess", B, P, Int)
exitcode = api(k, "GetExitCodeProcess", B, P, P)
make = api(u, "CreateDesktopW", P, S, S, P, D, D, P)
dispose = api(u, "CloseDesktop", B, P)
each = C.WINFUNCTYPE(B, P, W.LPARAM)
enum = api(u, "EnumDesktopWindows", B, P, each, W.LPARAM)
pid = api(u, "GetWindowThreadProcessId", D, P, P)
cls = api(u, "GetClassNameW", Int, P, S, Int)
style = api(u, "GetWindowLongW", Int, P, Int)
rect = api(u, "GetWindowRect", B, P, P)
visible = api(u, "IsWindowVisible", B, P)
post = api(u, "PostMessageW", B, P, D, W.WPARAM, W.LPARAM)
call = api(u, "RegisterWindowMessageW", D, S)("SmoothShellCall")
api(u, "SetProcessDpiAwarenessContext", B, P)(-4)


def check(ok):
    if not ok:
        raise C.WinError(C.get_last_error())


metrics = api(u, "GetSystemMetrics", Int, Int)
monitor_enum = C.WINFUNCTYPE(B, P, P, C.POINTER(W.RECT), W.LPARAM)
displays = []


@monitor_enum
def collect_display(_, _dc, bounds, _data):
    r = bounds.contents
    displays.append((r.left, r.top, r.right, r.bottom))
    return True


check(api(u, "EnumDisplayMonitors", B, P, P, monitor_enum, W.LPARAM)(None, None, collect_display, 0))
displays.sort(key=lambda r: (r[:2] != (0, 0), r))
assert displays and displays[0][:2] == (0, 0) and len(displays) == metrics(80), displays
suffixes = [f"-{i}" if i else "" for i in range(len(displays))]
inputs = ["input" + s for s in suffixes]
print("displays", dict(zip(inputs, displays)))
check(call)


def windows():
    found = {}

    @each
    def collect(h, _):
        p = D()
        pid(h, C.byref(p))
        if p.value == child.pid:
            s = C.create_unicode_buffer(120)
            cls(h, s, len(s))
            if s.value.startswith("Smooth") or s.value.startswith("Opaline"):
                r = W.RECT()
                rect(h, C.byref(r))
                key = s.value
                if key == "OpalineDesktopCard":
                    key += str(sum(v.startswith("OpalineDesktopCard") for v in found))
                if key == "SmoothShell":
                    key = "view" if style(h, -20) & 32 else "input"
                    x, y = (r.left + r.right) // 2, (r.top + r.bottom) // 2
                    for suffix, (left, top, right, bottom) in zip(suffixes, displays):
                        if left <= x < right and top <= y < bottom:
                            key += suffix
                            break
                    else:
                        return True  # Not yet placed.
                found[key] = (h, (r.left, r.top, r.right - r.left, r.bottom - r.top), bool(visible(h)))
        return True

    enum(desktop, collect, 0)
    return found


def await_state(tag, cond, seconds=6):
    end = time.monotonic() + seconds
    while True:
        if wait(child.proc, 0) == 0:
            code = D()
            exitcode(child.proc, C.byref(code))
            raise RuntimeError(f"{tag}: exited {code.value}")
        info = windows()
        if cond(info):
            print(tag, {key: info[key][1] for key in inputs if key in info})
            return info
        if time.monotonic() > end:
            raise RuntimeError(f"{tag}: {info}")
        time.sleep(0.08)


def send(h, msg, w=0, param=0):
    p = D()
    pid(h, C.byref(p))
    if p.value != child.pid:
        raise RuntimeError("window changed owner")
    check(post(h, msg, w, param))


def ready(info):
    return "SmoothShellHost" in info and all(
        key in info and info[key][2] and info[key][1][2] > 20
        for suffix in suffixes for key in ("input" + suffix, "view" + suffix)
    )


def folded_bars(before, after, keys):
    """Accept only small, centered, synchronized width changes of folded bars."""
    changes = []
    for key in keys:
        if key not in after:
            return False
        old_handle, (old_x, old_y, old_w, old_h), old_visible = before[key]
        handle, (x, y, width, height), visible_now = after[key]
        change = width - old_w
        if (handle != old_handle or not old_visible or not visible_now
                or y != old_y or height != old_h
                or abs(2 * x + width - (2 * old_x + old_w)) > 2
                or abs(change) > max(4, round(old_w * 0.03))):
            return False
        changes.append(change / old_w)
    return (not changes or all(change == 0 for change in changes)
            or (max(changes) - min(changes) <= 0.01
                and (all(change > 0 for change in changes)
                     or all(change < 0 for change in changes))))


def check_folded_bars():
    """Reject misplaced, expanded and unsynchronized synthetic bars."""
    keys = ("input", "input-1", "input-2")
    before = {key: (i + 1, (1000, 40, width, 54), True)
              for i, (key, width) in enumerate(zip(keys, (497, 746, 497)))}
    after = {key: (h, (x - delta // 2, y, w + delta, height), visible_now)
             for key, (h, (x, y, w, height), visible_now), delta
             in zip(keys, before.values(), (10, 14, 10))}
    assert folded_bars(before, after, keys)
    rounded = {**after, "input": (1, (996, 40, 507, 54), True)}
    assert folded_bars(before, rounded, keys)
    for key, changed in (
        ("input", (99, after["input"][1], True)),
        ("input", (after["input"][0], after["input"][1], False)),
        ("input", (after["input"][0], (995, 41, 507, 54), True)),
        ("input", (after["input"][0], (995, 40, 507, 55), True)),
        ("input", (after["input"][0], (990, 40, 507, 54), True)),
        ("input", (after["input"][0], (975, 40, 547, 54), True)),
        ("input", before["input"]),
    ):
        assert not folded_bars(before, {**after, key: changed}, keys)
    assert not folded_bars(before, {key: value for key, value in after.items()
                                    if key != "input-2"}, keys)


def display_affinity(info):
    values = set()
    for suffix in suffixes:
        affinity = D()
        check(api(u, "GetWindowDisplayAffinity", B, P, P)(info["view" + suffix][0], C.byref(affinity)))
        values.add(affinity.value)
    assert len(values) == 1, values
    return values.pop()


def active_test_window(done):
    # Bind this helper thread to the test desktop, without switching the user's desktop.
    check(api(u, "SetThreadDesktop", B, P)(desktop))
    make_window = api(u, "CreateWindowExW", P, D, S, S, D, Int, Int, Int, Int, P, P, P, P)
    wnd = make_window(
        0x40000, "STATIC", "QA Privacy", 0x10CF0000, 350, 230, 340, 190, None, None, None, None
    )
    check(wnd)
    hook = api(u, "RegisterWindowMessageW", D, S)("SHELLHOOK")
    host = windows()["SmoothShellHost"][0]
    check(hook)
    check(visible(wnd))
    # HSHELL_WINDOWCREATED and HSHELL_WINDOWDESTROYED trigger a fresh window list.
    send(host, hook, 1, wnd)
    try:
        # Keep the window responsive while Smooth discovers it.
        peek = api(u, "PeekMessageW", B, P, P, D, D, D)
        dispatch = api(u, "DispatchMessageW", W.LPARAM, P)
        msg = W.MSG()
        while not done.wait(0.025):
            while peek(C.byref(msg), None, 0, 0, 1):
                dispatch(C.byref(msg))
    finally:
        check(api(u, "DestroyWindow", B, P)(wnd))
        send(host, hook, 2, wnd)


def privacy_test():
    assert display_affinity(windows()) == 0
    done = threading.Event()
    with ThreadPoolExecutor(max_workers=1) as pool:
        running = pool.submit(active_test_window, done)
        try:
            private = await_state(
                "privacy enabled",
                lambda a: ready(a) and not any(k.startswith("OpalineDesktopCard") for k in a),
                10,
            )
            print("affinity", display_affinity(private))
            assert display_affinity(private) == 0x11  # WDA_EXCLUDEFROMCAPTURE
        finally:
            done.set()
            running.result(timeout=3)
    restored = await_state(
        "privacy disabled",
        lambda a: (
            ready(a) and sum(k.startswith("OpalineDesktopCard") and value[2] for k, value in a.items()) == 4
        ),
        10,
    )
    assert display_affinity(restored) == 0
    print("affinity reset, four widgets restored")


def check_click_target():
    # Missing pins load real shortcuts. Never click coordinates on a default or reordered bar.
    cfg = tomllib.loads(config.read_text(encoding="utf-8"))
    bar = cfg["bar"]
    assert cfg["general"]["name"] == "Opaline QA"
    assert bar.get("pins") == pins and bar["order"] == ["pill", "status", "apps"]
    assert bar["left"] == bar["right"] == []
    assert bar["edge"] == ("top" if second and not (widget_run or perf_run) else "bottom")


def check_desktop_empty():
    remaining = set()

    @each
    def collect(h, _):
        owner = D()
        if pid(h, C.byref(owner)) and owner.value != os.getpid():
            remaining.add(owner.value)
        return True

    enum(desktop, collect, 0)
    if remaining:
        raise RuntimeError(f"Unexpected processes on the test desktop: {sorted(remaining)}")


def card_windows(info):
    return {box: h for key, (h, box, shown) in info.items() if key.startswith("OpalineDesktopCard") and shown}


def widget_test(info):
    """Only post mouse messages to our cards. Never move or read the user's cursor."""
    initial = card_windows(info)
    assert len(initial) == 4
    expected = json.loads(extras.read_text(encoding="utf-8"))
    assert expected["widgets_locked"] == second

    def mouse(h, message, x, y):
        check_click_target()
        assert h in card_windows(windows()).values()
        assert -32768 <= x <= 32767 and -32768 <= y <= 32767
        point = ((y & 0xFFFF) << 16) | (x & 0xFFFF)
        send(h, message, int(message != 0x202), point)

    if second:
        assert set(initial) == saved_boxes, (initial, saved_boxes)
        h = initial[last_box]
        mouse(h, 0x201, 12, 12)
        mouse(h, 0x200, 125, 80)
        mouse(h, 0x202, 125, 80)
        time.sleep(1.1)  # Wait past the 800 ms save debounce.
        assert card_windows(windows()) == initial
        assert json.loads(extras.read_text(encoding="utf-8"))["widgets"] == expected["widgets"]
        print("locked drag rejected, all four positions restored after restart")
        privacy_test()
        assert set(card_windows(windows())) == saved_boxes
        print("all positions restored after privacy")
        if len(displays) > 1:
            # Remove the other bars, not the physical displays. The absent
            # destination must remain saved while the clock falls back to main.
            original = config.read_text(encoding="utf-8")
            assert 'all_screens = true' in original
            config.write_text(original.replace('all_screens = true', 'all_screens = false'), encoding="utf-8")

            def on_main(a):
                boxes = card_windows(a)
                return ("input" in a and not any(k in a for k in inputs[1:]) and len(boxes) == 4
                        and all(x >= 0 and y >= 0 and x + w <= displays[0][2] and y + t <= displays[0][3]
                                for x, y, w, t in boxes))

            await_state("four widgets on main", on_main)
            assert json.loads(extras.read_text(encoding="utf-8"))["widgets"] == expected["widgets"]
            config.write_text(original, encoding="utf-8")
            await_state("bars and widget positions restored", lambda a: ready(a) and set(card_windows(a)) == saved_boxes)
        return

    # The clock starts in the upper left corner. Cancel a drag before releasing.
    box = min(initial)
    stationary = set(initial) - {box}
    h = initial[box]
    x, y, w, t = box
    mouse(h, 0x201, 12, 12)
    mouse(h, 0x200, 132, 92)
    await_state("drag started", lambda a: card_windows(a).get((x + 120, y + 80, w, t)) == h)
    send(h, 0x1F)  # WM_CANCELMODE
    await_state("drag cancelled", lambda a: card_windows(a) == initial)
    assert json.loads(extras.read_text(encoding="utf-8"))["widgets"] == expected["widgets"]
    dpi = api(u, "GetDpiForWindow", D, P)
    for suffix, (left, top, right, bottom) in zip(suffixes, displays):
        x, y, w, t = box
        h = card_windows(windows())[box]
        dx, dy = (left + right) // 2, (top + bottom) // 2
        scale = dpi(info["view" + suffix][0]) / 96
        assert scale > 0
        target = (dx - round(12 * scale), dy - round(12 * scale),
                  int(276 * scale + 0.5), int(126 * scale + 0.5))
        grip = round(12 * dpi(h) / 96)
        mouse(h, 0x201, grip, grip)
        mouse(h, 0x200, dx - x, dy - y)
        moving = (dx - grip, dy - grip, w, t)
        await_state("dragging", lambda a: card_windows(a).get(moving) == h)
        mouse(h, 0x202, grip, grip)
        before = expected["widgets"]["Clock"]

        def persisted(a):
            if set(card_windows(a)) != stationary | {target}:
                return False
            now = json.loads(extras.read_text(encoding="utf-8"))["widgets"]["Clock"]
            return now["screen"] != before["screen"] and 0 < now["x"] < 1 and 0 < now["y"] < 1

        await_state("drop saved", persisted)
        expected = json.loads(extras.read_text(encoding="utf-8"))
        box = target
        print("clock", box, "scale", scale)
    return box, stationary | {box}


def menu_test():
    # Pump the helper windows on a dedicated thread, including during ShowWindowAsync.
    check(api(u, "SetThreadDesktop", B, P)(desktop))
    make_window = api(u, "CreateWindowExW", P, D, S, S, D, Int, Int, Int, Int, P, P, P, P)
    destroy = api(u, "DestroyWindow", B, P)
    move = api(u, "SetWindowPos", B, P, P, Int, Int, Int, Int, D)
    mini = api(u, "IsIconic", B, P)
    peek = api(u, "PeekMessageW", B, P, P, D, D, D)
    dispatch = api(u, "DispatchMessageW", W.LPARAM, P)
    hook = api(u, "RegisterWindowMessageW", D, S)("SHELLHOOK")
    host = windows()["SmoothShellHost"][0]
    key = inputs[-1] if second else "input"
    h = windows()[key][0]
    helpers = []

    def pump(seconds):
        end = time.monotonic() + seconds
        msg = W.MSG()
        while time.monotonic() < end:
            while peek(C.byref(msg), None, 0, 0, 1):
                dispatch(C.byref(msg))
            time.sleep(0.005)

    def until(tag, cond):
        end = time.monotonic() + 4
        while not cond():
            if time.monotonic() > end:
                raise RuntimeError(f"{tag}: {boxes()}, minimized={count()}, bar={windows()[key][1]}")
            pump(0.04)
        print(tag, boxes())

    def boxes():
        result = []
        for wnd in helpers:
            r = W.RECT()
            check(rect(wnd, C.byref(r)))
            result.append((r.left, r.top, r.right, r.bottom))
        return result

    def count():
        return sum(bool(mini(wnd)) for wnd in helpers)

    def choose(letter):
        # Navigate by the French command labels. No system-wide input or shortcuts.
        vk = ord(letter) if letter else 40  # Down for the first actionable row
        send(h, 0x100, vk, 1)
        send(h, 0x101, vk, 0xC0000001)
        pump(0.065)
        send(h, 0x100, 13, 1)
        send(h, 0x101, 13, 0xC0000001)
        pump(0.16)

    def menu(letter):
        check_click_target()
        pump(0.25)
        _, (_, _, _, t), _ = windows()[key]
        assert t < 115, t
        point = ((t // 2) << 16) | 50
        for msg in (0x200, 0x204, 0x205):
            send(h, msg, 2 if msg == 0x204 else 0, point)
            pump(0.06)
        until("bar menu " + key, lambda: windows()[key][1][3] > t + 300)
        choose(letter)
        print("submenu", letter, windows()[key][1])

    def dismiss():
        send(h, 0x100, 27, 1)
        send(h, 0x101, 27, 0xC0000001)
        pump(0.15)

    def settings():
        return json.loads(extras.read_text(encoding="utf-8"))

    try:
        for i, (x, y, _, _) in enumerate(displays):
            wnd = make_window(0x40000, "STATIC", f"QA Layout {i}", 0x10CF0000,
                              x + 180, y + 180, 640, 380, None, None, None, None)
            check(wnd)
            helpers.append(wnd)
            send(host, hook, 1, wnd)
        pump(1.0)
        original = boxes()
        if not second:
            menu("E")  # Espaces de travail
            choose(None)  # first workspace
            choose(None)  # Save layout
            until("layout saved", lambda: len(settings().get("workspaces", {}).get("0", [])) == len(helpers))
            assert "QA Layout" not in extras.read_text(encoding="utf-8")
        for wnd, (x, y, _, _) in zip(helpers, displays):
            check(move(wnd, None, x + 25, y + 45, 490, 260, 0x14))
        assert all(a != b for a, b in zip(original, boxes()))
        menu("E")
        choose(None)
        choose(None)  # Restore layout, never launch an app
        # After restarting, all three new windows have the same executable.
        # The saved layout deliberately contains no titles or persistent HWNDs.
        until("layout restored", lambda: sorted(boxes()) == sorted(original) if second else boxes() == original)
        restored = boxes()
        for n in range(1, min(2, len(helpers)) + 1):
            menu("F")  # Fenêtres de côté
            choose("C")  # Choisir une fenêtre
            choose("Q")  # QA Layout ...
            until(f"set aside {n}", lambda: count() == n)
        menu("F")
        choose("T" if len(helpers) > 1 else "Q")
        until("recall", lambda: count() == 0 and boxes() == restored)
        menu("F")
        choose("C")
        choose("Q")
        until("set aside one", lambda: count() == 1)
        menu("F")
        choose("Q")
        until("recall one", lambda: count() == 0 and boxes() == restored)
        assert settings().get("dock_auto", False) == second
        menu("A")  # Actions rapides
        choose("S")  # Smart Dock
        choose("B")  # Basculer selon l'appli active
        until("Smart Dock automatic switch", lambda: settings().get("dock_auto", False) == (not second))
        dismiss()
        if not second:
            menu("A")
            choose("D")  # Disposition
            choose("T")  # Travail
            until("quick action saved", lambda: settings().get("quick_default", {}).get("layout") == 0)
            dismiss()
        assert settings()["quick_default"]["layout"] == 0
        for wnd, (x, y, _, _) in zip(helpers, displays):
            check(move(wnd, None, x + 120, y + 90, 510, 270, 0x14))
        assert all(a != b for a, b in zip(restored, boxes()))
        menu("D")  # Disposition Travail, already-open windows only
        until("quick action restored", lambda: boxes() == restored)
        assert "QA Layout" not in extras.read_text(encoding="utf-8")
    finally:
        for wnd in helpers:
            check(destroy(wnd))
            send(host, hook, 2, wnd)


def dock_test():
    time.sleep(1)
    check_click_target()
    key = inputs[-1] if second else "input"
    h, (_, _, width, height), _ = windows()[key]
    scale = height / 54
    assert 400 < width / scale < 800 and len(pins) == 3
    assert all(Path(path).parent == home and not Path(path).exists() for path in pins)
    # Apps is the last island. Move the first pin past the last, then back on
    # the next launch without any intervening WM_MOUSEMOVE.
    def point(dx):
        return ((height // 2) << 16) | (width - round(dx * scale))

    start, end = (point(32), point(136)) if second else (point(116), point(7))
    send(h, 0x200, 0, start)
    time.sleep(0.08)
    send(h, 0x201, 1, start)
    if not second:
        time.sleep(0.06)
        send(h, 0x200, 1, end)
        time.sleep(0.12)
    send(h, 0x202, 0, end)
    expected = pins[-1:] + pins[:-1] if second else pins[1:] + pins[:1]
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        time.sleep(0.08)
        actual = tomllib.loads(config.read_text(encoding="utf-8"))["bar"]["pins"]
        if actual == expected:
            break
    assert actual == expected, (key, actual, expected)
    pins[:] = expected
    print("fast drag" if second else "drag", key, [Path(p).name for p in pins])
    if not second:
        config.write_text(config.read_text(encoding="utf-8").replace(
            'edge = "bottom"', 'edge = "top"'), encoding="utf-8")
        await_state("top", lambda a: ready(a) and abs(a["input"][1][1]) < 100)


def measure_cost():
    import psutil
    import statistics

    p = psutil.Process(child.pid)
    expected = 0 if second else 4
    await_state("idle bars", lambda a: ready(a) and len(card_windows(a)) == expected)
    time.sleep(4)

    def sample():
        cpu = p.cpu_times()
        mem = p.memory_info()
        return (time.perf_counter(), cpu.user + cpu.system, mem.rss, mem.private, p.num_handles())

    def report(phase, start, end):
        elapsed = end[0] - start[0]
        print(json.dumps(dict(phase=phase, widgets=expected, seconds=round(elapsed, 2),
                              cpu_one_core_pct=round(100 * (end[1] - start[1]) / elapsed, 3),
                              rss_mib=round(end[2] / 2**20, 2), private_mib=round(end[3] / 2**20, 2),
                              handles=end[4], handle_change=end[4] - start[4])))

    before = sample()
    time.sleep(15)
    start = sample()
    report("idle", before, start)
    latency = []
    cycles = 144 if soak_run else 24
    last_sample = start
    for i in range(cycles):
        key = inputs[i % len(inputs)]
        check_click_target()
        h, (_, _, _, t), _ = windows()[key]
        point = ((t // 2) << 16) | 50
        send(h, 0x200, 0, point)
        time.sleep(0.06)
        send(h, 0x201, 1, point)
        time.sleep(0.04)
        begin = time.perf_counter()
        send(h, 0x202, 0, point)
        for opening in (True, False):
            deadline = time.monotonic() + 3
            while True:
                r = W.RECT()
                check(rect(h, C.byref(r)))
                height = r.bottom - r.top
                if (opening and height > t + 50) or (not opening and height == t):
                    break
                assert time.monotonic() < deadline, (i, opening)
                time.sleep(0.002)
            if opening:
                latency.append(round(1000 * (time.perf_counter() - begin), 2))
                time.sleep(0.16)
                send(h, 0x100, 27, 1)
                send(h, 0x101, 27, 0xC0000001)
            time.sleep(0.15)
        if (i + 1) % 12 == 0:
            current = sample()
            report(f"cycles {i - 10}-{i + 1}", last_sample, current)
            last_sample = current
    print(json.dumps(dict(widgets=expected, window_resize_ms=latency,
                          median_ms=statistics.median(latency), p95_ms=sorted(latency)[(95 * cycles - 1) // 100])))
    time.sleep(6)
    report("settled", last_sample, sample())
    assert len(card_windows(windows())) == expected


def test():
    if idle_run:
        check_folded_bars()
    await_state("started", ready, 12)
    if dock_run:
        return dock_test()
    if perf_run:
        return measure_cost()
    if menu_run:
        with ThreadPoolExecutor(max_workers=1) as pool:
            pool.submit(menu_test).result()
        if not second:
            config.write_text(config.read_text(encoding="utf-8").replace(
                'edge = "bottom"', 'edge = "top"'), encoding="utf-8")
            await_state("top", lambda a: ready(a) and abs(a["input"][1][1]) < 100)
        return
    await_state(
        "cards",
        lambda a: (
            ready(a) and sum(k.startswith("OpalineDesktopCard") and value[2] for k, value in a.items()) == 4
        ),
    )
    time.sleep(0.5)
    info = windows()
    if widget_run:
        return widget_test(info)
    widgets = [a[1] for key, a in info.items() if key.startswith("OpalineDesktopCard") and a[2]]
    assert len(widgets) == 4, widgets
    assert all(
        0 <= x and 0 <= y and w > 0 and t > 0 and x + w <= metrics(0) and y + t <= metrics(1)
        for x, y, w, t in widgets
    )
    assert all(
        x + w <= left or left + other_w <= x or y + t <= top or top + other_h <= y
        for i, (x, y, w, t) in enumerate(widgets)
        for left, top, other_w, other_h in widgets[:i]
    ), widgets
    print("widgets", sorted(widgets))
    host = info["SmoothShellHost"][0]
    def at_top(a, key, display):
        return 0 <= a[key][1][1] - display[1] < 100

    def at_bottom(a, key, display):
        _, y, _, height = a[key][1]
        return 0 <= display[3] - y - height < 100

    def expanded(a, key):
        return a[key][1][3] > info[key][1][3] + 150

    def closed(a):
        return ready(a) and folded_bars(info, a, inputs)

    expected_edge = at_top if second else at_bottom
    assert all(expected_edge(info, key, d) for key, d in zip(inputs, displays)), info
    send(host, call, 1)  # Settings
    settings = await_state("settings", lambda a: ready(a) and any(expanded(a, key) for key in inputs))
    h = next(settings[key][0] for key in inputs if expanded(settings, key))
    time.sleep(0.35)
    send(h, 0x100, 27, 1)  # Escape
    send(h, 0x101, 27, 0xC0000001)
    await_state("esc", closed)
    time.sleep(0.3)
    # Exercise the pill while the rest of the shell stays idle.
    for i in range(max(6, len(inputs))):
        key = inputs[i % len(inputs)]
        h, (_, _, _, t), _ = info[key]
        point = ((t // 2) << 16) | 50
        check_click_target()
        assert closed(windows())
        for m in [0x200, 0x201, 0x202]:  # WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP
            send(h, m, int(m == 0x201), point)
            time.sleep(0.09)
        opened = await_state(f"pill {key}", lambda a: ready(a) and a[key][1][3] > t + 50)
        assert folded_bars(info, opened, [k for k in inputs if k != key])
        if idle_run and i == 0:
            _, _, width, height = opened[key][1]
            # The panel opens against the left edge of the first island.
            line = (height // 2) << 16
            send(h, 0x200, 0, line | int(110 * t / 54))
            time.sleep(8.7)
            assert expanded(windows(), key), "activities folded while hovered"
            print("still open while hovered")
            left = time.monotonic()
            send(h, 0x200, 0, line | (width + 30))
            await_state("folded after leaving", closed, 11)
            elapsed = time.monotonic() - left
            assert 7.7 <= elapsed <= 10.5, elapsed
            print("idle fold seconds", round(elapsed, 2))
        else:
            send(h, 0x100, 27, 1)
            send(h, 0x101, 27, 0xC0000001)
            await_state("closed", closed)
        time.sleep(0.25)
    final = windows()
    assert closed(final)
    assert sorted(
        a[1] for key, a in final.items() if key.startswith("OpalineDesktopCard") and a[2]
    ) == sorted(widgets)
    if second:
        privacy_test()
    else:
        before = config.read_text(encoding="utf-8")
        assert 'edge = "bottom"' in before
        # A partial editor write must not reset or move the bar.
        config.write_text("[general", encoding="utf-8")
        time.sleep(0.65)
        assert closed(windows())
        config.write_text(before.replace('edge = "bottom"', 'edge = "top"'), encoding="utf-8")
        await_state("move to top", lambda a: ready(a) and all(at_top(a, k, d) for k, d in zip(inputs, displays)))


def launch():
    si = Startup()
    si.size = C.sizeof(si)
    si.desktop = name
    si.flags = 1  # dwFlags = STARTF_USESHOWWINDOW, wShowWindow = SW_HIDE
    cmd = C.create_unicode_buffer(subprocess.list2cmdline([str(exe), "--try"]))
    check(create(str(exe), cmd, None, None, False, 0, None, str(home), C.byref(si), C.byref(child)))
    close(child.thread)
    try:
        return test()
    finally:
        try:
            if wait(child.proc, 0) != 0:
                target = windows().get("SmoothShellHost")
                if target:
                    send(target[0], call, 2)
                if wait(child.proc, 6500) != 0:
                    stop(child.proc, 2)
                    wait(child.proc, 2000)
                    raise RuntimeError("no response to Quit")
            code = D()
            check(exitcode(child.proc, C.byref(code)))
            assert code.value == 0 and not (home / "crash.txt").exists(), code.value
            print("clean shutdown")
        finally:
            close(child.proc)


desktop = make(name, None, None, 0, 0x01FF, None)
check(desktop)
try:
    with tempfile.TemporaryDirectory(prefix="profile-", dir=base) as tmp:
        home = Path(tmp)
        os.environ.pop("SMOOTH_SCREEN", None)
        os.environ.update(SMOOTH_HOME=tmp, SMOOTH_TEST="1", TEMP=str(base), TMP=str(base))
        config = home / "config.toml"
        pins = [str(home / f"qa-{i}.exe") for i in range(3)] if dock_run else []
        dock_options = "locked = false\nrecycle_bin = false\nrecent = 0\n" if dock_run else ""
        config.write_text(
            f"""[general]
language = "fr"
name = "Opaline QA"
welcomed = true
updates = false
replace_taskbar = false
[bar]
all_screens = true
edge = "bottom"
order = ["pill", "status", "apps"]
pins = {json.dumps(pins, ensure_ascii=False)}
{dock_options}left = []
right = []
hide = "never"
badges = false
[look]
animations = "off"
[feeds]
clipboard = false
[home]
notifications = false
[alerts]
in_pill = false
codes = false
downloads = false
shots = false
""",
            encoding="utf-8",
        )
        cards = {
            key: {"screen": "DISPLAY-missing", "x": x, "y": y}
            for key, x, y in [("Clock", 0, 0), ("Music", 1, 0), ("Weather", 0, 1), ("System", 1, 1)]
        }
        extras = home / "extras.json"
        extras.write_text(
            json.dumps(
                {
                    "widgets": cards,
                    "widgets_locked": not widget_run,
                    "modes": {} if menu_run else {
                        "3": {"app": os.getenv("OPALINE_QA_APP", sys.executable), "privacy": True},
                        "0": {"app": sys.executable, "privacy": True},
                    },
                }
            ),
            encoding="utf-8",
        )
        for second in ((False,) if soak_run else (False, True)):
            if perf_run and second:
                cards = {}
                extras.write_text(json.dumps({"widgets": cards}), encoding="utf-8")
            child = Process()
            check_click_target()
            result = launch()
            check_desktop_empty()
            if widget_run and not second:
                last_box, saved_boxes = result
                persisted = json.loads(extras.read_text(encoding="utf-8"))
                for kind in ("Weather", "Music", "System"):
                    assert persisted["widgets"][kind] == cards[kind]
                cards = persisted["widgets"]
                persisted["widgets_locked"] = True
                extras.write_text(json.dumps(persisted), encoding="utf-8")
            assert json.loads(extras.read_text(encoding="utf-8"))["widgets"] == cards
            assert "Opaline QA" in config.read_text(encoding="utf-8")
finally:
    dispose(desktop)
