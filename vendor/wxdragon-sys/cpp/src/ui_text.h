// Added for BrailleCraft: the texts native code shows by itself, in the interface language (wxd_UiText_Set in
// wxd_doc_tabs.h gives them; ui_language.rs calls it).
#pragma once
#include <wx/string.h>

// The text for `english` in the interface language, or itself.
wxString UiText(const char* english);
