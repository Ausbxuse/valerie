#!/usr/bin/env python3
# scripts/dots' fake world and its check: `serve PORT SECONDS` streams five fake agents on /agents (valerie-server's SSE) and changes their states after SECONDS; `check SHOT STATES…` reads the dots in each shot's top bar, left to right, and compares them with the states.
import http.server
import json
import sys
import time

COLOURS = {"busy": (0x8F, 0xD3, 0xE6), "waiting": (0xE6, 0xC2, 0x7A), "idle": (0x86, 0x8D, 0xB0)}
FIRST = ["busy", "waiting", "idle", "busy", "idle"]
THEN = ["idle", "busy", "idle", "waiting", "waiting"]


def agents(states):
    names = ["valerie", "lesley", "papers", "nix", "vault"]
    return [{"host": "hub1" if i < 3 else "gpu-001", "pid": 100 + i, "name": n, "cwd": "/x", "status": s}
            for i, (n, s) in enumerate(zip(names, states))]


def serve(port, seconds):
    class Stream(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self):
            if self.path != "/agents":
                self.send_response(404)
                self.end_headers()
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            for states, wait in ((FIRST, seconds), (THEN, 600)):
                event = {"type": "agents", "data": agents(states)}
                self.wfile.write(f"data: {json.dumps(event)}\n\n".encode())
                self.wfile.flush()
                time.sleep(wait)

        def log_message(self, *_):
            pass

    http.server.ThreadingHTTPServer(("127.0.0.1", port), Stream).serve_forever()


def dots(path):
    from PIL import Image
    img = Image.open(path).convert("RGB")
    near = lambda p, c: sum(abs(a - b) for a, b in zip(p, c)) < 24
    for y in range(4, 28):
        row, found, x = [img.getpixel((x, y)) for x in range(0, 400)], [], 0
        while x < len(row):
            kind = next((k for k, c in COLOURS.items() if near(row[x], c)), None)
            if kind is None:
                x += 1
                continue
            start = x
            while x < len(row) and near(row[x], COLOURS[kind]):
                x += 1
            if x - start >= 4:
                found.append(kind)
        if found:
            return found
    return []


def check(pairs):
    ok = True
    for shot, want in zip(pairs[::2], pairs[1::2]):
        got = dots(shot)
        ok &= got == want.split(",")
        print(f"dots: {shot}: {' '.join(got) or 'none'} ({'ok' if got == want.split(',') else 'want ' + want})")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    if sys.argv[1] == "serve":
        serve(int(sys.argv[2]), float(sys.argv[3]))
    else:
        check(sys.argv[2:])
