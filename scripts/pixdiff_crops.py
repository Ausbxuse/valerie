#!/usr/bin/env python3
# scripts/pixdiff's measuring half: two same-size window shots (old, new) cut into named crops,
# each measured (ink box, key colours, text rows, % differing pixels) into a table and side-by-sides;
# with a 4th argument (conv-<agent>-), one open conversation's column crops instead.
import sys
from collections import Counter
from pathlib import Path

from PIL import Image

W, H = 1400, 900


def sheet_left(img):
    """x of the first sheet (column) edge right of the rail, read on the window's middle row."""
    y, ground = H // 2, img.getpixel((200, H - 40))
    for x in range(54, W // 2):
        if dist(img.getpixel((x, y)), img.getpixel((x - 1, y))) > 12:
            return x
    return 54


def sheet_bottom(img, x):
    for y in range(H - 1, H // 2, -1):
        if dist(img.getpixel((x + 40, y)), img.getpixel((x + 40, H - 1))) > 12:
            return y
    return H - 28


def crops(img):
    x = sheet_left(img)
    b = sheet_bottom(img, x)
    return {
        "rail": (0, 0, 54, H - 30),
        "rail-tile": (4, 4, 46, 46),
        "rail-icons": (10, 760, 34, 110),
        "bar-left": (0, H - 28, 300, 28),
        "bar-centre": (500, H - 28, 400, 28),
        "bar-right": (1050, H - 28, 350, 28),
        "col-header": (x, 10, 420, 28),
        "sheet-top-left": (x - 6, 4, 28, 28),
        "sheet-bottom-left": (x - 6, b - 22, 28, 30),
        "sheet-gap-top": (x - 20, 0, 40, 12),
        "composer": (x, b - 70, 664, 70),
    }, x, b


def conv_crops(x, b):
    """One open conversation's column: its whole thread, and the foot above the composer where the
    newest reply, ask card or working line sits."""
    return {"thread": (x, 40, 664, b - 150), "foot": (x, b - 300, 664, 220)}


def dist(a, b):
    return max(abs(a[i] - b[i]) for i in range(3))


def measure(img, box):
    x, y, w, h = box
    c = img.crop((x, y, x + w, y + h)).convert("RGB")
    px = list(c.getdata())
    counts = Counter(px)
    ground = counts.most_common(1)[0][0]
    ink = [(i % w, i // w) for i, p in enumerate(px) if dist(p, ground) > 24]
    if ink:
        xs, ys = [p[0] for p in ink], [p[1] for p in ink]
        bbox = (min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1)
    else:
        bbox = None
    keys = [f"#{r:02x}{g:02x}{b:02x}" for (r, g, b), _ in counts.most_common(3)]
    return c, {"ground": keys[0], "keys": keys, "bbox": bbox, "ink": len(ink)}


def pct(a, b):
    a, b = list(a.getdata()), list(b.getdata())
    return 100.0 * sum(dist(p, q) > 16 for p, q in zip(a, b)) / max(1, len(a))


def main(old_png, new_png, out, prefix=""):
    """prefix: a conversation's shots (conv-<agent>-): its column's crops instead of the window's."""
    out = Path(out)
    old, new = Image.open(old_png).convert("RGB"), Image.open(new_png).convert("RGB")
    co, ox, ob = crops(old)
    cn, nx, nb = crops(new)
    if prefix:
        co = {prefix + k: v for k, v in conv_crops(ox, ob).items()}
        cn = {prefix + k: v for k, v in conv_crops(nx, nb).items()}
    rows = [f"sheet left x: old {ox} new {nx}; sheet bottom y: old {ob} new {nb}", ""]
    rows.append(f"{'crop':18} {'diff%':>6}  {'ground old/new':17}  {'ink box old (x,y,w,h)':22} {'new':22} keys old | new")
    for name in co:
        a, ma = measure(old, co[name])
        b, mb = measure(new, cn[name])
        d = pct(a, b)
        side = Image.new("RGB", (a.width * 2 + 4, a.height), (255, 0, 255))
        side.paste(a, (0, 0))
        side.paste(b, (a.width + 4, 0))
        side = side.resize((side.width * 4, side.height * 4), Image.NEAREST)
        side.save(out / f"{name}.png")
        g = ma["ground"] + "/" + mb["ground"][1:]
        rows.append(f"{name:18} {d:6.1f}  {g:17}  {str(ma['bbox']):22} {str(mb['bbox']):22} "
                    f"{' '.join(ma['keys'][1:])} | {' '.join(mb['keys'][1:])}")
    text = "\n".join(rows)
    with open(out / "table.txt", "a") as f:
        f.write(text + "\n\n")
    print(text)


if __name__ == "__main__":
    main(*sys.argv[1:5])
