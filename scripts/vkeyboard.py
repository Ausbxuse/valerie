#!/usr/bin/env python3
# A virtual keyboard held open for a whole scripts/shot session: its typing, keys and chords.
"""
    python3 -I scripts/vkeyboard.py SOCKET GEN_DIR      serve (in the session's Wayland env)
    python3 -I scripts/vkeyboard.py send SOCKET type TEXT | key MODS KEY | hold MODS KEY SECS | press KEY SECS
                                        one command (MODS: "" or alt+shift), prints "ok" or "error: ..."

A per-call keyboard (wtype) joins the seat and leaves it again, so the window loses keyboard
focus after every call and draws unfocused (hollow carets). This one stays for the session.
Commands (JSON objects):
    {"op": "type", "text": T, "delay": MS}     each character pressed and released, MS apart
    {"op": "key", "mods": [M...], "key": NAME}  one keysym (Return, p, ...) with modifiers held
    {"op": "hold", "mods": [M...], "key": NAME, "secs": S}   the same, modifiers kept down S s
    {"op": "press", "key": NAME, "secs": S}     the key itself kept down S s (the client's auto-repeat)
Modifiers: shift, capslock, ctrl, alt, logo/win/super, altgr. A held chord's modifiers also
apply to keys sent while it lasts. Bindings come from pywayland's scanner into GEN_DIR
(VALERIE_WAYLAND_XML and the protocol below).
"""
import json, os, re, select, socket, sys, time

PROTOCOL = '''<?xml version="1.0" encoding="UTF-8"?>
<protocol name="virtual_keyboard_unstable_v1">
  <interface name="zwp_virtual_keyboard_v1" version="1">
    <request name="keymap">
      <arg name="format" type="uint"/><arg name="fd" type="fd"/><arg name="size" type="uint"/>
    </request>
    <enum name="error"><entry name="no_keymap" value="0"/></enum>
    <request name="key">
      <arg name="time" type="uint"/><arg name="key" type="uint"/><arg name="state" type="uint"/>
    </request>
    <request name="modifiers">
      <arg name="mods_depressed" type="uint"/><arg name="mods_latched" type="uint"/>
      <arg name="mods_locked" type="uint"/><arg name="group" type="uint"/>
    </request>
    <request name="destroy" type="destructor"/>
  </interface>
  <interface name="zwp_virtual_keyboard_manager_v1" version="1">
    <enum name="error"><entry name="unauthorized" value="0"/></enum>
    <request name="create_virtual_keyboard">
      <arg name="seat" type="object" interface="wl_seat"/>
      <arg name="id" type="new_id" interface="zwp_virtual_keyboard_v1"/>
    </request>
  </interface>
</protocol>
'''
# wtype's masks: the real modifiers of xkb's "complete" compat.
MODS = {'shift': 1, 'capslock': 2, 'ctrl': 4, 'alt': 8, 'logo': 64, 'win': 64, 'super': 64,
        'altgr': 128}
# Each key on its real evdev code (a US layout): gpui names a key that types no text (F1, Left)
# by its position on a US layout, so a code handed out by list order turned F1 into "r".
US = dict(zip('Escape 1 2 3 4 5 6 7 8 9 0 minus equal BackSpace Tab q w e r t y u i o p '
              'bracketleft bracketright Return _ a s d f g h j k l semicolon apostrophe grave _ '
              'backslash z x c v b n m comma period slash'.split(), range(1, 54)))
US.pop('_')
US.update(space=57, Home=102, Up=103, Prior=104, Page_Up=104, Left=105, Right=106, End=107,
          Down=108, Next=109, Page_Down=109, Insert=110, Delete=111, F11=87, F12=88,
          **{f'F{i}': 58 + i for i in range(1, 11)})
ASCII = {f'U{ord(c):04X}': US[n] for c, n in zip('-=[];\',.\x60/',
         'minus equal bracketleft bracketright semicolon apostrophe comma period grave slash'.split())}
ASCII.update({f'U{ord(c):04X}': US[c] for c in 'abcdefghijklmnopqrstuvwxyz0123456789'})
ASCII['U005C'] = US['backslash']
CHAR_NAMES = {'\n': 'Return', '\t': 'Tab'}
# A shifted character is Shift and its US key, the way a keyboard types it (a key of its own
# would be read by its US position: "G" arrived as something else, as F1 did).
SHIFT_OF = {**{c: c.upper() for c in 'abcdefghijklmnopqrstuvwxyz'}, **dict(zip(
    '1 2 3 4 5 6 7 8 9 0 minus equal bracketleft bracketright semicolon apostrophe grave '
    'backslash comma period slash'.split(),
    'exclam at numbersign dollar percent asciicircum ampersand asterisk parenleft parenright '
    'underscore plus braceleft braceright colon quotedbl asciitilde bar less greater question'.split()))}
BASE_OF = {v: k for k, v in SHIFT_OF.items()}
SHIFTED_CHARS = dict(zip('!@#$%^&*()_+{}:"~|<>?', 'exclam at numbersign dollar percent asciicircum '
                         'ampersand asterisk parenleft parenright underscore plus braceleft '
                         'braceright colon quotedbl asciitilde bar less greater question'.split()))


def gen_bindings(gen_dir):
    out = os.path.join(gen_dir, 'vkbdproto')
    if not os.path.exists(os.path.join(out, 'virtual_keyboard_unstable_v1.py')):
        from pywayland.scanner.protocol import Protocol
        os.makedirs(gen_dir, exist_ok=True)
        xml = os.path.join(gen_dir, 'virtual-keyboard-unstable-v1.xml')
        with open(xml, 'w') as f:
            f.write(PROTOCOL)
        protos = [Protocol.parse_file(x) for x in (os.environ['VALERIE_WAYLAND_XML'], xml)]
        imports = {i.name: p.name for p in protos for i in p.interface}
        os.makedirs(out, exist_ok=True)
        for p in protos:
            p.output(out, dict(imports))
    sys.path.insert(0, gen_dir)


def connect():
    from pywayland.client import Display
    from vkbdproto.wayland import WlSeat
    from vkbdproto.virtual_keyboard_unstable_v1 import ZwpVirtualKeyboardManagerV1

    g = {}
    d = Display()
    d.connect()
    reg = d.get_registry()

    def on_global(reg, name, iface, ver):
        if iface == 'wl_seat' and 'seat' not in g:
            g['seat'] = reg.bind(name, WlSeat, min(ver, 5))
        elif iface == 'zwp_virtual_keyboard_manager_v1':
            g['mgr'] = reg.bind(name, ZwpVirtualKeyboardManagerV1, 1)
    reg.dispatcher['global'] = on_global
    d.roundtrip()
    if 'mgr' not in g:
        sys.exit('vkeyboard: the compositor has no zwp_virtual_keyboard_manager_v1')
    kbd = g['mgr'].create_virtual_keyboard(g['seat'])
    d.roundtrip()
    return d, kbd


class Keyboard:
    """One keymap of every keysym asked for so far (US codes where a key has one), grown on demand."""

    def __init__(self, d, kbd):
        self.d, self.kbd, self.t0, self.held = d, kbd, time.monotonic(), 0
        self.codes = {**US, **ASCII}  # keysym -> evdev code; the rest get free codes
        for name in ['ISO_Left_Tab'] + [f'U{c:04X}' for c in range(0x21, 0x7f)]:
            self.free(name)
        self.upload()

    def ms(self):
        return int((time.monotonic() - self.t0) * 1000) & 0xffffffff

    def free(self, name):
        if name not in self.codes:
            used = set(self.codes.values())
            self.codes[name] = next(c for c in range(1, 248) if c not in used)

    def upload(self):
        top = max(self.codes.values()) + 8
        codes = ''.join(f'<C{c}> = {c + 8};' for c in sorted(set(self.codes.values())))
        by = {}
        for name, c in self.codes.items():
            by.setdefault(c, name)  # Prior/Page_Up share a key: the first name
        syms = ''.join(f'key <C{c}> {{[{n}, {SHIFT_OF[n]}]}};' if n in SHIFT_OF
                       else f'key <C{c}> {{[{n}]}};' for c, n in sorted(by.items()))
        text = (f'xkb_keymap {{ xkb_keycodes "v" {{ minimum = 8; maximum = {top}; {codes} }};'
                ' xkb_types "v" { include "complete" };'
                ' xkb_compatibility "v" { include "complete" };'
                f' xkb_symbols "v" {{ {syms} }}; }};\n').encode() + b'\0'
        fd = os.memfd_create('vkeyboard-keymap')
        os.write(fd, text)
        self.kbd.keymap(1, fd, len(text))  # 1: XKB_V1
        self.d.roundtrip()
        os.close(fd)
        time.sleep(0.12)  # the client compiles the new keymap before the next key (wtype -s 120)

    def code(self, name):
        if not re.fullmatch(r'[A-Za-z0-9_]+', name):
            raise ValueError(f'bad keysym name {name!r}')
        if name not in self.codes:
            self.free(name)
            self.upload()
        return self.codes[name]

    def mods(self, mask):
        self.kbd.modifiers(mask | self.held, 0, 0, 0)
        self.d.roundtrip()

    def tap(self, name, mask=0):
        if name in BASE_OF:
            name, mask = BASE_OF[name], mask | MODS['shift']
        code = self.code(name)
        if mask:
            self.mods(mask)
        for state in (1, 0):
            self.kbd.key(self.ms(), code, state)
            self.d.roundtrip()
            time.sleep(0.004)  # a press and its release apart, so a repeated key isn't dropped
        if mask:
            self.mods(0)


def char_name(ch):
    if ch.isascii() and ch.isupper():
        return ch
    if ch in SHIFTED_CHARS:
        return SHIFTED_CHARS[ch]
    if ch.isascii() and (ch.isalnum()):
        return ch
    return CHAR_NAMES.get(ch) or ('space' if ch == ' ' else f'U{ord(ch):04X}')


def mask_of(names):
    m = 0
    for n in names:
        if n.lower() not in MODS:
            raise ValueError(f'unknown modifier {n!r}')
        m |= MODS[n.lower()]
    return m


def run(k, cmd, timers):
    op = cmd.get('op')
    if op == 'type':
        for ch in cmd['text']:
            k.tap(char_name(ch))
            time.sleep(cmd.get('delay', 8) / 1000)
    elif op == 'key':
        k.tap(cmd['key'], mask_of(cmd.get('mods', [])))
    elif op == 'hold':
        mask = mask_of(cmd.get('mods', []))
        k.held |= mask
        k.mods(0)
        k.tap(cmd['key'])
        timers.append((time.monotonic() + float(cmd['secs']), mask, None))
    elif op == 'press':
        code = k.code(cmd['key'])
        k.kbd.key(k.ms(), code, 1)
        k.d.roundtrip()
        timers.append((time.monotonic() + float(cmd['secs']), 0, code))
    else:
        raise ValueError(f'unknown command {cmd!r}')


def main(sock_path, gen_dir):
    gen_bindings(gen_dir)
    d, kbd = connect()
    k = Keyboard(d, kbd)
    timers = []  # (deadline, mask, key code or None) of held chords and pressed keys
    try:
        os.unlink(sock_path)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(sock_path)
    srv.listen(4)
    print('vkeyboard: ready', flush=True)
    while True:
        wait = max(0, min(t[0] for t in timers) - time.monotonic()) if timers else None
        r, _, _ = select.select([srv, d.get_fd()], [], [], wait)
        now = time.monotonic()
        for t in [x for x in timers if x[0] <= now]:
            timers.remove(t)
            if t[2] is not None:
                k.kbd.key(k.ms(), t[2], 0)
                k.d.roundtrip()
            k.held &= ~t[1]
            for x in timers:
                k.held |= x[1]
            k.mods(0)
        if d.get_fd() in r and d.dispatch(block=True) == -1:
            sys.exit('vkeyboard: the compositor went away')
        if srv in r:
            c, _ = srv.accept()
            with c:
                c.settimeout(60)
                try:
                    run(k, json.loads(c.makefile().readline()), timers)
                    c.sendall(b'ok\n')
                except Exception as e:  # noqa: BLE001 - reported to the caller
                    c.sendall(f'error: {e}\n'.encode())


def send(sock_path, args):
    split = lambda m: [x for x in m.split('+') if x]
    if args[0] == 'type' and len(args) == 2:
        cmd = {'op': 'type', 'text': args[1], 'delay': 8}
    elif args[0] == 'key' and len(args) == 3:
        cmd = {'op': 'key', 'mods': split(args[1]), 'key': args[2]}
    elif args[0] == 'hold' and len(args) == 4:
        cmd = {'op': 'hold', 'mods': split(args[1]), 'key': args[2], 'secs': args[3]}
    elif args[0] == 'press' and len(args) == 3:
        cmd = {'op': 'press', 'key': args[1], 'secs': args[2]}
    else:
        sys.exit(__doc__)
    line = json.dumps(cmd)
    c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    c.settimeout(60)
    c.connect(sock_path)
    c.sendall((line + '\n').encode())
    reply = c.makefile().readline().strip()
    print(reply)
    return 0 if reply == 'ok' else 1


if __name__ == '__main__':
    if len(sys.argv) >= 4 and sys.argv[1] == 'send':
        sys.exit(send(sys.argv[2], sys.argv[3:]))
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
