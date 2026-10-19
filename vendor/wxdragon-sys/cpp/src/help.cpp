// Added for BrailleCraft: F1 on windows and the wxHtmlWindow help page (wxd_help.h).

#include <wx/wxprec.h>
#include <wx/wx.h>
#include <wx/filename.h>
#include <wx/filesys.h>
#include <wx/html/htmlwin.h>
#include <wx/html/htmprint.h>
#include <wx/html/htmlfilt.h>
#include <wx/sysopt.h>
#include <cstring>
#include "../include/wxdragon.h"

extern "C" {

void wxd_Window_OnHelp(wxd_Window_t* window, wxd_Help_Fn fn, void* data) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    if (!w || !fn) return;
    w->Bind(wxEVT_CHAR_HOOK, [fn, data](wxKeyEvent& e) {
        if (e.GetKeyCode() == WXK_F1 && !e.ControlDown() && !e.ShiftDown() && !e.AltDown() && !e.MetaDown()) {
            fn(data, -1);
        } else {
            e.Skip();
        }
    });
    // A menu item's help (Windows: WM_HELP of a menu item) comes from the frame itself with the item's id; a
    // control's help comes from the control.
    w->Bind(wxEVT_HELP, [w, fn, data](wxHelpEvent& e) {
        const bool menu = e.GetEventObject() == w && e.GetId() != w->GetId();
        fn(data, menu ? e.GetId() : -1);
    });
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

bool wxd_Window_HasFocusWithin(wxd_Window_t* window) {
    wxWindow* w = reinterpret_cast<wxWindow*>(window);
    for (wxWindow* f = wxWindow::FindFocus(); f && w; f = f->GetParent()) {
        if (f == w) return true;
    }
    return false;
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

void wxd_HtmlPage_Print(wxd_Window_t* page) {
    wxHtmlWindow* h = wxDynamicCast(reinterpret_cast<wxWindow*>(page), wxHtmlWindow);
    if (!h) return;
    wxHtmlEasyPrinting printing("BrailleCraft Help", h);
    printing.PrintFile(h->GetOpenedPage());
}

}
