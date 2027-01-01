//! Where an embossing job's bytes go (re/spec/25-emboss.md section 5): a file, a port (parallel, serial or USB
//! printer device), a printer queue that takes the bytes as they are, or an embosser on the network (emboss_net). The file holds exactly the bytes a port
//! would get. How ports and printer queues are reached on Linux and
//! macOS is BrailleCraft's own choice (spec 25 section 6).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command, Stdio};

use crate::emboss_net::{Connection, Keep};

/// Serial port settings of an embosser setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serial {
    pub baud: u32,
    /// 0 none, 1 even, 2 odd, 3 mark.
    pub parity: usize,
    pub data_bits: u32,
    pub stop_bits: u32,
    /// 0 hardware (RTS/CTS), 1 software (XON/XOFF), 2 none.
    pub handshaking: usize,
    /// The model's serial port block for this handshaking (HardwareDCB for hardware, SoftwareDCB for software;
    /// none otherwise), as name = value lines.
    pub block: Vec<(String, String)>,
}

/// The serial port's control settings a job sets (spec A17.10), by the names of the Windows DCB: the RTS and DTR
/// line control (0 disable, 1 enable, 2 handshake, 3 toggle for RTS), output flow by CTS and by DSR, XON/XOFF flow
/// on input and on output, and the other DCB flags a model's block may name, with the XON/XOFF limits and
/// characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dcb {
    pub binary: bool,
    pub parity_check: bool,
    pub outx_cts_flow: bool,
    pub outx_dsr_flow: bool,
    pub dtr_control: u8,
    pub dsr_sensitivity: bool,
    pub tx_continue_on_xoff: bool,
    pub out_x: bool,
    pub in_x: bool,
    pub error_char: bool,
    pub null: bool,
    pub rts_control: u8,
    pub abort_on_error: bool,
    pub xon_lim: u16,
    pub xoff_lim: u16,
    pub xon_char: u8,
    pub xoff_char: u8,
}

/// The control settings for `serial` (spec A17.10): binary mode, XON/XOFF limits 0x800 and 0x200; hardware
/// handshaking RTS and DTR by handshake with output flow by CTS and by DSR; software handshaking RTS and DTR enabled,
/// XON/XOFF on input and output with the characters 0x11 and 0x13; no handshaking everything off. Then the lines of
/// the model's block (`serial.block`) over them: TRUE and FALSE, a number, or for the line controls Disable, Enable,
/// Handshake and Toggle, without regard to case; a name or value not known is passed over.
pub fn dcb_for(serial: &Serial) -> Dcb {
    let mut d = Dcb {
        binary: true,
        parity_check: false,
        outx_cts_flow: false,
        outx_dsr_flow: false,
        dtr_control: 0,
        dsr_sensitivity: false,
        tx_continue_on_xoff: false,
        out_x: false,
        in_x: false,
        error_char: false,
        null: false,
        rts_control: 0,
        abort_on_error: false,
        xon_lim: 0x800,
        xoff_lim: 0x200,
        xon_char: 0x11,
        xoff_char: 0x13,
    };
    match serial.handshaking {
        0 => {
            (d.rts_control, d.dtr_control) = (2, 2);
            (d.outx_cts_flow, d.outx_dsr_flow) = (true, true);
        }
        1 => {
            (d.rts_control, d.dtr_control) = (1, 1);
            (d.in_x, d.out_x) = (true, true);
        }
        _ => {}
    }
    for (name, value) in &serial.block {
        let v = value.trim().to_ascii_lowercase();
        let number = match v.as_str() {
            "true" | "enable" => Some(1),
            "false" | "disable" => Some(0),
            "handshake" => Some(2),
            "toggle" => Some(3),
            n => n.strip_prefix("0x").map_or_else(|| n.parse::<u32>().ok(), |h| u32::from_str_radix(h, 16).ok()),
        };
        let Some(n) = number else { continue };
        let on = n != 0;
        match name.trim().to_ascii_lowercase().as_str() {
            "fbinary" => d.binary = on,
            "fparity" => d.parity_check = on,
            "foutxctsflow" => d.outx_cts_flow = on,
            "foutxdsrflow" => d.outx_dsr_flow = on,
            "fdtrcontrol" => d.dtr_control = (n & 3) as u8,
            "fdsrsensitivity" => d.dsr_sensitivity = on,
            "ftxcontinueonxoff" => d.tx_continue_on_xoff = on,
            "foutx" => d.out_x = on,
            "finx" => d.in_x = on,
            "ferrorchar" => d.error_char = on,
            "fnull" => d.null = on,
            "frtscontrol" => d.rts_control = (n & 3) as u8,
            "fabortonerror" => d.abort_on_error = on,
            "xonlim" => d.xon_lim = n as u16,
            "xofflim" => d.xoff_lim = n as u16,
            "xonchar" => d.xon_char = n as u8,
            "xoffchar" => d.xoff_char = n as u8,
            _ => {}
        }
    }
    d
}

impl Dcb {
    /// The DCB flag word with these settings put in, the bits they do not cover kept from `old`.
    pub fn bits(&self, old: u32) -> u32 {
        let b = |on: bool, at: u32| u32::from(on) << at;
        let set = b(self.binary, 0)
            | b(self.parity_check, 1)
            | b(self.outx_cts_flow, 2)
            | b(self.outx_dsr_flow, 3)
            | (u32::from(self.dtr_control & 3) << 4)
            | b(self.dsr_sensitivity, 6)
            | b(self.tx_continue_on_xoff, 7)
            | b(self.out_x, 8)
            | b(self.in_x, 9)
            | b(self.error_char, 10)
            | b(self.null, 11)
            | (u32::from(self.rts_control & 3) << 12)
            | b(self.abort_on_error, 14);
        (old & !0x7fff) | set
    }
}

/// The setup's One character at a time (FUN_10022fb0): each byte is written by itself, then waited after, for as many
/// milliseconds as its kind has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slow {
    pub text: u32,
    pub control: u32,
    /// Bytes below 0x20 are control codes; false for an embosser whose encoding uses them for cells (Puma, Elekul).
    pub has_controls: bool,
}

impl Slow {
    pub fn delay(&self, byte: u8) -> std::time::Duration {
        // The byte is looked at as a signed character, so one from 0x80 up counts as a control code too.
        let control = self.has_controls && (byte as i8) < 0x20;
        std::time::Duration::from_millis(u64::from(if control { self.control } else { self.text }))
    }

    /// Writes `bytes` so, `keep` asked before each whether to go on.
    pub fn write(&self, to: &mut dyn Write, bytes: &[u8], keep: Keep) -> Result<(), Failure> {
        for b in bytes {
            if !keep() {
                return Err(Failure::Cancelled);
            }
            to.write_all(std::slice::from_ref(b)).and_then(|_| to.flush()).map_err(|_| Failure::Port)?;
            let wait = self.delay(*b);
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        Ok(())
    }
}

/// Where the bytes go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(PathBuf),
    /// A port by the name the setup lists (lpt1, com1, usb); serial settings for a com port when the setup
    /// initializes it.
    /// `plate`: the byte the embosser sends when a new sheet is in (the model's PlateLoadByte), waited for before
    /// each page.
    Port { name: String, serial: Option<Serial>, slow: Option<Slow>, plate: Option<u8> },
    /// A printer queue by name; empty for the system's default printer.
    Printer(String),
    /// An embosser on the network by its name or address, and its TCP port (emboss_net).
    Network { host: String, port: u16 },
}

/// Why the bytes could not be sent; each has its own message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The output file cannot be created (message 2380).
    File,
    /// The port cannot be opened (message 2384).
    Port,
    /// The embosser could not be reached through the printer queue (message 2382); the system's own text.
    Printer(String),
    /// The network embosser could not be reached, or the connection to it was lost; the system's own text.
    Network { host: String, port: u16, why: String },
    /// The job was given up while it waited on the embosser; nothing is to be said.
    Cancelled,
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Failure::File => crate::mark!("Embossing failed because the output file cannot be created. Please check to be sure that the path to the file exists and that you have permission to write to it.").into(),
            Failure::Port => crate::mark!("Embossing failed because the port cannot be opened. Please check the the port exists and is not in use by other software.").into(),
            // The message ends with the system's own text for the failure.
            Failure::Printer(detail) => crate::tr!(
                "BrailleCraft is unable to communicate with your braille embosser. Please check that it is correctly installed. For example, you my be attempting to output to a USB port that is not valid. In the event that there is another cause of this problem, you can report that embossing failed due to an error: {detail}", detail
            ),
            Failure::Network { host, port, why } => crate::tr!(
                "Embossing failed because BrailleCraft could not send to the embosser at {host}, port {port}. Please check that the embosser is turned on and connected to the network, and that the address and port in its embosser setup are correct. The error was: {why}", host, port, why
            ),
            Failure::Cancelled => crate::mark!("Embossing was cancelled.").into(),
        }
    }
}

/// How long `send` lets a network embosser take nothing before the job fails.
const STALL: std::time::Duration = std::time::Duration::from_secs(60);

/// Sends `bytes` (a job titled `title`) to `target`, for a caller with no window to cancel from: a network embosser
/// that takes nothing for STALL fails the job.
pub fn send(target: &Target, title: &str, bytes: &[u8]) -> Result<(), Failure> {
    match target {
        Target::File(path) => std::fs::write(path, bytes).map_err(|_| Failure::File),
        Target::Port { name, serial, slow, .. } => {
            let mut f = open_port(name, serial.as_ref(), false)?;
            if let Some(s) = slow {
                return s.write(&mut f, bytes, &mut || true);
            }
            f.write_all(bytes).and_then(|_| f.flush()).map_err(|_| Failure::Port)
        }
        Target::Printer(name) => send_to_printer(name, title, bytes),
        Target::Network { host, port } => {
            let mut connection = Connection::open(host, *port, &mut || true)?;
            // In pieces, each with its own STALL, so a long job to a slow embosser goes on as long as it is taken.
            for piece in bytes.chunks(1024) {
                let until = std::time::Instant::now() + STALL;
                connection.write(piece, &mut || std::time::Instant::now() < until).map_err(|e| match e {
                    Failure::Cancelled => Failure::Network { host: host.clone(), port: *port, why: "the embosser stopped taking data".into() },
                    e => e,
                })?;
            }
            connection.finish(&mut || true)
        }
    }
}

/// A job sent a piece at a time (a page at a time, so the progress window follows it and Cancel can stop it between
/// pages): a file or a port is opened once and written as the pieces come; a printer queue takes a job whole, so
/// its pieces are kept and sent at the end; a network embosser is connected to once, its waits asking the caller's
/// `keep` whether to go on (emboss_net). Joined, the pieces go out as `send` would send them.
pub enum Output {
    File(std::fs::File),
    Port { port: std::fs::File, slow: Option<Slow>, plate: Option<u8> },
    Printer { name: String, title: String, bytes: Vec<u8> },
    Network(Connection),
}

impl Output {
    /// Opens `target` for a job titled `title` (a file is made empty).
    pub fn open_with(target: &Target, title: &str, keep: Keep) -> Result<Output, Failure> {
        match target {
            Target::File(path) => std::fs::File::create(path).map(Output::File).map_err(|_| Failure::File),
            Target::Port { name, serial, slow, plate } => {
                open_port(name, serial.as_ref(), plate.is_some()).map(|port| Output::Port { port, slow: *slow, plate: *plate })
            }
            Target::Printer(name) => {
                Ok(Output::Printer { name: name.clone(), title: title.to_string(), bytes: Vec::new() })
            }
            Target::Network { host, port } => Connection::open(host, *port, keep).map(Output::Network),
        }
    }

    /// Writes one piece of the job.
    pub fn write_with(&mut self, piece: &[u8], keep: Keep) -> Result<(), Failure> {
        match self {
            Output::File(f) => f.write_all(piece).map_err(|_| Failure::File),
            Output::Port { port, slow: Some(slow), .. } => slow.write(port, piece, keep),
            Output::Port { port: f, .. } => f.write_all(piece).and_then(|_| f.flush()).map_err(|_| Failure::Port),
            Output::Printer { bytes, .. } => {
                bytes.extend_from_slice(piece);
                Ok(())
            }
            Output::Network(c) => c.write(piece, keep),
        }
    }

    /// Waits until the embosser says that a new sheet is in, where its port was opened for that; `keep` is asked
    /// whether to go on waiting (FUN_10020ef0 and the port's thread: the byte is compared without its high bit).
    pub fn wait_sheet(&mut self, keep: Keep) -> Result<(), Failure> {
        match self {
            Output::Port { port, plate: Some(byte), .. } => wait_byte(port, *byte, keep),
            _ => Ok(()),
        }
    }

    /// Ends the job: a file or port is flushed, a printer queue gets the whole job.
    pub fn finish_with(self, keep: Keep) -> Result<(), Failure> {
        match self {
            Output::File(mut f) => f.flush().map_err(|_| Failure::File),
            Output::Port { port: mut f, .. } => f.flush().map_err(|_| Failure::Port),
            Output::Printer { name, title, bytes } => send_to_printer(&name, &title, &bytes),
            Output::Network(c) => c.finish(keep),
        }
    }
}

/// Reads `from`, whose reads come back empty after a short while, until `byte` comes.
fn wait_byte(from: &mut dyn Read, byte: u8, keep: Keep) -> Result<(), Failure> {
    let mut b = [0];
    while keep() {
        match from.read(&mut b) {
            Ok(1) if b[0] & 0x7f == byte => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return Err(Failure::Port),
        }
    }
    Err(Failure::Cancelled)
}

/// Makes reads from an open serial port give up after a tenth of a second with nothing, so that a wait on it can be
/// cancelled.
#[cfg(windows)]
fn short_reads(port: &std::fs::File, _device: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Devices::Communication::{COMMTIMEOUTS, SetCommTimeouts};
    let times = COMMTIMEOUTS { ReadIntervalTimeout: 0, ReadTotalTimeoutMultiplier: 0, ReadTotalTimeoutConstant: 100, WriteTotalTimeoutMultiplier: 0, WriteTotalTimeoutConstant: 0 };
    unsafe { SetCommTimeouts(port.as_raw_handle(), &times) != 0 }
}

#[cfg(not(windows))]
fn short_reads(_port: &std::fs::File, device: &Path) -> bool {
    let flag = if cfg!(target_os = "macos") { "-f" } else { "-F" };
    let set = ["-icanon", "-icrnl", "-echo", "min", "0", "time", "1"];
    Command::new("stty").arg(flag).arg(device).args(set).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Opens a port for writing, and for reading when `answers`, a serial port with the setup's settings when it initializes it. A Bluetooth port has no
/// line of its own to set up: only the terminal's own changes to the bytes are turned off, once it is open.
fn open_port(name: &str, serial: Option<&Serial>, answers: bool) -> Result<std::fs::File, Failure> {
    let device = port_device(name).ok_or(Failure::Port)?;
    if let Some(s) = serial.filter(|_| is_com(name)) {
        set_serial(&device, s)?;
    }
    let file = std::fs::OpenOptions::new().read(answers).write(true).open(&device).map_err(|_| Failure::Port)?;
    // macOS forgets a serial device's settings when it is closed: they are set again while the port is open.
    #[cfg(target_os = "macos")]
    if let Some(s) = serial.filter(|_| is_com(name)) {
        set_serial(&device, s)?;
    }
    #[cfg(not(windows))]
    if bluetooth_device(name).is_some() {
        let flag = if cfg!(target_os = "macos") { "-f" } else { "-F" };
        let raw = Command::new("stty").arg(flag).arg(&device).arg("raw").stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !raw.is_ok_and(|s| s.success()) {
            return Err(Failure::Port);
        }
    }
    if answers && !short_reads(&file, &device) {
        return Err(Failure::Port);
    }
    Ok(file)
}

/// What the port list shows after the name of a Bluetooth serial port.
const BLUETOOTH: &str = " (Bluetooth)";

/// What the port list shows after the name of a USB serial adapter on Linux and macOS.
const USB: &str = " (USB)";

/// The device name of a Bluetooth port as the port list shows it ("rfcomm0 (Bluetooth)" gives rfcomm0).
fn bluetooth_device(name: &str) -> Option<&str> {
    device_marked(name, BLUETOOTH)
}

/// The device name of a USB serial adapter as the port list shows it ("ttyUSB0 (USB)" gives ttyUSB0).
fn usb_device(name: &str) -> Option<&str> {
    device_marked(name, USB)
}

fn device_marked<'a>(name: &'a str, mark: &str) -> Option<&'a str> {
    let name = name.trim();
    let at = name.len().checked_sub(mark.len())?;
    let device = name.get(..at).filter(|d| !d.is_empty() && !d.contains(['/', '\\']))?;
    name.get(at..)?.eq_ignore_ascii_case(mark).then_some(device)
}

/// Whether `name` is a serial port, of its own or over Bluetooth.
pub fn is_serial(name: &str) -> bool {
    is_com(name) || bluetooth_device(name).is_some()
}

/// Whether `name` is a serial port the setup's serial settings are for: comN or a USB serial adapter, but not over
/// Bluetooth.
pub fn is_com(name: &str) -> bool {
    (name.trim().to_ascii_lowercase().starts_with("com") || usb_device(name).is_some()) && bluetooth_device(name).is_none()
}

/// The serial ports the system has beside com1 to com9 and the Bluetooth ones, as the port list shows them (BrailleCraft's
/// own): on Linux and macOS the USB serial adapters, whose devices have names and no COM number; on Windows com10 and up.
pub fn other_serial_ports() -> Vec<String> {
    #[cfg(not(windows))]
    let mut out: Vec<String> = {
        let names = std::fs::read_dir("/dev").into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
        names.filter_map(|n| usb_serial(&n, cfg!(target_os = "macos")).map(|d| format!("{d}{USB}"))).collect()
    };
    #[cfg(windows)]
    let mut out: Vec<String> = serial_ports()
        .into_iter()
        .filter(|(device, port)| !device.contains("bthmodem") && port.strip_prefix("com").and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n > 9))
        .map(|(_, port)| port)
        .collect();
    out.sort_by_key(|p| (p.len(), p.to_lowercase()));
    out
}

/// The name of a USB serial adapter's device (a name in /dev), as the port list shows it.
#[cfg(not(windows))]
fn usb_serial(device: &str, mac: bool) -> Option<&str> {
    if !mac {
        let number = device.strip_prefix("ttyUSB").or_else(|| device.strip_prefix("ttyACM"))?;
        return (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(device);
    }
    let name = device.strip_prefix("cu.")?;
    let lower = name.to_ascii_lowercase();
    ["usb", "slab_", "wchusb", "pl2303"].iter().any(|o| lower.starts_with(o)).then_some(name)
}

/// The Bluetooth serial ports the system has for paired devices (plan line D11), as the port list shows them.
pub fn bluetooth_ports() -> Vec<String> {
    let mut out: Vec<String> = bluetooth_devices().into_iter().map(|d| format!("{d}{BLUETOOTH}")).collect();
    out.sort_by_key(|p| p.to_lowercase());
    out
}

/// Linux: the rfcommN devices bound to paired devices (rfcomm bind). macOS: the outgoing serial devices that are not
/// a USB adapter's or the system's own; macOS names a Bluetooth one after the device, and nothing else tells them
/// apart by name.
#[cfg(not(windows))]
fn bluetooth_devices() -> Vec<String> {
    let names = std::fs::read_dir("/dev").into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    if cfg!(target_os = "macos") {
        names.filter_map(|n| mac_bluetooth(&n).map(str::to_string)).collect()
    } else {
        names.filter(|n| n.strip_prefix("rfcomm").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))).collect()
    }
}

/// The name of a macOS serial device (a name in /dev) that is a paired Bluetooth device's.
#[cfg(not(windows))]
fn mac_bluetooth(device: &str) -> Option<&str> {
    let name = device.strip_prefix("cu.")?;
    let lower = name.to_ascii_lowercase();
    let other = ["usb", "serial", "slab_", "wchusb", "pl2303", "debug-console", "wlan-debug", "bluetooth-", "modem"];
    (!other.iter().any(|o| lower.starts_with(o))).then_some(name)
}

/// Windows: the COM ports of the Bluetooth driver (BthModem).
#[cfg(windows)]
fn bluetooth_devices() -> Vec<String> {
    serial_ports().into_iter().filter(|(device, _)| device.contains("bthmodem")).map(|(_, port)| port).collect()
}

/// Windows: the registry's list of serial ports, each with its driver's device name; both in small letters.
#[cfg(windows)]
fn serial_ports() -> Vec<(String, String)> {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ};
    let path: Vec<u16> = "HARDWARE\\DEVICEMAP\\SERIALCOMM\0".encode_utf16().collect();
    let mut out = Vec::new();
    unsafe {
        let mut key = std::mem::zeroed();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return out;
        }
        for index in 0.. {
            let (mut name, mut data) = ([0u16; 256], [0u16; 64]);
            let (mut name_len, mut data_len) = (name.len() as u32, std::mem::size_of_val(&data) as u32);
            if RegEnumValueW(key, index, name.as_mut_ptr(), &mut name_len, std::ptr::null(), std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut data_len) != 0 {
                break;
            }
            let device = String::from_utf16_lossy(&name[..name_len as usize]);
            let port = String::from_utf16_lossy(&data[..data_len as usize / 2]);
            out.push((device.to_ascii_lowercase(), port.trim_end_matches('\0').to_ascii_lowercase()));
        }
        RegCloseKey(key);
    }
    out
}

/// A two-way connection to an embosser that answers, such as an FTDI device (spec 25 21.1).
pub trait Link {
    /// Writes all of `bytes`.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), Failure>;
    /// Reads one byte, waiting for it.
    fn read_byte(&mut self) -> Result<u8, Failure>;
}

const ACK: u8 = 0x06;
const NAK: u8 = 0x15;

/// Sends the Typewriter driver's messages (emboss::typewriter_job) over `link` (spec
/// 25 21.2): before each message the status check (command 7; the embosser answers ACK and two bytes, asked again
/// until both are 0; any other first byte ends the job), then the message, then its answer (bytes read until ACK; NAK
/// ends the job). A failed answer gives the port message.
pub fn typewriter_send(link: &mut dyn Link, messages: &[Vec<u8>]) -> Result<(), Failure> {
    for m in messages {
        loop {
            link.write_all(&[0x00, 0x07, 0xFF])?;
            if link.read_byte()? != ACK {
                return Err(Failure::Port);
            }
            let (a, b) = (link.read_byte()?, link.read_byte()?);
            if a == 0 && b == 0 {
                break;
            }
        }
        link.write_all(m)?;
        loop {
            match link.read_byte()? {
                ACK => break,
                NAK => return Err(Failure::Port),
                _ => {}
            }
        }
    }
    Ok(())
}

/// The device a port name stands for. On Windows the names are the system's own; elsewhere lptN is the Nth parallel
/// printer device, comN the Nth serial device and usb the first USB printer device. A Bluetooth port or a USB serial
/// adapter is the system's device of its name.
pub fn port_device(name: &str) -> Option<PathBuf> {
    if let Some(device) = bluetooth_device(name).or_else(|| usb_device(name)) {
        return Some(PathBuf::from(if cfg!(windows) {
            format!(r"\\.\{}", device.to_ascii_uppercase())
        } else if cfg!(target_os = "macos") {
            format!("/dev/cu.{device}")
        } else {
            format!("/dev/{device}")
        }));
    }
    let lower = name.trim().to_ascii_lowercase();
    let number = |prefix: &str| lower.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok()).filter(|n| *n >= 1);
    if cfg!(windows) {
        return if lower.starts_with("com") || lower.starts_with("lpt") {
            Some(PathBuf::from(format!(r"\\.\{}", lower.to_ascii_uppercase())))
        } else {
            None
        };
    }
    if let Some(n) = number("lpt") {
        Some(PathBuf::from(format!("/dev/lp{}", n - 1)))
    } else if let Some(n) = number("com") {
        let base = if cfg!(target_os = "macos") { "/dev/cu.serial" } else { "/dev/ttyS" };
        Some(PathBuf::from(format!("{base}{}", n - 1)))
    } else if lower == "usb" {
        Some(PathBuf::from(if cfg!(target_os = "macos") { "/dev/cu.usbserial" } else { "/dev/usb/lp0" }))
    } else {
        None
    }
}

/// Sets a serial device's speed, framing and handshaking: the system's settings for the speed and framing, then the
/// control settings of dcb_for, through the port's state (GetCommState, SetCommState).
#[cfg(windows)]
fn set_serial(device: &Path, s: &Serial) -> Result<(), Failure> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Devices::Communication::{BuildCommDCBW, GetCommState, SetCommState, DCB};
    let file = std::fs::OpenOptions::new().read(true).write(true).open(device);
    let file = file.or_else(|_| std::fs::OpenOptions::new().write(true).open(device)).map_err(|_| Failure::Port)?;
    let parity = ["n", "e", "o", "m"][s.parity.min(3)];
    let text = format!("baud={} parity={parity} data={} stop={}", s.baud, s.data_bits, s.stop_bits);
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let d = dcb_for(s);
    unsafe {
        let handle = file.as_raw_handle();
        let mut dcb: DCB = std::mem::zeroed();
        dcb.DCBlength = std::mem::size_of::<DCB>() as u32;
        if GetCommState(handle, &mut dcb) == 0 || BuildCommDCBW(wide.as_ptr(), &mut dcb) == 0 {
            return Err(Failure::Port);
        }
        dcb._bitfield = d.bits(dcb._bitfield);
        dcb.XonLim = d.xon_lim;
        dcb.XoffLim = d.xoff_lim;
        dcb.XonChar = d.xon_char as i8;
        dcb.XoffChar = d.xoff_char as i8;
        if SetCommState(handle, &dcb) == 0 {
            return Err(Failure::Port);
        }
    }
    Ok(())
}

/// Sets a serial device's speed, framing and handshaking with stty. The control settings of dcb_for are mapped onto
/// the terminal flags, which is BrailleCraft's own choice: output flow by CTS is crtscts, XON/XOFF on output ixon and
/// on input ixoff.
#[cfg(not(windows))]
fn set_serial(device: &Path, s: &Serial) -> Result<(), Failure> {
    let run = |cmd: &mut Command| {
        cmd.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|st| st.success()).unwrap_or(false)
    };
    let flag = if cfg!(target_os = "macos") { "-f" } else { "-F" };
    let device = device.to_string_lossy().to_string();
    let mut args: Vec<String> = vec![flag.into(), device, s.baud.to_string(), "raw".into(), format!("cs{}", s.data_bits)];
    args.push(if s.stop_bits == 2 { "cstopb".into() } else { "-cstopb".into() });
    match s.parity {
        1 => args.extend(["parenb".into(), "-parodd".into()]),
        2 => args.extend(["parenb".into(), "parodd".into()]),
        // Mark parity has no setting of its own here; the line runs without parity.
        _ => args.push("-parenb".into()),
    }
    let d = dcb_for(s);
    let on = |set: bool, name: &str| if set { name.to_string() } else { format!("-{name}") };
    args.extend([on(d.outx_cts_flow, "crtscts"), on(d.out_x, "ixon"), on(d.in_x, "ixoff")]);
    if run(Command::new("stty").args(&args)) { Ok(()) } else { Err(Failure::Port) }
}

/// Sends the bytes to a printer queue as raw data: through the spooler with the data type RAW on Windows (one
/// document, its bytes written in pieces of at most 512, no page of its own), and with lp's raw option elsewhere,
/// which is BrailleCraft's own choice.
#[cfg(not(windows))]
fn send_to_printer(name: &str, title: &str, bytes: &[u8]) -> Result<(), Failure> {
    let mut cmd = Command::new("lp");
    cmd.args(["-o", "raw", "-t", title]);
    if !name.trim().is_empty() {
        cmd.args(["-d", name.trim()]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Failure::Printer(e.to_string()))?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(bytes).map_err(|e| Failure::Printer(e.to_string()))?;
    }
    let out = child.wait_with_output().map_err(|e| Failure::Printer(e.to_string()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Failure::Printer(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

#[cfg(windows)]
fn send_to_printer(name: &str, title: &str, bytes: &[u8]) -> Result<(), Failure> {
    use windows_sys::Win32::Graphics::Printing::{
        ClosePrinter, EndDocPrinter, GetDefaultPrinterW, OpenPrinterW, StartDocPrinterW, WritePrinter, DOC_INFO_1W,
    };
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let fail = || Failure::Printer(std::io::Error::last_os_error().to_string());
    let mut printer = if name.trim().is_empty() {
        let mut size: u32 = 0;
        unsafe { GetDefaultPrinterW(std::ptr::null_mut(), &mut size) };
        if size == 0 {
            return Err(fail());
        }
        let mut buf = vec![0u16; size as usize];
        if unsafe { GetDefaultPrinterW(buf.as_mut_ptr(), &mut size) } == 0 {
            return Err(fail());
        }
        buf
    } else {
        wide(name.trim())
    };
    let mut doc_name = wide(title);
    let mut data_type = wide("RAW");
    unsafe {
        let mut handle = std::mem::zeroed();
        if OpenPrinterW(printer.as_mut_ptr(), &mut handle, std::ptr::null()) == 0 {
            return Err(fail());
        }
        let info = DOC_INFO_1W { pDocName: doc_name.as_mut_ptr(), pOutputFile: std::ptr::null_mut(), pDatatype: data_type.as_mut_ptr() };
        let mut result = Err(fail());
        if StartDocPrinterW(handle, 1, &info) != 0 {
            let ok = bytes.chunks(512).all(|piece| {
                let mut written: u32 = 0;
                let sent = WritePrinter(handle, piece.as_ptr().cast(), piece.len() as u32, &mut written);
                sent != 0 && written as usize == piece.len()
            });
            result = if ok { Ok(()) } else { Err(fail()) };
            EndDocPrinter(handle);
        }
        ClosePrinter(handle);
        result
    }
}

/// A printer the system has: its name and its driver. On Windows the driver is the printer's driver name
/// (spec 25 14.1); elsewhere it is the printer's make and model as CUPS reports it, up to the
/// " - " CUPS puts before the driver's own name ("Epson LQ-590 - CUPS+Gutenprint v5.3.4" is "Epson LQ-590"), which
/// is BrailleCraft's stand-in for the driver name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    pub driver: String,
}

/// The system's local and connected printers in the order the system gives them (spec 25 14.1 and 14.6:
/// EnumPrinters local and connections, level 2).
#[cfg(windows)]
pub fn printers() -> Vec<Printer> {
    use windows_sys::Win32::Graphics::Printing::{EnumPrintersW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_2W};
    fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        unsafe {
            while *p.add(n) != 0 {
                n += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        }
    }
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut count) = (0u32, 0u32);
    unsafe { EnumPrintersW(flags, std::ptr::null(), 2, std::ptr::null_mut(), 0, &mut needed, &mut count) };
    if needed == 0 {
        return Vec::new();
    }
    // A buffer of PRINTER_INFO_2W records followed by their strings, aligned for the records.
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    if unsafe { EnumPrintersW(flags, std::ptr::null(), 2, buf.as_mut_ptr().cast(), needed, &mut needed, &mut count) } == 0 {
        return Vec::new();
    }
    let infos = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_2W>(), count as usize) };
    infos.iter().map(|i| Printer { name: text(i.pPrinterName), driver: text(i.pDriverName) }).collect()
}

/// The system's printers as CUPS lists them (lpstat -e), each with its make and model (lpoptions -p).
#[cfg(not(windows))]
pub fn printers() -> Vec<Printer> {
    let Ok(out) = Command::new("lpstat").arg("-e").stderr(Stdio::null()).output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|name| {
            let options = Command::new("lpoptions").args(["-p", name]).stderr(Stdio::null()).output();
            let model = options.ok().filter(|o| o.status.success()).map(|o| make_and_model(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
            let driver = model.split(" - ").next().unwrap_or("").trim().to_string();
            Printer { name: name.to_string(), driver }
        })
        .collect()
}

/// The printer-make-and-model value in lpoptions output (name=value pairs separated by spaces, a value with spaces
/// in single quotes), or "" when it is not there.
pub fn make_and_model(options: &str) -> String {
    let key = "printer-make-and-model=";
    let Some(at) = options.find(key) else { return String::new() };
    let rest = &options[at + key.len()..];
    match rest.strip_prefix('\'') {
        Some(quoted) => quoted.split('\'').next().unwrap_or("").to_string(),
        None => rest.split_whitespace().next().unwrap_or("").replace("\\ ", " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An embosser that answers from a script of bytes and records what it was sent.
    struct Scripted {
        answers: std::collections::VecDeque<u8>,
        sent: Vec<u8>,
    }
    impl Link for Scripted {
        fn write_all(&mut self, bytes: &[u8]) -> Result<(), Failure> {
            self.sent.extend_from_slice(bytes);
            Ok(())
        }
        fn read_byte(&mut self) -> Result<u8, Failure> {
            self.answers.pop_front().ok_or(Failure::Port)
        }
    }

    #[test]
    fn typewriter_handshake() {
        // Busy once (ACK 0 1), then ready (ACK 0 0), the line, then a stray byte and ACK.
        let mut e = Scripted { answers: [6, 0, 1, 6, 0, 0, 9, 6].into_iter().collect(), sent: Vec::new() };
        let line = vec![0x00, 0x08, 0x01, 0xFF];
        typewriter_send(&mut e, &[line.clone()]).unwrap();
        let status = [0x00, 0x07, 0xFF];
        assert_eq!(e.sent, [&status[..], &status[..], &line[..]].concat());
        // A first status byte that is not ACK ends the job; so does a NAK answer.
        let mut e = Scripted { answers: [0x15].into_iter().collect(), sent: Vec::new() };
        assert_eq!(typewriter_send(&mut e, &[line.clone()]), Err(Failure::Port));
        let mut e = Scripted { answers: [6, 0, 0, 0x15].into_iter().collect(), sent: Vec::new() };
        assert_eq!(typewriter_send(&mut e, &[line]), Err(Failure::Port));
    }

    #[test]
    fn dcb_follows_the_handshaking_and_the_model_block() {
        let s = Serial { baud: 9600, parity: 0, data_bits: 8, stop_bits: 1, handshaking: 0, block: Vec::new() };
        let d = dcb_for(&s);
        let flow = |d: &Dcb| (d.outx_cts_flow, d.outx_dsr_flow, d.in_x, d.out_x);
        assert_eq!((d.rts_control, d.dtr_control, flow(&d)), (2, 2, (true, true, false, false)));
        assert_eq!((d.xon_lim, d.xoff_lim, d.binary), (0x800, 0x200, true));
        let block = [("fRtsControl", "Toggle"), ("fDtrControl", "Disable"), ("fOutxDsrFlow", "FALSE")];
        let with = Serial { block: block.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), ..s.clone() };
        let d = dcb_for(&with);
        assert_eq!((d.rts_control, d.dtr_control, d.outx_dsr_flow, d.outx_cts_flow), (3, 0, false, true));
        // Software: RTS and DTR on, XON/XOFF both ways; none: everything off.
        let d = dcb_for(&Serial { handshaking: 1, ..s.clone() });
        assert_eq!((d.rts_control, d.dtr_control, d.in_x, d.out_x, d.outx_cts_flow), (1, 1, true, true, false));
        let d = dcb_for(&Serial { handshaking: 2, ..s });
        assert_eq!((d.rts_control, d.dtr_control, flow(&d)), (0, 0, (false, false, false, false)));
        // The flag word: binary bit 0, DTR bits 4-5, RTS bits 12-13; bits above 14 are kept.
        assert_eq!(d.bits(0xffff_8000), 0xffff_8001);
        assert_eq!(dcb_for(&with).bits(0), 0x1 | 0x4 | (3 << 12));
    }

    #[test]
    fn make_and_model_from_lpoptions() {
        let out = "copies=1 device-uri=usb://EPSON/LQ-590 printer-info='LQ 590' printer-make-and-model='Epson LQ-590 - CUPS+Gutenprint v5.3.4' printer-state=3";
        assert_eq!(make_and_model(out), "Epson LQ-590 - CUPS+Gutenprint v5.3.4");
        assert_eq!(make_and_model("printer-make-and-model=Generic printer-state=3"), "Generic");
        assert_eq!(make_and_model("copies=1 printer-state=3"), "");
    }

    #[test]
    fn file_output_holds_the_bytes() {
        let path = std::env::temp_dir().join(format!("bc-emboss-out-{}.brl", std::process::id()));
        send(&Target::File(path.clone()), "t", b"ab\r\n\x0c").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"ab\r\n\x0c".to_vec());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(send(&Target::File(PathBuf::from("/no/such/folder/x.brl")), "t", b"a"), Err(Failure::File));
    }

    #[cfg(not(windows))]
    #[test]
    fn mac_devices_named_after_a_paired_device_are_bluetooth() {
        assert_eq!(mac_bluetooth("cu.Basic-D"), Some("Basic-D"));
        for other in ["cu.usbserial-1420", "cu.usbmodem14201", "cu.Bluetooth-Incoming-Port", "cu.debug-console", "cu.wlan-debug", "tty.Basic-D", "null"] {
            assert_eq!(mac_bluetooth(other), None, "{other}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn usb_serial_adapters_are_listed_by_their_names() {
        assert_eq!(usb_serial("ttyUSB0", false), Some("ttyUSB0"));
        assert_eq!(usb_serial("ttyACM12", false), Some("ttyACM12"));
        for other in ["ttyS0", "ttyUSB", "tty1", "rfcomm0", "cu.usbserial-1420"] {
            assert_eq!(usb_serial(other, false), None, "{other}");
        }
        assert_eq!(usb_serial("cu.usbserial-1420", true), Some("usbserial-1420"));
        assert_eq!(usb_serial("cu.SLAB_USBtoUART", true), Some("SLAB_USBtoUART"));
        for other in ["cu.Basic-D", "cu.Bluetooth-Incoming-Port", "tty.usbserial-1420", "cu.debug-console"] {
            assert_eq!(usb_serial(other, true), None, "{other}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn port_names() {
        assert_eq!(port_device("lpt1"), Some(PathBuf::from("/dev/lp0")));
        assert_eq!(port_device("COM2"), Some(PathBuf::from("/dev/ttyS1")));
        assert_eq!(port_device("usb"), Some(PathBuf::from("/dev/usb/lp0")));
        assert_eq!(port_device("lpt0"), None);
        assert_eq!(port_device("rfcomm0 (Bluetooth)"), Some(PathBuf::from("/dev/rfcomm0")));
        assert_eq!(port_device("../etc/x (Bluetooth)"), None);
        assert_eq!(port_device("ttyUSB0 (USB)"), Some(PathBuf::from("/dev/ttyUSB0")));
        assert_eq!(port_device("../etc/x (USB)"), None);
        assert!(is_com("ttyUSB0 (USB)") && is_serial("ttyACM1 (usb)") && !is_com("ttyUSB0"));
        assert!(is_com("COM3") && !is_com("com12 (Bluetooth)") && !is_com("rfcomm0 (Bluetooth)"));
        assert_eq!(send(&Target::Port { name: "lpt9".into(), serial: None, slow: None, plate: None }, "t", b"a"), Err(Failure::Port));
    }

    #[test]
    fn a_new_sheet_is_waited_for() {
        /// Reads what is there, a None a read that gave up with nothing.
        struct Port(Vec<Option<u8>>);
        impl Read for Port {
            fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                Ok(self.0.remove(0).map_or(0, |b| {
                    to[0] = b;
                    1
                }))
            }
        }
        let mut port = Port(vec![None, Some(0x11), None, Some(0x8d), Some(13)]);
        assert_eq!(wait_byte(&mut port, 13, &mut || true), Ok(()));
        assert_eq!(port.0, [Some(13)]);
        let mut asked = 0;
        let mut keep = || {
            asked += 1;
            asked < 5
        };
        assert_eq!(wait_byte(&mut Port(vec![Some(1)]), 13, &mut keep), Err(Failure::Cancelled));
    }

    #[test]
    fn one_character_at_a_time() {
        let s = Slow { text: 0, control: 3, has_controls: true };
        assert_eq!([b'a', 0x0d, 0x1b, 0x80].map(|b| s.delay(b).as_millis()), [0, 3, 3, 3]);
        assert_eq!(Slow { has_controls: false, text: 1, ..s }.delay(0x0d).as_millis(), 1);
        let mut out = Vec::new();
        assert_eq!(s.write(&mut out, b"ab\r", &mut || true), Ok(()));
        assert_eq!(out, b"ab\r");
        // Given up between two bytes.
        let mut left = 2;
        let mut keep = || {
            left -= 1;
            left >= 0
        };
        let mut out = Vec::new();
        assert_eq!((s.write(&mut out, b"abc", &mut keep), out), (Err(Failure::Cancelled), b"ab".to_vec()));
    }
}
