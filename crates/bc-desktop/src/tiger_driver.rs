//! Windows: the Tiger printer driver's own Single Side / Interpoint setting, set for each job as the reference sets
//! it (dxemb FUN_10041d40, FUN_10044b90, FUN_10044960): the printer is opened with full access, its "Config" value
//! "Interpoint" is made 0 or 1, and "InsertEmptyPage", where the driver has it, is made 0. Nothing is put back after
//! the job. A value kept as text is written as text.

use std::ffi::c_void;

#[repr(C)]
struct Defaults {
    datatype: *const u16,
    devmode: *const c_void,
    access: u32,
}

#[link(name = "winspool")]
extern "system" {
    fn OpenPrinterW(name: *const u16, handle: *mut *mut c_void, defaults: *const Defaults) -> i32;
    fn ClosePrinter(handle: *mut c_void) -> i32;
    fn GetPrinterDataExW(handle: *mut c_void, key: *const u16, value: *const u16, kind: *mut u32, data: *mut u8, size: u32, needed: *mut u32) -> u32;
    fn SetPrinterDataExW(handle: *mut c_void, key: *const u16, value: *const u16, kind: u32, data: *const u8, size: u32) -> u32;
}

extern "system" {
    fn GetLastError() -> u32;
    fn FormatMessageW(flags: u32, source: *const c_void, id: u32, language: u32, buffer: *mut u16, size: u32, arguments: *const c_void) -> u32;
}

/// PRINTER_ALL_ACCESS.
const FULL_ACCESS: u32 = 0x000f_000c;
const ACCESS_DENIED: u32 = 5;
const REG_SZ: u32 = 1;
const REG_DWORD: u32 = 4;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The system's text for an error number.
fn error_text(error: u32) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: FORMAT_MESSAGE_FROM_SYSTEM writes at most the given count of characters into the buffer.
    let n = unsafe { FormatMessageW(0x1000, std::ptr::null(), error, 0, buffer.as_mut_ptr(), buffer.len() as u32, std::ptr::null()) };
    String::from_utf16_lossy(&buffer[..n as usize]).trim_end().to_string()
}

/// One of the driver's values: its kind and its number, or the error reading it.
unsafe fn read(handle: *mut c_void, value: &str) -> Result<(u32, u32), u32> {
    let (mut kind, mut data, mut needed) = (0u32, [0u8; 4], 0u32);
    match GetPrinterDataExW(handle, wide("Config").as_ptr(), wide(value).as_ptr(), &mut kind, data.as_mut_ptr(), 4, &mut needed) {
        0 => Ok((kind, number(kind, data))),
        error => Err(error),
    }
}

/// The number a value holds: as text of one digit when it is kept as text.
fn number(kind: u32, data: [u8; 4]) -> u32 {
    if kind == REG_SZ {
        char::from_u32(u32::from(u16::from_le_bytes([data[0], data[1]]))).and_then(|c| c.to_digit(10)).unwrap_or(0)
    } else {
        u32::from_le_bytes(data)
    }
}

/// A number as the four bytes of a value of `kind`.
fn bytes(kind: u32, n: u32) -> [u8; 4] {
    if kind == REG_SZ {
        let digit = (b'0' + n.min(9) as u8) as u16;
        let d = digit.to_le_bytes();
        [d[0], d[1], 0, 0]
    } else {
        n.to_le_bytes()
    }
}

unsafe fn write(handle: *mut c_void, value: &str, kind: u32, n: u32) -> Result<(), u32> {
    match SetPrinterDataExW(handle, wide("Config").as_ptr(), wide(value).as_ptr(), kind, bytes(kind, n).as_ptr(), 4) {
        0 => Ok(()),
        error => Err(error),
    }
}

fn details(entry: &str, error: u32) -> String {
    let (code, text) = (format!("0x{error:08X} ({error})"), error_text(error));
    bc_core::tr!("Failure details:\n\tEntry:\t {entry}\n\tError:\t {code}\n\tMessage:\t {text}", entry, code, text)
}

/// Sets the driver of `printer` for a single-sided or an interpoint job. The messages to show: none when it is set.
pub fn set_interpoint(printer: &str, interpoint: bool) -> Vec<String> {
    let cannot = |entry: &str, error: u32| {
        bc_core::tr!("Cannot set Tiger Interpoint setting.  You need to set Single Side/Interpoint in the Tiger setup yourself.") + "\n\n" + &details(entry, error)
    };
    let mut handle = std::ptr::null_mut();
    let defaults = Defaults { datatype: std::ptr::null(), devmode: std::ptr::null(), access: FULL_ACCESS };
    // SAFETY: the name is NUL terminated, and the handle and the defaults live through the call.
    if unsafe { OpenPrinterW(wide(printer).as_ptr(), &mut handle, &defaults) } == 0 {
        // SAFETY: GetLastError takes nothing.
        let error = unsafe { GetLastError() };
        return vec![if error == ACCESS_DENIED {
            bc_core::tr!("Cannot set Tiger Interpoint setting. Unless you can set up your account to Administer the Tiger printer driver, you will need to set Single Side/Interpoint some other way.")
        } else {
            cannot("OpenPrinter", error)
        }];
    }
    let mut messages = Vec::new();
    // SAFETY: the handle is the open printer's until ClosePrinter below.
    unsafe {
        // The side setting; a driver without it is taken as set to single side, and is told so once.
        let (kind, now) = read(handle, "Interpoint").unwrap_or_else(|error| {
            messages.push(
                bc_core::tr!("The printer driver you've selected does not appear to be a Tiger driver.  An attempt will be made to use it anyway.")
                    + "\n\n"
                    + &details("GetPrinterDataEx (Interpoint)", error),
            );
            (REG_DWORD, 0)
        });
        let empty_page = read(handle, "InsertEmptyPage").ok();
        let set = if now == u32::from(interpoint) { Ok(()) } else { write(handle, "Interpoint", kind, u32::from(interpoint)).map_err(|e| ("SetPrinterDataEx (Interpoint)", e)) };
        let set = set.and_then(|()| match empty_page {
            Some((kind, n)) if n != 0 => write(handle, "InsertEmptyPage", kind, 0).map_err(|e| ("SetPrinterDataEx (InsertEmptyPage)", e)),
            _ => Ok(()),
        });
        if let Err((entry, error)) = set {
            messages = vec![cannot(entry, error)];
        }
        ClosePrinter(handle);
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_kept_as_text_is_read_and_written_as_text() {
        assert_eq!(number(REG_SZ, [b'1', 0, 0, 0]), 1);
        assert_eq!(number(REG_DWORD, [1, 0, 0, 0]), 1);
        assert_eq!(bytes(REG_SZ, 1), [b'1', 0, 0, 0]);
        assert_eq!(bytes(REG_DWORD, 0), [0, 0, 0, 0]);
    }
}
