//! The Unix half of the fatal-signal handler: `sigaction` on an alternate stack and a handler of system calls only.
//!
//! Every `unsafe` block here is a call of the C library; each says why it is sound.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use libc::{c_int, c_void};
use meldframe_flight::{BuildInfo, RunId};
use serde_json::json;

use crate::DirStore;
use crate::signal::{SIGNAL_REPORT, SignalError, SignalGuard, TICK};

/// The signals that end a process for a fault of its own.
const SIGNALS: [c_int; 5] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGILL,
    libc::SIGFPE,
    libc::SIGABRT,
];
/// The alternate stack the installing thread gets when it has none: far more than the handler uses.
const STACK_BYTES: usize = 64 * 1024;
/// The most the whole report may be, in bytes: the buffer of the handler.
const REPORT_BYTES: usize = 1024;
/// The room kept for what the handler adds: a tick, a number and a name.
const ROOM: usize = 20 + 20 + 16 + 40;

/// What was formatted at install and is only read in the handler.
struct Preformed {
    /// Where the report is written, under a name that is not a valid file name, and then renamed to `path`, so that the
    /// report is there whole or not at all.
    part: CString,
    path: CString,
    /// `{"schema":1,"kind":"signal","run":"...","tick":` and then the tick follows.
    head: Vec<u8>,
    /// `,"build":{...},"detail":{"number":` and then the number follows.
    middle: Vec<u8>,
}

static STATE: AtomicPtr<Preformed> = AtomicPtr::new(ptr::null_mut());
/// Set by the first thread in the handler; another one waits for the process to die.
static BUSY: AtomicBool = AtomicBool::new(false);

pub(crate) fn install(
    store: &DirStore,
    run: &RunId,
    build: &BuildInfo,
) -> Result<SignalGuard, SignalError> {
    let path = store.run_path(run).join(SIGNAL_REPORT);
    let mut part = path.as_os_str().as_bytes().to_vec();
    part.extend_from_slice(b".part");
    let part = CString::new(part).map_err(|_| SignalError::TooLong)?;
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| SignalError::TooLong)?;
    let head = format!(
        r#"{{"schema":1,"kind":"signal","run":"{}","tick":"#,
        run.as_str()
    )
    .into_bytes();
    let build = json!({"version": build.version, "build": build.build, "platform": build.platform});
    let middle = format!(r#","build":{build},"detail":{{"number":"#).into_bytes();
    if head.len() + middle.len() + ROOM > REPORT_BYTES {
        return Err(SignalError::TooLong);
    }
    let state = Box::into_raw(Box::new(Preformed {
        part,
        path,
        head,
        middle,
    }));
    if STATE
        .compare_exchange(ptr::null_mut(), state, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        // SAFETY: `state` came from `Box::into_raw` just above and was not shared, because the exchange failed.
        drop(unsafe { Box::from_raw(state) });
        return Err(SignalError::AlreadyInstalled);
    }
    if let Err(e) = set_up() {
        STATE.store(ptr::null_mut(), Ordering::Release);
        return Err(e);
    }
    Ok(SignalGuard::new())
}

/// The alternate stack of this thread, if it has none, and the handler for each signal.
fn set_up() -> Result<(), SignalError> {
    // SAFETY: `old` is a plain struct that `sigaltstack` fills in; a null new stack only asks.
    let mut old: libc::stack_t = unsafe { std::mem::zeroed() };
    if unsafe { libc::sigaltstack(ptr::null(), &mut old) } != 0 {
        return Err(SignalError::Os("sigaltstack"));
    }
    if old.ss_flags & libc::SS_DISABLE != 0 {
        // The stack lives as long as the process: the handler may run at any time after this.
        let stack = Box::leak(vec![0u8; STACK_BYTES].into_boxed_slice());
        let new = libc::stack_t {
            ss_sp: stack.as_mut_ptr().cast::<c_void>(),
            ss_flags: 0,
            ss_size: STACK_BYTES,
        };
        // SAFETY: `new` points at a leaked buffer of `STACK_BYTES` bytes.
        if unsafe { libc::sigaltstack(&new, ptr::null_mut()) } != 0 {
            return Err(SignalError::Os("sigaltstack"));
        }
    }
    for sig in SIGNALS {
        // SAFETY: a zeroed `sigaction` is valid (no flags, an empty mask); the handler is an `extern "C"` function that
        // takes the signal number, and the flag says it runs on the alternate stack.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = on_signal as extern "C" fn(c_int) as usize;
        action.sa_flags = libc::SA_ONSTACK;
        unsafe { libc::sigemptyset(&mut action.sa_mask) };
        if unsafe { libc::sigaction(sig, &action, ptr::null_mut()) } != 0 {
            return Err(SignalError::Os("sigaction"));
        }
    }
    Ok(())
}

/// The handler. It calls nothing but `open`, `write`, `close`, `rename`, `pause`, `signal` and `raise`, and a few functions of this file
/// that use no allocation, no lock and no formatting machinery.
extern "C" fn on_signal(sig: c_int) {
    if BUSY.swap(true, Ordering::AcqRel) {
        // Another thread is writing the report and will end the process: wait for that, without spinning.
        loop {
            // SAFETY: `pause` is async-signal-safe and takes no argument.
            unsafe { libc::pause() };
        }
    }
    let state = STATE.load(Ordering::Acquire);
    if !state.is_null() {
        // SAFETY: the pointer is the leaked `Box` of `install`, which is never freed while the handler is installed.
        write_report(unsafe { &*state }, sig);
    }
    // The default action is restored only now, after the report: a second thread that faults while the first writes is
    // held in the loop above and not killed half way. This signal is blocked until the handler returns, so the process
    // dies of it then, as it would have without a handler.
    // SAFETY: `signal` and `raise` are async-signal-safe.
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

fn write_report(state: &Preformed, sig: c_int) {
    let mut buf = [0u8; REPORT_BYTES];
    let mut len = 0;
    let mut digits = [0u8; 20];
    let tick = TICK.load(Ordering::Relaxed);
    for part in [
        state.head.as_slice(),
        number(tick, &mut digits),
        state.middle.as_slice(),
    ] {
        len = push(&mut buf, len, part);
    }
    let mut digits = [0u8; 20];
    for part in [
        number(sig as u64, &mut digits),
        b",\"name\":\"",
        name(sig),
        b"\"},\"recent\":[]}",
    ] {
        len = push(&mut buf, len, part);
    }
    // SAFETY: `part` is a NUL-terminated string that lives as long as the process; the flags refuse a link and the file
    // is private to the person.
    let fd = unsafe {
        libc::open(
            state.part.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            0o600 as libc::c_uint,
        )
    };
    if fd < 0 {
        return;
    }
    let mut done = 0;
    while done < len {
        // SAFETY: `buf[done..len]` is initialised memory of this stack frame.
        let n = unsafe { libc::write(fd, buf[done..len].as_ptr().cast::<c_void>(), len - done) };
        if n <= 0 {
            break;
        }
        done += n as usize;
    }
    // SAFETY: `fd` is the descriptor opened above; both paths are NUL-terminated strings that live as long as the process.
    unsafe {
        libc::close(fd);
        libc::rename(state.part.as_ptr(), state.path.as_ptr());
    }
}

/// Copies `part` to `buf` at `len` and returns the new length; what does not fit is left out.
fn push(buf: &mut [u8], len: usize, part: &[u8]) -> usize {
    let room = buf.len() - len;
    let n = part.len().min(room);
    buf[len..len + n].copy_from_slice(&part[..n]);
    len + n
}

/// `n` in decimal, written at the end of `buf`; the slice that holds it.
fn number(mut n: u64, buf: &mut [u8; 20]) -> &[u8] {
    let mut at = buf.len();
    loop {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            return &buf[at..];
        }
    }
}

fn name(sig: c_int) -> &'static [u8] {
    match sig {
        libc::SIGSEGV => b"SIGSEGV",
        libc::SIGBUS => b"SIGBUS",
        libc::SIGILL => b"SIGILL",
        libc::SIGFPE => b"SIGFPE",
        libc::SIGABRT => b"SIGABRT",
        _ => b"SIGNAL",
    }
}

/// Raises a segmentation fault in this thread, as a fault of the program would: for the forced crash of the shell's tests.
pub(crate) fn raise_segv() {
    // SAFETY: `raise` takes a signal number and nothing else; what follows is the handler, or the default action.
    unsafe { libc::raise(libc::SIGSEGV) };
}
