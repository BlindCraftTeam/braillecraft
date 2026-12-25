#!/usr/bin/env python3
"""Writes files.nsh, the lists the BrailleCraft installer (packaging/windows/braillecraft.nsi) installs and removes,
from the program folder the build makes (dist/BrailleCraft):

- BC_PROGRAM_FILES: every file of the program folder except the JAWS scripts and the NVDA add-on, folder by folder;
- BC_JAWS_FILES and BC_NVDA_FILES: the jaws and nvda folders, the installer's optional parts;
- BC_FONT_FILES: each braille font (fonts/*.ttf) put where the install's scope puts fonts and registered under the
  font's full name, as Windows registers a TrueType font: for everyone, the Windows Fonts folder and HKLM; for the
  installing user only, %LOCALAPPDATA%\\Microsoft\\Windows\\Fonts and HKCU (no administrator needed);
- BC_REMOVE_FILES and BC_REMOVE_FONTS: the same files taken away again, and the folders left empty, deepest first,
  so the uninstaller removes what was installed and nothing else.

Usage: python3 packaging/windows/nsis_lists.py <program folder> > files.nsh
"""

import os
import struct
import sys


FONTS_USER = "$LOCALAPPDATA\\Microsoft\\Windows\\Fonts"


def full_name(path):
    """The font's full name (name ID 4) from its name table, the Windows (platform 3) record first."""
    with open(path, "rb") as f:
        data = f.read()
    (count,) = struct.unpack_from(">H", data, 4)
    table = None
    for i in range(count):
        tag, _, offset, _ = struct.unpack_from(">4sIII", data, 12 + 16 * i)
        if tag == b"name":
            table = offset
    if table is None:
        sys.exit(f"{path}: no name table")
    _, records, strings = struct.unpack_from(">HHH", data, table)
    found = {}
    for i in range(records):
        platform, _, _, name_id, length, offset = struct.unpack_from(">HHHHHH", data, table + 6 + 12 * i)
        if name_id == 4 and platform in (1, 3):
            raw = data[table + strings + offset : table + strings + offset + length]
            found[platform] = raw.decode("utf-16-be" if platform == 3 else "mac-roman")
    name = found.get(3) or found.get(1)
    if not name:
        sys.exit(f"{path}: no full name")
    return name


def win(path):
    return path.replace("/", "\\")


def nsis(text):
    """A string for an NSIS double-quoted argument: $ doubled, quotes escaped."""
    return text.replace("$", "$$").replace('"', '$\\"')


def walk(root, rel):
    """(folder relative to the program folder, [file names]) for `rel` and every folder under it, in order."""
    out = []
    for here, dirs, files in os.walk(os.path.join(root, rel) if rel else root):
        dirs.sort()
        r = os.path.relpath(here, root)
        r = "" if r == "." else r
        if not rel and r.split(os.sep)[0] in ("jaws", "nvda"):
            continue
        out.append((r, sorted(files)))
    return out


def install_macro(name, root, groups):
    lines = [f"!macro {name}"]
    for rel, files in groups:
        if not files:
            continue
        lines.append(f'  SetOutPath "$INSTDIR{nsis(chr(92) + win(rel)) if rel else ""}"')
        for f in files:
            lines.append(f'  File "{nsis(win(os.path.join(os.path.abspath(root), rel, f)))}"')
    lines.append('  SetOutPath "$INSTDIR"')
    lines.append("!macroend")
    return lines


def main():
    root = sys.argv[1]
    program = walk(root, "")
    jaws = walk(root, "jaws") if os.path.isdir(os.path.join(root, "jaws")) else []
    nvda = walk(root, "nvda") if os.path.isdir(os.path.join(root, "nvda")) else []
    out = ["; Written by packaging/windows/nsis_lists.py from the program folder; not kept in the repository.", ""]
    out += install_macro("BC_PROGRAM_FILES", root, program) + [""]
    out += install_macro("BC_JAWS_FILES", root, jaws) + [""]
    out += install_macro("BC_NVDA_FILES", root, nvda) + [""]

    fonts_dir = os.path.join(root, "fonts")
    fonts = sorted(f for f in os.listdir(fonts_dir) if f.lower().endswith(".ttf"))
    out.append("!macro BC_FONT_FILES")
    out.append('  SetOverwrite try')
    for f in fonts:
        value = nsis(full_name(os.path.join(fonts_dir, f)) + " (TrueType)")
        source = nsis(win(os.path.join(os.path.abspath(fonts_dir), f)))
        for test, folder, hive, data in (
            ('${If} $MultiUser.InstallMode == "AllUsers"', "$FONTS", "HKLM", f),
            ("${Else}", FONTS_USER, "HKCU", f"{FONTS_USER}\\{f}"),
        ):
            out.append(f"  {test}")
            out.append(f'    SetOutPath "{folder}"')
            out.append("    ClearErrors")
            out.append(f'    File "{source}"')
            # A program that shows the font keeps its file locked: the old file is moved aside and the new one put there.
            out.append("    ${If} ${Errors}")
            out.append(f'      !insertmacro MoveFontAside "{folder}\\{f}"')
            out.append(f'      File "{source}"')
            out.append("    ${EndIf}")
            out.append(f'    WriteRegStr {hive} "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" "{value}" "{data}"')
            out.append(f'    System::Call "gdi32::AddFontResourceW(w \'{folder}\\{f}\')"')
        out.append("  ${EndIf}")
    out.append("  SetOverwrite on")
    out.append('  SetOutPath "$INSTDIR"')
    out.append("!macroend")
    out.append("")
    # Unloaded and unregistered first, then deleted: a font file stays locked for a moment after it is unloaded, so
    # each is deleted with a few tries (un.DeleteFont in braillecraft.nsi) before it is left for the next start of
    # Windows, which only an administrator's uninstall can arrange.
    out.append("!macro BC_REMOVE_FONTS")
    for f in fonts:
        value = nsis(full_name(os.path.join(fonts_dir, f)) + " (TrueType)")
        out.append('  ${If} $MultiUser.InstallMode == "AllUsers"')
        out.append(f'    ReadRegStr $0 HKLM "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" "{value}"')
        out.append(f'    ${{If}} $0 == "{f}"')
        out.append(f'      System::Call "gdi32::RemoveFontResourceW(w \'$FONTS\\{f}\')"')
        out.append(f'      DeleteRegValue HKLM "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" "{value}"')
        out.append("    ${EndIf}")
        out.append("  ${Else}")
        out.append(f'    System::Call "gdi32::RemoveFontResourceW(w \'$LOCALAPPDATA\\Microsoft\\Windows\\Fonts\\{f}\')"')
        out.append(f'    DeleteRegValue HKCU "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" "{value}"')
        out.append("  ${EndIf}")
    out.append("  SendMessage ${HWND_BROADCAST} ${WM_FONTCHANGE} 0 0 /TIMEOUT=5000")
    for f in fonts:
        out.append('  ${If} $MultiUser.InstallMode == "AllUsers"')
        out.append(f'    Push "$FONTS\\{f}"')
        out.append("  ${Else}")
        out.append(f'    Push "$LOCALAPPDATA\\Microsoft\\Windows\\Fonts\\{f}"')
        out.append("  ${EndIf}")
        out.append("  Call un.DeleteFont")
    out.append("!macroend")
    out.append("")

    out.append("!macro BC_REMOVE_FILES")
    folders = set()
    for rel, files in program + jaws + nvda:
        for f in files:
            out.append(f'  Delete "$INSTDIR\\{nsis(win(os.path.join(rel, f)))}"')
        parts = rel.split(os.sep) if rel else []
        for i in range(1, len(parts) + 1):
            folders.add(os.sep.join(parts[:i]))
    for rel in sorted(folders, key=lambda r: (-r.count(os.sep), r), reverse=False):
        out.append(f'  RMDir "$INSTDIR\\{nsis(win(rel))}"')
    out.append("!macroend")
    print("\n".join(out))


if __name__ == "__main__":
    main()
