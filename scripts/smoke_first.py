#!/usr/bin/env python3
# The first frame of a sheet, for scripts/smoke: the screen read many times from the key press on,
# with the app on a slowed line to its server, so a sheet that opens empty and fills shows it.
import json
import socket
import threading
import time
from concurrent.futures import ThreadPoolExecutor

from smoke_screen import R, Frame, changed, fail, say, still

FAINT = 5  # a sheet's dark ground over a dark column is this far from it
READERS = 4  # grims at once: a frame every ~10 ms


class Slow:
    """A relay on 127.0.0.1 to the server at `url`: the app talks to `self.url`, its answers held
    back `delay` seconds (0: as they come)."""

    def __init__(self, url):
        host, port = url.removeprefix("http://").split(":")
        self.to, self.delay = (host, int(port)), 0.0
        self.srv = socket.create_server(("127.0.0.1", 0))
        self.url = f"http://127.0.0.1:{self.srv.getsockname()[1]}"
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self):
        while True:
            app, _ = self.srv.accept()
            threading.Thread(target=self.serve, args=(app,), daemon=True).start()

    def hub(self):
        for last in (False, False, True):
            try:
                hub = socket.create_connection(self.to, timeout=10)
                hub.settimeout(None)
                return hub
            except OSError:
                if last:
                    raise

    def serve(self, app):
        with app:
            try:
                hub = self.hub()
            except OSError as why:
                return say(f"relay: no line to {self.to}: {why}")
            with hub:
                asks = threading.Thread(target=self.pump, args=(app, hub, False), daemon=True)
                asks.start()
                self.pump(hub, app, True)
                asks.join()

    def pump(self, a, b, answers):
        """One direction until its end; an error ends this direction only, the other one finds out
        by itself, so nothing is closed with bytes still unread."""
        try:
            while data := a.recv(65536):
                if answers and self.delay:
                    time.sleep(self.delay)
                b.sendall(data)
        except OSError:
            pass
        try:
            b.shutdown(socket.SHUT_WR)
        except OSError:
            pass


def press(mods, key):
    """The chord on the session's keyboard, with no process started for it."""
    with socket.socket(socket.AF_UNIX) as c:
        c.connect(str(R / "vkbd.sock"))
        line = {"op": "key", "mods": [m for m in mods.split("+") if m], "key": key}
        c.sendall((json.dumps(line) + "\n").encode())
        c.makefile().readline()


def burst(mods, key, secs=0.6):
    """The screen from the chord on: (ms since it, Frame), in order."""
    frames, go = [], threading.Event()

    def read(n):
        go.wait()
        time.sleep(n * 0.01)
        while time.monotonic() < t0 + secs:
            f = Frame()
            frames.append(((time.monotonic() - t0) * 1000, f))

    with ThreadPoolExecutor(READERS) as pool:
        for n in range(READERS):
            pool.submit(read, n)
        t0 = time.monotonic()
        go.set()
        press(mods, key)
    return sorted(frames, key=lambda x: x[0])


def opening(mods, key, box, secs=0.6):
    """Opens a sheet: (ms to the first frame that shows it, ms to the first one that is as it
    stays, the share of `box` that still changed between them), or None when none opened."""
    before = still(box)
    frames = [(ms, f.crop(*box)) for ms, f in burst(mods, key, secs)]
    last = still(box)
    shown = next(((ms, c) for ms, c in frames if changed(c, before, FAINT) > 0.02), None)
    if shown is None:
        return None
    whole = next((ms for ms, c in frames if ms >= shown[0] and changed(c, last, FAINT) < 0.004), secs * 1000)
    return shown[0], whole, changed(shown[1], last, FAINT)


def check_first_frames(sheets, box, slow):
    """Each sheet's first frame is its full one, the server's answers 300 ms late."""
    slow.delay = 0.3
    for chord in sheets:
        name = "+".join(chord)
        got = opening(*chord, box)
        press("", "Escape")
        still(box)
        if got is None:
            fail(f"{name}: no sheet opened on the slowed line")
        elif got[2] > 0.004:
            fail(f"{name}: the first frame isn't the full sheet ({got[2]:.1%} changed after it, "
                 f"whole at {got[1]:.0f} ms, shown at {got[0]:.0f} ms)")
        else:
            say(f"{name}: whole in its first frame, {got[0]:.0f} ms after the key")
    slow.delay = 0.0
