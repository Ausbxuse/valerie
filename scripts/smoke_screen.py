#!/usr/bin/env python3
# The shot screen read from outside for scripts/smoke: frames as raw pixels (grim's PPM), waits
# for a condition on them, crops compared with approved copies. No OCR, nothing from the app.
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AGENT = os.environ.setdefault("VALERIE_AGENT", "smoke")
APPROVE = "--approve" in sys.argv
R = Path(f"/tmp/valerie-shot-{os.environ['USER']}-{AGENT}")
OUT = Path.home() / ".cache/valerie-shots"
APPROVED = OUT / "smoke-approved"
W, H = 1400, 900
BG = (10, 10, 13)  # the window's ground (theme), outside every column and tile
T0 = time.monotonic()
problems = []


def say(msg):
    print(f"smoke: {time.monotonic() - T0:5.1f}s  {msg}", flush=True)


def fail(msg):
    say(f"FAIL: {msg}")
    frame_png(f"smoke-fail-{len(problems)}")
    problems.append(msg)


def shot(*args):
    subprocess.run([str(ROOT / "scripts/shot"), *args], check=True, cwd=ROOT)


def screen_env():
    return {**os.environ, "XDG_RUNTIME_DIR": str(R), "WAYLAND_DISPLAY": "wayland-1"}


class Frame:
    """One screenshot, read as raw pixels (grim's PPM)."""

    def __init__(self):
        data = subprocess.run(["grim", "-t", "ppm", "-"], env=screen_env(),
                              capture_output=True, check=True).stdout
        head = data.split(b"\n", 3)
        assert head[1] == f"{W} {H}".encode(), head[1]
        self.px = head[3]

    def at(self, x, y):
        i = (y * W + x) * 3
        return tuple(self.px[i:i + 3])

    def crop(self, x0, y0, x1, y1):
        return b"".join(self.px[(y * W + x0) * 3:(y * W + x1) * 3] for y in range(y0, y1))

    def ink(self, box, ground):
        """The share of pixels in `box` that differ from `ground` (sampled every 2 px)."""
        x0, y0, x1, y1 = box
        pts = [(x, y) for y in range(y0, y1, 2) for x in range(x0, x1, 2)]
        far = sum(1 for p in pts if max(abs(a - b) for a, b in zip(self.at(*p), ground)) > 24)
        return far / len(pts)

    def runs(self, y0, y1, keep):
        """Runs of rows (start, end) for which keep(y) holds."""
        out, start = [], None
        for y in range(y0, y1):
            if keep(y):
                start = y if start is None else start
            elif start is not None:
                out.append((start, y))
                start = None
        return out + ([(start, y1)] if start is not None else [])


def frame_png(name):
    subprocess.run(["grim", str(OUT / f"{name}.png")], env=screen_env(), check=False)


def wait(what, cond, timeout=10.0):
    """The first frame for which cond(frame) is truthy, polled; None (and a failure) on timeout."""
    end = time.monotonic() + timeout
    while True:
        f = Frame()
        got = cond(f)
        if got:
            return f
        if time.monotonic() > end:
            fail(f"{what} (waited {timeout:.0f} s)")
            return None
        time.sleep(0.05)


def still(box, timeout=5.0):
    """The crop of `box` once two frames 0.1 s apart agree (a glide has ended)."""
    end, last = time.monotonic() + timeout, Frame().crop(*box)
    while time.monotonic() < end:
        time.sleep(0.1)
        now = Frame().crop(*box)
        if changed(now, last) < 0.0005:
            return now
        last = now
    return last


def diff(a, b):
    """Mean absolute difference per channel between two crops of equal size."""
    return sum(abs(x - y) for x, y in zip(a, b)) / max(len(a), 1)


def changed(a, b, by=24):
    """The share of pixels (every 4th) that changed by more than `by` between two crops of equal size."""
    n = len(a) // 3
    far = sum(1 for i in range(0, n, 4) if max(abs(a[3 * i + c] - b[3 * i + c]) for c in range(3)) > by)
    return far / max(n // 4, 1)


def approved(name, frame, box, tol=2.0, need=False):
    """Compares a crop with its approved copy; saves it when there is none (or on --approve)."""
    x0, y0, x1, y1 = box
    got = frame.crop(*box)
    path = APPROVED / f"{name}.ppm"
    APPROVED.mkdir(parents=True, exist_ok=True)
    seen = OUT / f"smoke-{name}.ppm"
    seen.write_bytes(f"P6\n{x1 - x0} {y1 - y0}\n255\n".encode() + got)
    if APPROVE or not path.exists():
        if need and not APPROVE:
            fail(f"no approved crop {path}: look at {seen}, then scripts/smoke --approve")
            return False
        path.write_bytes(seen.read_bytes())
        say(f"approved new crop {path} (look at it)")
        return True
    want = path.read_bytes().split(b"\n", 3)[3]
    d = diff(got, want)
    if d > tol:
        fail(f"crop {name} differs from the approved one by {d:.1f}/255: {seen} vs {path}")
        return False
    return True
