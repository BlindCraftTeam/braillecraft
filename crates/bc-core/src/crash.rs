//! Crash reports (plan line B48). The reference writes a minidump to the temporary folder when it stops on an error,
//! says where it is and offers a copy on the Desktop; BrailleCraft writes a text report instead, which its owner can
//! read before giving it to anyone (on Windows with a minidump beside it when the error was not in Rust code).
//!
//! This is the part every system shares: the report's text, the Desktop folder's place, and which panics are not
//! the end of the program because the code that called takes them as an answer ([`guarded`]).

use std::cell::Cell;
use std::path::{Path, PathBuf};

thread_local! {
    static GUARDS: Cell<u32> = const { Cell::new(0) };
}

/// Runs `f`; a panic in it is given back as an error and is not a crash: no report is written.
pub fn guarded<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    GUARDS.with(|g| g.set(g.get() + 1));
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    GUARDS.with(|g| g.set(g.get() - 1));
    out
}

/// Whether a panic on this thread now would be taken by [`guarded`].
pub fn is_guarded() -> bool {
    GUARDS.try_with(|g| g.get() > 0).unwrap_or(false)
}

/// The report's file name, in the temporary folder and on the Desktop.
pub const FILE_NAME: &str = "braillecraft-crash.txt";

/// The first lines of every report: what it is, and the program and the system it comes from.
pub fn heading(version: &str, build: &str, system: &str) -> String {
    format!(
        "BrailleCraft crash report\n\
         This file is only on this computer: BrailleCraft sends it to no one. Read it before you give it to anyone;\n\
         the error can quote a few words of the document that was open.\n\n\
         Version: {version}\nBuilt: {build}\nSystem: {system}\n"
    )
}

/// The lines about the error itself: when (UTC), the last menu command, the message, where in the program, and the
/// calls that led there.
pub fn details(when: (i64, u32, u32, u32, u32, u32), command: &str, message: &str, place: &str, calls: &str) -> String {
    let (y, mo, d, h, mi, s) = when;
    let command = if command.is_empty() { "none" } else { command };
    format!("Time: {y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC\nLast menu command: {command}\nError: {message}\nAt: {place}\n\nCalls:\n{calls}\n")
}

/// The Desktop folder on Linux as the user's folders file (user-dirs.dirs) names it, else "Desktop" in `home`. The
/// file's line is XDG_DESKTOP_DIR="$HOME/Schreibtisch" or an absolute path.
pub fn desktop_folder(home: &Path, user_dirs: Option<&str>) -> PathBuf {
    let named = user_dirs.into_iter().flat_map(str::lines).find_map(|l| {
        let v = l.trim().strip_prefix("XDG_DESKTOP_DIR=")?.trim().trim_matches('"');
        match v.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => Path::new(v).is_absolute().then(|| PathBuf::from(v)),
        }
    });
    named.unwrap_or_else(|| home.join("Desktop"))
}

/// Copies `from` into `folder` under its own name, or the first of "name (2).txt", "name (3).txt" ... that is free:
/// an earlier report is not written over. Answers the copy's path.
pub fn copy_beside(from: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    let stem = from.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let to = (1..)
        .map(|n| folder.join(if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") }))
        .find(|p| !p.exists())
        .unwrap_or_else(|| folder.join(FILE_NAME));
    std::fs::copy(from, &to)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guarded_panic_is_an_answer() {
        assert!(!is_guarded());
        assert_eq!(guarded(|| (is_guarded(), 7)).unwrap(), (true, 7));
        assert!(guarded(|| if is_guarded() { panic!("taken") }).is_err());
        assert!(!is_guarded());
    }

    // The names in it are absolute paths of Linux and macOS.
    #[cfg(unix)]
    #[test]
    fn the_desktop_is_where_the_system_says() {
        let home = Path::new("/home/a");
        let at = |t: Option<&str>| desktop_folder(home, t);
        assert_eq!(at(None), home.join("Desktop"));
        assert_eq!(at(Some("# x\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\n")), home.join("Schreibtisch"));
        assert_eq!(at(Some("XDG_DESKTOP_DIR=\"/data/desk\"")), Path::new("/data/desk"));
        assert_eq!(at(Some("XDG_DESKTOP_DIR=\"$HOME/\"")), home.to_path_buf());
        assert_eq!(at(Some("XDG_MUSIC_DIR=\"$HOME/Music\"")), home.join("Desktop"));
    }

    #[test]
    fn a_report_says_what_happened_and_an_earlier_copy_is_kept() {
        let text = heading("1.2", "today", "Linux") + &details((2026, 12, 24, 5, 6, 7), "", "index out of range", "a.rs:3", "0: main");
        for part in ["Version: 1.2", "Time: 2026-12-24 05:06:07 UTC", "Last menu command: none", "Error: index out of range", "At: a.rs:3", "0: main"] {
            assert!(text.contains(part), "{part}");
        }
        let dir = std::env::temp_dir().join(format!("bc-crash-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("desk")).unwrap();
        let from = dir.join(FILE_NAME);
        for (n, name) in [(1, FILE_NAME), (2, "braillecraft-crash (2).txt")] {
            std::fs::write(&from, n.to_string()).unwrap();
            assert_eq!(copy_beside(&from, &dir.join("desk")).unwrap(), dir.join("desk").join(name));
        }
        assert_eq!(std::fs::read_to_string(dir.join("desk").join(FILE_NAME)).unwrap(), "1");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
