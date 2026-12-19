#!/usr/bin/env python3
# Every presented frame of a strip of the screen, for scripts/smooth: wlr-screencopy of a region
# of the output into a linear GPU buffer (dmabuf: sway's copy into shared memory reads the GPU back
# synchronously and halves a 240 Hz app's frame rate), each copy asked for again as soon as the last
# is ready, kept as a narrow grey image with the compositor's presentation time.
#   framecap.py GEN_DIR OUT X Y W H SECONDS   the region in logical px; OUT an .npz (t ns, frames)
# Prints "ready" once the first frame is in. Bindings come from pywayland's scanner into GEN_DIR
# (VALERIE_WAYLAND_XML, VALERIE_SCREENCOPY_XML, VALERIE_DMABUF_XML); libgbm from VALERIE_GBM.
import ctypes, os, select, sys, time

import numpy as np

STEP = 4  # every 4th pixel column of the strip: enough to tell lines of text apart
# Buffers in turn: each is read LAG frames after its copy, when the GPU has finished it (mapping
# one just copied waits for the GPU, up to 20 ms behind a busy app's frames).
LAG = int(os.environ.get('FRAMECAP_LAG', '8'))
RING = LAG + 2
USE_RENDERING, USE_LINEAR, TRANSFER_READ = 1 << 2, 1 << 4, 1


def gen_bindings(gen_dir):
    out = os.path.join(gen_dir, 'capproto')
    if not os.path.exists(os.path.join(out, 'linux_dmabuf_v1.py')):
        from pywayland.scanner.protocol import Protocol
        xmls = [os.environ[k] for k in ('VALERIE_WAYLAND_XML', 'VALERIE_SCREENCOPY_XML', 'VALERIE_DMABUF_XML')]
        protos = [Protocol.parse_file(x) for x in xmls]
        imports = {i.name: p.name for p in protos for i in p.interface}
        os.makedirs(out, exist_ok=True)
        for p in protos:
            p.output(out, dict(imports))
    sys.path.insert(0, gen_dir)


def gbm():
    lib = ctypes.CDLL(os.environ['VALERIE_GBM'])
    vp, u32 = ctypes.c_void_p, ctypes.c_uint32
    lib.gbm_create_device.restype = vp
    lib.gbm_bo_create.restype = vp
    lib.gbm_bo_create.argtypes = [vp, u32, u32, u32, u32]
    lib.gbm_bo_get_fd.argtypes = [vp]
    lib.gbm_bo_get_stride.argtypes = [vp]
    lib.gbm_bo_get_stride.restype = u32
    lib.gbm_bo_get_modifier.argtypes = [vp]
    lib.gbm_bo_get_modifier.restype = ctypes.c_uint64
    lib.gbm_bo_map.restype = vp
    lib.gbm_bo_map.argtypes = [vp, u32, u32, u32, u32, u32, ctypes.POINTER(u32), ctypes.POINTER(vp)]
    lib.gbm_bo_unmap.argtypes = [vp, vp]
    dev = lib.gbm_create_device(os.open('/dev/dri/renderD128', os.O_RDWR))
    return lib, dev


def main(gen_dir, out, x, y, w, h, seconds):
    gen_bindings(gen_dir)
    from pywayland.client import Display
    from capproto.wayland import WlOutput
    from capproto.wlr_screencopy_unstable_v1 import ZwlrScreencopyManagerV1
    from capproto.linux_dmabuf_v1 import ZwpLinuxDmabufV1
    lib, dev = gbm()

    g = {}
    d = Display()
    d.connect()
    reg = d.get_registry()

    def on_global(reg, name, iface, ver):
        if iface == 'wl_output' and 'output' not in g:
            g['output'] = reg.bind(name, WlOutput, 1)
        elif iface == 'zwp_linux_dmabuf_v1':
            g['dmabuf'] = reg.bind(name, ZwpLinuxDmabufV1, 3)
        elif iface == 'zwlr_screencopy_manager_v1':
            g['mgr'] = reg.bind(name, ZwlrScreencopyManagerV1, min(ver, 3))
    reg.dispatcher['global'] = on_global
    d.roundtrip()
    bufs, frames, times, pending = {}, [], [], []
    st = {'fail': 0, 'n': 0}
    end = time.monotonic() + seconds

    def dma_buffer(fmt, bw, bh):
        key = (fmt, bw, bh, st['n'] % RING)
        if key not in bufs:
            bo = lib.gbm_bo_create(dev, bw, bh, fmt, USE_RENDERING | USE_LINEAR)
            if not bo:
                sys.exit('framecap: no linear buffer')
            fd, stride, mod = lib.gbm_bo_get_fd(bo), lib.gbm_bo_get_stride(bo), lib.gbm_bo_get_modifier(bo)
            params = g['dmabuf'].create_params()
            params.add(fd, 0, 0, stride, mod >> 32, mod & 0xffffffff)
            bufs[key] = (params.create_immed(bw, bh, fmt, 0), bo, bw, bh, params)
        return bufs[key]

    def read(bo, bw, bh):
        stride, data = ctypes.c_uint32(), ctypes.c_void_p()
        ptr = lib.gbm_bo_map(bo, 0, 0, bw, bh, TRANSFER_READ, ctypes.byref(stride), ctypes.byref(data))
        raw = np.ctypeslib.as_array(ctypes.cast(ptr, ctypes.POINTER(ctypes.c_uint8)), (bh * stride.value,))
        px = raw.reshape(bh, stride.value)[:, 1:bw * 4:4 * STEP].copy()  # green of every STEP-th column
        lib.gbm_bo_unmap(bo, data)
        return px

    def request():
        f = g['mgr'].capture_output_region(0, g['output'], x, y, w, h)
        g['frame'] = f  # held: a proxy Python collects stops its events
        cur = {}

        def on_dmabuf(f, fmt, bw, bh):
            cur['spec'] = (fmt, bw, bh)

        def on_buffer_done(f):
            cur['b'] = dma_buffer(*cur['spec'])
            st['n'] += 1
            f.copy_with_damage(cur['b'][0])

        def on_ready(f, hi, lo, ns):
            _, bo, bw, bh, _ = cur['b']
            t = ((hi << 32) | lo) * 1_000_000_000 + ns
            f.destroy()
            if time.monotonic() < end:
                request()  # the next one first: the next frame comes within a refresh
            if not times:
                print('ready', flush=True)
            pending.append((bo, bw, bh))
            times.append(t)
            while len(pending) > LAG:
                frames.append(read(*pending.pop(0)))

        def on_failed(f):
            st['fail'] += 1
            f.destroy()
            if time.monotonic() < end:
                request()
        f.dispatcher['linux_dmabuf'] = on_dmabuf
        f.dispatcher['buffer_done'] = on_buffer_done
        f.dispatcher['ready'] = on_ready
        f.dispatcher['failed'] = on_failed
        d.flush()
    request()
    # A still screen sends no frame: the wait for one is ended by the clock.
    fd = d.get_fd()
    while time.monotonic() < end + 0.3:
        d.dispatch(block=False)
        d.flush()
        if select.select([fd], [], [], 0.05)[0]:
            d.read()
            d.dispatch(block=False)
    frames.extend(read(*b) for b in pending)
    np.savez_compressed(out, t=np.array(times, np.int64), frames=np.array(frames))
    print(f'framecap: {len(frames)} frames, {st["fail"]} failed', file=sys.stderr, flush=True)
    os._exit(0)  # pywayland's teardown of live proxies crashes


if __name__ == '__main__':
    a = sys.argv[1:]
    main(a[0], a[1], *map(int, a[2:6]), float(a[6]))
