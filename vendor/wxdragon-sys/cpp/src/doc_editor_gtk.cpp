// Added for BrailleCraft: the drawn document editing window's text for screen readers on Linux (ATK, read by Orca
// through AT-SPI).
//
// wxWidgets has no accessibility layer on GTK (wxUSE_ACCESSIBILITY is Windows only). The window's GTK widget gets an
// accessible object of our own: a GtkWidgetAccessible that also has the ATK text interface, over the window's text
// for screen readers (each text row followed by a line feed, page break rows not in it, spec 27 section 6). It tells screen readers when the text changes (only the stretch that
// changed), when the caret moves and when the selection changes. A screen reader that moves the caret or selects
// through the interface does so as a click would.
//
// The widget's class is the one every wxWidgets window shares (wxPizza); its get_accessible is replaced once by one
// that gives the editing window its own object and every other window the one it had.

#if defined(__WXGTK__)

#include <wx/wxprec.h>
#include <wx/wx.h>
#include <gtk/gtk.h>
#include <gtk/gtk-a11y.h>
#include <atk/atk.h>
#include <cstring>
#include "doc_editor_internal.h"
#include "ui_text.h"

namespace {

const char* const kEditorKey = "bc-doc-editor";
const char* const kAccessibleKey = "bc-doc-editor-accessible";

struct BcEditorAccessible {
    GtkWidgetAccessible parent;
};

struct BcEditorAccessibleClass {
    GtkWidgetAccessibleClass parent_class;
};

void bc_text_init(AtkTextIface* iface);

G_DEFINE_TYPE_WITH_CODE(BcEditorAccessible, bc_editor_accessible, GTK_TYPE_WIDGET_ACCESSIBLE,
                        G_IMPLEMENT_INTERFACE(ATK_TYPE_TEXT, bc_text_init))

DocEditor* EditorOf(gpointer accessible)
{
    GtkWidget* w = gtk_accessible_get_widget(GTK_ACCESSIBLE(accessible));
    return w ? static_cast<DocEditor*>(g_object_get_data(G_OBJECT(w), kEditorKey)) : nullptr;
}

AtkStateSet* bc_ref_state_set(AtkObject* obj)
{
    AtkStateSet* set = ATK_OBJECT_CLASS(bc_editor_accessible_parent_class)->ref_state_set(obj);
    if (EditorOf(obj)) {
        atk_state_set_add_state(set, ATK_STATE_EDITABLE);
        atk_state_set_add_state(set, ATK_STATE_MULTI_LINE);
        atk_state_set_add_state(set, ATK_STATE_FOCUSABLE);
    }
    return set;
}

void bc_initialize(AtkObject* obj, gpointer data)
{
    ATK_OBJECT_CLASS(bc_editor_accessible_parent_class)->initialize(obj, data);
    obj->role = ATK_ROLE_TEXT;
}

void bc_editor_accessible_class_init(BcEditorAccessibleClass* klass)
{
    AtkObjectClass* atk = ATK_OBJECT_CLASS(klass);
    atk->ref_state_set = bc_ref_state_set;
    atk->initialize = bc_initialize;
}

void bc_editor_accessible_init(BcEditorAccessible*) {}

gchar* Utf8(const wxString& s)
{
    const wxScopedCharBuffer b = s.utf8_str();
    return g_strdup(b.data() ? b.data() : "");
}

// ---- AtkText ----

gchar* bc_get_text(AtkText* t, gint start, gint end)
{
    DocEditor* e = EditorOf(t);
    if (!e) return g_strdup("");
    const int n = e->AccessibleLength();
    if (end < 0 || end > n) end = n;
    start = wxClip(start, 0, n);
    if (end < start) end = start;
    return Utf8(e->AccessibleText(start, end));
}

gint bc_get_character_count(AtkText* t)
{
    DocEditor* e = EditorOf(t);
    return e ? (gint)e->AccessibleLength() : 0;
}

gunichar bc_get_character_at_offset(AtkText* t, gint offset)
{
    DocEditor* e = EditorOf(t);
    if (!e) return 0;
    if (offset < 0 || offset >= e->AccessibleLength()) return 0;
    return (gunichar)e->AccessibleChar(offset).GetValue();
}

gint bc_get_caret_offset(AtkText* t)
{
    DocEditor* e = EditorOf(t);
    return e ? e->OffsetOf(e->CaretRow(), e->CaretCol()) : 0;
}

gboolean bc_set_caret_offset(AtkText* t, gint offset)
{
    DocEditor* e = EditorOf(t);
    if (!e) return FALSE;
    int row = 0, col = 0;
    e->PlaceOf(offset, &row, &col);
    e->Click(0, row, col);
    return TRUE;
}

bool IsWordChar(wxUniChar c)
{
    return !(c == '\n' || PartsWords(c));
}

// The start and end of the text unit of kind `g` at `offset`. A word never crosses a row (its line feed is not a
// word character), so it is found in the row's own text; a line is a row with its line feed.
void UnitAt(DocEditor* e, gint offset, AtkTextGranularity g, gint* start, gint* end)
{
    const int n = e->AccessibleLength();
    offset = wxClip(offset, 0, n);
    int s = offset, en = offset;
    int row = 0, col = 0;
    e->PlaceOf(offset, &row, &col);
    const int rowStart = e->OffsetOf(row, 0);
    const int len = e->RowLength(row);
    switch (g) {
    case ATK_TEXT_GRANULARITY_CHAR: {
        int from = col, to = col + 1;
        CharacterAt(e->AccessRowText(row), col, &from, &to);
        s = rowStart + from;
        en = wxMin(rowStart + to, n);
        break;
    }
    case ATK_TEXT_GRANULARITY_WORD: {
        // The word the offset is in, with the spaces after it (as GTK's text view gives it).
        const wxString& text = e->AccessRowText(row);
        int c1 = col, c2 = col;
        while (c1 > 0 && c1 - 1 < (int)text.length() && IsWordChar(text[c1 - 1])) --c1;
        while (c2 < len && c2 < (int)text.length() && IsWordChar(text[c2])) ++c2;
        while (c2 < len && c2 < (int)text.length() && PartsWords(text[c2])) ++c2;
        s = rowStart + c1;
        en = rowStart + c2;
        break;
    }
    case ATK_TEXT_GRANULARITY_LINE:
    case ATK_TEXT_GRANULARITY_SENTENCE:
    case ATK_TEXT_GRANULARITY_PARAGRAPH:
    default:
        // A row, with its line feed (each row is one line of the editing window).
        s = rowStart;
        en = wxMin(rowStart + len + 1, n);
        break;
    }
    *start = s;
    *end = en;
}

gchar* bc_get_string_at_offset(AtkText* t, gint offset, AtkTextGranularity g, gint* start, gint* end)
{
    *start = *end = 0;
    DocEditor* e = EditorOf(t);
    if (!e) return g_strdup("");
    UnitAt(e, offset, g, start, end);
    return Utf8(e->AccessibleText(*start, *end));
}

AtkTextGranularity GranularityOf(AtkTextBoundary b)
{
    switch (b) {
    case ATK_TEXT_BOUNDARY_CHAR: return ATK_TEXT_GRANULARITY_CHAR;
    case ATK_TEXT_BOUNDARY_WORD_START:
    case ATK_TEXT_BOUNDARY_WORD_END: return ATK_TEXT_GRANULARITY_WORD;
    case ATK_TEXT_BOUNDARY_SENTENCE_START:
    case ATK_TEXT_BOUNDARY_SENTENCE_END: return ATK_TEXT_GRANULARITY_SENTENCE;
    default: return ATK_TEXT_GRANULARITY_LINE;
    }
}

gchar* bc_get_text_at_offset(AtkText* t, gint offset, AtkTextBoundary b, gint* start, gint* end)
{
    return bc_get_string_at_offset(t, offset, GranularityOf(b), start, end);
}

gchar* bc_get_text_before_offset(AtkText* t, gint offset, AtkTextBoundary b, gint* start, gint* end)
{
    *start = *end = 0;
    DocEditor* e = EditorOf(t);
    if (!e) return g_strdup("");
    gint s = 0, en = 0;
    UnitAt(e, offset, GranularityOf(b), &s, &en);
    if (s == 0) return g_strdup("");
    return bc_get_string_at_offset(t, s - 1, GranularityOf(b), start, end);
}

gchar* bc_get_text_after_offset(AtkText* t, gint offset, AtkTextBoundary b, gint* start, gint* end)
{
    *start = *end = 0;
    DocEditor* e = EditorOf(t);
    if (!e) return g_strdup("");
    gint s = 0, en = 0;
    UnitAt(e, offset, GranularityOf(b), &s, &en);
    if (en >= e->AccessibleLength()) {
        *start = *end = (gint)e->AccessibleLength();
        return g_strdup("");
    }
    return bc_get_string_at_offset(t, en, GranularityOf(b), start, end);
}

// A rectangle of the window (client coordinates) in the coordinates ATK asks for.
void ToCoords(DocEditor* e, wxRect r, AtkCoordType coords, gint* x, gint* y)
{
    wxPoint p = e->ClientToScreen(r.GetPosition());
    if (coords == ATK_XY_WINDOW) {
        wxWindow* top = wxGetTopLevelParent(e);
        if (top) p -= top->GetScreenPosition();
    }
    *x = p.x;
    *y = p.y;
}

void bc_get_character_extents(AtkText* t, gint offset, gint* x, gint* y, gint* w, gint* h, AtkCoordType coords)
{
    *x = *y = *w = *h = 0;
    DocEditor* e = EditorOf(t);
    if (!e) return;
    int row = 0, col = 0;
    e->PlaceOf(offset, &row, &col);
    const wxRect r = e->RowRect(row, col, col + 1);
    ToCoords(e, r, coords, x, y);
    *w = r.width;
    *h = r.height;
}

gint bc_get_offset_at_point(AtkText* t, gint x, gint y, AtkCoordType coords)
{
    DocEditor* e = EditorOf(t);
    if (!e) return -1;
    wxPoint p(x, y);
    if (coords == ATK_XY_WINDOW) {
        wxWindow* top = wxGetTopLevelParent(e);
        if (top) p += top->GetScreenPosition();
    }
    p = e->ScreenToClient(p);
    int vx = 0, vy = 0;
    e->CalcUnscrolledPosition(p.x, p.y, &vx, &vy);
    const int row = wxClip(vy / wxMax(e->RowHeight(), 1), 0, wxMax(e->RowCount() - 1, 0));
    return e->OffsetOf(row, e->ColumnAt(row, vx));
}

// The selection, earlier end first, as offsets.
bool SelectionOf(DocEditor* e, gint* start, gint* end)
{
    const int a = e->OffsetOf(e->AnchorRow(), e->AnchorCol());
    const int c = e->OffsetOf(e->CaretRow(), e->CaretCol());
    *start = wxMin(a, c);
    *end = wxMax(a, c);
    return a != c;
}

gint bc_get_n_selections(AtkText* t)
{
    DocEditor* e = EditorOf(t);
    gint s = 0, en = 0;
    return e && SelectionOf(e, &s, &en) ? 1 : 0;
}

gchar* bc_get_selection(AtkText* t, gint n, gint* start, gint* end)
{
    *start = *end = 0;
    DocEditor* e = EditorOf(t);
    if (!e || n != 0 || !SelectionOf(e, start, end)) return nullptr;
    return Utf8(e->AccessibleText(*start, *end));
}

gboolean bc_set_selection(AtkText* t, gint n, gint start, gint end)
{
    DocEditor* e = EditorOf(t);
    if (!e || n != 0) return FALSE;
    int r1 = 0, c1 = 0, r2 = 0, c2 = 0;
    e->PlaceOf(start, &r1, &c1);
    e->PlaceOf(end, &r2, &c2);
    e->Click(0, r1, c1);
    e->Click(1, r2, c2);
    e->Click(2, r2, c2);
    return TRUE;
}

gboolean bc_add_selection(AtkText* t, gint start, gint end)
{
    return bc_set_selection(t, 0, start, end);
}

gboolean bc_remove_selection(AtkText* t, gint n)
{
    DocEditor* e = EditorOf(t);
    if (!e || n != 0) return FALSE;
    e->Click(0, e->CaretRow(), e->CaretCol());
    return TRUE;
}

AtkAttributeSet* bc_get_run_attributes(AtkText*, gint offset, gint* start, gint* end)
{
    *start = offset;
    *end = offset + 1;
    return nullptr;
}

void bc_text_init(AtkTextIface* iface)
{
    iface->get_text = bc_get_text;
    iface->get_character_count = bc_get_character_count;
    iface->get_character_at_offset = bc_get_character_at_offset;
    iface->get_caret_offset = bc_get_caret_offset;
    iface->set_caret_offset = bc_set_caret_offset;
    iface->get_string_at_offset = bc_get_string_at_offset;
    iface->get_text_at_offset = bc_get_text_at_offset;
    iface->get_text_before_offset = bc_get_text_before_offset;
    iface->get_text_after_offset = bc_get_text_after_offset;
    iface->get_character_extents = bc_get_character_extents;
    iface->get_offset_at_point = bc_get_offset_at_point;
    iface->get_n_selections = bc_get_n_selections;
    iface->get_selection = bc_get_selection;
    iface->set_selection = bc_set_selection;
    iface->add_selection = bc_add_selection;
    iface->remove_selection = bc_remove_selection;
    iface->get_run_attributes = bc_get_run_attributes;
}

// GTK tells screen readers of a widget's focus from a handler that runs last, and wxWidgets ends the loss of the focus
// before it: the editor said that it has the focus and never that it lost it, and Orca kept silent about the document
// tabs, which hold it. "event" comes before the focus's own signal. The state is no longer there when the reader asks,
// since GTK clears it first.
gboolean bc_focus_lost(GtkWidget*, GdkEvent* event, gpointer accessible)
{
    if (event->type == GDK_FOCUS_CHANGE && !event->focus_change.in) {
        atk_object_notify_state_change(ATK_OBJECT(accessible), ATK_STATE_FOCUSED, FALSE);
    }
    return FALSE;
}

// The get_accessible every wxWidgets window's widget class had before ours.
AtkObject* (*g_widgetGetAccessible)(GtkWidget*) = nullptr;

AtkObject* bc_get_accessible(GtkWidget* widget)
{
    if (!g_object_get_data(G_OBJECT(widget), kEditorKey) && !g_object_get_data(G_OBJECT(widget), kAccessibleKey)) {
        return g_widgetGetAccessible(widget);
    }
    AtkObject* acc = static_cast<AtkObject*>(g_object_get_data(G_OBJECT(widget), kAccessibleKey));
    if (!acc) {
        // As GTK makes a widget's own accessible: the widget given when it is made, then initialised with it.
        acc = ATK_OBJECT(g_object_new(bc_editor_accessible_get_type(), "widget", widget, nullptr));
        atk_object_initialize(acc, widget);
        atk_object_set_description(acc, UiText("Type text here. Use Control-[ to enter codes or Control-< to start or end a style.").utf8_str());
        g_object_set_data_full(G_OBJECT(widget), kAccessibleKey, acc, g_object_unref);
        g_signal_connect_object(widget, "event", G_CALLBACK(bc_focus_lost), acc, (GConnectFlags)0);
    }
    return acc;
}

AtkObject* AccessibleOf(DocEditor* e)
{
    GtkWidget* w = static_cast<GtkWidget*>(e->m_accessible);
    return w ? static_cast<AtkObject*>(g_object_get_data(G_OBJECT(w), kAccessibleKey)) : nullptr;
}

// The input method's composing text changed: a dead key's accent, or the letters typed for Chinese, Japanese or Korean.
void bc_preedit_changed(GtkIMContext* context, DocEditor* editor)
{
    gchar* text = nullptr;
    gtk_im_context_get_preedit_string(context, &text, nullptr, nullptr);
    editor->ImeSet(wxString::FromUTF8(text ? text : ""));
    g_free(text);
}

} // namespace

void DocEditor::AccessibleInit()
{
    GtkWidget* w = m_wxwindow ? m_wxwindow : m_widget;
    if (!w) return;
    m_accessible = w;
    g_object_set_data(G_OBJECT(w), kEditorKey, this);
    GtkWidgetClass* klass = GTK_WIDGET_GET_CLASS(w);
    if (klass->get_accessible != bc_get_accessible) {
        g_widgetGetAccessible = klass->get_accessible;
        klass->get_accessible = bc_get_accessible;
    }
    // Made now, so screen readers find this object from the start.
    gtk_widget_get_accessible(w);
}

// Tells the input method where the caret is (client coordinates), so its candidate window opens beside it.
void DocEditor::ImCaretAt(int x, int y)
{
    if (!m_imContext) return;
    if (m_imHooked != m_imContext) {
        // wxWidgets makes the context when the window is first shown, and tells it not to hand over the composing
        // text, as it draws none; the editor draws it at the caret.
        m_imHooked = m_imContext;
        gtk_im_context_set_use_preedit(m_imContext, TRUE);
        g_signal_connect(m_imContext, "preedit-changed", G_CALLBACK(bc_preedit_changed), this);
    }
    GdkRectangle r = { x, y, 1, wxMax(m_rowHeight, 1) };
    gtk_im_context_set_cursor_location(m_imContext, &r);
}

void DocEditor::ImeSet(const wxString& text)
{
    if (text == m_composing) return;
    m_composing = text;
    PlaceCaret();
    Refresh();
}

void DocEditor::ImeEnd(bool keep)
{
    if (m_composing.empty()) return;
    // The input method puts its text in, or drops it, as it does in any other program's text box.
    if (keep && m_imContext) gtk_im_context_reset(m_imContext);
    ImeSet(wxString());
}

void DocEditor::AccessibleDone()
{
    if (m_imHooked) g_signal_handlers_disconnect_by_data(m_imHooked, this);
    m_imHooked = nullptr;
    if (GtkWidget* w = static_cast<GtkWidget*>(m_accessible)) g_object_set_data(G_OBJECT(w), kEditorKey, nullptr);
    m_accessible = nullptr;
}

void DocEditor::AccessibleTextChanged(int at, const wxString& removed, const wxString& inserted)
{
    AtkObject* acc = AccessibleOf(this);
    if (!acc) return;
    // Only the stretch that changed (the program found it: what is before it and after it is the same as before).
    if (!removed.empty()) {
        const wxScopedCharBuffer gone = removed.utf8_str();
        g_signal_emit_by_name(acc, "text-remove", (gint)at, (gint)removed.length(), gone.data());
    }
    if (!inserted.empty()) {
        const wxScopedCharBuffer put = inserted.utf8_str();
        g_signal_emit_by_name(acc, "text-insert", (gint)at, (gint)inserted.length(), put.data());
    }
}

void DocEditor::AccessibleCaretMoved()
{
    AtkObject* acc = AccessibleOf(this);
    if (!acc) return;
    const int caret = OffsetOf(CaretRow(), CaretCol());
    const int anchor = OffsetOf(AnchorRow(), AnchorCol());
    if (caret != m_accessibleCaret) {
        m_accessibleCaret = caret;
        g_signal_emit_by_name(acc, "text-caret-moved", (gint)caret);
    }
    if (anchor != m_accessibleAnchor || (anchor != caret && caret != m_accessibleCaretSelection)) {
        const bool had = m_accessibleAnchor != m_accessibleCaretSelection;
        m_accessibleAnchor = anchor;
        m_accessibleCaretSelection = caret;
        if (had || anchor != caret) g_signal_emit_by_name(acc, "text-selection-changed");
    }
}

void DocEditor::AccessibleNameChanged()
{
    if (AtkObject* acc = AccessibleOf(this)) atk_object_set_name(acc, GetName().utf8_str());
}

#endif // __WXGTK__
