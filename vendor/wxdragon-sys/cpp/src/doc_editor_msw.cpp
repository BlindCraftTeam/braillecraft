// Added for BrailleCraft: the drawn document editing window's UI Automation provider on Windows (spec 15, spec 27
// section 6, spec 30 section on UI Automation).
//
// BrailleCraft gives its own drawn editing window a UI Automation provider: the window answers
// WM_GETOBJECT for UiaRootObjectId with an element that has the Text pattern over the window's text (the formatted
// page lines or the coded rows, each followed by a line feed), with text ranges by character, word (ending at white
// space), line and paragraph (one row), page (one formatted page) and document; it raises Text_TextChanged and
// Text_TextSelectionChanged when the window is refreshed and the caret moves; all of it only while Global,
// Internationalization, Support UI Automation is on. It has the Scroll pattern too. GetVisibleRanges is not offered and
// ScrollIntoView does nothing. The system caret the window keeps (wxCaret, the Win32 caret)
// gives screen readers and magnifiers the caret through MSAA as well.
//
// The text an input method is composing (the letters typed for Chinese, Japanese or Korean) is drawn by the window at
// the caret, as on macOS and Linux, and the window with the words to choose from opens beside it.

#if defined(__WXMSW__)

#include <wx/wxprec.h>
#include <wx/wx.h>
#include <wx/msw/wrapwin.h>
#include <ole2.h>
#include <imm.h>
#include <uiautomation.h>
#include <vector>
#include "doc_editor_internal.h"
#include "ui_text.h"

namespace {

// Global, Internationalization, Support UI Automation.
bool g_support = true;

// The percentage that says a way cannot be scrolled (UIA_ScrollPatternNoScroll, which MinGW's header lacks).
constexpr double kNoScroll = -1.0;

class TextRange;

class Provider : public IRawElementProviderSimple,
                 public IRawElementProviderFragment,
                 public IRawElementProviderFragmentRoot,
                 public ITextProvider,
                 public IScrollProvider {
public:
    explicit Provider(DocEditor* editor) : m_editor(editor) {}

    DocEditor* Editor() const { return m_editor; }
    void Disconnect() { m_editor = nullptr; }

    // IUnknown
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_refs); }
    ULONG STDMETHODCALLTYPE Release() override
    {
        const LONG n = InterlockedDecrement(&m_refs);
        if (n == 0) delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IRawElementProviderSimple))
            *out = static_cast<IRawElementProviderSimple*>(this);
        else if (riid == __uuidof(IRawElementProviderFragment))
            *out = static_cast<IRawElementProviderFragment*>(this);
        else if (riid == __uuidof(IRawElementProviderFragmentRoot))
            *out = static_cast<IRawElementProviderFragmentRoot*>(this);
        else if (riid == __uuidof(ITextProvider))
            *out = static_cast<ITextProvider*>(this);
        else if (riid == __uuidof(IScrollProvider))
            *out = static_cast<IScrollProvider*>(this);
        else
            return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }

    // IRawElementProviderSimple
    HRESULT STDMETHODCALLTYPE get_ProviderOptions(ProviderOptions* out) override
    {
        if (!out) return E_INVALIDARG;
        *out = static_cast<ProviderOptions>(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetPatternProvider(PATTERNID id, IUnknown** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        if (id == UIA_TextPatternId) {
            *out = static_cast<ITextProvider*>(this);
            AddRef();
        } else if (id == UIA_ScrollPatternId) {
            *out = static_cast<IScrollProvider*>(this);
            AddRef();
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetPropertyValue(PROPERTYID id, VARIANT* out) override
    {
        if (!out) return E_INVALIDARG;
        VariantInit(out);
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        switch (id) {
        // The answers (spec 30 section 13, unknown 10): a Document, its strings, and the
        // class name under BrailleCraft's own name.
        case UIA_ControlTypePropertyId:
            out->vt = VT_I4;
            out->lVal = UIA_DocumentControlTypeId;
            break;
        case UIA_LocalizedControlTypePropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(L"document");
            break;
        case UIA_AutomationIdPropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(L"DocumentText");
            break;
        case UIA_ClassNamePropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(L"BrailleCraftDocumentAutomation");
            break;
        case UIA_HelpTextPropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(
                UiText("Type text here. Use Control-[ to enter codes or Control-< to start or end a style.").wc_str());
            break;
        case UIA_ItemTypePropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(L"Document Text");
            break;
        case UIA_FrameworkIdPropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(L"Win32");
            break;
        case UIA_IsOffscreenPropertyId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_FALSE;
            break;
        case UIA_NamePropertyId:
            out->vt = VT_BSTR;
            out->bstrVal = SysAllocString(m_editor->GetName().wc_str());
            break;
        case UIA_IsKeyboardFocusablePropertyId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_TRUE;
            break;
        case UIA_HasKeyboardFocusPropertyId:
            out->vt = VT_BOOL;
            out->boolVal = wxWindow::FindFocus() == m_editor ? VARIANT_TRUE : VARIANT_FALSE;
            break;
        case UIA_IsTextPatternAvailablePropertyId:
        case UIA_IsScrollPatternAvailablePropertyId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_TRUE;
            break;
        case UIA_IsControlElementPropertyId:
        case UIA_IsContentElementPropertyId:
        case UIA_IsEnabledPropertyId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_TRUE;
            break;
        default:
            break;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE get_HostRawElementProvider(IRawElementProviderSimple** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        return UiaHostProviderFromHwnd((HWND)m_editor->GetHWND(), out);
    }

    // IRawElementProviderFragment
    HRESULT STDMETHODCALLTYPE Navigate(NavigateDirection, IRawElementProviderFragment** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetRuntimeId(SAFEARRAY** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr; // The host window gives the root its identity.
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE get_BoundingRectangle(UiaRect* out) override
    {
        if (!out) return E_INVALIDARG;
        *out = UiaRect{0, 0, 0, 0}; // The host window gives the root its rectangle.
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetEmbeddedFragmentRoots(SAFEARRAY** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetFocus() override
    {
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        m_editor->SetFocus();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE get_FragmentRoot(IRawElementProviderFragmentRoot** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = static_cast<IRawElementProviderFragmentRoot*>(this);
        AddRef();
        return S_OK;
    }

    // IRawElementProviderFragmentRoot
    HRESULT STDMETHODCALLTYPE ElementProviderFromPoint(double, double, IRawElementProviderFragment** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = static_cast<IRawElementProviderFragment*>(this);
        AddRef();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetFocus(IRawElementProviderFragment** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        return S_OK;
    }

    // ITextProvider
    HRESULT STDMETHODCALLTYPE GetSelection(SAFEARRAY** out) override;
    HRESULT STDMETHODCALLTYPE GetVisibleRanges(SAFEARRAY** out) override
    {
        // Not offered (spec 30).
        if (out) *out = nullptr;
        return E_NOTIMPL;
    }
    HRESULT STDMETHODCALLTYPE RangeFromChild(IRawElementProviderSimple*, ITextRangeProvider** out) override
    {
        if (out) *out = nullptr;
        return E_INVALIDARG;
    }
    HRESULT STDMETHODCALLTYPE RangeFromPoint(UiaPoint point, ITextRangeProvider** out) override;
    HRESULT STDMETHODCALLTYPE get_DocumentRange(ITextRangeProvider** out) override;
    HRESULT STDMETHODCALLTYPE get_SupportedTextSelection(SupportedTextSelection* out) override
    {
        if (!out) return E_INVALIDARG;
        *out = SupportedTextSelection_Single;
        return S_OK;
    }

    // IScrollProvider: how far the window is scrolled and how much of the text it shows, in hundredths of the whole. The
    // window is scrolled for the client too, which the original refuses.
    HRESULT STDMETHODCALLTYPE Scroll(ScrollAmount across, ScrollAmount down) override
    {
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        if ((across != ScrollAmount_NoAmount && Most(wxHORIZONTAL) == 0) || (down != ScrollAmount_NoAmount && Most(wxVERTICAL) == 0))
            return UIA_E_INVALIDOPERATION;
        return MoveTo(Stepped(wxHORIZONTAL, across), Stepped(wxVERTICAL, down));
    }
    HRESULT STDMETHODCALLTYPE SetScrollPercent(double across, double down) override
    {
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        int to[2] = {0, 0};
        const wxOrientation ways[2] = {wxHORIZONTAL, wxVERTICAL};
        const double asked[2] = {across, down};
        for (int k = 0; k < 2; ++k) {
            if (asked[k] == kNoScroll) {
                to[k] = First(ways[k]);
                continue;
            }
            if (!(asked[k] >= 0 && asked[k] <= 100)) return E_INVALIDARG;
            if (Most(ways[k]) == 0) return UIA_E_INVALIDOPERATION;
            to[k] = wxRound(Most(ways[k]) * asked[k] / 100);
        }
        return MoveTo(to[0], to[1]);
    }
    HRESULT STDMETHODCALLTYPE get_HorizontalScrollPercent(double* out) override { return Percent(wxHORIZONTAL, out); }
    HRESULT STDMETHODCALLTYPE get_VerticalScrollPercent(double* out) override { return Percent(wxVERTICAL, out); }
    HRESULT STDMETHODCALLTYPE get_HorizontalViewSize(double* out) override { return ViewSize(wxHORIZONTAL, out); }
    HRESULT STDMETHODCALLTYPE get_VerticalViewSize(double* out) override { return ViewSize(wxVERTICAL, out); }
    HRESULT STDMETHODCALLTYPE get_HorizontallyScrollable(BOOL* out) override { return Scrollable(wxHORIZONTAL, out); }
    HRESULT STDMETHODCALLTYPE get_VerticallyScrollable(BOOL* out) override { return Scrollable(wxVERTICAL, out); }

private:
    ~Provider() = default;

    // The rows (or columns) of the text, how many the window shows and the first one shown. A scroll bar that is not shown
    // does not say.
    static int Of(const wxSize& size, wxOrientation way) { return way == wxHORIZONTAL ? size.x : size.y; }
    int Unit(wxOrientation way) const
    {
        int x = 0, y = 0;
        m_editor->GetScrollPixelsPerUnit(&x, &y);
        return wxMax(Of(wxSize(x, y), way), 1);
    }
    int All(wxOrientation way) const { return (Of(m_editor->GetVirtualSize(), way) + Unit(way) - 1) / Unit(way); }
    int Shown(wxOrientation way) const { return Of(m_editor->GetClientSize(), way) / Unit(way); }
    int First(wxOrientation way) const
    {
        int x = 0, y = 0;
        m_editor->GetViewStart(&x, &y);
        return way == wxHORIZONTAL ? x : y;
    }
    // The last place it is scrolled to; 0 where all of the text is shown.
    int Most(wxOrientation way) const
    {
        const bool whole = Of(m_editor->GetVirtualSize(), way) <= Of(m_editor->GetClientSize(), way);
        return whole ? 0 : wxMax(All(way) - Shown(way), 0);
    }
    int Stepped(wxOrientation way, ScrollAmount by) const
    {
        const int page = wxMax(Shown(way) - 1, 1);
        const int at = First(way);
        switch (by) {
        case ScrollAmount_LargeDecrement: return at - page;
        case ScrollAmount_SmallDecrement: return at - 1;
        case ScrollAmount_LargeIncrement: return at + page;
        case ScrollAmount_SmallIncrement: return at + 1;
        default: return at;
        }
    }
    HRESULT MoveTo(int across, int down)
    {
        m_editor->Scroll(wxClip(across, 0, Most(wxHORIZONTAL)), wxClip(down, 0, Most(wxVERTICAL)));
        m_editor->PlaceCaret();
        return S_OK;
    }
    HRESULT Percent(wxOrientation way, double* out) const
    {
        if (!out) return E_INVALIDARG;
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        const int most = Most(way);
        *out = most > 0 ? wxClip(100.0 * First(way) / most, 0.0, 100.0) : kNoScroll;
        return S_OK;
    }
    HRESULT ViewSize(wxOrientation way, double* out) const
    {
        if (!out) return E_INVALIDARG;
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        *out = Most(way) > 0 ? 100.0 * Shown(way) / All(way) : 100.0;
        return S_OK;
    }
    HRESULT Scrollable(wxOrientation way, BOOL* out) const
    {
        if (!out) return E_INVALIDARG;
        if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
        *out = Most(way) > 0;
        return S_OK;
    }

    LONG m_refs = 1;
    DocEditor* m_editor;
};

// The units of the window's text (spec 27 section 6): a character; a word, ending at white space; a line and a
// paragraph, one row; a page, one formatted page (the rows between page break rows); the document.
// A word never crosses a row (the line feed ends it), so it is found in the row's own text; a line is a row.
int UnitStart(DocEditor* e, int offset, TextUnit unit)
{
    const int n = e->AccessibleLength();
    offset = wxClip(offset, 0, n);
    int row = 0, col = 0;
    e->PlaceOf(offset, &row, &col);
    const int rowStart = e->OffsetOf(row, 0);
    switch (unit) {
    case TextUnit_Character: {
        int from = col, to = col + 1;
        CharacterAt(e->AccessRowText(row), col, &from, &to);
        return rowStart + from;
    }
    case TextUnit_Format:
    case TextUnit_Word: {
        const wxString& text = e->AccessRowText(row);
        const int len = wxMin(e->RowLength(row), (int)text.length());
        int s = wxMin(col, len);
        // Back over the spaces before the word to its start (a column at the row's end stands on its line feed).
        while (s > 0 && PartsWords(text[s - 1]) && !(s < len && !PartsWords(text[s]))) --s;
        while (s > 0 && !PartsWords(text[s - 1])) --s;
        return rowStart + s;
    }
    case TextUnit_Line:
    case TextUnit_Paragraph:
        return rowStart;
    case TextUnit_Page: {
        int row = 0, col = 0;
        e->PlaceOf(offset, &row, &col);
        while (row > 0 && !e->IsBreakRow(row - 1)) --row;
        while (row < e->RowCount() && e->IsBreakRow(row)) ++row;
        return e->OffsetOf(row, 0);
    }
    case TextUnit_Document:
    default:
        return 0;
    }
}

int UnitEnd(DocEditor* e, int offset, TextUnit unit)
{
    const int n = e->AccessibleLength();
    offset = wxClip(offset, 0, n);
    int row = 0, col = 0;
    e->PlaceOf(offset, &row, &col);
    const int rowStart = e->OffsetOf(row, 0);
    switch (unit) {
    case TextUnit_Character: {
        int from = col, to = col + 1;
        CharacterAt(e->AccessRowText(row), col, &from, &to);
        return wxMin(rowStart + to, n);
    }
    case TextUnit_Format:
    case TextUnit_Word: {
        const wxString& text = e->AccessRowText(row);
        const int len = wxMin(e->RowLength(row), (int)text.length());
        int en = wxMin(col, len);
        while (en < len && !PartsWords(text[en])) ++en;
        while (en < len && PartsWords(text[en])) ++en;
        // At the row's end the unit is its line feed.
        if (en == len && en == col) return wxMin(rowStart + en + 1, n);
        return rowStart + en;
    }
    case TextUnit_Line:
    case TextUnit_Paragraph:
        return wxMin(rowStart + e->RowLength(row) + 1, n);
    case TextUnit_Page: {
        int row = 0, col = 0;
        e->PlaceOf(offset, &row, &col);
        while (row < e->RowCount() && !e->IsBreakRow(row)) ++row;
        return row >= e->RowCount() ? n : e->OffsetOf(row, 0);
    }
    case TextUnit_Document:
    default:
        return n;
    }
}

class TextRange : public ITextRangeProvider {
public:
    TextRange(Provider* provider, int start, int end) : m_provider(provider), m_start(start), m_end(end)
    {
        m_provider->AddRef();
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_refs); }
    ULONG STDMETHODCALLTYPE Release() override
    {
        const LONG n = InterlockedDecrement(&m_refs);
        if (n == 0) delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(ITextRangeProvider)) {
            *out = static_cast<ITextRangeProvider*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    HRESULT STDMETHODCALLTYPE Clone(ITextRangeProvider** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = new TextRange(m_provider, m_start, m_end);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Compare(ITextRangeProvider* other, BOOL* out) override
    {
        if (!out || !other) return E_INVALIDARG;
        TextRange* o = static_cast<TextRange*>(other);
        *out = o->m_start == m_start && o->m_end == m_end;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE CompareEndpoints(TextPatternRangeEndpoint which, ITextRangeProvider* other,
                                               TextPatternRangeEndpoint otherWhich, int* out) override
    {
        if (!out || !other) return E_INVALIDARG;
        TextRange* o = static_cast<TextRange*>(other);
        const int a = which == TextPatternRangeEndpoint_Start ? m_start : m_end;
        const int b = otherWhich == TextPatternRangeEndpoint_Start ? o->m_start : o->m_end;
        *out = a - b;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE ExpandToEnclosingUnit(TextUnit unit) override
    {
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        m_start = UnitStart(e, m_start, unit);
        m_end = UnitEnd(e, m_start, unit);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE FindAttribute(TEXTATTRIBUTEID, VARIANT, BOOL, ITextRangeProvider** out) override
    {
        if (out) *out = nullptr;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE FindText(BSTR text, BOOL backward, BOOL ignoreCase, ITextRangeProvider** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        wxString hay = e->AccessibleText(m_start, m_end);
        wxString needle(text);
        if (ignoreCase) {
            hay.MakeLower();
            needle.MakeLower();
        }
        const size_t at = backward ? hay.rfind(needle) : hay.find(needle);
        if (at != wxString::npos) *out = new TextRange(m_provider, m_start + (int)at, m_start + (int)at + (int)needle.length());
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetAttributeValue(TEXTATTRIBUTEID id, VARIANT* out) override
    {
        if (!out) return E_INVALIDARG;
        VariantInit(out);
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        out->vt = VT_I4;
        switch (id) {
        case UIA_IsReadOnlyAttributeId:
        case UIA_IsHiddenAttributeId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_FALSE;
            return S_OK;
        case UIA_IsActiveAttributeId:
            out->vt = VT_BOOL;
            out->boolVal = VARIANT_TRUE;
            return S_OK;
        case UIA_CultureAttributeId:
            out->lVal = (LONG)GetThreadLocale();
            return S_OK;
        case UIA_SelectionActiveEndAttributeId: {
            const bool before = e->OffsetOf(e->CaretRow(), e->CaretCol()) < e->OffsetOf(e->AnchorRow(), e->AnchorCol());
            out->lVal = before ? 1 : 0;  // ActiveEnd_Start, ActiveEnd_None
            return S_OK;
        }
        case UIA_CaretPositionAttributeId: {
            const int col = e->CaretCol();
            out->lVal = col == 0 ? 2 : col >= e->RowLength(e->CaretRow()) ? 1 : 0;  // beginning, end of line, neither
            return S_OK;
        }
        case UIA_CaretBidiModeAttributeId:
            out->lVal = 0;  // left to right
            return S_OK;
        }
        IUnknown* none = nullptr;
        UiaGetReservedNotSupportedValue(&none);
        out->vt = VT_UNKNOWN;
        out->punkVal = none;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetBoundingRectangles(SAFEARRAY** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = nullptr;
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        int r1 = 0, c1 = 0, r2 = 0, c2 = 0;
        e->PlaceOf(m_start, &r1, &c1);
        e->PlaceOf(m_end, &r2, &c2);
        std::vector<double> boxes;
        const wxRect client = e->GetClientRect();
        for (int row = r1; row <= r2 && row < e->RowCount(); ++row) {
            if (e->IsBreakRow(row)) continue;
            const int from = row == r1 ? c1 : 0;
            const int to = row == r2 ? c2 : e->RowLength(row);
            wxRect r = e->RowRect(row, from, wxMax(to, from));
            if (!r.Intersects(client)) continue;
            const wxPoint p = e->ClientToScreen(r.GetPosition());
            boxes.insert(boxes.end(), {(double)p.x, (double)p.y, (double)r.width, (double)r.height});
        }
        SAFEARRAY* sa = SafeArrayCreateVector(VT_R8, 0, (ULONG)boxes.size());
        for (LONG i = 0; i < (LONG)boxes.size(); ++i) SafeArrayPutElement(sa, &i, &boxes[i]);
        *out = sa;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetEnclosingElement(IRawElementProviderSimple** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = static_cast<IRawElementProviderSimple*>(m_provider);
        m_provider->AddRef();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetText(int maxLength, BSTR* out) override
    {
        if (!out) return E_INVALIDARG;
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        int len = m_end - m_start;
        if (maxLength >= 0 && maxLength < len) len = maxLength;
        *out = SysAllocString(e->AccessibleText(m_start, m_start + len).wc_str());
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Move(TextUnit unit, int count, int* moved) override
    {
        if (!moved) return E_INVALIDARG;
        *moved = 0;
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        const bool degenerate = m_start == m_end;
        const int n = e->AccessibleLength();
        int at = UnitStart(e, m_start, unit);
        while (count > 0 && at < n) {
            const int next = UnitEnd(e, at, unit);
            if (next >= n && unit != TextUnit_Document) {
                if (next == at) break;
            }
            if (next == at) break;
            at = next;
            if (at >= n) break;
            --count;
            ++*moved;
        }
        while (count < 0 && at > 0) {
            at = UnitStart(e, at - 1, unit);
            ++count;
            --*moved;
        }
        m_start = at;
        m_end = degenerate ? at : UnitEnd(e, at, unit);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE MoveEndpointByUnit(TextPatternRangeEndpoint which, TextUnit unit, int count,
                                                 int* moved) override
    {
        if (!moved) return E_INVALIDARG;
        *moved = 0;
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        const int n = e->AccessibleLength();
        int at = which == TextPatternRangeEndpoint_Start ? m_start : m_end;
        while (count > 0 && at < n) {
            const int start = UnitStart(e, at, unit);
            int next = UnitEnd(e, start, unit);
            if (next <= at) next = UnitEnd(e, at, unit);
            if (next <= at) break;
            at = next;
            --count;
            ++*moved;
        }
        while (count < 0 && at > 0) {
            int prev = UnitStart(e, at, unit);
            if (prev >= at) prev = UnitStart(e, at - 1, unit);
            at = prev;
            ++count;
            --*moved;
        }
        if (which == TextPatternRangeEndpoint_Start) {
            m_start = at;
            if (m_end < m_start) m_end = m_start;
        } else {
            m_end = at;
            if (m_start > m_end) m_start = m_end;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE MoveEndpointByRange(TextPatternRangeEndpoint which, ITextRangeProvider* other,
                                                  TextPatternRangeEndpoint otherWhich) override
    {
        if (!other) return E_INVALIDARG;
        TextRange* o = static_cast<TextRange*>(other);
        const int at = otherWhich == TextPatternRangeEndpoint_Start ? o->m_start : o->m_end;
        if (which == TextPatternRangeEndpoint_Start) {
            m_start = at;
            if (m_end < m_start) m_end = m_start;
        } else {
            m_end = at;
            if (m_start > m_end) m_start = m_end;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Select() override
    {
        DocEditor* e = Ed();
        if (!e) return UIA_E_ELEMENTNOTAVAILABLE;
        int r1 = 0, c1 = 0, r2 = 0, c2 = 0;
        e->PlaceOf(m_start, &r1, &c1);
        e->PlaceOf(m_end, &r2, &c2);
        e->Click(0, r1, c1);
        if (m_end != m_start) {
            e->Click(1, r2, c2);
            e->Click(2, r2, c2);
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE AddToSelection() override { return Select(); }
    HRESULT STDMETHODCALLTYPE RemoveFromSelection() override { return S_OK; }
    // Does nothing here (spec 30).
    HRESULT STDMETHODCALLTYPE ScrollIntoView(BOOL) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE GetChildren(SAFEARRAY** out) override
    {
        if (!out) return E_INVALIDARG;
        *out = SafeArrayCreateVector(VT_UNKNOWN, 0, 0);
        return S_OK;
    }

private:
    ~TextRange() { m_provider->Release(); }
    DocEditor* Ed() const { return m_provider->Editor(); }
    LONG m_refs = 1;
    Provider* m_provider;
    int m_start, m_end;
};

SAFEARRAY* OneRange(ITextRangeProvider* range)
{
    SAFEARRAY* sa = SafeArrayCreateVector(VT_UNKNOWN, 0, 1);
    LONG i = 0;
    SafeArrayPutElement(sa, &i, range);
    range->Release();
    return sa;
}

HRESULT Provider::GetSelection(SAFEARRAY** out)
{
    if (!out) return E_INVALIDARG;
    *out = nullptr;
    if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
    const int a = m_editor->OffsetOf(m_editor->AnchorRow(), m_editor->AnchorCol());
    const int c = m_editor->OffsetOf(m_editor->CaretRow(), m_editor->CaretCol());
    *out = OneRange(new TextRange(this, wxMin(a, c), wxMax(a, c)));
    return S_OK;
}

HRESULT Provider::RangeFromPoint(UiaPoint point, ITextRangeProvider** out)
{
    if (!out) return E_INVALIDARG;
    *out = nullptr;
    if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
    // The point is on the screen; it is converted to a window point with ScreenToClient (spec 30).
    const wxPoint p = m_editor->ScreenToClient(wxPoint((int)point.x, (int)point.y));
    int vx = 0, vy = 0;
    m_editor->CalcUnscrolledPosition(p.x, p.y, &vx, &vy);
    const int row = wxClip(vy / wxMax(m_editor->RowHeight(), 1), 0, wxMax(m_editor->RowCount() - 1, 0));
    const int offset = m_editor->OffsetOf(row, m_editor->ColumnAt(row, vx));
    *out = new TextRange(this, offset, offset);
    return S_OK;
}

HRESULT Provider::get_DocumentRange(ITextRangeProvider** out)
{
    if (!out) return E_INVALIDARG;
    *out = nullptr;
    if (!m_editor) return UIA_E_ELEMENTNOTAVAILABLE;
    *out = new TextRange(this, 0, m_editor->AccessibleLength());
    return S_OK;
}

Provider* ProviderOf(DocEditor* e)
{
    return static_cast<Provider*>(e->m_accessible);
}

void RaiseUiaEvent(DocEditor* e, EVENTID id)
{
    Provider* p = ProviderOf(e);
    if (p && g_support && UiaClientsAreListening()) UiaRaiseAutomationEvent(p, id);
}

// The composing text of the window's input method.
wxString ComposingText(HWND hwnd)
{
    wxString text;
    HIMC context = ImmGetContext(hwnd);
    if (!context) return text;
    const LONG bytes = ImmGetCompositionStringW(context, GCS_COMPSTR, nullptr, 0);
    if (bytes > 0) {
        std::vector<wchar_t> letters(bytes / sizeof(wchar_t));
        ImmGetCompositionStringW(context, GCS_COMPSTR, letters.data(), (DWORD)bytes);
        text.assign(letters.data(), letters.size());
    }
    ImmReleaseContext(hwnd, context);
    return text;
}

} // namespace

void DocEditor::AccessibleInit()
{
    m_accessible = new Provider(this);
}

void DocEditor::AccessibleDone()
{
    if (Provider* p = ProviderOf(this)) {
        p->Disconnect();
        UiaReturnRawElementProvider((HWND)GetHWND(), 0, 0, nullptr);
        p->Release();
    }
    m_accessible = nullptr;
}

void DocEditor::AccessibleTextChanged(int, const wxString&, const wxString&)
{
    RaiseUiaEvent(this, UIA_Text_TextChangedEventId);
}

// The caret notification (spec 30 section 12 unknown 12): the selection changed event and the
// text changed event, both, whenever the caret moves.
void DocEditor::AccessibleCaretMoved()
{
    RaiseUiaEvent(this, UIA_Text_TextSelectionChangedEventId);
    RaiseUiaEvent(this, UIA_Text_TextChangedEventId);
}

void DocEditor::AccessibleNameChanged()
{
    Provider* p = ProviderOf(this);
    if (!p || !g_support || !UiaClientsAreListening()) return;
    VARIANT none, name;
    VariantInit(&none);
    VariantInit(&name);
    name.vt = VT_BSTR;
    name.bstrVal = SysAllocString(GetName().wc_str());
    UiaRaiseAutomationPropertyChangedEvent(p, UIA_NamePropertyId, none, name);
    VariantClear(&name);
}

// Tells the input method where the caret is (client coordinates), so its candidate window opens beside it.
void DocEditor::ImCaretAt(int x, int y)
{
    HWND hwnd = (HWND)GetHWND();
    HIMC context = ImmGetContext(hwnd);
    if (!context) return;
    COMPOSITIONFORM at = {};
    at.dwStyle = CFS_POINT;
    at.ptCurrentPos = { x, y };
    ImmSetCompositionWindow(context, &at);
    CANDIDATEFORM beside = {};
    beside.dwStyle = CFS_EXCLUDE;
    beside.ptCurrentPos = { x, y };
    beside.rcArea = { x, y, x + 1, y + wxMax(m_rowHeight, 1) };
    ImmSetCandidateWindow(context, &beside);
    ImmReleaseContext(hwnd, context);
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
    HWND hwnd = (HWND)GetHWND();
    if (HIMC context = ImmGetContext(hwnd)) {
        ImmNotifyIME(context, NI_COMPOSITIONSTR, keep ? CPS_COMPLETE : CPS_CANCEL, 0);
        ImmReleaseContext(hwnd, context);
    }
    ImeSet(wxString());
}

WXLRESULT DocEditor::MSWWindowProc(WXUINT message, WXWPARAM wParam, WXLPARAM lParam)
{
    if (message == WM_GETOBJECT && (LONG)lParam == UiaRootObjectId && g_support && m_accessible) {
        return UiaReturnRawElementProvider((HWND)GetHWND(), wParam, lParam, ProviderOf(this));
    }
    switch (message) {
    case WM_IME_SETCONTEXT:
        // Windows shows no window of its own for the composing text.
        lParam &= ~(WXLPARAM)ISC_SHOWUICOMPOSITIONWINDOW;
        break;
    case WM_IME_STARTCOMPOSITION:
        PlaceCaret();
        return 0;
    case WM_IME_COMPOSITION:
        if (lParam & GCS_RESULTSTR) {
            // The text chosen comes as typed characters (WM_IME_CHAR and WM_CHAR, which Windows makes of this message).
            ImeSet(wxString());
            wxScrolledCanvas::MSWWindowProc(message, wParam, lParam & GCS_RESULTSTR);
        }
        // Any of the composing text's own flags, or none at all when it is cancelled.
        if ((lParam & GCS_COMPSTR) || lParam == 0) ImeSet(ComposingText((HWND)GetHWND()));
        return 0;
    case WM_IME_ENDCOMPOSITION:
        ImeSet(wxString());
        break;
    default:
        break;
    }
    return wxScrolledCanvas::MSWWindowProc(message, wParam, lParam);
}

void wxd_DocEditor_SetSupportUIAutomation(bool on)
{
    g_support = on;
}

#else

#include "../include/wxdragon.h"

// Global, Internationalization, Support UI Automation is used on Windows only.
void wxd_DocEditor_SetSupportUIAutomation(bool) {}

#endif // __WXMSW__
