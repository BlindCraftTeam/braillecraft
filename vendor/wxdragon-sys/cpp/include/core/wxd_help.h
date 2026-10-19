#ifndef WXD_HELP_H
#define WXD_HELP_H

#include "../wxd_types.h"

// Added for BrailleCraft: the help viewer's pieces wxDragon does not wrap.

// F1 and the system's help request on a window: `fn(data, id)` is called with the menu item's id when help is
// asked for on a highlighted menu item (Windows sends it for the menus of a frame), and with -1 when F1 is pressed
// with no Ctrl, Shift or Alt anywhere in the window (wxEVT_CHAR_HOOK, so before the focused control sees the key)
// or the system asks for help on a control of it. Other keys go on as usual. `data` is never freed.
typedef void (*wxd_Help_Fn)(void* data, int id);
WXD_EXPORTED void wxd_Window_OnHelp(wxd_Window_t* window, wxd_Help_Fn fn, void* data);
// Key `key` (a WXK_ code) with no Ctrl, Shift or Alt anywhere in the window: `fn(data, key)` instead of the key
// (wxEVT_CHAR_HOOK); other keys go on as usual. For F6 between the help viewer's panes and Escape to close it.
WXD_EXPORTED void wxd_Window_OnPlainKey(wxd_Window_t* window, int key, wxd_Help_Fn fn, void* data);

// Whether the focus is in `window` or a window inside it (F6 between the help viewer's panes).
WXD_EXPORTED bool wxd_Window_HasFocusWithin(wxd_Window_t* window);

// The help page as a wxHtmlWindow, for a system with no browser engine (Windows without the WebView2 runtime). It
// follows the links in its pages itself and keeps its own history. Load takes a file path (UTF-8); Opened gives the
// file path of the page shown (UTF-8, at most `len` bytes with the 0; the full length is returned).
WXD_EXPORTED wxd_Window_t* wxd_HtmlPage_Create(wxd_Window_t* parent);
WXD_EXPORTED bool wxd_HtmlPage_Load(wxd_Window_t* page, const char* path);
WXD_EXPORTED bool wxd_HtmlPage_Back(wxd_Window_t* page);
WXD_EXPORTED bool wxd_HtmlPage_Forward(wxd_Window_t* page);
WXD_EXPORTED int wxd_HtmlPage_Opened(wxd_Window_t* page, char* buffer, int len);
WXD_EXPORTED void wxd_HtmlPage_Print(wxd_Window_t* page);

#endif // WXD_HELP_H
