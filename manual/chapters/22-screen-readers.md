# Chapter 22. Screen Readers and Braille Displays

BrailleCraft is made to be used without looking at the screen. All menus, dialogs and documents work with JAWS, NVDA and Narrator on Windows, VoiceOver on the Mac, and Orca on Linux. For all of these but Narrator, BrailleCraft also brings scripts that add keys of their own.

## The reading keys

<!-- index: reading keys; screen readers!keys for; JAWS; NVDA; Orca; VoiceOver -->
These keys are the same with JAWS, NVDA and Orca. VoiceOver uses Option where the others use Alt.

Table: Keys that speak where you are
| Key | What it says |
|---|-------|
| Alt+7 | The translated line |
| Alt+8 | The style. Pressed twice in a table, the row and column |
| Alt+9 | The page, line and column |
| Alt+0 | The name of the document and the status line |
| Alt+Comma | Where you are on the braille line |
| Alt+Period | How long the line is |
| Alt+End | The last word on the line. On the Mac, Option+L |
| Alt+Semicolon | Goes to the translated line, to read it letter by letter |
| Alt+C | Whether a braille keyboard is connected |
| Alt and an arrow key | The entries of a table. On the Mac, Option+T reads the entry you are in |

In a dialog, Alt with a letter goes to the box with that letter underlined, as in any program.

In a braille document, typed and read cells are spoken by their names. Alt+U, Alt+I, Alt+P and Alt+W choose how much of this you hear; Alt+P and Alt+W are for JAWS and NVDA.

NVDA+H lists the keys in NVDA, and Option+H does so in VoiceOver.

## Installing the scripts

<!-- index: screen readers!installing scripts for -->
### JAWS

BrailleCraft offers the scripts when it starts, if JAWS is installed without them. Choose **Yes**. Start JAWS again if it asks.

### NVDA

BrailleCraft offers its add-on when it starts while NVDA runs. You can also open the `.nvda-addon` file in the `nvda` folder of the program yourself. The choices for speaking braille are on the BrailleCraft page of NVDA's settings.

### VoiceOver

1. Put BrailleCraft in the Applications folder.
2. In **VoiceOver Utility**, **General**, check **Allow VoiceOver to be controlled with AppleScript**.
3. To keep your own key assignments, export them first with **File, Export Preferences**. The next step replaces them.
4. Choose **File, Import Preferences** and the file `BrailleCraft.voprefs` from the disk image.
5. In the **Commands** category, turn on the Option key.
6. Press Option+7 in BrailleCraft. The first time, macOS asks for a permission. Allow it in **System Settings, Privacy & Security, Accessibility**.

### Orca

Open a terminal as the user who runs Orca, go to the `orca` folder of the program and run the installer there. Then start Orca again.

```
cd /opt/braillecraft/orca
sh install.sh
```

If BrailleCraft was installed for you alone, the folder is `~/.local/share/braillecraft/orca`.

## Low vision

<!-- index: low vision; text size; Global menu!Fonts -->
**Global, Fonts** makes the text of the document, the braille and the status line as large as you need, up to 180 points. The program follows the colours of your system, such as a dark or high contrast theme. The **Cursor Locator** in **Global, View Preferences** draws a rectangle that closes in on the cursor, so your eye finds it again.

## Braille displays

<!-- index: braille displays; Global menu!Internationalization -->
In a braille document, the display shows exactly the cells of the document, and the scripts stop your screen reader from contracting them again. In a print document it shows the text as your screen reader does.

This works best with **Report Braille to Screen Readers as Unicode Braille Patterns**, which is chosen from the start in **Global, Internationalization**.

![The Internationalization dialog. Language for menus and dialogs is English. Local/National Encoding is North American English. Use Local/National Encoding for all Braille Display is chosen. Support UI Automation is checked, and under it Report Braille to Screen Readers as Unicode Braille Patterns is chosen.](../images/internationalization.png "Global, Internationalization")

## Tips for working by ear or touch

<!-- index: accessibility!tips -->
- Press F7 to go into the translated line, where the arrow keys read cell by cell. Press it again to go back.
- Press Alt+8 to hear whether a heading really is a heading.
- Ctrl+H, **Highlight**, selects text without holding Shift.
- Set the **Margin bell** in **Global, View Preferences** if you type braille line by line.
