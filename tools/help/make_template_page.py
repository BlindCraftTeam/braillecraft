#!/usr/bin/env python3
"""Writes the help's Templates page (help/templates.htm) from the shipped templates (templates/index.tsv and each
template's TranslationTables setting): what a template is, and every template File, New lists, with a link to the
page of the language its print-to-braille table belongs to (tables/languages.tsv).

Run from the repository root: python3 tools/help/make_template_page.py
"""

import html
import os
import re

TEMPLATES = "templates"
LANGUAGES = "tables/languages.tsv"
OUT = "help/templates.htm"
GENERATED = "<!-- Written by tools/help/make_template_page.py from templates/index.tsv; edit that, not this. -->"


def rows(path):
    return [l.rstrip("\n").split("\t") for l in open(path, encoding="utf-8") if l.strip() and not l.startswith("#")]


def main():
    language_of = {}
    for r in rows(LANGUAGES):
        language_of.setdefault(r[3].lower(), (r[2], r[0]))
        for step in r[7].split(" | ") if len(r) > 7 else []:
            if "=" in step:
                language_of.setdefault(step.split("=", 1)[0].strip().lower(), (r[2], r[0]))
    entries = []
    for r in rows(os.path.join(TEMPLATES, "index.tsv")):
        file, name = r[1], r[2]
        path = os.path.join(TEMPLATES, file + ".template")
        m = re.search(r"^TranslationTables:\s*([^+\s]+)\+", open(path, encoding="utf-8", errors="replace").read(), re.M) if os.path.isfile(path) else None
        lang = language_of.get(m.group(1).lower()) if m else None
        entries.append((name, lang))
    entries.sort(key=lambda e: e[0].lower())
    e = html.escape
    items = "\n".join(
        '<li>%s%s</li>' % (e(n), ' (<a href="languages/%s.htm">%s</a>)' % (e(l[0]), e(l[1])) if l and os.path.isfile("help/languages/%s.htm" % l[0]) else "")
        for n, l in entries)
    body = """<p>A template is what a new document starts from: its translation tables (the language and braille code), its
styles, its page numbering and its other settings. <strong>File, New</strong> lists the templates; the one you choose
gives the new document all of them. Opening or importing a file uses the template chosen in the Import dialog.</p>
<p><strong>Document, Create Template</strong> saves the open document's settings, and if you choose, its printer
setup, embosser setup and text, as a template of your own, kept for you only or shared with everyone who uses the
computer. <strong>Document, Delete Template</strong> removes one of your own.</p>
<p>The templates that come with BrailleCraft, with the language each one translates:</p>
<ul>
%s
</ul>
<p>See also <a href="styles.htm">Styles</a>, <a href="menus/file/new.htm">File, New</a>,
<a href="menus/document/create-template.htm">Document, Create Template</a> and
<a href="menus/document/delete-template.htm">Document, Delete Template</a>.</p>""" % items
    page = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Templates - BrailleCraft Help</title>
</head>
<body>
%s
<main>
<h1>Templates</h1>
%s
</main>
</body>
</html>
""" % (GENERATED, body)
    open(OUT, "w", encoding="utf-8").write(page)
    print("%d templates, %d linked to a language page" % (len(entries), sum(1 for _, l in entries if l)))


if __name__ == "__main__":
    main()
