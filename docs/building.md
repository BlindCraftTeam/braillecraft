# Building BrailleCraft

## What you need

- Rust 1.95 or later, from <https://rustup.rs>.
- CMake and a C++ compiler. wxWidgets is built from source as part of the first build, which takes 10 minutes or more;
  later builds take a minute or two.
- The Python 3.12 runtime the macros use. A script gets the right one (below). A Python installed on the computer is
  never used, and the desktop program does not build without the runtime.

And for each system:

- **Linux** (Debian and Ubuntu names):

  ```bash
  sudo apt-get install build-essential cmake libwebkit2gtk-4.1-dev libgtk-3-dev libgl1-mesa-dev libglu1-mesa-dev libfontconfig-dev libxtst-dev
  ```

- **Windows**: Visual Studio Build Tools with "Desktop development with C++", and Git Bash for the scripts.
- **macOS**: the Xcode command line tools (`xcode-select --install`) and CMake.

`.github/workflows/build.yml` builds and tests all three systems on every push. When this page and that file differ,
the file is right.

## Only want to use it on Linux?

`packaging/linux/install.sh` builds BrailleCraft from the folder it is in and installs it for you alone, with no
administrator. It names what is missing before it starts. Run it again to update, or with `--uninstall` to remove it.

## The desktop program

The Python runtime once, in a folder outside the source:

```bash
packaging/python-runtime.sh "$HOME/braillecraft-python"
```

The next line is needed in every new terminal:

```bash
export PYO3_CONFIG_FILE="$HOME/braillecraft-python/pyo3.txt"
```

On Windows, also put `braillecraft-python\python` on `PATH`, where the program and the tests find `python312.dll`.

Then:

```bash
cargo build --release -p bc-desktop
```

The program is `target/release/braillecraft-desktop`. Run from there, it finds the tables, templates, embossers and
help in the source folder, so a change to one of those needs no build.

For reading scanned pages it also needs the text recognition models:

```bash
packaging/ocr-models.sh target/ocr-models
```

## The tests

```bash
cargo test --workspace
```

They take a few minutes; the longest compile every translation table and lay out a book of 1,500 pages. While working
on one part, `cargo test -p bc-core NAME` runs only the tests with that name in theirs.

Some files are written by scripts, and the build on GitHub stops when they are out of date. Run these before a commit:

| After changing | Run |
|---|---|
| a help page | `python3 tools/help/build_help.py` |
| a menu or a dialog | `python3 tools/web/make_web_tables.py` |
| `Cargo.lock` or `NOTICE` | `python3 tools/licenses/make_licenses.py` |

## The command line program

```bash
cargo build --release -p bc-cli
```

It needs neither wxWidgets nor Python.

## Installers

`packaging/assemble.sh` puts the built programs and everything they need in one folder that runs as it is. The scripts
in `packaging/linux`, `packaging/windows` (NSIS 3) and `packaging/macos` make the installers from that folder. The
steps for each system are in `.github/workflows/build.yml`.

## The web build

See [Hosting the web version](self-hosting.md).

## Where things are

The README's Layout section says what each folder holds. The core library, `crates/bc-core`, has everything that needs
no window, and the desktop program and the web page both use it. A change to how braille comes out belongs there, with
a test beside it.
