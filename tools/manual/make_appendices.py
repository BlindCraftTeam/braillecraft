#!/usr/bin/env python3
"""Writes the manual's appendices that list what the program knows: the menus with their keys, the codes, the
languages and the embossers (manual/chapters/90, 93, 94 and 95). Run it after the menus, the codes, the languages or the
embossers change, from the repository root: python3 tools/manual/make_appendices.py
"""

import html
import importlib.util
import re
from pathlib import Path

OUT = Path("manual/chapters")
NOTE = "<!-- Written by tools/manual/make_appendices.py; edit that, not this. -->\n"


def write(name, text):
    (OUT / name).write_text(NOTE + text.strip() + "\n", encoding="utf8")


def cell(text):
    return text.replace("|", "\\|")


def menus():
    """Every menu item with its key, from the program's own menu table."""
    source = Path("crates/bc-desktop/src/menu_table.rs").read_text(encoding="utf8")
    lists = dict(re.findall(r"const (\w+): &\[Entry\] = &\[(.*?)\n\];", source, re.S))
    label = lambda s: re.sub(r"&(.)", r"\1", s).replace("\\t", "\t").replace("...", "")
    tops = re.findall(r'\("([^"]+)", (M\d+)\)', source.split("MENU_BAR")[1])

    def rows(key, before=""):
        for kind, text, sub in re.findall(r'Entry::(Item|Menu)\((?:\d+, )?"([^"]*)"(?:, &?(M\d+))?', lists[key]):
            name, _, short = label(text).partition("\t")
            if sub:
                yield from rows(sub, before + name + ", ")
            else:
                yield before + name, short

    out = ["# Appendix A. Menu Commands and Keys", "",
           "<!-- index: menu commands, list of; keys!list of -->",
           "This list has the commands of the menus, in menu order. The languages under **Document, Translation Tables** are in [Appendix E](#appendix-e-languages-and-braille-codes). A Mac has a few other keys; see "
           "[Appendix B](#appendix-b-keys-on-a-mac).", ""]
    for text, key in tops:
        name = label(text)
        out += [f"## The {name} menu", "", f"Table: Commands of the {name} menu", "| Command | Key |", "|-------|--|"]
        items = []
        for name, short in rows(key):
            # the numbers of a margin that have no key share a row, and so do the choices of a table menu
            before, _, number = name.rpartition(", ")
            if (number.isdigit() or before.endswith(" Table") or before.endswith(" Tables")) and not short and items and items[-1][1] == "" and before and items[-1][0].startswith(before + ", "):
                items[-1] = (items[-1][0] + ", " + number, "")
            else:
                items.append((name, short))
        out += [f"| {cell(a)} | {cell(b) or 'None'} |" for a, b in items] + [""]
    write("90-menus.md", "\n".join(out))


def codes():
    """The codes in brackets, by category, from the help pages. The signs and letters of the Code List stand for
    themselves and are left out."""
    out = ["# Appendix D. Codes", "", "<!-- index: codes!list of -->",
           "**Layout, Code List**, or F5, puts any of these in. Many take a number or a word inside the brackets, after the "
           "name: `[sk2]` skips two lines. The Code List also has accented letters, Greek letters and mathematical signs, "
           "which go in as themselves.", ""]
    for page, name in (("page", "Pages"), ("line", "Lines"), ("tab", "Tabs"), ("math", "Mathematics"),
                       ("cbc", "Computer braille"), ("miscellaneous", "Everything else")):
        text = Path(f"help/codes/{page}.htm").read_text(encoding="utf8")
        rows = []
        for row in re.findall(r"<tr>(.*?)</tr>", text, re.S):
            cells = [html.unescape(re.sub(r"<[^>]+>", "", c)).strip() for c in re.findall(r"<td[^>]*>(.*?)</td>", row, re.S)]
            if len(cells) == 2 and cells[0].startswith("["):
                what = re.sub(r"^\S+ \((.*)\)$", r"\1", cells[1])
                rows.append(f"| `{cells[0]}` | {cell(what[0].upper() + what[1:])} |")
        out += [f"## {name}", "", f"Table: Codes for {name.lower()}" if name != "Everything else" else "Table: Other codes",
                "| Code | What it does |", "|--|------|"] + rows + [""]
    write("93-codes.md", "\n".join(out))


def languages():
    rows = []
    for line in Path("tables/languages.tsv").read_text(encoding="utf8").splitlines():
        if line and not line.startswith("#"):
            f = line.split("\t")
            steps = len(f[7].split(" | ")) if len(f) > 7 and f[7] else 0
            regions = [r.replace("America", "Western Hemisphere") for r in f[1].split(",")]
            where = "All" if len(regions) == 5 else ", ".join(regions).replace("Debug", "All Regions only")
            rows.append((f[0], where, f[2], str(steps) if steps else "None"))
    rows.sort(key=lambda r: r[0].casefold())
    out = ["# Appendix E. Languages and Braille Codes", "", "<!-- index: languages!list of -->",
           f"BrailleCraft translates these {len(rows)} languages and braille codes. The region is where "
           "**Document, Translation Tables** lists the language. The code goes in `[lnb~]` to switch to the language inside "
           "a document, such as `[lnb~fra]`. The last column tells how many steps for learners the language has under "
           "**Document, Learning Tables**.", "",
           "Table: Languages and braille codes", "| Language | Region | Code | Learning steps |", "|------|----|---|--|"]
    out += [f"| {cell(n)} | {r} | `{c}` | {s} |" for n, r, c, s in rows]
    write("94-languages.md", "\n".join(out))
    return len(rows)


def embossers():
    """The models as the help's embosser pages have them, read by that tool."""
    spec = importlib.util.spec_from_file_location("pages", "tools/help/make_embosser_pages.py")
    pages = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pages)
    rows = []
    for m in pages.parse_models():
        p = m["props"]
        sides = "Yes" if p.get("candointerpoint") else "By turning the paper" if p.get("manualinterpoint") else "No"
        dots = sorted({t.split()[0] for flag, t in pages.PICTURES if p.get(flag.lower()) and t[0].isdigit()}, reverse=True)
        if p.get("driver") == "Emb_TigerEmbosserDriver":
            dots = ["2.5", "2.0", "1.6"]       # drawn through the system's printer driver, with no flag
        picture = any(p.get(flag.lower()) for flag, _ in pages.PICTURES)
        for name, version in m["names"]:
            rows.append(((name + " " + version).strip(), p.get("maximumcells", "By paper"), sides,
                         ", ".join(dots) + " mm" if dots else "Yes" if picture else "No"))
    rows = sorted(set(rows), key=lambda r: r[0].casefold())
    out = ["# Appendix F. Embossers", "", "<!-- index: embosser!list of models -->",
           "These are the models in the list of **Global, Embosser Setup**. *Cells* is the most cells on a line. *Both sides* "
           "tells whether the model embosses interpoint. *Pictures* gives the distances between dots that it can emboss "
           "pictures with; *Yes* means the embosser draws the whole page as dots.", "",
           "If your model is not here, look in its manual for a model it can stand in for, or try **Generic**.", "",
           "Table: Embosser models", "| Model | Cells | Both sides | Pictures |", "|------|--|---|---|"]
    out += [f"| {cell(a)} | {b} | {c} | {d} |" for a, b, c, d in rows]
    write("95-embossers.md", "\n".join(out))
    return len(rows)


menus()
codes()
print(languages(), "languages,", embossers(), "embosser names")
