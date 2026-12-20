//! FTDI devices through the FTDI library (ftd2xx) where it is installed, loaded at run time
//! (re/spec/25-emboss.md sections 16.2 and 21.1): the devices are listed by their descriptions for models with
//! YesFTDI, opened by description at 38400 baud, 8 data bits, 1 stop bit, no parity, and written and read through the
//! library. Without the library the list is empty and nothing is opened.

use bc_core::emboss_out::{Failure, Link};
use libloading::Library;
use std::cell::RefCell;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::{c_char, c_ulong};
use std::sync::OnceLock;

type Handle = *mut c_void;
type CreateList = unsafe extern "system" fn(*mut u32) -> u32;
type Detail = unsafe extern "system" fn(u32, *mut u32, *mut u32, *mut u32, *mut u32, *mut c_char, *mut c_char, *mut Handle) -> u32;
type OpenEx = unsafe extern "system" fn(*mut c_void, u32, *mut Handle) -> u32;
type Close = unsafe extern "system" fn(Handle) -> u32;
type ReadWrite = unsafe extern "system" fn(Handle, *mut c_void, u32, *mut u32) -> u32;
type SetBaud = unsafe extern "system" fn(Handle, c_ulong) -> u32;
type SetData = unsafe extern "system" fn(Handle, u8, u8, u8) -> u32;
type SetFlow = unsafe extern "system" fn(Handle, u16, u8, u8) -> u32;
type SetTimeouts = unsafe extern "system" fn(Handle, u32, u32) -> u32;
type QueueStatus = unsafe extern "system" fn(Handle, *mut u32) -> u32;

const OK: u32 = 0;
const OPEN_BY_SERIAL_NUMBER: u32 = 1;
const OPEN_BY_DESCRIPTION: u32 = 2;

/// The library's file names, the system's own search first; the FTDI installers put it in the system folder on
/// Windows and in /usr/local/lib on Linux and macOS.
const NAMES: &[&str] = if cfg!(windows) {
    &["ftd2xx.dll"]
} else if cfg!(target_os = "macos") {
    &["libftd2xx.dylib", "/usr/local/lib/libftd2xx.dylib"]
} else {
    &["libftd2xx.so", "/usr/local/lib/libftd2xx.so", "libftd2xx.so.1"]
};

fn library() -> Option<&'static Library> {
    static LIB: OnceLock<Option<Library>> = OnceLock::new();
    LIB.get_or_init(|| NAMES.iter().find_map(|n| unsafe { Library::new(n) }.ok())).as_ref()
}

/// A function of the library by name.
fn func<T: Copy>(name: &[u8]) -> Option<T> {
    library().and_then(|l| unsafe { l.get::<T>(name) }.ok().map(|s| *s))
}

thread_local! {
    /// The devices as last listed: they are listed once when the setup sheet opens (spec 25 16.1).
    static DEVICES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Lists the FTDI devices again by their descriptions (FT_CreateDeviceInfoList, then each device's description;
/// FT_GetDeviceInfoList gives the same descriptions). Called when the setup sheet opens.
pub fn refresh() -> Vec<String> {
    let list = list();
    DEVICES.with(|d| *d.borrow_mut() = list.clone());
    list
}

/// The devices as last listed, listing them on first use.
pub fn devices() -> Vec<String> {
    let known = DEVICES.with(|d| d.borrow().clone());
    if known.is_empty() {
        refresh()
    } else {
        known
    }
}

fn list() -> Vec<String> {
    nodes().into_iter().map(|n| n.description).filter(|d| !d.is_empty()).collect()
}

/// One device of the library's list: its flags (bit 0 open), its id (vendor << 16 | product), serial number and
/// description.
struct Node {
    flags: u32,
    id: u32,
    serial: String,
    description: String,
}

fn nodes() -> Vec<Node> {
    let (Some(create), Some(detail)) = (func::<CreateList>(b"FT_CreateDeviceInfoList\0"), func::<Detail>(b"FT_GetDeviceInfoDetail\0")) else {
        return Vec::new();
    };
    let mut n = 0u32;
    if unsafe { create(&mut n) } != OK {
        return Vec::new();
    }
    let text = |b: &mut [c_char]| {
        let last = b.len() - 1;
        b[last] = 0;
        unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned()
    };
    (0..n)
        .filter_map(|i| {
            let (mut flags, mut kind, mut id, mut loc) = (0u32, 0u32, 0u32, 0u32);
            let mut serial = [0 as c_char; 16];
            let mut description = [0 as c_char; 64];
            let mut handle: Handle = std::ptr::null_mut();
            let status = unsafe {
                detail(i, &mut flags, &mut kind, &mut id, &mut loc, serial.as_mut_ptr(), description.as_mut_ptr(), &mut handle)
            };
            (status == OK).then(|| Node { flags, id, serial: text(&mut serial), description: text(&mut description) })
        })
        .collect()
}

/// Whether `name` is one of the listed FTDI devices.
pub fn is_device(name: &str) -> bool {
    bc_core::emboss_setup::is_ftdi(name, &devices())
}

/// An open FTDI device.
pub struct Device {
    handle: Handle,
    write: ReadWrite,
    read: ReadWrite,
    close: Close,
}

// The library's handles may be used from any thread; the Cosmo's is opened on the reader thread and can be taken by
// an embossing job on the main thread.
unsafe impl Send for Device {}

impl Device {
    /// Opens the device described `description` and sets its line (spec 25 21.1); any failure gives the port
    /// message, for an open or a line-setting error alike. The braille keyboard's connection, when it is this
    /// device, is taken over (the reader opens it again once the job has closed it), as the keyboard and the
    /// Typewriter embosser are the one device (spec B31.1).
    pub fn open(description: &str) -> Result<Device, Failure> {
        if let Some(d) = take_cosmo(description) {
            return Ok(d);
        }
        Self::open_by(description, OPEN_BY_DESCRIPTION)
    }

    /// Opens the device named `description` (a description or, by OPEN_BY_SERIAL_NUMBER, a serial number).
    fn open_by(description: &str, by: u32) -> Result<Device, Failure> {
        let (Some(open), Some(write), Some(read), Some(close), Some(baud), Some(data)) = (
            func::<OpenEx>(b"FT_OpenEx\0"),
            func::<ReadWrite>(b"FT_Write\0"),
            func::<ReadWrite>(b"FT_Read\0"),
            func::<Close>(b"FT_Close\0"),
            func::<SetBaud>(b"FT_SetBaudRate\0"),
            func::<SetData>(b"FT_SetDataCharacteristics\0"),
        ) else {
            return Err(Failure::Port);
        };
        let name = CString::new(description.trim()).map_err(|_| Failure::Port)?;
        let mut handle: Handle = std::ptr::null_mut();
        if unsafe { open(name.as_ptr() as *mut c_void, by, &mut handle) } != OK || handle.is_null() {
            return Err(Failure::Port);
        }
        let device = Device { handle, write, read, close };
        // 38400 baud; 8 data bits, 1 stop bit (FT_STOP_BITS_1 = 0), no parity (FT_PARITY_NONE = 0).
        if unsafe { baud(handle, 38400) } != OK || unsafe { data(handle, 8, 0, 0) } != OK {
            return Err(Failure::Port);
        }
        Ok(device)
    }
}

impl Link for Device {
    /// FT_Write until every byte is written. A failed call ends the
    /// job there, so an unplugged embosser gives the port message rather than a program that waits for ever.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        let mut done = 0usize;
        while done < bytes.len() {
            let mut written = 0u32;
            let rest = &bytes[done..];
            let status = unsafe { (self.write)(self.handle, rest.as_ptr() as *mut c_void, rest.len() as u32, &mut written) };
            if status != OK {
                return Err(Failure::Port);
            }
            done += written as usize;
        }
        Ok(())
    }

    /// FT_Read of one byte, asked again until one arrives; a failed call ends the job.
    fn read_byte(&mut self) -> Result<u8, Failure> {
        loop {
            let mut b = 0u8;
            let mut got = 0u32;
            if unsafe { (self.read)(self.handle, &mut b as *mut u8 as *mut c_void, 1, &mut got) } != OK {
                return Err(Failure::Port);
            }
            if got == 1 {
                return Ok(b);
            }
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) };
    }
}

/// Sends a piece of a byte job to the open device `d`, in writes of at most 512 bytes (spec 25 21.2).
pub fn send_piece(d: &mut Device, bytes: &[u8]) -> Result<(), Failure> {
    bytes.chunks(512).try_for_each(|c| d.write_all(c))
}

/// Sends the Typewriter driver's messages to the device described `description`, with the embosser's status check
/// and answer around each (spec 25 21.2).
pub fn send_typewriter(description: &str, messages: &[Vec<u8>]) -> Result<(), Failure> {
    let mut d = Device::open(description)?;
    bc_core::emboss_out::typewriter_send(&mut d, messages)
}

// ------------------------------------------------------------------ the braille keyboard (spec B31)

/// The braille keyboard's open connection and its description, while a Cosmo is connected.
static COSMO: std::sync::Mutex<Option<(String, Device)>> = std::sync::Mutex::new(None);

/// Whether a braille keyboard is connected (the "+" after the Keys number, FUN_007ddbc0).
pub fn keyboard_connected() -> bool {
    COSMO.lock().is_ok_and(|c| c.is_some())
}

fn take_cosmo(description: &str) -> Option<Device> {
    let mut c = COSMO.lock().ok()?;
    if c.as_ref().is_some_and(|(d, _)| d.trim() == description.trim()) {
        c.take().map(|(_, d)| d)
    } else {
        None
    }
}

/// Starts the braille keyboard reader (FUN_007dd290, at program start; no setting turns it on): a thread that looks
/// for the device whose id is the CosmoID setting (vendor << 16 | product, default 0x0403A6A7) every 500 ms while
/// none is connected, opens it by its serial number at 38400 baud, 8N1, no flow control, sends the version command,
/// then reads it byte by byte; each key goes to the main thread (crate::documents::braille_key). The trace lines go
/// to the file the CosmoLog setting names, if any. Nothing starts without the FTDI library.
pub fn start_keyboard() {
    if library().is_none() {
        return;
    }
    let root = crate::settings_store::ROOT;
    let id = crate::settings_store::get(root, "CosmoID").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(bc_core::cosmo::DEFAULT_ID);
    let log_path = crate::settings_store::get(root, "CosmoLog").map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let log = move |line: &str| {
        if let Some(p) = &log_path {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{line}");
            }
        }
    };
    let _ = std::thread::Builder::new().name("CosmoReadingThread".into()).spawn(move || keyboard_loop(id, &log));
}

fn keyboard_loop(id: u32, log: &dyn Fn(&str)) {
    let (Some(flow), Some(timeouts), Some(queue)) =
        (func::<SetFlow>(b"FT_SetFlowControl\0"), func::<SetTimeouts>(b"FT_SetTimeouts\0"), func::<QueueStatus>(b"FT_GetQueueStatus\0"))
    else {
        return;
    };
    let mut reader = bc_core::cosmo::Reader::default();
    loop {
        let connected = keyboard_connected();
        if !connected {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let Some(node) = nodes().into_iter().find(|n| n.flags & 1 == 0 && n.id == id && !n.description.is_empty()) else { continue };
            log(&format!("Found device {:08X} (\"{}\" s/n \"{}\"): Cosmo!", node.id, node.description, node.serial));
            let Ok(mut d) = Device::open_by(&node.serial, OPEN_BY_SERIAL_NUMBER) else { continue };
            let status = unsafe { flow(d.handle, 0, 0, 0) | timeouts(d.handle, 1000, 1000) };
            log(&format!("Cosmo found: opening device connection, ftStatus = {status}"));
            reader = bc_core::cosmo::Reader::default();
            reader.answer = bc_core::cosmo::VERSION_ANSWER;
            if d.write_all(&bc_core::cosmo::command(bc_core::cosmo::VERSION, &[])).is_err() {
                continue;
            }
            if let Ok(mut c) = COSMO.lock() {
                *c = Some((node.description, d));
            }
            // macOS sends the keyboard's keys only with the accessibility permission: the system's prompt on connect.
            wxdragon::call_after(Box::new(|| {
                crate::keyinject::ask_trust();
            }));
            continue;
        }
        // shortcut: the queue is polled every 20 ms where the original waits on the library's event; upgrade if
        // the delay is noticed.
        let byte = {
            let Ok(mut c) = COSMO.lock() else { return };
            let Some((_, d)) = c.as_mut() else { continue };
            let mut waiting = 0u32;
            if unsafe { queue(d.handle, &mut waiting) } != OK {
                log("Unexpected read status: closing device connection");
                *c = None;
                continue;
            }
            if waiting == 0 {
                None
            } else {
                match d.read_byte() {
                    Ok(b) => Some(b),
                    Err(_) => {
                        log("Unexpected read status: closing device connection");
                        *c = None;
                        continue;
                    }
                }
            }
        };
        let Some(b) = byte else {
            std::thread::sleep(std::time::Duration::from_millis(20));
            continue;
        };
        log(&format!("FT_Read() ... ftStatus = 0. dwBytesRead = 1. Data = [ 0x{b:02X} ]"));
        if let bc_core::cosmo::Byte::Key(data) = reader.feed(b) {
            log(&format!("\tkbdData = 0x{data:04X}"));
            wxdragon::call_after(Box::new(move || crate::documents::braille_key(data)));
        }
    }
}
