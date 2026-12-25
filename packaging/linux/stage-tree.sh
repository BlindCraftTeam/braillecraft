#!/bin/bash
# Lays out the native program's files as the Linux packages install them (re/spec/26-installer.md), under <root>: the
# program and its tables, templates, embosser models, fonts and JAWS scripts in /opt/braillecraft (the program finds
# them beside itself); the braillecraft and braillecraft-cli commands; the desktop entry with Print and Emboss actions;
# the .dxp and .dxb document types with their icons, and their Print and Emboss choices in KDE's file manager; the braille fonts for every program; the shared templates folder.
# Used by build-packages.sh (.deb, .rpm) and build-arch.sh (Arch).
#
# Usage: packaging/linux/stage-tree.sh <program folder> <root>
set -euo pipefail
dist=$(realpath "$1")
root=$2
here=$(cd "$(dirname "$0")" && pwd)
icons=$(cd "$here/../icons/png" && pwd)

install -d "$root/opt/braillecraft" "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/mime/packages" \
  "$root/usr/share/kio/servicemenus" \
  "$root/usr/share/fonts/truetype/braillecraft"
cp -r "$dist/." "$root/opt/braillecraft/"
# The shared templates ("Share with Others") every user can write to, sticky as /tmp is; /opt is read-only for users.
install -d -m 1777 "$root/var/lib/braillecraft/Templates"
chmod 755 "$root/opt/braillecraft/braillecraft-desktop" "$root/opt/braillecraft/braillecraft-cli"
ln -s /opt/braillecraft/braillecraft-desktop "$root/usr/bin/braillecraft"
ln -s /opt/braillecraft/braillecraft-cli "$root/usr/bin/braillecraft-cli"
install -m 644 "$here/braillecraft.desktop" "$root/usr/share/applications/braillecraft.desktop"
install -m 644 "$here/braillecraft-print-document.desktop" "$here/braillecraft-braille-document.desktop" \
  "$root/usr/share/kio/servicemenus/"
install -m 644 "$here/braillecraft-mime.xml" "$root/usr/share/mime/packages/braillecraft.xml"
install -m 644 "$dist"/fonts/*.ttf "$root/usr/share/fonts/truetype/braillecraft/"
for size in 16 24 32 48 64 128 256 512; do
  d=$root/usr/share/icons/hicolor/${size}x${size}
  install -d "$d/apps" "$d/mimetypes"
  install -m 644 "$icons/braillecraft-$size.png" "$d/apps/braillecraft.png"
  install -m 644 "$icons/print-document-$size.png" "$d/mimetypes/application-x-braillecraft-print.png"
  install -m 644 "$icons/braille-document-$size.png" "$d/mimetypes/application-x-braillecraft-braille.png"
done

