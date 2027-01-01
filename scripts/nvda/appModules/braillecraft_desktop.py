# BrailleCraft NVDA add-on: the app module for braillecraft-desktop.exe.
#
# It gives NVDA what the BrailleCraft JAWS scripts (scripts/jaws) give JAWS, key for key and message for message:
#   Alt+7 the translated line; Alt+8 the current style (twice: table row and column); Alt+9 the location (page, line,
#   column); Alt+0 the document name and the status line; Alt+comma the position on the line (twice: characters to
#   the end); Alt+period the characters on the line (twice: the left spaces); Alt+End the last word on the line;
#   Alt+semicolon the review cursor to the translated line and back; Alt+U the speaking level for up and down in a
#   braille document (silent, braille characters, the translated line); Alt+I the style change and skipped line
#   announcements; Alt+P the echo for entry in a braille document; Alt+W the reading of a completed braille word at
#   a space; Alt+C whether a braille keyboard is connected; Alt+arrows the table entry moves with the entry spoken;
#   NVDA+Alt+UpArrow the table entry; NVDA+DownArrow (laptop: NVDA+A) reads a braille document from the caret on, a
#   line at a time as the translated line; F2, Alt+F3, Control+F8 and Control+H passed to the program with the new state
#   announced (six-key entry, the coded view, the translated line, highlighting); Shift+F3 with the changed text
#   spoken; NVDA+H the key help and NVDA+Shift+H the troubleshooting notes. In the Spell Check dialog the unknown
#   word is spoken and spelled when the dialog opens and after Enter (OK) brings the next one, Alt+Shift+L speaks and
#   spells it again, and a suggestion chosen in the list is spelled.
# In a braille document, typed characters and the characters, words and lines the caret moves over are spoken as
# braille cell names (the North American ASCII, Russian and Unicode braille pattern names of the JAWS scripts), a
# page change says the page, and style changes and skipped lines are announced when turned on; in the coded view of
# a print document a code is read as "code" and its letters, and a style start or end as "begin style" or "end
# style" with its name.
#
# How it finds the program's windows (spec 17): the editing area is the window of class BrailleCraftEditor with the
# accessible name "Document Editing Window"; its document window holds, after it, the status line (a static text:
# "Current Style: x  Page:n  Line:n  Column:n  c  Keys:1", or the table text in a table, with Page, Line and Column
# left out in the coded view, Keys:6 for six-key entry, H after it for highlighting and + for a connected braille
# keyboard) and the translated line (a read-only edit field, shown while View, Translated Line is on, "Error message
# 0" when the document has no translation); the document window's title holds "Document", and "Braille Document"
# for a braille document.

import ctypes
import os
import re
import time
from ctypes import wintypes

import api
import appModuleHandler
import braille
import config
import controlTypes
import eventHandler
import globalCommands
import speech
import textInfos
import ui
import wx
from NVDAObjects import NVDAObject
from NVDAObjects.IAccessible import getNVDAObjectFromEvent
from gui import guiHelper
from gui.settingsDialogs import SettingsPanel as _SettingsPanel
from keyboardHandler import KeyboardInputGesture
from scriptHandler import getLastScriptRepeatCount, script
from speech.commands import CallbackCommand
import winUser

CATEGORY = "BrailleCraft"
EDITOR_CLASS = "BrailleCraftEditor"
# The braille output table for a braille document: 6-dot computer braille, whose cells are those of North American
# ASCII braille (comma dot 6, semicolon dots 5 6, digits as lowered letters), as the JAWS scripts give JAWS.
COMPUTER_BRAILLE_TABLE = "en-us-comp6.ctb"

# --- settings (the JAWS scripts' Quick Settings choices) ---

CONFIG_SECTION = "braillecraft"
config.conf.spec[CONFIG_SECTION] = {
	# For up and down in a braille document: 0 silent, 1 the line as braille characters, 2 the translated line.
	"brailleLineSpeakingLevel": "integer(default=2,min=0,max=2)",
	# Echo for entry in a braille document: 0 as NVDA's typing echo, 1 silent, 2 characters, 3 words, 4 both.
	"brailleDocInputEcho": "integer(default=4,min=0,max=4)",
	"speakBrailleCharsAsLocalBrailleSigns": "boolean(default=True)",
	"announceStyleChanges": "boolean(default=False)",
	"announceForcedLineSkips": "boolean(default=False)",
	"showRequestedStatusInfoOnBrailleDisplay": "boolean(default=True)",
	"speakPrintLinesByWord": "boolean(default=False)",
	"useStatusLineForUnicodeValues": "boolean(default=False)",
}

LINE_LEVELS = ["silent for up and down in braille", "read line as braille characters for up and down in braille",
	"use translated line for up and down in braille"]
ECHO_NAMES = ["same as NVDA typing echo", "silent", "characters", "words", "characters and words"]


def setting(name):
	return config.conf[CONFIG_SECTION][name]


def say(text):
	"""Requested information: spoken, and shown on the braille display while that choice is on."""
	if setting("showRequestedStatusInfoOnBrailleDisplay"):
		ui.message(text)
	else:
		speech.speakMessage(text)


def setSetting(name, value):
	config.conf[CONFIG_SECTION][name] = value


# --- braille cell names (the JAWS scripts' tables, one name per character value) ---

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


def cellName(ch):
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


def plainCells(text):
	"""`text` with Unicode braille patterns (Report Braille to Screen Readers as Unicode Braille Patterns) as the
	characters that write the same cells, so a line reads the same either way and its blank cells are spaces."""
	return "".join(_NA_CELLS[ord(c) - 0x2800] if "\u2800" <= c < "\u2840" else c for c in text)


def cellsOf(text):
	"""`text` spoken cell by cell, runs of two or more spaces as a count."""
	text = plainCells(text)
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
			out.append(cellName(text[i]))
			i += 1
	return ", ".join(out)


# --- the program's windows ---

# The add-on's own binding, with the types of each call: NVDA is a 64-bit program from 2026.1, and ctypes.windll.user32
# is shared with NVDA, which sets types of its own on it.
user32 = ctypes.WinDLL("user32")
user32.GetClassNameW.argtypes = (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
user32.SendMessageTimeoutW.argtypes = (wintypes.HWND, wintypes.UINT, wintypes.WPARAM, ctypes.c_void_p, wintypes.UINT,
	wintypes.UINT, ctypes.POINTER(ctypes.c_size_t))
user32.SendMessageTimeoutW.restype = ctypes.c_ssize_t
user32.GetWindowTextW.argtypes = (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
user32.GetForegroundWindow.argtypes = ()
user32.GetForegroundWindow.restype = wintypes.HWND
user32.GetWindow.argtypes = (wintypes.HWND, wintypes.UINT)
user32.GetWindow.restype = wintypes.HWND
user32.GetParent.argtypes = (wintypes.HWND,)
user32.GetParent.restype = wintypes.HWND
user32.GetAncestor.argtypes = (wintypes.HWND, wintypes.UINT)
user32.GetAncestor.restype = wintypes.HWND
user32.IsWindowVisible.argtypes = (wintypes.HWND,)
GW_HWNDNEXT = 2
GW_CHILD = 5
GA_ROOT = 2
# The Spell Check dialog (dialog 1050): its title, and the label before the static text that shows the unknown word.
SPELL_TITLE = "Spell Check..."
SPELL_WORD_LABEL = "Unknown word:"


def _ui_words():
	"""The program's own words in the language of its menus, by the English ones: the file ui-words.ini of its settings
	folder, there while its language is not English; read again when it has changed."""
	global _uiWords
	path = os.path.join(os.environ.get("APPDATA", ""), "BrailleCraft", "ui-words.ini")
	try:
		changed = os.stat(path).st_mtime_ns
		if changed != _uiWords[0]:
			with open(path, encoding="utf-16") as f:
				lines = [line.rstrip("\r\n").split("=", 1) for line in f if "=" in line]
			_uiWords = (changed, dict(lines))
	except (OSError, UnicodeError):
		_uiWords = (0, {})
	return _uiWords[1]


def ui_word(english):
	"""A word of the program's window in the language of its menus."""
	return _ui_words().get(english, english)


_uiWords = (0, {})
WM_GETTEXT = 0x000D
WM_GETTEXTLENGTH = 0x000E
SMTO_ABORTIFHUNG = 0x0002


def _className(hwnd):
	buf = ctypes.create_unicode_buffer(256)
	user32.GetClassNameW(hwnd, buf, 256)
	return buf.value


def _windowText(hwnd):
	"""The text of a window in the program, read through WM_GETTEXT (the title of a frame, the text of a static text
	or an edit field), with a time limit so a busy program never holds NVDA."""
	res = ctypes.c_size_t()
	if not user32.SendMessageTimeoutW(hwnd, WM_GETTEXTLENGTH, 0, None, SMTO_ABORTIFHUNG, 500, ctypes.byref(res)):
		return ""
	n = int(res.value)
	buf = ctypes.create_unicode_buffer(n + 1)
	user32.SendMessageTimeoutW(hwnd, WM_GETTEXT, n + 1, buf, SMTO_ABORTIFHUNG, 500, ctypes.byref(res))
	return buf.value


def _title(hwnd):
	"""A top-level window's title as Windows keeps it: the program is not asked, so a busy one never holds NVDA."""
	buf = ctypes.create_unicode_buffer(256)
	user32.GetWindowTextW(hwnd, buf, 256)
	return buf.value


def _spellDialog():
	"""The Spell Check dialog when it is the foreground window, else 0."""
	h = user32.GetForegroundWindow()
	return h if h and _title(h) == ui_word(SPELL_TITLE) else 0


def _unknownWord(dialog):
	"""The word the Spell Check dialog shows: the text of the static text after the label "Unknown word:"."""
	h = user32.GetWindow(dialog, GW_CHILD)
	after = False
	while h:
		if _className(h) == "Static":
			text = _windowText(h)
			if after:
				return text
			after = text == ui_word(SPELL_WORD_LABEL)
		h = user32.GetWindow(h, GW_HWNDNEXT)
	return ""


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
			said.append(cellsOf(part) if cells else part.strip())
	return ", ".join(said)


def _brailleInput():
	"""NVDA's handler of braille typed on a display, by the name this NVDA has for it."""
	try:
		from braille import input as module
	except ImportError:  # before NVDA 2026.2
		import brailleInput as module
	return module.handler


class DocWindows:
	"""The windows of the document whose editing area is `editor`."""

	def __init__(self, editor):
		self.editor = editor
		self.frame = user32.GetParent(editor)
		self.status = 0
		self.trans = 0
		h = user32.GetWindow(self.frame, GW_CHILD)
		while h:
			cls = _className(h)
			if cls == "Static" and not self.status and _windowText(h).startswith(ui_word("Current Style:")):
				self.status = h
			elif cls == "Static" and not self.status and ui_word("Row") in _windowText(h):
				self.status = h
			elif cls in ("Edit", "RICHEDIT50W") and not self.trans:
				self.trans = h
			h = user32.GetWindow(h, GW_HWNDNEXT)

	@property
	def title(self):
		# The main window's: "BrailleCraft - [name -- Braille Document]" for the document in front. The page of the tab
		# bar that holds the document has no title of its own.
		return _title(user32.GetAncestor(self.editor, GA_ROOT))

	@property
	def isBraille(self):
		return any(ui_word(w) in self.title for w in ("Braille Document", "New Braille Document", "Untitled Braille Document"))

	@property
	def statusText(self):
		return _windowText(self.status) if self.status else ""

	@property
	def transShowing(self):
		"""1 when the translated line is shown, -1 when it shows that there is no translation, 0 when hidden."""
		if not self.trans or not user32.IsWindowVisible(self.trans):
			return 0
		return -1 if _windowText(self.trans) == ui_word("Error message 0") else 1

	@property
	def transText(self):
		return _windowText(self.trans) if self.trans else ""


class _Read:
	"""The translated line as it was read at one moment (of a DocWindows)."""

	def __init__(self, docs):
		self.transShowing = docs.transShowing
		self.transText = docs.transText


class Status:
	"""The status line taken apart: page, line and column (None in the coded view), the style, the table place, the
	keys field."""

	def __init__(self, text):
		self.text = text
		m = re.search(re.escape(ui_word("Page:")) + r"\s*(\S+)", text)
		self.page = m.group(1) if m else None
		m = re.search(re.escape(ui_word("Line:")) + r"\s*(\d+)", text)
		self.line = int(m.group(1)) if m else None
		m = re.search(re.escape(ui_word("Column:")) + r"\s*(\d+)", text)
		self.column = int(m.group(1)) if m else None
		m = re.search(re.escape(ui_word("Current Style:")) + r"\s*(.*?)(?:\s\s|$)", text)
		self.style = m.group(1).strip() if m else ""
		m = re.search(re.escape(ui_word("Row")) + r"\s*(\d+)/(\d+)", text)
		self.row = (int(m.group(1)), int(m.group(2))) if m else None
		m = re.search(re.escape(ui_word("Col")) + r"\s*(\d+)/(\d+)", text)
		self.col = (int(m.group(1)), int(m.group(2))) if m else None
		self.inTable = bool(self.row and self.col) or any(ui_word(w) in text for w in ("Matrix", "Matrix Left Fence", "Matrix Right Fence"))
		# In a table the status line carries the table text in place of the style.
		if self.inTable and not self.style:
			self.style = re.sub(r"\s+" + re.escape(ui_word("Row")) + r"\s*\d+/\d+.*$", "", text.split("  ")[0]).strip()
		m = re.search(re.escape(ui_word("Keys:")) + r"(\d)([Hh+]?)", text)
		self.sixKey = bool(m and m.group(1) == "6")
		self.highlight = bool(m and m.group(2).upper() == "H")
		self.keyboard = bool(m and m.group(2) == "+")
		m = re.search(r"U\+([0-9A-Fa-f]{4})", text)
		self.unicode = m.group(1).upper() if m else None
		# The editing area shows a hard hyphen as a hyphen; the character field holds the character itself.
		self.hardHyphen = "\u2011" in text
		m = re.search(r"\s(\[[^\]]*\])(?:\s|$)", text)
		self.bracketed = m.group(1) if m else None

	@property
	def coded(self):
		# The coded view leaves Page, Line and Column off the status line; a status line that was not found is not
		# taken for the coded view.
		return self.page is None and bool(self.text)


# --- the editing area as NVDA sees it ---

class EditingWindow(NVDAObject):
	"""The program's drawn editing window (its UI Automation text), with the braille document and coded view
	behaviour of the JAWS scripts over NVDA's own editable text handling."""

	def _docs(self):
		return DocWindows(self.windowHandle)

	def _cells(self, text):
		"""A braille document's patterns as the characters that write the same cells; braille patterns typed in a print
		document stay what they are."""
		if any("\u2800" <= c < "\u2840" for c in text) and self._docs().isBraille:
			return plainCells(text)
		return text

	def _lineText(self, info=None):
		try:
			if info is None:
				info = self.makeTextInfo(textInfos.POSITION_CARET)
			info = info.copy()
			info.expand(textInfos.UNIT_LINE)
			return self._cells(info.text.rstrip("\r\n"))
		except Exception:
			return ""

	def _charAt(self, info=None):
		try:
			if info is None:
				info = self.makeTextInfo(textInfos.POSITION_CARET)
			info = info.copy()
			info.expand(textInfos.UNIT_CHARACTER)
			return info.text
		except Exception:
			return ""

	def _toEndOfLine(self, info=None):
		try:
			if info is None:
				info = self.makeTextInfo(textInfos.POSITION_CARET)
			end = info.copy()
			end.expand(textInfos.UNIT_LINE)
			end.setEndPoint(info, "startToStart")
			return self._cells(end.text.rstrip("\r\n"))
		except Exception:
			return ""

	def _decipher(self, info):
		"""In the coded view: the code at the caret spoken (see decipher). True when there is one."""
		code = decipher(self._toEndOfLine(info))
		if not code:
			return False
		speech.speakMessage(code[0])
		if code[1]:
			speech.speakSpelling(code[1])
		return True

	def _brailleLine(self, docs, info=None):
		"""The caret's line of a braille document as it is spoken: the translated line, or its cells when that is
		chosen or there is no translated line; "" for a blank line."""
		line = self._lineText(info).rstrip()
		if not line:
			return ""
		coded = spoken_codes(line, True) if Status(docs.statusText).coded else ""
		if coded:
			return coded
		text = docs.transText if setting("brailleLineSpeakingLevel") != 1 and docs.transShowing == 1 else ""
		return text if text.strip() else cellsOf(line)

	# --- say all in a braille document (the JAWS scripts' SpecialSayAll) ---
	# NVDA's own say all reads the document's text, which in a braille document is its cells as letters. Here each
	# line is spoken as moving to it speaks it, and the caret goes down a line when it has been spoken. Whatever stops
	# speech stops the reading: the call at the end of a line is dropped with the line.

	_sayAllRun = 0

	@script(description="Reads a braille document from the caret on, a line at a time", category=CATEGORY,
		gestures=("kb(desktop):NVDA+downArrow", "kb(laptop):NVDA+a"))
	def script_brailleSayAll(self, gesture):
		if not self._docs().isBraille:
			globalCommands.commands.script_sayAll(gesture)
			return
		EditingWindow._sayAllRun += 1
		self._sayAllLine(EditingWindow._sayAllRun)

	def _sayAllGoesOn(self, run):
		focus = api.getFocusObject()
		return run == EditingWindow._sayAllRun and getattr(focus, "windowHandle", None) == self.windowHandle

	def _sayAllLine(self, run):
		text = self._brailleLine(self._docs())
		if text:
			speech.speak([text, CallbackCommand(lambda: wx.CallAfter(self._sayAllDown, run), name="braillecraft:line")])
		else:
			self._sayAllDown(run)

	def _sayAllDown(self, run):
		if not self._sayAllGoesOn(run):
			return
		status = Status(self._docs().statusText)
		KeyboardInputGesture.fromName("downArrow").send()
		wx.CallLater(60, self._sayAllMoved, run, (status.page, status.line), 0)

	def _sayAllMoved(self, run, before, tries):
		if not self._sayAllGoesOn(run):
			return
		status = Status(self._docs().statusText)
		if (status.page, status.line) != before:
			self.appModule.announceMoves(status, textInfos.UNIT_LINE)
			self._sayAllLine(run)
		elif tries < 8:
			wx.CallLater(60, self._sayAllMoved, run, before, tries + 1)
		# Else the caret is on the last line: the reading is over.

	def _caretScriptPostMovedHelper(self, speakUnit, gesture, info=None):
		app = self.appModule
		docs = self._docs()
		self._wordFrom = None
		self._lineSeen = self._beforeCaret()
		status = Status(docs.statusText)
		app.announceMoves(status, speakUnit)
		if info is None:
			try:
				info = self.makeTextInfo(textInfos.POSITION_CARET)
			except Exception:
				info = None
		braille_doc = docs.isBraille
		if braille_doc:
			# What a word typed here adds is told from the line as it is now.
			app.lastTrans = docs.transText
		if speakUnit == textInfos.UNIT_LINE and braille_doc:
			if info is not None:
				api.setReviewPosition(info.copy(), isCaret=True)
			if setting("brailleLineSpeakingLevel"):
				speech.speakMessage(self._brailleLine(docs, info) or "blank")
			braille.handler.handleCaretMove(self)
			return
		if speakUnit in (textInfos.UNIT_CHARACTER, textInfos.UNIT_WORD) and status.coded and info is not None:
			if self._decipher(info):
				api.setReviewPosition(info.copy(), isCaret=True)
				braille.handler.handleCaretMove(self)
				return
			# The program's words end at a code, NVDA's do not.
			m = re.match(r"[^\[<\s]+", self._toEndOfLine(info)) if speakUnit == textInfos.UNIT_WORD else None
			if m:
				api.setReviewPosition(info.copy(), isCaret=True)
				speech.speakMessage(cellsOf(m.group(0)) if braille_doc and setting("speakBrailleCharsAsLocalBrailleSigns") else m.group(0))
				braille.handler.handleCaretMove(self)
				return
		if speakUnit == textInfos.UNIT_CHARACTER and braille_doc and setting("speakBrailleCharsAsLocalBrailleSigns"):
			c = self._charAt(info)
			if c and c not in "\r\n":
				if info is not None:
					api.setReviewPosition(info.copy(), isCaret=True)
				speech.speakMessage(cellName(c))
				braille.handler.handleCaretMove(self)
				return
		if speakUnit == textInfos.UNIT_CHARACTER and not braille_doc and (self._charAt(info) == "\u00a0" or status.bracketed == "[']"):
			api.setReviewPosition(info.copy(), isCaret=True)
			speech.speakMessage("hard space")
			braille.handler.handleCaretMove(self)
			return
		if speakUnit == textInfos.UNIT_CHARACTER and not braille_doc and status.hardHyphen and self._charAt(info) in ("-", "\u2011"):
			api.setReviewPosition(info.copy(), isCaret=True)
			speech.speakMessage("hard hyphen")
			if setting("useStatusLineForUnicodeValues"):
				speech.speakMessage("U+2011 Hex")
			braille.handler.handleCaretMove(self)
			return
		if speakUnit == textInfos.UNIT_CHARACTER and setting("useStatusLineForUnicodeValues"):
			# The status line's character field: U+XXXX (View Preferences verbose labels), [-] an assisted hyphen, spoken
			# as the JAWS scripts speak them.
			if status.bracketed == "[-]" and info is not None:
				api.setReviewPosition(info.copy(), isCaret=True)
				speech.speakMessage("assisted hyphen")
				braille.handler.handleCaretMove(self)
				return
			if status.unicode:
				super()._caretScriptPostMovedHelper(speakUnit, gesture, info)
				speech.speakMessage("U+" + status.unicode + " Hex")
				return
		if speakUnit == textInfos.UNIT_WORD and braille_doc and setting("speakBrailleCharsAsLocalBrailleSigns"):
			try:
				w = info.copy()
				w.expand(textInfos.UNIT_WORD)
				word = w.text.strip("\r\n")
			except Exception:
				word = ""
			if word:
				api.setReviewPosition(info.copy(), isCaret=True)
				speech.speakMessage(cellsOf(plainCells(word).rstrip()))
				braille.handler.handleCaretMove(self)
				return
		if speakUnit == textInfos.UNIT_LINE and status.coded and not braille_doc and setting("speakPrintLinesByWord"):
			line = self._lineText(info)
			if info is not None:
				api.setReviewPosition(info.copy(), isCaret=True)
			words = re.sub(r"\[([^\]]*)\]", lambda m: " code " + " ".join(m.group(1)) + " ", line)
			words = re.sub(r"<(/?)([^<>]+)>", lambda m: (" end style " if m.group(1) else " begin style ") + m.group(2) + " ", words)
			speech.speakMessage(words or "blank")
			braille.handler.handleCaretMove(self)
			return
		super()._caretScriptPostMovedHelper(speakUnit, gesture, info)

	# A braille document's cells reach a braille display exactly: while its editing window has focus the braille
	# input and output table is 6-dot computer braille (the cells of North American ASCII braille, as the JAWS scripts turn
	# Grade 2 translation and 8-dot braille off in a braille document), and the user's tables come back when focus
	# leaves. With Report Braille to Screen Readers as Unicode Braille Patterns on, the text already comes as
	# patterns, which every table with the braille patterns mapping shows as their dots.
	def reportFocus(self):
		docs = self._docs()
		if not docs.isBraille:
			super().reportFocus()
			return
		# The window's name and kind, then its line as moving to it speaks it.
		speech.speakObjectProperties(self, name=True, role=True, description=True, reason=controlTypes.OutputReason.FOCUS)
		if setting("brailleLineSpeakingLevel"):
			speech.speakMessage(self._brailleLine(docs) or "blank")

	def event_gainFocus(self):
		super().event_gainFocus()
		if self._docs().isBraille:
			self._lineSeen = self._beforeCaret()
			self.appModule.lastTrans = self._docs().transText
			self.appModule.enterBrailleDoc()
		else:
			self.appModule.leaveBrailleDoc()

	def event_loseFocus(self):
		self.appModule.leaveBrailleDoc()
		super().event_loseFocus()

	def event_typedCharacter(self, ch):
		docs = self._docs()
		if not docs.isBraille:
			super().event_typedCharacter(ch)
			return
		echo = setting("brailleDocInputEcho")
		if echo == 0:
			super().event_typedCharacter(ch)
			return
		if ch in "\r\n":
			self._lineSeen = self._wordFrom = None
			if echo >= 2:
				speech.speakMessage("new line")
		elif echo in (2, 4) and ch >= " ":
			if ch not in " \t" and Status(docs.statusText).sixKey:
				self._awaitCell()
			else:
				speech.speakMessage(cellName(ch))
		finished = echo in (3, 4) and ch in " \t" and self._lastTyped not in " \t\r\n"
		self._lastTyped = ch
		if finished and not self._finishing:
			self._finishing = True
			self._speakCompletedWord(time.monotonic() + 2)

	_lastTyped = " "
	_finishing = False

	def _typing(self):
		"""Whether typed characters are waiting for this window's event_typedCharacter: the program may have them already."""
		return eventHandler.isPendingEvents("typedCharacter")

	def _speakCompletedWord(self, until):
		# NVDA hears of a character as the program takes it, and the program answers only when it has put it in the text
		# and renewed the translated line. So with no character waiting before and after the reading, what was read
		# holds the typed characters and no more. A slow computer is waited for, two seconds at most.
		docs = self._docs()
		waiting = self._typing()
		if not waiting:
			line = self._beforeCaret()
			docs = _Read(docs)
			waiting = self._typing() or (docs.transShowing == 1 and not docs.transText)
		if waiting and time.monotonic() < until and api.getFocusObject() is self:
			wx.CallLater(30, self._speakCompletedWord, until)
			return
		self._finishing = False
		if waiting:
			line = self._beforeCaret()
		# The next word may have been begun meanwhile: it is not a finished one yet. In six-key entry its first cell
		# stands in the text once the keys come up.
		begun = self._lastTyped not in " \t\r\n" and line != self._wordFrom
		self.appModule.speakCompletedBrailleWord(docs, begun)

	def _backspaceScriptHelper(self, unit, gesture):
		"""NVDA's own, with the cell that goes named as a typed one is."""
		if unit != textInfos.UNIT_CHARACTER or not self._docs().isBraille or not setting("speakBrailleCharsAsLocalBrailleSigns"):
			super()._backspaceScriptHelper(unit, gesture)
			return
		try:
			old = self.makeTextInfo(textInfos.POSITION_CARET)
			gone = old.copy()
			cell = ""
			if gone.move(unit, -1) < 0:
				gone.expand(unit)
				cell = gone.text
			bookmark = old.bookmark
		except Exception:
			gesture.send()
			return
		gesture.send()
		moved, info = self._hasCaretMoved(bookmark)
		if not moved:
			return
		speech.speakMessage("new line" if cell.strip("\r") == "\n" else cellsOf(cell))
		self._caretScriptPostMovedHelper(None, gesture, info)

	# In six-key entry the keys f d s j k l reach NVDA as letters, while the program types one cell for the keys held
	# together, when they come up. So the cells are read from the text once the caret has gone over them: what the line
	# has more than when it was last looked at, for as many cells at most as keys were typed.

	_cellFrom = None
	_cellUntil = 0
	_cellKeys = 0
	_lineSeen = None
	# The line as it was before the word being typed.
	_wordFrom = None

	def _awaitCell(self):
		self._cellUntil = time.monotonic() + 2
		self._cellKeys += 1
		first = self._cellFrom is None
		if first:
			line = self._beforeCaret()
			seen = self._lineSeen
			more = len(line) - len(seen) if seen is not None and line.startswith(seen) else 0
			# A quick key may be in the text already (with the blank before it, which the line shows only now).
			self._cellFrom = seen if 0 < more <= self._cellKeys + 1 else line
		if self._lastTyped in " \t\r\n":
			self._wordFrom = self._cellFrom
		if first:
			self._speakCell()

	def _beforeCaret(self):
		"""The text of the caret's line up to the caret."""
		try:
			info = self.makeTextInfo(textInfos.POSITION_CARET)
			line = info.copy()
			line.expand(textInfos.UNIT_LINE)
			line.setEndPoint(info, "endToStart")
			return line.text
		except Exception:
			return ""

	def _speakCell(self):
		text = self._beforeCaret()
		if text != self._cellFrom:
			new = text[len(self._cellFrom):] if text.startswith(self._cellFrom) else text[-1:]
			# A blank was named as it was typed.
			new = "" if self._cellFrom.startswith(text) else plainCells(new).replace(" ", "")
			if new:
				speech.speakMessage(cellsOf(new))
			self._cellFrom = text
		if time.monotonic() < self._cellUntil and api.getFocusObject() is self:
			wx.CallLater(30, self._speakCell)
		else:
			self._lineSeen = text
			self._cellFrom = None
			self._cellKeys = 0

	# Tab and Shift+Tab in a table: the entry they come to, as the JAWS scripts read it.
	@script(gestures=("kb:tab", "kb:shift+tab"))
	def script_tableTab(self, gesture):
		gesture.send()
		wx.CallLater(150, self._sayAfterTab)

	def _sayAfterTab(self):
		if api.getFocusObject() != self:
			return
		docs = self._docs()
		status = Status(docs.statusText)
		if status.inTable or self.appModule.inTable:
			self.appModule.announceMoves(status, None)
		if status.inTable:
			self.appModule._speakTableEntry(self, docs, status)


class SpellCheckControl(NVDAObject):
	"""A control of the Spell Check dialog: Enter (OK) is followed by the next unknown word, spoken and spelled (the
	JAWS scripts' Enter in that dialog); Enter is bound here only, so elsewhere it keeps NVDA's own handling."""

	def script_spellCheckEnter(self, gesture):
		gesture.send()
		dialog = _spellDialog()
		if dialog:
			wx.CallLater(200, self.appModule._afterSpellEnter, dialog)

	__gestures = {"kb:enter": "spellCheckEnter"}


# --- the app module ---

class AppModule(appModuleHandler.AppModule):
	def __init__(self, *args, **kwargs):
		super().__init__(*args, **kwargs)
		self.lastPage = None
		self.lastLine = None
		self.lastStyle = None
		self.inTable = False
		self.lastPlace = None
		self.lastTrans = ""
		self.reviewOnTransLine = False
		self.savedTable = None
		self.spellDialog = 0

	def chooseNVDAObjectOverlayClasses(self, obj, clsList):
		if obj.windowClassName == EDITOR_CLASS:
			clsList.insert(0, EditingWindow)
		elif obj.windowHandle and _title(user32.GetAncestor(obj.windowHandle, GA_ROOT)) == ui_word(SPELL_TITLE):
			clsList.insert(0, SpellCheckControl)

	# --- the braille display in a braille document (see EditingWindow.event_gainFocus) ---

	def enterBrailleDoc(self):
		if self.savedTable is not None:
			return
		try:
			import brailleTables
			# The table setter also writes the table name into the configuration, so the configured name (it may be
			# "auto") is kept and put back as well.
			# The input table with it: dots typed on the display are the document's cells, not a contracted word's.
			self.savedTable = (
				braille.handler.table, config.conf["braille"]["translationTable"],
				_brailleInput().table, config.conf["braille"]["inputTable"])
			braille.handler.table = brailleTables.getTable(COMPUTER_BRAILLE_TABLE)
			_brailleInput().table = brailleTables.getTable(COMPUTER_BRAILLE_TABLE)
		except Exception:
			self.savedTable = None

	def leaveBrailleDoc(self):
		if self.savedTable is None:
			return
		table, name, inputTable, inputName = self.savedTable
		self.savedTable = None
		try:
			braille.handler.table = table
			config.conf["braille"]["translationTable"] = name
			_brailleInput().table = inputTable
			config.conf["braille"]["inputTable"] = inputName
		except Exception:
			pass

	def event_appModule_loseFocus(self):
		self.leaveBrailleDoc()

	def terminate(self):
		self.leaveBrailleDoc()
		super().terminate()

	# --- the Spell Check dialog (the JAWS scripts' SpeakSpellCheckWord and SayHighlightedText) ---

	def event_gainFocus(self, obj, nextHandler):
		nextHandler()
		dialog = _spellDialog()
		if not dialog:
			self.spellDialog = 0
		elif dialog != self.spellDialog:
			self.spellDialog = dialog
			self._speakUnknownWord(dialog)
		elif obj.role == controlTypes.Role.LISTITEM and obj.name:
			speech.speakSpelling(obj.name)

	def _speakUnknownWord(self, dialog):
		word = _unknownWord(dialog)
		if word:
			speech.speakMessage(ui_word(SPELL_WORD_LABEL) + " " + word)
			speech.speakSpelling(word)
			braille.handler.message(word)

	@script(description="Speaks and spells the unknown word of the Spell Check dialog", category=CATEGORY,
		gesture="kb:alt+shift+l")
	def script_speakSpellCheckWord(self, gesture):
		dialog = _spellDialog()
		if dialog:
			self._speakUnknownWord(dialog)
		else:
			gesture.send()

	def _afterSpellEnter(self, dialog):
		# The dialog closes when no word is left; the end message then speaks for itself.
		if _spellDialog() == dialog:
			self._speakUnknownWord(dialog)

	# The editing area with focus, or None (then "not in document window" is said).
	def _editor(self, speak=True):
		obj = api.getFocusObject()
		if obj and obj.windowClassName == EDITOR_CLASS and obj.appModule is self:
			return obj
		if speak:
			say("not in document window")
		return None

	def announceMoves(self, status, speakUnit):
		"""After a caret move: the page when it changed, a style change and a skipped line when those are on."""
		if not status.coded and status.page != self.lastPage and self.lastPage is not None and status.page is not None:
			speech.speakMessage("Page " + status.page)
		if (setting("announceForcedLineSkips") and speakUnit == textInfos.UNIT_LINE and status.line is not None
				and self.lastLine is not None and status.page == self.lastPage and abs(status.line - self.lastLine) > 1):
			speech.speakMessage("line skip")
		if setting("announceStyleChanges") and status.style and self.lastStyle is not None and status.style != self.lastStyle:
			speech.speakMessage(status.style)
		if status.inTable and not self.inTable:
			speech.speakMessage("entering table")
		elif self.inTable and not status.inTable:
			speech.speakMessage("exiting table")
		for text in table_place(status, self.lastPlace if self.inTable else None):
			speech.speakMessage(text)
		self.lastPlace = (status.row, status.col)
		self.lastPage = status.page
		self.lastLine = status.line
		self.lastStyle = status.style
		self.inTable = status.inTable

	def speakCompletedBrailleWord(self, docs, begun=False):
		"""At a space in a braille document: the word the translated line gained (its print form), without the next one
		when that is `begun`. A page number or other text after the place typed at is not part of it."""
		new = (docs.transText if docs.transShowing == 1 else "").rstrip()
		old = self.lastTrans
		self.lastTrans = new
		if not new.strip():
			return
		i = 0
		while i < len(old) and i < len(new) and old[i] == new[i]:
			i += 1
		end = len(new)
		while end > i and len(old) - (len(new) - end) > i and old[end - len(new) - 1] == new[end - 1]:
			end -= 1
		if new[i:i + 1].strip():
			i = new.rfind(" ", 0, i) + 1  # whole words
		added = new[i:end].strip()
		if begun:
			added = added.rpartition(" ")[0].rstrip()
			self.lastTrans = new[:i] + added + new[end:]
		elif not added:
			added = (re.sub(r"\s{2,}\d+$", "", new) or new).split(" ")[-1]
		if added:
			speech.speakMessage(added)

	# --- the reading keys ---

	@script(description="Speaks the translated line (print for a braille document, braille cells for a print one)",
		category=CATEGORY, gesture="kb:alt+7")
	def script_speakTransLine(self, gesture):
		ed = self._editor()
		if not ed:
			return
		docs = DocWindows(ed.windowHandle)
		if docs.transShowing == 0:
			# Turned on for the reading, as the JAWS script does with Control+F8.
			say("translated line on")
			self._turnOnTransLine(ed.windowHandle)
			return
		self._speakTransLineNow(ed.windowHandle, 10)

	def _turnOnTransLine(self, hwnd):
		# Once the Alt of Alt+7 is up: with it still down the program would get Control+Alt+F8.
		if winUser.getAsyncKeyState(winUser.VK_MENU) & 32768:
			wx.CallLater(50, self._turnOnTransLine, hwnd)
			return
		KeyboardInputGesture.fromName("control+f8").send()
		wx.CallLater(300, self._speakTransLineNow, hwnd)

	def _speakTransLineNow(self, hwnd, tries=0):
		docs = DocWindows(hwnd)
		if docs.transShowing == -1:
			say("translation not available")
			return
		text = docs.transText
		if not text.strip() and tries < 10:
			# Just turned on, the line is still being translated.
			wx.CallLater(150, self._speakTransLineNow, hwnd, tries + 1)
			return
		if not text.strip():
			say("blank")
			return
		if docs.isBraille:
			# Right-to-left scripts come reversed in the window; they are reversed back and spelled, as in JAWS.
			if any(0x0590 <= ord(c) <= 0x06FF or 0xFB1D <= ord(c) <= 0xFB4F or 0xFE00 <= ord(c) <= 0xFEFF for c in text):
				speech.speakSpelling(text[::-1])
			else:
				say(text)
		else:
			say(cellsOf(text))

	@script(description="Speaks the current style; twice: the row and column in a table", category=CATEGORY,
		gesture="kb:alt+8")
	def script_sayStyleName(self, gesture):
		ed = self._editor()
		if not ed:
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		if getLastScriptRepeatCount() > 0 and status.inTable and status.row and status.col:
			say("Row %d Column %d" % (status.row[0], status.col[0]))
			return
		say(status.style or "not in document window")

	@script(description="Speaks the location: page, line and column", category=CATEGORY, gesture="kb:alt+9")
	def script_sayLocation(self, gesture):
		ed = self._editor()
		if not ed:
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		if status.coded:
			say("location not available in coded view, press Alt+F3 to turn codes off")
			return
		say("P%s L%s C%s" % (status.page, status.line, status.column))

	@script(description="Speaks the document name and the status line", category=CATEGORY, gesture="kb:alt+0")
	def script_sayDocNameAndStatusLine(self, gesture):
		ed = self._editor()
		if not ed:
			return
		docs = DocWindows(ed.windowHandle)
		say(docs.title + ": " + docs.statusText)

	@script(description="Speaks the position on the line; twice: the characters to the last non-space character",
		category=CATEGORY, gesture="kb:alt+,")
	def script_sayLinePosition(self, gesture):
		ed = self._editor()
		if not ed:
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		line = ed._lineText()
		pos = status.column if status.column is not None else len(line) - len(ed._toEndOfLine()) + 1
		toEnd = len(line) - pos + 1
		if getLastScriptRepeatCount() == 0:
			say("position %d end of line" % pos if toEnd == 0 else "position %d" % pos)
		else:
			say("%d to last nonspace character" % (len(line.rstrip()) - pos))

	@script(description="Speaks the number of characters on the line; twice: the left spaces", category=CATEGORY,
		gesture="kb:alt+.")
	def script_sayTotalAndLeftOffset(self, gesture):
		ed = self._editor()
		if not ed:
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		if status.coded:
			say("coded view")
			return
		line = ed._lineText()
		if getLastScriptRepeatCount() == 0:
			say("%d total characters." % len(line))
		else:
			say("%d left spaces" % (len(line) - len(line.lstrip())))

	@script(description="Speaks the last word on the line", category=CATEGORY, gesture="kb:alt+end")
	def script_speakLastWord(self, gesture):
		ed = self._editor()
		if not ed:
			return
		docs = DocWindows(ed.windowHandle)
		status = Status(docs.statusText)
		if status.coded:
			say("location not available in coded view, press Alt+F3 to turn codes off")
			return
		word = re.split(r"[ -]", ed._lineText().rstrip())[-1]
		say(cellsOf(word) if docs.isBraille else word)

	@script(description="Moves the review cursor to the start of the translated line, and back to the caret",
		category=CATEGORY, gesture="kb:alt+;")
	def script_transLineCursorToggle(self, gesture):
		focus = api.getFocusObject()
		if self.reviewOnTransLine:
			self.reviewOnTransLine = False
			api.setNavigatorObject(focus)
			try:
				api.setReviewPosition(focus.makeTextInfo(textInfos.POSITION_CARET))
			except Exception:
				pass
			say("review cursor at caret")
			return
		ed = self._editor()
		if not ed:
			return
		docs = DocWindows(ed.windowHandle)
		if docs.transShowing == 0:
			KeyboardInputGesture.fromName("control+f8").send()
			say("turning on translated line")
			wx.CallLater(300, self._reviewToTransLine, ed.windowHandle)
			return
		self._reviewToTransLine(ed.windowHandle)

	def _reviewToTransLine(self, hwnd):
		docs = DocWindows(hwnd)
		if docs.transShowing == 0 or not docs.trans:
			say("translated line not available")
			return
		obj = getNVDAObjectFromEvent(docs.trans, winUser.OBJID_CLIENT, 0)
		if not obj:
			say("translated line not available")
			return
		api.setNavigatorObject(obj)
		try:
			api.setReviewPosition(obj.makeTextInfo(textInfos.POSITION_FIRST))
		except Exception:
			pass
		self.reviewOnTransLine = True
		say("review cursor at start of translated line")

	@script(description="Cycles the speaking level for up and down in a braille document", category=CATEGORY,
		gesture="kb:alt+u")
	def script_readLineInBrailleDocToggle(self, gesture):
		# In a dialog Alt with the letter is the dialog's own key.
		if not self._editor(speak=False):
			gesture.send()
			return
		level = setting("brailleLineSpeakingLevel")
		level = {0: 2, 2: 1, 1: 0}[level]
		setSetting("brailleLineSpeakingLevel", level)
		say(LINE_LEVELS[level])

	@script(description="Cycles the announcements of style changes and skipped lines", category=CATEGORY,
		gesture="kb:alt+i")
	def script_readStyleChangeToggle(self, gesture):
		if not self._editor(speak=False):
			gesture.send()
			return
		style = setting("announceStyleChanges")
		skips = setting("announceForcedLineSkips")
		if not style and not skips:
			style = True
		elif style and not skips:
			skips = True
		elif style and skips:
			style = False
		else:
			skips = False
		setSetting("announceStyleChanges", style)
		setSetting("announceForcedLineSkips", skips)
		say(("Announcements: Change of style on." if style else "Announcements: change of style off.")
			+ " " + ("Skipped lines on." if skips else "Skipped lines off."))

	@script(description="Cycles the echo for entry in a braille document", category=CATEGORY, gesture="kb:alt+p")
	def script_brailleDocInputEchoToggle(self, gesture):
		if not self._editor(speak=False):
			gesture.send()
			return
		echo = (setting("brailleDocInputEcho") + 1) % 5
		setSetting("brailleDocInputEcho", echo)
		say("Echo for Braille entry is " + ECHO_NAMES[echo])

	@script(description="Toggles the reading of a completed braille word when you press space", category=CATEGORY,
		gesture="kb:alt+w")
	def script_speakCompletedBrailleWordsToggle(self, gesture):
		# In a dialog Alt with the letter is the dialog's own key.
		if not self._editor(speak=False):
			gesture.send()
			return
		echo = setting("brailleDocInputEcho")
		if echo in (3, 4):
			setSetting("brailleDocInputEcho", 1 if echo == 3 else 2)
			say("echo completed braille words off")
		else:
			setSetting("brailleDocInputEcho", 4 if echo == 2 else 3)
			say("echo completed braille words on")

	@script(description="Says whether a braille keyboard (Cosmo) is connected", category=CATEGORY, gesture="kb:alt+c")
	def script_checkCosmo(self, gesture):
		ed = self._editor(speak=False)
		if not ed:
			gesture.send()
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		say("Cosmo connected" if status.keyboard else "Cosmo not connected")

	@script(description="Six-key entry on or off (F2), with the new state announced", category=CATEGORY, gesture="kb:f2")
	def script_f2Press(self, gesture):
		ed = self._editor(speak=False)
		gesture.send()
		if not ed:
			return
		wx.CallLater(150, self._sayAfterF2, ed.windowHandle)

	def _sayAfterF2(self, hwnd):
		status = Status(DocWindows(hwnd).statusText)
		say("6 key on" if status.sixKey else "6 key off")

	@script(description="Codes on or off (Alt+F3), with the new view announced", category=CATEGORY, gesture="kb:alt+f3")
	def script_altF3Press(self, gesture):
		ed = self._editor()
		if not ed:
			return
		status = Status(DocWindows(ed.windowHandle).statusText)
		say("formatted view" if status.coded else "coded view")
		gesture.send()

	@script(description="Translated line on or off (Control+F8), with the new state announced", category=CATEGORY,
		gesture="kb:control+f8")
	def script_controlF8Press(self, gesture):
		ed = self._editor()
		if not ed:
			return
		gesture.send()
		wx.CallLater(150, self._sayAfterControlF8, ed.windowHandle)

	def _sayAfterControlF8(self, hwnd):
		showing = DocWindows(hwnd).transShowing
		if showing == 1:
			say("translated line on")
		elif showing == 0:
			say("translated line off")
		else:
			say("translation not available")

	@script(description="Highlighting on or off (Control+H), with the new state announced", category=CATEGORY,
		gesture="kb:control+h")
	def script_highlight(self, gesture):
		ed = self._editor(speak=False)
		gesture.send()
		if not ed:
			return
		wx.CallLater(150, self._sayAfterControlH, ed.windowHandle)

	def _sayAfterControlH(self, hwnd):
		status = Status(DocWindows(hwnd).statusText)
		say("highlighting on" if status.highlight else "highlighting off")

	@script(description="Change Case (Shift+F3), with the changed text spoken", category=CATEGORY, gesture="kb:shift+f3")
	def script_changeCase(self, gesture):
		ed = self._editor(speak=False)
		gesture.send()
		if not ed:
			return
		wx.CallLater(200, self._sayAfterChangeCase, ed)

	def _sayAfterChangeCase(self, ed):
		try:
			sel = ed.makeTextInfo(textInfos.POSITION_SELECTION).text
		except Exception:
			sel = ""
		if sel.strip():
			speech.speakSpelling(sel) if len(sel) < 3 else say(sel)
		else:
			try:
				w = ed.makeTextInfo(textInfos.POSITION_CARET)
				w.expand(textInfos.UNIT_WORD)
				speech.speakSpelling(w.text.strip())
			except Exception:
				pass

	def _tableMove(self, gesture, speakLine):
		ed = self._editor(speak=False)
		gesture.send()
		if not ed:
			return
		wx.CallLater(150, self._sayAfterTableMove, ed, speakLine)

	def _sayAfterTableMove(self, ed, speakLine):
		docs = DocWindows(ed.windowHandle)
		status = Status(docs.statusText)
		self.announceMoves(status, None)
		if status.inTable:
			self._speakTableEntry(ed, docs, status)
		elif speakLine and not docs.isBraille:
			say(ed._lineText() or "blank")
		elif speakLine and setting("brailleLineSpeakingLevel"):
			say(ed._brailleLine(docs) or "blank")

	def _speakTableEntry(self, ed, docs, status):
		line, cells = ed._lineText(), docs.isBraille
		# A braille document's entry is read from the translated line when that is shown, as print.
		if cells and not status.coded and docs.transShowing == 1 and docs.transText.strip():
			line, cells = docs.transText, False
		entry = table_entry(line, status, cells)
		say((cellsOf(entry) if cells else entry) or "blank")

	@script(description="Moves down one row in a table and speaks the entry", category=CATEGORY, gesture="kb:alt+downArrow")
	def script_nextRowEntry(self, gesture):
		self._tableMove(gesture, True)

	@script(description="Moves up one row in a table and speaks the entry", category=CATEGORY, gesture="kb:alt+upArrow")
	def script_priorRowEntry(self, gesture):
		self._tableMove(gesture, True)

	@script(description="Moves right one column in a table and speaks the entry", category=CATEGORY,
		gesture="kb:alt+rightArrow")
	def script_nextColumnEntry(self, gesture):
		self._tableMove(gesture, False)

	@script(description="Moves left one column in a table and speaks the entry", category=CATEGORY,
		gesture="kb:alt+leftArrow")
	def script_priorColumnEntry(self, gesture):
		self._tableMove(gesture, False)

	@script(description="Speaks the current table entry", category=CATEGORY, gesture="kb:NVDA+alt+upArrow")
	def script_sayTableEntry(self, gesture):
		ed = self._editor()
		if not ed:
			return
		docs = DocWindows(ed.windowHandle)
		status = Status(docs.statusText)
		if status.inTable:
			self._speakTableEntry(ed, docs, status)

	@script(description="Shows the BrailleCraft key help", category=CATEGORY, gesture="kb:NVDA+h")
	def script_hotKeyHelp(self, gesture):
		ui.browseableMessage(HELP, "BrailleCraft keys")

	@script(description="Shows the BrailleCraft troubleshooting notes", category=CATEGORY, gesture="kb:NVDA+shift+h")
	def script_trouble(self, gesture):
		ui.browseableMessage(TROUBLE, "BrailleCraft and NVDA")


HELP = """To hear the translated line press Alt+7.
To read a braille document from the caret on, press NVDA+DownArrow (NVDA+A on a laptop keyboard); each line is read as the translated line.
To hear the current style press Alt+8; press it twice quickly for the current row and column numbers in a table.
To hear the current location press Alt+9.
To hear the current document name and status line press Alt+0.
To toggle use of the translated line for up and down in braille, press Alt+U or use the BrailleCraft page of NVDA's settings.
To toggle reading of braille characters as English braille signs, use the BrailleCraft page of NVDA's settings.
To toggle style change and line skip announcements, press Alt+I or use the BrailleCraft settings.
To toggle reading lines by word in the print coded view, use the BrailleCraft settings.
To toggle the keyboard echo for entry in a braille document press Alt+P or use the BrailleCraft settings; some choices read the completed braille word when you press space.
To toggle the reading of the just-completed braille word when you press space, press Alt+W.
To move the review cursor to the translated line and back, press Alt+Semicolon.
To hear the current line position press Alt+Comma; twice quickly for the number of characters to the end of the line.
To hear the number of characters on the line press Alt+Period; twice quickly for the number of left spaces.
To hear the last word on the line press Alt+End.
To move in a table and hear the entry press Alt with an arrow key, or Tab and Shift+Tab for the next entry and the one before; to hear the current entry press NVDA+Alt+UpArrow.
To move to the translated line press F7; F7 there goes back to the document.
To hear whether a braille keyboard is connected press Alt+C.
F2 (six-key entry), Alt+F3 (codes), Control+F8 (translated line) and Control+H (highlighting) announce their new state.
In the Spell Check dialog the unknown word is spoken and spelled; press Alt+Shift+L to hear it again.
"""

TROUBLE = """You are using the BrailleCraft add-on for NVDA dated October 17, 2026.
1. NVDA reads the editing area through UI Automation. In BrailleCraft's Global menu, Internationalization, the item Support UI Automation must be on (it is on unless it was turned off).
2. If Global, Internationalization has Prefer Unicode Braille Patterns on, the braille document's text reaches NVDA as Unicode braille patterns; the add-on speaks those as cell names too.
3. The reading keys work in a document window; elsewhere they say "not in document window", and Alt with a letter is the key of the dialog or menu you are in.
4. If you get wrong characters when entering braille from your braille display keyboard, press F2 to turn off six-key entry.
"""


# --- the settings page ---

class SettingsPanel(_SettingsPanel):
	title = "BrailleCraft"

	def makeSettings(self, sizer):
		helper = guiHelper.BoxSizerHelper(self, sizer=sizer)
		self.level = helper.addLabeledControl("Braille line speaking level (up and down in a braille document):",
			wx.Choice, choices=["Silent", "Braille characters", "Translated line"])
		self.level.SetSelection(setting("brailleLineSpeakingLevel"))
		self.echo = helper.addLabeledControl("Echo for entry in a braille document:", wx.Choice,
			choices=["Same as NVDA typing echo", "Silent", "Characters", "Words", "Characters and words"])
		self.echo.SetSelection(setting("brailleDocInputEcho"))
		self.signs = helper.addItem(wx.CheckBox(self, label="Speak braille characters as braille signs"))
		self.signs.SetValue(setting("speakBrailleCharsAsLocalBrailleSigns"))
		self.styles = helper.addItem(wx.CheckBox(self, label="Announce style changes"))
		self.styles.SetValue(setting("announceStyleChanges"))
		self.skips = helper.addItem(wx.CheckBox(self, label="Announce forced line skips"))
		self.skips.SetValue(setting("announceForcedLineSkips"))
		self.status = helper.addItem(wx.CheckBox(self, label="Show requested status info on the braille display"))
		self.status.SetValue(setting("showRequestedStatusInfoOnBrailleDisplay"))
		self.byWord = helper.addItem(wx.CheckBox(self, label="Speak print lines by word in the coded view"))
		self.byWord.SetValue(setting("speakPrintLinesByWord"))
		self.unicode = helper.addItem(wx.CheckBox(self, label="Use the status line for Unicode values"))
		self.unicode.SetValue(setting("useStatusLineForUnicodeValues"))

	def onSave(self):
		setSetting("brailleLineSpeakingLevel", self.level.GetSelection())
		setSetting("brailleDocInputEcho", self.echo.GetSelection())
		setSetting("speakBrailleCharsAsLocalBrailleSigns", self.signs.GetValue())
		setSetting("announceStyleChanges", self.styles.GetValue())
		setSetting("announceForcedLineSkips", self.skips.GetValue())
		setSetting("showRequestedStatusInfoOnBrailleDisplay", self.status.GetValue())
		setSetting("speakPrintLinesByWord", self.byWord.GetValue())
		setSetting("useStatusLineForUnicodeValues", self.unicode.GetValue())
