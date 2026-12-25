"""Reads the string literals of Rust and JavaScript source, for make_catalog.py: (line, what stands before it, text),
with comments and Rust test modules left out."""
import re

RUST = re.compile(
    r"""//[^\n]*|/\*.*?\*/"""  # comments
    r"""|b?r(?P<h>\#*)"(?P<raw>.*?)"(?P=h)"""  # raw strings
    r"""|b?'(?:[^'\\\n]|\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.))'"""  # characters
    r"""|(?P<b>b?)"(?P<s>(?:[^"\\]|\\.)*)\"""",
    re.S,
)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'", "`": "`", "$": "$"}


def unescape(s):
    s = re.sub(r"\\\r?\n\s*", "", s)

    def one(m):
        x = m.group(1)
        if x[0] == "u":
            return chr(int(x[2:-1] if x[1] == "{" else x[1:], 16))
        if x[0] == "x":
            return chr(int(x[1:], 16))
        return ESCAPES.get(x, x)

    return re.sub(r"\\(u\{[0-9a-fA-F]+\}|u[0-9a-fA-F]{4}|x[0-9a-fA-F]{2}|.)", one, s, flags=re.S)


def blank(s, a, b):
    """`s` with a..b written over by spaces, its line ends kept."""
    return s[:a] + re.sub(r"[^\n]", " ", s[a:b]) + s[b:]


def without_tests(s):
    """The source with its `#[cfg(test)] mod x { ... }` blocks blanked (their braces matched outside literals)."""
    while True:
        m = re.search(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))? )?mod \w+ \{", s)
        if not m:
            return s
        depth, i = 1, m.end()
        while depth and i < len(s):
            t = RUST.match(s, i)
            if t and t.group(0):
                i = t.end()
                continue
            depth += {"{": 1, "}": -1}.get(s[i], 0)
            i += 1
        s = blank(s, m.start(), i)


def rust_strings(source):
    source = without_tests(source)
    for m in RUST.finditer(source):
        if m.group("s") is None or m.group("b"):
            continue
        yield source.count("\n", 0, m.start()) + 1, source[max(0, m.start() - 60):m.start()], unescape(m.group("s"))


JS = re.compile(
    r"""//[^\n]*|/\*.*?\*/"""
    r"""|(?<=[=(,:!&|?;\n{}])\s*/(?![*/ ])(?:[^/\\\n\[]|\\.|\[(?:[^\]\\\n]|\\.)*\])+/[a-z]*"""  # regular expressions
    r"""|"(?P<s>(?:[^"\\\n]|\\.)*)"|'(?P<q>(?:[^'\\\n]|\\.)*)'|`(?P<t>(?:[^`\\]|\\.)*)`""",
    re.S,
)


def js_strings(source):
    for m in JS.finditer(source):
        text = next((m.group(g) for g in ("s", "q", "t") if m.group(g) is not None), None)
        if text is None:
            continue
        yield source.count("\n", 0, m.start()) + 1, source[max(0, m.start() - 60):m.start()], unescape(text)
