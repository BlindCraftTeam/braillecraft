#!/usr/bin/env python3
"""Writes the WiX fragment that installs the braille fonts for every program, one component per font file in the
fonts folder, in two component groups of which an installation uses one:

- SystemFonts, installed for everyone (ALLUSERS=1, the double-clicked installer): the Fonts folder of Windows,
  registered as a TrueType font through the installer's Font table.
- UserFonts, installed for the installing user only (ALLUSERS=2 MSIINSTALLPERUSER=1, as BlindCraft Launcher installs
  for "you only", which leaves ALLUSERS empty): %LOCALAPPDATA%\\Microsoft\\Windows\\Fonts, registered under
  HKEY_CURRENT_USER as Windows registers a font installed for one user. That needs no administrator, where the Fonts
  folder of Windows does. Programs started after the installation find these fonts.

Usage: python3 packaging/windows/fonts_fragment.py <program folder>/fonts > fonts.wxs
"""

import os
import struct
import sys
import uuid
from xml.sax.saxutils import quoteattr

USER_FONT_NAMESPACE = uuid.UUID("5B0F2C6E-7A41-4D8E-9C3B-1E6A2F4D8B70")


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


folder = sys.argv[1]
fonts = sorted(f for f in os.listdir(folder) if f.lower().endswith(".ttf"))
print('<?xml version="1.0" encoding="utf-8"?>')
print('<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">')
print("  <Fragment>")
print('    <ComponentGroup Id="SystemFonts" Directory="FontsFolder">')
for i, name in enumerate(fonts):
    source = quoteattr("!(bindpath.dist)\\fonts\\" + name)
    print(f'      <Component Id="SystemFont{i}" Condition="ALLUSERS"><File Id="SystemFont{i}" Source={source} TrueType="yes" KeyPath="yes" /></Component>')
print("    </ComponentGroup>")
print('    <StandardDirectory Id="FontsFolder" />')
print("  </Fragment>")
print("  <Fragment>")
print('    <ComponentGroup Id="UserFonts" Directory="UserFontsFolder">')
for i, name in enumerate(fonts):
    source = quoteattr("!(bindpath.dist)\\fonts\\" + name)
    value_name = quoteattr(full_name(os.path.join(folder, name)) + " (TrueType)")
    # A file with a registry key path gets no generated component code from WiX, so it is made here from the file
    # name, the same in every build.
    guid = uuid.uuid5(USER_FONT_NAMESPACE, name.lower())
    print(f'      <Component Id="UserFont{i}" Guid="{guid}" Condition="NOT ALLUSERS"><File Id="UserFont{i}" Source={source} />'
          f'<RegistryValue Root="HKCU" Key="Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts" Name={value_name} Type="string" Value="[#UserFont{i}]" KeyPath="yes" /></Component>')
# The folders in the user's profile are taken away on uninstall when they are left empty, as the installer's
# validation (ICE64) asks of every folder there; Microsoft\Windows always holds more.
print('      <Component Id="UserFontsFolders" Condition="NOT ALLUSERS">'
      '<RemoveFolder Id="RemoveUserFontsFolder" Directory="UserFontsFolder" On="uninstall" />'
      '<RemoveFolder Id="RemoveUserWindowsFolder" Directory="UserWindowsFolder" On="uninstall" />'
      '<RemoveFolder Id="RemoveUserMicrosoftFolder" Directory="UserMicrosoftFolder" On="uninstall" />'
      '<RegistryValue Root="HKCU" Key="Software\\BrailleCraft" Name="UserFonts" Type="integer" Value="1" KeyPath="yes" /></Component>')
print("    </ComponentGroup>")
print('    <StandardDirectory Id="LocalAppDataFolder">')
print('      <Directory Id="UserMicrosoftFolder" Name="Microsoft"><Directory Id="UserWindowsFolder" Name="Windows"><Directory Id="UserFontsFolder" Name="Fonts" /></Directory></Directory>')
print("    </StandardDirectory>")
print("  </Fragment>")
print("</Wix>")
