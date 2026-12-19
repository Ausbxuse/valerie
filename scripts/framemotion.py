#!/usr/bin/env python3
# How far the content moved between consecutive captured frames (scripts/framecap.py's .npz), for
# scripts/smooth: per frame the presentation interval and the shift in logical px (> 0: the content
# moved down, scrolling back), and per swipe how even that motion is.
#   framemotion.py CAP.npz [--frames]   one capture: its summary (and each frame)
#   framemotion.py --dir DIR            every capture in DIR: DIR/summary.json
#   framemotion.py --table OUT          OUT/old and OUT/new's summaries side by side
import glob, json, os, re, sys

import numpy as np

SCALE = 2  # physical px a logical one (the test screen's scale)
MAX = 400  # physical px a frame: more than any swipe moves
REFRESH = 1000 / 240


def shift(a, b, prev):
    """The s with b[y] == a[y - s], searched near the last one first; None when either shows nothing
    to match (a blank stretch) or the best match is poor."""
    h = len(a)
    if a.std() < 2 or b.std() < 2:
        return None
    best = None
    for lo, hi in ((prev - 40, prev + 40), (-MAX, MAX)):
        for s in range(max(lo, -MAX), min(hi, MAX) + 1):
            n = h - abs(s)
            if n < h // 3:
                continue
            e = np.abs(a[max(0, -s):max(0, -s) + n] - b[max(0, s):max(0, s) + n]).mean()
            if best is None or e < best[0]:
                best = (e, s)
        if best and best[0] < 0.5:
            break
    return best[1] if best and best[0] < 3 else None


def motion(path):
    """Each frame's interval (ms) and shift (logical px, None when unknown)."""
    z = np.load(path)
    t, f = z['t'], z['frames'].astype(np.float32)
    moves, prev = [], 0
    for i in range(1, len(f)):
        s = shift(f[i - 1], f[i], prev)
        moves.append(None if s is None else s / SCALE)
        prev = s if s is not None else prev
    return list(np.diff(t) / 1e6), moves


def summary(dt, moves):
    """Over the stretch that moves (first to last moving frame): frames, missed refreshes, frames
    standing still or going back against the swipe, and how much the speed jumps frame to frame."""
    moving = [i for i, m in enumerate(moves) if m]
    if not moving:
        return {'frames': 0}
    a, b = moving[0], moving[-1] + 1
    dt, moves = np.array(dt[a:b]), moves[a:b]
    known = np.array([m for m in moves if m is not None])
    way = np.sign(np.median(known[known != 0]))
    back = [m for m in known if np.sign(m) == -way]
    # Speed in px a refresh, so a frame that took two refreshes and moved twice as far is even.
    v = np.array([m * way / (d / REFRESH) if m is not None else np.nan for m, d in zip(moves, dt)])
    jump = np.abs(np.diff(v))
    jump = jump[~np.isnan(jump)]
    vm = np.nanmedian(np.abs(v))
    wob = wobble(dt, moves)
    return {
        'frames': int(b - a), 'ms': round(float(dt.sum())),
        'interval_p50': round(float(np.median(dt)), 2), 'interval_max': round(float(dt.max()), 1),
        'missed': int((dt > 1.5 * REFRESH).sum()),
        'still': int(sum(1 for m in moves if m == 0)),
        'back': len(back), 'back_max': round(float(max(map(abs, back), default=0)), 1),
        'unknown': int(sum(1 for m in moves if m is None)),
        'speed_p50': round(float(vm), 1),
        'jump_p95': round(float(np.percentile(jump, 95) / vm * 100) if len(jump) else 0),
        'jump_max': round(float(jump.max() / vm * 100) if len(jump) else 0),
        'distance': round(float(known.sum() * way)),
        'wobble_p95': round(float(np.percentile(wob, 95)), 1), 'wobble_max': round(float(wob.max()), 1),
    }


def wobble(dt, moves, half=25.0):
    """How far each frame's content stands from where an even motion would put it at that moment:
    its position against a straight line fitted to the positions within HALF ms either side. A
    frame late and the next one catching up stays on the line; a jump or a stall leaves it."""
    t = np.concatenate([[0.0], np.cumsum(dt)])
    step = np.array([np.nan if m is None else m for m in moves])
    ok = ~np.isnan(step)
    step[~ok] = np.interp(np.flatnonzero(~ok), np.flatnonzero(ok), step[ok]) if ok.any() else 0
    pos = np.concatenate([[0.0], np.cumsum(step)])
    out = []
    for i, ti in enumerate(t):
        near = np.abs(t - ti) <= half
        if near.sum() < 3:
            continue
        k, c = np.polyfit(t[near], pos[near], 1)
        out.append(abs(pos[i] - (k * ti + c)))
    return np.array(out or [0.0])


def cadence(path):
    """The frame log's stretches during a swipe without capture (new: VALERIE_FRAME_LOG's lines,
    old: valerie::frames): frames a second, and the slowest intervals."""
    n = ms = 0
    p95 = mx = 0.0
    for line in open(path, errors='replace'):
        new = re.search(r'\((\d+) in (\d+) ms\), interval ms ([\d.]+)/([\d.]+)/([\d.]+)', line)
        old = re.search(r'frames: (\d+) in (\d+) ms, interval p50 ([\d.]+) p95 ([\d.]+) max ([\d.]+)', line)
        m = new or old
        if m and int(m[1]) >= 20:  # the swipe's stretches, not a lone redraw
            n, ms = n + int(m[1]), ms + int(m[2])
            p95, mx = max(p95, float(m[4])), max(mx, float(m[5]))
    return {'fps': round(n * 1000 / ms) if ms else 0, 'iv_p95': p95, 'iv_max': mx}


COLS = [('load', 'load'), ('fps', 'fps alone'), ('iv_p95', 'iv p95'), ('iv_max', 'iv max'), ('frames', 'frames'), ('missed', 'missed'), ('still', 'still'), ('back', 'back'),
        ('back_max', 'back px'), ('speed_p50', 'px/refresh'), ('jump_p95', 'jump p95 %'),
        ('jump_max', 'jump max %'), ('wobble_p95', 'wobble p95'), ('wobble_max', 'wobble max'),
        ('unknown', '?')]


def table(out):
    old = json.load(open(os.path.join(out, 'old', 'summary.json')))
    new = json.load(open(os.path.join(out, 'new', 'summary.json')))
    print('swipe       app  ' + ''.join(f'{h:>11}' for _, h in COLS))
    for name in old:
        for app, s in (('old', old[name]), ('new', new.get(name, {}))):
            print(f'{name if app == "old" else "":11} {app}  ' + ''.join(f'{s.get(k, "-")!s:>11}' for k, _ in COLS))


def main():
    a = sys.argv[1:]
    if a[0] == '--table':
        return table(a[1])
    if a[0] == '--dir':
        res = {}
        for p in sorted(glob.glob(os.path.join(a[1], '*.npz')), key=os.path.getmtime):
            name = os.path.basename(p)[:-4]
            res[name] = summary(*motion(p))
            load = os.path.join(a[1], name + '.load')
            if os.path.exists(load):
                res[name]['load'] = float(open(load).read().split()[0])
            if os.path.exists(os.path.join(a[1], name + '.frames')):
                res[name].update(cadence(os.path.join(a[1], name + '.frames')))
            print(os.path.basename(p)[:-4], res[os.path.basename(p)[:-4]])
        json.dump(res, open(os.path.join(a[1], 'summary.json'), 'w'), indent=1)
        return
    dt, moves = motion(a[0])
    if '--frames' in a:
        for i, (d, m) in enumerate(zip(dt, moves)):
            print(f'{i + 1:4d} {d:6.2f} ms  {"?" if m is None else f"{m:+7.1f}"}')
    print(summary(dt, moves))


if __name__ == '__main__':
    main()
