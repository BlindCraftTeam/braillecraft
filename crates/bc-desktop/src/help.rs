//! The help viewer (spec 38): one window, made when help is first asked for and kept, with the Contents, Index,
//! Search and Favorites tabs on the left and the page on the right. The page is the system's browser engine
//! (wxWebView: WebKitGTK on Linux, WKWebView on macOS, WebView2 on Windows), so screen readers read it as they read a
//! web page; where none is present (Windows without the WebView2 runtime) it is a wxHtmlWindow.
//!
//! The pages, the contents (contents.hhc) and the index (index.hhk) are in the help folder: beside the program when
//! installed, help/ in the source tree. Search goes through help/search.json (tools/help/build_help.py). The favorite
//! topics are kept in the settings, section Help, keys Favorite1, Favorite2 and on, each "page<tab>title".
//!
//! Keys: F6 moves between the tabs and the page; Ctrl+Tab and Ctrl+Shift+Tab (the notebook's own) between the tabs;
//! Enter on a contents entry, an index entry, a search result or a favorite shows its page; Ctrl+E embosses the page
//! shown; Escape closes the window.
//!
//! The buttons above the page are the help viewer's toolbar (spec 38 1.5, B08 3.1 and 3.2): Hide (Show) the tabs,
//! Back, Forward, Stop, Refresh, Home, Locate (the page shown found in the contents), Print, Font (the text a size
//! larger each time, from the largest back to the smallest) and Emboss (the page translated and embossed through the
//! Emboss dialog, as File, Emboss); with the BC_HELP_AUTHOR environment variable set, also Open in BrailleCraft (the
//! page as a new document).

use bc_core::ui_text::tr;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::PathBuf;
use std::rc::Rc;

use bc_core::help_map;
use wxdragon::prelude::*;
use wxdragon::widgets::webview::WebViewUserScriptInjectionTime;
use wxdragon::widgets::{WebView, WebViewBackend};
use wxdragon_sys as ffi;

use crate::contents_tree::ContentsTree;
use crate::settings_store;

/// The tabs a command opens the window on (Contents, Index, Search and Favorites are tabs 0 to 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Contents = 0,
    Favorites = 3,
}

/// wxWidgets' key codes for F6, Escape and E (Ctrl+E, Emboss).
const WXK_F6: c_int = 345;
const WXK_ESCAPE: c_int = 27;
const KEY_E: c_int = b'E' as c_int;

/// The text sizes Font steps through (wxWebView's five zoom levels), the usual one third.
const ZOOMS: usize = 5;
const USUAL_ZOOM: usize = 2;

const TITLE: &str = bc_core::mark!("BrailleCraft Help");
const FAVORITES: &str = "Help";

/// The help folder, found once.
fn folder() -> Option<PathBuf> {
    // Without ".." in it (an installed program's ../share/braillecraft/help), so the engine's page addresses, which have
    // none, are read back as pages; Windows keeps the path as found (its full form is not one a file: address takes).
    thread_local!(static FOLDER: Option<PathBuf> = bc_core::paths::resource_dir("help", "help", help_map::CONTENTS)
        .map(|p| if cfg!(windows) { p.clone() } else { p.canonicalize().unwrap_or(p) }));
    FOLDER.with(|f| f.clone())
}

/// A page's address for the browser engine: a file: URL of the page in the help folder.
fn url_of(page: &str) -> Option<String> {
    let path = folder()?.join(page);
    let text = path.to_string_lossy().replace('\\', "/");
    let encoded: String = text
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_string(),
            '#' => "%23".to_string(),
            '%' => "%25".to_string(),
            c => c.to_string(),
        })
        .collect();
    Some(if encoded.starts_with('/') { format!("file://{encoded}") } else { format!("file:///{encoded}") })
}

/// The page (relative to the help folder) a file: URL or path stands for, or None outside the folder.
fn page_of(url: &str) -> Option<String> {
    let dir = folder()?.to_string_lossy().replace('\\', "/");
    let path = url.strip_prefix("file://").unwrap_or(url).replace("%20", " ").replace("%23", "#").replace("%25", "%");
    let path = path.split('#').next().unwrap_or("").replace('\\', "/");
    let path = path.strip_prefix('/').filter(|p| p.len() > 1 && p.as_bytes()[1] == b':').unwrap_or(&path).to_string();
    let rest = path.strip_prefix(dir.as_str())?.trim_start_matches('/');
    (!rest.is_empty()).then(|| rest.to_string())
}

// ------------------------------------------------------------------ the page

/// WebKit on Linux: coming to a page puts the focus on its heading. With the focus on no element at all, Orca says
/// "grayed" and does not begin to read.
const FOCUS_HEADING: &str = "(() => {
  const h = document.querySelector('h1');
  if (!h) return;
  h.tabIndex = -1;
  h.style.outline = 'none';
  const go = () => {
    const e = document.activeElement;
    if (e && e !== document.body && e !== h) return;
    h.blur();
    h.focus({ preventScroll: true });
  };
  addEventListener('focus', go);
  if (document.hasFocus()) go();
})();";

/// F6 gives WebKit the focus without the element that had it saying so: it is given the focus anew.
const FOCUS_AGAIN: &str = "(() => {
  const e = document.activeElement && document.activeElement !== document.body ? document.activeElement : document.querySelector('h1');
  if (e) { e.blur(); e.focus({ preventScroll: true }); }
})();";

/// The page pane: the browser engine or, without one, the wxHtmlWindow (vendor wxd_help.h).
#[derive(Clone, Copy)]
enum PageView {
    Web(WebView),
    Html(HtmlPage),
}

#[derive(Clone, Copy)]
struct HtmlPage(*mut ffi::wxd_Window_t);

impl WxWidget for HtmlPage {
    fn handle_ptr(&self) -> *mut ffi::wxd_Window_t {
        self.0
    }
}

impl PageView {
    fn create(parent: &Panel) -> PageView {
        let engine = if cfg!(windows) { WebViewBackend::Edge } else { WebViewBackend::WebKit };
        if WebView::is_backend_available(engine) {
            let web = WebView::builder(parent).with_backend(engine).build();
            web.enable_context_menu(true);
            if cfg!(target_os = "linux") {
                web.add_user_script(FOCUS_HEADING, WebViewUserScriptInjectionTime::AtDocumentEnd);
            }
            unsafe { ffi::wxd_HelpPage_OnKeys(web.handle_ptr(), Some(on_page_key), std::ptr::null_mut()) };
            PageView::Web(web)
        } else {
            PageView::Html(HtmlPage(unsafe { ffi::wxd_HtmlPage_Create(parent.handle_ptr()) }))
        }
    }

    fn widget(&self) -> &dyn WxWidget {
        match self {
            PageView::Web(w) => w,
            PageView::Html(h) => h,
        }
    }

    fn load(&self, page: &str) {
        match self {
            PageView::Web(w) => {
                if let Some(url) = url_of(page) {
                    w.load_url(&url);
                }
            }
            PageView::Html(h) => {
                if let Some(path) = folder().map(|f| f.join(page)) {
                    let path = CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
                    unsafe { ffi::wxd_HtmlPage_Load(h.0, path.as_ptr()) };
                }
            }
        }
    }

    /// The page shown, relative to the help folder.
    fn current(&self) -> Option<String> {
        match self {
            PageView::Web(w) => page_of(&w.get_current_url()),
            PageView::Html(h) => {
                let need = unsafe { ffi::wxd_HtmlPage_Opened(h.0, std::ptr::null_mut(), 0) };
                let mut buffer = vec![0u8; need.max(0) as usize + 1];
                unsafe { ffi::wxd_HtmlPage_Opened(h.0, buffer.as_mut_ptr() as *mut c_char, buffer.len() as c_int) };
                buffer.truncate(need.max(0) as usize);
                page_of(&String::from_utf8_lossy(&buffer))
            }
        }
    }

    fn back(&self) {
        match self {
            PageView::Web(w) if w.can_go_back() => w.go_back(),
            PageView::Html(h) => {
                unsafe { ffi::wxd_HtmlPage_Back(h.0) };
            }
            _ => {}
        }
    }

    fn forward(&self) {
        match self {
            PageView::Web(w) if w.can_go_forward() => w.go_forward(),
            PageView::Html(h) => {
                unsafe { ffi::wxd_HtmlPage_Forward(h.0) };
            }
            _ => {}
        }
    }

    fn print(&self) {
        match self {
            PageView::Web(w) => w.print(),
            PageView::Html(h) => unsafe { ffi::wxd_HtmlPage_Print(h.0) },
        }
    }

    /// Stop: the page stops loading (the wxHtmlWindow reads a page at once, so has nothing to stop).
    fn stop(&self) {
        if let PageView::Web(w) = self {
            w.stop();
        }
    }

    fn reload(&self) {
        match self {
            PageView::Web(w) => w.reload(wxdragon::widgets::WebViewReloadFlags::Default),
            PageView::Html(h) => unsafe { ffi::wxd_HtmlPage_Reload(h.0) },
        }
    }

    /// The text size, 0 (smallest) to ZOOMS - 1 (largest).
    fn zoom(&self, level: usize) {
        use wxdragon::widgets::WebViewZoom as Z;
        match self {
            PageView::Web(w) => w.set_zoom([Z::Tiny, Z::Small, Z::Medium, Z::Large, Z::Largest][level.min(ZOOMS - 1)]),
            PageView::Html(h) => unsafe { ffi::wxd_HtmlPage_SetZoom(h.0, level as c_int) },
        }
    }
}

/// Font: the next text size, after the largest the smallest (as the viewer's Font button steps through them).
pub fn next_zoom(level: usize) -> usize {
    (level + 1) % ZOOMS
}

// ------------------------------------------------------------------ the window

struct Viewer {
    frame: Frame,
    split: SplitterWindow,
    left: Panel,
    right: Panel,
    hide: Button,
    hidden: Cell<bool>,
    zoom: Cell<usize>,
    /// Set while the program, not the user, chooses a contents entry: that entry's page is not loaded.
    locating: Cell<bool>,
    tabs: Notebook,
    page: PageView,
    contents: ContentsTree,
    /// The page of each contents entry, by its number in the tree.
    contents_pages: Vec<String>,
    index_find: TextCtrl,
    index_list: ListBox,
    index: Vec<help_map::Topic>,
    /// The index entries the list shows now, by list position.
    index_shown: RefCell<Vec<usize>>,
    search_text: TextCtrl,
    search_list: ListBox,
    search: Vec<(String, String, String)>,
    search_shown: RefCell<Vec<String>>,
    favorites_list: ListBox,
    favorites: RefCell<Vec<(String, String)>>,
}

thread_local! {
    static VIEWER: RefCell<Option<Rc<Viewer>>> = const { RefCell::new(None) };
}

fn viewer() -> Option<Rc<Viewer>> {
    VIEWER.with(|v| v.borrow().clone())
}

/// Shows `page` (relative to the help folder) in the help window, made if it is not open, with tab `tab` chosen.
/// Without a help folder a message says so.
pub fn show(page: &str, tab: Tab) {
    let Some(dir) = folder() else {
        crate::commands::message("The BrailleCraft help folder was not found beside the program.");
        return;
    };
    f6_tip();
    let v = match viewer() {
        Some(v) => v,
        None => {
            let v = Rc::new(build(&dir));
            VIEWER.with(|slot| *slot.borrow_mut() = Some(v.clone()));
            v
        }
    };
    // Windows' tree chooses its first entry when the focus first comes to it, which is not to show that entry's page.
    v.locating.set(true);
    v.tabs.set_selection(tab as usize);
    v.page.load(page);
    v.frame.show(true);
    // Asked from a dialog that is shown modally, which turned the other windows off when it opened.
    v.frame.enable(true);
    unsafe { ffi::wxd_Window_OverModal(v.frame.handle_ptr()) };
    v.frame.raise();
    match tab {
        Tab::Contents => v.contents.tree.set_focus(),
        Tab::Favorites => v.favorites_list.set_focus(),
    }
    v.locating.set(false);
}

/// Help for menu command or heading `id` (F1 on a highlighted menu item, Help on the command's own dialog).
pub fn command(id: i32) {
    let page = if (help_map::LANGUAGES.0..=help_map::LANGUAGES.1).contains(&id) {
        let entry = (id - help_map::LANGUAGES.0) as usize;
        crate::translation::with_list(|l| l.entries.get(entry).map(|e| help_map::page_for_language(&e.code)))
    } else {
        None
    };
    show(page.as_deref().unwrap_or(help_map::page_for_command(id)), Tab::Contents);
}

/// Help for dialog `id` (its Help button, F1 in it): its page, else the contents' first page.
pub fn dialog(id: i32) {
    show(help_map::page_for_dialog(id).unwrap_or(help_map::HOME), Tab::Contents);
}

/// The help on the web, which Help, Translate Help opens: the web build's help, whose page offers the help in another
/// language through an online translation service. The address is the help published on GitHub Pages by the
/// help-pages job of the build (owner's choice, 2026-10-19).
pub const ONLINE_HELP: &str = "https://blindcraftteam.github.io/braillecraft/help/index.html";

/// Help, Translate Help (3204): the online help in the browser, with the program's interface language (English,
/// "EN": the program has no other yet) and whether a screen reader is running in its address. The address is tried first; when it does not answer, message 2218.
pub fn translate() {
    let url = format!("{ONLINE_HELP}?Language=EN&ScreenReader={}", u8::from(screen_reader_running()));
    let ok = {
        let _busy = BusyCursor::new(None);
        crate::update_check::reachable(&url)
    };
    if !ok || !wxdragon::utils::launch_default_browser(&url, wxdragon::utils::BrowserLaunchFlags::Default) {
        crate::commands::message(crate::update_check::NO_CONNECTION);
    }
}

/// Whether the system reports a screen reader running: Windows' SPI_GETSCREENREADER; on Linux the accessibility
/// bus's ScreenReaderEnabled, which Orca sets; on macOS VoiceOver (vendor wxd_help.h).
fn screen_reader_running() -> bool {
    #[cfg(windows)]
    return crate::jaws_install::screen_reader_running();
    #[cfg(not(windows))]
    unsafe {
        ffi::wxd_ScreenReaderRunning()
    }
}

/// The tip shown before the help opens while a screen reader runs (B11 item 5, message 2500 titled 2502), until No
/// is answered once; Global, Notification Settings shows it again (the Mutable section is cleared).
const TIP: &str = bc_core::mark!("Here's a tip for keyboard use of the help: Use the F6 key to switch between the pane containing the table of contents and the pane containing the text for the current topic.  Would you like to see this message in the future?");
const TIP_KEY: (&str, &str) = ("Mutable", "SuppressHTMLHelpNotice");

/// Whether the tip is to be shown: a screen reader running and the tip not turned off.
pub fn tip_wanted(reader: bool, suppressed: Option<&str>) -> bool {
    reader && !suppressed.is_some_and(|v| v.trim().eq_ignore_ascii_case("yes") || v.trim() == "1")
}

fn f6_tip() {
    if !tip_wanted(screen_reader_running(), settings_store::get(TIP_KEY.0, TIP_KEY.1).as_deref()) {
        return;
    }
    let f = crate::dlg::over();
    let answer = crate::ui_language::show_box(&MessageDialog::builder(&f, &tr(TIP), &bc_core::tr!("Tip")).with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconInformation).build());
    if answer == wxdragon::id::ID_NO {
        settings_store::set(TIP_KEY.0, TIP_KEY.1, "yes");
    }
}

extern "C" fn on_help(data: *mut c_void, id: c_int) {
    let f = unsafe { &*(data as *const Box<dyn Fn(i32)>) };
    f(id as i32);
}

extern "C" fn free_help(data: *mut c_void) {
    drop(unsafe { Box::from_raw(data as *mut Box<dyn Fn(i32)>) });
}

/// F1 in `window` (no Ctrl, Shift or Alt) and the system's help request on it: `handler` gets the highlighted menu
/// item's id (a frame's menus: Windows' own menu help; on GTK and macOS F1 pressed in an open menu) or -1. The
/// handler is freed when the window is destroyed.
pub fn on_help_key(window: &dyn WxWidget, handler: impl Fn(i32) + 'static) {
    let data = Box::into_raw(Box::new(Box::new(handler) as Box<dyn Fn(i32)>)) as *mut c_void;
    unsafe { ffi::wxd_Window_OnHelp(window.handle_ptr(), Some(on_help), data, Some(free_help)) };
}

/// The focus goes to the tab shown.
fn focus_tab(v: &Viewer) {
    match v.tabs.selection() {
        1 => v.index_find.set_focus(),
        2 => v.search_text.set_focus(),
        3 => v.favorites_list.set_focus(),
        _ => v.contents.tree.set_focus(),
    }
}

/// One of the window's keys pressed in the page, which the browser engine kept (Windows and macOS).
extern "C" fn on_page_key(_data: *mut c_void, key: c_int) {
    match key {
        WXK_F6 => with(focus_tab),
        WXK_ESCAPE => with(|v| {
            v.frame.show(false);
        }),
        KEY_E => emboss_page(false),
        _ => with(|v| v.page.load(help_map::HOME)),
    }
}

extern "C" fn on_f6(_data: *mut c_void, _id: c_int) {
    if let Some(v) = viewer() {
        let in_page = unsafe { ffi::wxd_Window_HasFocusWithin(v.page.widget().handle_ptr()) };
        if in_page {
            focus_tab(&v);
        } else {
            v.page.widget().set_focus();
            if let (PageView::Web(w), true) = (&v.page, cfg!(target_os = "linux")) {
                w.run_script(FOCUS_AGAIN);
            }
        }
    }
}

fn read(dir: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap_or_default()
}

fn labelled<W: WxWidget>(sizer: &BoxSizer, parent: &Panel, label: &str, control: &W, grow: bool) {
    let text = StaticText::builder(parent).with_label(&tr(label)).build();
    sizer.add(&text, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 6);
    sizer.add(control, if grow { 1 } else { 0 }, SizerFlag::Expand | SizerFlag::All, 6);
    crate::speech::set_name(control, tr(label).trim_end_matches(':'));
}

fn button(sizer: &BoxSizer, parent: &Panel, label: &str) -> Button {
    let b = Button::builder(parent).with_label(&tr(label)).build();
    sizer.add(&b, 0, SizerFlag::All, 4);
    b
}

fn build(dir: &std::path::Path) -> Viewer {
    let frame = Frame::builder().with_title(&tr(TITLE)).with_size(Size::new(1000, 700)).build();
    let split = SplitterWindow::builder(&frame).build();
    let left = Panel::builder(&split).build();
    let right = Panel::builder(&split).build();

    // The page, with the toolbar above it (B08 3.1: Hide/Show, Back, Forward, Stop, Refresh, Home, Locate, Print and
    // Font, in that order; 3.2: Emboss, and Open in BrailleCraft for help authors).
    let page = PageView::create(&right);
    let rs = BoxSizer::builder(Orientation::Vertical).build();
    // In two rows, so all of them fit beside the tabs.
    let bar = BoxSizer::builder(Orientation::Horizontal).build();
    let bar2 = BoxSizer::builder(Orientation::Horizontal).build();
    let hide = button(&bar, &right, HIDE);
    let back = button(&bar, &right, bc_core::mark!("&Back"));
    let forward = button(&bar, &right, bc_core::mark!("&Forward"));
    let stop = button(&bar, &right, bc_core::mark!("S&top"));
    let refresh = button(&bar, &right, bc_core::mark!("&Refresh"));
    let home = button(&bar, &right, bc_core::mark!("&Home"));
    let first = bar;
    let bar = bar2;
    let locate = button(&bar, &right, bc_core::mark!("&Locate"));
    let print = button(&bar, &right, bc_core::mark!("&Print"));
    let font = button(&bar, &right, bc_core::mark!("F&ont"));
    let emboss = button(&bar, &right, bc_core::mark!("&Emboss"));
    let open = std::env::var_os("BC_HELP_AUTHOR").map(|_| button(&bar, &right, bc_core::mark!("Open in Braille&Craft")));
    rs.add_sizer(&first, 0, SizerFlag::Expand, 0);
    rs.add_sizer(&bar, 0, SizerFlag::Expand, 0);
    match &page {
        PageView::Web(w) => rs.add(w, 1, SizerFlag::Expand, 0),
        PageView::Html(h) => rs.add(h, 1, SizerFlag::Expand, 0),
    };
    right.set_sizer(rs, true);

    let tabs = Notebook::builder(&left).build();
    let ls = BoxSizer::builder(Orientation::Vertical).build();
    ls.add(&tabs, 1, SizerFlag::Expand, 0);
    left.set_sizer(ls, true);

    // Contents: the books and pages of contents.hhc as a tree.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let entries = help_map::sitemap(&read(dir, help_map::CONTENTS));
    let contents = ContentsTree::build(&p, &entries.iter().map(|t| (t.depth, t.name.clone())).collect::<Vec<_>>());
    labelled(&s, &p, bc_core::mark!("Contents:"), &contents.tree, true);
    p.set_sizer(s, true);
    tabs.add_page(&p, &bc_core::tr!("Contents"), true, None);
    let contents_pages = entries.into_iter().map(|t| t.page).collect();

    // Index: the keywords of index.hhk, narrowed as a word is typed.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let index_find = TextCtrl::builder(&p).build();
    labelled(&s, &p, bc_core::mark!("Type in the keyword to find:"), &index_find, false);
    let index_list = ListBox::builder(&p).build();
    labelled(&s, &p, bc_core::mark!("Keywords:"), &index_list, true);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let index_show = button(&bs, &p, bc_core::mark!("&Display"));
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    p.set_sizer(s, true);
    tabs.add_page(&p, &bc_core::tr!("Index"), false, None);
    let index = help_map::sitemap(&read(dir, help_map::INDEX));

    // Search: every page whose words hold all the words typed.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let search_text = TextCtrl::builder(&p).with_style(TextCtrlStyle::ProcessEnter).build();
    labelled(&s, &p, bc_core::mark!("Type in the word(s) to search for:"), &search_text, false);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let search_go = button(&bs, &p, bc_core::mark!("&List Topics"));
    let search_show = button(&bs, &p, bc_core::mark!("&Display"));
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    let search_list = ListBox::builder(&p).build();
    labelled(&s, &p, bc_core::mark!("Select topic to display:"), &search_list, true);
    p.set_sizer(s, true);
    tabs.add_page(&p, &bc_core::tr!("Search"), false, None);
    let search: Vec<(String, String, String)> = serde_json::from_str::<Vec<serde_json::Value>>(&read(dir, "search.json"))
        .unwrap_or_default()
        .iter()
        .map(|e| {
            let f = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            (f("page"), f("title"), f("text"))
        })
        .collect();

    // Favorites: the topics kept, with Add (the page shown), Remove and Display.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let favorites_list = ListBox::builder(&p).build();
    labelled(&s, &p, bc_core::mark!("Topics:"), &favorites_list, true);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let fav_add = button(&bs, &p, bc_core::mark!("&Add"));
    let fav_remove = button(&bs, &p, bc_core::mark!("&Remove"));
    let fav_show = button(&bs, &p, bc_core::mark!("&Display"));
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    p.set_sizer(s, true);
    tabs.add_page(&p, &bc_core::tr!("Favorites"), false, None);

    // Wide enough for all four tabs; GTK puts the last behind an arrow when they do not fit.
    split.split_vertically(&left, &right, if cfg!(target_os = "linux") { 420 } else { 340 });
    split.set_minimum_pane_size(150);

    let v = Viewer {
        frame,
        split,
        left,
        right,
        hide,
        hidden: Cell::new(false),
        zoom: Cell::new(USUAL_ZOOM),
        locating: Cell::new(false),
        tabs,
        page,
        contents,
        contents_pages,
        index_find,
        index_list,
        index,
        index_shown: RefCell::new(Vec::new()),
        search_text,
        search_list,
        search,
        search_shown: RefCell::new(Vec::new()),
        favorites_list,
        favorites: RefCell::new(load_favorites()),
    };
    v.fill_index("");
    v.fill_favorites();

    back.on_click(|_| with(|v| v.page.back()));
    forward.on_click(|_| with(|v| v.page.forward()));
    home.on_click(|_| with(|v| v.page.load(help_map::HOME)));
    print.on_click(|_| with(|v| v.page.print()));
    v.hide.on_click(|_| with(|v| v.hide_or_show()));
    stop.on_click(|_| with(|v| v.page.stop()));
    refresh.on_click(|_| with(|v| v.page.reload()));
    locate.on_click(|_| with(|v| v.locate()));
    font.on_click(|_| {
        with(|v| {
            v.zoom.set(next_zoom(v.zoom.get()));
            v.page.zoom(v.zoom.get());
        })
    });
    emboss.on_click(|_| emboss_page(false));
    if let Some(open) = open {
        open.on_click(|_| emboss_page(true));
    }
    v.contents.on_choice(|| {
        with(|v| {
            if v.locating.get() {
                return;
            }
            if let Some(page) = v.contents.chosen().and_then(|n| v.contents_pages.get(n)).filter(|p| !p.is_empty()) {
                v.page.load(page);
            }
        })
    });
    #[cfg(target_os = "linux")]
    v.contents.tree.on_key_down(|e| {
        let WindowEventData::Keyboard(k) = &e else { return };
        let plain = !k.control_down() && !k.alt_down() && !k.shift_down();
        let mut done = false;
        if let Some(right) = [(WXK_RIGHT, true), (WXK_LEFT, false)].iter().find(|(c, _)| plain && k.get_key_code() == Some(*c)).map(|(_, r)| *r) {
            with(|v| done = v.contents.arrow(right));
        }
        k.event.skip(!done);
    });
    v.index_find.on_text_updated(|_| with(|v| v.fill_index(&v.index_find.get_value())));
    index_show.on_click(|_| with(|v| v.show_index()));
    v.index_list.on_item_double_clicked(|_| with(|v| v.show_index()));
    search_go.on_click(|_| with(|v| v.run_search()));
    v.search_text.on_text_enter(|_| with(|v| v.run_search()));
    search_show.on_click(|_| with(|v| v.show_search()));
    v.search_list.on_item_double_clicked(|_| with(|v| v.show_search()));
    fav_add.on_click(|_| with(|v| v.add_favorite()));
    fav_remove.on_click(|_| with(|v| v.remove_favorite()));
    fav_show.on_click(|_| with(|v| v.show_favorite()));
    v.favorites_list.on_item_double_clicked(|_| with(|v| v.show_favorite()));
    unsafe { ffi::wxd_Window_OnPlainKey(v.frame.handle_ptr(), WXK_F6, Some(on_f6), std::ptr::null_mut()) };
    unsafe { ffi::wxd_Window_OnPlainKey(v.frame.handle_ptr(), WXK_ESCAPE, Some(on_escape), std::ptr::null_mut()) };
    unsafe { ffi::wxd_Window_OnCtrlKey(v.frame.handle_ptr(), KEY_E, Some(on_ctrl_e), std::ptr::null_mut()) };
    // F1 in the help window shows the help's own first page.
    on_help_key(&v.frame, |_| with(|v| v.page.load(help_map::HOME)));
    // Closing hides the window, which keeps its place in the contents and its history for the next help.
    v.frame.on_close(|e| {
        if let WindowEventData::General(ev) = &e {
            if ev.can_veto() {
                ev.veto();
            }
        }
        with(|v| v.frame.show(false));
    });
    v
}

extern "C" fn on_escape(_data: *mut c_void, _id: c_int) {
    with(|v| v.frame.show(false));
}

/// Ctrl+E in the help window: Emboss (B08 3.2: Ctrl+E in the topic pane).
extern "C" fn on_ctrl_e(_data: *mut c_void, _id: c_int) {
    emboss_page(false);
}

const HIDE: &str = bc_core::mark!("Hi&de");
const SHOW: &str = bc_core::mark!("Sh&ow");

/// Emboss (B11 item 4): the page shown read as an HTML file with the default template, translated, and embossed
/// through the Emboss dialog under the name "HTML Help"; both documents are closed afterwards. With `open_only`
/// (Open in BrailleCraft), the page is left open as a new document instead. The page's own file is read where the
/// help this follows takes the page's HTML from its browser (INFERENCE: the same text, as every help page is a file
/// of the help folder); either document is given no file, so saving it asks for a name and never writes over the page.
fn emboss_page(open_only: bool) {
    let Some(path) = viewer().and_then(|v| v.page.current()).and_then(|p| folder().map(|f| f.join(p))) else { return };
    let Some(print) = crate::commands::open_path(&path) else { return };
    let detach = |key: u64| {
        crate::app::with(|a| {
            if let Some(i) = a.index_of(key) {
                a.docs[i].path = None;
                a.docs[i].saved = false;
                a.docs[i].name = "HTML Help".to_string();
                crate::app::set_tab_title(&a.docs[i].page, &a.docs[i].full_name());
            }
            a.set_title();
        })
    };
    detach(print);
    if open_only {
        crate::documents::activate_key(print);
        return;
    }
    let made = crate::commands::translate_input(print).ok_or_else(String::new).and_then(crate::commands::translate_from);
    crate::documents::destroy(print);
    match made {
        Ok(braille) => {
            detach(braille);
            crate::documents::activate_key(braille);
            crate::commands::emboss_with(None);
            crate::documents::destroy(braille);
        }
        Err(e) if !e.is_empty() => crate::commands::message(&e),
        Err(_) => {}
    }
}

fn with(f: impl FnOnce(&Viewer)) {
    if let Some(v) = viewer() {
        f(&v);
    }
}

impl Viewer {
    /// Hide: the tabs taken away, the page across the window; Show puts them back.
    fn hide_or_show(&self) {
        if !self.hidden.get() {
            self.split.unsplit(Some(&self.left));
            self.hide.set_label(&tr(SHOW));
        } else {
            self.left.show(true);
            self.split.split_vertically(&self.left, &self.right, 340);
            self.hide.set_label(&tr(HIDE));
        }
        self.hidden.set(!self.hidden.get());
    }

    /// Locate: the contents entry of the page shown chosen (and the Contents tab, and the tabs shown when hidden).
    fn locate(&self) {
        let Some(page) = self.page.current() else { return };
        let Some(n) = locate_entry(&self.contents_pages, &page) else { return };
        if self.hidden.get() {
            self.hide_or_show();
        }
        self.tabs.set_selection(Tab::Contents as usize);
        self.locating.set(true);
        self.contents.choose(n);
        self.locating.set(false);
        self.contents.tree.set_focus();
    }

    fn fill_index(&self, typed: &str) {
        let typed = typed.trim().to_lowercase();
        let shown: Vec<usize> =
            (0..self.index.len()).filter(|&i| typed.is_empty() || self.index[i].name.to_lowercase().starts_with(&typed)).collect();
        self.index_list.clear();
        for &i in &shown {
            self.index_list.append(&self.index[i].name);
        }
        if !shown.is_empty() {
            self.index_list.set_selection(0, true);
        }
        *self.index_shown.borrow_mut() = shown;
    }

    fn show_index(&self) {
        let pick = self.index_list.get_selection().and_then(|n| self.index_shown.borrow().get(n as usize).copied());
        if let Some(i) = pick {
            self.page.load(&self.index[i].page);
        }
    }

    fn run_search(&self) {
        let hits = search_pages(&self.search, &self.search_text.get_value());
        self.search_list.clear();
        for (_, title) in &hits {
            self.search_list.append(title);
        }
        if hits.is_empty() {
            self.search_list.append(&bc_core::tr!("No topics found."));
        } else {
            self.search_list.set_selection(0, true);
        }
        *self.search_shown.borrow_mut() = hits.into_iter().map(|(p, _)| p).collect();
        self.search_list.set_focus();
    }

    fn show_search(&self) {
        let pick = self.search_list.get_selection().and_then(|n| self.search_shown.borrow().get(n as usize).cloned());
        if let Some(page) = pick {
            self.page.load(&page);
        }
    }

    fn fill_favorites(&self) {
        self.favorites_list.clear();
        for (_, title) in self.favorites.borrow().iter() {
            self.favorites_list.append(title);
        }
    }

    fn add_favorite(&self) {
        let Some(page) = self.page.current() else { return };
        let title = self.search.iter().find(|(p, _, _)| *p == page).map(|(_, t, _)| t.clone()).unwrap_or_else(|| page.clone());
        if self.favorites.borrow().iter().any(|(p, _)| *p == page) {
            return;
        }
        self.favorites.borrow_mut().push((page, title));
        save_favorites(&self.favorites.borrow());
        self.fill_favorites();
    }

    fn remove_favorite(&self) {
        let Some(n) = self.favorites_list.get_selection() else { return };
        if (n as usize) < self.favorites.borrow().len() {
            self.favorites.borrow_mut().remove(n as usize);
            save_favorites(&self.favorites.borrow());
            self.fill_favorites();
        }
    }

    fn show_favorite(&self) {
        let pick = self.favorites_list.get_selection().and_then(|n| self.favorites.borrow().get(n as usize).cloned());
        if let Some((page, _)) = pick {
            self.page.load(&page);
        }
    }
}

/// The contents entry of `page`: the first entry with that page (a part after "#" left out).
pub fn locate_entry(pages: &[String], page: &str) -> Option<usize> {
    let page = page.split('#').next().unwrap_or(page);
    pages.iter().position(|p| p.split('#').next() == Some(page))
}

/// The pages (page, title) whose words hold every word of `typed`, as a word or its start, in search.json order.
pub fn search_pages(list: &[(String, String, String)], typed: &str) -> Vec<(String, String)> {
    let words: Vec<String> = typed.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    list.iter()
        .filter(|(_, title, text)| {
            let title = title.to_lowercase();
            words.iter().all(|w| text.split(' ').any(|t| t.starts_with(w.as_str())) || title.contains(w.as_str()))
        })
        .map(|(p, t, _)| (p.clone(), t.clone()))
        .collect()
}

/// The favorite topics kept: section Help, Favorite1 on, each "page<tab>title", up to the first missing number.
fn load_favorites() -> Vec<(String, String)> {
    (1..)
        .map_while(|n| settings_store::get_text(FAVORITES, &format!("Favorite{n}")))
        .filter_map(|v| v.split_once('\t').map(|(p, t)| (p.to_string(), t.to_string())))
        .collect()
}

fn save_favorites(list: &[(String, String)]) {
    settings_store::clear(FAVORITES);
    for (n, (page, title)) in list.iter().enumerate() {
        settings_store::set_text(FAVORITES, &format!("Favorite{}", n + 1), &format!("{page}\t{title}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_search_finds_pages_by_every_word() {
        let list = vec![
            ("a.htm".to_string(), "File, New".to_string(), "file new document".to_string()),
            ("b.htm".to_string(), "Edit, Find".to_string(), "find text document".to_string()),
        ];
        assert_eq!(search_pages(&list, "doc"), vec![("a.htm".into(), "File, New".into()), ("b.htm".into(), "Edit, Find".into())]);
        assert_eq!(search_pages(&list, "Find  DOCUMENT"), vec![("b.htm".into(), "Edit, Find".into())]);
        assert!(search_pages(&list, "  ").is_empty());
        assert!(search_pages(&list, "printer").is_empty());
    }

    #[test]
    fn help_viewer_font_locate_and_tip() {
        assert_eq!((0..6).scan(USUAL_ZOOM, |z, _| { *z = next_zoom(*z); Some(*z) }).collect::<Vec<_>>(), vec![3, 4, 0, 1, 2, 3]);
        let pages = vec!["".to_string(), "a.htm".to_string(), "b.htm#x".to_string(), "a.htm".to_string()];
        assert_eq!(locate_entry(&pages, "a.htm"), Some(1));
        assert_eq!(locate_entry(&pages, "b.htm"), Some(2));
        assert_eq!(locate_entry(&pages, "a.htm#part"), Some(1));
        assert_eq!(locate_entry(&pages, "c.htm"), None);
        assert!(tip_wanted(true, None));
        assert!(tip_wanted(true, Some("no")));
        assert!(!tip_wanted(true, Some("yes")));
        assert!(!tip_wanted(true, Some("1")));
        assert!(!tip_wanted(false, None));
    }

    #[test]
    fn help_urls_and_pages() {
        let Some(dir) = folder() else { panic!("help folder") };
        let url = url_of("menus/file/new.htm").unwrap();
        assert!(url.starts_with("file:///") && url.ends_with("/menus/file/new.htm"), "{url}");
        assert_eq!(page_of(&url).as_deref(), Some("menus/file/new.htm"));
        assert_eq!(page_of(&format!("{url}#part")).as_deref(), Some("menus/file/new.htm"));
        assert_eq!(page_of(&dir.join("welcome.htm").to_string_lossy()).as_deref(), Some("welcome.htm"));
        assert_eq!(page_of("https://example.com/a.htm"), None);
    }
}
