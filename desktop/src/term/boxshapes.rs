//! The shapes of box drawing (U+2500–U+257F) and block elements (U+2580–U+259F) in one cell, as iter-864's core boxdraw made them: lines by arm weight (light, heavy, double), dashes, rounded corners, diagonals, blocks, quadrants and shades.

/// One filled shape, in logical pixels relative to the cell's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim {
    /// A rectangle drawn with the text colour at `alpha` (shades are partial).
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    },
    /// A convex quadrilateral (diagonals, the segments of rounded corners).
    Quad([(f32, f32); 4]),
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Prim {
    let alpha = 1.0;
    Prim::Rect { x, y, w, h, alpha }
}

/// Arm weights left, right, up, down: 0 none, 1 light, 2 heavy, 3 double.
fn arms(c: char) -> Option<[u8; 4]> {
    const T: [&str; 128] = [
        "1100", "2200", "0011", "0022", "", "", "", "", "", "", "", "", // 2500-250B
        "0101", "0201", "0102", "0202", "1001", "2001", "1002", "2002", // 250C-2513
        "0110", "0210", "0120", "0220", "1010", "2010", "1020", "2020", // 2514-251B
        "0111", "0211", "0121", "0112", "0122", "0221", "0212", "0222", // 251C-2523
        "1011", "2011", "1021", "1012", "1022", "2021", "2012", "2022", // 2524-252B
        "1101", "2101", "1201", "2201", "1102", "2102", "1202", "2202", // 252C-2533
        "1110", "2110", "1210", "2210", "1120", "2120", "1220", "2220", // 2534-253B
        "1111", "2111", "1211", "2211", "1121", "1112", "1122", "2121", // 253C-2543
        "1221", "2112", "1212", "2221", "2212", "2122", "1222", "2222", // 2544-254B
        "", "", "", "", // 254C-254F dashes
        "3300", "0033", "0301", "0103", "0303", "3001", "1003", "3003", // 2550-2557
        "0310", "0130", "0330", "3010", "1030", "3030", "0311", "0133", // 2558-255F
        "0333", "3011", "1033", "3033", "3301", "1103", "3303", "3310", // 2560-2567
        "1130", "3330", "3311", "1133", "3333", // 2568-256C
        "", "", "", "", "", "", "", // 256D-2573 arcs, diagonals
        "1000", "0010", "0100", "0001", "2000", "0020", "0200", "0002", // 2574-257B
        "1200", "0012", "2100", "0021", // 257C-257F
    ];
    let s = T.get((c as u32).checked_sub(0x2500)? as usize)?;
    let b = s.as_bytes();
    (b.len() == 4).then(|| [b[0] - b'0', b[1] - b'0', b[2] - b'0', b[3] - b'0'])
}

/// Line thicknesses for a cell: (light, heavy), whole device pixels.
pub fn thickness(cw: f32, dpx: f32) -> (f32, f32) {
    let light = ((cw * 0.11 / dpx).round() * dpx).max(dpx);
    (light, (light * 2.0).max(2.0 * dpx))
}

/// The shapes for `c` in a `cw` × `lh` cell; `dpx` is one device pixel in logical pixels. None
/// if `c` is not drawn as shapes.
pub fn prims(c: char, cw: f32, lh: f32, dpx: f32) -> Option<Vec<Prim>> {
    let (t, th) = thickness(cw, dpx);
    let cell = Cell { cw, lh, t, th };
    let mut out = match (arms(c), c as u32) {
        (Some(a), _) => cell.lines(a),
        (None, u @ (0x2504..=0x250B | 0x254C..=0x254F)) => cell.dashes(u),
        (None, u @ 0x256D..=0x2570) => cell.arc(u),
        (None, u @ 0x2571..=0x2573) => cell.diagonals(u),
        (None, u @ 0x2580..=0x2595) => cell.block(u),
        (None, u @ 0x2596..=0x259F) => cell.quadrants(u),
        _ => return None,
    };
    out.retain(|p| !matches!(p, Prim::Rect { w, h, .. } if *w <= 1e-4 || *h <= 1e-4));
    Some(out)
}

/// A cell's size and its line thicknesses.
struct Cell {
    cw: f32,
    lh: f32,
    t: f32,
    th: f32,
}

impl Cell {
    /// Light and heavy arms from the centre to the edges, meeting their perpendicular ones.
    fn lines(&self, [l, r, up, dn]: [u8; 4]) -> Vec<Prim> {
        let (cw, lh, t, th) = (self.cw, self.lh, self.t, self.th);
        let (cx, cy, g) = (cw / 2.0, lh / 2.0, t);
        let tw = |w: u8| if w == 2 { th } else { t };
        let reach = |a: u8, b: u8| -> f32 {
            if a == 3 || b == 3 {
                return g + t / 2.0;
            }
            let w = |x: u8| if x > 0 { tw(x) } else { 0.0 };
            w(a).max(w(b)) / 2.0
        };
        let (hreach, vreach) = (reach(up, dn), reach(l, r));
        // a single arm meeting a double tee stops at the near line instead of crossing the gap
        let (tee_h, tee_v) = (up == 3 && dn == 3, l == 3 && r == 3);
        let mut out = Vec::new();
        if (1..=2).contains(&r) {
            let x0 = if tee_h { cx + g - t / 2.0 } else { cx - hreach };
            out.push(rect(x0, cy - tw(r) / 2.0, cw - x0, tw(r)));
        }
        if (1..=2).contains(&l) {
            let x1 = if tee_h { cx - g + t / 2.0 } else { cx + hreach };
            out.push(rect(0.0, cy - tw(l) / 2.0, x1, tw(l)));
        }
        if (1..=2).contains(&dn) {
            let y0 = if tee_v { cy + g - t / 2.0 } else { cy - vreach };
            out.push(rect(cx - tw(dn) / 2.0, y0, tw(dn), lh - y0));
        }
        if (1..=2).contains(&up) {
            let y1 = if tee_v { cy - g + t / 2.0 } else { cy + vreach };
            out.push(rect(cx - tw(up) / 2.0, 0.0, tw(up), y1));
        }
        out.extend(self.doubles([l, r, up, dn]));
        out
    }

    /// Double arms: two lines each, starting at the near or far perpendicular line.
    fn doubles(&self, [l, r, up, dn]: [u8; 4]) -> Vec<Prim> {
        let (cw, lh, t) = (self.cw, self.lh, self.t);
        let (cx, cy, g) = (cw / 2.0, lh / 2.0, t);
        let near = |same: u8, other: u8, any: bool| match (same, other) {
            (3, _) => g,
            (_, 3) => -g,
            _ if any => 0.0,
            _ => -g,
        };
        let (vany, hany) = (up > 0 || dn > 0, l > 0 || r > 0);
        let mut out = Vec::new();
        for (dy, s, o) in [(-g, up, dn), (g, dn, up)] {
            if r == 3 {
                let x0 = cx + near(s, o, vany) - t / 2.0;
                out.push(rect(x0, cy + dy - t / 2.0, cw - x0, t));
            }
            if l == 3 {
                let x1 = cx - near(s, o, vany) + t / 2.0;
                out.push(rect(0.0, cy + dy - t / 2.0, x1, t));
            }
        }
        for (dx, s, o) in [(-g, l, r), (g, r, l)] {
            if dn == 3 {
                let y0 = cy + near(s, o, hany) - t / 2.0;
                out.push(rect(cx + dx - t / 2.0, y0, t, lh - y0));
            }
            if up == 3 {
                let y1 = cy - near(s, o, hany) + t / 2.0;
                out.push(rect(cx + dx - t / 2.0, 0.0, t, y1));
            }
        }
        out
    }

    /// Dashed lines: (horizontal, heavy, dashes).
    fn dashes(&self, u: u32) -> Vec<Prim> {
        let (horiz, heavy, n) = match u {
            0x2504..=0x250B => ((u - 0x2504) & 2 == 0, u & 1 == 1, 3 + (u >= 0x2508) as u32),
            _ => ((u - 0x254C) & 2 == 0, u & 1 == 1, 2),
        };
        let w = if heavy { self.th } else { self.t };
        let len = if horiz { self.cw } else { self.lh } / n as f32;
        let (cx, cy) = (self.cw / 2.0, self.lh / 2.0);
        (0..n)
            .map(|i| {
                let a = i as f32 * len + len * 0.2;
                match horiz {
                    true => rect(a, cy - w / 2.0, len * 0.6, w),
                    false => rect(cx - w / 2.0, a, w, len * 0.6),
                }
            })
            .collect()
    }

    /// Rounded corners ╭ ╮ ╯ ╰: straight parts to the edges and a quarter circle of quads.
    fn arc(&self, u: u32) -> Vec<Prim> {
        let (cw, lh, t) = (self.cw, self.lh, self.t);
        let (cx, cy) = (cw / 2.0, lh / 2.0);
        let (sx, sy) = match u {
            0x256D => (1.0, 1.0),
            0x256E => (-1.0, 1.0),
            0x256F => (-1.0, -1.0),
            _ => (1.0, -1.0),
        };
        let rad = cx.min(cy);
        let (ox, oy) = (cx + sx * rad, cy + sy * rad);
        let (hx0, hx1) = if sx > 0.0 { (ox, cw) } else { (0.0, ox) };
        let (vy0, vy1) = if sy > 0.0 { (oy, lh) } else { (0.0, oy) };
        let mut out = vec![
            rect(hx0, cy - t / 2.0, hx1 - hx0, t),
            rect(cx - t / 2.0, vy0, t, vy1 - vy0),
        ];
        const N: usize = 8;
        let v = |k: usize| {
            let a = k as f32 / N as f32 * std::f32::consts::FRAC_PI_2;
            (-sx * a.sin(), -sy * a.cos())
        };
        let (ri, ro) = (rad - t / 2.0, rad + t / 2.0);
        let at = |p: (f32, f32), r: f32| (ox + p.0 * r, oy + p.1 * r);
        for k in 0..N {
            let (a, b) = (v(k), v(k + 1));
            out.push(Prim::Quad([at(a, ri), at(a, ro), at(b, ro), at(b, ri)]));
        }
        out
    }

    /// Diagonals ╱ ╲ ╳ corner to corner.
    fn diagonals(&self, u: u32) -> Vec<Prim> {
        let (cw, lh, t) = (self.cw, self.lh, self.t);
        let line = |(x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
            let (dx, dy) = (x1 - x0, y1 - y0);
            let n = dx.hypot(dy);
            let (nx, ny) = (-dy / n * t / 2.0, dx / n * t / 2.0);
            let q = [(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny)];
            Prim::Quad([q[0], q[1], q[2], (x0 - nx, y0 - ny)])
        };
        let mut out = Vec::new();
        if u != 0x2572 {
            out.push(line((cw, 0.0), (0.0, lh)));
        }
        if u != 0x2571 {
            out.push(line((0.0, 0.0), (cw, lh)));
        }
        out
    }

    /// Block elements: halves, eighths and shades.
    fn block(&self, u: u32) -> Vec<Prim> {
        let (cw, lh) = (self.cw, self.lh);
        let p = match u {
            0x2580 => rect(0.0, 0.0, cw, lh / 2.0),
            0x2581..=0x2588 => {
                let h = lh * (u - 0x2580) as f32 / 8.0;
                rect(0.0, lh - h, cw, h)
            }
            0x2589..=0x258F => rect(0.0, 0.0, cw * (0x2590 - u) as f32 / 8.0, lh),
            0x2590 => rect(cw / 2.0, 0.0, cw / 2.0, lh),
            0x2591..=0x2593 => {
                let alpha = (u - 0x2590) as f32 * 0.25;
                Prim::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: cw,
                    h: lh,
                    alpha,
                }
            }
            0x2594 => rect(0.0, 0.0, cw, lh / 8.0),
            _ => rect(cw * 7.0 / 8.0, 0.0, cw / 8.0, lh),
        };
        vec![p]
    }

    /// Quadrants: upper-left, upper-right, lower-left, lower-right.
    fn quadrants(&self, u: u32) -> Vec<Prim> {
        const Q: [[bool; 4]; 10] = [
            [false, false, true, false],
            [false, false, false, true],
            [true, false, false, false],
            [true, false, true, true],
            [true, false, false, true],
            [true, true, true, false],
            [true, true, false, true],
            [false, true, false, false],
            [false, true, true, false],
            [false, true, true, true],
        ];
        let (cw, lh) = (self.cw, self.lh);
        let (cx, cy) = (cw / 2.0, lh / 2.0);
        let quads = [
            (0.0, 0.0, cx, cy),
            (cx, 0.0, cw - cx, cy),
            (0.0, cy, cx, lh - cy),
            (cx, cy, cw - cx, lh - cy),
        ];
        let on = Q[(u - 0x2596) as usize];
        let shown = on.iter().zip(quads).filter(|(on, _)| **on);
        shown.map(|(_, (x, y, w, h))| rect(x, y, w, h)).collect()
    }
}
