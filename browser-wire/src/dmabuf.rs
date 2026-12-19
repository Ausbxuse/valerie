//! The dmabuf side channel: frame messages with their fds over a `SOCK_SEQPACKET` pair, and releases.

//! The dmabuf side channel (a `SOCK_SEQPACKET` socketpair beside the pipe): the host
//! sends one [`DmabufMsg`] per painted frame with the buffer's fd as `SCM_RIGHTS`,
//! the app answers with the `seq` of each buffer it has finished with ([`send_release`]).
//!
//! Lifetime (CEF): the planes' fds are valid only inside `OnAcceleratedPaint`, and
//! the texture goes back to CEF's pool when it returns. `sendmsg` duplicates the fd
//! into the app's table inside that call, so the app's copy outlives the callback;
//! the memory behind it is CEF's to recycle (a few textures), so the app must show
//! or copy a frame soon (the compositor holds it as a `wl_buffer`), and the release
//! tells the host the app no longer holds it.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

/// DRM_FORMAT_XRGB8888 / ARGB8888 (little endian BGRA bytes).
pub const FOURCC_XRGB8888: u32 = 0x3432_5258;
pub const FOURCC_ARGB8888: u32 = 0x3432_5241;

/// What a frame is. `kind` 0 the page, 1 a popup (a `<select>`'s list) at `rect`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DmabufMsg {
    pub id: u32,
    pub kind: u32,
    pub w: u32,
    pub h: u32,
    pub stride: u32,
    pub offset: u32,
    pub format: u32,
    pub modifier: u64,
    pub seq: u64,
    /// the popup's x, y, w, h in view device px (kind 1)
    pub rect: [i32; 4],
}

const LEN: usize = 4 * 7 + 8 * 2 + 4 * 4;

impl DmabufMsg {
    pub fn to_bytes(&self) -> [u8; LEN] {
        let mut b = [0u8; LEN];
        let mut o = 0;
        let mut put = |x: &[u8]| {
            b[o..o + x.len()].copy_from_slice(x);
            o += x.len();
        };
        for v in [
            self.id,
            self.kind,
            self.w,
            self.h,
            self.stride,
            self.offset,
            self.format,
        ] {
            put(&v.to_le_bytes());
        }
        put(&self.modifier.to_le_bytes());
        put(&self.seq.to_le_bytes());
        for v in self.rect {
            put(&v.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() != LEN {
            return None;
        }
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        Some(DmabufMsg {
            id: u32_at(0),
            kind: u32_at(4),
            w: u32_at(8),
            h: u32_at(12),
            stride: u32_at(16),
            offset: u32_at(20),
            format: u32_at(24),
            modifier: u64_at(28),
            seq: u64_at(36),
            rect: [
                u32_at(44) as i32,
                u32_at(48) as i32,
                u32_at(52) as i32,
                u32_at(56) as i32,
            ],
        })
    }
}

/// A connected `SOCK_SEQPACKET` pair (both close-on-exec; the caller clears it on
/// the end it passes to the child).
pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as RawFd; 2];
    // SAFETY: plain socketpair(2)
    let r = unsafe {
        libc::socketpair(
            libc::AF_UNIX,
            libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
            0,
            fds.as_mut_ptr(),
        )
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just created
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// A msghdr over `iov` with `ctl` (one fd's cmsg space) as its control buffer.
fn one_fd_msg(iov: &mut libc::iovec, ctl: &mut [u8]) -> libc::msghdr {
    // SAFETY: msghdr is plain data; all zeroes is its empty value
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = iov;
    msg.msg_iovlen = 1;
    msg.msg_control = ctl.as_mut_ptr() as *mut _;
    msg.msg_controllen = ctl.len() as _;
    msg
}

/// Sends `m` with `fd` attached.
pub fn send_frame(sock: RawFd, m: &DmabufMsg, fd: RawFd) -> io::Result<()> {
    let bytes = m.to_bytes();
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr() as *mut _,
        iov_len: bytes.len(),
    };
    // SAFETY: a msghdr over live locals with one cmsg carrying one fd
    unsafe {
        let space = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize;
        let mut ctl = vec![0u8; space];
        let msg = one_fd_msg(&mut iov, &mut ctl);
        let c = libc::CMSG_FIRSTHDR(&msg);
        (*c).cmsg_level = libc::SOL_SOCKET;
        (*c).cmsg_type = libc::SCM_RIGHTS;
        (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
        std::ptr::copy_nonoverlapping(
            &fd as *const RawFd as *const u8,
            libc::CMSG_DATA(c),
            std::mem::size_of::<RawFd>(),
        );
        if libc::sendmsg(sock, &msg, libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The next frame message and its fd (blocking). `Ok(None)` when the peer closed.
pub fn recv_frame(sock: RawFd) -> io::Result<Option<(DmabufMsg, OwnedFd)>> {
    let mut buf = [0u8; 128];
    let mut iov = libc::iovec {
        iov_base: buf.as_mut_ptr() as *mut _,
        iov_len: buf.len(),
    };
    // SAFETY: a msghdr over live locals; the received fd is wrapped at once
    unsafe {
        let space = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize;
        let mut ctl = vec![0u8; space];
        let mut msg = one_fd_msg(&mut iov, &mut ctl);
        let n = loop {
            let n = libc::recvmsg(sock, &mut msg, libc::MSG_CMSG_CLOEXEC);
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break n;
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if n == 0 {
            return Ok(None);
        }
        let mut fd = None;
        let mut c = libc::CMSG_FIRSTHDR(&msg);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                let mut raw: RawFd = -1;
                std::ptr::copy_nonoverlapping(
                    libc::CMSG_DATA(c),
                    &mut raw as *mut RawFd as *mut u8,
                    std::mem::size_of::<RawFd>(),
                );
                if raw >= 0 {
                    fd = Some(OwnedFd::from_raw_fd(raw));
                }
            }
            c = libc::CMSG_NXTHDR(&msg, c);
        }
        let m = DmabufMsg::from_bytes(&buf[..n as usize]);
        match (m, fd) {
            (Some(m), Some(fd)) => Ok(Some((m, fd))),
            _ => Err(io::Error::other("bad dmabuf message")),
        }
    }
}

/// App → host: buffer `seq` is no longer held.
pub fn send_release(sock: RawFd, seq: u64) {
    let b = seq.to_le_bytes();
    // SAFETY: a plain send of 8 bytes
    unsafe {
        libc::send(
            sock,
            b.as_ptr() as *const _,
            b.len(),
            libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
        )
    };
}

/// Host side: the next release (blocking), `None` when the peer closed.
pub fn recv_release(sock: RawFd) -> Option<u64> {
    let mut b = [0u8; 8];
    // SAFETY: a plain recv into a local
    let n = unsafe { libc::recv(sock, b.as_mut_ptr() as *mut _, 8, 0) };
    (n == 8).then(|| u64::from_le_bytes(b))
}

/// The `w` x `h` BGRA rows of a linear dmabuf, packed (`None` if it cannot be mapped).
pub fn read_linear(fd: RawFd, offset: usize, stride: usize, w: usize, h: usize) -> Option<Vec<u8>> {
    const DMA_BUF_IOCTL_SYNC: libc::c_ulong = 0x4008_6200;
    let len = offset + stride * h;
    // SAFETY: a read-only shared mapping of a dmabuf we hold open, unmapped before return
    unsafe {
        let m = libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            fd,
            0,
        );
        if m == libc::MAP_FAILED {
            return None;
        }
        let (start, end): (u64, u64) = (1, 5); // SYNC_START|READ, SYNC_END|READ
        libc::ioctl(fd, DMA_BUF_IOCTL_SYNC, &start as *const u64);
        let mut out = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            out.extend_from_slice(std::slice::from_raw_parts(
                (m as *const u8).add(offset + row * stride),
                w * 4,
            ));
        }
        libc::ioctl(fd, DMA_BUF_IOCTL_SYNC, &end as *const u64);
        libc::munmap(m, len);
        Some(out)
    }
}

#[allow(dead_code)]
fn _unused(f: &impl AsRawFd) {
    let _ = f;
}

#[cfg(test)]
mod dmabuf_tests {
    use super::*;

    #[test]
    fn a_frame_message_round_trips_with_its_fd() {
        let m = DmabufMsg {
            id: 3,
            kind: 1,
            w: 1840,
            h: 2029,
            stride: 7424,
            offset: 0,
            format: FOURCC_XRGB8888,
            modifier: 0,
            seq: 99,
            rect: [10, 20, 300, 200],
        };
        assert_eq!(DmabufMsg::from_bytes(&m.to_bytes()), Some(m));
        let (a, b) = pair().unwrap();
        let f = std::fs::File::open("/dev/null").unwrap();
        use std::os::fd::AsRawFd;
        send_frame(a.as_raw_fd(), &m, f.as_raw_fd()).unwrap();
        let (got, fd) = recv_frame(b.as_raw_fd()).unwrap().unwrap();
        assert_eq!(got, m);
        assert!(fd.as_raw_fd() >= 0 && fd.as_raw_fd() != f.as_raw_fd());
        send_release(b.as_raw_fd(), 99);
        assert_eq!(recv_release(a.as_raw_fd()), Some(99));
    }
}
