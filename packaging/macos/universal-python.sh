#!/bin/bash
# Makes one universal (Apple Silicon and Intel) Python runtime folder from the two python-build-standalone runtimes of
# the same release, for the universal disk image (plan line B53): every Mach-O file (the shared library, the
# extension modules, the program) is joined with its Intel counterpart by lipo; every other file is taken from the
# Apple Silicon runtime. They are the same Python files; the build settings sysconfig keeps
# (_sysconfigdata__darwin_darwin.py) name arm64, which only matters for building C extensions, never done here.
# Runs on macOS (lipo).
#
# Usage: packaging/macos/universal-python.sh <arm64 python folder> <x86_64 python folder> <output folder>
set -euo pipefail
arm=$(cd "$1" && pwd)
x86=$(cd "$2" && pwd)
out=$3
rm -rf "$out"
cp -R "$arm" "$out"
joined=0
while IFS= read -r -d '' f; do
  rel=${f#"$arm"/}
  if lipo -info "$f" > /dev/null 2>&1; then
    if [ ! -f "$x86/$rel" ]; then
      echo "$rel: no Intel counterpart" >&2
      exit 1
    fi
    lipo -create "$f" "$x86/$rel" -output "$out/$rel"
    joined=$((joined + 1))
  fi
done < <(find "$arm" -type f -print0)
lipo -archs "$out/lib/libpython3.12.dylib"
echo "$joined files made universal"
