//! Where BrailleCraft's programs find their data and keep their settings, shared by the desktop program and the
//! command-line program.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The user's BrailleCraft settings folder: $XDG_CONFIG_HOME/BrailleCraft or ~/.config/BrailleCraft on Linux,
/// ~/Library/Application Support/BrailleCraft on macOS, %APPDATA%\BrailleCraft on Windows (where the settings themselves are
/// in the registry, the folder holds the files beside them).
pub fn settings_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("BrailleCraft"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    Some(if cfg!(target_os = "macos") {
        static FOLDER: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        return FOLDER.get_or_init(|| home.map(|h| mac_folder(&h))).clone();
    } else {
        match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            Some(c) => PathBuf::from(c).join("BrailleCraft"),
            None => home?.join(".config").join("BrailleCraft"),
        }
    })
}

/// macOS: the settings folder under Application Support. Up to 0.2 it was ~/Library/Preferences/BrailleCraft; that one is
/// moved, with all that is in it, the first time, and stays in use when it cannot be moved.
fn mac_folder(home: &Path) -> PathBuf {
    let library = home.join("Library");
    let new = library.join("Application Support").join("BrailleCraft");
    let old = library.join("Preferences").join("BrailleCraft");
    if new.exists() || !old.is_dir() {
        return new;
    }
    let moved = std::fs::create_dir_all(library.join("Application Support")).and_then(|_| std::fs::rename(&old, &new));
    if moved.is_ok() || new.exists() { new } else { old }
}

/// The folder of the templates a user makes for themselves (Document, Create Template, "Save for Me Only"): Templates
/// in the settings folder, as the settings folder holds the user's other files.
pub fn user_templates_dir() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("Templates"))
}

/// The folder of templates shared with the computer's other users ("Share with Others"): Shared under the program's
/// templates folder `templates` when that can be written to, else the per-machine folder of `machine_templates_dir`
/// (INFERENCE: the all-users data folder, as the shared settings folder of the user's own templates' scheme).
pub fn shared_templates_dir(templates: &Path) -> PathBuf {
    shared_templates_in(templates, machine_templates_dir())
}

/// The shared folders templates are read from: the one written to, and the program's own Shared folder when that is
/// another folder and exists (templates put there before, or by the installer, are still listed).
pub fn shared_template_folders(templates: &Path) -> Vec<PathBuf> {
    let write = shared_templates_dir(templates);
    let own = templates.join("Shared");
    if own != write && own.is_dir() { vec![write, own] } else { vec![write] }
}

/// The per-machine Templates folder every user can write to: %ProgramData%\BrailleCraft\Templates on Windows,
/// /Users/Shared/BrailleCraft/Templates on macOS, /var/lib/braillecraft/Templates on Linux (the packages make it
/// writable by everyone, with the sticky bit).
pub fn machine_templates_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join("BrailleCraft").join("Templates"))
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from("/Users/Shared/BrailleCraft/Templates"))
    } else {
        Some(PathBuf::from("/var/lib/braillecraft/Templates"))
    }
}

fn shared_templates_in(templates: &Path, machine: Option<PathBuf>) -> PathBuf {
    let own = templates.join("Shared");
    if writable_dir(&own) {
        return own;
    }
    // Neither can be written to: the program's folder, so the write fails with its message as before.
    machine.filter(|m| writable_dir(m)).unwrap_or(own)
}

/// Writes `bytes` as the file at `path`, over the one there, in place: the file keeps its owner, its permissions and
/// the links to it, and no copy is kept beside it. One that cannot be opened for writing is left as it is; when the
/// writing fails halfway (a full disk), what the file held is put back. The error is the message to show.
pub fn write_over(path: &Path, bytes: impl AsRef<[u8]>) -> Result<(), String> {
    write_over_with(path, bytes.as_ref(), |file, bytes| {
        file.write_all(bytes)?;
        // A full disk can show only here. What cannot be synced (a pipe, some network folders) says so and is written.
        match file.sync_all() {
            Err(e) if matches!(e.kind(), std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported) => Ok(()),
            r => r,
        }
    })
}

fn write_over_with(path: &Path, bytes: &[u8], write: impl FnOnce(&mut std::fs::File, &[u8]) -> std::io::Result<()>) -> Result<(), String> {
    // The system's words, without its number for them.
    let why = |e: std::io::Error| {
        let text = e.to_string();
        text.split(" (os error").next().unwrap_or(&text).to_string()
    };
    let before = std::fs::metadata(path).ok();
    let held = before.as_ref().filter(|m| m.is_file()).and_then(|_| std::fs::read(path).ok());
    let mut file = std::fs::File::create(path).map_err(|e| crate::tr!("Unable to open file: {}\n{}.", path.display(), why(e).trim_end_matches('.')))?;
    let Err(e) = write(&mut file, bytes) else { return Ok(()) };
    drop(file);
    let back = match (&held, &before) {
        (Some(held), _) => std::fs::write(path, held).is_ok(),
        (None, None) => std::fs::remove_file(path).is_ok(),
        (None, Some(_)) => false,
    };
    let after = if !back {
        crate::mark!("The file is not whole.")
    } else if held.is_some() {
        crate::mark!("The file is as it was before.")
    } else {
        crate::mark!("No file was made.")
    };
    Err(crate::tr!("Error writing information to file; disk may be full.\n{}\n{}. {after}", path.display(), why(e).trim_end_matches('.'), after))
}

/// Whether files can be made in `dir`: a probe file is written and removed, in the folder made for the test when it
/// is missing and removed again after it, so a check leaves nothing behind (the folder is made when a template is
/// saved; an uninstall would otherwise leave an empty Shared folder in the program's folder).
fn writable_dir(dir: &Path) -> bool {
    let missing: Vec<&Path> = dir.ancestors().take_while(|d| !d.exists()).collect();
    let probe = dir.join(".braillecraft-write-test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, b"").is_ok() && std::fs::remove_file(&probe).is_ok();
    // Deepest first; a folder something else has put a file in since stays.
    for d in missing {
        let _ = std::fs::remove_dir(d);
    }
    ok
}

/// A data folder (tables, templates, embossers, ...) found beside the running program: next to the executable, in
/// the macOS bundle's Resources, under ../share/braillecraft, or, for a program run from its build tree, at
/// `source` (a path relative to the workspace root, found by walking up from the executable to the Cargo.toml that
/// holds the workspace). The folder counts when it holds `marker`.
pub fn resource_dir(installed: &str, source: &str, marker: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    let mut candidates = vec![dir.join(installed), dir.join("../Resources").join(installed), dir.join("../share/braillecraft").join(installed)];
    if let Some(root) = workspace_root(&dir) {
        candidates.push(root.join(source));
    }
    candidates.into_iter().find(|d| d.join(marker).is_file())
}

/// The workspace root above a build folder: the nearest ancestor holding a Cargo.toml with a [workspace] table.
/// Eight levels: newer Cargo puts test programs in target/debug/build/<crate>/<hash>/out, six below the root.
fn workspace_root(from: &Path) -> Option<PathBuf> {
    let mut dir = from.to_path_buf();
    for _ in 0..8 {
        let cargo = dir.join("Cargo.toml");
        if std::fs::read_to_string(&cargo).is_ok_and(|t| t.contains("[workspace]")) {
            return Some(dir);
        }
        dir = dir.parent()?.to_path_buf();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_older_mac_settings_folder_is_moved_once() {
        let home = std::env::temp_dir().join(format!("bc-mac-home-{}", std::process::id()));
        let old = home.join("Library/Preferences/BrailleCraft");
        let new = home.join("Library/Application Support/BrailleCraft");
        assert_eq!(mac_folder(&home), new, "a new user's");
        std::fs::create_dir_all(old.join("Templates")).unwrap();
        std::fs::write(old.join("settings.ini"), "a=1").unwrap();
        assert_eq!(mac_folder(&home), new);
        assert_eq!(std::fs::read_to_string(new.join("settings.ini")).unwrap(), "a=1");
        assert!(new.join("Templates").is_dir() && !old.exists());
        // An older version run afterwards makes its folder again: the new one stays as it is.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.ini"), "a=2").unwrap();
        assert_eq!(mac_folder(&home), new);
        assert_eq!(std::fs::read_to_string(new.join("settings.ini")).unwrap(), "a=1");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_the_file_as_it_was() {
        let dir = std::env::temp_dir().join(format!("bc-write-over-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.dxp");
        let fails = |f: &mut std::fs::File, b: &[u8]| {
            f.write_all(&b[..2])?;
            Err(std::io::Error::other("no room"))
        };
        assert!(write_over_with(&file, b"new text", fails).unwrap_err().ends_with("no room. No file was made."));
        assert!(!file.exists());
        write_over(&file, "the first text, longer").unwrap();
        assert!(write_over_with(&file, b"new text", fails).unwrap_err().ends_with("no room. The file is as it was before."));
        assert_eq!(std::fs::read(&file).unwrap(), b"the first text, longer");
        write_over(&file, "short").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"short");
        // One that cannot be opened: a folder.
        assert!(write_over(&dir, "x").unwrap_err().starts_with("Unable to open file: "));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shared_templates_fall_back_when_program_folder_read_only() {
        let base = std::env::temp_dir().join(format!("bc-shared-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        // A file where the program's templates folder should be: nothing can be made under it (even by root).
        let program = base.join("program-templates");
        std::fs::write(&program, b"").unwrap();
        let machine = base.join("machine").join("Templates");
        assert_eq!(shared_templates_in(&program, Some(machine.clone())), machine);
        // The check makes no folder that stays: neither Templates nor the machine folder above it.
        assert!(!base.join("machine").exists());
        // A writable program folder is used as it was, and its Shared folder is not left behind by the check.
        let writable = base.join("templates");
        assert_eq!(shared_templates_in(&writable, Some(machine.clone())), writable.join("Shared"));
        assert!(!writable.exists());
        // A Shared folder that is already there stays, with nothing added to it.
        std::fs::create_dir_all(writable.join("Shared")).unwrap();
        assert_eq!(shared_templates_in(&writable, Some(machine.clone())), writable.join("Shared"));
        assert_eq!(std::fs::read_dir(writable.join("Shared")).unwrap().count(), 0);
        // Neither writable: the program's folder, so the write reports its error.
        assert_eq!(shared_templates_in(&program, Some(program.join("x"))), program.join("Shared"));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
