#!/bin/bash
# Gets the CPython 3.12 runtime the desktop program carries for its macros (crates/bc-desktop/src/macros.rs):
# python-build-standalone (PSF licence), pinned here by release and checksum for each system, unpacked into
# <folder>/python, with <folder>/pyo3.txt beside it for PYO3_CONFIG_FILE (docs/building.md). A Python installed on the
# computer is never used. On macOS the Apple Silicon and Intel runtimes are joined into one universal runtime
# (macos/universal-python.sh). A folder that already holds this release is left as it is.
# Used by the Build workflow and by linux/install.sh.
#
# Usage: packaging/python-runtime.sh <folder>
set -euo pipefail
tag=20261013
version=3.12.15
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
cd "$1"
case "$(uname -s)" in
  Linux) system=linux triple=x86_64-unknown-linux-gnu sum=178d3d83b6e8e99285a65d3fce9c16b87952cc5efdb4d1a0e3ff3be18ff0fc9c ;;
  MINGW* | MSYS* | CYGWIN*) system=windows triple=x86_64-pc-windows-msvc sum=7a2aef48e5ee569e310b29b32681debbc5d888e92790d85331a47736c6b06aad ;;
  Darwin) system=macos triple=aarch64-apple-darwin sum=9866e11cf2ae9caa1e671383786f248859a52dd8bfb702fb4c0dc2c65f1d36de ;;
  *) echo "No pinned Python runtime for $(uname -s)." >&2; exit 1 ;;
esac
release="$version+$tag"

get() {
  local f=cpython-$release-$1-install_only_stripped.tar.gz
  curl -fsSL -o "$f" "https://github.com/astral-sh/python-build-standalone/releases/download/$tag/${f/+/%2B}"
  # sha256sum where the shell has it (Linux, Windows Git Bash), else shasum (macOS).
  if command -v sha256sum > /dev/null; then echo "$2  $f" | sha256sum -c - > /dev/null; else echo "$2  $f" | shasum -a 256 -c - > /dev/null; fi
  echo "$f"
}

if [ "$(cat python/.release 2> /dev/null)" != "$release" ]; then
  rm -rf python python-arm64 intel
  f=$(get "$triple" "$sum")
  tar xzf "$f"
  rm "$f"
  if [ "$system" = macos ]; then
    x86=$(get x86_64-apple-darwin d09998f85752b646873a8a6bc7eea442a0d251b1c8d2413aa8ea06ef131c3335)
    mv python python-arm64
    mkdir intel
    tar xzf "$x86" -C intel
    rm "$x86"
    bash "$here/macos/universal-python.sh" python-arm64 intel/python python
    rm -rf python-arm64 intel
  fi
  echo "$release" > python/.release
fi

home=$PWD/python
if [ "$system" = windows ]; then
  home=$(cygpath -m "$home")
  lib="lib_name=python312
lib_dir=$home/libs
executable=$home/python.exe"
else
  lib="lib_name=python3.12
lib_dir=$home/lib
executable=$home/bin/python3"
fi
printf 'implementation=CPython\nversion=3.12\nshared=true\nabi3=false\n%s\npointer_width=64\nbuild_flags=\nsuppress_build_script_link_lines=false\n' "$lib" > pyo3.txt
echo "Python $release in $home"
