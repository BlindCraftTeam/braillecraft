// Added for BrailleCraft: F1 on a highlighted menu item on macOS (help.cpp, wxd_Window_OnHelp). The menus take the
// keys while they are open, so a local key monitor watches for F1 while the menu bar is being tracked, ends the
// tracking and hands the key to help.cpp. AppKit's own notifications say when that is: wxWidgets' menu-open event also
// comes when AppKit or VoiceOver only looks through a menu, with no close event after it.
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#include <map>

static std::map<void*, id> monitors;
// The tracking of the menu bar under way, numbered from 1, or 0.
static unsigned tracking = 0;

unsigned wxd_osx_menu_tracking() {
    return tracking;
}

static void follow_tracking() {
    static unsigned last = 0;
    static bool following = false;
    if (following) return;
    following = true;
    NSNotificationCenter* center = [NSNotificationCenter defaultCenter];
    [center addObserverForName:NSMenuDidBeginTrackingNotification object:nil queue:nil usingBlock:^(NSNotification* n) {
        if (n.object == [NSApp mainMenu]) tracking = ++last;
    }];
    [center addObserverForName:NSMenuDidEndTrackingNotification object:nil queue:nil usingBlock:^(NSNotification* n) {
        if (n.object == [NSApp mainMenu]) tracking = 0;
    }];
}

double wxd_osx_now() {
    return [[NSProcessInfo processInfo] systemUptime];
}

void wxd_osx_watch_menu_f1(bool (*f1)(void*, double), void* watch) {
    auto it = monitors.find(watch);
    if (it != monitors.end()) {
        [NSEvent removeMonitor:it->second];
        monitors.erase(it);
    }
    if (!f1) return;
    follow_tracking();
    const NSEventModifierFlags mods = NSEventModifierFlagCommand | NSEventModifierFlagControl |
        NSEventModifierFlagOption | NSEventModifierFlagShift;
    id m = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent*(NSEvent* e) {
        // The item is taken first: ending the tracking unhighlights it.
        if (!tracking || e.keyCode != kVK_F1 || (e.modifierFlags & mods) || !f1(watch, e.timestamp)) return e;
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
