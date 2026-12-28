#import <AppKit/AppKit.h>
#include "../include/wxdragon.h"
#include <wx/textctrl.h>
#include <wx/toplevel.h>

void
wxd_Window_SetAccessibilityLabel(wxd_Window_t* window, const char* label)
{
    if (!window || !label) return;
    wxWindow* wx_window = reinterpret_cast<wxWindow*>(window);
    NSView* view = wx_window->GetHandle();
    if (view) {
        [view setAccessibilityLabel:[NSString stringWithUTF8String:label]];
    }
}

void
wxd_Window_SetAccessibilityHelp(wxd_Window_t* window, const char* help)
{
    if (!window || !help) return;
    wxWindow* wx_window = reinterpret_cast<wxWindow*>(window);
    NSView* view = wx_window->GetHandle();
    if (view) {
        [view setAccessibilityHelp:[NSString stringWithUTF8String:help]];
    }
}

void
wxd_Window_SetAccessibilityValue(wxd_Window_t* window, const char* value)
{
    if (!window || !value) return;
    wxWindow* wx_window = reinterpret_cast<wxWindow*>(window);
    NSView* view = wx_window->GetHandle();
    if (view) {
        [view setAccessibilityValue:[NSString stringWithUTF8String:value]];
    }
}

void
wxd_App_ActivateMac(void)
{
    [[NSRunningApplication currentApplication]
        activateWithOptions:NSApplicationActivateIgnoringOtherApps];
}

// The view wxd_Window_TakeFocusMac last gave the keyboard to, and the view F7 goes back to from it.
static __weak NSView* s_taken = nil;
static __weak NSView* s_back = nil;

void
wxd_Window_TakeFocusMac(wxd_Window_t* window, wxd_Window_t* back)
{
    if (!window) return;
    NSView* view = reinterpret_cast<wxWindow*>(window)->GetHandle();
    if (!view || ![view window]) return;
    s_taken = view;
    s_back = back ? reinterpret_cast<wxWindow*>(back)->GetHandle() : nil;
    static id monitor = nil;
    if (!monitor) {
        monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent*(NSEvent* e) {
            const NSEventModifierFlags held = NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagShift;
            if ([e keyCode] != 98 || ([e modifierFlags] & held)) return e; // 98 is F7
            NSView* taken = s_taken;
            NSView* to = s_back;
            if (!taken || !to || [e window] != [taken window]) return e;
            NSResponder* first = [[taken window] firstResponder];
            // A text field edits through the window's field editor, whose delegate is the field.
            BOOL here = first == taken || ([first isKindOfClass:[NSText class]] && (id)[(NSText*)first delegate] == taken);
            if (!here) return e;
            [[taken window] makeFirstResponder:to];
            NSAccessibilityPostNotification(to, NSAccessibilityFocusedUIElementChangedNotification);
            return nil;
        }];
    }
    [[view window] makeFirstResponder:view];
    // VoiceOver is told, so it speaks the field the keyboard came to.
    NSAccessibilityPostNotification(view, NSAccessibilityFocusedUIElementChangedNotification);
}

void
wxd_TextCtrl_DisableAllSmartSubstitutions(wxd_TextCtrl_t* textCtrl)
{
    if (!textCtrl) return;
    wxTextCtrl* wx_ctrl = reinterpret_cast<wxTextCtrl*>(textCtrl);
    wx_ctrl->OSXDisableAllSmartSubstitutions();
}

void
wxd_TextCtrl_SetPasswordModeMac(wxd_TextCtrl_t* textCtrl, bool enabled)
{
    if (!textCtrl) return;
    wxTextCtrl* wx_ctrl = reinterpret_cast<wxTextCtrl*>(textCtrl);
    NSTextField* field = static_cast<NSTextField*>(wx_ctrl->GetHandle());
    if (!field || wx_ctrl->IsMultiLine()) return;

    NSString* value = [field stringValue];
    long selectionFrom = 0;
    long selectionTo = 0;
    wx_ctrl->GetSelection(&selectionFrom, &selectionTo);
    NSTextFieldCell* oldCell = [field cell];
    BOOL hadFocus = (field.window.firstResponder == field);
    BOOL editable = [field isEditable];
    BOOL selectable = [field isSelectable];
    [field abortEditing];
    NSTextFieldCell* newCell = enabled
        ? [[NSSecureTextFieldCell alloc] initTextCell:value]
        : [[NSTextFieldCell alloc] initTextCell:value];

    [newCell setAlignment:[oldCell alignment]];
    [newCell setFont:[oldCell font]];
    [newCell setTextColor:[oldCell textColor]];
    [newCell setBackgroundColor:[oldCell backgroundColor]];
    [newCell setDrawsBackground:[oldCell drawsBackground]];
    [newCell setBezelStyle:[oldCell bezelStyle]];
    [newCell setEditable:[oldCell isEditable]];
    [newCell setSelectable:[oldCell isSelectable]];
    if (enabled) {
        [(NSSecureTextFieldCell*)newCell setEchosBullets:YES];
    }
    [field setCell:newCell];
    [field setEditable:editable];
    [field setSelectable:selectable];
    [field setStringValue:value];
    wx_ctrl->SetSelection(selectionFrom, selectionTo);
    if (hadFocus) {
        [field.window makeFirstResponder:field];
    }
}

void
wxd_Window_SetRepresentedFilename(wxd_Window_t* window, const char* path)
{
    if (!window || !path) return;
    wxWindow* wx_window = reinterpret_cast<wxWindow*>(window);
    wxTopLevelWindow* tlw = wxDynamicCast(wx_window, wxTopLevelWindow);
    if (tlw) {
        tlw->SetRepresentedFilename(wxString::FromUTF8(path));
    }
}
