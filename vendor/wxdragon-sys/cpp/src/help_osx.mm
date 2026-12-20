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

bool wxd_osx_voiceover_running() {
    return [[NSWorkspace sharedWorkspace] isVoiceOverEnabled];
}
