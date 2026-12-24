#!/usr/bin/env python3
"""Writes the sample documents (samples/), which the installers put beside the program and the web build offers.

    cargo build -p bc-cli && python3 tools/samples/make_samples.py

The Markdown files beside this script are opened by BrailleCraft's own import through its MCP server and saved as
documents; the poem and the drawing are written here. All of the text is BrailleCraft's own.
"""
import json
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "samples")
BANA = "English (UEB) - BANA"
NEMETH = "English (UEB) - BANA with Nemeth"

POEM = """[es~h1.]The Night Train[ee~h1.]
[es~P1-Poem1.]The night train hums along the line,[l]its windows warm and low;[l]
it counts the bridges, eight and nine,[l]and names the towns below.[ee~P1-Poem1.]
[sk1][es~P1-Poem1.]A sleeper turns, a lantern swings,[l]the dark goes sliding by;[l]
and in the rails a low note sings[l]until the edge of sky.[ee~P1-Poem1.]"""

CHART = """<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400">
<title>Bar chart of rain in four months</title>
<rect width="600" height="400" fill="#fff"/>
<path d="M40 20V370H580" fill="none" stroke="#000" stroke-width="12"/>
<rect x="90" y="250" width="70" height="120"/>
<rect x="215" y="150" width="70" height="220"/>
<rect x="340" y="60" width="70" height="310"/>
<rect x="465" y="200" width="70" height="170"/>
</svg>
"""


class Server:
    def __init__(self):
        exe = os.path.join(ROOT, "target", "debug", "braillecraft-cli")
        self.p = subprocess.Popen([exe, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.n = 0
        self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "samples", "version": "1"}})

    def ask(self, method, params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            answer = json.loads(self.p.stdout.readline())
            if answer.get("id") == self.n:
                return answer

    def tool(self, name, **args):
        result = self.ask("tools/call", {"name": name, "arguments": args})["result"]
        text = result["content"][0]["text"]
        if result.get("isError"):
            raise SystemExit(f"{name}: {text}")
        return text


def main():
    os.makedirs(OUT, exist_ok=True)
    s = Server()
    save = lambda name: s.tool("export_file", path=os.path.join(OUT, name))
    for source, name, template in (
        ("getting-started", "Getting started.dxp", BANA),
        ("textbook-page", "Textbook page.dxp", BANA),
        ("math", "Math in UEB.dxp", BANA),
        ("math", "Math in Nemeth.dxp", NEMETH),
    ):
        s.tool("open_document", path=os.path.join(HERE, source + ".md"), template=template)
        save(name)
        if source == "textbook-page":
            save("Word document.docx")
    s.tool("new_document", template=BANA)
    s.tool("type_text", text=POEM.replace("\n", ""))
    save("Poem.dxp")
    with open(os.path.join(OUT, "Bar chart.svg"), "w", encoding="utf-8", newline="\n") as f:
        f.write(CHART)
    print("\n".join(sorted(os.listdir(OUT))))


if __name__ == "__main__":
    main()
