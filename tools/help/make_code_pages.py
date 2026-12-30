#!/usr/bin/env python3
"""Writes the Codes section of the help (help/codes/) from the code list the program shows in Layout, Code List
(crates/bc-core/src/menu_codes.rs, CODE_LIST): an overview and a page per category of the dialog (Page, Line, Tab,
European, Greek Letters, CBC, Math, Miscellaneous), each listing what goes into the document (a code in brackets, or a sign as text) with the label the dialog shows. A code
in two categories is listed on both pages.

The pages carry the GENERATED mark and are written again on every run; the overview and category introductions are
kept here, in INTRO.

Run from the repository root: python3 tools/help/make_code_pages.py
"""

import html
import os
import re

CODES_RS = "crates/bc-core/src/menu_codes.rs"
OUT = "help/codes"
GENERATED = "<!-- Written by tools/help/make_code_pages.py from the code list in crates/bc-core/src/menu_codes.rs; edit that, not this. -->"

# The categories in the order and with the names of the Code List dialog's check boxes, by their bit.
CATEGORIES = [
    (0x1, "page", "Page"),
    (0x2, "line", "Line"),
    (0x4, "tab", "Tab"),
    (0x8, "european", "European"),
    (0x10, "greek-letters", "Greek Letters"),
    (0x20, "cbc", "CBC"),
    (0x40, "math", "Math"),
    (0x80, "miscellaneous", "Miscellaneous"),
]

INTRO = {
    "page": "Page codes start new pages, set how pages are numbered, define running headers and footers, and mark print "
            "page breaks.",
    "line": "Line codes end lines, start paragraphs, skip lines and set the spacing between lines.",
    "tab": "Tab codes set and clear tab stops, move to them, and set flush-right text and leaders. The Tab key types [>], in place of the selection when there is one; inside a table it moves to the next cell instead.",
    "european": "European codes write the euro and pound signs.",
    "greek-letters": "Greek letter codes stand for the Greek letters, capital and small.",
    "cbc": "CBC codes switch to computer braille code and back, and set how it shows capitals, emphasis, spacing and "
           "word breaking.",
    "math": "Math codes mark the parts of mathematics, such as fractions, subscripts and superscripts, for the "
            "translation tables that write braille mathematics. A print document shows a fraction with its line, a power "
            "or subscript raised or lowered, a root with its sign, and brackets where a part needs them.",
    "miscellaneous": "Miscellaneous codes are the codes outside the other categories: grade and language switches, "
                     "styles, block protection, margins, centering and other settings.",
}


def code_list():
    text = open(CODES_RS, encoding="utf-8").read()
    body = re.search(r"pub const CODE_LIST: &\[\(&str, u32, &str, bool\)\] = &\[(.*?)\n\];", text, re.S).group(1)

    def unq(s):
        s = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m.group(1), 16)), s)
        return s.replace('\\"', '"').replace("\\\\", "\\")

    found = re.findall(r'\("((?:[^"\\]|\\.)*)", (0x[0-9a-f]+|\d+), (?:crate::mark!\()?"((?:[^"\\]|\\.)*)"\)?, (true|false)\)', body)
    assert len(found) == body.count("\n    ("), "an entry of the code list was not read"
    return [(shown(unq(c), k == "true"), int(b, 0), unq(l)) for c, b, l, k in found]


def shown(name, is_code):
    """What goes into the document, as the document shows it: a code in brackets, a sign as itself."""
    if name == "":
        return "The code set in Global, Shortcut Preferences"
    if is_code:
        return "[%s]" % name
    return {"\x1d": "[-]", "\xa0": "[']"}.get(name, name)


def page(title, body):
    return """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>%s - BrailleCraft Help</title>
</head>
<body>
%s
<main>
<h1>%s</h1>
%s
</main>
</body>
</html>
""" % (html.escape(title), GENERATED, html.escape(title), body)


def main():
    codes = code_list()
    os.makedirs(OUT, exist_ok=True)
    e = html.escape
    items = []
    for bit, slug, name in CATEGORIES:
        mine = [(c, l) for c, b, l in codes if b & bit]
        items.append('<li><a href="%s.htm">%s</a>: %d codes</li>' % (slug, e(name), len(mine)))
        rows = "\n".join("<tr><td>%s</td><td>%s</td></tr>" % (e(c), e(l)) for c, l in mine)
        body = ("<p>%s Layout, Code List shows them when its <strong>%s</strong> box is checked.</p>\n"
                "<table>\n<caption>%s codes</caption>\n<tr><th scope=\"col\">What goes in</th><th scope=\"col\">What the code list "
                "calls it</th></tr>\n%s\n</table>\n<p>See also <a href=\"index.htm\">Codes</a>.</p>") % (e(INTRO[slug]), e(name), e(name), rows)
        open(os.path.join(OUT, slug + ".htm"), "w", encoding="utf-8").write(page("%s codes" % name, body))
    overview = ("<p>Codes are instructions written in a document between square brackets, such as [pg] for a new page. "
                "They set how the braille is laid out and translated, and they stay in the document when it is saved. "
                "<strong>View, Codes</strong> (Alt+F3) shows them in the text.</p>\n"
                "<p>Most codes are put in by the Layout menu's items, or by a style, which is a named set of codes "
                "(<strong>Layout, Apply Style</strong>). <strong>Layout, Code List</strong> (F5) lists every code by "
                "category, with the parameters it takes, and inserts the one you choose.</p>\n"
                "<p>The categories, as the Code List shows them:</p>\n<ul>\n%s\n</ul>\n"
                "<p>See also <a href=\"../menus/layout/code-list.htm\">Layout, Code List</a> and "
                "<a href=\"../menus/view/codes.htm\">View, Codes</a>.</p>") % "\n".join(items)
    open(os.path.join(OUT, "index.htm"), "w", encoding="utf-8").write(page("Codes", overview))
    print("%d codes on %d category pages" % (len(codes), len(CATEGORIES)))


if __name__ == "__main__":
    main()
