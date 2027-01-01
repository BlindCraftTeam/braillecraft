# BrailleCraft script for Orca

The `braillecraft-desktop` folder is an Orca application script: it gives Orca, in BrailleCraft on Linux, what the
BrailleCraft JAWS scripts give JAWS. Orca names an application script after the application's accessibility name,
which for BrailleCraft is `braillecraft-desktop` however it was started.

## Installing

Orca 45 to 49.6 and 50.0 look for user scripts in the `orca-scripts` package of Orca's preferences folder. Run, as the user who
runs Orca:

```
sh /opt/braillecraft/orca/install.sh
```

(from the .deb or .rpm; from the AppImage or the plain folder, run `install.sh` from the `orca` folder beside the
program). It copies the script to `~/.local/share/orca/orca-scripts/braillecraft-desktop`. Then restart Orca.

Orca 49.7 and 50.1 and later 50 versions load no scripts of other programs; use Orca 51 or later instead and run `install.sh` again.

Orca 51 and later load user extensions from `~/.local/share/orca/extensions` after the
user approves them. The `extension/braillecraft` folder is the BrailleCraft extension for those versions, with the
same keys and behaviour through Orca's extension interface; `install.sh` installs it instead of the script when it
finds Orca 51 or later, and approves it (`orca --approve-extension braillecraft`). Its choices (what up and down
speak in a braille document, cell names, announcements) are on Orca's User Extensions preferences page.

## The keys, each with Alt, in a BrailleCraft document window

| Key | What it does |
|---|---|
| 7 | The translated line; in the Spell Check dialog, the unknown word, spelled (it is also said when the dialog shows it) |
| 8 | The current style; twice quickly in a table, the row and column |
| 9 | The location: page, line and column |
| 0 | The document name and the status line |
| Comma | The position on the line; twice quickly, the characters to the end of the line |
| Period | The number of characters on the line; twice quickly, the left spaces |
| End | The last word on the line |
| Semicolon | The translated line read; again, back at the caret |
| U | The speaking level for up and down in a braille document: silent, braille characters, the translated line |
| I | The style change and skipped line announcements |
| C | Whether a braille keyboard is connected |
| Up, Down | In a table, the entry above or below (the program's own keys), with the entry spoken |
| Up, with the Orca key | The current table entry |
| H, with the Orca key | This list |

The keys are taken in BrailleCraft only, and U, I and C only in the document's editing area: in a dialog Alt with a letter
is the dialog's own key. After F2 (six-key entry), Alt+F3 (codes), Control+F8 (translated line) and
Control+H (highlighting) the new state is spoken. In a table the row and column are spoken as they change, and Tab and
Shift+Tab speak the entry they come to. In the coded view a code is read as "code" and its letters.

In a braille document the characters, words and lines the caret moves over are spoken as braille cell names, and
contracted braille is off while the editing area has focus, so a braille display shows the document's cells; your
own choice comes back when you leave. The choices the keys change are kept for the Orca session.
