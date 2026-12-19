#!/usr/bin/env python3
# A wlr virtual pointer held open for a whole scripts/shot session: its clicks, hovers and scrolls.
"""
    python3 -I scripts/vpointer.py SOCKET GEN_DIR        serve (in the session's Wayland env)
    python3 -I scripts/vpointer.py send SOCKET COMMAND   one command, prints "ok" or "error: ..."

A per-call pointer (wlrctl) leaves the seat before its click lands; this one stays for the
session. Commands (logical px in a W x H layout):
    move X Y W H                 the pointer to (X, Y)
    click X Y W H                move there, then a left press and release
    scroll X Y W H DY            move there, then 10 touchpad frames of DY/10 px and a stop
    notch X Y W H N MS           N mouse-wheel notches (> 0 scrolls down), MS ms apart
    swipe X Y W H DY MS HZ       move there, then DY px a touchpad frame, HZ frames a second for MS ms
    hscroll X Y W H DX           the same sideways (DX > 0 moves the content left)
Bindings come from pywayland's scanner into GEN_DIR (VALERIE_WAYLAND_XML, VALERIE_VPOINTER_XML).
"""
import os, select, socket, sys, time

LEFT = 0x110  # BTN_LEFT, linux/input-event-codes.h


def gen_bindings(gen_dir):
    out = os.path.join(gen_dir, 'vptrproto')
    if not os.path.exists(os.path.join(out, 'wlr_virtual_pointer_unstable_v1.py')):
        from pywayland.scanner.protocol import Protocol
        xmls = [os.environ['VALERIE_WAYLAND_XML'], os.environ['VALERIE_VPOINTER_XML']]
        protos = [Protocol.parse_file(x) for x in xmls]
        imports = {i.name: p.name for p in protos for i in p.interface}
        os.makedirs(out, exist_ok=True)
        for p in protos:
            p.output(out, dict(imports))
    sys.path.insert(0, gen_dir)


def connect():
    from pywayland.client import Display
    from vptrproto.wayland import WlSeat
    from vptrproto.wlr_virtual_pointer_unstable_v1 import ZwlrVirtualPointerManagerV1

    g = {}
    d = Display()
    d.connect()
    reg = d.get_registry()

    def on_global(reg, name, iface, ver):
        if iface == 'wl_seat' and 'seat' not in g:
            g['seat'] = reg.bind(name, WlSeat, min(ver, 5))
        elif iface == 'zwlr_virtual_pointer_manager_v1':
            g['mgr'] = reg.bind(name, ZwlrVirtualPointerManagerV1, 1)
    reg.dispatcher['global'] = on_global
    d.roundtrip()
    if 'mgr' not in g:
        sys.exit('vpointer: the compositor has no zwlr_virtual_pointer_manager_v1')
    ptr = g['mgr'].create_virtual_pointer(g['seat'])
    d.roundtrip()
    return d, ptr


def main(sock_path, gen_dir):
    gen_bindings(gen_dir)
    d, ptr = connect()
    t0 = time.monotonic()
    ms = lambda: int((time.monotonic() - t0) * 1000) & 0xffffffff

    def move(x, y, w, h):
        ptr.motion_absolute(ms(), max(0, min(x, w - 1)), max(0, min(y, h - 1)), w, h)
        ptr.frame()
        d.roundtrip()
        time.sleep(0.03)  # enter + motion first, as a hand would

    def button(state):
        ptr.button(ms(), LEFT, state)
        ptr.frame()
        d.roundtrip()
        time.sleep(0.03)

    def run(line):
        a = line.split()
        if len(a) == 5 and a[0] in ('move', 'click'):
            move(*map(int, a[1:5]))
            if a[0] == 'click':
                button(1)
                button(0)
        elif len(a) == 7 and a[0] == 'drag':
            x0, y0, x1, y1, w, h = map(int, a[1:7])
            move(x0, y0, w, h)
            button(1)
            for i in range(1, 21):  # a hand's path, so drag-and-drop sees motion
                move(x0 + (x1 - x0) * i // 20, y0 + (y1 - y0) * i // 20, w, h)
            button(0)
        elif len(a) == 8 and a[0] == 'swipe':  # a hand's long scroll, at its own steady rate
            move(*map(int, a[1:5]))
            hz, start = int(a[7]), time.monotonic()
            for i in range(int(a[6]) * hz // 1000):
                time.sleep(max(0.0, start + i / hz - time.monotonic()))
                ptr.axis_source(1)
                ptr.axis(ms(), 0, float(a[5]))
                ptr.frame()
                d.flush()
            ptr.axis_source(1)
            ptr.axis_stop(ms(), 0)
            ptr.frame()
        elif len(a) == 7 and a[0] == 'notch':  # mouse-wheel notches: N clicks (> 0 down), MS apart
            move(*map(int, a[1:5]))
            n, gap = int(a[5]), int(a[6]) / 1000
            for _ in range(abs(n)):
                ptr.axis_source(0)  # wheel
                ptr.axis_discrete(ms(), 0, 15.0 if n > 0 else -15.0, 1 if n > 0 else -1)
                ptr.frame()
                d.flush()
                time.sleep(gap)
        elif len(a) == 1 and a[0] in ('down', 'up'):  # a held press: down, moves, up
            button(1 if a[0] == 'down' else 0)
        elif len(a) == 6 and a[0] in ('scroll', 'hscroll'):
            move(*map(int, a[1:5]))
            axis = 1 if a[0] == 'hscroll' else 0
            for _ in range(10):
                ptr.axis_source(1)  # finger: a touchpad
                ptr.axis(ms(), axis, float(a[5]) / 10)
                ptr.frame()
                d.flush()
                time.sleep(0.016)
            ptr.axis_source(1)
            ptr.axis_stop(ms(), axis)
            ptr.frame()
        else:
            raise ValueError(f'unknown command {line!r}')
        d.roundtrip()

    try:
        os.unlink(sock_path)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(sock_path)
    srv.listen(4)
    print('vpointer: ready', flush=True)
    while True:
        r, _, _ = select.select([srv, d.get_fd()], [], [])
        if d.get_fd() in r and d.dispatch(block=True) == -1:
            sys.exit('vpointer: the compositor went away')
        if srv in r:
            c, _ = srv.accept()
            with c:
                c.settimeout(60)
                try:
                    run(c.makefile().readline().strip())
                    c.sendall(b'ok\n')
                except Exception as e:  # noqa: BLE001 - reported to the caller
                    c.sendall(f'error: {e}\n'.encode())


def send(sock_path, line):
    c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    c.settimeout(60)
    c.connect(sock_path)
    c.sendall((line + '\n').encode())
    reply = c.makefile().readline().strip()
    print(reply)
    return 0 if reply == 'ok' else 1


if __name__ == '__main__':
    if len(sys.argv) >= 3 and sys.argv[1] == 'send':
        sys.exit(send(sys.argv[2], ' '.join(sys.argv[3:])))
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
