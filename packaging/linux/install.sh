#!/bin/bash
# Builds BrailleCraft from this source folder and installs it for you alone, with no administrator: the program
# folder (as the packages put in /opt/braillecraft) in ~/.local/share/braillecraft, the braillecraft and
# braillecraft-cli commands in ~/.local/bin, the menu entry with Print and Emboss, the .dxp and .dxb document types
# with their icons, and the braille fonts for your programs. Run it again after getting a newer source to update;
# templates shared with "Share with Others" stay. Help, Check for Updates says the same when a new version is out
# (source-install, beside the program).
#
# Needs Rust (cargo), CMake, a C++ compiler, curl, Python 3 (for two build steps only; the program carries its own
# Python, fetched by ../python-runtime.sh), pkg-config and the GTK 3, WebKitGTK 4.1, OpenGL, fontconfig and XTest
# development files (docs/building.md). The first build compiles wxWidgets and takes a while.
#
# Usage: packaging/linux/install.sh               build and install (or update)
#        packaging/linux/install.sh --uninstall   remove it again; your settings (~/.config/BrailleCraft) stay
set -euo pipefail
src=$(cd "$(dirname "$0")/../.." && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
cache=${XDG_CACHE_HOME:-$HOME/.cache}/braillecraft-source
bin=$HOME/.local/bin
program=$data/braillecraft
apps=$data/applications
mime=$data/mime
menus=$data/kio/servicemenus
hicolor=$data/icons/hicolor
fonts=$data/fonts/braillecraft
sizes="16 24 32 48 64 128 256 512"

refresh() {
  if command -v update-mime-database > /dev/null; then update-mime-database "$mime" > /dev/null 2>&1 || true; fi
  if command -v update-desktop-database > /dev/null; then update-desktop-database "$apps" > /dev/null 2>&1 || true; fi
  touch "$hicolor"
  if command -v gtk-update-icon-cache > /dev/null; then gtk-update-icon-cache -q -t "$hicolor" > /dev/null 2>&1 || true; fi
  if command -v fc-cache > /dev/null; then fc-cache -f "$data/fonts" > /dev/null 2>&1 || true; fi
  # KDE: its list of applications, so the menu shows the entry and its icon now.
  if command -v kbuildsycoca6 > /dev/null; then kbuildsycoca6 > /dev/null 2>&1 || true; fi
}

# A folder this script made, or what its uninstall left (the shared templates alone), or none: anything else in its
# place is never replaced or removed.
ours() {
  [ ! -e "$program" ] || [ -f "$program/source-install" ] ||
    { [ "$(ls -A "$program")" = templates ] && [ "$(ls -A "$program/templates")" = Shared ]; }
}

if [ "${1:-}" = --uninstall ]; then
  if ! ours; then
    echo "$program was not made by this script; nothing removed." >&2
    exit 1
  fi
  for link in "$bin/braillecraft" "$bin/braillecraft-cli"; do
    case "$(readlink "$link" 2> /dev/null)" in "$program"/*) rm "$link" ;; esac
  done
  rm -f "$apps/braillecraft.desktop" "$mime/packages/braillecraft.xml" "$menus/braillecraft-print-document.desktop" \
    "$menus/braillecraft-braille-document.desktop"
  rm -rf "$fonts"
  for size in $sizes; do
    rm -f "$hicolor/${size}x$size/apps/braillecraft.png" "$hicolor/${size}x$size/mimetypes/application-x-braillecraft-print.png" \
      "$hicolor/${size}x$size/mimetypes/application-x-braillecraft-braille.png"
  done
  if [ -n "$(ls -A "$program/templates/Shared" 2> /dev/null)" ]; then
    # The templates shared with "Share with Others" are yours: they stay, alone in the folder.
    find "$program" -mindepth 1 -maxdepth 1 ! -name templates -exec rm -rf {} +
    find "$program/templates" -mindepth 1 -maxdepth 1 ! -name Shared -exec rm -rf {} +
    echo "Your shared templates were kept in $program/templates/Shared."
  else
    rm -rf "$program"
  fi
  rm -rf "$cache"
  refresh
  echo "BrailleCraft removed. Your settings in ${XDG_CONFIG_HOME:-$HOME/.config}/BrailleCraft stay."
  exit 0
fi

if [ "$(uname -s)" != Linux ]; then
  echo "This script installs on Linux. On Windows and macOS, use the installers (README, Downloads)." >&2
  exit 1
fi
if ! ours; then
  echo "$program is not a folder this script made; move it away first." >&2
  exit 1
fi

missing=
for tool in cargo cmake c++ curl python3 pkg-config; do
  command -v "$tool" > /dev/null || missing="$missing $tool"
done
if command -v pkg-config > /dev/null; then
  for lib in gtk+-3.0 webkit2gtk-4.1 gl fontconfig xtst; do
    pkg-config --exists "$lib" || missing="$missing $lib(development files)"
  done
fi
if [ -n "$missing" ]; then
  echo "Needed to build BrailleCraft and not found:$missing" >&2
  echo "Install them with your system's package tool (docs/building.md), then run this again." >&2
  exit 1
fi

echo "Getting the Python runtime BrailleCraft carries..."
bash "$src/packaging/python-runtime.sh" "$cache"
echo "Building BrailleCraft (the first build compiles wxWidgets and takes a while)..."
cd "$src"
PYO3_CONFIG_FILE=$cache/pyo3.txt cargo build --release --quiet -p bc-desktop -p bc-cli
bash packaging/assemble.sh "$cache/program" "$cache/python" > /dev/null
echo "$src" > "$cache/program/source-install"

# The new program folder in place of the old one, keeping the templates shared with "Share with Others".
mkdir -p "$data"
rm -rf "$cache/program/templates/Shared"
if [ -d "$program/templates/Shared" ]; then mv "$program/templates/Shared" "$cache/program/templates/Shared"; fi
rm -rf "$program"
mv "$cache/program" "$program"

mkdir -p "$bin" "$apps" "$mime/packages" "$menus" "$fonts"
ln -sfn "$program/braillecraft-desktop" "$bin/braillecraft"
ln -sfn "$program/braillecraft-cli" "$bin/braillecraft-cli"
# The full path, so the menu entry works when ~/.local/bin is not on the desktop's PATH.
sed "s|^Exec=braillecraft |Exec=\"$bin/braillecraft\" |" "$src/packaging/linux/braillecraft.desktop" > "$apps/braillecraft.desktop"
# KDE's file manager takes a user's own menu files only when they are marked as programs.
for kind in print braille; do
  sed "s|^Exec=braillecraft |Exec=\"$bin/braillecraft\" |" "$src/packaging/linux/braillecraft-$kind-document.desktop" \
    > "$menus/braillecraft-$kind-document.desktop"
  chmod 755 "$menus/braillecraft-$kind-document.desktop"
done
install -m 644 "$src/packaging/linux/braillecraft-mime.xml" "$mime/packages/braillecraft.xml"
install -m 644 "$program"/fonts/*.ttf "$fonts/"
for size in $sizes; do
  d=$hicolor/${size}x$size
  mkdir -p "$d/apps" "$d/mimetypes"
  install -m 644 "$src/packaging/icons/png/braillecraft-$size.png" "$d/apps/braillecraft.png"
  install -m 644 "$src/packaging/icons/png/print-document-$size.png" "$d/mimetypes/application-x-braillecraft-print.png"
  install -m 644 "$src/packaging/icons/png/braille-document-$size.png" "$d/mimetypes/application-x-braillecraft-braille.png"
done
refresh

# The installed program translating a line through its own tables (its MCP server), as the Build workflow checks.
answer=$(printf '%s\n%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"translate","arguments":{"text":"Hello world"}}}' \
  | timeout 60 "$bin/braillecraft-cli" mcp)
if ! grep -q ',hello _w' <<< "$answer"; then
  echo "The installed program did not translate its check line:" >&2
  echo "$answer" >&2
  exit 1
fi

echo "Installed $("$bin/braillecraft-cli" --version) in $program."
echo "Start it from your application menu (BrailleCraft), open a .dxp or .dxb file with it, or run: braillecraft"
case ":$PATH:" in *":$bin:"*) ;; *) echo "$bin is not on your PATH; the menu entry works without it." ;; esac
echo "The Orca script: sh $program/orca/install.sh"
echo "Remove it again with: $src/packaging/linux/install.sh --uninstall"
