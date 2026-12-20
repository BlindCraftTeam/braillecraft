//! Keys from the hardware braille keyboard (spec B31.4) where the system's input simulation cannot send them.
//!
//! wxUIActionSimulator sends keys through XTest on Linux, which a Wayland session does not have, and through
//! CGEvent on macOS, which needs the accessibility permission. On Wayland the key is made as a GDK key event and
//! handed to GTK's own event dispatch for the active window, which delivers it to the focused control as a typed
//! key would be (BrailleCraft's addition; the original's keyboard runs on Windows only). On macOS the permission is
//! asked for, with the system's prompt, when the keyboard connects.

/// A key as GDK names it (gdk/gdkkeysyms.h), with the modifier state: `alt` for Alt+F.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyval {
    pub keyval: u32,
    pub alt: bool,
}

/// The GDK key of one of the keyboard's fixed keys.
pub fn keyval(k: bc_core::cosmo::Key) -> Keyval {
    use bc_core::cosmo::Key;
    let keyval = match k {
        Key::Up => 0xff52,
        Key::Left => 0xff51,
        Key::Down => 0xff54,
        Key::Right => 0xff53,
        Key::Tab => 0xff09,
        Key::Escape => 0xff1b,
        Key::Back => 0xff08,
        Key::Enter => 0xff0d,
    };
    Keyval { keyval, alt: false }
}

/// Alt+F (the File menu).
pub const ALT_F: Keyval = Keyval { keyval: 0x66, alt: true };

/// The GDK key of a character: Latin-1 keyvals are the code itself, others are 0x01000000 + the code
/// (gdk_unicode_to_keyval's rule).
pub fn char_keyval(c: char) -> Keyval {
    let u = c as u32;
    let keyval = if (0x20..=0x7e).contains(&u) || (0xa0..=0xff).contains(&u) { u } else { 0x0100_0000 | u };
    Keyval { keyval, alt: false }
}

/// Sends `k` to the active window when the session is Wayland. False when it is not (the caller then uses the
/// input simulation) or when no window of BrailleCraft is active.
pub fn send(k: Keyval) -> bool {
    imp::send(k)
}

/// macOS: whether BrailleCraft may send keys, asking with the system's prompt when not (once a run is enough: the
/// system remembers the answer). Elsewhere true.
pub fn ask_trust() -> bool {
    imp::ask_trust()
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::Keyval;
    use std::ffi::{c_char, c_void, CStr};

    #[repr(C)]
    struct GList {
        data: *mut c_void,
        next: *mut GList,
        prev: *mut GList,
    }

    // GdkEventKey's fields up to the group (the bit field after it stays as gdk_event_new zeroes it).
    #[repr(C)]
    struct GdkEventKey {
        kind: i32,
        window: *mut c_void,
        send_event: i8,
        time: u32,
        state: u32,
        keyval: u32,
        length: i32,
        string: *mut c_char,
        hardware_keycode: u16,
        group: u8,
    }

    #[repr(C)]
    struct GdkKeymapKey {
        keycode: u32,
        group: i32,
        level: i32,
    }

    const GDK_KEY_PRESS: i32 = 8;
    const GDK_KEY_RELEASE: i32 = 9;
    const GDK_MOD1_MASK: u32 = 1 << 3;

    #[link(name = "gdk-3")]
    extern "C" {
        fn gdk_display_get_default() -> *mut c_void;
        fn gdk_display_get_default_seat(display: *mut c_void) -> *mut c_void;
        fn gdk_seat_get_keyboard(seat: *mut c_void) -> *mut c_void;
        fn gdk_event_new(kind: i32) -> *mut GdkEventKey;
        fn gdk_event_set_device(event: *mut GdkEventKey, device: *mut c_void);
        fn gdk_event_free(event: *mut GdkEventKey);
        fn gdk_keymap_get_for_display(display: *mut c_void) -> *mut c_void;
        fn gdk_keymap_get_entries_for_keyval(keymap: *mut c_void, keyval: u32, keys: *mut *mut GdkKeymapKey, n: *mut i32) -> i32;
    }

    #[link(name = "gtk-3")]
    extern "C" {
        fn gtk_window_list_toplevels() -> *mut GList;
        fn gtk_window_is_active(window: *mut c_void) -> i32;
        fn gtk_widget_get_window(widget: *mut c_void) -> *mut c_void;
        fn gtk_main_do_event(event: *mut GdkEventKey);
    }

    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_type_name_from_instance(instance: *mut c_void) -> *const c_char;
        fn g_object_ref(object: *mut c_void) -> *mut c_void;
    }

    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_list_free(list: *mut GList);
        fn g_free(p: *mut c_void);
    }

    fn wayland(display: *mut c_void) -> bool {
        // The display's class is GdkWaylandDisplay under Wayland (GdkX11Display under X11).
        !display.is_null() && unsafe { CStr::from_ptr(g_type_name_from_instance(display)) }.to_bytes() == b"GdkWaylandDisplay"
    }

    /// The GdkWindow of the active top-level window, or null.
    unsafe fn active_window() -> *mut c_void {
        let list = gtk_window_list_toplevels();
        let mut found = std::ptr::null_mut();
        let mut l = list;
        while !l.is_null() {
            if gtk_window_is_active((*l).data) != 0 {
                found = gtk_widget_get_window((*l).data);
                break;
            }
            l = (*l).next;
        }
        g_list_free(list);
        found
    }

    pub fn send(k: Keyval) -> bool {
        unsafe {
            let display = gdk_display_get_default();
            if !wayland(display) {
                return false;
            }
            send_to_active(display, k)
        }
    }

    /// The press and release of `k`, given to GTK for the active window as the system would give them.
    pub(super) unsafe fn send_to_active(display: *mut c_void, k: Keyval) -> bool {
        let window = active_window();
        if window.is_null() {
            return false;
        }
        let mut keycode = 0u16;
        let (mut keys, mut n) = (std::ptr::null_mut::<GdkKeymapKey>(), 0i32);
        if gdk_keymap_get_entries_for_keyval(gdk_keymap_get_for_display(display), k.keyval, &mut keys, &mut n) != 0 && n > 0 {
            keycode = (*keys).keycode as u16;
        }
        if !keys.is_null() {
            g_free(keys.cast());
        }
        let keyboard = gdk_seat_get_keyboard(gdk_display_get_default_seat(display));
        for kind in [GDK_KEY_PRESS, GDK_KEY_RELEASE] {
            let e = gdk_event_new(kind);
            (*e).window = g_object_ref(window);
            (*e).send_event = 1;
            (*e).state = if k.alt { GDK_MOD1_MASK } else { 0 };
            (*e).keyval = k.keyval;
            (*e).hardware_keycode = keycode;
            if !keyboard.is_null() {
                gdk_event_set_device(e, keyboard);
            }
            gtk_main_do_event(e);
            gdk_event_free(e);
        }
        true
    }

    pub fn ask_trust() -> bool {
        true
    }
}

#[cfg(target_os = "macos")]
mod imp {
    // shortcut: not compiled on this build machine (Linux only); the CI macOS job compiles it.
    use super::Keyval;
    use std::ffi::c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFDictionaryCreate(allocator: *const c_void, keys: *const *const c_void, values: *const *const c_void, n: isize, kcb: *const c_void, vcb: *const c_void) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    pub fn send(_k: Keyval) -> bool {
        false
    }

    /// AXIsProcessTrustedWithOptions with kAXTrustedCheckOptionPrompt true: the system shows its prompt that leads
    /// to Privacy & Security > Accessibility when BrailleCraft is not yet allowed.
    pub fn ask_trust() -> bool {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt];
            let values = [kCFBooleanTrue];
            let options = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks),
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks),
            );
            let trusted = AXIsProcessTrustedWithOptions(options) != 0;
            CFRelease(options);
            trusted
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::Keyval;

    pub fn send(_k: Keyval) -> bool {
        false
    }

    pub fn ask_trust() -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braille_keyboard_keyvals() {
        use bc_core::cosmo::Key;
        assert_eq!(keyval(Key::Enter).keyval, 0xff0d);
        assert_eq!(keyval(Key::Back).keyval, 0xff08);
        assert_eq!(char_keyval('a'), Keyval { keyval: 0x61, alt: false });
        assert_eq!(char_keyval('é').keyval, 0xe9);
        assert_eq!(char_keyval('\u{2019}').keyval, 0x0100_2019);
        assert!(ALT_F.alt);
    }
}
