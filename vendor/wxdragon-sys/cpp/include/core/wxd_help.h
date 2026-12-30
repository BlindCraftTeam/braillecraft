#ifndef WXD_HELP_H
#define WXD_HELP_H

#include "../wxd_types.h"

// Added for BrailleCraft: the help viewer's pieces wxDragon does not wrap.

// F1 and the system's help request on a window: `fn(data, id)` is called with the menu item's id when help is
// asked for on a highlighted menu item, and with -1 when F1 is pressed with no Ctrl, Shift or Alt anywhere in the
// window (wxEVT_CHAR_HOOK, so before the focused control sees the key) or the system asks for help on a control of
// it. Other keys go on as usual. A menu item's help: Windows sends WM_HELP for a frame's menu items; on GTK and
// macOS, where F1 goes to the open menu, the frame follows the highlighted item (wxEVT_MENU_HIGHLIGHT) and takes F1
// pressed in its open menus (GTK: the menus' key-press-event; macOS: a key monitor while a menu is open), closes the
// menus and calls `fn` with the item's id. `free_fn(data)` (when not NULL) is called once the window is destroyed.
typedef void (*wxd_Help_Fn)(void* data, int id);
typedef void (*wxd_Help_Free_Fn)(void* data);
WXD_EXPORTED void wxd_Window_OnHelp(wxd_Window_t* window, wxd_Help_Fn fn, void* data, wxd_Help_Free_Fn free_fn);
// Key `key` (a WXK_ code) with no Ctrl, Shift or Alt anywhere in the window: `fn(data, key)` instead of the key
// (wxEVT_CHAR_HOOK); other keys go on as usual. For F6 between the help viewer's panes and Escape to close it.
WXD_EXPORTED void wxd_Window_OnPlainKey(wxd_Window_t* window, int key, wxd_Help_Fn fn, void* data);
// The same for Ctrl (Cmd on macOS) and key `key` with no other modifier (Ctrl+E, Emboss, in the help window).
WXD_EXPORTED void wxd_Window_OnCtrlKey(wxd_Window_t* window, int key, wxd_Help_Fn fn, void* data);

// Whether the system says a screen reader is running: on Linux the accessibility bus's ScreenReaderEnabled
// (org.a11y.Status, which Orca sets), on macOS VoiceOver; false elsewhere (Windows asks the system itself) and when
// the bus does not answer within half a second.
WXD_EXPORTED bool wxd_ScreenReaderRunning(void);

// The keys of the help window (F1, F6, Escape, Ctrl+E) pressed in its page `page`, a browser control: WebView2 and
// WKWebView keep the keys to themselves, so the page's own script hands them on. `fn` gets the key's code.
WXD_EXPORTED void wxd_HelpPage_OnKeys(wxd_Window_t* page, wxd_Help_Fn fn, void* data);

// GTK: `window`, about to be shown while a modal dialog may be open, takes the keys and the mouse itself (the dialog
// holds those of every window of its group), and its close button works. macOS: it stands over that dialog, and whole on
// its screen.
WXD_EXPORTED void wxd_Window_OverModal(wxd_Window_t* window);

// wxWidgets' own debugging messages no longer written (a program with a console or a file for its messages would get
// them among its own); its errors and warnings still are.
WXD_EXPORTED void wxd_Log_NoDebug(void);

// Whether the focus is in `window` or a window inside it (F6 between the help viewer's panes).
WXD_EXPORTED bool wxd_Window_HasFocusWithin(wxd_Window_t* window);

// A file or date field's label, for screen readers: the name of its text box, and the description of its button where
// the button is the whole field (GTK). GTK's Save file button stands in a window that takes the Tab key's focus and
// does nothing with it; the focus goes on to the button.
WXD_EXPORTED void wxd_Picker_SetName(wxd_Window_t* picker, const char* name);

// The help page as a wxHtmlWindow, for a system with no browser engine (Windows without the WebView2 runtime). It
// follows the links in its pages itself and keeps its own history. Load takes a file path (UTF-8); Opened gives the
// file path of the page shown (UTF-8, at most `len` bytes with the 0; the full length is returned).
WXD_EXPORTED wxd_Window_t* wxd_HtmlPage_Create(wxd_Window_t* parent);
WXD_EXPORTED bool wxd_HtmlPage_Load(wxd_Window_t* page, const char* path);
WXD_EXPORTED bool wxd_HtmlPage_Back(wxd_Window_t* page);
WXD_EXPORTED bool wxd_HtmlPage_Forward(wxd_Window_t* page);
WXD_EXPORTED int wxd_HtmlPage_Opened(wxd_Window_t* page, char* buffer, int len);
WXD_EXPORTED void wxd_HtmlPage_Print(wxd_Window_t* page);
// The page read again (the help window's Refresh), and its text size, 0 (smallest) to 4 (largest), 2 the usual
// (the help window's Font button), the page read again in it.
WXD_EXPORTED void wxd_HtmlPage_Reload(wxd_Window_t* page);
WXD_EXPORTED void wxd_HtmlPage_SetZoom(wxd_Window_t* page, int level);

#endif // WXD_HELP_H
