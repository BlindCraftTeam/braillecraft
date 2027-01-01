#!/usr/bin/env python3
"""Runs the VoiceOver key scripts on a Mac against made-up documents: each key's own text runs, with the status line,
the caret line and the translated line given here in place of the program's window, and what it would speak is
compared. VoiceOver and BrailleCraft are not needed.

    python3 tools/voiceover/test.py
"""
import subprocess
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[2] / "scripts/voiceover"
# English words, whatever language this Mac's BrailleCraft shows.
COMMON = (SCRIPTS / "common.applescript").read_text(encoding="utf-8").replace("/ui-words.ini", "/no-ui-words.ini")
STAMP = Path("/tmp/braillecraft-voiceover-stamp")

PLAIN = "Current Style: h1  Page:12  Line:3  Column:4  a  Keys:6H+"
CODED = "Current Style: h1  a  Keys:1"
TABLE = "Columnar Table (Auto) Row 2/3 Col 2/4  Page:1  Line:3  Column:1  a  Keys:1"
LINEAR = TABLE.replace("Columnar Table (Auto)", "Linear Table").replace("2/4", "3/3")
LISTED = TABLE.replace("Columnar Table (Auto)", "Listed Table")
TWO_PAGE = TABLE.replace("Columnar Table (Auto)", "Two-Page Table").replace("2/4", "4/4")

# key, status line, line of the caret, translated line (None: not shown), braille document, pressed twice, spoken
KEYS = [
    ("table-entry", TABLE, "Apples .....  5  red  x", None, False, False, "5"),
    ("table-entry", TABLE, "Apples .....5", None, False, False, "5"),
    ("table-entry", TABLE, ',a """""  #e', None, True, False, "number sign, e"),
    ("table-entry", TABLE, ",a  #e", "Apples[>]5", True, False, "5"),
    ("table-entry", "Columnar Table Row 2/3 Col 2/2  x  Keys:1", "[<]Ann[>]12", None, False, False, "12"),
    ("table-entry", LINEAR, "Ann; Age: 12; Town: Bo", None, False, False, "12"),
    ("table-entry", LISTED, "Age: 12", None, False, False, "Age: 12"),
    ("table-entry", TWO_PAGE, "c  d", None, False, False, "d"),
    ("table-entry", PLAIN, "x", None, False, False, "not in a table"),
    ("location", PLAIN, "", None, False, False, "P12 L3 C4"),
    ("location", CODED, "", None, False, False, "location not available in coded view, press Option F3 to turn codes off"),
    ("style-name", PLAIN, "", None, False, False, "h1"),
    ("style-name", TABLE, "", None, False, False, "Columnar Table (Auto)"),
    ("style-name", TABLE, "", None, False, True, "Row 2 Column 2"),
    ("line-position", PLAIN, "Some words here  ", None, False, False, "position 4"),
    ("line-position", PLAIN, "Some words here  ", None, False, True, "11 to last nonspace character"),
    ("line-length", PLAIN, "Some words here  ", None, False, False, "17 total characters."),
    ("line-length", PLAIN, "   ab", None, False, True, "3 left spaces"),
    ("last-word", PLAIN, "Some words here  ", None, False, False, "here"),
    ("last-word", PLAIN, ",a cd", None, True, False, "c, d"),
    # The cells as Unicode braille patterns, as a braille font shows them.
    ("last-word", PLAIN, "\u2800\u2800\u283c\u2801\u2803\u2800\u2800", None, True, False, "number sign, a, b"),
    ("line-length", PLAIN, "\u2800\u2800\u283c\u2801\u2803", None, True, True, "2 left spaces"),
    ("braille-keyboard", PLAIN, "", None, False, False, "braille keyboard connected"),
    ("braille-keyboard", TABLE, "", None, False, False, "braille keyboard not connected"),
    ("document-name", PLAIN, "", None, False, False, "x.dxp -- Print Document, tab 2 of 3: " + PLAIN),
    ("translated-line", PLAIN, "", "ab  c", False, False, "a, b, 2 spaces, c"),
    ("translated-line", PLAIN, "", "Print here", True, False, "Print here"),
    ("translated-line", PLAIN, "", "Error message 0", False, False, "translation not available"),
]


def quoted(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def run(source):
    r = subprocess.run(["osascript", "-"], input=source, capture_output=True, text=True)
    return (r.stdout + r.stderr).strip()


def replaced(text, pairs):
    for old, new in pairs:
        text = text.replace(old, new)
    return text


def spoken(key, status, line, translated, braille, twice):
    given = quoted(translated) if translated is not None else "missing value"
    script = replaced((SCRIPTS / f"keys/{key}.applescript").read_text(encoding="utf-8"), [
        ("my needDoc()", '{"w", "a", ' + f"{quoted(status)}, {given}" + "}"),
        ("my statusText(statusLine)", "statusLine"),
        ("my caretOf(area)", "{1, 4, my asciiCells(" + quoted(line) + ")}"),
        ("my isBrailleDoc(w)", "true" if braille else "false"),
        ("my transText(trans)", "trans"),
        ("my docTitle(w)", '"x.dxp -- Print Document"'),
        ("my tabPlace(w)", '"tab 2 of 3"'),
    ])
    common = COMMON.replace("on speak(t)\n", "on speak(t)\n\tlog t\n\treturn\n", 1)
    STAMP.unlink(missing_ok=True)
    if twice:
        # Starting a script takes longer than a quick second press.
        common = common.replace("property twiceSeconds : 0.7", "property twiceSeconds : 600")
        run(common + "\n" + script)
    return run(common + "\n" + script)


def main():
    if sys.platform != "darwin":
        sys.exit("This runs on a Mac only.")
    bad = 0
    for *given, want in KEYS:
        got = spoken(*given)
        bad += got != want
        print("ok " if got == want else "BAD", given[0], "|", got, "|", want)
    STAMP.unlink(missing_ok=True)
    sys.exit(bad > 0)


main()
