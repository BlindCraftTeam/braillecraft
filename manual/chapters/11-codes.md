# Chapter 11. Codes

Under every document are codes: short instructions in square brackets that start a page, set a margin or switch the translation. Styles put in most of them for you. This chapter is for the times when you need one yourself.

## Seeing the codes

<!-- index: codes!seeing; Alt+F3 key -->
Press Alt+F3 for the coded view. A code stands in its brackets, such as `[pg]`. The start of a style shows its name, and its end shows the name with a slash.

You can delete a code like any character. The codes that start and end a style belong together: when you delete one with the Delete key, the other goes too.

## Putting in a code

<!-- index: codes!putting in; Layout menu!Code List; F5 key; F9 key -->
There are three ways.

- **From the Layout menu.** The common codes have an item there, and many have a key.
- **From the Code List.** Press F5. Check the categories you want to see, choose a code, and type what belongs inside it under **Code Parameters**.
- **By typing it.** Press F9, type the code without its brackets, and press Enter.

![The Code List dialog. At the top are check boxes for the categories All, Page, Line, Tab, European, Greek Letters, CBC, Math and Miscellaneous. Below is the list of codes, each with a short description, then Chosen Code and the box Code Parameters, and the buttons Help, OK and Cancel.](../images/code-list.png "Layout, Code List")

Square brackets you type into the text are only brackets. So a sentence such as "see page [12]" is safe.

F9 has two relatives. Ctrl+F9 starts or ends a style by its name, and Alt+F9 puts in any character by its Unicode number.

## Codes for lines

<!-- index: lines!codes for; margins; centring; flush right -->
Table: Codes for lines, and the keys for them
| Code | Key | What it does |
|---|---|-------|
| `[<]` | Enter | Starts a new line, always |
| `[l]` | Ctrl+L | Starts a new line if there is text on this one |
| `[sk1]` | Ctrl+K | Ends the line and leaves 1 blank line |
| `[p]` | Ctrl+M | Starts a paragraph |
| `[hds]` `[hde]` | Shift+F6 | Centres the text between them |
| `[fr]` | Shift+F7 | Puts the next word at the right edge |
| `[fr;p~".]` | Alt+F7 | The same, with guide dots before it |
| `[>]` | Tab | Goes to the next tab stop |
| `[ind3]` | F4 | Lines start in cell 3 from here on |
| `[ptys2]` | Ctrl+R | Runover lines start 2 cells further in |
| `[rm6]` | Shift+F4 | Leaves 6 cells empty at the right |
| `[svsbl1]` | Shift+F2 | Double spacing |

The menus **Layout, Left Margin**, **Right Margin** and **Runover Offset** have the other numbers.

With text selected, a code that comes in pairs goes around it. For any other code, BrailleCraft asks before it takes the place of your text.

## Codes for pages

Codes that start a page, number it or keep text together are in [Chapter 12](#chapter-12-pages-and-page-numbers).

## Codes in a style

<!-- index: styles!codes in -->
Open **Document, Modify Style** and choose `h1.` to see how codes work together. In the basic UEB template, it begins with codes that start a line, keep the heading on one page, centre it and mark it for the contents list. Its ending codes finish all of these and skip a line.

[Appendix D](#appendix-d-codes) lists all the codes.

> **Tip.** Copy the line of codes of a style, change one thing, and look at the page. Edit, Undo takes a style change back too.
