#!/usr/bin/env python3
"""Writes help/licenses.htm: the licences of what BrailleCraft is built with.

    python3 tools/licenses/make_licenses.py

The page holds the NOTICE file, then each Rust library built into the desktop program, the MCP server or the web build
(cargo metadata of Cargo.lock; build tools and test libraries are left out) under the licence text it carries, each
text once. Where a library offers a choice, BrailleCraft takes MIT when it is offered, else Apache-2.0. Run it after
Cargo.lock or NOTICE changes, with the libraries downloaded (cargo fetch).
"""
import collections
import html
import json
import os
import re
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LICENCE_FILE = re.compile(r"(?i)(licen[sc]e|copying|unlicense|copyright|notice)")
TEXT_FILE = re.compile(r"(?i)\.(html|tmpl|rs|toml)$")


def shipped():
    """The packages built into a program, outside this workspace."""
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT, capture_output=True, text=True, check=True).stdout
    data = json.loads(out)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    members = set(data["workspace_members"])
    seen, todo = set(), list(members)
    while todo:
        at = todo.pop()
        if at in seen:
            continue
        seen.add(at)
        # A plain dependency only (kind None); one that is itself a macro runs in the compiler.
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    found = [packages[i] for i in seen - members]
    return sorted(found, key=lambda p: (p["name"].lower(), p["version"]))


def files_of(package):
    """The licence files that apply: of a choice, the MIT one when there is one, else the Apache one, with any notice."""
    folder = os.path.dirname(package["manifest_path"])
    names = sorted(n for n in os.listdir(folder) if LICENCE_FILE.match(n) and not TEXT_FILE.search(n) and os.path.isfile(os.path.join(folder, n)))
    licence = package["license"] or ""
    if " AND " not in licence:
        for wanted in ("mit", "apache"):
            chosen = [n for n in names if wanted in n.lower()]
            if chosen and wanted in licence.lower():
                names = chosen + [n for n in names if n.lower().startswith(("notice", "copyright"))]
                break
    texts = []
    for n in names:
        with open(os.path.join(folder, n), encoding="utf-8", errors="replace") as f:
            texts.append(f.read().replace("\r\n", "\n").strip("\n"))
    return texts


def main():
    texts = collections.OrderedDict()
    without = []
    packages = shipped()
    for p in packages:
        label = f"{p['name']} {p['version']}"
        found = files_of(p)
        if not found:
            without.append((label, p["license"] or "", ", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]), p["repository"] or ""))
        for text in found:
            texts.setdefault(re.sub(r"\s+", " ", text), (text, []))[1].append(label)
    with open(os.path.join(ROOT, "NOTICE"), encoding="utf-8") as f:
        notice = f.read().strip()
    e = html.escape
    out = [
        "<!DOCTYPE html>", '<html lang="en">', "<head>", '<meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        "<title>Licenses - BrailleCraft Help</title>",
        "<style>pre { white-space: pre-wrap; }</style>",
        "</head>", "<body>", "<main>", "<h1>Licenses</h1>",
        "<p>BrailleCraft is free software. This page gives its own license and those of the software, fonts and models it is",
        "built with.</p>",
        "<h2>BrailleCraft and what comes with it</h2>",
    ]
    for block in re.split(r"\n\s*\n", notice):
        out.append(f"<p>{e(' '.join(block.split()))}</p>")
    out += ["<h2>Rust libraries</h2>", f"<p>{len(packages)} libraries are built into the programs. Each license is given once, after the libraries it covers.</p>"]
    if without:
        out += ["<h3>Libraries that carry no license file</h3>", "<p>These name their license in their package. The texts of the MIT License and the Apache License, Version 2.0, are below.</p>", "<ul>"]
        for label, licence, authors, repository in without:
            out.append("<li>" + e("; ".join(x for x in (label, licence, authors, repository) if x)) + "</li>")
        out.append("</ul>")
    for name in ("LICENSE-MIT", "LICENSE-APACHE"):
        with open(os.path.join(ROOT, name), encoding="utf-8") as f:
            text = f.read().strip("\n")
        texts.setdefault(re.sub(r"\s+", " ", text), (text, []))[1].insert(0, "BrailleCraft")
    for text, labels in sorted(texts.values(), key=lambda t: t[1][0].lower()):
        heading = labels[0] if len(labels) == 1 else f"{labels[0]} and {len(labels) - 1} more"
        out.append(f"<h3>{e(heading)}</h3>")
        if len(labels) > 1:
            out.append(f"<p>{e(', '.join(labels))}</p>")
        out.append(f"<pre>{e(text)}</pre>")
    out += ["</main>", "</body>", "</html>", ""]
    page = "\n".join(line.rstrip() for line in "\n".join(out).split("\n"))
    with open(os.path.join(ROOT, "help", "licenses.htm"), "w", encoding="utf-8", newline="\n") as f:
        f.write(page)
    print(f"{len(packages)} libraries, {len(texts)} texts, {len(without)} without a file; wrote help/licenses.htm ({len(page) // 1024} KB)")


if __name__ == "__main__":
    main()
