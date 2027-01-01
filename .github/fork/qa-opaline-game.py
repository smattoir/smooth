"""Probe Opaline bars on an isolated Windows desktop, or observe a running Dock.

Run: python -B qa-opaline-game.py smooth.exe scratch_dir [--sha256 HEX]
Observe: python -B qa-opaline-game.py --observe PID [seconds]
The observe mode reads only Smooth window classes, visibility, rectangles and input regions.
It never records other window titles, executable paths, or screen contents.
"""

import ctypes as C
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from ctypes import wintypes as W
from pathlib import Path

if sys.platform != "win32" or not __debug__:
    raise SystemExit(__doc__)

u = C.WinDLL("user32", use_last_error=True)
k = C.WinDLL("kernel32", use_last_error=True)
g = C.WinDLL("gdi32", use_last_error=True)
P, D, B, I, S = C.c_void_p, W.DWORD, W.BOOL, C.c_int, W.LPWSTR


def api(lib, name, result, *args):
    fn = getattr(lib, name)
    fn.restype, fn.argtypes = result, args
    return fn


def check(value):
    if not value:
        raise C.WinError(C.get_last_error())
    return value


class Startup(C.Structure):
    _fields_ = [("size", D), ("reserved", S), ("desktop", S), ("title", S)] + [
        (name, D) for name in ("x", "y", "width", "height", "cols", "rows", "fill", "flags")
    ] + [("show", W.WORD), ("count", W.WORD), ("stuff", P), ("inp", P), ("out", P), ("err", P)]


class Process(C.Structure):
    _fields_ = [("proc", P), ("thread", P), ("pid", D), ("tid", D)]


create_desktop = api(u, "CreateDesktopW", P, S, S, P, D, D, P)
close_desktop = api(u, "CloseDesktop", B, P)
set_desktop = api(u, "SetThreadDesktop", B, P)
create_process = api(k, "CreateProcessW", B, S, S, P, P, B, D, P, S, P, P)
wait_process = api(k, "WaitForSingleObject", D, P, D)
exit_code = api(k, "GetExitCodeProcess", B, P, P)
close_handle = api(k, "CloseHandle", B, P)
terminate = api(k, "TerminateProcess", B, P, I)
enum_type = C.WINFUNCTYPE(B, P, W.LPARAM)
enum_desktop = api(u, "EnumDesktopWindows", B, P, enum_type, W.LPARAM)
enum_windows = api(u, "EnumWindows", B, enum_type, W.LPARAM)
window_pid = api(u, "GetWindowThreadProcessId", D, P, P)
window_class = api(u, "GetClassNameW", I, P, S, I)
window_rect = api(u, "GetWindowRect", B, P, P)
window_style = api(u, "GetWindowLongW", I, P, I)
is_visible = api(u, "IsWindowVisible", B, P)
get_window_rgn = api(u, "GetWindowRgn", I, P, P)
create_rect_rgn = api(g, "CreateRectRgn", P, I, I, I, I)
delete_object = api(g, "DeleteObject", B, P)
post = api(u, "PostMessageW", B, P, D, W.WPARAM, W.LPARAM)
register = api(u, "RegisterWindowMessageW", D, S)
monitor_type = C.WINFUNCTYPE(B, P, P, C.POINTER(W.RECT), W.LPARAM)
enum_monitors = api(u, "EnumDisplayMonitors", B, P, P, monitor_type, W.LPARAM)
make_window = api(u, "CreateWindowExW", P, D, S, S, D, I, I, I, I, P, P, P, P)
move_window = api(u, "SetWindowPos", B, P, P, I, I, I, I, D)
destroy_window = api(u, "DestroyWindow", B, P)
peek = api(u, "PeekMessageW", B, P, P, D, D, D)
dispatch = api(u, "DispatchMessageW", W.LPARAM, P)
set_dpi = api(u, "SetProcessDpiAwarenessContext", B, P)
set_dpi(-4)


def snapshot(target, desktop=None):
    found = {}

    @enum_type
    def collect(h, _):
        owner = D()
        window_pid(h, C.byref(owner))
        if owner.value != target:
            return True
        name = C.create_unicode_buffer(80)
        window_class(h, name, len(name))
        if name.value not in ("SmoothShell", "SmoothShellHost"):
            return True
        r = W.RECT()
        check(window_rect(h, C.byref(r)))
        kind = "view" if window_style(h, -20) & 32 else "input"
        if name.value == "SmoothShellHost":
            kind = "host"
        shown = bool(is_visible(h))
        region = None
        if kind == "input":
            probe = check(create_rect_rgn(0, 0, 0, 0))
            try:
                # 1 = NULLREGION; 2/3 = nonempty; 0 = no window region.
                # With no region, a visible window retains its rectangular hit area.
                C.set_last_error(0)
                region = get_window_rgn(h, probe)
                if region == 0 and C.get_last_error():
                    raise C.WinError(C.get_last_error())
            finally:
                check(delete_object(probe))
        found[h] = (kind, (r.left, r.top, r.right, r.bottom), shown, region)
        return True

    if desktop is None:
        check(enum_windows(collect, 0))
    else:
        # EnumDesktopWindows returns zero with last-error zero while a new
        # desktop has no windows yet.
        C.set_last_error(0)
        if not enum_desktop(desktop, collect, 0) and C.get_last_error():
            raise C.WinError(C.get_last_error())
    return found


def displays():
    out = []

    @monitor_type
    def collect(_, _dc, bounds, _data):
        r = bounds.contents
        out.append((r.left, r.top, r.right, r.bottom))
        return True

    check(enum_monitors(None, None, collect, 0))
    return sorted(out, key=lambda r: (r[:2] != (0, 0), r))


def bars(found, monitors):
    result = {}
    for kind, rect, shown, region in found.values():
        if kind == "host":
            continue
        x, y = (rect[0] + rect[2]) // 2, (rect[1] + rect[3]) // 2
        for i, (left, top, right, bottom) in enumerate(monitors):
            if left <= x < right and top <= y < bottom:
                row = result.setdefault(i, {})
                row[kind] = shown
                if kind == "input":
                    row["input_hit"] = shown and region != 1
                    row["input_region"] = {0: "unset", 1: "empty", 2: "simple", 3: "complex"}[region]
                break
    return result


def observe():
    if len(sys.argv) not in (3, 4):
        raise SystemExit(__doc__)
    target = int(sys.argv[2])
    seconds = float(sys.argv[3]) if len(sys.argv) == 4 else 60.0
    if not 0 < seconds <= 3600:
        raise ValueError("seconds must be in (0, 3600]")
    monitors = displays()
    start = time.monotonic()
    until = start + seconds
    previous = None
    while time.monotonic() < until:
        state = bars(snapshot(target), monitors)
        if state != previous:
            print(json.dumps({"elapsed_s": round(time.monotonic() - start, 2),
                              "bars": state}, sort_keys=True), flush=True)
            previous = state
        time.sleep(0.2)


def run():
    if len(sys.argv) not in (3, 5) or (len(sys.argv) == 5 and sys.argv[3] != "--sha256"):
        raise SystemExit(__doc__)
    exe = Path(sys.argv[1]).resolve(strict=True)
    base = Path(sys.argv[2]).resolve(strict=True)
    if exe.name.lower() != "smooth.exe" or not base.is_dir():
        raise SystemExit(__doc__)
    expected_hash = sys.argv[4].upper() if len(sys.argv) == 5 else "7F2CC098E6965FBBE627B296CBDAB4034E20167F7BCAD91ADFC88ECFB099CB9B"
    if len(expected_hash) != 64 or any(c not in "0123456789ABCDEF" for c in expected_hash):
        raise ValueError("--sha256 must be 64 hexadecimal characters")
    with exe.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest().upper()
    if digest != expected_hash:
        raise RuntimeError(f"unexpected binary SHA256: {digest}")
    print("binary SHA256", digest, flush=True)
    monitors = displays()
    if len(monitors) < 3:
        raise RuntimeError(f"requires three monitors; found {len(monitors)}")
    target = 1
    bounds = monitors[target]
    desk_name = "SmoothGameQA" + uuid.uuid4().hex
    desktop = check(create_desktop(desk_name, None, None, 0, 0x01FF, None))
    child = Process()
    helper_stop = threading.Event()
    helper_ready = threading.Event()
    phase = threading.Event()
    done = threading.Event()
    request = [None]
    failure = []
    host = [None]
    shellhook = check(register("SHELLHOOK"))
    smooth_call = check(register("SmoothShellCall"))

    def helper():
        hwnd = None
        try:
            check(set_desktop(desktop))
            x, y, right, bottom = bounds
            hwnd = check(make_window(0x40000, "STATIC", "Opaline QA", 0x90000000,
                                     x + 120, y + 100, 500, 300, None, None, None, None))
            check(is_visible(hwnd))
            helper_ready.set()
            msg = W.MSG()
            while not helper_stop.is_set():
                if phase.is_set():
                    phase.clear()
                    try:
                        box = request[0]
                        check(move_window(hwnd, None, box[0], box[1], box[2] - box[0],
                                          box[3] - box[1], 0x0010 | 0x0004))
                        check(post(host[0], shellhook, 1, hwnd))
                    except Exception as exc:
                        failure.append(repr(exc))
                    done.set()
                while peek(C.byref(msg), None, 0, 0, 1):
                    dispatch(C.byref(msg))
                helper_stop.wait(0.02)
        except Exception as exc:
            failure.append(repr(exc))
            helper_ready.set()
        finally:
            if hwnd:
                destroy_window(hwnd)
                if host[0]:
                    post(host[0], shellhook, 2, hwnd)

    try:
        with tempfile.TemporaryDirectory(prefix="profile-", dir=base) as profile:
            home = Path(profile)
            (home / "config.toml").write_text(
                '[general]\nlanguage = "fr"\nname = "Opaline QA Game"\nwelcomed = true\n'
                'updates = false\nreplace_taskbar = false\n[bar]\nall_screens = true\n'
                'edge = "bottom"\norder = ["pill", "status", "apps"]\npins = []\n'
                'left = []\nright = []\nhide = "never"\nbadges = false\n'
                '[games]\nstep_aside = true\n[look]\nanimations = "off"\n'
                '[feeds]\nclipboard = false\n[home]\nnotifications = false\n'
                '[alerts]\nin_pill = false\ncodes = false\ndownloads = false\nshots = false\n',
                encoding="utf-8")
            (home / "extras.json").write_text('{"widgets":{}}', encoding="utf-8")
            env = os.environ.copy()
            env.pop("SMOOTH_SCREEN", None)
            env.update(SMOOTH_HOME=profile, SMOOTH_TEST="1", TEMP=str(base), TMP=str(base))
            block = C.create_unicode_buffer("\0".join(f"{a}={b}" for a, b in sorted(env.items())) + "\0\0")
            si = Startup()
            si.size, si.desktop, si.flags = C.sizeof(si), desk_name, 1
            cmd = C.create_unicode_buffer(subprocess.list2cmdline([str(exe), "--try"]))
            check(create_process(str(exe), cmd, None, None, False, 0x400, block,
                                 profile, C.byref(si), C.byref(child)))
            close_handle(child.thread)
            try:
                deadline = time.monotonic() + 15
                while time.monotonic() < deadline:
                    found = snapshot(child.pid, desktop)
                    state = bars(found, monitors)
                    hosts = [h for h, row in found.items() if row[0] == "host"]
                    if hosts and len(state) == len(monitors) and all(
                            pair.get("input_hit") and pair.get("view") for pair in state.values()):
                        host[0] = hosts[0]
                        break
                    if wait_process(child.proc, 0) == 0:
                        raise RuntimeError("Smooth exited during startup")
                    time.sleep(0.1)
                else:
                    raise RuntimeError(f"bars not ready: {state}")
                print("baseline", json.dumps(state, sort_keys=True), flush=True)
                worker = threading.Thread(target=helper, name="qa-window")
                worker.start()
                check(helper_ready.wait(5))
                if failure:
                    raise RuntimeError(failure)

                def set_phase(label, box, hidden):
                    done.clear()
                    request[0] = box
                    phase.set()
                    check(done.wait(5))
                    if failure:
                        raise RuntimeError(failure)
                    deadline = time.monotonic() + 5
                    while time.monotonic() < deadline:
                        state = bars(snapshot(child.pid, desktop), monitors)
                        if all(state.get(i, {}).get("view") is True and
                               state.get(i, {}).get("input_hit") is True
                               for i in range(len(monitors)) if i != target) and (
                                   state.get(target, {}).get("view") is (not hidden) and
                                   state.get(target, {}).get("input_hit") is (not hidden)):
                            # A prompt return alone can precede Smooth's next window scan.
                            stable_until = time.monotonic() + 1.0
                            while time.monotonic() < stable_until:
                                time.sleep(0.1)
                                settled = bars(snapshot(child.pid, desktop), monitors)
                                if settled != state:
                                    break
                            else:
                                print(label, json.dumps(state, sort_keys=True), flush=True)
                                return
                        time.sleep(0.08)
                    raise AssertionError(f"{label}: expected hidden={hidden}, got {state}")

                x, y, right, bottom = bounds
                set_phase("normal negative", (x + 120, y + 100, x + 620, y + 400), False)
                set_phase("full screen", bounds, True)
                set_phase("return", (x + 120, y + 100, x + 620, y + 400), False)
                set_phase("9px height gap negative", (x, y, right, bottom - 9), False)
                set_phase("return after gap", (x + 120, y + 100, x + 620, y + 400), False)
            finally:
                helper_stop.set()
                if 'worker' in locals():
                    worker.join(5)
                if child.proc:
                    try:
                        if wait_process(child.proc, 0) != 0:
                            if host[0]:
                                post(host[0], smooth_call, 2, 0)
                            if wait_process(child.proc, 6500 if host[0] else 0) != 0:
                                terminate(child.proc, 2)
                                wait_process(child.proc, 2000)
                                raise RuntimeError("test Smooth required forced termination")
                        code = D()
                        check(exit_code(child.proc, C.byref(code)))
                        print("exit", code.value, flush=True)
                        if code.value != 0:
                            raise RuntimeError(f"test Smooth exited with code {code.value}")
                    finally:
                        close_handle(child.proc)
    finally:
        check(close_desktop(desktop))


if __name__ == "__main__":
    if len(sys.argv) >= 2 and sys.argv[1] == "--observe":
        observe()
    else:
        run()
