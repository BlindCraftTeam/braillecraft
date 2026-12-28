#!/usr/bin/env python3
"""Writes crates/bc-core/src/engine/nemeth_signs.txt: Nemeth braille for print signs, each by a list or a rule of The
Nemeth Braille Code for Mathematics and Science Notation 2022 (BANA). A Nemeth table gets a rule for each sign of the
file that it has none for (engine/ueb_signs.rs).

Braille is North American ASCII as the tables write it: "@" is dot 4, "^" dots 4-5, "\\" dots 1-2-5-6.

  make_nemeth_signs.py [--left]     --left lists the arrows that no rule here covers
"""
import os, re, sys, unicodedata

OUT = os.path.join(os.path.dirname(__file__), "..", "..", "crates", "bc-core", "src", "engine", "nemeth_signs.txt")
signs = {}


def put(code, braille, rule):
    signs.setdefault(code, (braille, rule))


def name(c):
    return unicodedata.name(chr(c), "")


# Spaces are spaces, and signs that print nothing are nothing.
for c in range(0x2000, 0x200B):
    put(c, " ", "space")
for c in list(range(0x200B, 0x2010)) + list(range(0x2060, 0x2065)):
    put(c, "", "prints nothing")

# Rule 20, Signs and Symbols of Operation.
for c, b in [(0x2010, "-"), (0x2011, "-"), (0x2012, "-"), (0x2020, "_]"), (0x2021, "__]"), (0x204E, "@#"), (0x2715, "@*"), (0x2716, "@*"),
             (0x2A2F, "@*"), (0x2A09, "@*"), (0x29F5, "_*"), (0x29F9, "_*"), (0x29F8, "_/"), (0x3030, "@,:"), (0x301C, "@:")]:
    put(c, b, "20")
# Rule 23, Miscellaneous Signs and Symbols.
for c, b in [(0x2030, "@00"), (0x20A3, "@f"), (0x20A6, "@n"), (0x20A9, "@w"), (0x20AC, "@e"), (0x2041, "_<"), (0x211E, "@,r"), (0x220E, "@$qed"),
             (0x2032, "'"), (0x2033, "''"), (0x2034, "'''"), (0x2057, "''''"), (0x2A1B, "<!"), (0x2A1C, "%!"), (0x2A16, "!@$4]")]:
    put(c, b, "23")
# 6.1.2 and 6.2: the Hebrew letter the Code gives.
put(0x2135, ",,a", "6.2")

# Rule 21, Signs and Symbols of Comparison: the signs its lists print.
for c, b in [(0x2A7D, '"k:'), (0x2A7E, ".1:"), (0x2A95, ':"k'), (0x2A96, ":.1"), (0x2A99, '.k"k'), (0x2A9A, ".k.1"), (0x2A9B, '.k"k'), (0x2A9C, ".k.1"),
             (0x2AF9, '"k.k'), (0x2AFA, ".1.k"), (0x2AC5, '_"k.k'), (0x2AC6, "_.1.k"), (0x2A73, ".k@:"), (0x2A70, "@:@:.k"), (0x2ABD, '*@_"k]'),
             (0x2ABE, "*@_.1]"), (0x2ABB, '."k@."k]'), (0x2ABC, "..1@..1]"), (0x2AA1, '"k@"k]'), (0x2AA2, ".1@.1]"), (0x2A77, '".k%**<**]'),
             (0x2A2A, '":%*]'), (0x27C2, "$p")]:
    put(c, b, "21")

# Rule 17, Shapes: the basic shapes, filled in (17.3), and with something inside (17.6.1).
SHAPES = [("SQUARE", "4"), ("CIRCLE", "c"), ("DIAMOND", "d"), ("LOZENGE", "d"), ("RECTANGLE", "r"), ("PARALLELOGRAM", "g"), ("PENTAGON", "5"),
          ("HEXAGON", "6"), ("OCTAGON", "8"), ("ELLIPSE", "e"), ("STAR", "s"), ("UP-POINTING TRIANGLE", "t"), ("UP-POINTING SMALL TRIANGLE", "t")]
SIZES = r"(?:(?:VERY )?SMALL |MEDIUM |MEDIUM SMALL |LARGE |HORIZONTAL |VERTICAL )*"
for c in list(range(0x25A0, 0x2600)) + list(range(0x2B00, 0x2C00)) + [0x2605, 0x2606, 0x29EB, 0x25CA]:
    n = name(c)
    for word, letter in SHAPES:
        m = re.fullmatch(r"(WHITE|BLACK) " + SIZES + word, n)
        if m:
            put(c, "$" + ("_" if m.group(1) == "BLACK" else "") + letter, "17")
put(0x25CA, "$d", "17")
put(0x25EF, "$c", "17")
put(0x25BD, ".$", "17")
put(0x25BF, ".$", "17")
for c, b in [(0x23E2, "$z"), (0x2040, "$a"), (0x203F, "$'"), (0x2312, "$a"), (0x2322, "$a"), (0x2323, "$'"), (0x25EB, "$4_$\\]"), (0x29C4, "$4_$9]"),
             (0x29C5, "$4_$5]"), (0x25FA, "$t.r]"), (0x25F8, "$t.r]"), (0x25F9, "$t.r]"), (0x25FF, "$t.r]"), (0x299C, "$[.r]"),
             (0x229B, "$c_$@#]"), (0x29B5, "$c_$:]"), (0x29B6, "$c_$\\]"), (0x29B7, "$c_$$l]"), (0x29B8, "$c_$_*]"), (0x29B9, "$c_$$p]"),
             (0x29C0, '$c_$"k]'), (0x29C1, "$c_$.1]"), (0x29C6, "$4_$@#]"), (0x29C7, "$4_$.*]"), (0x29C8, "$4_$$4]"),
             (0x2A00, "$c_$*]"), (0x2A01, "$c_$+]"), (0x2A02, "$c_$@*]")]:
    put(c, b, "17")
for i in range(26):
    put(0x24B6 + i, "$c_$," + chr(97 + i) + "]", "17.6.1")
    put(0x24D0 + i, "$c_$" + chr(97 + i) + "]", "17.6.1")
for i in range(1, 21):
    put(0x245F + i, f"$c_$#{i}]", "17.6.1")
put(0x24EA, "$c_$#0]", "17.6.1")

# Rule 22, Arrows: built from the parts the name of the sign gives (22.3).
DIRECTIONS = {"LEFTWARDS": ("", "[", ""), "RIGHTWARDS": ("", "", "o"), "UPWARDS": ("<", "", "o"), "DOWNWARDS": ("%", "", "o"),
              "LEFT RIGHT": ("", "[", "o"), "UP DOWN": ("<", "[", "o"), "NORTH EAST": ("^", "", "o"), "NORTH WEST": ("^", "[", ""),
              "SOUTH EAST": (";", "", "o"), "SOUTH WEST": (";", "[", ""), "NORTH WEST AND SOUTH EAST": ("^", "[", "o"),
              "NORTH EAST AND SOUTH WEST": (";", "[", "o")}
SHAFTS = {"": "33", "DOUBLE ": "77", "DASHED ": "3 3", "SQUIGGLE ": "935", "WAVE ": "935", "LONG ": "333", "LONG DOUBLE ": "777"}
ARROW = re.compile(r"(HEAVY |BLACK )?(LONG )?(" + "|".join(sorted(DIRECTIONS, key=len, reverse=True)) + r") (DOUBLE |DASHED |SQUIGGLE |WAVE |BLACK )?ARROW"
                   r"( FROM BAR)?( WITH STROKE| WITH VERTICAL STROKE)?")


def arrow(n):
    m = ARROW.fullmatch(n)
    if not m:
        return None
    bold, long, direction, shaft, bar, stroke = m.groups()
    turn, left, right = DIRECTIONS[direction]
    if bar and left and right:
        return None
    if shaft == "BLACK ":
        bold, shaft = "BLACK ", None  # filled in: boldface (22.6)
    body = SHAFTS.get((long or "") + (shaft or ""))
    if not body:
        return None
    # A bar the arrow starts from is a straight arrowhead at that end (22.7.1).
    if bar:
        left, right = (left, "\\") if left else ("\\", right)
    b = "$" + turn + ("_" if bold else "") + left + body + right
    if b == "$33o":
        b = "$o"  # 22.1
    if stroke == " WITH STROKE":
        return "/" + ("$33o" if b == "$o" else b)  # 21.1
    if stroke:
        return "\\@" + ("$33o" if b == "$o" else b) + "]"  # the list of rule 21: vertical bar through the shaft
    return b


PAIRS = re.compile(r"(\w+) ARROW (OVER|LEFTWARDS OF) (\w+) ARROW")
left_over = []
for c in list(range(0x2190, 0x2200)) + list(range(0x27F0, 0x2800)) + list(range(0x2900, 0x2980)) + list(range(0x2B00, 0x2C00)):
    n = name(c)
    b = arrow(n)
    m = PAIRS.fullmatch(n)
    if not b and m and m.group(1) in DIRECTIONS and m.group(3) in DIRECTIONS:
        one, two = (arrow(f"{m.group(k)} ARROW").replace("$o", "$33o") for k in (1, 3))
        b = one + ('"' if m.group(2) == "LEFTWARDS OF" else "") + two  # compounded horizontally, or vertically
    if n == "THREE RIGHTWARDS ARROWS":
        b = "$33o$33o$33o"
    if n == "THREE LEFTWARDS ARROWS":
        b = "$[33$[33$[33"
    m = re.fullmatch(r"(\w+) PAIRED ARROWS", n)
    if m and m.group(1) in DIRECTIONS:
        one = arrow(f"{m.group(1)} ARROW").replace("$o", "$33o")
        b = one + ('"' if DIRECTIONS[m.group(1)][0] else "") + one
    m = re.fullmatch(r"(LEFTWARDS|RIGHTWARDS) ARROW WITH DOTTED STEM", n)
    if m:
        b = "$[111" if m.group(1) == "LEFTWARDS" else "$111o"
    # A harpoon is an arrow with half a barb (22.7.2).
    m = re.fullmatch(r"(LEFTWARDS|RIGHTWARDS) HARPOON WITH BARB (UP|DOWN)(?:WARDS)?( FROM BAR)?", n)
    if m:
        half = "@" if m.group(2) == "UP" else ","
        bar = "\\" if m.group(3) else ""
        b = "$" + half + "[33" + bar if m.group(1) == "LEFTWARDS" else "$" + bar + "33" + half + "o"
    # One sign above another: comparison signs compounded vertically, the upper one first (the list of rule 21).
    PARTS = {"RIGHTWARDS ARROW": "$33o", "LEFTWARDS ARROW": "$[33", "SHORT RIGHTWARDS ARROW": "$3o", "SHORT LEFTWARDS ARROW": "$[3",
             "EQUALS SIGN": ".k", "TILDE OPERATOR": "@:", "ALMOST EQUAL TO": "@:@:", "LESS-THAN": '"k', "GREATER-THAN": ".1", "SUBSET": '_"k',
             "SUPERSET": "_.1"}
    m = re.fullmatch(r"(.+) (?:ABOVE|OVER) (.+)", n)
    if not b and m and m.group(1) in PARTS and m.group(2) in PARTS:
        b = PARTS[m.group(1)] + PARTS[m.group(2)]
    if n in ("ANTICLOCKWISE TOP SEMICIRCLE ARROW", "ANTICLOCKWISE OPEN CIRCLE ARROW", "ANTICLOCKWISE GAPPED CIRCLE ARROW"):
        b = "$59o"  # 22.5.1
    if n in ("CLOCKWISE TOP SEMICIRCLE ARROW", "CLOCKWISE OPEN CIRCLE ARROW", "CLOCKWISE GAPPED CIRCLE ARROW"):
        b = "$[59"
    if b:
        put(c, b, "22")
    elif "ARROW" in n or "HARPOON" in n:
        left_over.append(f"{c:04x} {n.lower()}")

# Only the signs a document can hold (tables/characters.txt: code, small-letter code, Unicode, count).
held = set()
for line in open(os.path.join(os.path.dirname(__file__), "..", "..", "tables", "characters.txt"), encoding="utf-8"):
    f = line.rstrip("\n").split("\t")
    if not line.startswith("#") and len(f) > 3 and f[2] != "-":
        held.update(range(int(f[2], 16), int(f[2], 16) + int(f[3], 16)))
signs = {c: v for c, v in signs.items() if c in held}
left_over = [l for l in left_over if int(l[:4], 16) in held]

if "--left" in sys.argv:
    print("\n".join(left_over))
with open(OUT, "w", encoding="utf-8", newline="\n") as f:
    f.write("# Nemeth braille for print signs, by The Nemeth Braille Code for Mathematics and Science Notation 2022: the code,\n"
            "# the sign, its braille, the rule. Written by tools/tables/make_nemeth_signs.py.\n")
    for c in sorted(signs):
        b, rule = signs[c]
        f.write(f"{c:04x}\t{chr(c)}\t{b}\t{rule}\n")
print(f"{len(signs)} signs; {len(left_over)} arrows left")
