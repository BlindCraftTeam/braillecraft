//! BrailleCraft's Word add-in (packaging/word: BrailleCraft.dotm, built by make_dotm.py and shipped beside the
//! program in the folder "word") is offered for installing at every start-up, on Windows and macOS, into Word's
//! Startup folder, where Word loads it as an add-in for every document (re/spec/B-batch/B11-B12-B15.md, B15).
//!
//! What it does, for each shipped template:
//! - Finds Word's folder. Windows: only when HKEY_CURRENT_USER\Software\Microsoft\Office has a version subkey (its
//!   name starts with a digit); each version's Common\General value Templates or Startup names the folder (relative to
//!   %APPDATA%\Microsoft, or %APPDATA%\Microsoft\Word for Startup, or a whole path); the first that exists is used,
//!   else %APPDATA%\Microsoft\Templates or %APPDATA%\Microsoft\Word\Startup when it exists. macOS: only when
//!   /Applications/Microsoft Word.app exists, the Office group container's Templates.localized or
//!   Startup.localized/Word, when it exists (INFERENCE: Office for Mac's documented folders). Anywhere else, or with
//!   no folder: nothing is done and nothing is said.
//! - Compares the shipped file's modification time with the installed one's: missing, asks to install (2104);
//!   shipped newer by more than 25 hours, asks to update (2110); installed newer by more than 25 hours, asks to
//!   replace it with the older shipped one, No the default (2108); within 25 hours, nothing. The 25 hours are 0 when
//!   the setting Global/NoTimeSlop is a number other than 0. A missing file with an older name installed asks 2110.
//! - Asks with dialog 1056 (Yes 4, No 5, "Do not ask this again" 8), unless an answer is kept: section AddIns, key
//!   "word-<file name>-<8 hexadecimal digits>" (the shipped file's time as a file date and time), the answer plus
//!   one, as jaws_install.rs keeps its answer, so a new add-in asks again.
//! - On Yes, copies the file (keeping the shipped file's time, so the next start compares equal), then removes the
//!   files of older names from both folders.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// The settings section the kept answers are in.
pub const SETTINGS_SECTION: &str = "AddIns";
/// The time difference within which the installed file counts as the shipped one (25 hours, for time zones).
pub const SLOP_SECONDS: i64 = 90_000;

/// Word's folders a template goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Templates,
    Startup,
}

/// A template shipped for Word: its file, the folder it goes in, the dialog that asks, its name in the question and
/// the file names it had before (removed once it is installed).
pub struct Template {
    pub file: &'static str,
    pub folder: Folder,
    pub dialog: i32,
    pub what: &'static str,
    pub old_names: &'static [&'static str],
}

/// The shipped templates. Dialog 1057 (the same question without 1056's note) is for a template that goes in the
/// Templates folder; BrailleCraft ships none yet.
pub const TEMPLATES: &[Template] =
    &[Template { file: "BrailleCraft.dotm", folder: Folder::Startup, dialog: 1056, what: "the BrailleCraft Word add-in", old_names: &[] }];

/// What the question offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    Install,
    Update,
    Downgrade,
}

/// The offer for a shipped file of time `source` (seconds) against the installed one's (`dest`, None when missing);
/// None when there is nothing to ask.
pub fn decide(source: i64, dest: Option<i64>, older_found: bool, slop: i64) -> Option<Offer> {
    match dest {
        None if older_found => Some(Offer::Update),
        None => Some(Offer::Install),
        Some(d) if source - d > slop => Some(Offer::Update),
        Some(d) if d - source > slop => Some(Offer::Downgrade),
        Some(_) => None,
    }
}

/// The question (messages 2104, 2110 and 2108) about `what`.
pub fn question(offer: Offer, what: &str) -> String {
    match offer {
        Offer::Install => bc_core::tr!("Would you like to install {what}?", what),
        Offer::Update => bc_core::tr!(
            "BrailleCraft has detected that an older version of {what} is installed than the one packaged with BrailleCraft.  Would you like to update your copy?", what
        ),
        Offer::Downgrade => bc_core::tr!(
            "BrailleCraft has detected that a newer version of {what} is installed than the one packaged with BrailleCraft.  Would you like to replace your version with the older one packaged with this version of BrailleCraft?", what
        ),
    }
}

/// The key the "Do not ask this again" answer is kept under.
pub fn answer_key(file: &str, source_seconds: i64) -> String {
    format!("word-{file}-{:08x}", bc_core::autosave::dos_stamp(source_seconds).unwrap_or(0))
}

/// Windows: the folder from %APPDATA% (`app_data`), the versions' Templates or Startup values (`overrides`, one per
/// Office version subkey found, None where the value is not set) and `exists`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_folder(folder: Folder, app_data: &Path, overrides: &[Option<String>], exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if overrides.is_empty() {
        return None;
    }
    let base = match folder {
        Folder::Templates => app_data.join("Microsoft"),
        Folder::Startup => app_data.join("Microsoft").join("Word"),
    };
    let default = base.join(match folder {
        Folder::Templates => "Templates",
        Folder::Startup => "Startup",
    });
    overrides.iter().flatten().map(|o| base.join(o)).chain(Some(default)).find(|p| exists(p))
}

/// macOS: the folder in the Office group container of `home`, when Word is installed and the folder exists.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_folder(folder: Folder, home: &Path, word_installed: bool, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let content = home.join("Library/Group Containers/UBF8T346G9.Office/User Content.localized");
    let p = match folder {
        Folder::Templates => content.join("Templates.localized"),
        Folder::Startup => content.join("Startup.localized").join("Word"),
    };
    (word_installed && exists(&p)).then_some(p)
}

/// Word's folder on this computer; None when Word is not found (and on systems other than Windows and macOS).
fn word_folder(folder: Folder) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use crate::jaws_install::reg;
        const OFFICE: &str = "Software\\Microsoft\\Office";
        let app_data = PathBuf::from(std::env::var_os("APPDATA")?);
        let value = if folder == Folder::Templates { "Templates" } else { "Startup" };
        let overrides: Vec<Option<String>> = reg::subkeys(reg::HKEY_CURRENT_USER, OFFICE)?
            .into_iter()
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            .map(|v| reg::string_value(reg::HKEY_CURRENT_USER, &format!("{OFFICE}\\{v}\\Common\\General"), value))
            .collect();
        windows_folder(folder, &app_data, &overrides, Path::is_dir)
    }
    #[cfg(target_os = "macos")]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        mac_folder(folder, &home, Path::new("/Applications/Microsoft Word.app").is_dir(), Path::is_dir)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = folder;
        None
    }
}

fn seconds(p: &Path) -> Option<i64> {
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    Some(t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

/// The answer to a question: Yes, and whether "Do not ask this again" was checked.
pub struct Answer {
    pub yes: bool,
    pub do_not_ask_again: bool,
}

/// The whole check for the templates in `source` (the shipped "word" folder). `kept(key)` gives a kept answer,
/// `keep(key, yes)` keeps one, `ask(dialog, question, yes_default)` asks.
pub fn check(
    source: &Path,
    no_time_slop: bool,
    kept: impl Fn(&str) -> Option<bool>,
    keep: impl Fn(&str, bool),
    mut ask: impl FnMut(i32, &str, bool) -> Answer,
    folder_of: impl Fn(Folder) -> Option<PathBuf>,
) {
    let slop = if no_time_slop { 0 } else { SLOP_SECONDS };
    for t in TEMPLATES {
        let src = source.join(t.file);
        let (Some(src_time), Some(dest_dir)) = (seconds(&src), folder_of(t.folder)) else { continue };
        let dest = dest_dir.join(t.file);
        let folders: Vec<PathBuf> = [Folder::Startup, Folder::Templates].into_iter().filter_map(&folder_of).collect();
        let old: Vec<PathBuf> = folders.iter().flat_map(|f| t.old_names.iter().map(move |n| f.join(n))).filter(|p| p.is_file()).collect();
        let Some(offer) = decide(src_time, seconds(&dest), !old.is_empty(), slop) else { continue };
        let key = answer_key(t.file, src_time);
        let yes = kept(&key).unwrap_or_else(|| {
            let a = ask(t.dialog, &question(offer, t.what), offer != Offer::Downgrade);
            if a.do_not_ask_again {
                keep(&key, a.yes);
            }
            a.yes
        });
        if yes && copy_keeping_time(&src, &dest, src_time).is_ok() {
            for p in &old {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// Copies `src` to `dest` and gives the copy the source's time (std::fs::copy does not keep it everywhere).
fn copy_keeping_time(src: &Path, dest: &Path, time: i64) -> std::io::Result<()> {
    std::fs::copy(src, dest)?;
    std::fs::File::options().write(true).open(dest)?.set_modified(UNIX_EPOCH + Duration::from_secs(time.max(0) as u64))
}

/// At start-up: the check with the program's settings and dialogs 1056 and 1057 (the question in static 6, focus on
/// Yes or, for a downgrade, on No).
pub fn start_up(source: &Path) {
    use crate::settings_store;
    let section = SETTINGS_SECTION;
    let no_slop = settings_store::get_text("Global", "NoTimeSlop").and_then(|v| v.trim().parse::<i64>().ok()).is_some_and(|n| n != 0);
    check(
        source,
        no_slop,
        |key| settings_store::kept_answer(section, key).map(|a| a == 1),
        |key, yes| settings_store::keep_answer(section, key, u32::from(yes)),
        |dialog, text, yes_default| ask(crate::commands::open_dialog(dialog, None), text, yes_default),
        word_folder,
    );
}

/// Asks in dialog 1056 or 1057 (`d`): the question, Yes and No, and "Do not ask this again".
pub fn ask(d: crate::dlg::Dlg, text: &str, yes_default: bool) -> Answer {
    d.set_text(6, text);
    d.closes_with(4);
    d.closes_with(5);
    let closed = d.show_focused(if yes_default { 4 } else { 5 });
    let answer = Answer { yes: closed == 4, do_not_ask_again: d.checked(8) };
    d.destroy();
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_template_decision_table() {
        let s = 1_000_000;
        assert_eq!(decide(s, None, false, SLOP_SECONDS), Some(Offer::Install));
        assert_eq!(decide(s, None, true, SLOP_SECONDS), Some(Offer::Update));
        assert_eq!(decide(s, Some(s - SLOP_SECONDS - 1), false, SLOP_SECONDS), Some(Offer::Update));
        assert_eq!(decide(s, Some(s + SLOP_SECONDS + 1), false, SLOP_SECONDS), Some(Offer::Downgrade));
        assert_eq!(decide(s, Some(s - SLOP_SECONDS), false, SLOP_SECONDS), None);
        assert_eq!(decide(s, Some(s + 3600), false, SLOP_SECONDS), None);
        // NoTimeSlop: any difference asks.
        assert_eq!(decide(s, Some(s + 1), false, 0), Some(Offer::Downgrade));
        assert_eq!(decide(s, Some(s), false, 0), None);
        assert!(question(Offer::Install, "x").starts_with("Would you like to install x?"));
    }

    #[test]
    fn word_template_answer_key() {
        // 2026-10-18 13:45:30 UTC as a file date and time.
        assert_eq!(answer_key("BrailleCraft.dotm", 1_792_331_130), format!("word-BrailleCraft.dotm-{:08x}", bc_core::autosave::dos_stamp(1_792_331_130).unwrap()));
        assert_eq!(answer_key("a.dotm", 1_792_331_130).len(), "word-a.dotm-".len() + 8);
    }

    #[test]
    fn word_template_folders() {
        let app = Path::new("/a");
        let all = |_: &Path| true;
        // No Office version key: Word is not found.
        assert_eq!(windows_folder(Folder::Startup, app, &[], all), None);
        assert_eq!(windows_folder(Folder::Startup, app, &[None], all), Some(PathBuf::from("/a/Microsoft/Word/Startup")));
        assert_eq!(windows_folder(Folder::Templates, app, &[None], all), Some(PathBuf::from("/a/Microsoft/Templates")));
        // A version's own value, relative or whole, when that folder exists; else the next, then the default.
        let only = |p: &Path| p == Path::new("/a/Microsoft/Word/Mine");
        assert_eq!(windows_folder(Folder::Startup, app, &[Some("Gone".into()), Some("Mine".into())], only), Some(PathBuf::from("/a/Microsoft/Word/Mine")));
        assert_eq!(windows_folder(Folder::Startup, app, &[Some("/x/Start".into())], |p: &Path| p == Path::new("/x/Start")), Some(PathBuf::from("/x/Start")));
        assert_eq!(windows_folder(Folder::Startup, app, &[None], |_: &Path| false), None);
        let home = Path::new("/Users/u");
        let startup = home.join("Library/Group Containers/UBF8T346G9.Office/User Content.localized/Startup.localized/Word");
        assert_eq!(mac_folder(Folder::Startup, home, true, all), Some(startup));
        assert_eq!(mac_folder(Folder::Startup, home, false, all), None);
    }

    #[test]
    fn word_template_check_copies_and_keeps_time() {
        let dir = std::env::temp_dir().join(format!("bc-word-template-{}", std::process::id()));
        let (src, word) = (dir.join("word"), dir.join("Startup"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&word).unwrap();
        std::fs::write(src.join("BrailleCraft.dotm"), b"dotm").unwrap();
        let asked = std::cell::Cell::new(0);
        let run = || {
            check(&src, false, |_| None, |_, _| {}, |id, _, yes_default| {
                assert_eq!((id, yes_default), (1056, true));
                asked.set(asked.get() + 1);
                Answer { yes: true, do_not_ask_again: false }
            }, |_| Some(word.clone()))
        };
        run();
        assert_eq!(std::fs::read(word.join("BrailleCraft.dotm")).unwrap(), b"dotm");
        // Installed with the shipped time: the next start asks nothing.
        run();
        assert_eq!(asked.get(), 1);
        let _ = std::fs::remove_file(word.join("BrailleCraft.dotm"));
        let _ = std::fs::remove_file(src.join("BrailleCraft.dotm"));
        let _ = std::fs::remove_dir(&word);
        let _ = std::fs::remove_dir(&src);
        let _ = std::fs::remove_dir(&dir);
    }
}
