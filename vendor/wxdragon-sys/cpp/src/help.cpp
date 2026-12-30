// Added for BrailleCraft: F1 on windows and the wxHtmlWindow help page (wxd_help.h).

#include <wx/wxprec.h>
#include <wx/wx.h>
#include <wx/filename.h>
#include <wx/filesys.h>
#include <wx/html/htmlwin.h>
#include <wx/html/htmprint.h>
#include <wx/html/htmlfilt.h>
#include <wx/sysopt.h>
#if wxUSE_WEBVIEW
#include <wx/webview.h>
#endif
#include <cstring>
#include "../include/wxdragon.h"

#if defined(__WXGTK__) || defined(__WXOSX__)
#include <memory>
// The frame's menu item now highlighted (wxEVT_MENU_HIGHLIGHT; -1 when none) and whether a menu is open.
struct MenuWatch {
    wxd_Help_Fn fn;
    void* data;
    int highlighted = -1;
    int open = 0;
#ifdef __WXOSX__
    wxFrame* bar = nullptr;     // the frame, which holds the menu bar
    unsigned tracking = 0;      // the menu bar's tracking `highlighted` was seen in
    int before = -1;            // the item highlighted before that, in the same tracking
    double since = 0;           // when `highlighted` took its place (wxd_osx_now)
#endif
};

// F1 in an open menu on item `id`: the item's help once the menu's own event is over (the menus are closed by the
// caller, after it took the id: closing them unhighlights the item).
static void menu_f1(MenuWatch* m, int id) {
    wxd_Help_Fn fn = m->fn;
    void* data = m->data;
    wxTheApp->CallAfter([fn, data, id] { fn(data, id > 0 ? id : -1); });
}
#endif

#ifdef __WXGTK__
#include <gtk/gtk.h>
// The menu bar a menu hangs from, or the menu itself when it is a pop-up: the shell whose deactivation closes them all.
static GtkWidget* top_shell(GtkWidget* menu) {
    GtkWidget* w = menu;
    while (GTK_IS_MENU(w)) {
        GtkWidget* item = gtk_menu_get_attach_widget(GTK_MENU(w));
        GtkWidget* parent = item && GTK_IS_MENU_ITEM(item) ? gtk_widget_get_parent(item) : nullptr;
        if (!parent || !GTK_IS_MENU_SHELL(parent)) break;
        w = parent;
    }
    return w;
}

static gboolean menu_key(GtkWidget* menu, GdkEventKey* key, gpointer watch) {
    const guint mods = GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_MOD1_MASK | GDK_META_MASK | GDK_SUPER_MASK;
    if (key->keyval != GDK_KEY_F1 || (key->state & mods)) return FALSE;
    MenuWatch* m = static_cast<MenuWatch*>(watch);
    const int id = m->highlighted;
    GtkWidget* shell = top_shell(menu);
    if (GTK_IS_MENU_SHELL(shell)) gtk_menu_shell_deactivate(GTK_MENU_SHELL(shell));
    menu_f1(m, id);
    return TRUE;
}
#endif

#ifdef __WXOSX__
bool wxd_osx_voiceover_running();
void wxd_osx_over_modal(void* window);
// help_osx.mm: the number of the menu bar's tracking under way (its menus are open), or 0. During one, F1 with no
// modifier calls `f1(watch, when it was pressed)`, and when that took it the tracking ends.
unsigned wxd_osx_menu_tracking();
double wxd_osx_now();
void wxd_osx_watch_menu_f1(bool (*f1)(void*, double), void* watch);
// AppKit takes the highlight off the item before it hands the key over: the item meant is the one highlighted when the
// key was pressed.
static bool osx_f1(void* watch, double pressed) {
    MenuWatch* m = static_cast<MenuWatch*>(watch);
    if (m->bar->GetMenuBar() != wxMenuBar::MacGetInstalledMenuBar()) return false;
    const int item = m->since > pressed ? m->before : m->highlighted;
    menu_f1(m, m->tracking == wxd_osx_menu_tracking() ? item : -1);
    return true;
}
#endif

#if defined(__WXGTK__) || defined(__WXOSX__)
static void watch_menus(wxWindow* w, wxd_Help_Fn fn, void* data) {
    // Kept as long as the frame: freed on its destroy, after which no menu of it can be open.
    MenuWatch* m = new MenuWatch{fn, data};
    w->Bind(wxEVT_MENU_HIGHLIGHT, [m](wxMenuEvent& e) {
#ifdef __WXOSX__
        const bool same = m->tracking == wxd_osx_menu_tracking();
        if (!same || m->highlighted != e.GetMenuId()) {
            m->before = same ? m->highlighted : -1;
            m->since = wxd_osx_now();
        }
        m->tracking = wxd_osx_menu_tracking();
#endif
        m->highlighted = e.GetMenuId();
        e.Skip();
    });
    w->Bind(wxEVT_MENU_OPEN, [m](wxMenuEvent& e) {
        m->open++;
#ifdef __WXGTK__
        wxMenu* menu = e.GetMenu();
        if (menu && menu->m_menu && !g_object_get_data(G_OBJECT(menu->m_menu), "bc-help-f1")) {
            g_object_set_data(G_OBJECT(menu->m_menu), "bc-help-f1", m);
            g_signal_connect(menu->m_menu, "key-press-event", G_CALLBACK(menu_key), m);
        }
#endif
        e.Skip();
    });
    w->Bind(wxEVT_MENU_CLOSE, [m](wxMenuEvent& e) {
        if (m->open > 0) m->open--;
        if (!m->open) m->highlighted = -1;
        e.Skip();
    });
#ifdef __WXOSX__
    m->bar = wxDynamicCast(w, wxFrame);
    if (m->bar) wxd_osx_watch_menu_f1(osx_f1, m);
#endif
    w->Bind(wxEVT_DESTROY, [w, m](wxWindowDestroyEvent& e) {
        e.Skip();
        if (e.GetEventObject() == w) {
#ifdef __WXOSX__
            wxd_osx_watch_menu_f1(nullptr, m);
#endif
            delete m;
        }
    });
}
#endif

// F1 reaches a window as a key and, on Windows, as the system's help request too, while the first is still answered (a
// box may be open) or right after it: only the first of them counts.
static void f1_once(wxd_Help_Fn fn, void* data) {
    static bool busy = false;
    static wxLongLong ended = 0;
    if (busy || wxGetUTCTimeMillis() - ended < 500) return;
    busy = true;
    fn(data, -1);
    busy = false;
    ended = wxGetUTCTimeMillis();
}

#ifdef __WXGTK__
struct PlainF1 {
    wxd_Help_Fn fn;
    void* data;
};
// F1 in a window where no control has the focus (the main window with no document), which wxWidgets hears nothing of. The
// window's "event" signal, as wxWidgets' own handler takes every key-press-event.
static gboolean window_f1(GtkWidget* top, GdkEvent* event, gpointer f1) {
    if (event->type != GDK_KEY_PRESS) return FALSE;
    const GdkEventKey* key = &event->key;
    const guint mods = GDK_CONTROL_MASK | GDK_SHIFT_MASK | GDK_MOD1_MASK | GDK_META_MASK | GDK_SUPER_MASK;
    if (key->keyval != GDK_KEY_F1 || (key->state & mods) || gtk_window_get_focus(GTK_WINDOW(top))) return FALSE;
    const PlainF1* f = static_cast<PlainF1*>(f1);
    f1_once(f->fn, f->data);
    return TRUE;
}
#endif

extern "C" {

void wxd_Window_OverModal(wxd_Window_t* window) {
#ifdef __WXGTK__
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    if (!w || !GTK_IS_WINDOW(w->GetHandle())) return;
    w->SetExtraStyle(w->GetExtraStyle() | wxTOPLEVEL_EX_DIALOG);
    GtkWindow* top = GTK_WINDOW(w->GetHandle());
    if (gtk_window_has_group(top)) gtk_window_group_remove_window(gtk_window_get_group(top), top);
    if (gtk_grab_get_current()) {
        GtkWindowGroup* own = gtk_window_group_new();
        gtk_window_group_add_window(own, top);
        g_object_unref(own);
    }
#elif defined(__WXOSX__)
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    wxNonOwnedWindow* top = wxDynamicCast(w, wxNonOwnedWindow);
    if (top) wxd_osx_over_modal(top->GetWXWindow());
#else
    (void)window;
#endif
}

void wxd_Window_OnHelp(wxd_Window_t* window, wxd_Help_Fn fn, void* data, wxd_Help_Free_Fn free_fn) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    if (!w || !fn) return;
    w->Bind(wxEVT_CHAR_HOOK, [fn, data](wxKeyEvent& e) {
        if (e.GetKeyCode() == WXK_F1 && !e.ControlDown() && !e.ShiftDown() && !e.AltDown() && !e.MetaDown()) {
            f1_once(fn, data);
        } else {
            e.Skip();
        }
    });
    // A menu item's help (Windows: WM_HELP of a menu item) comes from the frame itself with the item's id; a
    // control's help comes from the control.
    w->Bind(wxEVT_HELP, [w, fn, data](wxHelpEvent& e) {
        const bool menu = e.GetEventObject() == w && e.GetId() != w->GetId();
        if (menu) fn(data, e.GetId());
        else f1_once(fn, data);
    });
#if defined(__WXGTK__) || defined(__WXOSX__)
    if (w->IsTopLevel()) watch_menus(w, fn, data);
#endif
#ifdef __WXGTK__
    if (GTK_IS_WINDOW(w->GetHandle())) {
        g_signal_connect_data(w->GetHandle(), "event", G_CALLBACK(window_f1), new PlainF1{fn, data},
            [](gpointer f1, GClosure*) { delete static_cast<PlainF1*>(f1); }, GConnectFlags(0));
    }
#endif
    if (free_fn) {
        w->Bind(wxEVT_DESTROY, [w, free_fn, data](wxWindowDestroyEvent& e) {
            e.Skip();
            if (e.GetEventObject() == w) free_fn(data);
        });
    }
}

void wxd_HelpPage_OnKeys(wxd_Window_t* page, wxd_Help_Fn fn, void* data) {
#if wxUSE_WEBVIEW
    wxWebView* web = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxWebView);
    if (!web || !fn) return;
    web->Bind(wxEVT_WEBVIEW_SCRIPT_MESSAGE_RECEIVED, [fn, data](wxWebViewEvent& e) {
        const wxString key = e.GetString();
        const int code = key == "F1" ? WXK_F1 : key == "F6" ? WXK_F6 : key == "Escape" ? WXK_ESCAPE : key == "e" ? 'E' : 0;
        if (code) fn(data, code);
    });
    web->AddScriptMessageHandler("bcKeys");
    web->AddUserScript("addEventListener('keydown', (e) => {"
        " if (e.altKey || e.metaKey || e.shiftKey) return;"
        " const key = e.ctrlKey ? (e.key.toLowerCase() === 'e' ? 'e' : '') : ['F1', 'F6', 'Escape'].includes(e.key) ? e.key : '';"
        " if (!key) return;"
        " e.preventDefault();"
        " e.stopPropagation();"
        " if (!e.repeat) window.bcKeys.postMessage(key);"
        "}, true);");
#else
    (void)page; (void)fn; (void)data;
#endif
}

void wxd_Window_OnPlainKey(wxd_Window_t* window, int key, wxd_Help_Fn fn, void* data) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    if (!w || !fn) return;
    w->Bind(wxEVT_CHAR_HOOK, [key, fn, data](wxKeyEvent& e) {
        if (e.GetKeyCode() == key && !e.ControlDown() && !e.ShiftDown() && !e.AltDown() && !e.MetaDown()) {
            fn(data, key);
        } else {
            e.Skip();
        }
    });
}

void wxd_Window_OnCtrlKey(wxd_Window_t* window, int key, wxd_Help_Fn fn, void* data) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    if (!w || !fn) return;
    w->Bind(wxEVT_CHAR_HOOK, [key, fn, data](wxKeyEvent& e) {
        if (e.GetKeyCode() == key && e.GetModifiers() == wxMOD_CONTROL) {
            fn(data, key);
        } else {
            e.Skip();
        }
    });
}

void wxd_Log_NoDebug(void) {
    wxLog::SetLogLevel(wxLOG_Info);
}

bool wxd_ScreenReaderRunning(void) {
#if defined(__WXGTK__)
    GDBusConnection* bus = g_bus_get_sync(G_BUS_TYPE_SESSION, nullptr, nullptr);
    if (!bus) return false;
    bool on = false;
    GVariant* r = g_dbus_connection_call_sync(bus, "org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties",
        "Get", g_variant_new("(ss)", "org.a11y.Status", "ScreenReaderEnabled"), G_VARIANT_TYPE("(v)"),
        G_DBUS_CALL_FLAGS_NONE, 500, nullptr, nullptr);
    if (r) {
        GVariant* v = nullptr;
        g_variant_get(r, "(v)", &v);
        if (v && g_variant_is_of_type(v, G_VARIANT_TYPE_BOOLEAN)) on = g_variant_get_boolean(v);
        if (v) g_variant_unref(v);
        g_variant_unref(r);
    }
    g_object_unref(bus);
    return on;
#elif defined(__WXOSX__)
    return wxd_osx_voiceover_running();
#else
    return false;
#endif
}

bool wxd_Window_HasFocusWithin(wxd_Window_t* window) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    for (wxWindow* f = wxWindow::FindFocus(); f && w; f = f->GetParent()) {
        if (f == w) return true;
    }
#ifdef __WXGTK__
    // wxWidgets does not hear of the focus a web page got from the Tab key.
    if (w && w->GetHandle()) {
        GtkWidget* top = gtk_widget_get_toplevel(w->GetHandle());
        GtkWidget* focus = GTK_IS_WINDOW(top) ? gtk_window_get_focus(GTK_WINDOW(top)) : nullptr;
        return focus && (focus == w->GetHandle() || gtk_widget_is_ancestor(focus, w->GetHandle()));
    }
#endif
    return false;
}

#ifdef __WXGTK__
static void describe_focusable(GtkWidget* w, gpointer text) {
    if (gtk_widget_get_can_focus(w)) atk_object_set_description(gtk_widget_get_accessible(w), static_cast<const char*>(text));
    if (GTK_IS_CONTAINER(w)) gtk_container_forall(GTK_CONTAINER(w), describe_focusable, text);
}
#endif

// Names the text boxes in `w`; false when it has none.
static bool name_text_in(wxWindow* w, const char* name) {
    bool text = false;
    for (wxWindow* child : w->GetChildren()) {
        if (!wxDynamicCast(child, wxTextCtrl)) {
#ifdef __WXGTK__
            if (wxDynamicCast(child, wxButton) && !child->GetChildren().empty()) {
                child->SetCanFocus(false);
                gtk_widget_set_can_focus(child->GetHandle(), FALSE);
            }
#endif
            text = name_text_in(child, name) || text;
            continue;
        }
        text = true;
#if defined(__WXGTK__)
        atk_object_set_name(gtk_widget_get_accessible(child->GetHandle()), name);
#elif defined(__WXMSW__)
        wxd_Window_SetAccessibleName(reinterpret_cast<wxd_Window_t*>(child), name);
#elif defined(__WXOSX__)
        wxd_Window_SetAccessibilityLabel(reinterpret_cast<wxd_Window_t*>(child), name);
#endif
    }
    return text;
}

void wxd_Picker_SetName(wxd_Window_t* picker, const char* name) {
    wxWindow* w = reinterpret_cast<wxWindow*>(picker);
    if (!w || !name) return;
    const bool text = name_text_in(w, name);
#ifdef __WXGTK__
    if (!text) describe_focusable(w->GetHandle(), const_cast<char*>(name));
#else
    (void)text;
#endif
}

wxd_Window_t* wxd_HtmlPage_Create(wxd_Window_t* parent) {
    wxWindow* p = reinterpret_cast<wxWindow*>(parent);
    if (!p) return nullptr;
    // The local file handler is added by wxWidgets itself; pages, pictures and links are read from the help folder.
    // A page is read as HTML only when its file's type is text/html. The system's type list (Linux) can give .htm
    // another, and the page is then shown as plain text; the file system's own list (.htm and .html as text/html, the
    // picture types) is used instead.
    wxSystemOptions::SetOption("filesys.no-mimetypesmanager", 1);
    wxHtmlWindow* page = new wxHtmlWindow(p, wxID_ANY, wxDefaultPosition, wxDefaultSize, wxHW_DEFAULT_STYLE | wxTAB_TRAVERSAL);
    page->SetName("HelpPage");
    return reinterpret_cast<wxd_Window_t*>(page);
}

bool wxd_HtmlPage_Load(wxd_Window_t* page, const char* path) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    return h && path && h->LoadFile(wxFileName(wxString::FromUTF8(path)));
}

bool wxd_HtmlPage_Back(wxd_Window_t* page) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    return h && h->HistoryBack();
}

bool wxd_HtmlPage_Forward(wxd_Window_t* page) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    return h && h->HistoryForward();
}

int wxd_HtmlPage_Opened(wxd_Window_t* page, char* buffer, int len) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    if (!h) return 0;
    wxString opened = h->GetOpenedPage();
    wxFileName name = wxFileSystem::URLToFileName(opened);
    const wxScopedCharBuffer utf8 = (name.IsOk() ? name.GetFullPath() : opened).utf8_str();
    const int need = (int)std::strlen(utf8.data());
    if (buffer && len > 0) {
        const int n = need < len - 1 ? need : len - 1;
        std::memcpy(buffer, utf8.data(), n);
        buffer[n] = 0;
    }
    return need;
}

void wxd_HtmlPage_Reload(wxd_Window_t* page) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    if (h && !h->GetOpenedPage().empty()) h->LoadPage(h->GetOpenedPage());
}

void wxd_HtmlPage_SetZoom(wxd_Window_t* page, int level) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    if (!h) return;
    static const double scale[5] = {0.7, 0.85, 1.0, 1.25, 1.5};
    const int base = wxNORMAL_FONT->GetPointSize();
    h->SetStandardFonts(wxMax(4, (int)(base * scale[level < 0 ? 0 : level > 4 ? 4 : level] + 0.5)));
    wxd_HtmlPage_Reload(page);
}

void wxd_HtmlPage_Print(wxd_Window_t* page) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    if (!h) return;
    wxHtmlEasyPrinting printing("BrailleCraft Help", h);
    printing.PrintFile(h->GetOpenedPage());
}

}
