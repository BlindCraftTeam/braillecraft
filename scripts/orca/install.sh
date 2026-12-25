#!/bin/sh
# Puts the BrailleCraft Orca script where Orca looks for it. Orca 45 to 49.6 and 50.0 search the orca-scripts package
# in the Orca preferences folder (~/.local/share/orca/orca-scripts/braillecraft-desktop) before their own scripts; Orca
# 51 and later load approved user extensions from ~/.local/share/orca/extensions instead, so they get the extension
# package and its approval. Orca 49.7 and 50.1 and later 50 versions load neither: the script is put in place and the message says so. Run it as the user who runs Orca, then restart Orca (Orca+Q, then start it again, or log
# out and in). Usage: sh install.sh   (from the folder that holds braillecraft-desktop and extension)
# or sh /opt/braillecraft/orca/install.sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
version=$(orca --version 2>/dev/null | grep -o -E '[0-9]+(\.[0-9]+)*' | head -1)
major=${version%%.*}
if [ -n "$major" ] && [ "$major" -ge 51 ]; then
  target=$data/orca/extensions/braillecraft
  mkdir -p "$target"
  cp "$here/extension/braillecraft/__init__.py" "$target/"
  rm -rf "$target/__pycache__"
  orca --approve-extension braillecraft || echo "Approve it in Orca: Preferences, User Extensions, BrailleCraft."
  echo "BrailleCraft Orca extension installed in $target and approved. Restart Orca to use it."
else
  target=$data/orca/orca-scripts
  mkdir -p "$target/braillecraft-desktop"
  touch "$target/__init__.py"
  cp "$here/braillecraft-desktop/__init__.py" "$here/braillecraft-desktop/script.py" "$target/braillecraft-desktop/"
  rm -rf "$target/braillecraft-desktop/__pycache__"
  case $version in
    49.[7-9]*|49.[1-9][0-9]*|50.[1-9]*)
      echo "BrailleCraft Orca script installed in $target/braillecraft-desktop."
      echo "Orca $version does not load scripts of other programs. With Orca 51 or later, run this again." ;;
    *) echo "BrailleCraft Orca script installed in $target/braillecraft-desktop. Restart Orca to use it." ;;
  esac
fi
