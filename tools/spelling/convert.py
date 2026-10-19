"""Converts a spell-check dictionary in the .dcb trie format (english.dcb) into BrailleCraft's word list,
tables/spelling/en.words (re/spec/37-spelling.md section 1).

Usage: python3 -I convert.py <english.dcb> <out.words> [<leave-out.txt>]

Words listed one per line in the optional third file are left out of the output (the owner keeps that list).

The .dcb file: "\\xFFDSI", three big-endian shorts (file type 7, then 1 and 1); from offset 10 little-endian
parameters (i32 offset of the root table, i16, u16 x5, the last of them the longest word, i16 the dictionary flavour,
0); at the root offset 256 i32 node offsets, one per first byte (0 = no words). A node: u16 length of its suffix data,
u8 number of suffixes, u8 number of children, the suffixes (each ending in a zero byte), then per child its byte and
the i32 offset of its node. The node reached by the bytes P holds the words P + s for each suffix s. Bytes are the
one-byte internal code, CP437 (the file holds only the apostrophe, A to Z, a to z and 0x8C).

The output, UTF-8 with LF line ends: lines starting "#" are comments (the header below), then one word per line in
byte order. The program reads it as a set; order and case are kept as the file has them.
"""
import struct
import sys

HEADER = """# BrailleCraft spell-check word list (English). One word per line, UTF-8, in byte order; lines starting
# with "#" are comments. A word is looked up exactly as written here (case and apostrophes count); see
# re/spec/37-spelling.md for how the spell checker uses it. Made by tools/spelling/convert.py.
"""


def words_of(d):
    if d[:4] != b"\xffDSI":
        sys.exit("not a .dcb file (no \\xFFDSI)")
    _kind, one, two = struct.unpack(">HHH", d[4:10])
    root, _p14, _p16, _p18, _p20, _p22, longest, flavour = struct.unpack("<ihHHHHHh", d[10:28])
    if one != 1 or two != 1 or flavour != 0:
        sys.exit("unexpected .dcb header")
    roots = struct.unpack("<256i", d[root:root + 1024])
    out = []
    covered = 46 + 1024
    for b in range(256):
        if not roots[b]:
            continue
        stack = [(roots[b], bytes([b]))]
        while stack:
            off, prefix = stack.pop()
            n = d[off] | d[off + 1] << 8
            ns, nc = d[off + 2], d[off + 3]
            for s in d[off + 4:off + 4 + n].split(b"\0")[:ns]:
                out.append(prefix + s)
            p = off + 4 + n
            kids = []
            for _ in range(nc):
                kids.append((d[p], struct.unpack("<i", d[p + 1:p + 5])[0]))
                p += 5
            covered += p - off
            for c, o in reversed(kids):
                stack.append((o, prefix + bytes([c])))
    # Self-checks: every byte of the file is a node, and no word is longer than the header says.
    if covered != len(d):
        sys.exit("nodes cover %d of %d bytes" % (covered, len(d)))
    if max(map(len, out)) != longest:
        sys.exit("longest word %d, header says %d" % (max(map(len, out)), longest))
    return out


def main(src, dst, leave_out=None):
    drop = set(open(leave_out, encoding="utf-8").read().split("\n")) if leave_out else set()
    words = set(w.decode("cp437") for w in words_of(open(src, "rb").read())) - drop
    words = sorted(words, key=lambda w: w.encode("utf-8"))
    with open(dst, "w", encoding="utf-8", newline="\n") as f:
        f.write(HEADER)
        for w in words:
            f.write(w + "\n")
    print("%d words written to %s" % (len(words), dst))


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    main(*sys.argv[1:])
