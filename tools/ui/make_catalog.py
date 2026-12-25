#!/usr/bin/env python3
"""The interface's texts for translators (docs/interface-languages.md): collects them from the source into
tables/ui/braillecraft.pot, and starts, updates and checks the catalog of a language.

    python3 tools/ui/make_catalog.py             write tables/ui/braillecraft.pot
    python3 tools/ui/make_catalog.py --verify    fail when it is not up to date, or a catalog has a mistake
    python3 tools/ui/make_catalog.py de          start tables/ui/de.po, or bring it up to date and check it
    python3 tools/ui/make_catalog.py --pseudo F  write a catalog to F with every text marked, to find the ones left out

Run from the repository root.
"""

import glob
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

from rust_strings import js_strings, rust_strings, unescape

FOLDER = "tables/ui"
POT = FOLDER + "/braillecraft.pot"
LIST = FOLDER + "/languages.tsv"
# The functions that look up the text they are given.
SHOWN_BY = r"\b(?:tr!|mark!|message|yes_no|yes_no_cancel|ok_cancel|error_box|note_box|open_dialog|labelled|button)\(\s*(?:&bar, &right, |&bs, &p, |&s, &p, |\d+, Some\()?$"
JS_SHOWN_BY = r"(?<![\w.])(?:tr|mark|option|message|yesNo|okCancel|yesNoCancel|messageBox|noteBox|errorBox|newDialog|ownDialog|sayProgress|sayWork|loadOcr|announce|chooseFrom|askText|saveAs)\(\s*$"
PLACE = re.compile(r"\{\w*\}|%[ds]")


def cut(text):
    """What is translated of a menu item (the shortcut after a tab is not) and of file types (their endings are not)."""
    if "|" in text and "*" in text:
        return [re.split(r" \(\*", p)[0] for p in text.split("|")[::2]]
    text = text.split("\t")[0] if re.search(r"\t(\w+\+)*\w", text) else text
    return [re.split(r" \(\*\.", text)[0]]


def tagged(source):
    """The texts of the JavaScript templates tr`...`: {} for each ${value}, which may hold a template itself."""
    for m in re.finditer(r"(?<![\w.])tr`", source):
        i, text = m.end(), ""
        while source[i] != "`":
            if source.startswith("${", i):
                i = after_value(source, i + 2)
                text += "{}"
            else:
                step = 2 if source[i] == "\\" else 1
                text += source[i:i + step]
                i += step
        yield unescape(text)


def after_value(source, i):
    """The place after the } that ends a template's value beginning at `i`."""
    while source[i] != "}":
        if source[i] == "{":
            i = after_value(source, i + 1)
        elif source[i] in "\"'`":
            quote_mark, i = source[i], i + 1
            while source[i] != quote_mark:
                if quote_mark == "`" and source.startswith("${", i):
                    i = after_value(source, i + 2)
                else:
                    i += 2 if source[i] == "\\" else 1
            i += 1
        else:
            i += 1
    return i + 1


def collect():
    """The texts in the order of their files: text -> the files it is in."""
    out = {}

    def add(text, where):
        for t in cut(text):
            if re.search(r"[^\W\d_]", PLACE.sub("", t)):
                files = out.setdefault(t, [])
                if where not in files:
                    files.append(where)

    encodings = "ui/fonts/encodings.json"
    for e in sorted(json.load(open(encodings, encoding="utf-8")), key=lambda e: e["order"]):
        add(e["name"], encodings)
    menu = "crates/bc-desktop/src/menu_table.rs"
    for _, _, text in rust_strings(open(menu, encoding="utf-8").read()):
        add(text, menu)
    for xrc in sorted(glob.glob("ui-native/*.xrc")):
        for e in ET.parse(xrc).iter():
            if e.tag.split("}")[-1] in ("title", "label", "item") and not len(e) and (e.text or "").strip():
                add(e.text.replace("\\n", "\n").replace("\\t", "\t"), xrc)
    for f in sorted(glob.glob("crates/*/src/**/*.rs", recursive=True)):
        if f in (menu, "crates/bc-core/src/ui_text.rs"):
            continue
        for _, before, text in rust_strings(open(f, encoding="utf-8").read()):
            # The Code List's codes carry their descriptions beside their category's bit.
            if re.search(SHOWN_BY, before) or f.endswith("/menu_codes.rs") and re.search(r"\(\"[^\"]*\", 0x\w+, $", before):
                add(text, f)
    # A text with values has another name for each place than the program's, or none: it is the same text.
    places = {PLACE.sub("{}", t): t for t in out if "{" in t}
    page = open("ui-web/app.js", encoding="utf-8").read()
    for text in tagged(page):
        add(places.get(text, text), "ui-web/app.js")
    for _, before, text in js_strings(page):
        if re.search(JS_SHOWN_BY, before) and "${" not in text:
            add(text, "ui-web/app.js")
    for tag in re.findall(r"<[^>]* data-tr\b[^>]*>[^<]*", open("ui-web/index.html", encoding="utf-8").read()):
        add(tag.split(">")[1], "ui-web/index.html")
    for tag in re.findall(r"<[^>]* data-tr-label\b[^>]*>", open("ui-web/index.html", encoding="utf-8").read()):
        add(re.search(r'aria-label="([^"]*)"', tag).group(1), "ui-web/index.html")
    for f in catalogs():
        add(read(f)[1].get("X-English-Name", ""), f)
    return out


def catalogs():
    return sorted(glob.glob(FOLDER + "/*.po"))


def quote(s):
    s = s.replace("\\", "\\\\").replace('"', '\\"').replace("\t", "\\t").replace("\r", "\\r")
    lines = [part + "\\n" for part in s.split("\n")]
    lines[-1] = lines[-1][:-2]
    lines = [x for x in lines if x] or [""]
    return '"%s"' % lines[0] if len(lines) == 1 else '""\n' + "\n".join('"%s"' % x for x in lines)


def unquote(s):
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t", "r": "\r"}.get(m.group(1), m.group(1)), s.strip()[1:-1])


def read(path):
    """A catalog: its entries (English -> [translation, fuzzy, the translator's comments]) and its header's fields."""
    entries, comments, fuzzy, into = {}, [], False, None
    texts = {"msgid": None, "msgstr": ""}

    def keep():
        nonlocal comments, fuzzy
        if texts["msgid"] is not None:
            entries[texts["msgid"]] = [texts["msgstr"], fuzzy, comments]
            comments, fuzzy = [], False
        texts.update(msgid=None, msgstr="")

    for n, line in enumerate(open(path, encoding="utf-8-sig"), 1):
        line = line.strip()
        if line.startswith("#") or not line:
            if texts["msgid"] is not None:
                keep()
            if line.startswith("#,"):
                fuzzy |= "fuzzy" in line
            elif re.match(r"# |#$", line):
                comments.append(line)
        elif line.startswith('"') and into:
            texts[into] += unquote(line)
        elif m := re.match(r"(msgid|msgstr) (\".*\")$", line):
            if m.group(1) == "msgid" and texts["msgid"] is not None:
                keep()
            into = m.group(1)
            texts[into] = unquote(m.group(2))
        else:
            sys.exit(f"{path}:{n}: not a line of a catalog: {line}")
    keep()
    head = entries.pop("", ["", False, []])
    fields = dict(re.match(r"([^:]+):\s*(.*)", x).groups() for x in head[0].splitlines() if ":" in x)
    return entries, fields, head[2]


def write(path, texts, translations, fields, comments):
    out = list(comments)
    out += ['msgid ""', "msgstr " + quote("".join(f"{k}: {v}\n" for k, v in fields.items())), ""]
    for text, files in texts.items():
        done, fuzzy, notes = translations.get(text, ["", False, []])
        out += notes + ["#: " + f for f in files]
        if fuzzy:
            out.append("#, fuzzy")
        out += ["msgid " + quote(text), "msgstr " + quote(done), ""]
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out).rstrip("\n") + "\n")


def mnemonic(s):
    m = re.search(r"&([^&\s])", s.replace("&&", ""))
    return m and m.group(1)


def mistakes(text, done):
    """What is wrong with a translation: these would show wrongly."""
    if sorted(PLACE.findall(text)) != sorted(PLACE.findall(done)):
        yield "the places for values differ: " + " ".join(PLACE.findall(text))
    if bool(mnemonic(text)) != bool(mnemonic(done)):
        yield "an & before the letter Alt chooses it by is " + ("missing" if mnemonic(text) else "not in the English text")
    if text.startswith("\n") != done.startswith("\n") or text.endswith("\n") != done.endswith("\n"):
        yield "the line ends at its start or end differ"


def check(path, texts):
    entries, fields, _ = read(path)
    bad = 0
    for field in ("Language", "X-Native-Name", "X-English-Name"):
        if not fields.get(field):
            print(f"{path}: the header has no {field}")
            bad += 1
    if fields.get("Language") and fields["Language"] != os.path.basename(path)[:-3]:
        print(f"{path}: the header says Language: {fields['Language']}")
        bad += 1
    for text, (done, fuzzy, _) in entries.items():
        if text in texts and done and not fuzzy:
            for m in mistakes(text, done):
                print(f"{path}: {m}\n    {text!r}\n    {done!r}")
                bad += 1
    done = sum(1 for t in texts if entries.get(t, [""])[0] and not entries[t][1])
    print(f"{path}: {done} of {len(texts)} texts translated")
    return bad


HEADER = {
    "Project-Id-Version": "BrailleCraft",
    "Language": "",
    "MIME-Version": "1.0",
    "Content-Type": "text/plain; charset=UTF-8",
    "Content-Transfer-Encoding": "8bit",
    "X-Native-Name": "",
    "X-English-Name": "",
}


def languages():
    """tables/ui/languages.tsv, the web page's list: a language's tag, its own name and its English name."""
    lines = []
    for f in catalogs():
        fields = read(f)[1]
        lines.append("\t".join([os.path.basename(f)[:-3], fields.get("X-Native-Name", ""), fields.get("X-English-Name", "")]) + "\n")
    return "".join(lines)


def main():
    args = sys.argv[1:]
    texts = collect()
    if args[:1] == ["--pseudo"]:
        marked = {t: ["\u27e6" + t.replace("&", "") + "\u27e7" if not mnemonic(t) else "\u27e6" + t + "\u27e7", False, []] for t in texts}
        write(args[1], texts, marked, HEADER | {"Language": "qaa", "X-Native-Name": "Marked", "X-English-Name": "Marked"}, [])
        return
    if args and not args[0].startswith("-"):
        path = f"{FOLDER}/{args[0]}.po"
        if os.path.exists(path):
            entries, fields, comments = read(path)
        else:
            entries, fields, comments = {}, HEADER | {"Language": args[0]}, [f"# BrailleCraft's menus, dialogs and messages, {args[0]}."]
        gone = [t for t, e in entries.items() if t not in texts and e[0]]
        for t in gone:
            print(f"no longer in the program: {t!r}: {entries[t][0]!r}")
        write(path, texts, entries, fields, comments)
        open(LIST, "w", encoding="utf-8").write(languages())
        sys.exit(1 if check(path, texts) else 0)
    before = open(POT, encoding="utf-8").read() if os.path.exists(POT) else ""
    new = POT if args != ["--verify"] else POT + ".new"
    write(new, texts, {}, HEADER, ["# BrailleCraft's menus, dialogs and messages. Written by tools/ui/make_catalog.py; do not edit by hand."])
    print(f"{len(texts)} texts")
    if args == ["--verify"]:
        now = open(new, encoding="utf-8").read()
        os.remove(new)
        bad = sum(check(f, texts) for f in catalogs())
        old = now != before or not os.path.exists(LIST) or open(LIST, encoding="utf-8").read() != languages()
        if old:
            print(f"{POT} or {LIST} is not up to date: run python3 tools/ui/make_catalog.py")
        sys.exit(1 if bad or old else 0)
    open(LIST, "w", encoding="utf-8").write(languages())


main()
