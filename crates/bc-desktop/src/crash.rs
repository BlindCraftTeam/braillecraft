//! What happens when the program stops on an error of its own (plan line B48). The reference writes a minidump to the
//! temporary folder, says where, and offers a copy on the Desktop. BrailleCraft writes a text report
//! (bc_core::crash) for a Rust panic, for a fault in the C and C++ code (wxWidgets, the system's libraries) and for
//! abort(); on Windows a fault gets a minidump beside it.
//!
//! The message box is shown by the program started again (`--crash-report`), not by the one that failed: its windows
//! would still take events while the box is open, with its state half changed. On Linux the new run takes the failed
//! one's place (exec), so a Flatpak or AppImage, which ends with its first process, stays until the box is answered.
//! Both end with exit code 3, as the reference does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use bc_core::crash::{copy_beside, details, heading, is_guarded, FILE_NAME};
use wxdragon::prelude::*;

const OPTION: &str = "--crash-report";
const EXIT_CODE: i32 = 3;

/// The last menu command, for the report.
static COMMAND: AtomicI32 = AtomicI32::new(0);
/// No box: a command line run told to ask nothing, or a build check.
static NO_BOX: AtomicBool = AtomicBool::new(false);
/// A crash is being handled; a second one ends the program with nothing more.
static HANDLING: AtomicBool = AtomicBool::new(false);
static PREPARED: OnceLock<Prepared> = OnceLock::new();
/// The name of a thread that does work the main one waits for (crate::wait), and what its panic had to say.
pub const WORK: &str = "work";
static WORK_REPORT: Mutex<Option<String>> = Mutex::new(None);

/// What a crash needs, made while all is well.
struct Prepared {
    program: PathBuf,
    report: PathBuf,
    heading: String,
    #[cfg(unix)]
    c: unix::Prepared,
}

pub fn command(id: i32) {
    COMMAND.store(id, Ordering::Relaxed);
}

pub fn no_box() {
    NO_BOX.store(true, Ordering::Relaxed);
}

/// Watches for crashes from here on.
pub fn watch() {
    let Ok(program) = std::env::current_exe() else { return };
    // In a Flatpak the temporary folder goes with the program; its cache folder is on the computer itself.
    let folder = std::env::var_os("FLATPAK_ID").and_then(|_| std::env::var_os("XDG_CACHE_HOME")).map_or_else(std::env::temp_dir, PathBuf::from);
    let report = folder.join(FILE_NAME);
    if ["BC_LAYOUT_CHECK", "BC_LAYOUT_SHOW", "BC_LAYOUT_RUN", "BC_LAYOUT_TABS"].iter().any(|v| std::env::var_os(v).is_some()) {
        no_box();
    }
    let prepared = Prepared {
        heading: heading(env!("CARGO_PKG_VERSION"), &crate::commands::build_date(), &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)),
        #[cfg(unix)]
        c: unix::Prepared::new(&program, &report),
        program,
        report,
    };
    if PREPARED.set(prepared).is_err() {
        return;
    }
    let main = std::thread::current().id();
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        usual(info);
        // A panic taken as an answer, or on a thread of its own (a scan being read, the update check), leaves the
        // program running.
        let thread = std::thread::current();
        let work = thread.name() == Some(WORK);
        if is_guarded() || !(work || thread.id() == main) {
            return;
        }
        if !work && HANDLING.swap(true, Ordering::SeqCst) {
            end();
        }
        let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned());
        let place = info.location().map(|l| l.to_string()).unwrap_or_default();
        let calls = std::backtrace::Backtrace::force_capture().to_string();
        let text = details(bc_core::ebraille::utc_now(), &command_text(), &message.unwrap_or_default(), &place, &calls);
        if work {
            *WORK_REPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
            return;
        }
        finish(&text, None);
    }));
    #[cfg(unix)]
    unix::watch();
    #[cfg(windows)]
    windows::watch();
    // A crash to order, to see that all this works: "panic", "fault", "abort", "stack" (one that
    // runs full) or "work" (a panic in work on its own thread, crate::wait), once the window is up.
    if let Ok(kind) = std::env::var("BC_CRASH") {
        CRASH_TO_ORDER.set(kind).ok();
    }
}

/// The work the main thread waited for has panicked: a crash of the program, or, where a panic is taken as an answer,
/// a panic of this thread.
pub fn work_stopped(stopped: Box<dyn std::any::Any + Send>) -> ! {
    let report = WORK_REPORT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(text) = report.filter(|_| !is_guarded()) {
        if HANDLING.swap(true, Ordering::SeqCst) {
            end();
        }
        finish(&text, None);
    }
    std::panic::resume_unwind(stopped)
}

static CRASH_TO_ORDER: OnceLock<String> = OnceLock::new();

/// Called once the window is up: the crash BC_CRASH asks for.
pub fn crash_to_order() {
    extern "C" {
        fn abort() -> !;
    }
    match CRASH_TO_ORDER.get().map(String::as_str) {
        Some("panic") => panic!("a crash to order"),
        Some("fault") => unsafe { std::ptr::null_mut::<u8>().wrapping_add(8).write_volatile(1) },
        Some("abort") => unsafe { abort() },
        Some("work") => crate::wait::run("BrailleCraft", "Failing...", || panic!("a crash to order, in work")),
        Some("stack") => {
            #[allow(unconditional_recursion)]
            fn deeper(n: &[u8; 4096]) -> u8 {
                deeper(&std::hint::black_box([n[0]; 4096])) + n[1]
            }
            std::hint::black_box(deeper(&[0; 4096]));
        }
        _ => {}
    }
}

fn command_text() -> String {
    let id = COMMAND.load(Ordering::Relaxed);
    match bc_core::command_table::COMMANDS.iter().find(|c| c.id == id) {
        Some(c) => format!("{id} ({}, {})", c.menu, c.label),
        None if id == 0 => String::new(),
        None => id.to_string(),
    }
}

/// Writes the report, starts the program again to say so, and ends this one.
fn finish(text: &str, dump: Option<&Path>) -> ! {
    if let Some(p) = PREPARED.get() {
        let written = write_new(&p.report, &format!("{}{text}", p.heading));
        match &written {
            Ok(()) => eprintln!("BrailleCraft: a crash report was written to {}", p.report.display()),
            Err(e) => eprintln!("BrailleCraft: no crash report could be written to {}: {e}", p.report.display()),
        }
        if !NO_BOX.load(Ordering::Relaxed) {
            let mut again = std::process::Command::new(&p.program);
            again.arg(OPTION);
            if written.is_ok() {
                again.arg(&p.report);
                again.args(dump);
            }
            start(again);
        }
    }
    end();
}

/// A file of this name made new, for this user only: an old report is taken away first, and what someone else has
/// put in the temporary folder under the name is not written through.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(text.as_bytes())
}

#[cfg(target_os = "linux")]
fn start(mut again: std::process::Command) {
    use std::os::unix::process::CommandExt;
    let _ = again.exec();
}

#[cfg(target_os = "macos")]
fn start(mut again: std::process::Command) {
    let _ = again.spawn();
}

#[cfg(windows)]
fn start(mut again: std::process::Command) {
    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }
    // The new run may put its box in front, as this one could.
    if let Ok(child) = again.spawn() {
        unsafe { AllowSetForegroundWindow(child.id()) };
    }
}

/// Ends the program at once: nothing of it runs any more, as its state cannot be trusted.
fn end() -> ! {
    #[cfg(unix)]
    unsafe {
        libc::_exit(EXIT_CODE)
    }
    #[cfg(windows)]
    windows::end()
}

/// The reports the command line gives after --crash-report (none when the report could not be written), or None when
/// the program was not started to say so.
pub fn asked() -> Option<Vec<PathBuf>> {
    let mut args = std::env::args_os().skip(1);
    (args.next()? == OPTION).then(|| args.map(PathBuf::from).collect())
}

/// Says that the program stopped, and where the report is, and puts a copy on the Desktop when asked to.
pub fn tell(reports: Vec<PathBuf>) -> ! {
    crate::set_program_name();
    let _ = wxdragon::main(move |_| {
        crate::ui_language::start();
        let frame = Frame::builder().with_title("BrailleCraft").build();
        let show = |text: &str, style: MessageDialogStyle| MessageDialog::builder(&frame, text, &bc_core::tr!("BrailleCraft Crash Report")).with_style(style).build().show_modal();
        let stopped = bc_core::tr!("BrailleCraft has stopped because of an error in the program.");
        match reports.first() {
            None => {
                show(&format!("{stopped}\n{}", bc_core::tr!("No crash report could be written.")), MessageDialogStyle::OK | MessageDialogStyle::IconError);
            }
            Some(first) => {
                let text = format!("{stopped}\n{}", bc_core::tr!("A crash report was written to: {}\nWould you like a copy on your Desktop?", first.display()));
                if show(&text, MessageDialogStyle::YesNo | MessageDialogStyle::IconError) == wxdragon::id::ID_YES {
                    let desktop = desktop();
                    for r in &reports {
                        if let Err(e) = copy_beside(r, &desktop) {
                            show(&bc_core::tr!("The crash report could not be copied to {}: {e}", desktop.display(), e), MessageDialogStyle::OK | MessageDialogStyle::IconError);
                            break;
                        }
                    }
                }
            }
        }
        std::process::exit(EXIT_CODE);
    });
    std::process::exit(EXIT_CODE);
}

#[cfg(unix)]
fn desktop() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    // The computer's own settings folder, also inside a Flatpak, whose XDG_CONFIG_HOME is the program's.
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty() && std::env::var_os("FLATPAK_ID").is_none());
    let config = config.map_or_else(|| home.join(".config"), PathBuf::from);
    bc_core::crash::desktop_folder(&home, std::fs::read_to_string(config.join("user-dirs.dirs")).ok().as_deref())
}

#[cfg(windows)]
fn desktop() -> PathBuf {
    windows::desktop()
}

/// Faults and abort() on Linux and macOS: the signals they send. A handler may only make a few system calls, so it
/// works with what was prepared and writes the report by hand.
#[cfg(unix)]
mod unix {
    use super::*;
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::os::unix::ffi::OsStrExt;

    pub struct Prepared {
        program: CString,
        report: CString,
        args: [*const c_char; 4],
    }
    // The pointers are into strings that live as long as the program.
    unsafe impl Send for Prepared {}
    unsafe impl Sync for Prepared {}

    impl Prepared {
        pub fn new(program: &Path, report: &Path) -> Prepared {
            let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).unwrap_or_default();
            let (program, report) = (c(program), c(report));
            // CString's text stays where it is when the CString moves.
            let args = [program.as_ptr(), OPTION_C.as_ptr(), report.as_ptr(), std::ptr::null()];
            Prepared { program, report, args }
        }
    }

    const OPTION_C: &std::ffi::CStr = c"--crash-report";
    const SIGNALS: [(c_int, &str); 6] = [
        (libc::SIGSEGV, "SIGSEGV (memory that is not the program's)"),
        (libc::SIGBUS, "SIGBUS (memory that cannot be reached)"),
        (libc::SIGILL, "SIGILL (not a machine instruction)"),
        (libc::SIGFPE, "SIGFPE (arithmetic)"),
        (libc::SIGTRAP, "SIGTRAP (a library stopped the program)"),
        (libc::SIGABRT, "SIGABRT (abort)"),
    ];

    extern "C" {
        static environ: *const *const c_char;
    }

    pub fn watch() {
        unsafe {
            // The first call loads what later calls use, which a handler must not do.
            let mut frames = [std::ptr::null_mut::<c_void>(); 4];
            libc::backtrace(frames.as_mut_ptr(), 4);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as *const () as usize;
            // On the stack of its own Rust gives each thread, so a full stack is reported too.
            action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
            libc::sigemptyset(&mut action.sa_mask);
            for (signal, _) in SIGNALS {
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }

    unsafe fn put(file: c_int, text: &[u8]) {
        libc::write(file, text.as_ptr() as *const c_void, text.len());
    }

    /// `n` in base 10 or 16, with no memory asked for.
    unsafe fn put_number(file: c_int, mut n: usize, base: usize) {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        loop {
            at -= 1;
            digits[at] = b"0123456789abcdef"[n % base];
            n /= base;
            if n == 0 || at == 0 {
                break;
            }
        }
        put(file, &digits[at..]);
    }

    unsafe extern "C" fn on_signal(signal: c_int, info: *mut libc::siginfo_t, _: *mut c_void) {
        let Some(p) = PREPARED.get() else { libc::_exit(EXIT_CODE) };
        if HANDLING.swap(true, Ordering::SeqCst) {
            libc::_exit(EXIT_CODE);
        }
        libc::unlink(p.c.report.as_ptr());
        let file = libc::open(p.c.report.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC, 0o600 as libc::c_uint);
        if file >= 0 {
            put(file, p.heading.as_bytes());
            put(file, b"Last menu command: ");
            put_number(file, COMMAND.load(Ordering::Relaxed).max(0) as usize, 10);
            put(file, b"\nError: ");
            let name = SIGNALS.iter().find(|(s, _)| *s == signal).map_or("a signal", |(_, n)| n);
            put(file, name.as_bytes());
            if matches!(signal, libc::SIGSEGV | libc::SIGBUS) && !info.is_null() {
                put(file, b"\nAddress: 0x");
                put_number(file, (*info).si_addr() as usize, 16);
            }
            put(file, b"\n\nCalls:\n");
            let mut frames = [std::ptr::null_mut::<c_void>(); 128];
            let n = libc::backtrace(frames.as_mut_ptr(), frames.len() as c_int);
            libc::backtrace_symbols_fd(frames.as_ptr(), n, file);
            libc::close(file);
        }
        if !NO_BOX.load(Ordering::Relaxed) {
            // The new run starts with the signals as they were.
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            let mut args = p.c.args;
            if file < 0 {
                args[2] = std::ptr::null();
            }
            if cfg!(target_os = "linux") || libc::fork() == 0 {
                libc::execve(p.c.program.as_ptr(), args.as_ptr(), environ);
            }
        }
        libc::_exit(EXIT_CODE);
    }
}

/// Faults and abort() on Windows: the unhandled exception filter, which writes a minidump with the system's
/// dbghelp.dll as the reference does, and the C library's SIGABRT.
#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *mut Record,
        address: *mut c_void,
        // The number of parameters and the parameters follow.
    }
    #[repr(C)]
    struct Pointers {
        record: *mut Record,
        context: *mut c_void,
    }
    #[repr(C, packed(4))]
    struct DumpException {
        thread: u32,
        pointers: *mut Pointers,
        client_pointers: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetUnhandledExceptionFilter(filter: unsafe extern "system" fn(*mut Pointers) -> i32) -> *mut c_void;
        fn SetThreadStackGuarantee(bytes: *mut u32) -> i32;
        fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFolderPathW(owner: *mut c_void, folder: i32, token: *mut c_void, flags: u32, path: *mut u16) -> i32;
    }
    extern "C" {
        fn signal(signal: i32, handler: extern "C" fn(i32)) -> usize;
    }
    const SIGABRT: i32 = 22;
    const STACK_FULL: u32 = 0xC000_00FD;

    pub fn watch() {
        unsafe {
            // Room on the main thread for the start of `on_fault` when the stack is full.
            let mut room: u32 = 64 * 1024;
            SetThreadStackGuarantee(&mut room);
            SetUnhandledExceptionFilter(on_fault);
            signal(SIGABRT, on_abort);
        }
    }

    pub fn end() -> ! {
        unsafe { TerminateProcess(GetCurrentProcess(), EXIT_CODE as u32) };
        std::process::exit(EXIT_CODE)
    }

    fn report(error: &str, place: &str, dump: Option<PathBuf>) -> ! {
        let calls = std::backtrace::Backtrace::force_capture().to_string();
        finish_with(error, place, &calls, dump)
    }

    fn finish_with(error: &str, place: &str, calls: &str, dump: Option<PathBuf>) -> ! {
        finish(&details(bc_core::ebraille::utc_now(), &command_text(), error, place, calls), dump.as_deref());
    }

    extern "C" fn on_abort(_: i32) {
        if HANDLING.swap(true, Ordering::SeqCst) {
            end();
        }
        report("abort", "", write_dump(std::ptr::null_mut(), unsafe { GetCurrentThreadId() }));
    }

    unsafe extern "system" fn on_fault(p: *mut Pointers) -> i32 {
        if HANDLING.swap(true, Ordering::SeqCst) {
            end();
        }
        let (code, address) = match p.as_ref().and_then(|p| p.record.as_ref()) {
            Some(r) => (r.code, r.address as usize),
            None => (0, 0),
        };
        let base = GetModuleHandleW(std::ptr::null()) as usize;
        let error = match code {
            0xC000_0005 => "memory that is not the program's (0xC0000005)".into(),
            STACK_FULL => "the stack is full (0xC00000FD)".into(),
            c => format!("exception 0x{c:08X}"),
        };
        let place = format!("0x{address:X} (the program is loaded at 0x{base:X})");
        if code == STACK_FULL {
            // The report needs more stack than is left here, so another thread writes it. The calls are in the dump.
            let (p, thread) = (p as usize, GetCurrentThreadId());
            let writer = std::thread::Builder::new().spawn(move || finish_with(&error, &place, "in the dump", write_dump(p as *mut Pointers, thread)));
            if let Ok(writer) = writer {
                let _ = writer.join();
            }
            end();
        }
        report(&error, &place, write_dump(p, GetCurrentThreadId()))
    }

    /// The minidump beside the report, of the normal kind, with the fault of `thread` when there is one.
    fn write_dump(p: *mut Pointers, thread: u32) -> Option<PathBuf> {
        type Write = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, i32, *const DumpException, *const c_void, *const c_void) -> i32;
        const FROM_SYSTEM_FOLDER: u32 = 0x800;
        let path = PREPARED.get()?.report.with_file_name("braillecraft.mdmp");
        let name: Vec<u16> = "dbghelp.dll\0".encode_utf16().collect();
        unsafe {
            let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), FROM_SYSTEM_FOLDER);
            if library.is_null() {
                return None;
            }
            let write = GetProcAddress(library, c"MiniDumpWriteDump".as_ptr() as *const u8);
            if write.is_null() {
                return None;
            }
            let write: Write = std::mem::transmute(write);
            let file = std::fs::File::create(&path).ok()?;
            let e = DumpException { thread, pointers: p, client_pointers: 0 };
            let exception = if p.is_null() { std::ptr::null() } else { &e as *const DumpException };
            let ok = write(GetCurrentProcess(), GetCurrentProcessId(), file.as_raw_handle() as *mut c_void, 0, exception, std::ptr::null(), std::ptr::null()) != 0;
            drop(file);
            if !ok {
                let _ = std::fs::remove_file(&path);
            }
            ok.then_some(path)
        }
    }

    pub fn desktop() -> PathBuf {
        const DESKTOP: i32 = 0x10;
        let mut path = [0u16; 260];
        if unsafe { SHGetFolderPathW(std::ptr::null_mut(), DESKTOP, std::ptr::null_mut(), 0, path.as_mut_ptr()) } == 0 {
            let n = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            return PathBuf::from(OsString::from_wide(&path[..n]));
        }
        std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Desktop")
    }
}
