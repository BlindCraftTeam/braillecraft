#!/bin/bash
# Builds the Arch Linux package (.pkg.tar.zst) of the native program from its folder (the CI's dist/BrailleCraft), laid
# out as the .deb and .rpm are (stage-tree.sh), plan line B53. Run on Arch Linux as a user other than root, as makepkg
# asks: the Build workflow's arch job runs it in the archlinux:base-devel container.
#
# The dependencies are the Arch packages of the shared libraries the program links against (as dpkg-shlibdeps finds
# them for the .deb); its Python library is its own (python/lib). Arch's own pacman hooks bring the mime, desktop and
# font caches up to date, so the package needs no install script.
#
# Usage: packaging/linux/build-arch.sh <program folder> <version> <output folder>   (from the repository root)
set -euo pipefail
dist=$(realpath "$1")
# A pre-release such as 0.3.0-rc1: Arch versions take no hyphen.
version=${2//-/_}
out=$(realpath -m "$3")
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"
work=$(mktemp -d)
cat > "$work/PKGBUILD" <<EOF
pkgname=braillecraft
pkgver=$version
pkgrel=1
pkgdesc="Braille translation, formatting and embossing"
arch=('x86_64')
url="https://github.com/BlindCraftTeam/braillecraft"
license=('MIT OR Apache-2.0')
depends=('glibc' 'gcc-libs' 'zlib' 'expat' 'libpng' 'fontconfig' 'glib2' 'cairo' 'pango' 'gdk-pixbuf2' 'at-spi2-core'
         'gtk3' 'webkit2gtk-4.1' 'gspell' 'libnotify' 'sdl2' 'libglvnd' 'libx11' 'libsm' 'libxtst' 'libxkbcommon'
         'wayland')
options=('!strip' '!debug')

package() {
  bash "$here/stage-tree.sh" "$dist" "\$pkgdir"
}
EOF
# --nodeps: the dependencies are what the package needs where it is installed, not here.
(cd "$work" && makepkg --nodeps --noconfirm --force)
cp "$work"/*.pkg.tar.zst "$out/"
rm -rf "$work"
ls -la "$out"/*.pkg.tar.zst
