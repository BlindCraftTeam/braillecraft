#!/usr/bin/env python3
"""Writes the help page of each language (help/languages/<code>.htm) and the Languages page from the program's own
lists: tables/languages.tsv (the table sets by language, as Document, Translation Tables lists them), tables/index.tsv
(the translation tables) and templates/index.tsv with each template's TranslationTables setting (the templates that
use the language).

A page is written only when it still holds the "still to be written" placeholder or was written by this tool before
(it carries the GENERATED mark); a page written by hand is left as it is.

Run from the repository root: python3 tools/help/make_language_pages.py
"""

import html
import os
import re

LANGUAGES = "tables/languages.tsv"
TABLES = "tables/index.tsv"
TEMPLATES = "templates"
PAGES = "help/languages"
PLACEHOLDER = "This page is still to be written."
GENERATED = "<!-- Written by tools/help/make_language_pages.py from tables/languages.tsv; edit that, not this. -->"

# The region column's names as the Translation Tables menu shows them.
REGIONS = {"America": "Western Hemisphere", "Europe": "Europe", "Asia": "Asia", "Africa": "Africa", "Pacific": "Pacific"}


def rows(path):
    return [line.rstrip("\n").split("\t") for line in open(path, encoding="utf-8") if line.strip() and not line.startswith("#")]


def languages():
    out = []
    for r in rows(LANGUAGES):
        r += [""] * (10 - len(r))
        learning = [s.split("=", 1) for s in r[7].split(" | ") if "=" in s]
        out.append({
            "name": r[0], "regions": [x for x in r[1].split(",") if x], "code": r[2],
            "forward": r[3].lower(), "back": r[5].lower(), "learning": [(t.strip().lower(), n.strip()) for t, n in learning],
            "ebraille_language": r[8], "system": "" if r[9] in ("", "system") else r[9],
        })
    return out


def table_names():
    """Each rules code's table set name (tables/index.tsv's language column)."""
    return {r[0].lower(): r[3] for r in rows(TABLES) if len(r) > 3}


def templates_by_forward():
    """The templates (as File, New lists them) by the print-to-braille rules their TranslationTables names."""
    names = {r[1]: r[2] for r in rows(os.path.join(TEMPLATES, "index.tsv")) if len(r) > 2}
    out = {}
    for file, name in names.items():
        path = os.path.join(TEMPLATES, file + ".template")
        if not os.path.isfile(path):
            continue
        m = re.search(r"^TranslationTables:\s*([^+\s]+)\+", open(path, encoding="utf-8", errors="replace").read(), re.M)
        if m:
            out.setdefault(m.group(1).lower(), []).append(name)
    for v in out.values():
        v.sort(key=str.lower)
    return out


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


def language_body(lang, tables, templates):
    e = html.escape
    # A region item of Document, Translation Tables picks which languages the same menu lists (table_list::listed);
    # All Regions/All Languages lists every one.
    menus = [REGIONS[r] for r in lang["regions"] if r in REGIONS] + ["All Regions/All Languages"]
    tpl = templates.get(lang["forward"], [])
    out = ["<p>%s is translated with this table set. To use it for a document, open <strong>Document, Translation "
           "Tables</strong>, choose the region %s there, then choose %s from the same menu%s.</p>"
           % (e(lang["name"]), " or ".join(e(m) for m in menus), e(lang["name"]), "; or start the document from one of its templates" if tpl else "")]
    facts = []
    fwd = tables.get(lang["forward"])
    back = tables.get(lang["back"])
    if fwd:
        facts.append(("Print to braille", "%s (rules %s)." % (fwd, lang["forward"])))
    if back:
        facts.append(("Braille to print", "%s (rules %s), for File, Translate of a braille document." % (back, lang["back"])))
    if lang["ebraille_language"]:
        facts.append(("In eBraille files", "language %s%s." % (lang["ebraille_language"], ", braille system " + lang["system"] if lang["system"] else "")))
    out.append("<dl>")
    for k, v in facts:
        out.append("<dt>%s</dt>\n<dd>%s</dd>" % (e(k), e(v)))
    out.append("</dl>")
    if tpl:
        out.append("<h2>Templates</h2>\n<p>File, New lists these templates for it:</p>\n<ul>\n%s\n</ul>" % "\n".join("<li>%s</li>" % e(t) for t in tpl))
    if lang["learning"]:
        out.append("<h2>Learning tables</h2>\n<p>For readers learning braille, <strong>Document, Learning Tables</strong> "
                   "translates with only the contractions taught so far, at each of these steps:</p>\n<ul>\n%s\n</ul>"
                   % "\n".join("<li>%s</li>" % e(n) for _, n in lang["learning"]))
    out.append('<p>See also <a href="index.htm">Languages</a> and '
               '<a href="../menus/document/translation-tables.htm">Document, Translation Tables</a>.</p>')
    return "\n".join(out)


def index_body(langs):
    e = html.escape
    items = "\n".join('<li><a href="%s.htm">%s</a></li>' % (e(l["code"]), e(l["name"]))
                      for l in sorted(langs, key=lambda l: l["name"].lower()) if os.path.isfile(os.path.join(PAGES, l["code"] + ".htm")))
    return ("<p>The languages BrailleCraft translates, with a page for each: its translation tables, its templates and, "
            "where it has them, its learning tables. A document's language is chosen in <strong>Document, Translation "
            "Tables</strong> (a region item there picks which languages it lists), or by the template it is started "
            "from.</p>\n<ul>\n%s\n</ul>" % items)


def writable(path):
    if not os.path.isfile(path):
        return False
    text = open(path, encoding="utf-8").read()
    return PLACEHOLDER in text or GENERATED in text


def main():
    langs = languages()
    tables = table_names()
    templates = templates_by_forward()
    written = kept = 0
    seen = set()
    for lang in langs:
        path = os.path.join(PAGES, lang["code"] + ".htm")
        seen.add(os.path.basename(path))
        if not writable(path):
            kept += 1
            continue
        new = page(lang["name"], language_body(lang, tables, templates))
        if open(path, encoding="utf-8").read() != new:
            open(path, "w", encoding="utf-8").write(new)
        written += 1
    index = os.path.join(PAGES, "index.htm")
    if writable(index):
        new = page("Languages", index_body(langs))
        if open(index, encoding="utf-8").read() != new:
            open(index, "w", encoding="utf-8").write(new)
        written += 1
    others = sorted(set(os.listdir(PAGES)) - seen - {"index.htm"})
    print("%d pages written, %d written by hand kept; pages with no language: %s" % (written, kept, ", ".join(others) or "none"))


if __name__ == "__main__":
    main()
