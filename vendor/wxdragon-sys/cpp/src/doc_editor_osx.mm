// Added for BrailleCraft: the drawn document editing window's text for screen readers on macOS (VoiceOver).
//
// wxWidgets has no accessibility layer on macOS (wxUSE_ACCESSIBILITY is Windows only). The window's own view becomes
// an accessibility text area over the window's text for screen readers (each text row followed by a line feed, page
// break rows not in it, spec 27 section 6): its value, the selected range
// (the caret), lines, the string and screen frame of a range; it posts the value changed notification when the text
// changes and the selected text changed notification when the caret moves. VoiceOver moving the caret or selecting
// does it as a click would.
//
// The view's class is wxWidgets' own; the view is given a subclass of it, made at run time, that adds the
// accessibility methods. Their code is written as methods of a helper class (so the compiler gives each its types)
// and copied onto that subclass, where `self` is the view.

#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <cstring>
#include <wx/wxprec.h>
#include <wx/wx.h>
#include "doc_editor_internal.h"
#include "ui_text.h"

static char kEditorKey;

static DocEditor* EditorOf(id view)
{
    NSValue* v = objc_getAssociatedObject(view, &kEditorKey);
    return v ? static_cast<DocEditor*>([v pointerValue]) : nullptr;
}

static NSString* NS(const wxString& s)
{
    const wxScopedCharBuffer b = s.utf8_str();
    return [NSString stringWithUTF8String:b.data() ? b.data() : ""];
}

// A rectangle of the window (client coordinates) in screen coordinates as Cocoa counts them (from the bottom of the
// main screen).
static NSRect ScreenRect(DocEditor* e, const wxRect& r)
{
    const wxPoint p = e->ClientToScreen(r.GetPosition());
    const CGFloat height = [[[NSScreen screens] firstObject] frame].size.height;
    return NSMakeRect(p.x, height - p.y - r.height, r.width, r.height);
}

@interface BCDocEditorAccess : NSObject
@end

@implementation BCDocEditorAccess

- (BOOL)isAccessibilityElement
{
    return EditorOf(self) != nullptr;
}

- (NSAccessibilityRole)accessibilityRole
{
    return NSAccessibilityTextAreaRole;
}

- (NSString*)accessibilityLabel
{
    DocEditor* e = EditorOf(self);
    return e ? NS(e->GetName()) : @"";
}

- (NSString*)accessibilityHelp
{
    return NS(UiText("Type text here. Use Control-[ to enter codes or Control-< to start or end a style."));
}

- (id)accessibilityValue
{
    DocEditor* e = EditorOf(self);
    return e ? NS(e->AccessibleText(0, e->AccessibleLength())) : @"";
}

- (NSInteger)accessibilityNumberOfCharacters
{
    DocEditor* e = EditorOf(self);
    return e ? (NSInteger)e->AccessibleLength() : 0;
}

- (NSRange)accessibilitySelectedTextRange
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSMakeRange(0, 0);
    const int a = e->OffsetOf(e->AnchorRow(), e->AnchorCol());
    const int c = e->OffsetOf(e->CaretRow(), e->CaretCol());
    return NSMakeRange((NSUInteger)wxMin(a, c), (NSUInteger)abs(a - c));
}

- (void)setAccessibilitySelectedTextRange:(NSRange)range
{
    DocEditor* e = EditorOf(self);
    if (!e) return;
    int r1 = 0, c1 = 0, r2 = 0, c2 = 0;
    e->PlaceOf((int)range.location, &r1, &c1);
    e->PlaceOf((int)(range.location + range.length), &r2, &c2);
    e->Click(0, r1, c1);
    if (range.length > 0) {
        e->Click(1, r2, c2);
        e->Click(2, r2, c2);
    }
}

- (NSString*)accessibilitySelectedText
{
    DocEditor* e = EditorOf(self);
    if (!e) return @"";
    const int a = e->OffsetOf(e->AnchorRow(), e->AnchorCol());
    const int c = e->OffsetOf(e->CaretRow(), e->CaretCol());
    return NS(e->AccessibleText(wxMin(a, c), wxMax(a, c)));
}

- (NSRange)accessibilityVisibleCharacterRange
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSMakeRange(0, 0);
    const int top = e->GetTopRow();
    const int first = e->OffsetOf(top, 0);
    const int last = e->OffsetOf(top + e->GetVisibleRows(), 0);
    return NSMakeRange((NSUInteger)first, (NSUInteger)wxMax(last - first, 0));
}

- (NSInteger)accessibilityInsertionPointLineNumber
{
    DocEditor* e = EditorOf(self);
    return e ? e->LineOfOffset(e->OffsetOf(e->CaretRow(), e->CaretCol())) : 0;
}

- (NSInteger)accessibilityLineForIndex:(NSInteger)index
{
    DocEditor* e = EditorOf(self);
    return e ? e->LineOfOffset((int)index) : 0;
}

- (NSRange)accessibilityRangeForLine:(NSInteger)line
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSMakeRange(0, 0);
    const int n = e->AccessibleLength();
    const int row = e->RowOfLine((int)line);
    if (row >= e->RowCount()) return NSMakeRange((NSUInteger)n, 0);
    const int start = e->OffsetOf(row, 0);
    const int end = wxMin(start + e->RowLength(row) + 1, n);
    return NSMakeRange((NSUInteger)start, (NSUInteger)(end - start));
}

- (NSString*)accessibilityStringForRange:(NSRange)range
{
    DocEditor* e = EditorOf(self);
    return e ? NS(e->AccessibleText((int)range.location, (int)(range.location + range.length))) : @"";
}

- (NSRect)accessibilityFrameForRange:(NSRange)range
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSZeroRect;
    int r1 = 0, c1 = 0, r2 = 0, c2 = 0;
    e->PlaceOf((int)range.location, &r1, &c1);
    e->PlaceOf((int)(range.location + range.length), &r2, &c2);
    if (r2 != r1) c2 = e->RowLength(r1);
    return ScreenRect(e, e->RowRect(r1, c1, wxMax(c2, c1 + 1)));
}

// Where an input method puts its candidate window: by the caret. (wxWidgets answers an empty rectangle, which puts
// the window in the screen's corner.)
- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSZeroRect;
    if (actual) *actual = range;
    const NSRange sel = [(id)self accessibilitySelectedTextRange];
    int r = 0, c = 0;
    e->PlaceOf((int)(sel.location + sel.length), &r, &c);
    return ScreenRect(e, e->RowRect(r, c, c + 1));
}

// Text an input method is composing: kept by the window and drawn at the caret (wxWidgets keeps none, so nothing of
// it was seen until it was chosen). Its place among the document's characters is not given: the marked range counts
// from 0, as the composing text is all the input method is shown.
- (void)setMarkedText:(id)string selectedRange:(NSRange)selected replacementRange:(NSRange)replacement
{
    DocEditor* e = EditorOf(self);
    if (!e) return;
    NSString* s = [string isKindOfClass:[NSAttributedString class]] ? [(NSAttributedString*)string string] : (NSString*)string;
    e->ImeKeyTaken();
    e->ImeSet(wxString::FromUTF8([s UTF8String]));
}

// The composing text taken as typed.
- (void)unmarkText
{
    DocEditor* e = EditorOf(self);
    if (e) e->ImeEnd(true);
}

- (BOOL)hasMarkedText
{
    DocEditor* e = EditorOf(self);
    return e && !e->ImeText().empty();
}

- (NSRange)markedRange
{
    DocEditor* e = EditorOf(self);
    if (!e || e->ImeText().empty()) return NSMakeRange(NSNotFound, 0);
    return NSMakeRange(0, [NS(e->ImeText()) length]);
}

- (NSArray*)validAttributesForMarkedText
{
    return @[];
}

- (NSRange)accessibilityRangeForPosition:(NSPoint)point
{
    DocEditor* e = EditorOf(self);
    if (!e) return NSMakeRange(0, 0);
    const CGFloat height = [[[NSScreen screens] firstObject] frame].size.height;
    const wxPoint p = e->ScreenToClient(wxPoint((int)point.x, (int)(height - point.y)));
    int vx = 0, vy = 0;
    e->CalcUnscrolledPosition(p.x, p.y, &vx, &vy);
    const int row = wxClip(vy / wxMax(e->RowHeight(), 1), 0, wxMax(e->RowCount() - 1, 0));
    return NSMakeRange((NSUInteger)e->OffsetOf(row, e->ColumnAt(row, vx)), 1);
}

- (BOOL)isAccessibilityFocused
{
    DocEditor* e = EditorOf(self);
    return e && wxWindow::FindFocus() == e;
}

@end

static NSView* ViewOf(DocEditor* e)
{
    NSView* view = (NSView*)e->GetHandle();
    if ([view isKindOfClass:[NSScrollView class]]) view = [(NSScrollView*)view documentView];
    return view;
}

// The subclass answers -class and -superclass as its base class does. wxWidgets passes an event it does not handle
// on through [self superclass]; answered by the subclass itself that is wxWidgets' own class, whose handler would
// call itself without end. The answers are taken from the subclass itself, wherever it is in the object's class
// chain: the system can put a class of its own above it (key-value observing does), and counting from the object's
// class would then answer wxWidgets' class, which is the same endless call (a click moving focus off the editor).
static Class OwnSubclass(id self)
{
    for (Class c = object_getClass(self); c; c = class_getSuperclass(c)) {
        if (strncmp(class_getName(c), "BCDocEditor_", 12) == 0) return c;
    }
    return object_getClass(self);
}

// Text the input method hands over. When it ends a composing text, the key that did it (Return, a digit choosing
// a word, the letter after an accent) is the input method's, and the composing text goes; then wxWidgets' own
// method types the text.
static void InsertChosenText(id self, SEL cmd, id text, NSRange replacement)
{
    DocEditor* e = EditorOf(self);
    if (e && !e->ImeText().empty()) {
        e->ImeKeyTaken();
        e->ImeSet(wxString());
    }
    typedef void (*Fn)(id, SEL, id, NSRange);
    Fn base = (Fn)[class_getSuperclass(OwnSubclass(self)) instanceMethodForSelector:cmd];
    if (base) base(self, cmd, text, replacement);
}

static Class ClassAsBase(id self, SEL)
{
    return class_getSuperclass(OwnSubclass(self));
}

static Class SuperclassAsBase(id self, SEL)
{
    return class_getSuperclass(class_getSuperclass(OwnSubclass(self)));
}

// The subclass of `base` with the accessibility methods, made once per base class.
static Class SubclassOf(Class base)
{
    NSString* name = [NSString stringWithFormat:@"BCDocEditor_%s", class_getName(base)];
    Class c = NSClassFromString(name);
    if (c) return c;
    c = objc_allocateClassPair(base, [name UTF8String], 0);
    if (!c) return nil;
    const SEL selectors[] = {
        @selector(isAccessibilityElement),
        @selector(accessibilityRole),
        @selector(accessibilityLabel),
        @selector(accessibilityHelp),
        @selector(accessibilityValue),
        @selector(accessibilityNumberOfCharacters),
        @selector(accessibilitySelectedTextRange),
        @selector(setAccessibilitySelectedTextRange:),
        @selector(accessibilitySelectedText),
        @selector(accessibilityVisibleCharacterRange),
        @selector(accessibilityInsertionPointLineNumber),
        @selector(accessibilityLineForIndex:),
        @selector(accessibilityRangeForLine:),
        @selector(accessibilityStringForRange:),
        @selector(accessibilityFrameForRange:),
        @selector(accessibilityRangeForPosition:),
        @selector(isAccessibilityFocused),
        @selector(firstRectForCharacterRange:actualRange:),
        @selector(setMarkedText:selectedRange:replacementRange:),
        @selector(unmarkText),
        @selector(hasMarkedText),
        @selector(markedRange),
        @selector(validAttributesForMarkedText),
    };
    for (SEL s : selectors) {
        Method m = class_getInstanceMethod([BCDocEditorAccess class], s);
        if (m) class_addMethod(c, s, method_getImplementation(m), method_getTypeEncoding(m));
    }
    if (Method m = class_getInstanceMethod(base, @selector(insertText:replacementRange:))) {
        class_addMethod(c, @selector(insertText:replacementRange:), (IMP)InsertChosenText, method_getTypeEncoding(m));
    }
    class_addMethod(c, @selector(class), (IMP)ClassAsBase, "#@:");
    class_addMethod(c, @selector(superclass), (IMP)SuperclassAsBase, "#@:");
    objc_registerClassPair(c);
    return c;
}

static BOOL TakesNoKeyboard(id, SEL)
{
    return NO;
}

// From macOS 14 wxWidgets lays a clip view of its own over a scrolled window's view. A click lands on it, and the
// system then gave it the keyboard: VoiceOver and input methods were talking to a view that is not the text area
// (no composing text, the candidate window in the screen's corner). Each clip view directly inside the editor's
// view is given a subclass that refuses the keyboard, so it stays with the editor's own view, which the click's
// handler (DocEditor::OnMouse) gives it.
static void KeepKeyboardOffClipViews(NSView* view)
{
    for (NSView* sub in [view subviews]) {
        if (![sub isKindOfClass:[NSClipView class]]) continue;
        Class base = object_getClass(sub);
        if (strncmp(class_getName(base), "BCDocEditor_", 12) == 0) continue;
        NSString* name = [NSString stringWithFormat:@"BCDocEditor_%s", class_getName(base)];
        Class c = NSClassFromString(name);
        if (!c) {
            c = objc_allocateClassPair(base, [name UTF8String], 0);
            if (!c) continue;
            class_addMethod(c, @selector(acceptsFirstResponder), (IMP)TakesNoKeyboard, "c@:");
            class_addMethod(c, @selector(class), (IMP)ClassAsBase, "#@:");
            class_addMethod(c, @selector(superclass), (IMP)SuperclassAsBase, "#@:");
            objc_registerClassPair(c);
        }
        object_setClass(sub, c);
        if ([[sub window] firstResponder] == sub) [[sub window] makeFirstResponder:view];
    }
}

void DocEditor::AccessibleInit()
{
    NSView* view = ViewOf(this);
    if (!view) return;
    objc_setAssociatedObject(view, &kEditorKey, [NSValue valueWithPointer:this], OBJC_ASSOCIATION_RETAIN);
    if (Class c = SubclassOf(object_getClass(view))) object_setClass(view, c);
    KeepKeyboardOffClipViews(view);
    m_accessible = (__bridge void*)view;
}

void DocEditor::AccessibleDone()
{
    if (m_accessible) {
        NSView* view = (__bridge NSView*)m_accessible;
        objc_setAssociatedObject(view, &kEditorKey, nil, OBJC_ASSOCIATION_RETAIN);
    }
    m_accessible = nullptr;
}

// The time of the key down event being handled, -1 when it is not one.
static double KeyTimeNow()
{
    NSEvent* event = [NSApp currentEvent];
    return event && [event type] == NSEventTypeKeyDown ? [event timestamp] : -1;
}

void DocEditor::ImeSet(const wxString& text)
{
    if (text == m_composing) return;
    m_composing = text;
    Refresh();
}

void DocEditor::ImeKeyTaken()
{
    m_imeKeyTime = KeyTimeNow();
}

bool DocEditor::ImeTookKey() const
{
    const double now = KeyTimeNow();
    return now >= 0 && now == m_imeKeyTime;
}

void DocEditor::ImeEnd(bool keep)
{
    if (m_composing.empty()) return;
    const wxString text = m_composing;
    m_composing.clear();
    if (m_accessible) [[(__bridge NSView*)m_accessible inputContext] discardMarkedText];
    Refresh();
    if (keep) TypeText(text);
}

void DocEditor::AccessibleTextChanged(int, const wxString&, const wxString&)
{
    if (m_accessible) NSAccessibilityPostNotification((__bridge id)m_accessible, NSAccessibilityValueChangedNotification);
}

void DocEditor::AccessibleCaretMoved()
{
    if (m_accessible) {
        NSAccessibilityPostNotification((__bridge id)m_accessible, NSAccessibilitySelectedTextChangedNotification);
    }
}

void DocEditor::AccessibleNameChanged()
{
    if (m_accessible) NSAccessibilityPostNotification((__bridge id)m_accessible, NSAccessibilityTitleChangedNotification);
}
