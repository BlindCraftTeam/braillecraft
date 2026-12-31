//! Help, Check for Updates (3210, spec B11-B12 section B12): the latest release of BrailleCraft on GitHub
//! (BlindCraftTeam/braillecraft, the releases API) against the running version; when it is newer, the offer to
//! install it: one request, then a message for up to date, newer or no connection (2218), and the install:
//! - Windows: the setup.exe is downloaded to the temporary folder, its size and SHA-256 checked, and it is started
//!   after every open document's save question, BrailleCraft ending; a copy installed just for the user is updated
//!   just for the user, one installed for everyone for everyone. A copy unpacked from the .zip (no uninstaller beside
//!   it) is offered the release page.
//! - macOS: the .dmg is downloaded and checked (the universal one, else the one for this Mac's processor), mounted,
//!   and its BrailleCraft.app copied over the running one, which is started again.
//! - Linux: running as a Flatpak, the host's flatpak installs the new bundle; as an AppImage, the new AppImage
//!   replaces it in place and is started; installed from a package,
//!   the .deb, .rpm or Arch package is installed by the system's package tool through pkexec (the system's password
//!   prompt), and BrailleCraft is started again. A copy built from its source by packaging/linux/install.sh (its
//!   source-install file beside the program names the source folder) is told how to update itself: get the new
//!   source and run the install script again; the start-up check says so once for each release.
//!
//! The answers kept, under Mutable (so Global, Notification Settings clears them with the others):
//! - UpdateCheckAtStart: yes or no, whether the check also runs at start-up; asked once, at the first Check for
//!   Updates.
//! - UpdateDeclined: the release (tag) whose offer was turned down; the start-up check does not offer it again, a
//!   newer one is offered (Check for Updates itself always offers).
//! - UpdateFile: the setup.exe an update downloaded on Windows, which the next start removes.

use bc_core::ui_text::tr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use wxdragon::prelude::*;

use crate::commands::message;
use crate::settings_store;

// The newest release first, pre-releases (tags with a hyphen, such as v1.2.0-rc1) included, which the
// releases/latest address leaves out.
const LATEST: &str = "https://api.github.com/repos/BlindCraftTeam/braillecraft/releases?per_page=1";
const SECTION: &str = "Mutable";
const AT_START: &str = "UpdateCheckAtStart";
const DECLINED: &str = "UpdateDeclined";
const DOWNLOADED: &str = "UpdateFile";

/// 2218; Help, Translate Help shows it too when the online help does not answer.
pub const NO_CONNECTION: &str =
    bc_core::mark!("The automatic update check failed to connect to the BrailleCraft web site.  Please check your internet connection and try again.");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// "sha256:<hex>" as GitHub gives it for each asset, when it does.
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub page: String,
    pub assets: Vec<Asset>,
}

/// A release as the releases API gives it (the fields used; any other is left alone).
pub fn parse(json: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let tag = text(&v, "tag_name");
    if tag.is_empty() {
        return Err("the release has no tag".into());
    }
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|list| {
            list.iter()
                .map(|a| Asset {
                    name: text(a, "name"),
                    url: text(a, "browser_download_url"),
                    size: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                    digest: a.get("digest").and_then(|d| d.as_str()).map(str::to_string),
                })
                .filter(|a| !a.name.is_empty() && a.url.starts_with("https://"))
                .collect()
        })
        .unwrap_or_default();
    Ok(Release { name: text(&v, "name"), page: text(&v, "html_url"), tag, assets })
}

/// A version's numbers and whether it is a pre-release ("1.2.0-rc1"); a leading "v" is passed over, a missing number
/// is 0.
fn version_key(v: &str) -> ([u64; 3], Pre) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or(v);
    let (main, pre) = v.split_once('-').unwrap_or((v, ""));
    let mut n = [0u64; 3];
    for (i, part) in main.split('.').take(3).enumerate() {
        n[i] = part.parse().unwrap_or(0);
    }
    // The pre-release part in runs of digits and of other characters ("rc10" is "rc" and 10).
    let mut parts: Vec<(u64, String)> = Vec::new();
    let mut digits = None;
    for c in pre.chars() {
        if digits != Some(c.is_ascii_digit()) {
            digits = Some(c.is_ascii_digit());
            parts.push((0, String::new()));
        }
        parts.last_mut().unwrap().1.push(c);
    }
    for p in &mut parts {
        if let Ok(k) = p.1.parse() {
            *p = (k, String::new());
        }
    }
    (n, (pre.is_empty(), parts))
}

/// A version's place among those of the same numbers: true for the release itself, which comes after its pre-releases,
/// and the pre-release part's runs of digits, by value, and of other characters.
type Pre = (bool, Vec<(u64, String)>);

/// Whether release `tag` is newer than version `running`: by the numbers, a pre-release older than the release of the
/// same numbers, and two pre-releases by their own parts.
pub fn newer(tag: &str, running: &str) -> bool {
    version_key(tag) > version_key(running)
}

/// How BrailleCraft was installed, which decides the installer it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Windows: the NSIS setup.exe (plan line B53; the .msi before it).
    Setup,
    Dmg,
    AppImage,
    Deb,
    Rpm,
    /// The Arch Linux package (plan line B53).
    Arch,
    Flatpak,
}

/// The asset of the release for this system: the names the packaging gives them (packaging/, the Build workflow).
pub fn pick<'a>(assets: &'a [Asset], kind: Kind, arch: &str) -> Option<&'a Asset> {
    let arm = arch == "aarch64";
    let end = match kind {
        Kind::Setup => format!("-{}-setup.exe", if arm { "arm64" } else { "x64" }),
        // The universal disk image (plan line B53), else the one for this processor (0.1 and 0.2).
        Kind::Dmg => {
            if let Some(a) = assets.iter().find(|a| a.name.ends_with("-universal.dmg")) {
                return Some(a);
            }
            format!("-{}.dmg", if arm { "arm64" } else { "x86_64" })
        }
        Kind::AppImage => format!("-{arch}.AppImage"),
        Kind::Deb => format!("_{}.deb", if arm { "arm64" } else { "amd64" }),
        Kind::Rpm => format!(".{arch}.rpm"),
        Kind::Arch => format!("-{arch}.pkg.tar.zst"),
        Kind::Flatpak => format!("-{arch}.flatpak"),
    };
    assets.iter().find(|a| a.name.ends_with(&end))
}

/// The SHA-256 the release gives for `asset`: the asset's own digest, else its line in a SHA256SUMS asset
/// ("<hex>  <name>"), which `sums` reads.
pub fn expected_sha256(asset: &Asset, sums: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(hex) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        return Some(hex.to_ascii_lowercase());
    }
    let text = sums()?;
    text.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let hex = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset.name).then(|| hex.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------------ the requests

fn agent(whole: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(whole)
        .user_agent(format!("BrailleCraft/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The latest release; None when the repository has none yet (404). Err for no connection, a refusal (rate limit)
/// or an answer that cannot be read.
pub fn latest() -> Result<Option<Release>, String> {
    let answer = agent(Some(Duration::from_secs(20)))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call();
    match answer {
        Ok(mut r) => newest(&r.body_mut().read_to_string().map_err(|e| e.to_string())?),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// The first release of a release list as the releases API gives it (newest first); None for an empty list.
fn newest(json: &str) -> Result<Option<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    match v.as_array().and_then(|list| list.first()) {
        Some(first) => parse(&first.to_string()).map(Some),
        None => Ok(None),
    }
}

/// Whether `url` answers at all (Help, Translate Help's check before the browser is opened).
pub fn reachable(url: &str) -> bool {
    agent(Some(Duration::from_secs(15))).get(url).call().is_ok()
}

fn small_text(url: &str) -> Option<String> {
    agent(Some(Duration::from_secs(20))).get(url).call().ok()?.body_mut().read_to_string().ok()
}

/// Downloads `asset` to `to`, `progress` told the bytes so far (false from it stops), and checks the size and the
/// SHA-256 the release gives. The file is taken away again on any failure.
fn download(asset: &Asset, to: &Path, progress: &mut dyn FnMut(u64) -> bool, sums_url: Option<String>) -> Result<(), String> {
    let result = (|| {
        let mut r = agent(None).get(&asset.url).call().map_err(|e| e.to_string())?;
        let mut body = r.body_mut().with_config().limit(u64::MAX).reader();
        let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
        let mut sha = ring::digest::Context::new(&ring::digest::SHA256);
        let mut got = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = body.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            sha.update(&buf[..n]);
            got += n as u64;
            if !progress(got) {
                return Err(String::new());
            }
        }
        file.sync_all().map_err(|e| e.to_string())?;
        if asset.size != 0 && got != asset.size {
            return Err(DAMAGED.into());
        }
        let want = expected_sha256(asset, || sums_url.and_then(|u| small_text(&u)));
        match want {
            Some(w) if w == hex(sha.finish().as_ref()) => Ok(()),
            // INFERENCE: a release without any checksum is not installed (the owner ruling asks for the check).
            _ => Err(DAMAGED.into()),
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(to);
    }
    result
}

const DAMAGED: &str = bc_core::mark!("The downloaded file is damaged (check failed).  It was not installed.");

// ------------------------------------------------------------------ the command

/// Help, Check for Updates (`manual`), or the start-up check (the setting UpdateCheckAtStart): the release is asked for
/// off the window's thread and the answer handled on it.
pub fn check(manual: bool) {
    if manual && settings_store::get_text(SECTION, AT_START).is_none() {
        let yes = ask(bc_core::mark!("Should BrailleCraft also check for updates each time it starts?"), bc_core::mark!("Check at Start-up"), bc_core::mark!("Do Not Check"));
        settings_store::set_text(SECTION, AT_START, if yes { "yes" } else { "no" });
    }
    if manual {
        let _busy = BusyCursor::new(None);
        let answer = latest();
        answered(answer, true);
    } else {
        std::thread::spawn(|| {
            let answer = latest();
            wxdragon::call_after(Box::new(move || answered(answer, false)));
        });
    }
}

/// At start-up, once the window is up: the check when UpdateCheckAtStart says yes.
pub fn at_start_up() {
    // The setup.exe that installed this version is still open while its last page starts BrailleCraft: a later start
    // removes it then.
    if let Some(file) = settings_store::get_text(SECTION, DOWNLOADED) {
        if std::fs::remove_file(&file).is_ok() || !Path::new(&file).exists() {
            settings_store::set_text(SECTION, DOWNLOADED, "");
        }
    }
    if settings_store::get_text(SECTION, AT_START).as_deref() == Some("yes") {
        check(false);
    }
}

fn ask(text: &str, yes: &str, no: &str) -> bool {
    let d = MessageDialog::builder(&crate::dlg::over(), &tr(text), "BrailleCraft")
        .with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
        .build();
    d.set_yes_no_labels(&tr(yes), &tr(no));
    d.show_modal() == ID_YES
}

fn answered(answer: Result<Option<Release>, String>, manual: bool) {
    let running = env!("CARGO_PKG_VERSION");
    let release = match answer {
        Err(_) => {
            if manual {
                message(NO_CONNECTION);
            }
            return;
        }
        Ok(Some(r)) if newer(&r.tag, running) => r,
        Ok(_) => {
            if manual {
                message(&bc_core::tr!("You have the latest version of BrailleCraft ({running}).", running));
            }
            return;
        }
    };
    let tag = release.tag.trim_start_matches(['v', 'V']).to_string();
    if !manual && settings_store::get_text(SECTION, DECLINED).as_deref() == Some(release.tag.as_str()) {
        return;
    }
    if let Some(source) = source_install() {
        message(&bc_core::tr!("BrailleCraft {tag} is available (you have {running}).  This copy was built from its source in {}: get the new version's source there and run packaging/linux/install.sh again.", source.display(), tag, running));
        settings_store::set_text(SECTION, DECLINED, &release.tag);
        return;
    }
    let kind = installed_kind();
    let Some(asset) = kind.and_then(|k| pick(&release.assets, k, std::env::consts::ARCH)) else {
        message(&bc_core::tr!("BrailleCraft {tag} is available (you have {running}).  No installer for this system is attached to it.  The release page will open in your browser.", tag, running));
        open_page(&release.page);
        return;
    };
    let offer = bc_core::tr!("BrailleCraft {tag} is available (you have {running}).  Would you like to download and install it now?\n\nIf you choose Not Now, BrailleCraft will not offer this version again when it starts; Help, Check for Updates still does.", tag, running);
    if !ask(&offer, bc_core::mark!("Install"), bc_core::mark!("Not Now")) {
        settings_store::set_text(SECTION, DECLINED, &release.tag);
        return;
    }
    let sums = release.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt") || a.name.eq_ignore_ascii_case("SHA256SUMS")).map(|a| a.url.clone());
    install(kind.unwrap_or(Kind::Setup), asset.clone(), sums, &release.page);
}

fn open_page(url: &str) {
    if !url.is_empty() {
        wxdragon::utils::launch_default_browser(url, wxdragon::utils::BrowserLaunchFlags::Default);
    }
}

/// How the running program was installed: the setup.exe on Windows (its uninstaller beside the program), the .dmg on macOS (a BrailleCraft.app bundle), on
/// Linux an AppImage (the APPIMAGE variable its runtime sets) or the package that owns the program file. None when
/// it runs from elsewhere (a build folder), where only the release page is offered.
fn installed_kind() -> Option<Kind> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(windows) {
        exe.parent().is_some_and(|d| d.join("Uninstall.exe").is_file()).then_some(Kind::Setup)
    } else if cfg!(target_os = "macos") {
        app_bundle(&exe).map(|_| Kind::Dmg)
    } else if std::env::var_os("FLATPAK_ID").is_some() {
        Some(Kind::Flatpak)
    } else if std::env::var_os("APPIMAGE").is_some() {
        Some(Kind::AppImage)
    } else if owns("dpkg-query", &["-S"], &exe) {
        Some(Kind::Deb)
    } else if owns("rpm", &["-qf"], &exe) {
        Some(Kind::Rpm)
    } else if owns("pacman", &["-Qo"], &exe) {
        Some(Kind::Arch)
    } else {
        None
    }
}

/// The source folder of a copy built and installed from its source by packaging/linux/install.sh, which writes it
/// into the source-install file beside the program.
fn source_install() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let text = std::fs::read_to_string(exe.parent()?.join("source-install")).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

fn owns(tool: &str, args: &[&str], exe: &Path) -> bool {
    std::process::Command::new(tool)
        .args(args)
        .arg(exe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// The .app bundle the program file is in (BrailleCraft.app/Contents/MacOS/<program>).
fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension().map(|e| e == "app").unwrap_or(false)).then(|| bundle.to_path_buf())
}

/// Downloads the installer with a progress window (Cancel stops it), then installs as the system needs.
fn install(kind: Kind, asset: Asset, sums: Option<String>, page: &str) {
    let to = match kind {
        // Beside the AppImage, so it can be renamed over it.
        Kind::AppImage => match std::env::var_os("APPIMAGE") {
            Some(a) => PathBuf::from(format!("{}.new", PathBuf::from(a).display())),
            None => return,
        },
        // Inside the sandbox /tmp is its own; the app's cache folder is a real folder the host's flatpak can read.
        Kind::Flatpak => match std::env::var_os("XDG_CACHE_HOME") {
            Some(c) => PathBuf::from(c).join(&asset.name),
            None => return,
        },
        _ => std::env::temp_dir().join(&asset.name),
    };
    let total = asset.size.max(1);
    let progress = ProgressDialog::builder(&crate::dlg::over(), "BrailleCraft", &bc_core::tr!("Downloading {}...", asset.name), 1000)
        .with_style(ProgressDialogStyle::AppModal | ProgressDialogStyle::CanAbort | ProgressDialogStyle::AutoHide | ProgressDialogStyle::RemainingTime)
        .build();
    // The download runs on its own thread; this one keeps the progress window and its Cancel button live.
    let (tx, rx) = std::sync::mpsc::channel::<Result<u64, Result<(), String>>>();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (a, t, s) = (asset.clone(), to.clone(), stop.clone());
    std::thread::spawn(move || {
        let tx2 = tx.clone();
        let mut tell = move |n: u64| {
            let _ = tx2.send(Ok(n));
            !s.load(std::sync::atomic::Ordering::Relaxed)
        };
        let r = download(&a, &t, &mut tell, sums);
        let _ = tx.send(Err(r));
    });
    let outcome = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(n)) => {
                if !progress.update(((n * 1000) / total).min(999) as i32, None) {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Ok(Err(r)) => break r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if !progress.update(progress.get_value(), None) {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Err(_) => break Err(String::new()),
        }
    };
    progress.destroy();
    match outcome {
        Ok(()) => {}
        // Cancelled.
        Err(e) if e.is_empty() => return,
        Err(e) if e == DAMAGED => return message(DAMAGED),
        Err(_) => return message("The download failed.  Please check your internet connection and try again."),
    }
    if let Err(e) = run_installer(kind, &to) {
        message(&bc_core::tr!("The update could not be installed: {e}.  The release page will open in your browser.", e));
        open_page(page);
    }
}

/// The new setup.exe's arguments: the scope of the running copy, so a copy installed just for the user (under
/// %LOCALAPPDATA%\Programs) is updated just for the user and one installed for everyone for everyone, the
/// installer's pages shown.
fn setup_args(per_user: bool) -> Vec<std::ffi::OsString> {
    vec![if per_user { "/CurrentUser" } else { "/AllUsers" }.into()]
}

/// Whether the running program was installed just for the user: its file is under %LOCALAPPDATA%.
fn per_user_install() -> bool {
    match (std::env::current_exe(), std::env::var_os("LOCALAPPDATA")) {
        (Ok(exe), Some(local)) => exe.starts_with(local),
        _ => false,
    }
}

/// Starts BrailleCraft again from `program` and ends this one.
fn restart(program: &Path) {
    let _ = std::process::Command::new(program).spawn();
    crate::commands::end_program();
}

fn run_installer(kind: Kind, file: &Path) -> Result<(), String> {
    match kind {
        Kind::Setup => {
            if !crate::commands::ready_to_end() {
                return Ok(());
            }
            settings_store::set_text(SECTION, DOWNLOADED, &file.to_string_lossy());
            std::process::Command::new(file).args(setup_args(per_user_install())).spawn().map_err(|e| e.to_string())?;
            crate::commands::end_program();
            Ok(())
        }
        Kind::Dmg => {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let bundle = app_bundle(&exe).ok_or(bc_core::mark!("BrailleCraft is not running from its application bundle"))?;
            let mount = std::env::temp_dir().join(format!("braillecraft-update-{}", std::process::id()));
            run("hdiutil", &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-mountpoint".as_ref(), mount.as_os_str(), file.as_os_str()])?;
            let copied = (|| {
                let new_app = std::fs::read_dir(&mount)
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().map(|x| x == "app").unwrap_or(false))
                    .ok_or("the disk image holds no application")?;
                if !crate::commands::ready_to_end() {
                    return Ok(false);
                }
                let staged = bundle.with_extension("app.new");
                let old = bundle.with_extension("app.old");
                run("ditto", &[new_app.as_os_str(), staged.as_os_str()])?;
                std::fs::rename(&bundle, &old).map_err(|e| e.to_string())?;
                std::fs::rename(&staged, &bundle).map_err(|e| e.to_string())?;
                // The bundle replaced: its old copy (named <bundle>.app.old by the rename above) goes.
                if old.extension().map(|x| x == "old").unwrap_or(false) {
                    let _ = std::fs::remove_dir_all(&old);
                }
                Ok::<bool, String>(true)
            })();
            let _ = run("hdiutil", &["detach".as_ref(), mount.as_os_str()]);
            let _ = std::fs::remove_file(file);
            if copied? {
                let _ = std::process::Command::new("open").arg("-n").arg(&bundle).spawn();
                crate::commands::end_program();
            }
            Ok(())
        }
        Kind::AppImage => {
            let target = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("no AppImage")?);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
            }
            if !crate::commands::ready_to_end() {
                let _ = std::fs::remove_file(file);
                return Ok(());
            }
            std::fs::rename(file, &target).map_err(|e| e.to_string())?;
            restart(&target);
            Ok(())
        }
        Kind::Deb | Kind::Rpm | Kind::Arch => {
            let tool: Vec<&std::ffi::OsStr> = if kind == Kind::Deb {
                vec!["apt-get".as_ref(), "install".as_ref(), "-y".as_ref()]
            } else if kind == Kind::Arch {
                vec!["pacman".as_ref(), "-U".as_ref(), "--noconfirm".as_ref()]
            } else if Path::new("/usr/bin/dnf").exists() {
                vec!["dnf".as_ref(), "install".as_ref(), "-y".as_ref()]
            } else {
                vec!["rpm".as_ref(), "-U".as_ref()]
            };
            let mut args = tool;
            args.push(file.as_os_str());
            // Asked before the install: once its file is replaced, Linux names the running program "... (deleted)".
            let program = std::env::current_exe().map_err(|e| e.to_string())?;
            // pkexec asks for the administrator's password in the system's own prompt.
            run("pkexec", &args)?;
            let _ = std::fs::remove_file(file);
            message("The update is installed.  BrailleCraft will now start again.");
            if crate::commands::ready_to_end() {
                restart(&program);
            }
            Ok(())
        }
        // The bundle is installed by the host's flatpak (flatpak-spawn --host, allowed by the bundle's
        // --talk-name=org.freedesktop.Flatpak), for the user or the system as the running copy was, then the new
        // version is started and this one ends.
        Kind::Flatpak => {
            if !crate::commands::ready_to_end() {
                let _ = std::fs::remove_file(file);
                return Ok(());
            }
            let info = std::fs::read_to_string("/.flatpak-info").unwrap_or_default();
            let scope = if info.lines().any(|l| l.starts_with("app-path=/var/lib/flatpak/")) { "--system" } else { "--user" };
            let id = std::env::var("FLATPAK_ID").map_err(|e| e.to_string())?;
            let args: Vec<&std::ffi::OsStr> =
                vec!["--host".as_ref(), "flatpak".as_ref(), "install".as_ref(), scope.as_ref(), "-y".as_ref(), "--reinstall".as_ref(), "--bundle".as_ref(), file.as_os_str()];
            run("flatpak-spawn", &args)?;
            let _ = std::fs::remove_file(file);
            let _ = std::process::Command::new("flatpak-spawn").args(["--host", "flatpak", "run", &id]).spawn();
            crate::commands::end_program();
            Ok(())
        }
    }
}

fn run(tool: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let status = std::process::Command::new(tool).args(args).status().map_err(|e| format!("{tool}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(bc_core::tr!("{tool} ended with {status}", tool, status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer of the releases API for the first release (v0.1.0, published 2026-10-19), cut to the fields
    /// BrailleCraft reads and a few around them, in the shape GitHub gives.
    #[test]
    fn update_check_takes_the_newest_of_the_release_list() {
        let list = format!("[{}]", include_str!("../tests/data/release-latest.json"));
        assert_eq!(newest(&list).unwrap().unwrap().tag, "v0.1.0");
        assert!(newest("[]").unwrap().is_none());
    }

    const LATEST_V010: &str = include_str!("../tests/data/release-latest.json");

    #[test]
    fn update_check_reads_the_release_answer() {
        let r = parse(LATEST_V010).unwrap();
        assert_eq!(r.tag, "v0.1.0");
        assert_eq!(r.name, "BrailleCraft 0.1.0");
        assert_eq!(r.page, "https://github.com/BlindCraftTeam/braillecraft/releases/tag/v0.1.0");
        assert_eq!(r.assets.len(), 7);
        // 0.1.0 had a .msi and no setup.exe: no installer for Windows, so the release page.
        assert_eq!(pick(&r.assets, Kind::Setup, "x86_64"), None);
        let dmg = pick(&r.assets, Kind::Dmg, "aarch64").unwrap();
        assert_eq!(dmg.name, "BrailleCraft-0.1.0-arm64.dmg");
        assert!(expected_sha256(dmg, || None).is_some());
        assert_eq!(pick(&r.assets, Kind::Dmg, "x86_64"), None);
        assert_eq!(pick(&r.assets, Kind::AppImage, "x86_64").unwrap().name, "BrailleCraft-0.1.0-x86_64.AppImage");
        assert_eq!(pick(&r.assets, Kind::Deb, "x86_64").unwrap().name, "braillecraft_0.1.0_amd64.deb");
        assert_eq!(pick(&r.assets, Kind::Rpm, "x86_64").unwrap().name, "braillecraft-0.1.0-1.x86_64.rpm");
        let flatpak = [Asset { name: "BrailleCraft-0.1.1-x86_64.flatpak".into(), url: String::new(), size: 1, digest: None }];
        assert_eq!(pick(&flatpak, Kind::Flatpak, "x86_64").unwrap().name, "BrailleCraft-0.1.1-x86_64.flatpak");
        // From B53: the setup.exe on Windows, the universal disk image on either Mac, the Arch package.
        let named = |n: &str| Asset { name: n.into(), url: String::new(), size: 1, digest: None };
        let b53 = [
            named("BrailleCraft-0.3.0-x64-setup.exe"),
            named("BrailleCraft-0.3.0-x64.zip"),
            named("BrailleCraft-0.3.0-universal.dmg"),
            named("braillecraft-0.3.0-1-x86_64.pkg.tar.zst"),
            named("braillecraft-0.3.0-1.x86_64.rpm"),
        ];
        assert_eq!(pick(&b53, Kind::Arch, "x86_64").unwrap().name, "braillecraft-0.3.0-1-x86_64.pkg.tar.zst");
        assert_eq!(pick(&b53, Kind::Rpm, "x86_64").unwrap().name, "braillecraft-0.3.0-1.x86_64.rpm");
        assert_eq!(pick(&b53, Kind::Setup, "x86_64").unwrap().name, "BrailleCraft-0.3.0-x64-setup.exe");
        assert_eq!(pick(&b53, Kind::Dmg, "x86_64").unwrap().name, "BrailleCraft-0.3.0-universal.dmg");
        assert_eq!(pick(&b53, Kind::Dmg, "aarch64").unwrap().name, "BrailleCraft-0.3.0-universal.dmg");
        assert!(parse("{\"message\": \"Not Found\"}").is_err());
    }

    #[test]
    fn update_check_compares_versions() {
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(newer("v0.1.1", "0.1.0"));
        assert!(newer("0.2", "0.1.9"));
        assert!(newer("v1.0.0", "0.10.3"));
        assert!(!newer("v0.9.9", "0.10.0"));
        assert!(newer("v0.2.0", "0.2.0-rc1"));
        assert!(!newer("v0.2.0-rc2", "0.2.0"));
        assert!(newer("v0.2.0-rc2", "0.2.0-rc1"));
        assert!(newer("v0.2.0-rc10", "0.2.0-rc9"));
        assert!(!newer("v0.2.0-rc1", "0.2.0-rc1"));
        assert!(newer("v0.2.0-rc1", "0.2.0-beta3"));
    }

    #[test]
    fn update_check_takes_the_checksum_list_without_a_digest() {
        let a = Asset { name: "x.msi".into(), url: "https://h/x.msi".into(), size: 3, digest: None };
        assert_eq!(expected_sha256(&a, || Some("AB12  y.msi\nCD34 *x.msi\n".into())).as_deref(), Some("cd34"));
        assert_eq!(expected_sha256(&a, || None), None);
        let mut sha = ring::digest::Context::new(&ring::digest::SHA256);
        sha.update(b"abc");
        assert_eq!(hex(sha.finish().as_ref()), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn update_check_keeps_the_install_scope() {
        assert_eq!(setup_args(false), ["/AllUsers"]);
        assert_eq!(setup_args(true), ["/CurrentUser"]);
    }
}
