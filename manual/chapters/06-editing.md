# Chapter 6. Writing and Editing

Typing in BrailleCraft works as in any word processor. This chapter is about moving around, selecting, finding and correcting.

## Moving around

<!-- index: moving around a document; Page Up and Page Down keys; Edit menu!Goto -->
Table: Keys for moving around
| Key | Where it goes |
|----|--------|
| Left and Right Arrow | One character |
| Ctrl+Left and Ctrl+Right Arrow | One word |
| Up and Down Arrow | One line |
| Ctrl+Up and Ctrl+Down Arrow | One paragraph |
| Home and End | The start or the end of the line |
| Ctrl+Home and Ctrl+End | The start or the end of the document |
| Page Up and Page Down | One screen |
| Ctrl+Page Up and Ctrl+Page Down | The same line on the page before or after |

To go to a certain place, press Ctrl+G for **Edit, Goto**. Type the page, line and column. Check **Use reference page number** to go to a page of the print book instead.

![The Edit Goto dialog with the boxes Page Number, Line Number and Column Number, each holding 1, the check box Use reference page number, and OK and Cancel.](../images/goto-dialog.png "Edit, Goto")

## Selecting text

<!-- index: selecting text; highlight; Edit menu!Highlight -->
Hold Shift with any of the keys above to select text. Ctrl+A selects the whole document.

If holding Shift is hard for you, press Ctrl+H for **Edit, Highlight**. From then on, every key that moves the cursor selects text. Press Ctrl+H again, or type something, to end it.

## Cutting, copying and pasting

<!-- index: clipboard; copying and pasting -->
Ctrl+X cuts, Ctrl+C copies and Ctrl+V pastes. Text that stays inside BrailleCraft keeps its codes and styles. Another program gets the plain text.

## Taking back a change

<!-- index: undo and redo; Edit menu!Undo -->
Ctrl+Z takes back the last change, and Ctrl+Y puts it back. BrailleCraft keeps the last 100 steps of each document until you close it, also after you save.

## Enter, new lines and paragraphs

<!-- index: paragraphs; new line; Enter key -->
Table: Keys for lines and paragraphs
| Key | What it does |
|----|--------|
| Enter | Starts a new line. Pressed twice, it leaves a blank line |
| Ctrl+M | Starts a new paragraph, in the same style |
| Ctrl+K | Ends the line and skips one line |
| Ctrl+Enter | Starts a new page |
| Alt+F2 | Puts in a hard space, where the line is never broken |

> **Tip.** Let styles make the space around headings and lists. Text spaced with the Enter key falls apart when the page size changes.

## Capital letters

Press Shift+F3 for **Edit, Change Case**. Each press changes the selected text, or the word you are in: small letters become Capitals at the start of each word, then ALL CAPITALS, then small letters again.

## Finding text

<!-- index: finding text; Edit menu!Find -->
1. Press Ctrl+F for **Edit, Find**.
2. Type the text to find.
3. Choose **OK**. The cursor goes to the first place after where you are.
4. Press Ctrl+I to find the next one.

![The Edit Find dialog. It has the box Text to find, the check boxes Case sensitive, Backward search and Find whole words only, and three advanced options: Find literal, which is chosen, Find stylename, and Allow wildcard at end of codes.](../images/find-dialog.png "Edit, Find")

You can look for more than words:

- **A code.** Type it in its brackets, such as `[pg]` for a new page.
- **A style.** Choose **Find stylename** and type the name, such as `h1.`
- **A family of codes.** Choose **Allow wildcard** and type a star before the last bracket. `[es~*]` finds the start of every style.

If text is selected, the search looks there first.

## Replacing text

<!-- index: replacing text; Edit menu!Replace -->
F6 opens **Edit, Replace**. It works like Find, with one more box for the new text. Leave that box empty to take out what is found.

At each place BrailleCraft asks **Replace?** Choose **Yes**, **No**, **All** to change every later one too, or **Stop**.

With **Replace stylename** you give text another style everywhere at once: type the old style's name and the new one's.
