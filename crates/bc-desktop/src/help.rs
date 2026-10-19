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
//! Enter on a contents entry, an index entry, a search result or a favorite shows its page; Escape closes the window.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::PathBuf;
use std::rc::Rc;

use bc_core::help_map;
use wxdragon::prelude::*;
use wxdragon::widgets::{WebView, WebViewBackend};
use wxdragon_sys as ffi;

use crate::settings_store;

/// The tabs a command opens the window on (Contents, Index, Search and Favorites are tabs 0 to 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Contents = 0,
    Favorites = 3,
}

/// wxWidgets' key codes for F6 and Escape.
const WXK_F6: c_int = 345;
const WXK_ESCAPE: c_int = 27;

const TITLE: &str = "BrailleCraft Help";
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
}

// ------------------------------------------------------------------ the window

struct Viewer {
    frame: Frame,
    tabs: Notebook,
    page: PageView,
    contents: TreeCtrl,
    /// The page of each contents entry, by the number its tree item carries.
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
    let v = match viewer() {
        Some(v) => v,
        None => {
            let v = Rc::new(build(&dir));
            VIEWER.with(|slot| *slot.borrow_mut() = Some(v.clone()));
            v
        }
    };
    v.tabs.set_selection(tab as usize);
    v.page.load(page);
    v.frame.show(true);
    // Asked from a dialog that is shown modally, which turned the other windows off when it opened.
    v.frame.enable(true);
    v.frame.raise();
    match tab {
        Tab::Contents => v.contents.set_focus(),
        Tab::Favorites => v.favorites_list.set_focus(),
    }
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

/// Whether the system reports a screen reader running: Windows' SPI_GETSCREENREADER; elsewhere no (INFERENCE: the
/// other systems have no such flag a program can read).
fn screen_reader_running() -> bool {
    #[cfg(windows)]
    return crate::jaws_install::screen_reader_running();
    #[cfg(not(windows))]
    false
}

extern "C" fn on_help(data: *mut c_void, id: c_int) {
    let f = unsafe { &*(data as *const Box<dyn Fn(i32)>) };
    let id = id as i32;
    // Run once the key or menu event is over, so a dialog that is modal goes on taking its events.
    f(id);
}

/// F1 in `window` (no Ctrl, Shift or Alt) and the system's help request on it: `handler` gets the highlighted menu
/// item's id (Windows, a frame's menus) or -1.
pub fn on_help_key(window: &dyn WxWidget, handler: impl Fn(i32) + 'static) {
    // shortcut: the handler is never freed (a few bytes per dialog opened); free it on the window's destroy if dialogs
    // are ever opened in large numbers.
    let data = Box::into_raw(Box::new(Box::new(handler) as Box<dyn Fn(i32)>)) as *mut c_void;
    unsafe { ffi::wxd_Window_OnHelp(window.handle_ptr(), Some(on_help), data) };
}

extern "C" fn on_f6(_data: *mut c_void, _id: c_int) {
    if let Some(v) = viewer() {
        let in_page = unsafe { ffi::wxd_Window_HasFocusWithin(v.page.widget().handle_ptr()) };
        if in_page {
            match v.tabs.selection() {
                1 => v.index_find.set_focus(),
                2 => v.search_text.set_focus(),
                3 => v.favorites_list.set_focus(),
                _ => v.contents.set_focus(),
            }
        } else {
            v.page.widget().set_focus();
        }
    }
}

fn read(dir: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap_or_default()
}

fn labelled<W: WxWidget>(sizer: &BoxSizer, parent: &Panel, label: &str, control: &W, grow: bool) {
    let text = StaticText::builder(parent).with_label(label).build();
    sizer.add(&text, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 6);
    sizer.add(control, if grow { 1 } else { 0 }, SizerFlag::Expand | SizerFlag::All, 6);
    crate::speech::set_name(control.handle_ptr() as *mut c_void, label.trim_end_matches(':'));
}

fn button(sizer: &BoxSizer, parent: &Panel, label: &str) -> Button {
    let b = Button::builder(parent).with_label(label).build();
    sizer.add(&b, 0, SizerFlag::All, 4);
    b
}

fn build(dir: &std::path::Path) -> Viewer {
    let frame = Frame::builder().with_title(TITLE).with_size(Size::new(1000, 700)).build();
    let split = SplitterWindow::builder(&frame).build();
    let left = Panel::builder(&split).build();
    let right = Panel::builder(&split).build();

    // The page, with Back, Forward, Home and Print above it.
    let page = PageView::create(&right);
    let rs = BoxSizer::builder(Orientation::Vertical).build();
    let bar = BoxSizer::builder(Orientation::Horizontal).build();
    let back = button(&bar, &right, "&Back");
    let forward = button(&bar, &right, "&Forward");
    let home = button(&bar, &right, "&Home");
    let print = button(&bar, &right, "&Print");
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
    let contents = TreeCtrl::builder(&p).with_style(TreeCtrlStyle::HasButtons | TreeCtrlStyle::HideRoot | TreeCtrlStyle::LinesAtRoot).build();
    labelled(&s, &p, "Contents:", &contents, true);
    p.set_sizer(s, true);
    tabs.add_page(&p, "Contents", true, None);
    let mut contents_pages = Vec::new();
    if let Some(root) = contents.add_root("Help", None, None) {
        let mut parents = vec![root];
        for t in help_map::sitemap(&read(dir, help_map::CONTENTS)) {
            parents.truncate(t.depth + 1);
            let Some(parent) = parents.last().cloned() else { continue };
            let n = contents_pages.len();
            contents_pages.push(t.page.clone());
            if let Some(item) = contents.append_item_with_data(&parent, &t.name, n, None, None) {
                parents.push(item);
            }
        }
    }

    // Index: the keywords of index.hhk, narrowed as a word is typed.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let index_find = TextCtrl::builder(&p).build();
    labelled(&s, &p, "Type in the keyword to find:", &index_find, false);
    let index_list = ListBox::builder(&p).build();
    labelled(&s, &p, "Keywords:", &index_list, true);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let index_show = button(&bs, &p, "&Display");
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    p.set_sizer(s, true);
    tabs.add_page(&p, "Index", false, None);
    let index = help_map::sitemap(&read(dir, help_map::INDEX));

    // Search: every page whose words hold all the words typed.
    let p = Panel::builder(&tabs).build();
    let s = BoxSizer::builder(Orientation::Vertical).build();
    let search_text = TextCtrl::builder(&p).with_style(TextCtrlStyle::ProcessEnter).build();
    labelled(&s, &p, "Type in the word(s) to search for:", &search_text, false);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let search_go = button(&bs, &p, "&List Topics");
    let search_show = button(&bs, &p, "&Display");
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    let search_list = ListBox::builder(&p).build();
    labelled(&s, &p, "Select topic to display:", &search_list, true);
    p.set_sizer(s, true);
    tabs.add_page(&p, "Search", false, None);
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
    labelled(&s, &p, "Topics:", &favorites_list, true);
    let bs = BoxSizer::builder(Orientation::Horizontal).build();
    let fav_add = button(&bs, &p, "&Add");
    let fav_remove = button(&bs, &p, "&Remove");
    let fav_show = button(&bs, &p, "&Display");
    s.add_sizer(&bs, 0, SizerFlag::All, 2);
    p.set_sizer(s, true);
    tabs.add_page(&p, "Favorites", false, None);

    split.split_vertically(&left, &right, 340);
    split.set_minimum_pane_size(150);

    let v = Viewer {
        frame,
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
    let open_contents = |item: Option<TreeItemId>| {
        with(|v| {
            let n = item.and_then(|i| v.contents.get_custom_data(&i)).and_then(|d| d.downcast_ref::<usize>().copied());
            if let Some(page) = n.and_then(|n| v.contents_pages.get(n)).filter(|p| !p.is_empty()) {
                v.page.load(page);
            }
        })
    };
    v.contents.on_selection_changed(move |e| open_contents(e.get_item()));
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

fn with(f: impl FnOnce(&Viewer)) {
    if let Some(v) = viewer() {
        f(&v);
    }
}

impl Viewer {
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
            self.search_list.append("No topics found.");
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
