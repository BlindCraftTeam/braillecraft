//! Screen reader support settings and accessible names.
//!
//! The editing area is the system's own multi-line text control, so every screen reader reads it through the
//! system text interfaces. Global, Internationalization keeps the Support UI Automation choice. On Linux
//! wxWidgets passes no accessible names to the accessibility interface, so a control is named through its GTK widget;
//! on Windows and macOS its accessibility label does that.

use wxdragon::prelude::*;

#[derive(Clone, Debug)]
pub struct ReaderSettings {
    /// Global, Internationalization: Support UI Automation.
    pub uia: bool,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        ReaderSettings { uia: true }
    }
}

/// Gives a control its accessible name (see the module note).
pub fn set_name(control: &impl WxWidget, name: &str) {
    control.set_accessibility_label(name);
    #[cfg(all(unix, not(target_os = "macos")))]
    imp::set_name(control.get_handle(), name);
}

/// Gives a file or date field the text of its label as its name.
pub fn set_picker_name(field: &impl WxWidget, name: &str) {
    if let Ok(name) = std::ffi::CString::new(name) {
        unsafe { wxdragon_sys::wxd_Picker_SetName(field.handle_ptr(), name.as_ptr()) };
    }
}

/// Linux: a dialog's control and the title of the group box around it, or none. Windows' screen readers find the box by
/// its place in the dialog; GTK's boxes hold no controls here, so Orca read "Lower Right" and not of which numbers. The
/// title is the control's description when the focus comes from outside the box, as readers say a group's name.
pub fn set_group(control: &impl WxWidget, group: Option<&str>) {
    #[cfg(all(unix, not(target_os = "macos")))]
    imp::set_group(control.get_handle(), group);
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let _ = (control, group);
}

/// Linux: a button's own text without GTK's stock label, whose letter takes an Alt key from the dialog.
pub fn plain_button(button: &impl WxWidget, text: &str) {
    #[cfg(all(unix, not(target_os = "macos")))]
    imp::plain_button(button.get_handle(), text);
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let _ = (button, text);
}

/// Linux, once GTK has started: every message box, wxWidgets' own too, gets its text as its accessible description.
/// GTK makes that text focusable, and Orca leaves focusable text out of what it says when a box opens, so it said the
/// title and the button only.
pub fn describe_message_boxes() {
    #[cfg(all(unix, not(target_os = "macos")))]
    imp::describe_message_boxes();
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::ffi::{c_char, c_void, CStr, CString};

    #[link(name = "gtk-3")]
    extern "C" {
        fn gtk_widget_get_accessible(widget: *mut c_void) -> *mut c_void;
        fn gtk_bin_get_type() -> usize;
        fn gtk_bin_get_child(bin: *mut c_void) -> *mut c_void;
        fn gtk_widget_get_type() -> usize;
        fn gtk_message_dialog_get_type() -> usize;
        fn gtk_button_get_type() -> usize;
        fn gtk_combo_box_get_type() -> usize;
        fn gtk_container_get_type() -> usize;
        fn gtk_container_forall(container: *mut c_void, each: unsafe extern "C" fn(*mut c_void, *mut c_void), data: *mut c_void);
        fn gtk_widget_get_ancestor(widget: *mut c_void, kind: usize) -> *mut c_void;
        fn gtk_widget_get_can_focus(widget: *mut c_void) -> i32;
        fn gtk_button_set_use_stock(button: *mut c_void, stock: i32);
        fn gtk_button_set_use_underline(button: *mut c_void, underline: i32);
        fn gtk_button_set_label(button: *mut c_void, label: *const c_char);
    }

    #[link(name = "atk-1.0")]
    extern "C" {
        fn atk_object_set_name(accessible: *mut c_void, name: *const c_char);
        fn atk_object_set_description(accessible: *mut c_void, description: *const c_char);
    }

    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_type_check_instance_is_a(instance: *mut c_void, itype: usize) -> i32;
        fn g_type_class_ref(itype: usize) -> *mut c_void;
        fn g_signal_lookup(name: *const c_char, itype: usize) -> u32;
        fn g_signal_add_emission_hook(signal: u32, detail: u32, hook: Hook, data: *mut c_void, destroy: *mut c_void) -> usize;
        fn g_value_get_object(value: *const c_void) -> *mut c_void;
        fn g_object_get(object: *mut c_void, first: *const c_char, ...);
        fn g_signal_connect_data(object: *mut c_void, signal: *const c_char, handler: EventHandler, data: *mut c_void, destroy: Option<Destroy>, flags: u32) -> usize;
    }

    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_free(memory: *mut c_void);
    }

    #[link(name = "gdk-3")]
    extern "C" {
        fn gdk_event_get_event_type(event: *const c_void) -> i32;
    }

    type EventHandler = unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) -> i32;
    type Destroy = unsafe extern "C" fn(*mut c_void, *mut c_void);
    /// GDK_FOCUS_CHANGE.
    const FOCUS_CHANGE: i32 = 12;
    /// GdkEventFocus, as far as it is read here.
    #[repr(C)]
    struct FocusEvent {
        kind: i32,
        window: *mut c_void,
        send_event: i8,
        got: i16,
    }

    thread_local! {
        /// The title of the box the focus is in, or was last.
        static GROUP: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }

    /// "event" comes to a widget before the focus's own signals, from which GTK tells the screen reader.
    unsafe extern "C" fn focus_in_group(widget: *mut c_void, event: *const c_void, title: *mut c_void) -> i32 {
        if gdk_event_get_event_type(event) == FOCUS_CHANGE && (*event.cast::<FocusEvent>()).got != 0 {
            let title = &*title.cast::<CString>();
            let same = GROUP.with_borrow_mut(|g| {
                let new = title.to_string_lossy();
                let same = *g == new;
                *g = new.into_owned();
                same
            });
            // A drop-down's inner button has the focus, but the readers speak of the drop-down.
            let combo = gtk_widget_get_ancestor(widget, gtk_combo_box_get_type());
            let accessible = gtk_widget_get_accessible(if combo.is_null() { widget } else { combo });
            if !accessible.is_null() {
                atk_object_set_description(accessible, if same { c"".as_ptr() } else { title.as_ptr() });
            }
        }
        0
    }

    unsafe extern "C" fn free_title(title: *mut c_void, _closure: *mut c_void) {
        drop(Box::from_raw(title.cast::<CString>()));
    }

    /// The widget itself and what it holds, where that takes the focus (a scrolled list, a text field with more lines).
    unsafe fn with_inner(widget: *mut c_void) -> Vec<*mut c_void> {
        let mut out = vec![widget];
        if g_type_check_instance_is_a(widget, gtk_bin_get_type()) != 0 {
            out.extend(Some(gtk_bin_get_child(widget)).filter(|c| !c.is_null()));
        }
        out
    }

    /// The widgets in `widget`, itself included, that take the focus.
    unsafe extern "C" fn focus_takers(widget: *mut c_void, out: *mut c_void) {
        if gtk_widget_get_can_focus(widget) != 0 {
            (*out.cast::<Vec<*mut c_void>>()).push(widget);
        }
        if g_type_check_instance_is_a(widget, gtk_container_get_type()) != 0 {
            gtk_container_forall(widget, focus_takers, out);
        }
    }

    pub fn set_group(widget: *mut c_void, group: Option<&str>) {
        if widget.is_null() {
            return;
        }
        GROUP.with_borrow_mut(String::clear);
        let mut takers = Vec::new();
        unsafe { focus_takers(widget, (&raw mut takers).cast()) };
        for w in takers {
            let title = Box::into_raw(Box::new(CString::new(group.unwrap_or_default()).unwrap_or_default()));
            unsafe { g_signal_connect_data(w, c"event".as_ptr(), focus_in_group, title.cast(), Some(free_title), 0) };
        }
    }

    pub fn plain_button(widget: *mut c_void, text: &str) {
        let Ok(text) = CString::new(text) else { return };
        unsafe {
            if !widget.is_null() && g_type_check_instance_is_a(widget, gtk_button_get_type()) != 0 {
                gtk_button_set_use_stock(widget, 0);
                gtk_button_set_use_underline(widget, 0);
                gtk_button_set_label(widget, text.as_ptr());
            }
        }
    }

    type Hook = unsafe extern "C" fn(*mut c_void, u32, *const c_void, *mut c_void) -> i32;

    /// "show" was sent to a widget, the first of the values: a message box takes its text as its description. The hook
    /// stays for the next one.
    unsafe extern "C" fn shown(_hint: *mut c_void, count: u32, values: *const c_void, _data: *mut c_void) -> i32 {
        let widget = if count > 0 { g_value_get_object(values) } else { std::ptr::null_mut() };
        if !widget.is_null() && g_type_check_instance_is_a(widget, gtk_message_dialog_get_type()) != 0 {
            let mut parts = Vec::new();
            for property in [c"text", c"secondary-text"] {
                let mut text: *mut c_char = std::ptr::null_mut();
                g_object_get(widget, property.as_ptr(), &mut text as *mut *mut c_char, std::ptr::null::<c_char>());
                if !text.is_null() {
                    parts.push(CStr::from_ptr(text).to_string_lossy().into_owned());
                    g_free(text.cast());
                }
            }
            parts.retain(|p| !p.trim().is_empty());
            let accessible = gtk_widget_get_accessible(widget);
            if let (false, Ok(text)) = (accessible.is_null(), CString::new(parts.join("\n"))) {
                atk_object_set_description(accessible, text.as_ptr());
            }
        }
        1
    }

    pub fn describe_message_boxes() {
        unsafe {
            // The signal exists once the widget class does.
            g_type_class_ref(gtk_widget_get_type());
            let signal = g_signal_lookup(c"show".as_ptr(), gtk_widget_get_type());
            if signal != 0 {
                g_signal_add_emission_hook(signal, 0, shown, std::ptr::null_mut(), std::ptr::null_mut());
            }
        }
    }

    /// Names the widget and, for a container such as the scrolled window around a multi-line text view, the widget
    /// inside it, which is the one that takes the focus.
    pub fn set_name(widget: *mut c_void, name: &str) {
        if widget.is_null() {
            return;
        }
        let Ok(c_name) = CString::new(name) else { return };
        unsafe {
            for w in with_inner(widget) {
                let accessible = gtk_widget_get_accessible(w);
                if !accessible.is_null() {
                    atk_object_set_name(accessible, c_name.as_ptr());
                }
            }
        }
    }
}
