# Chapter 3. The BrailleCraft Window

BrailleCraft has one window. Your open documents are in it as tabs, as a web browser shows its pages.

![The BrailleCraft window with a print document named Getting-started. From top to bottom: the menu bar with File, Edit, View, Layout, Table, Document, Global and Help; a tab with the document's name; the text, with the heading Getting Started; a yellow line of braille cells; and the status line, which reads Current Style: para. Page:1 Line:6 Column:33 d Keys:1.](../images/window.png "A print document in the BrailleCraft window")

## The parts of the window

<!-- index: window, parts of the; menu bar -->
From top to bottom, the window has five parts.

1. **The menu bar.** Every command is here. Press F10, or Alt with the underlined letter of a menu, to open it from the keyboard.
2. **The tabs.** One for each open document, with its name and kind.
3. **The editing area.** Your document, where you read and type.
4. **The translated line.** The braille for the line you are on, or the print when you are in a braille document.
5. **The status line.** Where you are in the document.

![The File menu open over a document. Its items are New, Open, Close, Save, Save as, Save eBraille, Translate, Print, Emboss and Exit, most with their shortcut keys beside them, and below them one recent document, Getting-started.](../images/file-menu.png "The File menu")

## Moving between documents

<!-- index: tabs, document; documents!moving between -->
Table: Keys for the document tabs
| Key | What it does |
|----|--------|
| Ctrl+Tab | Goes to the next document |
| Ctrl+Shift+Tab | Goes to the previous document |
| Ctrl+W | Closes the document you are in |
| Ctrl+Shift+Page Up | Moves the document's tab one place to the left |
| Ctrl+Shift+Page Down | Moves the document's tab one place to the right |

The end of the View menu lists the open documents too. Choose one there, or press its number.

## The translated line

<!-- index: translated line; F7 key; braille!of the current line -->
The translated line shows the braille for the line you are on, and changes as you type. In a braille document it shows the print instead. Turn it on or off with **View, Translated Line**, or press Ctrl+F8.

Press F7 to move into the translated line. The arrow keys read it, and a screen reader or braille display shows it. Press F7 again to go back to the place you left.

## The status line

<!-- index: status line -->
The status line tells you, from left to right:

- **Current Style**: the style of the text you are in, such as `para.` or `h1.`
- **Page**, **Line** and **Column**: where you are on the laid-out page.
- The character or code at the cursor. It has no label.
- **Keys**: 1 for normal typing, 6 when six-key entry is on. An H after the number means Highlight is on, and a plus sign means a braille keyboard is connected.

## Formatted view and coded view

<!-- index: formatted view; coded view; codes!showing; View menu!Codes -->
A document can be shown in two ways. **View, Codes**, or Alt+F3, switches between them.

- The **formatted view** shows the document as it is laid out in pages, with a line across after each page. This is the view a document opens in.
- The **coded view** shows the text in one run, with every code and style in it. Use it to see why a page looks the way it does, and to take out a code you do not want.

![The same document in the coded view. Each paragraph stands between its style marks, such as h1 before the heading Getting Started and para before a paragraph, each in a small rounded box. The status line gives the style and the keys, and no page or line.](../images/coded-view.png "The coded view shows the styles and codes in the text")

Your place in the document stays the same when you switch. There are no page and line numbers in the coded view, so **Edit, Goto** works only in the formatted view.

## Three ways to show braille

<!-- index: fonts!for braille; SimBraille; braille font -->
A braille document can be shown in three fonts. All three show the same braille.

Table: Fonts for a braille document
| Command | Key | What you see |
|----|---|-------|
| **View, Print Font** | Ctrl+F5 | The letter or sign that stands for each cell |
| **View, Braille Font** | Ctrl+F6 | The raised dots of each cell |
| **View, SimBraille Font** | Ctrl+F7 | The raised dots, and a small mark at each place that is not raised |

![A braille document in the SimBraille font: lines of six-dot cells, where small marks show the dots that are not raised. The yellow translated line below shows the print, Getting Started.](../images/simbraille.png "A braille document in the SimBraille font")

**View, Full-Page** makes the font as large as it can be with a whole page in the window.

> **Tip.** To set the fonts, their sizes and the view that new documents open in, see [Chapter 24](#chapter-24-making-braillecraft-yours).
