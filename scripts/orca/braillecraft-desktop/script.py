# BrailleCraft Orca script: what the BrailleCraft JAWS scripts give JAWS, for Orca on Linux.
#
# The keys, each with Alt: 7 the translated line (in Spell Check the unknown word, spelled); 8 the current style (twice: the table row and column); 9 the
# location (page, line, column); 0 the document name and the status line; comma the position on the line (twice: the
# characters to the end); period the characters on the line (twice: the left spaces); End the last word on the line;
# semicolon the review cursor to the translated line and back; U the speaking level for up and down in a braille
# document (silent, braille characters, the translated line); I the style change and skipped line announcements; C
# whether a braille keyboard is connected; Up and Down in a table the entry above and below, spoken; with
# the Orca key too, Up the current table entry and H the key list. The new state is spoken after F2, Alt+F3, Control+F8
# and Control+H. In a
# braille document the characters, words and lines the caret moves over are spoken as braille cell names (the
# tables of the JAWS scripts), and contracted braille is turned off while the editing area has focus so a braille
# display shows the document's cells themselves (the JAWS scripts turn Grade 2 translation off there).
#
# The document window as AT-SPI gives it (checked in the development container): the frame "BrailleCraft - [name --
# Print Document]" (Braille Document for a braille document); in it a page tab list, one page tab per document, each
# holding a panel with the scroll pane of the editing area (a text named Document Editing Window: each formatted
# line or coded row followed by a line feed, the caret as its offset), the status line (a label: "Current Style: x
# Page:n  Line:n  Column:n  c  Keys:1", or the table text with Row r/n Col c/n in a table; Page, Line and Column
# left out in the coded view; Keys:6 for six-key entry, H after it for highlighting, + for a connected braille
# keyboard) and the translated line (a text named Translated line, shown while View, Translated Line is on; "Error
# message 0" when the document has no translation).
#
# Orca 45 to 49 give an application script handlers (setupInputEventHandlers, getAppKeyBindings in 45 and 46;
# setup_input_event_handlers, get_app_key_bindings from 47) and the messages presentMessage/speakMessage (to 48) or
# present_message/speak_message (49); Orca 50.0 registers commands through command_manager in set_up_commands. Orca 45
# has no AXText and no focus manager. This script works with each of them.

import os
import re

from gi.repository import Atspi, GLib

from orca import braille, debug, keybindings, settings
from orca.ax_object import AXObject
from orca.ax_utilities import AXUtilities
from orca.scripts import default
from orca.scripts.toolkits import gtk

try:
    from orca import focus_manager
except ImportError:  # Orca 45
    focus_manager = None
    from orca import orca_state
try:
    from orca.ax_text import AXText
except ImportError:  # Orca 45
    class AXText:
        """The parts of later Orcas' AXText this script uses."""

        @staticmethod
        def get_all_text(obj):
            try:
                return Atspi.Text.get_text(obj, 0, Atspi.Text.get_character_count(obj))
            except GLib.GError:
                return ""

        @staticmethod
        def get_caret_offset(obj):
            try:
                return Atspi.Text.get_caret_offset(obj)
            except GLib.GError:
                return -1

        @staticmethod
        def _unit(obj, offset, unit):
            try:
                if offset is None:
                    offset = Atspi.Text.get_caret_offset(obj)
                part = Atspi.Text.get_string_at_offset(obj, offset, unit)
            except GLib.GError:
                return "", 0, 0
            return part.content, part.start_offset, part.end_offset

        @staticmethod
        def get_character_at_offset(obj, offset=None):
            return AXText._unit(obj, offset, Atspi.TextGranularity.CHAR)

        @staticmethod
        def get_word_at_offset(obj, offset=None):
            return AXText._unit(obj, offset, Atspi.TextGranularity.WORD)

        @staticmethod
        def get_line_at_offset(obj, offset=None):
            return AXText._unit(obj, offset, Atspi.TextGranularity.LINE)
try:
    from orca import input_event
except ImportError:  # pragma: no cover
    input_event = None
try:
    from orca import command_manager
except ImportError:  # pragma: no cover
    command_manager = None
try:
    from orca import presentation_manager
except ImportError:  # pragma: no cover
    presentation_manager = None

log = getattr(debug, "print_message", None) or debug.printMessage  # printMessage to Orca 47


def focused_object():
    """What has focus, as this Orca keeps it."""
    if focus_manager is None:
        return orca_state.locusOfFocus
    manager = getattr(focus_manager, "get_manager", None) or focus_manager.getManager  # getManager in Orca 46
    return manager().get_locus_of_focus()


EDITOR_NAME = "Document Editing Window"
TRANS_NAME = "Translated line"
SPELL_TITLE = "Spell Check..."
SPELL_WORD_LABEL = "Unknown word:"
HARD_HYPHEN = "\u2011"
GROUP = "BrailleCraft"
DOCUMENT_GROUP = "BrailleCraft document"


def _ui_words():
    """The program's own words in the language of its menus, by the English ones: the file ui-words.ini of its settings
    folder, there while its language is not English; read again when it has changed."""
    global _uiWords
    path = os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "BrailleCraft", "ui-words.ini")
    try:
        changed = os.stat(path).st_mtime_ns
        if changed != _uiWords[0]:
            with open(path, encoding="utf-8") as f:
                lines = [line.rstrip("\r\n").split("=", 1) for line in f if "=" in line]
            _uiWords = (changed, dict(lines))
    except (OSError, UnicodeError):
        _uiWords = (0, {})
    return _uiWords[1]


def ui_word(english):
    """A word of the program's window in the language of its menus."""
    return _ui_words().get(english, english)


_uiWords = (0, {})

# Orca 47 to 49 declare key bindings through input event handlers; Orca 50 through the command manager.
OLD_API = hasattr(default.Script, "setup_input_event_handlers")

# --- braille cell names (the tables of the BrailleCraft JAWS scripts, one name per character value) ---

_NA32 = ("space;t h e sign;dot 5;number sign;e d sign;s h sign;a n d sign;dot 3;o f sign;w i t h sign;c h sign;"
    "i n g sign;dot 6;dots 3 6;dots 4 6;s t sign").split(";")
_NA48 = ("low j;low a;low b;low c;low d;low e;low f;low g;low h;low i;w h sign;dots 5 6;g h sign;f o r sign;"
    "a r sign;t h sign;dot 4").split(";")
_NA91 = "o w sign;o u sign;e r sign;dots 4 5;dots 4 5 6;dot 4;a;b;c;d;e;f;g;h;i;j".split(";")
_NA107 = "k;l;m;n;o;p;q;r;s;t;u;v;w;x;y;z".split(";")
_NA123 = "dots 4 6;dots 4 5 6;dot 6;dots 1 2 4 5 6;hard space".split(";")
_RU1072 = ("dot 1;dots 1 2;dots 2 4 5 6;dots 1 2 4 5;dots 1 4 5;dots 1 5;dots 2 4 5;dots 1 3 5 6;dots 2 4;"
    "dots 1 2 3 4 6;dots 1 3;dots 1 2 3;dots 1 3 4;dots 1 3 4 5;dots 1 3 5;dots 1 2 3 4").split(";")
_RU1088 = ("dots 1 2 3 5;dots 2 3 4;dots 2 3 4 5;dots 1 3 6;dots 1 2 4;dots 1 2 5;dots 1 4;dots 1 2 3 4 5;"
    "dots 1 5 6;dots 1 3 4 6;dots 1 2 3 5 6;dots 2 3 4 6;dots 2 3 4 5 6;dots 2 4 6;dots 1 2 5 6;dots 1 2 4 6;"
    "dots 1 6").split(";")
_UNI = ("space;a;low a;b;dot 3;k;low b;l;dot 4;c;i;f;s t sign;m;s;p;"
    "dot 5;e;low c;h;low i;o;low f;r;dots 4 5;d;j;g;a r sign;n;t;q;"
    "dot 6;c h sign;low e;g h sign;hyphen;u;low h;v;dots 4 6;s h sign;o w sign;e d sign;i n g sign;x;t h e sign;"
    "a n d sign;dots 5 6;w h sign;low d;o u sign;low j;z;low g;o f sign;dots 4 5 6;t h sign;w;e r sign;"
    "number sign;y;w i t h sign;f o r sign").split(";")


def cell_name(ch):
    """The spoken name of one braille cell written as `ch`, or the character itself when it has none."""
    if not ch:
        return ""
    v = ord(ch[0])
    if v == 30 or v == 160:
        return "hard space"
    if 32 <= v < 48:
        return _NA32[v - 32]
    if 48 <= v <= 64:
        return _NA48[v - 48]
    if 65 <= v <= 90:
        v += 32
    if 91 <= v < 107:
        return _NA91[v - 91]
    if 107 <= v < 123:
        return _NA107[v - 107]
    if 123 <= v < 128:
        return _NA123[v - 123]
    if 1072 <= v < 1088:
        return _RU1072[v - 1072]
    if 1088 <= v < 1105:
        return _RU1088[v - 1088]
    if 0x2800 <= v < 0x2840:
        return _UNI[v - 0x2800]
    return ch


# The North American ASCII character of each cell, by its Unicode braille pattern from U+2800.
_NA_CELLS = " a1b'k2l@cif/msp\"e3h9o6r^djg>ntq,*5<-u8v.%[$+x!&;:4\\0z7(_?w]#y)="


def plain_cells(text):
    """`text` with Unicode braille patterns (Report Braille to Screen Readers as Unicode Braille Patterns) as the
    characters that write the same cells, so a line reads the same either way and its blank cells are spaces."""
    return "".join(_NA_CELLS[ord(c) - 0x2800] if "\u2800" <= c < "\u2840" else c for c in text)


def cells_of(text):
    """`text` spoken cell by cell, runs of two or more spaces as a count."""
    text = plain_cells(text)
    out = []
    i = 0
    n = len(text)
    while i < n:
        if text[i] == " " and i + 1 < n and text[i + 1] == " ":
            j = i
            while j < n and text[j] == " ":
                j += 1
            out.append("%d spaces" % (j - i))
            i = j
        else:
            out.append(cell_name(text[i]))
            i += 1
    return ", ".join(out)


# --- the status line taken apart ---

class Status:
    def __init__(self, text):
        self.text = text or ""
        t = self.text
        m = re.search(re.escape(ui_word("Page:")) + r"\s*(\S+)", t)
        self.page = m.group(1) if m else None
        m = re.search(re.escape(ui_word("Line:")) + r"\s*(\d+)", t)
        self.line = int(m.group(1)) if m else None
        m = re.search(re.escape(ui_word("Column:")) + r"\s*(\d+)", t)
        self.column = int(m.group(1)) if m else None
        m = re.search(re.escape(ui_word("Current Style:")) + r"\s*(.*?)(?:\s\s|$)", t)
        self.style = m.group(1).strip() if m else ""
        m = re.search(re.escape(ui_word("Row")) + r"\s*(\d+)/(\d+)", t)
        self.row = (int(m.group(1)), int(m.group(2))) if m else None
        m = re.search(re.escape(ui_word("Col")) + r"\s*(\d+)/(\d+)", t)
        self.col = (int(m.group(1)), int(m.group(2))) if m else None
        self.in_table = bool(self.row and self.col) or any(ui_word(w) in t for w in ("Matrix", "Matrix Left Fence", "Matrix Right Fence"))
        if self.in_table and not self.style:
            self.style = re.sub(r"\s+" + re.escape(ui_word("Row")) + r"\s*\d+/\d+.*$", "", t.split("  ")[0]).strip()
        m = re.search(re.escape(ui_word("Keys:")) + r"(\d)([Hh+]?)", t)
        self.six_key = bool(m and m.group(1) == "6")
        self.highlight = bool(m and m.group(2).upper() == "H")
        self.keyboard = bool(m and m.group(2) == "+")

    @property
    def coded(self):
        # The coded view leaves Page, Line and Column off the status line; a status line that was not found is not
        # taken for the coded view.
        return self.page is None and bool(self.text)


# --- the Spell Check dialog ---

def _labels(obj, depth=0):
    """The names of the labels under `obj`, in order."""
    names = []
    if depth > 12:
        return names
    for child in AXObject.iter_children(obj):
        if AXObject.get_role_name(child) == "label":
            # Its name as it is now: the one the accessibility library keeps is a moment old after a change.
            AXObject.clear_cache(child, False, "BrailleCraft: label")
            names.append(AXObject.get_name(child) or "")
        else:
            names.extend(_labels(child, depth + 1))
    return names


def spell_dialog(obj):
    """The Spell Check dialog that holds `obj`, or None."""
    while obj is not None and AXObject.get_name(obj) != ui_word(SPELL_TITLE):
        obj = AXObject.get_parent(obj)
    return obj


def unknown_word(obj):
    """The word shown by the Spell Check dialog that holds `obj`: the label after "Unknown word:"; None when `obj` is
    not in that dialog."""
    obj = spell_dialog(obj)
    if obj is None:
        return None
    names = _labels(obj)
    for i, name in enumerate(names[:-1]):
        if name == ui_word(SPELL_WORD_LABEL):
            return names[i + 1]
    return ""


# --- the document window ---

def table_entry(line, status, cells):
    """The entry of the table column the caret is in, from its line as the page shows it; a listed table's line is one
    entry; the translated line keeps the marks between entries. In a line of braille `cells` the guide dots are dot 5."""
    if status.coded or "[>]" in line or "[<]" in line:
        pattern = r"\[<\]|\[>\]"
    elif ui_word("Linear Table") in status.style:
        pattern = "; |: "
    elif ui_word("Listed Table") in status.style:
        return line.strip()
    else:
        pattern = r' ?"{2,}|  ' if cells else r" ?\.{2,}|  "
    parts = [p.strip() for p in re.split(pattern, line) if p.strip()]
    col = status.col[0] if status.col else 1
    # The right-hand page of a two-page table counts its columns from the end of the line.
    if ui_word("Two-Page Table") in status.style and status.page and status.page[-1] in "13579" and status.col:
        col -= status.col[1] + 1
    place = col - 1 if col > 0 else col
    return parts[place] if col and -len(parts) <= place < len(parts) else ""


def table_place(status, last):
    """What is said of a table after a caret move: the row and the column when they changed (`last`: the two before, None
    outside a table), and that the first or last cell is the table's end."""
    place = (status.row, status.col)
    if not (status.row and status.col) or place == last:
        return []
    said = []
    for name, now, before in (("Row", status.row, last and last[0]), ("Column", status.col, last and last[1])):
        if now != before:
            said.append("%s %d of %d" % (name, now[0], now[1]))
    if status.row[0] == 1 and status.col[0] == 1:
        said.append("Pressing Shift+Tab here will exit the table.")
    elif status.row[0] == status.row[1] and status.col[0] == status.col[1]:
        said.append("Pressing tab here will exit the table.")
    return said


def decipher(rest):
    """A code of the coded view at the start of `rest`: ("code", its letters), or ("begin style h1", "") for a style's
    start or end; None when no code stands there."""
    m = re.match(r"\[([^\[\]]+)\]", rest)
    if m:
        return "code", m.group(1)
    m = re.match(r"<(/?)([^<>]+)>", rest)
    if m:
        return ("end style " if m.group(1) else "begin style ") + m.group(2), ""
    return None


def spoken_codes(text, cells):
    """Text of the coded view with its codes in words (see decipher), the rest as print or as braille `cells`; "" when
    there is no code in it."""
    parts = re.split(r"(\[[^\[\]]+\]|<[^<>]+>)", text.strip("\n"))
    if len(parts) == 1:
        return ""
    said = []
    for i, part in enumerate(parts):
        if i % 2:
            code, letters = decipher(part)
            said.append(", ".join([code, *letters]))
        elif part.strip():
            said.append(cells_of(part) if cells else part.strip())
    return ", ".join(said)


class DocParts:
    """The parts of the document whose editing area is `editor`: the frame, the status label, the translated line."""

    def __init__(self, editor):
        self.editor = editor
        self.frame = None
        self.status = None
        self.trans = None
        o = editor
        panel = None
        while o is not None:
            role = AXObject.get_role_name(o) if hasattr(AXObject, "get_role_name") else ""
            if panel is None and role == "panel":
                panel = o
            if role == "frame":
                self.frame = o
                break
            o = AXObject.get_parent(o)
        if panel is not None:
            for child in AXObject.iter_children(panel):
                name = AXObject.get_name(child) or ""
                role = AXObject.get_role_name(child) if hasattr(AXObject, "get_role_name") else ""
                if role == "label" and self.status is None and (name.startswith(ui_word("Current Style:")) or ui_word("Row") + " " in name):
                    self.status = child
                elif name == ui_word(TRANS_NAME) and self.trans is None:
                    self.trans = child

    @property
    def title(self):
        return AXObject.get_name(self.frame) or "" if self.frame is not None else ""

    @property
    def is_braille(self):
        return any(ui_word(w) in self.title for w in ("Braille Document", "New Braille Document", "Untitled Braille Document"))

    @property
    def status_text(self):
        return (AXObject.get_name(self.status) or "") if self.status is not None else ""

    @property
    def trans_showing(self):
        """1 when the translated line is shown, -1 when it shows that there is no translation, 0 when hidden."""
        if self.trans is None:
            return 0
        try:
            if not AXUtilities.is_showing(self.trans):
                return 0
        except Exception:
            pass
        return -1 if self.trans_text == ui_word("Error message 0") else 1

    @property
    def trans_text(self):
        if self.trans is None:
            return ""
        try:
            return AXText.get_all_text(self.trans)
        except Exception:
            return ""


def _toggle_translated_line(editor):
    """Carries out View, Translated Line through the program's own menu; False when it cannot be reached."""
    try:
        app = editor.get_application()
        for f in range(app.get_child_count()):
            todo = [(app.get_child_at_index(f), 0)]
            while todo:
                obj, depth = todo.pop()
                if obj is None:
                    continue
                if obj.get_role() == Atspi.Role.CHECK_MENU_ITEM:
                    if (obj.get_name() or "") == ui_word("Translated Line"):
                        return obj.get_action_iface().do_action(0)
                elif depth < 5 and obj.get_role() in (Atspi.Role.FRAME, Atspi.Role.FILLER, Atspi.Role.MENU_BAR, Atspi.Role.MENU):
                    todo += [(obj.get_child_at_index(i), depth + 1) for i in range(obj.get_child_count())]
    except Exception:
        pass
    return False


class Script(gtk.Script):
    """The BrailleCraft script."""

    def __init__(self, app):
        super().__init__(app)
        # The JAWS scripts' Quick Settings choices, kept for the session.
        self.line_level = 2          # 0 silent, 1 braille characters, 2 the translated line (up and down in braille)
        self.speak_cells = True      # braille characters spoken as cell names
        self.announce_styles = False
        self.announce_skips = False
        self.last_page = None
        self.last_line = None
        self.last_style = None
        self.in_table = False
        self.last_place = None
        self._watched = None
        self._states = None
        self._spelling = None
        self._editor_seen = None
        self.review_on_trans = False
        self.contracted_saved = None
        self._last_key = None
        self._keys_given_back = []
        self._last_key_time = 0.0

    # --- speech ---

    def _say(self, text):
        """Speaks `text` and flashes it in braille, through whichever API this Orca has."""
        if not text:
            return
        log(debug.LEVEL_INFO, "BRAILLECRAFT SAY: %r" % text, True)
        if hasattr(self, "present_message"):
            self.present_message(text)
        elif hasattr(self, "presentMessage"):
            self.presentMessage(text)
        elif presentation_manager is not None:
            presentation_manager.get_manager().present_message(text)

    def _speak(self, text):
        """Speaks `text` only."""
        if not text:
            return
        log(debug.LEVEL_INFO, "BRAILLECRAFT SPEAK: %r" % text, True)
        if hasattr(self, "speak_message"):
            self.speak_message(text)
        elif hasattr(self, "speakMessage"):
            self.speakMessage(text)
        elif presentation_manager is not None:
            presentation_manager.get_manager().speak_message(text)

    # --- the document ---

    def _editor(self, say=True):
        """The editing area with focus, or None (then "not in document window" is said)."""
        obj = focused_object()
        if obj is not None and (AXObject.get_name(obj) or "") == ui_word(EDITOR_NAME):
            return obj
        if say:
            self._say("not in document window")
        return None

    def _line(self, editor):
        """The caret line's text and the caret's column from 1."""
        offset = AXText.get_caret_offset(editor)
        line, start, _end = AXText.get_line_at_offset(editor, offset)
        line = line.rstrip("\n")
        # Patterns are the cells of a braille document; braille patterns typed in a print document stay what they are.
        if any("\u2800" <= c < "\u2840" for c in line) and DocParts(editor).is_braille:
            line = plain_cells(line)
        return line, offset - start + 1

    def _twice(self, key):
        """True when `key` was pressed again within 0.7 seconds (the second form of a key)."""
        import time
        now = time.monotonic()
        again = self._last_key == key and now - self._last_key_time < 0.7
        self._last_key = key
        self._last_key_time = now
        return again

    # --- the reading keys ---

    def speak_trans_line(self, script=None, event=None):
        # In the Spell Check dialog the unknown word, spelled (Alt+Shift+L of the JAWS scripts, which Orca uses itself).
        word = unknown_word(focused_object())
        if word is not None:
            self._say_unknown_word(word)
            return True
        ed = self._editor()
        if ed is None:
            return True
        docs = DocParts(ed)
        if docs.trans_showing == 0:
            # Turned on for the reading, as the JAWS script does.
            if _toggle_translated_line(ed):
                GLib.timeout_add(700, self._read_trans_line, ed)
            else:
                self._say("translated line not shown; press Control F8 to show it")
            return True
        self._read_trans_line(ed)
        return True

    def _read_trans_line(self, ed):
        docs = DocParts(ed)
        if docs.trans_showing == -1:
            self._say("translation not available")
            return False
        text = docs.trans_text
        if not text.strip():
            self._say("blank")
        elif docs.is_braille:
            self._say(text)
        else:
            self._say(cells_of(text))
        return False

    def say_style_name(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        status = Status(DocParts(ed).status_text)
        if self._twice("style") and status.in_table and status.row and status.col:
            self._say("Row %d Column %d" % (status.row[0], status.col[0]))
            return True
        self._say(status.style or "not in document window")
        return True

    def say_location(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        status = Status(DocParts(ed).status_text)
        if status.coded:
            self._say("location not available in coded view, press Alt F3 to turn codes off")
            return True
        self._say("P%s L%s C%s" % (status.page, status.line, status.column))
        return True

    def say_doc_name_and_status(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        docs = DocParts(ed)
        self._say(docs.title + ": " + docs.status_text)
        return True

    def say_line_position(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        status = Status(DocParts(ed).status_text)
        line, col = self._line(ed)
        pos = status.column if status.column is not None else col
        to_end = len(line) - pos + 1
        if self._twice("position"):
            self._say("%d to last nonspace character" % (len(line.rstrip()) - pos))
        elif to_end == 0:
            self._say("position %d end of line" % pos)
        else:
            self._say("position %d" % pos)
        return True

    def say_total_and_left(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        status = Status(DocParts(ed).status_text)
        if status.coded:
            self._say("coded view")
            return True
        line, _col = self._line(ed)
        if self._twice("length"):
            self._say("%d left spaces" % (len(line) - len(line.lstrip())))
        else:
            self._say("%d total characters." % len(line))
        return True

    def speak_last_word(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        docs = DocParts(ed)
        status = Status(docs.status_text)
        if status.coded:
            self._say("location not available in coded view, press Alt F3 to turn codes off")
            return True
        line, _col = self._line(ed)
        word = re.split(r"[ -]", line.rstrip())[-1]
        self._say(cells_of(word) if docs.is_braille else (word or "blank"))
        return True

    def trans_line_cursor_toggle(self, script=None, event=None):
        """The review (flat review) location to the translated line, and back to the caret."""
        if self.review_on_trans:
            self.review_on_trans = False
            self._say("review cursor at caret")
            return True
        ed = self._editor()
        if ed is None:
            return True
        docs = DocParts(ed)
        if docs.trans_showing == 0 or docs.trans is None:
            self._say("translated line not shown; press Control F8 to show it")
            return True
        self.review_on_trans = True
        self._say("translated line: " + (docs.trans_text if docs.is_braille else cells_of(docs.trans_text)))
        return True

    def read_line_in_braille_toggle(self, script=None, event=None):
        self.line_level = {0: 2, 2: 1, 1: 0}[self.line_level]
        self._say(["silent for up and down in braille", "read line as braille characters for up and down in braille",
            "use translated line for up and down in braille"][self.line_level])
        return True

    def read_style_change_toggle(self, script=None, event=None):
        if self._editor(say=False) is None:
            return False
        style, skips = self.announce_styles, self.announce_skips
        if not style and not skips:
            style = True
        elif style and not skips:
            skips = True
        elif style and skips:
            style = False
        else:
            skips = False
        self.announce_styles, self.announce_skips = style, skips
        self._say(("Announcements: Change of style on." if style else "Announcements: change of style off.")
            + " " + ("Skipped lines on." if skips else "Skipped lines off."))
        return True

    def check_braille_keyboard(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        status = Status(DocParts(ed).status_text)
        self._say("braille keyboard connected" if status.keyboard else "braille keyboard not connected")
        return True

    def _table_entry(self, ed, docs, status):
        line, _col = self._line(ed)
        # A braille document's entry is read from the translated line when that is shown, as print.
        cells = docs.is_braille
        if cells and not status.coded and docs.trans_showing == 1 and docs.trans_text.strip():
            line, cells = docs.trans_text, False
        entry = table_entry(line, status, cells)
        self._say((cells_of(entry) if cells else entry) or "blank")

    def _braille_line(self, docs, line):
        """A braille document's line as up and down speak it: the translated line, or its cells when that is chosen or
        there is no translated line."""
        text = docs.trans_text if self.line_level != 1 and docs.trans_showing == 1 else ""
        return text if text.strip() else cells_of(line.rstrip())

    # --- the states the program's own keys change (F2, Alt+F3, Control+F8, Control+H) ---

    def _watch_states(self, editor):
        """Says a change of six-key entry, the coded view, the translated line or highlighting while `editor` is the
        place. The program says nothing itself, and Orca passes its keys on."""
        first = self._watched is None
        if self._watched != editor:
            self._watched, self._states = editor, None
        if first:
            GLib.timeout_add(400, self._look_at_states)

    def _look_at_states(self):
        editor = self._watched
        if editor is None or focused_object() != editor:
            self._watched = None
            return False
        docs = DocParts(editor)
        status = Status(docs.status_text)
        if not status.text:
            return True
        now = (status.six_key, status.highlight, status.coded, docs.trans_showing)
        if self._states is not None:
            names = (("6 key off", "6 key on"), ("highlighting off", "highlighting on"), ("formatted view", "coded view"))
            for name, old, new in zip(names, self._states, now):
                if old != new:
                    self._say(name[new])
            if self._states[3] != now[3]:
                self._say({1: "translated line on", 0: "translated line off", -1: "translation not available"}[now[3]])
        self._states = now
        return True

    def say_table_entry(self, script=None, event=None):
        ed = self._editor()
        if ed is None:
            return True
        docs = DocParts(ed)
        status = Status(docs.status_text)
        if status.in_table:
            self._table_entry(ed, docs, status)
        else:
            self._say("not in a table")
        return True

    def _say_unknown_word(self, word):
        self._say(word)
        self._speak(", ".join(word))

    def _watch_spelling(self, dialog):
        """Speaks and spells the unknown word when the Spell Check dialog opens, and the next one after OK: the
        dialog stays open with the focus where it was, so Orca itself has nothing to say then."""
        seen = [None]

        def look():
            word = unknown_word(dialog) if AXObject.get_name(dialog) == ui_word(SPELL_TITLE) else ""
            if not word:
                self._spelling = None
                return False
            now = (word, AXText.get_caret_offset(self._editor_seen) if self._editor_seen is not None else -1)
            # The caret moves a moment before the dialog shows the next word: said once both have stayed.
            if now == seen[0] and now != self._spelling:
                self._spelling = now
                self._say_unknown_word(word)
            seen[0] = now
            return True

        if self._spelling is None:
            self._spelling = ("", -1)
            GLib.timeout_add(250, look)

    def hot_key_help(self, script=None, event=None):
        self._say(HELP)
        return True

    # --- the keys ---

    COMMANDS = [
        ("braillecraft_translated_line", "speak_trans_line", "Speaks the translated line", "7"),
        ("braillecraft_style", "say_style_name", "Speaks the current style; twice: the table row and column", "8"),
        ("braillecraft_location", "say_location", "Speaks the location: page, line and column", "9"),
        ("braillecraft_document_name", "say_doc_name_and_status", "Speaks the document name and the status line", "0"),
        ("braillecraft_line_position", "say_line_position", "Speaks the position on the line; twice: characters to the end", "comma"),
        ("braillecraft_line_length", "say_total_and_left", "Speaks the characters on the line; twice: the left spaces", "period"),
        ("braillecraft_last_word", "speak_last_word", "Speaks the last word on the line", "End"),
        ("braillecraft_translated_line_cursor", "trans_line_cursor_toggle", "Reads the translated line as the review place, and back", "semicolon"),
        ("braillecraft_line_level", "read_line_in_braille_toggle", "Cycles the speaking level for up and down in a braille document", "u"),
        ("braillecraft_announcements", "read_style_change_toggle", "Cycles the style change and skipped line announcements", "i"),
        ("braillecraft_braille_keyboard", "check_braille_keyboard", "Says whether a braille keyboard is connected", "c"),
        # With the Orca key too: Alt+T and Alt+H open the program's Table and Help menus.
        ("braillecraft_table_entry", "say_table_entry", "Speaks the current table entry", "Orca+Up"),
        ("braillecraft_help", "hot_key_help", "Lists the BrailleCraft keys", "Orca+h"),
    ]

    # A dialog has keys of its own with Alt and a letter: these are taken in the editing area only.
    DOCUMENT_COMMANDS = ("braillecraft_line_level", "braillecraft_announcements", "braillecraft_braille_keyboard")

    def _take_document_keys(self, on):
        if not OLD_API and command_manager is not None:
            command_manager.get_manager().set_group_suspended(DOCUMENT_GROUP, not on)
            return
        # Orca 45 to 49 has no suspending: the keys leave the script's bindings, and come back.
        bindings = getattr(self, "key_bindings", None) or self.keyBindings
        held = getattr(bindings, "key_bindings", None) or bindings.keyBindings
        handlers = getattr(self, "input_event_handlers", None) or self.inputEventHandlers
        own = [handlers.get(name) for name in self.DOCUMENT_COMMANDS]
        there = [b for b in held if any(b.handler is h for h in own)]
        grabs = (True,) if hasattr(keybindings.KeyBinding, "set_enabled") else ()
        if on and not there:
            for binding in self._keys_given_back:
                bindings.add(binding, *grabs)
            self._keys_given_back = []
        elif not on and there:
            self._keys_given_back = there
            for binding in there:
                bindings.remove(binding, *grabs)

    @staticmethod
    def _keys(key):
        """The key and its modifiers: Alt, and the Orca key when `key` says so."""
        name = key.removeprefix("Orca+")
        return name, keybindings.ALT_MODIFIER_MASK if name == key else keybindings.ORCA_ALT_MODIFIER_MASK

    def _add_handlers(self, handlers):
        for name, method, description, _key in self.COMMANDS:
            handlers[name] = input_event.InputEventHandler(getattr(Script, method), description)

    def _bindings(self, handlers, mask):
        bindings = keybindings.KeyBindings()
        for name, _method, _description, key in self.COMMANDS:
            keysym, modifiers = self._keys(key)
            bindings.add(keybindings.KeyBinding(keysym, mask, modifiers, handlers[name]))
        return bindings

    # Orca 45 and 46.
    def setupInputEventHandlers(self):
        super().setupInputEventHandlers()
        self._add_handlers(self.inputEventHandlers)

    def getAppKeyBindings(self):
        return self._bindings(self.inputEventHandlers, keybindings.defaultModifierMask)

    # Orca 47 to 49.
    def setup_input_event_handlers(self):
        super().setup_input_event_handlers()
        self._add_handlers(self.input_event_handlers)

    def get_app_key_bindings(self):
        return self._bindings(self.input_event_handlers, keybindings.DEFAULT_MODIFIER_MASK)

    # Orca 50.
    def set_up_commands(self):
        super().set_up_commands()
        if OLD_API or command_manager is None:
            return
        manager = command_manager.get_manager()
        for name, method, description, key in self.COMMANDS:
            try:
                manager.register_command(name, getattr(self, method), description, *self._keys(key), 1,
                    DOCUMENT_GROUP if name in self.DOCUMENT_COMMANDS else GROUP)
            except Exception as e:
                log(debug.LEVEL_WARNING, "BRAILLECRAFT: command %s: %s" % (name, e), True)

    # --- braille documents: cells spoken, contraction off, announcements ---

    def _is_editor(self, obj):
        return obj is not None and (AXObject.get_name(obj) or "") == ui_word(EDITOR_NAME)

    def _in_braille_doc(self, obj):
        return self._is_editor(obj) and DocParts(obj).is_braille

    def _moved_to(self, obj):
        """After a move by a character or a word: what changed is said, and True when the caret came to a code of the
        coded view, which was spoken."""
        if not self._is_editor(obj):
            return False
        status = Status(DocParts(obj).status_text)
        self._announce_moves(status)
        if not status.coded:
            return False
        line, column = self._line(obj)
        code = decipher(line[column - 1:])
        if code:
            self._speak(", ".join([code[0], *code[1]]))
        return bool(code)

    def _set_contracted(self, on):
        try:
            if hasattr(braille, "set_enable_contracted_braille"):
                braille.set_enable_contracted_braille(on)
            else:
                settings.enableContractedBraille = on
                braille.refresh()
        except Exception as e:
            log(debug.LEVEL_WARNING, "BRAILLECRAFT: contracted braille: %s" % e, True)

    # Orca 45 and 46.
    def locusOfFocusChanged(self, event, old_focus, new_focus):
        self._focus_moved(new_focus)
        super().locusOfFocusChanged(event, old_focus, new_focus)

    def locus_of_focus_changed(self, event, old_focus, new_focus):
        self._focus_moved(new_focus)
        super().locus_of_focus_changed(event, old_focus, new_focus)

    # A key pressed as a dialog closes makes Orca take the editing area as its place without telling the script: the
    # area's own event for the focus tells it.
    def onFocusedChanged(self, event):
        self._focus_event(event)
        return super().onFocusedChanged(event)

    def on_focused_changed(self, event):
        self._focus_event(event)
        return super().on_focused_changed(event)

    def _on_focused_changed(self, event):
        self._focus_event(event)
        return super()._on_focused_changed(event)

    def _focus_event(self, event):
        if event.detail1 and self._is_editor(event.source):
            self._focus_moved(event.source)

    def _focus_moved(self, new_focus):
        try:
            self._take_document_keys(self._is_editor(new_focus))
        except Exception as e:
            log(debug.LEVEL_WARNING, "BRAILLECRAFT: document keys: %s" % e, True)
        # Contracted braille off while a braille document's editing area has focus, as the JAWS scripts turn Grade 2
        # translation off there, so a display shows the document's cells; the user's choice comes back on leaving.
        if self._in_braille_doc(new_focus):
            if self.contracted_saved is None:
                self.contracted_saved = bool(getattr(settings, "enableContractedBraille", False))
                if self.contracted_saved:
                    self._set_contracted(False)
        elif self.contracted_saved is not None:
            if self.contracted_saved:
                self._set_contracted(True)
            self.contracted_saved = None
        if self._is_editor(new_focus):
            self._editor_seen = new_focus
            self._watch_states(new_focus)
            return
        dialog = spell_dialog(new_focus)
        if dialog is not None:
            self._watch_spelling(dialog)

    def deactivate(self):
        if self.contracted_saved is not None:
            if self.contracted_saved:
                self._set_contracted(True)
            self.contracted_saved = None
        super().deactivate()

    def _announce_moves(self, status):
        if not status.coded and status.page != self.last_page and self.last_page is not None and status.page is not None:
            self._speak("Page " + status.page)
        if (self.announce_skips and status.line is not None and self.last_line is not None
                and status.page == self.last_page and abs(status.line - self.last_line) > 1):
            self._speak("line skip")
        if self.announce_styles and status.style and self.last_style is not None and status.style != self.last_style:
            self._speak(status.style)
        if status.in_table and not self.in_table:
            self._speak("entering table")
        elif self.in_table and not status.in_table:
            self._speak("exiting table")
        for text in table_place(status, self.last_place if self.in_table else None):
            self._speak(text)
        self.last_place = (status.row, status.col)
        self.last_page = status.page
        self.last_line = status.line
        self.last_style = status.style
        self.in_table = status.in_table

    def _say_character_cells(self, obj):
        """True when the character at the caret was spoken: as a cell name (a braille document) or "hard hyphen"."""
        if self._moved_to(obj):
            return True
        offset = AXText.get_caret_offset(obj)
        ch = AXText.get_character_at_offset(obj, offset)[0]
        if not self._in_braille_doc(obj):
            if ch == "\u00a0" and self._is_editor(obj):
                self._speak("hard space")
                return True
            # A hard hyphen is shown as a hyphen; the status line's character field tells them apart.
            if ch == "-" and (AXObject.get_name(obj) or "") == ui_word(EDITOR_NAME):
                status = DocParts(obj).status_text
                if HARD_HYPHEN in status or "U+2011" in status:
                    self._speak("hard hyphen")
                    return True
            return False
        if not self.speak_cells:
            return False
        if not ch or ch in "\r\n":
            return False
        self._speak(cell_name(ch))
        return True

    def _say_word_cells(self, obj):
        if self._moved_to(obj):
            return True
        if not self.speak_cells or not self._in_braille_doc(obj):
            return False
        word = AXText.get_word_at_offset(obj)[0].strip("\r\n")
        if not word:
            return False
        self._speak(cells_of(plain_cells(word).rstrip()))
        return True

    def _say_line_cells(self, obj):
        """True when the caret line was spoken per the speaking level (a braille document)."""
        if not self._is_editor(obj):
            return False
        docs = DocParts(obj)
        status = Status(docs.status_text)
        self._announce_moves(status)
        if status.in_table and self._table_key():
            self._table_entry(obj, docs, status)
            return True
        line, _col = self._line(obj)
        said = spoken_codes(line, docs.is_braille) if status.coded and (self.line_level or not docs.is_braille) else ""
        if said:
            self._speak(said)
            return True
        if not docs.is_braille:
            return False
        if self.line_level:
            self._speak(self._braille_line(docs, line) or "blank")
        return True

    @staticmethod
    def _table_key():
        """True when the last key was one of the program's keys that go from entry to entry: Alt with an arrow, Tab and
        Shift+Tab."""
        try:
            from orca import input_event_manager
            manager = input_event_manager.get_manager()
            arrow = manager.last_event_was_left_or_right() or manager.last_event_was_up_or_down()
            return manager.last_event_was_tab_navigation() or bool(arrow and manager.last_event_was_alt_modified())
        except (ImportError, AttributeError):  # Orca 45
            return False

    # A cell that Backspace or Delete took away, and the one Delete brings to the caret, by its name too.
    def _cell_spoken(self, text):
        """True when the one character `text` was spoken as a cell of the braille document with focus."""
        if len(text or "") != 1 or text in "\r\n" or not self.speak_cells:
            return False
        if not self._in_braille_doc(focused_object()):
            return False
        self._speak(cell_name(text))
        return True

    # Orca 45 and 46.
    def speakCharacter(self, character):
        if not self._cell_spoken(character):
            super().speakCharacter(character)

    # Orca 47 to 49.
    def speak_character(self, character):
        if not self._cell_spoken(character):
            super().speak_character(character)

    # Orca 50.
    def _on_text_deleted(self, event):
        manager = presentation_manager.get_manager()
        speak = manager.speak_character

        def named(character, *args, **kwargs):
            if not self._cell_spoken(character):
                speak(character, *args, **kwargs)

        manager.speak_character = named
        try:
            return super()._on_text_deleted(event)
        finally:
            del manager.speak_character

    # Orca 50 names.
    def say_character(self, obj):
        if not self._say_character_cells(obj):
            super().say_character(obj)

    def say_word(self, obj):
        if not self._say_word_cells(obj):
            super().say_word(obj)

    def say_line(self, obj, offset=None):
        if offset is not None or not self._say_line_cells(obj):
            super().say_line(obj, offset)

    # Orca 45 to 48 names; sayLine has no offset in 45 and 46.
    def sayCharacter(self, obj):
        if not self._say_character_cells(obj):
            super().sayCharacter(obj)

    def sayWord(self, obj):
        if not self._say_word_cells(obj):
            super().sayWord(obj)

    def sayLine(self, obj, offset=None):
        if offset is not None or not self._say_line_cells(obj):
            super().sayLine(obj, *(() if offset is None else (offset,)))


HELP = ("BrailleCraft keys, each with Alt. 7, the translated line. 8, the current style; twice quickly in a table, the "
    "row and column. 9, the location: page, line and column. 0, the document name and status line. Comma, the "
    "position on the line; twice quickly, the characters to the end of the line. Period, the number of characters on "
    "the line; twice quickly, the left spaces. End, the last word on the line. Semicolon, the translated line as the "
    "review place and back. U, the speaking level for up and down in a braille document. I, the style change and "
    "skipped line announcements. C, whether a braille keyboard is connected. In a table the program's "
    "Up and Down go to the entry above and below, Tab and Shift+Tab to the next entry and the one before. F7 goes to the translated line and back. With the Orca key and Alt: Up, the current table entry; H, this list.")
