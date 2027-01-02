# Chapter 2. Installing BrailleCraft

BrailleCraft is free. Every version is on its page on GitHub, at <https://github.com/BlindCraftTeam/braillecraft/releases>. Open the newest release, go to the list named Assets, and choose the file for your computer.

Table: Which file to download
| Your computer | File to choose | What it is |
|-----|-------|---------|
| Windows | The file ending in `setup.exe` | An installer |
| Windows, without installing | The Windows file ending in `.zip` | A folder with the program in it |
| Mac | The file ending in `.dmg` | A disk image for Apple Silicon and Intel Macs, macOS 11 or later |
| Debian or Ubuntu | The file ending in `.deb` | A package |
| Fedora and similar | The file ending in `.rpm` | A package |
| Arch Linux | The file ending in `.pkg.tar.zst` | A package |
| Any Linux | The `.flatpak` or the `.AppImage` file | A Flatpak bundle, or one file that runs by itself |
| A web server | The file with `web` in its name | The program for a browser |

## On Windows

<!-- index: installing!on Windows; Windows!installing -->
1. Open the `setup.exe` file you downloaded.
2. Windows SmartScreen may ask before the first start. Choose **More info**, then **Run anyway**.
3. Choose whether to install for everyone who uses the computer or just for you. Installing just for you needs no administrator.
4. Go through the pages of the installer and choose the parts you want.

The installer puts BrailleCraft in the Start menu. It also installs the braille fonts, so that other programs can show them, and it makes `.dxp` and `.dxb` files open in BrailleCraft.

To use BrailleCraft without installing it, unpack the `.zip` file into a folder and start the program from there.

## On a Mac

<!-- index: installing!on a Mac; Mac!installing -->
1. Open the `.dmg` file you downloaded.
2. Drag **BrailleCraft** to the Applications folder.
3. Start it from Applications. macOS may refuse the first time. Open **System Settings, Privacy & Security** and choose **Open Anyway**.

The disk image also holds a Samples folder and the VoiceOver key assignments. [Chapter 22](#chapter-22-screen-readers-and-braille-displays) says how to use them.

## On Linux

<!-- index: installing!on Linux; Linux!installing -->
Your system's software program opens a `.deb`, `.rpm` or `.flatpak` file when you choose it in the file manager. In a terminal, go to the folder of the download and use the command for your system, with the name of the file you have:

```
sudo apt install ./FILE.deb
sudo dnf install ./FILE.rpm
sudo pacman -U FILE.pkg.tar.zst
flatpak install --user FILE.flatpak
```

An AppImage needs no installing. Allow it to run in its file properties, then open it.

## In a web browser

<!-- index: installing!in a browser; web version!hosting -->
The web version is a folder of plain files that any web server can give out. No program runs on the server, and your documents stay in your browser. [Chapter 23](#chapter-23-braillecraft-in-a-web-browser) tells what is different there.

To put it on a server of your own, unpack the web `.zip` file into a folder the server gives out. Use https, as browsers allow embossing over a cable and the clipboard only on a page that came that way.

## The first start

<!-- index: first start; embosser!first start -->
The first time BrailleCraft starts, no embosser is set up, so it opens the **Global: Embosser Setup** dialog.

- If you have an embosser, choose **New** and follow [Chapter 20](#chapter-20-embossing).
- If you have none, choose **OK**. Translating, printing and saving all work without one.

On Windows, BrailleCraft also offers its scripts when JAWS is installed, and its add-on when NVDA is running. Say yes to have the keys in [Chapter 22](#chapter-22-screen-readers-and-braille-displays).

## Keeping it up to date

<!-- index: updates; Help menu!Check for Updates -->
**Help, Check for Updates** looks for a newer version. When there is one, **Install** downloads it and installs it for you. The first time, BrailleCraft also asks whether to check each time it starts.

On Linux, a package asks for your system password. A copy that runs from the Windows `.zip` file opens the download page instead.
