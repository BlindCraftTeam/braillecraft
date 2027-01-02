# Chapter 10. Styles

A style says what a piece of text is: a heading, a paragraph, a list, a poem. The template knows how each of these looks in braille. You say what the text is, and BrailleCraft does the rest.

## Why styles are worth it

<!-- index: styles!reasons for using -->
- A heading in the style `h1.` is centred, has its blank lines around it, and is never left alone at the foot of a page.
- A contents list can be made from the headings with one command.
- The same document fits any page size.
- In an eBraille book or a tagged PDF, a screen reader finds the headings, lists and tables.

## Applying a style

<!-- index: styles!applying; Layout menu!Apply Style; F8 key -->
1. Select the paragraphs or the words. For one paragraph, put the cursor anywhere in it.
2. Press F8, or choose **Layout, Apply Style**.
3. Choose the style and then **OK**. Typing the first letters of its name finds it in the list.

![The Apply Style dialog with the list Choose a style to apply. It shows the styles used in the document: h1., h2., list. and para. Below it is the box Show, set to Styles In-Use, with OK and Cancel.](../images/apply-style.png "Layout, Apply Style, showing the styles in use")

The **Show** box makes the list shorter or longer: the recommended styles, the ones in use in this document, or all of them.

Shift+F8 applies the paragraph style used last before the cursor. It is the quickest way to give one paragraph after another the same style.

## Two kinds of style

<!-- index: paragraph styles; character styles -->
- A name that **ends in a period**, such as `h1.` or `para.`, is a paragraph style. It always covers whole paragraphs.
- A name with **no period**, such as `bold` or `French`, is for words inside a paragraph. It covers exactly what you selected.

## The styles you will use most

<!-- index: headings!styles for; lists!styles for; poems -->
Table: Common styles of the English (UEB) - basic template
| Style | What it is for |
|---|-------|
| `h1.` `h2.` `h3.` | Headings. The first two are centred, the third starts in cell 5 |
| `para.` | A paragraph, its first line starting in cell 3 |
| `list.` | A list. Long entries run over two cells further in |
| `outline.` | An outline with several levels |
| `poem.` | Verse, each line on a line of its own |
| `blockquote` | A longer quotation |
| `box` | Text between two box lines |
| `caption.` | The words that go with a picture |
| `TranscriberNote.` | A note from you to the reader |
| `bold` `italic` `underlined` | Emphasis that matters to the reader |

The BANA template has styles for every part of a textbook, such as `Directions.`, `E-Exercise.`, `G-Glossary.` and `P-Poetry.` It also has styles named after the cells where the first line and the runover start: `1-3.` starts in cell 1 and runs over to cell 3, and `7-5.` starts in cell 7 and runs over to cell 5.

## Levels in a list

<!-- index: lists!levels; outlines; Layout menu!Style Level -->
An entry in a list or an outline has a level. Put the cursor in the entry and press Alt+Right Arrow to move it one level in, or Alt+Left Arrow to move it out. With several entries selected, all of them move.

## Joining paragraphs

<!-- index: Layout menu!Join Lines; lines, joining -->
Some files come in with every line as a paragraph. Select the lines and choose **Layout, Join Lines** to make one paragraph of them. **Layout, Join Styles** puts several paragraphs into one style and keeps the line breaks.

## Changing a style

<!-- index: styles!changing; Document menu!Modify Style -->
A style is a set of codes that go before and after the text. To change it, choose **Document, Modify Style**, pick the style and edit its **Beginning Codes** and **Ending Codes**. Every place where the style is used changes with it. [Chapter 11](#chapter-11-codes) explains the codes.

**Document, Add Style** makes a new one. Give it a name, and under **Choose Style for basis** pick a style that is almost right, so you have only a little to change.

The styles belong to the document. To have yours in new documents too, make a template of it, as [Chapter 9](#chapter-9-templates) says.
