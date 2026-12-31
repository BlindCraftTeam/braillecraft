//! The NVDA add-on (scripts/nvda, shipped as nvda/braillecraft-<version>.nvda-addon beside the program) is offered at
//! start-up on Windows while NVDA runs without it, or with an older one, as the JAWS scripts are (jaws_install.rs;
//! BrailleCraft's own). On yes the file is opened: NVDA itself asks for its confirmation, its question brought to the
//! front, installs it and restarts. "Do not ask this again" is kept for this version of the add-on, so a new one asks
//! again.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

use crate::word_template::Offer;

/// The add-on in the shipped folder with its version, from its file name.
fn shipped(folder: &Path) -> Option<(PathBuf, String)> {
    std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).find_map(|p| {
        let version = p.file_name()?.to_str()?.strip_prefix("braillecraft-")?.strip_suffix(".nvda-addon")?.to_string();
        Some((p, version))
    })
}

/// The version of the add-on in NVDA's settings folder; one waiting for NVDA's next start counts.
fn installed(nvda: &Path) -> Option<String> {
    ["brailleCraft.pendingInstall", "brailleCraft"].iter().find_map(|name| {
        let manifest = std::fs::read_to_string(nvda.join("addons").join(name).join("manifest.ini")).ok()?;
        let line = manifest.lines().find_map(|l| l.trim().strip_prefix("version")?.trim_start().strip_prefix('='))?;
        Some(line.trim().trim_matches('"').to_string())
    })
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// The offer for the shipped version; None when NVDA has it, or a newer one.
fn decide(shipped: &str, installed: Option<&str>) -> Option<Offer> {
    match installed {
        None => Some(Offer::Install),
        Some(v) if numbers(v) < numbers(shipped) => Some(Offer::Update),
        Some(_) => None,
    }
}

/// At start-up, with the shipped "nvda" folder.
#[cfg(windows)]
pub fn start_up(source: &Path) {
    use crate::{settings_store, word_template};
    let Some(nvda) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("nvda")).filter(|p| p.is_dir()) else { return };
    let Some((file, version)) = shipped(source).filter(|_| running()) else { return };
    let Some(offer) = decide(&version, installed(&nvda).as_deref()) else { return };
    let (section, key) = (crate::jaws_install::SETTINGS_SECTION, format!("nvda-{version}"));
    let yes = settings_store::kept_answer(section, &key).map(|a| a == 1).unwrap_or_else(|| {
        let a = word_template::ask(crate::commands::open_dialog(1057, Some("Install NVDA Add-on")), &word_template::question(offer, &bc_core::tr!("the BrailleCraft add-on for NVDA")), true);
        if a.do_not_ask_again {
            settings_store::keep_answer(section, &key, u32::from(a.yes));
        }
        a.yes
    });
    if !yes {
        return;
    }
    let before = win::shown();
    if std::process::Command::new("explorer.exe").arg(&file).spawn().is_err() {
        return crate::commands::message(&format!("{}", file.display()));
    }
    // NVDA's question opens behind BrailleCraft's windows, where NVDA does not say it: it is brought to the front.
    for _ in 0..150 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if let Some(&w) = win::shown().iter().find(|w| !before.contains(w)) {
            return win::to_front(w);
        }
    }
}

/// Whether NVDA runs: its own hidden window is there.
#[cfg(windows)]
fn running() -> bool {
    win::process().is_some()
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn EnumWindows(each: unsafe extern "system" fn(*mut c_void, isize) -> i32, data: isize) -> i32;
        fn IsWindowVisible(window: *mut c_void) -> i32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
    }

    /// The process of NVDA's own window.
    pub fn process() -> Option<u32> {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let window = unsafe { FindWindowW(wide("wxWindowClassNR").as_ptr(), wide("NVDA").as_ptr()) };
        let mut id = 0;
        (!window.is_null() && unsafe { GetWindowThreadProcessId(window, &mut id) } != 0).then_some(id)
    }

    /// The windows NVDA shows.
    pub fn shown() -> Vec<usize> {
        unsafe extern "system" fn each(window: *mut c_void, data: isize) -> i32 {
            // SAFETY: `data` is the address of `state` below, which lives until EnumWindows is done.
            let (nvda, list) = &mut *(data as *mut (u32, Vec<usize>));
            let mut id = 0;
            GetWindowThreadProcessId(window, &mut id);
            if id == *nvda && IsWindowVisible(window) != 0 {
                list.push(window as usize);
            }
            1
        }
        let mut state = (process().unwrap_or(0), Vec::new());
        unsafe { EnumWindows(each, &mut state as *mut (u32, Vec<usize>) as isize) };
        state.1
    }

    pub fn to_front(window: usize) {
        unsafe { SetForegroundWindow(window as *mut c_void) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_add_on_is_offered_when_nvda_lacks_it_or_has_an_older_one() {
        assert_eq!(decide("1.0.4", None), Some(Offer::Install));
        assert_eq!(decide("1.0.10", Some("1.0.9")), Some(Offer::Update));
        assert_eq!(decide("1.0.4", Some("1.0.4")), None);
        assert_eq!(decide("1.0.4", Some("1.1")), None);
        let dir = std::env::temp_dir().join(format!("bc-nvda-{}", std::process::id()));
        let addon = dir.join("addons").join("brailleCraft");
        std::fs::create_dir_all(&addon).unwrap();
        assert_eq!((installed(&dir), shipped(&dir)), (None, None));
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/nvda/manifest.ini"), addon.join("manifest.ini")).unwrap();
        std::fs::write(dir.join("braillecraft-1.0.4.nvda-addon"), "").unwrap();
        assert!(installed(&dir).unwrap().starts_with("1."), "{:?}", installed(&dir));
        assert_eq!(shipped(&dir).unwrap().1, "1.0.4");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
