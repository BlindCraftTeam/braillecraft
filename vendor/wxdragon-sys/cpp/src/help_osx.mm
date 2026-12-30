// Added for BrailleCraft: F1 on a highlighted menu item on macOS (help.cpp, wxd_Window_OnHelp). The menus take the
// keys while they are open, so a local key monitor watches for F1 while the frame says a menu is open, ends the
// menu tracking and hands the key to help.cpp.
// INFERENCE: a local monitor sees key-down events during menu tracking; settle by pressing F1 on a highlighted
// item on a Mac (not compiled or run on the build machine, which has no macOS).
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#include <map>

static std::map<void*, id> monitors;

void wxd_osx_watch_menu_f1(const int* open, void (*f1)(void*), void* watch) {
    auto it = monitors.find(watch);
    if (it != monitors.end()) {
        [NSEvent removeMonitor:it->second];
        monitors.erase(it);
    }
    if (!open || !f1) return;
    const NSEventModifierFlags mods = NSEventModifierFlagCommand | NSEventModifierFlagControl |
        NSEventModifierFlagOption | NSEventModifierFlagShift;
    id m = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent*(NSEvent* e) {
        if (*open <= 0 || e.keyCode != kVK_F1 || (e.modifierFlags & mods)) return e;
        // The item is taken first: ending the tracking unhighlights it.
        f1(watch);
        [[NSApp mainMenu] cancelTracking];
        return nil;
    }];
    monitors[watch] = m;
}

// The window is shown at the level of the modal dialog while one is open, else under it, and whole on its screen.
void wxd_osx_over_modal(void* window) {
    NSWindow* w = (__bridge NSWindow*)window;
    [w setLevel:[NSApp modalWindow] ? [[NSApp modalWindow] level] : NSNormalWindowLevel];
    NSScreen* screen = [w screen] ?: [NSScreen mainScreen];
    const NSRect room = [screen visibleFrame];
    NSRect f = [w frame];
    f.size.width = MIN(f.size.width, room.size.width);
    f.size.height = MIN(f.size.height, room.size.height);
    f.origin.x = MAX(room.origin.x, MIN(f.origin.x, NSMaxX(room) - f.size.width));
    f.origin.y = MAX(room.origin.y, MIN(f.origin.y, NSMaxY(room) - f.size.height));
    if (!NSEqualRects(f, [w frame])) [w setFrame:f display:YES];
}

bool wxd_osx_voiceover_running() {
    return [[NSWorkspace sharedWorkspace] isVoiceOverEnabled];
}
