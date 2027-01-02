#!/usr/bin/env python3
"""Writes the help page of each embosser model (help/embossers/*.htm) from the model list the program reads,
embossers/embossers.txt, and the form descriptions Embosser Setup shows (crates/bc-core/src/emboss_setup.rs,
FORM_NAMES and ONCE_FORM_NAMES), so the pages say what the program knows of each model.

A model names its page with HelpPage (matched without regard to case). A page is written only when it still holds
the "still to be written" placeholder or was written by this tool before (it carries the GENERATED mark); a page
written by hand is left as it is.

Run from the repository root: python3 tools/help/make_embosser_pages.py
"""

import html
import os
import re
import sys

MODELS = "embossers/embossers.txt"
SETUP_RS = "crates/bc-core/src/emboss_setup.rs"
PAGES = "help/embossers"
PLACEHOLDER = "This page is still to be written."
GENERATED = "<!-- Written by tools/help/make_embosser_pages.py from embossers/embossers.txt; edit that, not this. -->"

# What a model can emboss of a picture, by flag (the comment at the top of embossers.txt).
PICTURES = [
    ("VPGraphics", "2.5 mm dots"),
    ("Index20Graphics", "2.0 mm dots"),
    ("ETMediumResGraphics", "2.0 mm dots"),
    ("Index16Graphics", "1.6 mm dots"),
    ("ETHighResGraphics", "1.6 mm dots"),
    ("BrailloHGapGraphics", "the page drawn as dots"),
    ("BrailloVGapGraphics", "the page drawn as dots"),
]


def form_tables():
    """The form descriptions of emboss_setup.rs: (plain, for FormNamePrefix "once")."""
    text = open(SETUP_RS, encoding="utf-8").read()

    def table(name):
        body = re.search(r"pub const %s: &\[\(&str, &str\)\] = &\[(.*?)\];" % name, text, re.S).group(1)
        return {k.lower(): v for k, v in re.findall(r'\("([^"]*)", "([^"]*)"\)', body)}

    return table("FORM_NAMES"), table("ONCE_FORM_NAMES")


def parse_models():
    """The models in file order: each {"names": [(name, version)], "props": {lower name: value or True},
    "encodings": [...], "forms": [...]}."""
    models = []
    names = []
    current = None
    depth = 0
    for raw in open(MODELS, encoding="utf-8"):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if current is None:
            if line.startswith('"'):
                m = re.match(r'"([^"]*)"\s*(\S*)', line)
                names.append((m.group(1), m.group(2)))
            elif line == "{":
                current = {"names": names, "props": {}, "encodings": [], "forms": []}
                names = []
                depth = 1
            continue
        if line == "{":
            depth += 1
            continue
        if line == "}":
            depth -= 1
            if depth == 0:
                models.append(current)
                current = None
            continue
        if depth > 1:
            continue  # a serial port settings block
        if line.startswith("Form "):
            m = re.match(r'Form\s+"([^"]*)"\s*=\s*(.*)', line)
            current["forms"].append((m.group(1), m.group(2)))
            continue
        if "=" in line:
            k, v = [p.strip() for p in line.split("=", 1)]
            v = v.strip('"')
            if k.lower() == "encoding":
                current["encodings"].append(v)
            else:
                current["props"][k.lower()] = v
        else:
            current["props"][line.lower()] = True
    return models


def inches(tenths):
    v = int(tenths) / 10
    return ("%g" % v)


def form_rows(model, plain, once):
    prefix = str(model["props"].get("formnameprefix", "")).lower()
    rows = []
    for fid, spec in model["forms"]:
        parts = [p.strip() for p in spec.split(";")]
        size = re.match(r"(\d+)\s*x\s*(\d+)", parts[0])
        name = (once.get(fid.lower()) if prefix == "once" else None) or plain.get(fid.lower()) or fid
        sides = "two pages side by side (folded booklet)" if parts[1].lower().startswith("doublepage") else "one page"
        if "brailleonly" in spec.lower():
            # BrailleOnly = max ; rec ; Interline = max ; rec
            most = re.search(r"BrailleOnly\s*=\s*(\d+\s*x\s*\d+)", spec, re.I)
            inter = re.search(r"Interline\s*=\s*(\d+\s*x\s*\d+)", spec, re.I)
            a, b = (most.group(1) if most else ""), (inter.group(1) if inter else "")
            fit = a if re.sub(r"\s", "", a) == re.sub(r"\s", "", b) else "%s (braille only), %s (with interline print)" % (a, b)
        else:
            fit = parts[2] if len(parts) > 2 else ""
        fit = re.sub(r"\s*x\s*", " cells by ", fit.strip())
        fit = re.sub(r"(\d+)\)", r"\1 lines)", re.sub(r"(by \d+)(?=$| \()", r"\1 lines", fit))
        size_text = "%s by %s inches" % (inches(size.group(1)), inches(size.group(2))) if size else ""
        # The size after the form's name where the name does not already give it.
        rows.append((name if ("inch" in name or not size_text) else "%s, %s" % (name, size_text), sides, fit))
    return rows


def model_section(model, plain, once):
    p = model["props"]
    variants = model["names"]
    # As Embosser Setup's model list shows it: the name, then the Index firmware range when the model gives one.
    labels = [(n + " " + v).strip() for n, v in variants]
    out = ["<h2>%s</h2>" % html.escape(labels[0])]
    if len(labels) > 1:
        out.append("<p>Also listed as %s.</p>" % html.escape(", ".join(labels[1:])))
    facts = []
    if p.get("candointerpoint"):
        facts.append(("Sides", "Embosses on both sides of the paper (interpoint) or on one side."))
    elif p.get("manualinterpoint"):
        facts.append(("Sides", "Embosses one side at a time: for interpoint, BrailleCraft embosses the first sides, then asks you to put the paper back in for the second sides."))
    else:
        facts.append(("Sides", "Embosses on one side of the paper."))
    if p.get("maximumcells") or p.get("maximumlines"):
        # A model that names only one of the two takes the other from the paper (its Forms).
        cells, lines = p.get("maximumcells"), p.get("maximumlines")
        facts.append(("Largest page", "%s, %s." % ("%s cells per line" % cells if cells else "As many cells per line as the paper holds",
                                                   "%s lines per page" % lines if lines else "as many lines as the paper holds")))
    # Write to Port lists com1 to com9 (and paired Bluetooth devices) unless NoSerial, lpt1 to lpt3 unless NoParallel, and FTDI devices with
    # YesFTDI (emboss_setup::ports_with); every setup can also go to a printer or a file.
    ports = []
    if not p.get("noserial"):
        ports.append("a serial port (com1 to com9)")
    if not p.get("noparallel"):
        ports.append("a parallel port (lpt1 to lpt3)")
    if p.get("yesftdi"):
        ports.append("its USB adapter (an FTDI device)")
    # Send to Network, for every model but those that print through their Windows driver (the Tiger driver).
    network = [] if p.get("driver") == "Emb_TigerEmbosserDriver" else ["its address on the network"]
    where = ["a printer set up for it in the system"] + ports + network + ["a file"]
    facts.append(("Connection", "Embossing goes to " + ", ".join(where[:-1]) + " or " + where[-1] + ", as Global, Embosser Setup says."))
    if p.get("windowsdrivername"):
        facts.append(("Found by itself", 'On Windows, a printer that uses the "%s" driver is offered as this model when BrailleCraft looks for embossers.' % p["windowsdrivername"]))
    if p.get("interline"):
        facts.append(("Interline print", "Can print the text above the braille lines."))
    pics = sorted({d for f, d in PICTURES if p.get(f.lower())}, key=lambda d: (not d[0].isdigit(), d))
    if pics:
        facts.append(("Pictures", "Embosses pictures in a document: " + (", ".join(pics[:-1]) + " and " + pics[-1] if len(pics) > 1 else pics[0]) + "."))
    elif p.get("driver") == "Emb_TigerEmbosserDriver":
        # It draws every page through the system's printer driver, pictures too, with no flag of its own.
        facts.append(("Pictures", "Embosses pictures in a document: 2.5 mm dots, 2.0 mm dots and 1.6 mm dots."))
    else:
        facts.append(("Pictures", "Does not emboss pictures: their rows are left out."))
    if model["encodings"]:
        facts.append(("Braille encodings", ", ".join(model["encodings"]) + (" (the first is the one it starts with)" if len(model["encodings"]) > 1 else "") + "."))
    out.append("<dl>")
    for k, v in facts:
        out.append("<dt>%s</dt>\n<dd>%s</dd>" % (html.escape(k), html.escape(v)))
    out.append("</dl>")
    rows = form_rows(model, plain, once)
    if rows:
        out.append("<table>\n<caption>Paper sizes in Embosser Setup</caption>")
        out.append("<tr><th scope=\"col\">Form</th><th scope=\"col\">A sheet holds</th><th scope=\"col\">Most that fits on a page</th></tr>")
        for r in rows:
            out.append("<tr>" + "".join("<td>%s</td>" % html.escape(c) for c in r) + "</tr>")
        out.append("</table>")
    return "\n".join(out)


def page_text(title, models, plain, once):
    names = []
    for m in models:
        for n, _ in m["names"]:
            if n not in names:
                names.append(n)
    body = [
        "<p>%s %s BrailleCraft supports. Choose it in <strong>Global, Embosser Setup</strong> (New, then the model), "
        "where its pages set the port, the paper and the other settings it has; <strong>File, Emboss</strong> then "
        "sends documents to it.</p>" % (html.escape(" and ".join([", ".join(names[:-1]), names[-1]] if len(names) > 1 else names)), "are embossers" if len(names) > 1 else "is an embosser"),
    ]
    for m in models:
        body.append(model_section(m, plain, once))
    body.append('<p>See also <a href="../menus/global/embosser-setup.htm">Global, Embosser Setup</a> and '
                '<a href="../menus/file/emboss.htm">File, Emboss</a>.</p>')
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
""" % (title, GENERATED, title, "\n".join(body))


def index_text(text, by_page):
    """The embosser list page: every model as Embosser Setup lists it, in order, each linking to its page."""
    title = re.search(r"<title>(.*?) - BrailleCraft Help</title>", text).group(1)
    entries = []
    for page, models in by_page.items():
        for m in models:
            for n, v in m["names"]:
                entries.append(((n + " " + v).strip(), page))
    entries.sort(key=lambda e: e[0].lower())
    items = "\n".join('<li><a href="%s">%s</a></li>' % (html.escape(p), html.escape(n)) for n, p in entries)
    body = ("<p>The embosser models BrailleCraft supports, as <strong>Global, Embosser Setup</strong> lists them. Each "
            "page says how the model embosses, where it can be connected, what pictures it embosses and the paper "
            "sizes it takes.</p>\n<ul>\n%s\n</ul>" % items)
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
""" % (title, GENERATED, title, body)


def main():
    plain, once = form_tables()
    models = parse_models()
    by_page = {}
    for m in models:
        page = str(m["props"].get("helppage", "")).lower()
        if page:
            by_page.setdefault(page, []).append(m)
    written = kept = unmatched = 0
    for name in sorted(os.listdir(PAGES)):
        path = os.path.join(PAGES, name)
        text = open(path, encoding="utf-8").read()
        if PLACEHOLDER not in text and GENERATED not in text:
            kept += 1
            continue
        if name.lower() == "index.htm":
            new = index_text(text, by_page)
            if new != text:
                open(path, "w", encoding="utf-8").write(new)
            written += 1
            continue
        group = by_page.get(name.lower())
        if not group:
            unmatched += 1
            print("no model names", path, file=sys.stderr)
            continue
        title = re.search(r"<title>(.*?) - BrailleCraft Help</title>", text).group(1)
        new = page_text(title, group, plain, once)
        if new != text:
            open(path, "w", encoding="utf-8").write(new)
        written += 1
    missing = sorted(set(by_page) - {n.lower() for n in os.listdir(PAGES)})
    for m in missing:
        print("a model's page is missing:", m, file=sys.stderr)
    print("%d pages written, %d written by hand kept, %d with no model, %d missing" % (written, kept, unmatched, len(missing)))


if __name__ == "__main__":
    main()
