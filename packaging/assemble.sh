#!/bin/bash
# Lays out the native desktop program as one folder that runs as it is (the installers' and packages' input): the
# programs from target/release, beside them the braille fonts, the translation tables, the document templates, the
# embosser models, the sample documents, the user manual, the help, the JAWS scripts, the Word add-in, the NVDA add-on, the Orca
# script, the text recognition models, the licences and the macros' Python runtime (less what an embedded interpreter
# has no use for). Run from the repository root after `cargo build --release -p bc-desktop -p bc-cli`. Used by the Build workflow and by
# linux/install.sh.
#
# Usage: packaging/assemble.sh <output folder> <python runtime folder>
set -euo pipefail
out=$1
python=$2
exe=
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; esac
rm -rf "$out"
mkdir -p "$out"
cp "target/release/braillecraft-desktop$exe" "target/release/braillecraft-cli$exe" "$out/"
cp -r ui/fonts "$out/fonts"
cp -r tables "$out/tables"
cp -r templates "$out/templates"
cp -r embossers "$out/embossers"
# The sample documents (samples/, written by tools/samples/make_samples.py).
cp -r samples "$out/samples"
# The user manual in its five formats, with the pictures and fonts of the web page (manual/, without its chapters).
mkdir -p "$out/manual"
cp -r manual/BrailleCraft* manual/images manual/fonts "$out/manual/"
# The help (help/: pages, contents, index, search list), which the help viewer reads beside the program.
cp -r help "$out/help"
cp -r scripts/jaws "$out/jaws"
# The Word add-in (packaging/word), built from its macro source; offered for Word at start-up (Windows, macOS).
python3 packaging/word/make_dotm.py "$out/word"
# The NVDA add-on (scripts/nvda) packed as one .nvda-addon file, its Python compiled on the way.
python3 tools/nvda/make_addon.py "$out/nvda"
# The Orca script with its installer and notes (scripts/orca).
cp -r scripts/orca "$out/orca"
# The text recognition models the PDF import reads scanned pages with (plan line D10), fetched and checked by
# ocr-models.sh into target/ocr-models, with their attribution and licence.
bash packaging/ocr-models.sh target/ocr-models
mkdir -p "$out/models"
cp target/ocr-models/text-detection.onnx target/ocr-models/text-recognition.onnx packaging/models/README.txt \
  packaging/models/LICENSE-CC-BY-SA-4.0.txt "$out/models/"
cp LICENSE-MIT LICENSE-APACHE NOTICE "$out/"

# The macros' Python runtime (python/, with its licence), less the headers and link libraries, the programs, the
# tests, IDLE, Tk and pip. Windows: its DLL beside the program as well, where the program finds it when it starts.
cp -R "$python" "$out/python"
(
  cd "$out/python"
  rm -f .release
  for d in include libs bin share tcl Scripts python.exe pythonw.exe DLLs/tcl86t.dll DLLs/tk86t.dll DLLs/_tkinter.pyd \
    lib/pkgconfig lib/tcl9 lib/tcl9.0 lib/tk9.0 lib/itcl4.3.8 lib/thread3.0.6 lib/libtcl9.0.so lib/libtcl9tk9.0.so \
    {Lib,lib/python3.12}/{test,idlelib,tkinter,turtledemo,ensurepip,site-packages/pip} Lib/__pycache__; do
    if [ -e "$d" ]; then rm -r "$d"; fi
  done
  for d in lib/libtcl* lib/libtk* lib/tcl* lib/tk* lib/itcl* lib/thread* lib/python3.12/site-packages/pip-* Lib/site-packages/pip-*; do
    if [ -e "$d" ]; then rm -r "$d"; fi
  done
)
if [ -n "$exe" ]; then cp "$out"/python/python3*.dll "$out/"; fi
du -sh "$out/python"
