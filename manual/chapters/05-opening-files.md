# Chapter 5. Opening Files

BrailleCraft opens its own documents, braille files, and the files of many other programs. This chapter is about bringing them in well.

## Opening a file

<!-- index: opening files; File menu!Open; importing files -->
1. Choose **File, Open**, or press Ctrl+O.
2. Pick the file. The list of file types only filters what you see; BrailleCraft finds out by itself what kind of file it is.
3. For a file from another program, the **Import File** dialog opens. Choose the template for the new document.
4. Check that **Import Filter** names the right kind of file. BrailleCraft has chosen it for you.
5. Choose **OK**.

![The Import File dialog. At the top is a list of templates with English (UEB) - basic chosen, then the buttons Set template as default, Hide Template and Select Region. Below is the list Import Filter with OpenXML / Word 2007-2019, 365 chosen, above Excel, OpenDocument, Hangul and Pages. OK and Cancel are at the bottom.](../images/import-dialog.png "The Import File dialog, for a Word document")

The template decides the language, the braille code and the look of the headings and lists. For a school book in the United States, for example, choose **English (UEB) - BANA**. For one with Nemeth mathematics, choose **English (UEB) - BANA with Nemeth**.

![A Word document opened in BrailleCraft. The text begins with the centred headings Chapter 3: Rivers and What is a river?, then two paragraphs, the heading Three long rivers, and a list with a bullet before each river.](../images/imported-word.png "A Word document after it is opened, with its headings and list")

BrailleCraft's own documents, `.dxp` and `.dxb`, open at once with no questions. So do PEF files and music scores.

## What you can open

<!-- index: file types!that open -->
Table: Kinds of file BrailleCraft opens
| Kind | Files |
|-----|--------|
| Word processors | Word (`.docx`, `.doc`), RTF, OpenDocument (`.odt`), WordPerfect, Pages 09, Hangul (`.hwp`) |
| Books | EPUB, Kindle and FictionBook without copy protection, DAISY and NIMAS |
| PDF and pictures | PDF, and PNG, JPEG, TIFF, GIF and BMP pictures of text |
| Spreadsheets | Excel (`.xlsx`, `.xls`, `.xlsb`), OpenDocument (`.ods`), CSV and TSV |
| Presentations | PowerPoint (`.pptx`) |
| Web and plain text | HTML, Markdown, text, AsciiDoc, reStructuredText |
| Page layout | InDesign, Scribus |
| Science and mark-up | LaTeX, MathML, AsciiMath, TEI, DocBook |
| Music | MusicXML |
| Braille | BRF, BRL, PEF, eBraille, BrailleBlaster, Orbit Reader files |

[Appendix C](#appendix-c-file-types) lists them all with their endings, and the types BrailleCraft saves.

## What comes in, and what to prepare

Headings, paragraphs, lists, tables, bold, italic, footnotes and formulas come in with their styles and codes. Pictures come in as their alternative text. So the better a file is made, the less work is left for you. In the program the file comes from:

- Use real heading styles, not large bold text.
- Use the program's own lists and tables, not spaces and tabs.
- Write a description for each picture that matters.

After opening a file, read it through before you translate it.

## Word documents

<!-- index: Word documents!opening; Global menu!Word Importer -->
**Global, Word Importer** sets how Word documents are read. Three settings matter most:

- **Preserve hard page breaks** starts a new braille page where the Word document has a page break.
- **Print Page Breaks** can turn the pages of the Word document into print page numbers, for a reader who follows the print book in class.
- **Allow embedded codes** lets the person who writes in Word put in BrailleCraft codes, such as `[[*pg*]]` for a new page.

On Windows and the Mac, BrailleCraft can also put an add-in into Word. It marks where each page of the Word document starts, so the print page numbers come out right.

![The Global Word Importer dialog. At the top are check boxes such as Transcribe Courier to CBC, Preserve hard page breaks and Preserve Skipped Lines, and the list Print Page Breaks set to Ignore. Below are check boxes for what to ignore, with only language switches checked, and the rows UEB Typeform Mappings for Script and Transcriber-defined 1 to 5.](../images/word-importer.png "Global, Word Importer")

**UEB Typeform Mappings** is for books where a colour or a font has a meaning. Set, for example, **Transcriber-defined #1** to **Text Color Is** and `dark red`, and every dark red word gets the first transcriber-defined sign of UEB.

## PDF files

<!-- index: PDF files!opening; scanned pages; text recognition; OCR; Global menu!PDF Importer -->
A tagged PDF comes in by its structure, with headings and lists. Any other PDF is read by the layout of its pages, so look it over with more care.

A page that was scanned holds only a picture of its text. BrailleCraft reads such pages with text recognition, and a message names them afterwards. Check those pages word by word. Text recognition reads the Latin alphabet without accents.

Pictures of text, such as a photo of a page, open the same way. A straight, sharp and evenly lit picture reads best.

**Global, PDF Importer** can leave out the running heads and feet of every page: give the height of the band at the top or bottom. Check **Show This Dialog for Each Import** to set it for each file.

## Spreadsheets and presentations

<!-- index: spreadsheets; Excel files; PowerPoint files; speaker notes -->
Each sheet of a spreadsheet starts on a new page. Every row becomes an entry, and each cell along the row stands one level further in. Numbers, dates and money are shown as the spreadsheet shows them.

Each slide of a presentation comes in with its title as a heading. To bring in the speaker notes as well, turn them on in **Global, PowerPoint Importer**.

## Braille files

<!-- index: BRF files!opening; braille files; Global menu!Formatted Braille Importer -->
A `.brf` file holds only lines of braille, with no styles. BrailleCraft works out the page numbers, running heads, headings and paragraphs from where they stand, and lays the braille out again. Tell it where the page numbers are in **Global, Formatted Braille Importer**.

To keep every line and page exactly as in the file, check **Read formatted braille without interpretation** there.

![The Global Formatted Braille Importer dialog. At the top is the check box Read formatted braille without interpretation. Below are rows of choices for the places of braille and print page numbers on even and odd pages, for the header and the footer, and the boxes Maximum lines per input page, 30, and Cells per line on input page, 40.](../images/formatted-braille.png "Global, Formatted Braille Importer")

### Older braille, to redo in UEB

<!-- index: UEB!from older braille; pre-UEB braille -->
BrailleCraft can turn a file in older English braille into UEB:

1. Open the `.brf` file.
2. Choose **Formatted Pre-UEB to Print** as the **Import Filter**.
3. Choose **English (UEB) - BANA** for American braille, or **English (UEB) - UK formatting** for British.
4. Choose **OK**. The book opens as a print document.
5. Read it through and correct it, then press Ctrl+T for the UEB.

## Links and unknown characters

<!-- index: links in imported files; Global menu!Import Options -->
**Global, Import Options** decides what happens to web links: only the text, only the address, or both. It also decides what stands in place of a character BrailleCraft does not know, and how Chinese characters are read.

![The Global Import Options dialog. Import from Hyperlinks is set to Both Text and URLs, with two samples of how a link comes in. Below are check boxes such as Auto-Tag URLs as Computer Notation, the list Unknown characters set to Mark with asterisk, and the choice of language for Han (Chinese) script with Pinyin (Mandarin) chosen.](../images/import-options.png "Global, Import Options")

## Putting one file into another

<!-- index: Edit menu!Insert File; joining files -->
**Edit, Insert File** puts a whole file into the document you are in, at the cursor. Use it to join the chapters of a book that came as separate files. A print file goes only into a print document, and a braille file only into a braille one.

## Recent documents

The File menu ends with up to five documents you closed last. Choose one to open it again at the place where you were.
