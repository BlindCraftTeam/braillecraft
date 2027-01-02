//! BrailleCraft, the desktop program: a native main window holding the documents as tabs (on macOS each document a
//! window of its own, the windows tabs of one window; tabs.rs), the menu bar, the status line and native dialogs
//! (wxWidgets through wxDragon). Translation runs through the BrailleCraft engine with the
//! tables shipped beside the program (translation.rs).

// Windows: a windowed program, so no console window opens beside it (NVDA announced that window as a blank
// terminal). The command line's messages still reach the console it was started from (attach_parent_console).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod autosave;
mod bell;
mod codes;
mod command_line;
mod commands;
mod contents_tree;
mod control;
mod crash;
mod dialog_table;
mod dlg;
mod editor_view;
mod documents;
mod ebraille;
mod embosser;
mod encodings;
mod fonts;
mod help;
mod ftdi;
mod image_picture;
#[cfg(windows)]
mod jaws_install;
mod keyinject;
mod macros;
mod menu;
mod menu_table;
mod nvda_install;
mod ocr;
mod page_sample;
mod pdf_options;
mod music_options;
mod slide_options;
mod python_options;
mod print;
mod recent;
mod settings_store;
mod speech;
mod spelling;
mod tabs;
#[cfg(windows)]
mod tiger_driver;
mod translation;
mod ui_language;
mod update_check;
mod wait;
mod word_template;

use std::path::{Path, PathBuf};

use wxdragon::prelude::*;

/// A resource folder: next to the program (installed), in the macOS bundle's Resources, or in the source tree.
fn resource_dir(installed: &str, source: &str, marker: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    [
        dir.join(installed),
        dir.join("../Resources").join(installed),
        dir.join("../share/braillecraft").join(installed),
        Path::new(env!("CARGO_MANIFEST_DIR")).join(source),
    ]
    .into_iter()
    .find(|d| d.join(marker).is_file())
}

/// The braille fonts (ui/fonts) are registered for this program only; they need no installing.
fn load_fonts() -> usize {
    let Some(dir) = resource_dir("fonts", "../../ui/fonts", "encodings.json") else {
        eprintln!("BrailleCraft: braille fonts not found");
        return 0;
    };
    let mut loaded = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ttf")).collect();
        paths.sort();
        for p in paths {
            if add_font(&p) {
                loaded += 1;
            } else {
                eprintln!("BrailleCraft: could not load {}", p.display());
            }
        }
    }
    loaded
}

/// On Linux the wxWidgets build has no private fonts (its CMake default for GTK), so the fonts are given to
/// fontconfig for this process, as wxWidgets itself does when that option is on. It must happen before GTK starts,
/// so that Pango's font map includes them.
#[cfg(target_os = "linux")]
fn add_font(path: &Path) -> bool {
    use std::ffi::{c_int, c_void, CString};
    #[link(name = "fontconfig")]
    extern "C" {
        fn FcConfigGetCurrent() -> *mut c_void;
        fn FcConfigAppFontAddFile(config: *mut c_void, file: *const u8) -> c_int;
    }
    let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else { return false };
    unsafe { FcConfigAppFontAddFile(FcConfigGetCurrent(), c.as_ptr() as *const u8) != 0 }
}

/// On macOS wxWidgets registers no private fonts: it only accepts a font already in the bundle's Resources/Fonts
/// folder named in Info.plist. The fonts are given to Core Text for this process instead, wherever they are (the
/// application bundle or the plain program folder).
#[cfg(target_os = "macos")]
fn add_font(path: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(allocator: *const c_void, buffer: *const u8, len: isize, is_directory: u8) -> *const c_void;
        fn CFRelease(object: *const c_void);
    }
    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        fn CTFontManagerRegisterFontsForURL(url: *const c_void, scope: u32, error: *mut *const c_void) -> bool;
    }
    const PROCESS_SCOPE: u32 = 1;
    let bytes = path.as_os_str().as_bytes();
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
        if url.is_null() {
            return false;
        }
        let mut error: *const c_void = std::ptr::null();
        let ok = CTFontManagerRegisterFontsForURL(url, PROCESS_SCOPE, &mut error);
        if !error.is_null() {
            CFRelease(error);
        }
        CFRelease(url);
        ok
    }
}

/// Windows: wxWidgets registers the font for this process.
#[cfg(windows)]
fn add_font(path: &Path) -> bool {
    Font::add_private_font(&path.to_string_lossy())
}

/// The status line font: bold, from Global, Fonts.
pub fn apply_status_font(a: &app::App, status: &StaticText) {
    let f = &a.settings.fonts;
    let mut builder = Font::builder().with_point_size(f.status_size).with_weight(FontWeight::Bold);
    if !f.status_face.is_empty() {
        builder = builder.with_face_name(&f.status_face);
    }
    if let Some(font) = builder.build() {
        status.set_font(&font);
    }
}

/// The status line font on every open document's status line.
pub fn set_status_font(a: &app::App) {
    for d in &a.docs {
        apply_status_font(a, &d.status);
        d.page.layout();
    }
}

/// On Linux the accessibility application name (what Orca names its script after) is the program name GLib takes
/// from the name the program was started by, so a start through the braillecraft symlink of the .desktop file would
/// give "braillecraft" and a direct start "braillecraft-desktop". The name is set here to braillecraft-desktop, the
/// executable's name on every system and the name of the JAWS scripts, the NVDA add-on and the Orca script; before
/// GTK starts and again once it has, since GTK sets the name only when none is set.
#[cfg(target_os = "linux")]
fn set_program_name() {
    use std::ffi::{c_char, CString};
    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_set_prgname(name: *const c_char);
    }
    let name = CString::new("braillecraft-desktop").unwrap();
    unsafe { g_set_prgname(name.as_ptr()) }
}

#[cfg(not(target_os = "linux"))]
fn set_program_name() {}

/// Under Wayland a window has no picture of its own: the desktop takes its icon and its group in the task bar from the
/// .desktop file the window's application id names. GTK gives every window the program name (`set_program_name`,
/// which the screen reader scripts need as it is) and no installed file has that name, so each window is given the
/// name of the installed file as it comes up: braillecraft, or the Flatpak's id. Under X11 nothing is done.
#[cfg(target_os = "linux")]
fn set_application_id() {
    use std::ffi::{c_char, c_int, c_uint, c_void, CString};
    type Hook = unsafe extern "C" fn(*mut c_void, c_uint, *const c_void, *mut c_void) -> c_int;
    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_signal_lookup(name: *const c_char, of: usize) -> c_uint;
        fn g_signal_add_emission_hook(signal: c_uint, detail: u32, hook: Hook, data: *mut c_void, destroy: *mut c_void) -> usize;
        fn g_value_get_object(value: *const c_void) -> *mut c_void;
        fn g_type_check_instance_is_a(instance: *mut c_void, of: usize) -> c_int;
        fn g_type_class_ref(of: usize) -> *mut c_void;
    }
    #[link(name = "gtk-3")]
    extern "C" {
        fn gtk_widget_get_type() -> usize;
        fn gtk_window_get_type() -> usize;
        fn gtk_widget_get_window(widget: *mut c_void) -> *mut c_void;
    }
    extern "C" {
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    /// A window has come up ("map-event"); the hook stays (1).
    unsafe extern "C" fn mapped(_: *mut c_void, _: c_uint, values: *const c_void, _: *mut c_void) -> c_int {
        // A GTK built with no Wayland has neither function.
        let kind = dlsym(std::ptr::null_mut(), c"gdk_wayland_window_get_type".as_ptr());
        let set = dlsym(std::ptr::null_mut(), c"gdk_wayland_window_set_application_id".as_ptr());
        let widget = g_value_get_object(values);
        if kind.is_null() || set.is_null() || widget.is_null() || g_type_check_instance_is_a(widget, gtk_window_get_type()) == 0 {
            return 1;
        }
        let kind: unsafe extern "C" fn() -> usize = std::mem::transmute(kind);
        let set: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int = std::mem::transmute(set);
        let window = gtk_widget_get_window(widget);
        if !window.is_null() && g_type_check_instance_is_a(window, kind()) != 0 {
            let id = std::env::var("FLATPAK_ID").ok().and_then(|id| CString::new(id).ok());
            set(window, id.as_deref().unwrap_or(c"braillecraft").as_ptr());
        }
        1
    }
    unsafe {
        g_type_class_ref(gtk_widget_get_type());
        let signal = g_signal_lookup(c"map-event".as_ptr(), gtk_widget_get_type());
        g_signal_add_emission_hook(signal, 0, mapped, std::ptr::null_mut(), std::ptr::null_mut());
    }
}

#[cfg(not(target_os = "linux"))]
fn set_application_id() {}

/// Windows: a program started from a console (cmd, PowerShell) with arguments writes its messages there, as before
/// it became a windowed program (/prompt:continue, /prompt:stop, the usage). Started from Explorer, or with no
/// arguments, there is no console to write to and nothing is done. Attaching points the program's output at the
/// console, so output that was redirected (2> file, a pipe, nul) is put back afterwards.
#[cfg(windows)]
fn attach_parent_console() {
    use std::ffi::c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const FILE_TYPE_UNKNOWN: u32 = 0;
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
        fn GetFileType(handle: *mut c_void) -> u32;
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
    }
    if std::env::args_os().len() < 2 {
        return;
    }
    unsafe {
        let before = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, GetStdHandle(which)));
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (which, handle) in before {
            let mut mode = 0;
            let usable = !handle.is_null() && GetFileType(handle) != FILE_TYPE_UNKNOWN;
            if usable && GetConsoleMode(handle, &mut mode) == 0 {
                SetStdHandle(which, handle);
            }
        }
    }
}

fn main() {
    // The program started again by itself after a crash, to say so (crash.rs).
    if let Some(reports) = crash::asked() {
        crash::tell(reports);
    }
    crash::watch();
    #[cfg(windows)]
    attach_parent_console();
    set_program_name();
    // Linux: before GTK starts (see add_font). Elsewhere: once wxWidgets is running.
    let early = if cfg!(target_os = "linux") { Some(load_fonts()) } else { None };
    let _ = wxdragon::main(move |wx_app| {
        if cfg!(not(debug_assertions)) {
            unsafe { wxdragon_sys::wxd_Log_NoDebug() };
        }
        set_program_name();
        set_application_id();
        speech::describe_message_boxes();
        let fonts = early.unwrap_or_else(load_fonts);
        ui_language::start();
        // The Excel import's built-in date format follows the system locale's short date (spec B23).
        let locale = wxdragon::translations::Locale::get_language_canonical_name(wxdragon::translations::Locale::get_system_language());
        bc_core::xml_import::set_month_first_date(bc_core::xml_import::month_first_locale(&locale.unwrap_or_default()));
        match resource_dir("tables", "../../tables", "index.tsv") {
            Some(dir) => {
                if let Err(e) = translation::load(&dir) {
                    eprintln!("BrailleCraft: {e}");
                }
                spelling::set_folder(dir.join("spelling"));
            }
            None => eprintln!("BrailleCraft: translation tables not found; translation will fail"),
        }
        match resource_dir("templates", "../../templates", "index.tsv") {
            Some(dir) => {
                if let Err(e) = translation::load_templates(&dir) {
                    eprintln!("BrailleCraft: {e}");
                }
            }
            None => eprintln!("BrailleCraft: document templates not found; styles will not be used"),
        }
        match resource_dir("embossers", "../../embossers", "embossers.txt") {
            Some(dir) => {
                if let Err(e) = embosser::load(&dir) {
                    eprintln!("BrailleCraft: {e}");
                }
            }
            None => eprintln!("BrailleCraft: embosser models not found; embossing will not be offered"),
        }
        if let Err(e) = dlg::load_resources() {
            eprintln!("BrailleCraft: {e}");
        }
        // The settings kept from earlier runs, before the menus are built from them.
        let mut settings = app::Settings::default();
        settings_store::load(&mut settings);
        // File, the recent documents the last run kept.
        recent::load();
        // Global, Internationalization, Support UI Automation, for the editing windows (spec 15).
        unsafe { wxdragon_sys::wxd_DocEditor_SetSupportUIAutomation(settings.reader.uia) };
        if let Some(region) = settings_store::load_region() {
            translation::set_region(region);
        }

        // The macros' Python and the macro scripts, before the menu bar the Macro menu is built into (macros.rs).
        macros::start();
        // The braille keyboard reader runs from the start (spec B31.1).
        ftdi::start_keyboard();

        let frame = Frame::builder().with_title("BrailleCraft").with_size(Size::new(1000, 720)).build();
        let menus = menu::install(&frame);
        // The tab bar is the window's only child, so it fills the window; each document is a page of it. On macOS
        // the frame holds the menu bar and is never shown; each document is a window of its own, one of the window
        // tabs (tabs.rs), and the frame is the top window wxWidgets puts the menu bar up from.
        let tabs = if tabs::WINDOW_TABS {
            tabs::enable(&frame);
            wxdragon::app::set_top_window(&frame);
            tabs::Tabs::none()
        } else {
            tabs::create(&frame)
        };

        app::set(app::App {
            frame,
            tabs,
            last_frame: None,
            tab_bar_shown: false,
            menus,
            docs: Vec::new(),
            active: None,
            next_key: 0,
            untitled: [0, 0],
            settings,
            memory: dlg::Memory::default(),
            busy: false,
            copied: None,
        });
        // What the macro scripts logged while they were read, in one box.
        macros::show_log();
        // Windows: the JAWS script set shipped beside the program is offered for installing first, on every start,
        // before the command line is acted on (a command line that runs without the editor included).
        #[cfg(windows)]
        if let Some(dir) = resource_dir("jaws", "../../scripts/jaws", "braillecraft-desktop.jss") {
            commands::jaws_start_up(&dir);
        }
        // The NVDA add-on after them, while NVDA runs without it.
        #[cfg(windows)]
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("nvda"))) {
            nvda_install::start_up(&dir);
        }
        // Windows and macOS: BrailleCraft's Word add-in, offered for Word's Startup folder when Word is found.
        if let Some(dir) = resource_dir("word", "../../packaging/word", "BrailleCraft.dotm") {
            word_template::start_up(&dir);
        }
        // The command line is read now: --control PORT starts the control channel (control.rs) with the window,
        // as does the Global, MCP Server setting; the files it names are opened once the window is up.
        let cl = command_line::read();
        // /help, ? or /? as the first argument: the usage, and the program ends with no editor, no start-up dialog
        // and no file handled.
        if cl.help {
            command_line::show_usage(&cl);
            app::with(|a| a.frame.destroy());
            return;
        }
        if !cl.prompt.shows_boxes() {
            crash::no_box();
        }
        control::start_at_launch(cl.control);

        // F1: the page of the highlighted menu item, else the help's first page with the contents.
        help::on_help_key(&frame, |id| if id > 0 { help::command(id) } else { help::show(bc_core::help_map::HOME, help::Tab::Contents) });
        frame.on_menu(|e| {
            let id = menu::command_id(e.get_id());
            let checked = e.is_checked().unwrap_or_else(|| app::with(|a| a.menus.is_checked(id)));
            if menu::is_quit(e.get_id()) {
                e.skip(false);
            }
            commands::run(id, checked);
        });
        frame.on_close(|e| {
            if let WindowEventData::General(ev) = &e {
                if ev.can_veto() {
                    ev.veto();
                }
            }
            wxdragon::call_after(Box::new(commands::exit_program));
        });
        // macOS: the View menu's document list follows a tab dragged since it was last read.
        if tabs::WINDOW_TABS {
            frame.on_menu_opened(|_| {
                app::try_with(|a| {
                    a.reconcile_tabs();
                });
            });
        }

        // Global, Embosser Setup at start-up when no embosser is set up, once the main window is first active: a
        // dialog opened before that is stacked under the main window by the window manager, out of reach.
        // Layout check, the picture of a dialog as a command opens it (BC_LAYOUT_RUN=<command id>): that menu command
        // runs in place of the start-up Embosser Setup, so its dialog is filled as it is in use.
        let run_for_picture: Option<i32> = std::env::var("BC_LAYOUT_RUN").ok().and_then(|c| c.parse().ok());
        // The tab pictures (tabs::picture_run) open no start-up dialog, which would cover the tabs.
        let tabs_picture = std::env::var("BC_LAYOUT_TABS").ok();
        // A command line that runs without the editor (every file came with an option) opens no start-up dialog:
        // no one is there to answer it, and it held the /brf run on a computer with no embosser set up.
        let batch = cl.is_batch();
        if !batch && tabs_picture.is_none() {
            // Taken once, by the first window to become active (documents::run_start_hook).
            documents::set_start_hook(Box::new(move || match run_for_picture {
                Some(cmd) => wxdragon::call_after(Box::new(move || commands::run(cmd, false))),
                // Then the Autosave Recovery Wizard, when the last run left autosaved documents, and the autosave
                // timer (autosave.rs).
                None => wxdragon::call_after(Box::new(|| {
                    commands::embosser_setup_at_start();
                    autosave::start();
                    // Help, Check for Updates at start-up, when its setting says so (off the window's thread).
                    update_check::at_start_up();
                })),
            }));
        }
        if run_for_picture.is_some() {
            // A program started from a build machine's shell is not always made the active one (macOS), so the
            // command also runs two seconds after start-up if the main window has not become active by then.
            let timer = wxdragon::timer::Timer::new(&frame);
            timer.on_tick(move |_| documents::run_start_hook());
            timer.start(2000, true);
            // Kept for the life of the program, which a picture run ends by being stopped.
            std::mem::forget(timer);
        }
        frame.on_activate(move |e| {
            if let WindowEventData::Activate(a) = &e {
                if a.is_active() {
                    documents::run_start_hook();
                }
                a.event.skip(true);
            }
        });

        // Layout check (dlg::layout_check), for the build checks: the dialogs measured as this system lays them out,
        // and the program ends; or one page of the embosser setup sheet left open for a picture.
        if let Ok(path) = std::env::var("BC_LAYOUT_CHECK") {
            dlg::layout_check(&path);
            // The check has nothing left to do once its report is written; the process ends here rather than
            // waiting for the toolkit to close (on Windows the CI step never saw it end).
            std::process::exit(0);
        }
        if let Some(page) = std::env::var("BC_LAYOUT_SHOW").ok().and_then(|p| p.parse().ok()) {
            dlg::layout_show(page);
            return;
        }
        if let Some(path) = tabs_picture {
            if !tabs::WINDOW_TABS {
                frame.show(true);
            }
            tabs::picture_run(path, std::env::var("BC_LAYOUT_TABS_STAGE").unwrap_or_default());
            return;
        }

        // macOS: documents opened from the Finder (double-click, Open With, a drop on the program icon) come as an
        // Apple event, not on the command line; each is opened in the editor.
        #[cfg(target_os = "macos")]
        wx_app.on_open_files(|files| {
            for f in files {
                if commands::open_path(Path::new(&f)).is_some() {
                    commands::choose_missing_table();
                }
            }
        });
        // macOS: the Dock icon clicked; with no document window open, a new document (documents::reopen).
        #[cfg(target_os = "macos")]
        wx_app.on_reopen_app(|| wxdragon::call_after(Box::new(documents::reopen)));
        #[cfg(not(target_os = "macos"))]
        let _ = wx_app;

        // The command line (spec 26 section 26.5): files given are opened, and printed, embossed or saved when an
        // option says so. When every file came with an option, the work is done without the editor and the program
        // ends.
        if cl.is_batch() {
            documents::hide_new_windows();
        }
        command_line::run(&cl);
        if cl.is_batch() {
            // The documents still open are closed as Exit closes them, and the run's end writes the settings, the
            // recent documents among them (spec B1 items 5 and 8).
            for key in app::with(|a| a.docs.iter().map(|d| d.key).collect::<Vec<_>>()) {
                commands::close_for_batch(key);
            }
            recent::save();
            documents::end_all();
            return;
        }
        wxdragon::call_after(Box::new(crash::crash_to_order));
        // With no file opened the program starts with no document: File, New (Control-N) or File, Open makes one.
        // On macOS the program frame is not shown (the documents are windows of their own); with no document open
        // no window becomes active, so the start-up dialog is opened now.
        if tabs::WINDOW_TABS {
            if app::with(|a| a.docs.is_empty()) {
                wxdragon::call_after(Box::new(documents::run_start_hook));
            }
        } else {
            frame.show(true);
        }
        if fonts == 0 {
            commands::message("The braille fonts could not be loaded; Braille Font and SimBraille Font show print characters.");
        }
    });
}
