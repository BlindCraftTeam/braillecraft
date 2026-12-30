// Added for BrailleCraft: the drawn document editing window (wxd_doc_editor.h), shared by doc_editor.cpp and the
// accessibility layer of each system (doc_editor_gtk.cpp, doc_editor_msw.cpp, doc_editor_osx.mm).
#ifndef BC_DOC_EDITOR_INTERNAL_H
#define BC_DOC_EDITOR_INTERNAL_H

#include <wx/scrolwin.h>
#include <wx/timer.h>
#include <vector>
#include "../include/wxdragon.h"

// Whether `c` parts words in the text given to screen readers: a space or tab, or the blank cell of Unicode braille.
inline bool PartsWords(wxUniChar c)
{
    return c == ' ' || c == '\t' || c == wxUniChar(0x2800);
}

// The columns `from` to `to` of the character at column `col` of a row, for screen readers: a Korean syllable, which
// the document holds as its letters, is one character.
inline void CharacterAt(const wxString& text, int col, int* from, int* to)
{
    const auto in = [&](int k, unsigned first, unsigned last) {
        return k >= 0 && k < (int)text.length() && text[k].GetValue() >= first && text[k].GetValue() <= last;
    };
    *from = col;
    *to = col + 1;
    for (int start = col; start >= wxMax(col - 2, 0); --start) {
        if (!in(start, 0x1100, 0x1112)) continue;
        const int end = !in(start + 1, 0x1161, 0x1175) ? start : start + (in(start + 2, 0x11A8, 0x11C2) ? 3 : 2);
        if (col < end) {
            *from = start;
            *to = end;
        }
        return;
    }
}

class DocEditor : public wxScrolledCanvas {
public:
    DocEditor(wxWindow* parent, void* data, wxd_DocEditor_KeyFn key, wxd_DocEditor_CharFn chr,
              wxd_DocEditor_MouseFn mouse, wxd_DocEditor_FocusFn focus, wxd_DocEditor_FreeFn free_data,
              wxd_DocEditor_RowFn row);
    ~DocEditor() override;

    bool SetFont(const wxFont& font) override;
    bool AcceptsFocus() const override { return true; }
    bool AcceptsFocusFromKeyboard() const override { return true; }

    void SetRows(int count, const unsigned char* kinds, const int* lengths, int longest, int changedAt,
                 const wxString& removed, const wxString& inserted);
    void SetLineNumbers(int width, int cells);
    void SetCaretPlace(int row, int col, int anchorRow, int anchorCol, int caretBlanks, int anchorBlanks,
                       int keepFromTop, const wxString* caretRowText);
    void PlaceCaret();
    int GetTopRow() const;
    // The physical key of the key event being handled (wxd_DocEditor_GetRawKey).
    int RawKey() const { return m_rawKey; }
    int GetVisibleRows() const;
    int CaretRow() const { return m_caretRow; }
    // The columns of the caret and the selection's other end in the text screen readers get, which has the blanks a
    // line ends with (they are not drawn).
    int CaretCol() const { return m_caretCol + m_caretBlanks; }
    int AnchorRow() const { return m_anchorRow; }
    int AnchorCol() const { return m_anchorCol + m_anchorBlanks; }
    int RowCount() const { return m_rowCount; }
    int RowHeight() const { return m_rowHeight; }
    bool IsBreakRow(int row) const { return row >= 0 && row < m_rowCount && m_kinds[row] == 1; }
    // The length in characters of row `row`'s text (0 for a page break row), known without the text.
    int RowLength(int row) const;
    // Row `row`'s text as drawn (codes without their markers), asked of the program when the window does not hold it.
    const wxString& RowText(int row) { return Entry(row).text; }
    wxRect CaretRectOnScreen();
#if defined(__WXGTK__) || defined(__WXMSW__)
    void ImCaretAt(int x, int y);
#endif
#if defined(__WXOSX__) || defined(__WXGTK__) || defined(__WXMSW__)
    // Text an input method is composing (a dead key's accent, or the letters typed for Chinese, Japanese or Korean
    // before they are chosen): not yet in the document, drawn at the caret with a line under it.
    const wxString& ImeText() const { return m_composing; }
    void ImeSet(const wxString& text);
    // The composing text put into the document as typed (a click elsewhere, the focus going). On Linux
    // and Windows the input method itself puts it in or drops it.
    void ImeEnd(bool keep);
#endif
#ifdef __WXOSX__
    // The key being handled went to the input method: the program is not given it as a key of its own.
    void ImeKeyTaken();
    // It passed the key on: it is the program's too.
    void ImeKeyPassed();
    bool ImeTookKey() const;
#endif

    // The text screen readers get (each text row and a line feed; page break rows not in it), by parts, and the
    // maps between its offsets and rows and columns. The whole is never held: a part is put together from the rows
    // it covers when it is asked for.
    int AccessibleLength() const;
    wxString AccessibleText(int start, int end);
    wxUniChar AccessibleChar(int offset);
    // Screen readers' text of row `row` (empty for a page break row).
    const wxString& AccessRowText(int row);
    int OffsetOf(int row, int col);
    void PlaceOf(int offset, int* row, int* col);
    // The row holding offset `offset` of the accessible text.
    int RowOfOffset(int offset) const;
    // The line (0-based, text rows only) holding offset `offset`, and the row of line `line`.
    int LineOfOffset(int offset) const;
    int RowOfLine(int line) const;
    wxRect RowRect(int row, int from, int to);
    int ColumnAt(int row, int x);
    int ClickColumn(int row, int x);
    int ColumnX(int row, int col);
    int CaretX();
    // Hands a typed character on as the keyboard does (screen readers that type through the accessible text).
    void TypeText(const wxString& text)
    {
        for (wxUniChar c : text) {
            if (m_char) m_char(m_data, (int)c.GetValue(), 0);
        }
    }

    // Per system (doc_editor_gtk.cpp, doc_editor_msw.cpp, doc_editor_osx.mm). The text changed at offset `at` of
    // the accessible text: `removed` went out there and `inserted` came in.
    void AccessibleInit();
    void AccessibleDone();
    void AccessibleTextChanged(int at, const wxString& removed, const wxString& inserted);
    void AccessibleCaretMoved();
    void AccessibleNameChanged();
    void* m_accessible = nullptr;
    // What screen readers were last told: the caret and the selection's ends (offsets in the text).
    int m_accessibleCaret = -1;
    int m_accessibleAnchor = -1;
    int m_accessibleCaretSelection = -1;

    // A screen reader moving the caret or selecting through the window's text does it as the mouse would: kind 0
    // puts the caret at `row`, `col`, 1 extends the selection to it, 2 ends.
    void Click(int kind, int row, int col)
    {
        if (m_mouse) m_mouse(m_data, kind, row, col, 0);
    }

#ifdef __WXMSW__
    // WM_GETOBJECT for UI Automation (doc_editor_msw.cpp).
    WXLRESULT MSWWindowProc(WXUINT message, WXWPARAM wParam, WXLPARAM lParam) override;
#endif

private:
    // A row the window holds: its text as drawn, the column ranges of its codes, and the x of each character
    // boundary once measured. The window holds a bounded number of rows (each in the slot its number maps to).
    struct RowEntry {
        int row = -1;
        wxString text;
        std::vector<std::pair<int, int>> codes;
        std::vector<int> extents;
        // The row's picture as the program gives it (which 3), "" for none.
        wxString picture;
    };
    struct TextEntry {
        int row = -1;
        wxString text;
    };
    RowEntry& Entry(int row);
    const wxString& Label(int row);
    void UpdateVirtualSize();
    const std::vector<int>& Extents(int row);
    void ShowRow(int row, int keepFromTop);
    wxRect LocatorRect();
    void RefreshLocator();
    void OnPaint(wxPaintEvent& e);
    void OnKeyDown(wxKeyEvent& e);
    void OnChar(wxKeyEvent& e);
    void OnMouse(wxMouseEvent& e);
    void OnFocus(wxFocusEvent& e);

    void DrawPart(wxDC& dc, int row, int from, int to, bool selected, int y);
    void DrawPicture(wxDC& dc, int row, const wxString& picture, bool first, const wxColour& fore);

    void* m_data;
    int m_rawKey = 0;
    wxd_DocEditor_KeyFn m_key;
    wxd_DocEditor_CharFn m_char;
    wxd_DocEditor_MouseFn m_mouse;
    wxd_DocEditor_FocusFn m_focus;
    wxd_DocEditor_FreeFn m_free;

    wxd_DocEditor_RowFn m_row;

    int m_rowCount = 0;
    // Per row: its kind (0 text, 1 page break), and the offset of its start in the accessible text (one more entry,
    // the text's length; a page break row starts where the next row does).
    std::vector<unsigned char> m_kinds;
    std::vector<int> m_rowStart;
    int m_longest = 0;
    // The rows held: as drawn, as screen readers get them, and their line number labels.
    std::vector<RowEntry> m_cache;
    std::vector<TextEntry> m_accessCache;
    std::vector<TextEntry> m_labelCache;
    // A row the program could not give now: used once, not kept.
    RowEntry m_unanswered;
    wxString m_empty;
    int m_gutter = 0;
    // The cells of a line of the page: the second column of line numbers stands after them.
    int m_cells = 0;
    int m_margin = 4;
    int m_rowHeight = 16;
    int m_ascent = 12;
    int m_wheel = 0;
    int m_charWidth = 8;
    // The code font (spec 27 4a): the system default font at the text font's point size, made smaller until its
    // ascent and descent fit the text's less the box border above and below; its ascent and descent; the box padding
    // (a twentieth of the row); and how far above the text's baseline a code's baseline sits.
    wxFont m_codeFont;
    int m_codeAscent = 10;
    int m_codeDescent = 2;
    int m_codePad = 0;
    int m_codeRaise = 0;
    int m_caretRow = 0, m_caretCol = 0, m_anchorRow = 0, m_anchorCol = 0;
    int m_caretBlanks = 0, m_anchorBlanks = 0;

    // The Cursor Locator (spec 24 2d.2): how far out the rectangle is now, and whether it is drawn.
    wxTimer m_locator;
    int m_locatorOut = -1;
    bool m_locatorShown = false;

    // macOS: the caret is drawn by the window itself, blinking while it has focus (the system caret wxWidgets gives
    // there is drawn outside painting, which macOS does not show).
    // A drag held above or below the window goes on selecting, a row every 50 ms, while the button is down (the
    // reference's timer, FUN_00e347a0 and FUN_00e34700).
    wxTimer m_drag;
    int m_dragMods = 0;
    int DragRow(int clientY, int row);
    void OnDragTick();
    // wxWidgets scrolls a window too while the mouse is held outside it, and sends a mouse move after each step: with
    // OnDragTick the selection went on two to three rows at a time.
    bool SendAutoScrollEvents(wxScrollWinEvent& e) const override
    {
        return e.GetOrientation() == wxHORIZONTAL && wxScrolledCanvas::SendAutoScrollEvents(e);
    }

    // The composing text.
    wxString m_composing;
    // Linux: the input method context asked to hand over its composing text.
    void* m_imHooked = nullptr;
    // macOS: the time of the key event the input method took (-1 for none).
    double m_imeKeyTime = -1;
    // How far right DrawPart draws: the composing text's width for the part of the caret's row after the caret.
    int m_shift = 0;

    wxTimer m_blink;
    bool m_blinkOn = true;
    bool m_hasFocus = false;
    wxRect CaretRect();

public:
    void ShowCursorLocator();
};

#endif // BC_DOC_EDITOR_INTERNAL_H
