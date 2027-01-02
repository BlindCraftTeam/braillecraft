# Chapter 21. Saving and Sharing

**File, Save**, or Ctrl+S, keeps your document in BrailleCraft's own format. **File, Save as**, or F3, also makes files for other people and other programs.

## Which type to choose

<!-- index: saving!file types; File menu!Save as; sharing braille -->
Table: Choosing a file type
| For whom or what | Document | Type |
|------|---|------|
| Yourself, to go on working | Either | `.dxp` for print, `.dxb` for braille |
| A braille display or note taker, or another braille program | Braille | Formatted braille (`.brf`) |
| An embossing service | Braille | PEF (`.pef`) or `.brf`; ask which one |
| A reading app or display that shows digital braille books | Braille | eBraille (`.ebrl`) |
| Someone who wants to see or print the pages | Either | PDF |
| Someone who works in Word | Either | Word Document (`.docx`) |
| An e-book reader | Print | EPUB 3 (`.epub`) |
| A web page | Print | HTML or Markdown |
| A swell paper machine | Braille | Tactile pictures (`.svg`) |

[Appendix C](#appendix-c-file-types) has every type. Saving as another type makes a copy. Your document keeps its own file, and **File, Save** still writes there.

> **Tip.** Always keep the `.dxp` file of the print. All the others can be made from it again.

## Braille files

<!-- index: BRF files!saving; PEF files; braille encoding -->
A `.brf` file is the laid-out braille as plain text, and nearly every braille device reads it. The **Encoding** box says which letters stand for which cells. **North American English** is right for most devices. Use another only when the receiver asks for it.

The lines and pages in the file are those of your document. Set the page to the reader's page size before you save.

## eBraille books

<!-- index: eBraille!saving; Document menu!eBraille Metadata -->
eBraille is a new standard for digital braille books. The book holds its headings, lists, tables and page numbers, so a reading device can show it at any line length and jump to a chapter.

When you save one, BrailleCraft first asks about the book in **Document, eBraille Metadata**: the title, the author, who made the braille, the language, the braille code, the date and the identifier, such as an ISBN. These stay in the document for the next time.

Use heading and list styles throughout. They are what makes the book easy to find your way in.

## PDF files

<!-- index: PDF files!saving; accessible PDF -->
A PDF has the same pages as **File, Print**. The fonts are inside the file, so braille cells show on any computer. The file is also tagged for screen readers: headings, lists and tables are marked, and pictures have their descriptions.

## Text and its encoding

**Formatted text** and **Coded text** are plain text files. Choose a Unicode encoding in the **Encoding** box, unless an older program needs something else.
