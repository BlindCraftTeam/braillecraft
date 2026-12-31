#!/usr/bin/env python3
"""Make tables/japanese/words.dic, the dictionary that gives Japanese text in kanji its readings.

    build_dictionary.py <checkout of github.com/nishimotz/libkuraji-jtalk-dic>

The words are NAIST-JDIC's with the additions and corrections of libkuraji-jtalk-dic, whose filter_jdic.py is run
over them (both BSD; tables/japanese/LICENSE.txt). The file is a zlib stream of four parts, each after its length in
four bytes (little endian): the connection costs (16-bit numbers, a row for each class on the left), the parts of
speech (a line each), the words for unknown text by kind of character, and the words sorted by their UTF-8 bytes. A
word's line: written form, class, cost, part of speech (line number), base form, kana, sound, braille kana; a field
that is empty is the same as the one before it (base form: as the written form).
"""
import hashlib
import struct
import sys
import zlib
from pathlib import Path


def main():
    source = Path(sys.argv[1]) / "src/nvdajp-jtalk-dic"
    data = source / "naist-jdic-source"
    sys.path.insert(0, str(source))
    from filter_jdic import filter_jdic

    rows = [filter_jdic(line) for line in (data / "naist-jdic.csv").read_text("euc-jp").splitlines()]
    for name in ("nvdajp-custom-dic.csv", "nvdajp-tankan-dic.csv"):
        rows += (data / name).read_text("utf-8").splitlines()
    rows = [r.split(",") for r in rows if r]

    speech = {}

    def number(fields):
        return speech.setdefault("\t".join(fields), len(speech))

    words = set()
    for r in rows:
        written, left, right, cost = r[:4]
        assert left == right and len(r) in (15, 16), r
        base, kana, sound = r[10:13]
        braille = r[15] if len(r) > 15 else ""
        fields = [written, left, cost, str(number(r[4:10])), "" if base == written else base, kana, "" if sound == kana else sound, braille]
        assert not any(c in f for f in fields for c in "\t\n"), r
        words.add(tuple(fields))
    words = sorted(words, key=lambda f: (f[0].encode(), f))

    unknown = []
    for line in (data / "unk.def").read_text("euc-jp").splitlines():
        f = line.split(",")
        assert f[1] == f[2]
        unknown.append("\t".join([f[0], f[1], f[3], str(number(f[4:10]))]))

    lines = (data / "matrix.def").read_text("ascii").splitlines()
    size, across = map(int, lines[0].split())
    assert size == across
    costs = [0] * (size * size)
    for line in lines[1:]:
        left, right, cost = map(int, line.split())
        costs[left * size + right] = cost

    parts = [
        struct.pack("<%dh" % len(costs), *costs),
        "\n".join(speech).encode(),
        "\n".join(unknown).encode(),
        "\n".join("\t".join(w) for w in words).encode(),
    ]
    out = zlib.compress(b"".join(struct.pack("<I", len(p)) + p for p in parts), 9)
    path = Path(__file__).resolve().parents[2] / "tables/japanese/words.dic"
    path.write_bytes(out)
    print(f"{path}: {len(words)} words, {len(out)} bytes, sha256 {hashlib.sha256(out).hexdigest()}")


main()
