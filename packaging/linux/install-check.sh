#!/bin/bash
# Checks BrailleCraft as a Linux package installed it (the .deb, .rpm or Arch package), as the Build workflow's install
# jobs run it in a fresh container of that system after its package tool installed the package with what it depends
# on: the layout the packages share (stage-tree.sh), the command-line program's MCP server translating a line, and the
# program started on an X server of its own (Xvfb) writing a line of text as formatted braille (BRF), with no message
# about its fonts.
#
# Usage: packaging/linux/install-check.sh   (as root, with Xvfb installed)
set -euo pipefail
test -x /usr/bin/braillecraft
test -x /usr/bin/braillecraft-cli
test -f /usr/share/applications/braillecraft.desktop
test -f /usr/share/mime/packages/braillecraft.xml
grep -q -- "-print %F" /usr/share/kio/servicemenus/braillecraft-print-document.desktop
grep -q -- "-simulate %F" /usr/share/kio/servicemenus/braillecraft-braille-document.desktop
test -f "/opt/braillecraft/samples/Getting started.dxp"
for kind in docx epub html brl md; do test -f "/opt/braillecraft/manual/BrailleCraft User Manual.$kind"; done
test -d /opt/braillecraft/manual/images
test -f /opt/braillecraft/help/licenses.htm
test "$(stat -c %a /var/lib/braillecraft/Templates)" = 1777
fonts=$(ls /opt/braillecraft/fonts/*.ttf | wc -l)
test "$fonts" -gt 0
test "$(ls /usr/share/fonts/truetype/braillecraft/*.ttf | wc -l)" = "$fonts"

braillecraft-cli --version
work=$(mktemp -d)
cd "$work"
printf '%s\n%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"translate","arguments":{"text":"Hello world"}}}' \
  | timeout 60 braillecraft-cli mcp > mcp.txt
grep -q '"serverInfo"' mcp.txt
grep -q ',hello _w' mcp.txt

Xvfb :99 -screen 0 1280x900x24 > /dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2> /dev/null || true; rm -rf "$work"' EXIT
sleep 2
printf 'BrailleCraft start check.\n' > check.txt
# No session bus: wxWidgets' settings module then gives up on the desktop portal at once (see the layout check).
DISPLAY=:99 DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent/bus timeout 120 braillecraft /brf:check.brf check.txt 2> err.txt || true
cat err.txt
if grep -i '^BrailleCraft:.*font' err.txt; then
  echo "font message from the program"
  exit 1
fi
test -s check.brf || { echo "no BRF written"; exit 1; }
cat check.brf
echo "install check passed"
