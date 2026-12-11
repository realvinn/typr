//! A tiny raw-mode terminal layer straight over libc: no crates and no alternate screen.

use std::io;
use std::os::raw::{c_int, c_ulong, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// Opaque `struct termios` storage, big and aligned enough for any Unix libc.
/// We never touch its fields; `cfmakeraw` does the platform-specific work.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct Termios([u8; 256]);

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

#[repr(C)]
#[derive(Default)]
struct WinSize {
    rows: u16,
    cols: u16,
    xpixel: u16,
    ypixel: u16,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod sys {
    pub const TIOCGWINSZ: std::os::raw::c_ulong = 0x5413;
    pub type NFds = std::os::raw::c_ulong;
}
#[cfg(not(any(target_os = "linux", target_os = "android")))]
mod sys {
    pub const TIOCGWINSZ: std::os::raw::c_ulong = 0x4008_7468;
    pub type NFds = std::os::raw::c_uint;
}

const TCSANOW: c_int = 0;
const POLLIN: i16 = 0x1;
const SIGWINCH: c_int = 28;

unsafe extern "C" {
    fn tcgetattr(fd: c_int, t: *mut Termios) -> c_int;
    fn tcsetattr(fd: c_int, action: c_int, t: *const Termios) -> c_int;
    fn cfmakeraw(t: *mut Termios);
    fn isatty(fd: c_int) -> c_int;
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn poll(fds: *mut PollFd, nfds: sys::NFds, timeout: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
}

static ORIGINAL: OnceLock<Termios> = OnceLock::new();
static RESIZED: AtomicBool = AtomicBool::new(false);
static ALT_SCREEN: AtomicBool = AtomicBool::new(false);

extern "C" fn on_winch(_: c_int) {
    RESIZED.store(true, Ordering::Relaxed);
}

pub fn is_tty(fd: c_int) -> bool {
    unsafe { isatty(fd) == 1 }
}

/// Puts stdin in raw mode (no echo, no line buffering, Ctrl-C arrives as a byte).
pub fn enable_raw() -> io::Result<()> {
    let mut t = Termios([0; 256]);
    if unsafe { tcgetattr(0, &mut t) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let _ = ORIGINAL.set(t);
    let mut raw = t;
    unsafe { cfmakeraw(&mut raw) };
    if unsafe { tcsetattr(0, TCSANOW, &raw) } != 0 {
        return Err(io::Error::last_os_error());
    }
    unsafe { signal(SIGWINCH, on_winch) };
    Ok(())
}

/// Switches to the alternate screen (`typr -g`). `restore` switches back, so the shell reappears untouched.
pub fn enter_alt_screen() {
    ALT_SCREEN.store(true, Ordering::Relaxed);
    out(b"\x1b[?1049h");
}

/// Restores the original terminal mode, cursor shape and visibility, and leaves the alternate screen.
/// Safe to call twice.
pub fn restore() {
    if let Some(t) = ORIGINAL.get() {
        unsafe { tcsetattr(0, TCSANOW, t) };
        out(b"\x1b[0m\x1b[?2026l\x1b[0 q\x1b[?25h");
    }
    if ALT_SCREEN.swap(false, Ordering::Relaxed) {
        out(b"\x1b[?1049l");
    }
}

/// Terminal size as (columns, rows).
pub fn size() -> (usize, usize) {
    for fd in [1, 0, 2] {
        let mut ws = WinSize::default();
        if unsafe { ioctl(fd, sys::TIOCGWINSZ, &mut ws as *mut WinSize) } == 0
            && ws.cols > 0
            && ws.rows > 0
        {
            return (ws.cols as usize, ws.rows as usize);
        }
    }
    (80, 24)
}

/// Sleeps until stdin is readable or `timeout_ms` passes (forever if `None`).
/// Returns true when input is ready. A resize signal also wakes it up.
pub fn wait(timeout_ms: Option<u64>) -> bool {
    let mut p = PollFd {
        fd: 0,
        events: POLLIN,
        revents: 0,
    };
    let ms = timeout_ms.map_or(-1, |t| t.min(c_int::MAX as u64) as c_int);
    unsafe { poll(&mut p, 1, ms) > 0 }
}

/// Reads whatever bytes are waiting on stdin. Returns 0 on end of input.
pub fn read_input(buf: &mut [u8]) -> usize {
    loop {
        let n = unsafe { read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n >= 0 {
            return n as usize;
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return 0;
        }
    }
}

/// Writes straight to fd 1: one syscall per frame, no std buffering in between.
pub fn out(mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let n = unsafe { write(1, bytes.as_ptr().cast(), bytes.len()) };
        if n > 0 {
            bytes = &bytes[n as usize..];
        } else if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        } else {
            return;
        }
    }
}

pub fn take_resized() -> bool {
    RESIZED.swap(false, Ordering::Relaxed)
}
