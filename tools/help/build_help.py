#!/usr/bin/env python3
"""Checks the help folder (help/) and writes its search list, help/search.json.

Checks, each failure printed and the run ending with status 1:
- help.hhp names the contents file, the index file and the home page, and they exist;
- every entry of the contents (contents.hhc) and of the index (index.hhk) has a name and points at a page that exists;
- every page the help map gives (crates/bc-core/src/help_map.rs: the command and dialog pages) exists;
- every link and picture in every page (href and src, the part before "#") points at a file that exists; links
  that leave the folder (http:, https:, mailto:) are not followed;
- every page is reached from the contents (a page only the index or a link reaches is reported, not failed).

Pages that still say "This page is still to be written." are counted in the last line, not failed.

help/search.json: one entry per page, in path order: {"page", "title", "text"}, the text being the page's words
without its tags, in lower case, each word once, for the Search tab of the desktop viewer and of the web help.

Run from the repository root: python3 tools/help/build_help.py
"""

import html
import json
import os
import re
import sys
from html.parser import HTMLParser

HELP = "help"
MAP_RS = "crates/bc-core/src/help_map.rs"
OUT = os.path.join(HELP, "search.json")


class Page(HTMLParser):
    """A page's title, its words and its links."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.title = ""
        self.words = []
        self.links = []
        self._in_title = False
        self._skip = 0

    def handle_starttag(self, tag, attrs):
        if tag == "title":
            self._in_title = True
        if tag in ("script", "style"):
            self._skip += 1
        for k, v in attrs:
            if k in ("href", "src") and v:
                self.links.append(v)

    def handle_endtag(self, tag):
        if tag == "title":
            self._in_title = False
        if tag in ("script", "style") and self._skip:
            self._skip -= 1

    def handle_data(self, data):
        if self._in_title:
            self.title += data
        elif not self._skip:
            self.words.extend(re.findall(r"\w+", data.lower()))


def sitemap(path):
    """The (name, page) entries of a contents or index file."""
    text = open(path, encoding="utf-8").read()
    out = []
    for obj in re.findall(r"<object\b.*?</object>", text, re.I | re.S):
        params = dict(
            (n.lower(), html.unescape(v))
            for n, v in re.findall(r'<param\s+name="([^"]*)"\s+value="([^"]*)"', obj, re.I)
        )
        out.append((params.get("name", ""), params.get("local", "")))
    return out


def main():
    errors = []
    project = dict(
        line.split("=", 1) for line in open(os.path.join(HELP, "help.hhp"), encoding="utf-8").read().splitlines()
        if "=" in line
    )
    for key in ("Contents file", "Index file", "Default topic"):
        if not os.path.isfile(os.path.join(HELP, project.get(key, ""))):
            errors.append(f"help.hhp: {key} {project.get(key)!r} does not exist")

    pages = sorted(
        os.path.relpath(os.path.join(d, f), HELP).replace(os.sep, "/")
        for d, _, files in os.walk(HELP)
        for f in files
        if f.endswith(".htm")
    )
    in_contents = set()
    for key in ("Contents file", "Index file"):
        name = project.get(key, "")
        for title, page in sitemap(os.path.join(HELP, name)):
            if not title or not os.path.isfile(os.path.join(HELP, page)):
                errors.append(f"{name}: entry {title!r} points at {page!r}, which does not exist")
            if key == "Contents file":
                in_contents.add(page)

    for page in re.findall(r'\(\d+, "([^"]+\.htm)"\)', open(MAP_RS, encoding="utf-8").read()):
        if not os.path.isfile(os.path.join(HELP, page)):
            errors.append(f"help_map.rs: page {page} does not exist")

    entries = []
    unwritten = []
    for page in pages:
        p = Page()
        text = open(os.path.join(HELP, page), encoding="utf-8").read()
        p.feed(text)
        if "This page is still to be written." in text:
            unwritten.append(page)
        for link in p.links:
            if re.match(r"^[a-z]+:", link, re.I):
                continue
            target = link.split("#", 1)[0]
            if target and not os.path.isfile(os.path.normpath(os.path.join(HELP, os.path.dirname(page), target))):
                errors.append(f"{page}: link {link!r} does not resolve")
        title = re.sub(r"\s+-\s+BrailleCraft Help$", "", p.title.strip())
        if not title:
            errors.append(f"{page}: no title")
        entries.append({"page": page, "title": title, "text": " ".join(dict.fromkeys(p.words))})
        if page not in in_contents:
            print(f"note: {page} is not in the contents")

    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(entries, f, ensure_ascii=False, indent=0)
        f.write("\n")
    for e in errors:
        print(e)
    # Pages that still hold the placeholder are counted, not failed: the help text is still being written (plan lines
    # B9 and B10), and a count of problems alone read as if every page were done.
    print(f"{len(pages)} pages, {len(unwritten)} still to be written, {len(errors)} problems; wrote {OUT}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
