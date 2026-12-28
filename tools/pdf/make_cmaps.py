#!/usr/bin/env python3
"""Packs Adobe's character map files (https://github.com/adobe-type-tools/cmap-resources, BSD 3-Clause; Linux
distributions carry them in poppler-data) into vendor/pdf-extract/src/cmaps.bin, which the PDF reader looks named
character maps up in.

  make_cmaps.py [DIRECTORY]     the directory with Adobe-Japan1, Adobe-GB1, ...; default /usr/share/poppler/cMap

The file, zlib-compressed, all numbers LEB128 unless said:
  collections: count; each: name (length byte + bytes), count of characters, then per character number the Unicode
               character as a zigzag difference from the one before plus 1 (0 for none; 0x110000 + n for text n).
  texts:       count; each: length byte + UTF-8.
  maps:        count; each: name, collection, writing mode, parent + 1 (0 for none), count of code ranges
               (bytes, first, last), count of character ranges sorted by first code: first code less the last code
               before, codes in the range less 1, zigzag of the character number less the one expected.
"""
import os, re, sys, zlib

SRC = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/poppler/cMap"
OUT = os.path.join(os.path.dirname(__file__), "..", "..", "vendor", "pdf-extract", "src", "cmaps.bin")
HEX = re.compile(rb"<([0-9a-fA-F]+)>")


def blocks(text, word):
    for m in re.finditer(rb"begin" + word + rb"(.*?)end" + word, text, re.S):
        yield m.group(1)


def read(path):
    text = re.sub(rb"%[^\n]*", b"", open(path, "rb").read())
    m = re.search(rb"/([^\s/]+)\s+usecmap", text)
    parent = m.group(1).decode() if m else None
    m = re.search(rb"/WMode\s+(\d)\s+def", text)
    wmode = int(m.group(1)) if m else 0
    spaces = []
    for b in blocks(text, b"codespacerange"):
        h = HEX.findall(b)
        spaces += [(len(lo) // 2, int(lo, 16), int(hi, 16)) for lo, hi in zip(h[::2], h[1::2])]
    ranges = []
    for b in blocks(text, b"cidrange"):
        for lo, hi, cid in re.findall(rb"<([0-9a-fA-F]+)>\s*<([0-9a-fA-F]+)>\s*(\d+)", b):
            ranges.append((int(lo, 16), int(hi, 16), int(cid)))
    for b in blocks(text, b"cidchar"):
        for code, cid in re.findall(rb"<([0-9a-fA-F]+)>\s*(\d+)", b):
            ranges.append((int(code, 16), int(code, 16), int(cid)))
    return parent, wmode, spaces, ranges, text


def utf16(h):
    return bytes.fromhex(h.decode()).decode("utf-16-be", "replace")


def ucs2(text):
    """A character-number-to-Unicode file: {number: text}."""
    out = {}
    for b in blocks(text, b"bfchar"):
        for cid, u in re.findall(rb"<([0-9a-fA-F]+)>\s*<([0-9a-fA-F]+)>", b):
            out[int(cid, 16)] = utf16(u)
    for b in blocks(text, b"bfrange"):
        for lo, hi, rest in re.findall(rb"<([0-9a-fA-F]+)>\s*<([0-9a-fA-F]+)>\s*(\[[^\]]*\]|<[0-9a-fA-F]+>)", b):
            lo, hi = int(lo, 16), int(hi, 16)
            if rest.startswith(b"["):
                for i, u in enumerate(HEX.findall(rest)):
                    out[lo + i] = utf16(u)
            else:
                first = utf16(rest[1:-1])
                for i in range(hi - lo + 1):
                    out[lo + i] = first[:-1] + chr(ord(first[-1]) + i)
    return {c: t for c, t in out.items() if t and "\ufffd" not in t}


def leb(n):
    out = bytearray()
    while True:
        b, n = n & 0x7F, n >> 7
        out.append(b | (0x80 if n else 0))
        if not n:
            return bytes(out)


def zigzag(n):
    return leb(n << 1 if n >= 0 else (-n << 1) - 1)


def name_bytes(s):
    return bytes([len(s)]) + s.encode()


collections, maps, texts = [], [], []
for d in sorted(os.listdir(SRC)):
    full = os.path.join(SRC, d)
    if not (d.startswith("Adobe-") and os.path.isdir(full)):
        continue
    ordering = d[len("Adobe-"):]
    to_unicode, files = {}, {}
    for f in sorted(os.listdir(full)):
        files[f] = read(os.path.join(full, f))
    table = d + "-UCS2"
    if table in files:
        to_unicode = ucs2(files[table][4])
    # What the table lacks: the first Unicode character that a UTF-32 map gives the number.
    for f, (parent, wmode, spaces, ranges, _) in files.items():
        if "UTF32" in f and wmode == 0:
            for lo, hi, cid in sorted(ranges):
                for i in range(hi - lo + 1):
                    if lo + i < 0x110000 and not 0xD800 <= lo + i < 0xE000:
                        to_unicode.setdefault(cid + i, chr(lo + i))
    if not to_unicode:
        continue  # Adobe-Japan2: its characters are in Japan1 now, and it has no map of its own
    count = max(to_unicode) + 1
    body, before = bytearray(), 0
    for cid in range(count):
        t = to_unicode.get(cid, "")
        if len(t) == 1:
            value = ord(t)
        elif not t:
            value = 0
        else:
            if t not in texts:
                texts.append(t)
            value = 0x110000 + texts.index(t)
        body += zigzag(value - before - 1)
        before = value
    collections.append((ordering, count, bytes(body)))
    for f, (parent, wmode, spaces, ranges, _) in files.items():
        if f.endswith("-UCS2") or f.startswith("Adobe-") or f.startswith("Identity") or "UCS2C" in f or f.startswith("UCS2-"):
            continue
        if not ranges and not parent:
            continue
        maps.append((f, len(collections) - 1, wmode, parent, spaces, sorted(ranges)))

names = [m[0] for m in maps]
assert len(set(names)) == len(names), "a map name twice"
out = bytearray(leb(len(collections)))
for ordering, count, body in collections:
    out += name_bytes(ordering) + leb(count) + body
out += leb(len(texts))
for t in texts:
    out += bytes([len(t.encode())]) + t.encode()
out += leb(len(maps))
total = 0
for f, coll, wmode, parent, spaces, ranges in maps:
    out += name_bytes(f) + leb(coll) + leb(wmode) + leb(names.index(parent) + 1 if parent in names else 0)
    out += leb(len(spaces))
    for width, lo, hi in spaces:
        out += leb(width) + leb(lo) + leb(hi)
    out += leb(len(ranges))
    last, expect = -1, 0
    for lo, hi, cid in ranges:
        assert lo > last, f"{f}: ranges overlap at {lo:x}"
        out += leb(lo - last - 1) + leb(hi - lo) + zigzag(cid - expect)
        last, expect = hi, cid + hi - lo + 1
    total += len(ranges)
packed = zlib.compress(bytes(out), 9)
open(OUT, "wb").write(packed)
print(f"{len(collections)} collections, {len(maps)} maps, {total} ranges, {len(texts)} texts; {len(out)} bytes, {len(packed)} packed")
