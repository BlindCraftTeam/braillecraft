# Chapter 7. Typing Braille with Six Keys

If you know braille, you can type it directly. Six keys of the computer keyboard stand for the six dots of the cell, as on a braille writer.

## The six keys

<!-- index: six-key entry; View menu!Six-Key Entry; braille!typing; F2 key -->
Turn six-key entry on or off with **View, Six-Key Entry**, or press F2. It is on already when you start in a braille document. The status line shows **Keys:6**.

Table: The keys for the dots
| Hand | Dot and key | Dot and key | Dot and key |
|---|---|---|---|
| Left hand | Dot 1: F | Dot 2: D | Dot 3: S |
| Right hand | Dot 4: J | Dot 5: K | Dot 6: L |

Press the keys of a cell together and let go. For the letter c, dots 1 and 4, press F and J together. The space bar types a space.

- The other letter keys type nothing while six-key entry is on. Enter, Backspace, the arrow keys and the shortcuts work as always.
- Hold Shift to type in the usual way for a moment.
- Other keys can take the place of these six. Set them in **Global, View Preferences**, in the box **Six-Key Key Set**.

> **Tip.** Some computer keyboards cannot report six keys pressed at once. If a cell with many dots comes out wrong, try another keyboard.

## Writing a braille document from the start

<!-- index: braille documents!making -->
1. Choose **File, New**.
2. Choose **Braille** as the document type, and a template.
3. Choose **OK** and type with the six keys.

The translated line under the document shows the print of the line you are on. It is a good way to check what you type. **File, Translate** makes a print document of the whole text.

## The margin bell

<!-- index: margin bell -->
A braille writer rings a bell near the end of the line, and BrailleCraft can too. Set how many cells before the end it sounds in **Global, View Preferences**, in the box **Margin bell position**. The number 0 turns it off.

## Typing with a braille keyboard

<!-- index: braille keyboard; EBrailler Cosmo -->
The EBrailler Cosmo, a braille writer with a USB connection, can be BrailleCraft's keyboard. BrailleCraft finds it while the program runs, and the status line then shows a plus sign after **Keys**. Its cells go into your document, and the space bar pressed with dots gives the arrow keys, Tab, Escape, Backspace and Enter.

## Braille in a print document

<!-- index: direct braille -->
Sometimes a print document needs a few cells exactly as you give them, whatever the translation would do. Put them in the direct braille code, `[q~]`, with the cells after the wavy line. [Chapter 11](#chapter-11-codes) tells how to put in a code.
