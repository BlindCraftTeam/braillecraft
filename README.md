# BrailleCraft

BrailleCraft is made by the BlindCraft Team. It is a braille translation, formatting and embossing program for Windows, Linux and macOS, with the same
program in a web browser. You write or open a print document, translate it to braille (or a braille document back to
print), lay it out in braille pages, and print or emboss it. Every screen is built to work with a screen reader and
the keyboard alone, and to meet WCAG 2.2 AA; JAWS scripts, an NVDA add-on, VoiceOver scripts and an Orca script
come with the program, and a braille display shows a braille document's cells exactly.

## Screenshots

![The BrailleCraft window with a print document: across the top, the document's tab, Untitled Print Document 1,
with a close button; below it the sentence "BrailleCraft translates print to braille and back."
and a second sentence that wraps onto a third line. Below the text, the translated line shows the second sentence in
contracted braille written in braille ASCII. The status line under it reads Current Style: None, Page 1, Line 2,
Column 78, Keys 1.](docs/screenshots/desktop-print-document.png)

*A print document. The translated line under the text shows the braille for the line the cursor is on.*

![The same text after File, Translate: a second tab, Untitled Braille Document 1, beside the print document's tab,
each with a close button;
four lines of six-dot braille cells in the braille font; the translated line below shows the print of the first
line, "BrailleCraft translates print to braille and back."; the status line reads Current Style: None, Page 1,
Line 1, Column 1, Keys 6.](docs/screenshots/desktop-braille-document.png)

*The braille document made by File, Translate, shown in the braille font. Keys 6 on the status line: six-key entry
is on in a braille document.*

![The same braille document in the coded view: the cells in three rows of up to 42 cells, and a status line that
reads Current Style: None, Keys 6, with no page, line or column.](docs/screenshots/desktop-coded-view.png)

*View, Codes (Alt+F3): the coded view shows the running text with every code, in rows of 42 cells (65 characters
in a print document); the status line gives the style and the keys, and no page, line or column.*

![The File New dialog: Document Type with Print selected and Braille, a list of document settings templates
starting with English (UEB) basic, the buttons Mark template as default, Hide Template and Select Region, a Show
Hidden Templates check box, and OK and Cancel.](docs/screenshots/desktop-file-new.png)

*File, New: each new document starts from a template that sets its language and braille code.*

![The Embosser Setup dialog: a Brailler Device list with No Target Embosser, the buttons New, Modify Embosser and
Remove, and Desired Braille Document Formatting with an empty Form, 40 characters per line, 25 lines per page, top
and binding margins greyed, and check boxes for Emboss in Interpoint, Emboss Banner Page and Interline
Print.](docs/screenshots/desktop-embosser-setup.png)

*Embosser Setup opens at the first start, when no embosser is set up yet; with no target embosser the form and the
margins are greyed.*

![BrailleCraft in a web browser: the same menu bar (File, Edit, View, Layout, Table, Document, Global, Help), the
window title BrailleCraft - Untitled Print Document 1, the document's tab with a close button, a print document with
two lines of text, the translated line under it with the second line in contracted braille cells, the status line
Current Style: None, Page 1, Line 2, Column 64, (end), Keys 1, and a row of buttons that speak what the caret is on,
from Translated line to Braille keyboard.](docs/screenshots/web-editor.png)

*The web build: the same program in a browser.*

![The web build with the File menu open: New, Open, Open Pages Folder, Close, Save, Save as, Save eBraille, Translate, Print, Emboss and
Exit, each with its keyboard shortcut.](docs/screenshots/web-file-menu.png)

*The web build's File menu, with the same items and shortcuts as the desktop program.*

## What it does

- **Documents.** The desktop program starts with no document open (File, New, Ctrl+N, makes one; the web build
  starts with one). Print documents and braille documents, each in a tab of its own (as a browser shows its
  pages), with formatting codes and styles kept apart from the text. The tab carries the document's name;
  Ctrl+Tab and Ctrl+Shift+Tab move to the next and previous document, Ctrl+W (Cmd+W on macOS) closes one, as does
  the close button on its tab; tabs are dragged to reorder, or moved with Ctrl+Shift+Page Up and Page Down; the list
  at the end of the View menu names the open documents in the same order. On Windows and Linux the tabs run across
  the top of the window: on Windows the close sign sits at the right of the tab's name and a tab's context menu
  (right button, Shift+F10 or the Applications key) has Close Tab, Move Tab Left and Move Tab Right; a middle click
  closes a tab. On macOS each document is a window of its own and the documents are the system's window tabs, as in
  the system's own programs: the tab bar under the title bar with a close button on each tab and the plus button
  (File, New), Cmd+Shift+] and Cmd+Shift+[ as well as Ctrl+Tab, the edited mark on a tab with unsaved changes, and
  the Window menu's Move Tab to New Window and Merge All Windows; closing the last tab closes the window and the
  program stays open with its menu bar. Screen readers read the tabs as a tab list (a tab group to VoiceOver) with
  each tab named by its document and the active one selected. The web build holds several documents the same way:
  File, New, Open, a recent document and File, Translate each add a tab, with the document's name and a close sign;
  the tabs are a tab list (the arrow keys, Home and End bring a document to the front, Delete closes it) with the
  editing area as its tab panel, and the document brought to the front is announced; Ctrl+Tab, Ctrl+Shift+Tab and
  Ctrl+W work where the browser passes them on (an installed app window; a browser tab keeps them), and the View
  menu ends with the list of open documents. File, Close asks about that document's changes and brings the next
  one to the front; with the last one closed the page says that no document is open and only the commands that need
  none stay available. File, Exit asks about each changed document in turn. Each document keeps its own undo steps there too.
  Opens and saves .dxp (print) and .dxb (braille) documents, and opens text and braille
  files (.txt, .brf, .brl), PEF (.pef) files and PDF files. A PDF becomes a print document: a tagged PDF through
  its structure (headings, paragraphs, lists, tables as styles and codes), any other PDF from its page layout
  (paragraphs, line breaks, and ledger tables of dates, text and amounts). A scanned page (no text, a picture of the
  page) is read by text recognition (OCR, a BrailleCraft addition: the ocrs engine, which reads the Latin alphabet
  without accents) and its words laid out the same way; a notice says which pages were read so. The desktop program
  shows a progress window with Cancel while it reads them; the web build reads them in the background, fetching its
  text recognition module and models (about 15 MB) the first time a PDF has scanned pages.
  Picture files (.png, .jpg, .tif, .gif and .bmp, a BrailleCraft addition) are read the same way, as a scanned page
  each (every page of a TIFF; a photo turned as its camera says).
- **Recent files.** The File menu lists, after Exit, the last five document files closed (File, Close or Exit),
  newest first, as "1 name" to "5 name"; Save As to a new document file name puts the old name there. Choosing one
  opens it as File, Open does, in the view and at the place it was saved in; a file opened leaves the list. A
  command-line run does the same with the files it opens and closes. The list is kept between runs (RecentDocs). The web build keeps the list in the browser, with the bytes of each file, and
  adds a document when the page gives it up (File, Close, Exit, or the page closing).
- **File Locations and autosave.** Global, File Locations sets the folder File, Open starts in and the folder Save
  and Save As start in (each only when set; the system's file dialog remembers its own folder otherwise), whether
  autosave is on, the autosaved file location ("[MYDOCS]" is the Documents folder; by default the hidden folder
  BrailleCraft Autosaves in it) and the time between saves, typed as minutes ("5") or minutes and seconds ("1:30").
  While autosave is on, every changed document is written to that folder at that interval, and after Save and every
  close; a saved document's autosave file goes. Exit takes the files away. When BrailleCraft did not end that way,
  the Autosave Recovery Wizard at the next start lists the documents it left: Open opens all of them (each again
  with its own file name, or untitled, and marked changed), Finish takes them away, Exit ends BrailleCraft and keeps
  them for the next start. Only the first copy of BrailleCraft running autosaves. The web build autosaves every open
  document into the browser (IndexedDB) in the same way, and its wizard opens every document it lists, each in a tab
  of its own.
- **Formatted and coded views.** The editing area is drawn by BrailleCraft itself, and
  its caret is a place in the document, not in the text on the screen. A document opens in the formatted view: its
  laid-out page lines with the codes hidden and a line across after each page. The caret can stand on a space the
  line does not show (at the end of a line) or on an empty last line, and what you type goes in there. You type,
  delete, cut, paste and undo (100 steps) there as anywhere; a code next to the caret is removed whole, and the caret
  goes over a code at once. View, Codes (Alt+F3) switches to the coded view,
  the running text with every code in rows of 42 characters (65 in a print document), and back, with the caret kept
  in place. In the coded view each code is drawn in a smaller print font inside a rounded box, whatever the document's
  font: a style begin as `<name>`, a style end as `</name>`, a hard space as `[']`, a marked
  hyphen as `[-]`, any other code in its brackets. Control+Page Up and
  Control+Page Down go to the same line on the previous or next page (Global, Shortcut Preferences sets what Page Up
  and Page Down do).
- **Translation.** Print to braille and braille to print with 657 translation tables for 188 languages and braille
  codes, chosen by region and language (Document, Translation Tables) or by learning course (Learning Tables).
  Language codes in the text switch tables in the middle of a document: [lnb~X] hands the rest of the text to table X,
  read with that table's own settings, until [lnb~Y] or a plain [lnb] (which goes back to the table before), the
  pairs nesting; a code for a language with no table goes back to the document's own table. A table that switches web and mail addresses
  to computer braille writes each address between the computer braille codes, a full stop or comma after it left
  outside; a table that reads its input byte by byte (the binary text export) reads it
  that way, line ends joined or not. Accented capitals (É, Ñ) and the other capitals the
  character table pairs with a small letter (Ā, Cyrillic А) get the capital sign as A to Z do. Every character the built-in character
  table names translates (accented letters, £, €, œ, dashes, curly quotes and thousands more); File, Open (its file types
  listed: BrailleCraft files, formatted braille, PDF, Word, WordPerfect, HTML, DAISY and NIMAS, LaTeX, Excel, OpenDocument spreadsheets,
  CSV and TSV, OpenDocument, Pages, Hangul, PEF, MusicXML, Markdown, RTF, EPUB, PowerPoint, InDesign, Pictures, eBraille, BrailleBlaster, Kindle and FictionBook, MathML and AsciiMath, TEI and DocBook, Scribus, and All Files, which is chosen; the web build lists them where the browser's file picker can)
  finds a
  file's kind from its name and content (formatted text, formatted braille, coded text, coded braille, PDF, PEF, MusicXML, a
  document file) and, for any file that is not a document file, asks in the import dialog for its template, its
  kind, and the code page or braille encoding to read it in; Insert File does the same and refuses braille in a print
  document and print in a braille one. A document keeps the translation tables its file names. Formatted braille, coded braille, Orbit Reader braille (.obf), coded text and
  formatted text are imported (formatted text is read for its page
  layout: centred and left headings, paragraphs, poems and outlines, tables, letters' salutations and closes, running
  heads and page numbers become styles and codes, and its characters go through the character map tables) (an Orbit file's line ends become line codes): formatted braille is read page by page, with the page numbers in its corners taken
  as page numbering, running heads and feet, print page changes, indented, centred and as-is lines turned back into
  codes; then format words ($p, |IND5 and the like), line ends, hyphens at line ends and spaces are read as the import
  scan tables say, and the import rule scripts finish the codes, tables and Nemeth passages. Word documents (.docx)
  are imported: the document's paragraphs, runs, styles, lists, tables,
  footnotes, endnotes, hyperlinks, page breaks and fields go through the Word style map the template names
  (default, Australian, BANA, French, Russian or UK basic, shipped as data) and the Word import rule scripts, with
  the Global, Word Importer settings (Courier as computer braille, hard page breaks, skipped lines, print page
  breaks, braille fonts, embedded codes, bold, italics, underline and language switches ignored; the standard
  defaults: hard page breaks kept, language switches ignored, codes typed in Word as `[[*code*]]` taken as codes,
  duplicate hyperlinks removed and URLs tagged as computer notation) and the Global,
  Import Options settings (hyperlinks as text, URLs, both or hyperlink codes, a link keeping the space after it,
  duplicates removed, URLs tagged as computer notation, spaces around signs of comparison, spaces around dashes, unknown characters). After the Word
  import's own steps the text is cleaned up (emphasis regularised, stray codes and spaces taken out), the math steps
  run when the template has the math and math-NLE styles, and a page break at the very end of the document is
  dropped. RTF files (.rtf, a BrailleCraft addition: the original refuses them) are read by WordCraft's RTF reader
  into the same document model as a Word 97-2003 file and go through the same steps (stylesheet headings,
  emphasis, lists, tables, hyperlinks, text in the file's code page and Unicode); headers, footers, notes and
  embedded objects are left out. Markdown files
  (.md, .markdown) are imported too (a BrailleCraft addition): the Markdown becomes HTML and goes through the HTML
  import steps, so headings become heading styles, paragraphs and lists their styles, emphasis and strong the
  emphasis codes, inline code the computer-notation style, and links their text with the URL as the Import Options
  hyperlink setting says; an empty table cell gives its cell codes and a line break its line-break code. The
  Markdown of note apps is read as well: YAML or TOML front matter is left out, `$...$` and `$$...$$` math becomes
  math codes as in a LaTeX file, a wikilink `[[Page]]` or `[[Page|shown text]]` is its shown text, and a
  callout `> [!note] Title` (GitHub and Obsidian) starts its quote with the title, or the kind, in bold; GitHub
  tables and footnotes are read too. EPUB books
  (.epub, EPUB 2 and 3, DRM-free; a BrailleCraft addition) are imported through the same HTML import steps: the
  package's spine gives the reading order, each content document starts a new braille page, a picture becomes its
  alternative text, a print page marker, and any other place the book's page list names (the EPUB 3 navigation
  document's page-list, else the EPUB 2 NCX's pageList), becomes a print page number when the Word Importer's Print
  Page Breaks setting treats page breaks as print pages (a label such as "Page 12" read by its number), a link inside
  the book keeps only its text, and supplementary documents (linear="no") follow the main text.
  The book's title, authors, language, publisher, subjects and rights become the document's eBraille metadata, with
  the book's identifier as the source. A book whose content is encrypted is refused with a message. Kindle books
  without copy protection (.mobi, .azw, .azw3, .prc; a BrailleCraft addition, mobi.rs: MOBI 7 and KF8, PalmDOC and
  HUFF/CDIC compression) and FictionBook files (.fb2, or in a zip; fb2.rs) are written as the same page of HTML and
  follow the same steps, with their metadata. TEI and DocBook documents (.tei, .docbook, .dbk, .xml; a BrailleCraft
  addition, xmldoc.rs) are written as HTML too: divisions and sections become headings by their depth, the entities of
  the file's own document type are written out, parts kept in other files are named in a message, footnotes stand in
  parentheses at their marks, and TeX and MathML formulas go through the LaTeX import's math steps. AsciiDoc (.adoc,
  .asciidoc; asciidoc.rs) and reStructuredText (.rst, .rest; rst.rs, with the directives and roles of Sphinx that carry
  text) are read by BrailleCraft's own parsers and follow the same steps (a BrailleCraft addition). The HTML
  import steps read the page as bytes and copy its tags as they are written, so real web pages import whether or
  not their tags are closed (paragraphs and list items left open, `<br>` without its slash, attributes without
  quotes). Before those steps the page is made ready (web_page.rs, a BrailleCraft addition): the spaces between words
  are kept beside every inline tag, numbered lists get their numbers as text (type, start, value, reversed and the list-style of the page's or book's style
  sheet read), a list in a list is a level of it, text in a block with no style (a div) is a paragraph,
  a table becomes an outline with a level for each column, and MathML becomes the math codes; named character references such as `&eacute;` become their characters, comments are dropped and a
  `<?bc ...?>` instruction gives the codes written in it with `$` and a backquote. A file is taken as HTML when its
  first 2048 bytes hold more than three end tags or comments, when it begins with an HTML doctype or an html element, or when it is written in UTF-16; the character set its
  `charset=` names is looked up (tables/import/html-charsets.txt), and a UTF-16 page is read as UTF-16 and a page in another named
  character set (windows-1251, KOI8-R, ISO-8859-5, Shift-JIS, EUC-JP, Big5 and the rest of that list) is read in
  that character set. HTML files are imported this way by File, Open and Edit, Insert File on the
  desktop and the web, and by the MCP server's `import_file`. Word 97 to 2003 documents (.doc) are imported too:
  the file is read by WordCraft's reader of the Word binary format and written as the Word import's codes (the style
  map's paragraph styles, joined like-named paragraphs, emphasis, superscripts and subscripts, list numbers, tabs,
  line and page breaks, tables, footnotes after their paragraph and endnotes at the end, hyperlinks, headers and
  footers, a picture's alt text (between the style map's AltText style codes), MathType and Equation Editor
  equations as the math codes (fractions, roots, scripts, matrices; the document then between [tcs] and [tce]), and
  a Word comment starting `bc:code` as the code it holds), then through the Word import's steps from the
  character map on. OpenDocument files (.odt and the other OpenDocument zips) are imported through their own steps:
  headings, paragraphs and spans by their styles (tables/import/opendocument-styles.xml), bold, italic and underline,
  numbered and bulleted lists with their levels and the numbers LibreOffice shows, numbered headings, line breaks, tables
  as outlines, footnotes and endnotes after their paragraph, and formulas
  embedded as objects as the math codes. Excel 2007 workbooks (.xlsx) are imported sheet by sheet with a page break
  between sheets: each row and cell as a table (an outline), shared strings, and numbers in their workbook number
  format (digits, thousands separators, dates and times; a built-in format gives the short date of the system's
  locale on the desktop and the browser's on the web: month/day/year where the locale puts the month first, else
  year-month-day). Excel 97-2003 and binary workbooks (.xls and .xlsb, a BrailleCraft addition: the original refuses them), OpenDocument
  spreadsheets (.ods) and comma- or tab-separated text (.csv, .tsv, .tab) are read by the craft-libs readers into the
  same sheets and go through the same steps: an .xls or .xlsb cell's number in its number format, an .ods cell's text as the
  spreadsheet shows it (a cell under a merge left out), a .csv file's separator (comma, semicolon or tab) found from
  its text. PowerPoint presentations (.pptx) are read by craft-pptx and go through the HTML import as EPUB books do:
  the slides in order (hidden ones too), each slide's number a print page number, titles as headings (a title
  slide's at level 1), bulleted and numbered text as nested lists by the bullet the paragraph, its placeholder, layout
  or master gives it, tables, alt text for pictures and charts (decorative ones left out), SmartArt as a list, links
  and emphasis; footer, date and slide number placeholders are left out. Global, PowerPoint Importer (a BrailleCraft
  addition, on the desktop and the web) brings in each slide's speaker notes after it, as a block quote. MusicXML scores
  (.musicxml, .mxl, .xml; a BrailleCraft addition, music.rs) become braille music by the Music Braille Code 2015, with no
  import dialog: single lines, keyboard music bar over bar or section by section, songs with words, verses and chord
  symbols, figured bass, and instrumental or choral scores by parts or all together, for the page of a new braille document; Global,
  Music Importer has the choices, and signs with no braille here are named in a message. InDesign documents (.idml, and .indd and
  .indt turned into IDML by indd-utils; a BrailleCraft addition) go through the HTML import too: each page's frames in
  reading order (rows, then columns), a threaded story whole where it begins, headings and block quotes from the
  paragraph styles' export tags or names, lists, emphasis where it differs from the paragraph style, tables with their
  header rows, footnotes after their paragraph, endnotes, alt text for pictures, links, and each page's name as its
  print page number; text that does not print (pasteboard, hidden or nonprinting layers and frames, editors' notes,
  tracked deletions) and what parent pages carry are left out. Scribus documents
  (.sla, .sla.gz; a BrailleCraft addition, scribus.rs) are read the same way: the stories in the order of their frames,
  the text of linked frames together, styles, lists, tables and notes. BrailleBlaster files (.bbx, and .bbz archives; a
  BrailleCraft addition) open two ways, chosen in the Import dialog: the print text through the DAISY import, its
  styles as headings, lists and block quotes, with tables, print page numbers, emphasis, math and alt text; or the
  braille the file holds, with its styles where BrailleBlaster 2 saved it beside the text, else an archive's finished
  PEF or BRF pages. A text file in Unicode braille characters opens as formatted braille. DAISY books
  (DTBook XML, NIMAS textbook files among them, named in the Import dialog's kind and the file types) are imported
  with the DAISY style map (tables/import/daisy-styles.xml), MathML as the math codes and
  the DAISY rule scripts (lists, levels, tables, page numbers). All of these do so on the desktop, on the web and in the
  MCP server's `import_file`. Pages 2009 documents (.pages, as a zip or a folder bundle: on the web through File, Open Pages Folder) come in
  as plain paragraphs (the import reads each paragraph's text only: no headings, emphasis or tables), through the Word import's
  style map and steps; a document saved by Pages 2013 or later is refused with a note to save it in Pages 09 format.
  HWP files (Hangul Word Processor 5) are read by BrailleCraft's own HWP reader: each section's paragraphs (the
  compressed sections inflated), line breaks and tabs, and outline styles as headings where the template has them;
  a password-protected or distribution document is refused. WordPerfect 5.x, 6.x and Macintosh documents (also
  inside a compound file) are read by their tokens with the WordPerfect Importer's settings: paragraphs by the chosen
  paragraph style, tabs and indents, bold and italic, Courier as computer braille, page breaks and print page
  numbers, header and footer A, footnotes after their paragraph, extended characters through the twelve character
  set maps (tables/import/wp) and comments starting "$" as codes. Scientific Notebook files (.tex files
  that hold its marks) are read by a grammar (tables/import/notebook-grammar.gmr) into
  paragraphs, headings, lists, tables and math codes (fractions, scripts, roots, Greek, arrays), with
  \newcommand macros, between a preprocessing and a clean-up rule script. Any other LaTeX file (.tex, or text
  with \document or \begin near its start; a BrailleCraft addition, latex.rs) has its own commands, environments and
  theorems written out, its text read by WordCraft's LaTeX reader into the HTML recipe (tables as outlines), and each
  formula put in the grammar's form and translated on its own into math codes. MathML files (.mml, .mathml, or any
  file whose first element is math) and AsciiMath text (.asciimath, .amath, or chosen in the Import dialog: text with
  formulas between backquotes, or a formula on each line), BrailleCraft additions (mathml.rs), have their formulas
  written as LaTeX and translated the same way; AsciiMath is parsed into MathML first. The Han script readings of the Word import (Japanese, Korean, pinyin, Cantonese and
  zhuyin) ship as rule scripts; text with Chinese characters is read in the language the new document's
  print-to-braille table names (Import Options, "automatic") or the one chosen in Import Options (Mandarin,
  Cantonese, Japanese or Korean; zhuyin through the zhtwcp table). Japanese kanji are written in kana with spaces between
  the words, by the dictionary in tables/japanese and the rules in crates/bc-core/src/japanese (a BrailleCraft addition);
  readings printed over the kanji in web, EPUB, Word, OpenDocument and Aozora text files are taken. A file that holds a
  "(this_is_a_braille_document)" or "(this_is_a_print_document)"
  paragraph opens as that kind of document, and tables/file-kinds.txt names the file extensions read as a given
  kind before the file's bytes are looked at. The Global, Import Options, Word Importer, WordPerfect Importer and File Locations
  dialogs keep their answers between runs, under fixed setting names, and open with the
  standard defaults the first time. The web build opens files
  the same way, through the same import dialog and import steps, with its settings kept in the browser.
- **Translated line.** Under the document, the braille (or the print) of the line you are on, updated as you write.
- **View preferences.** A margin bell a chosen number of cells before the end of a braille line, which codes the
  translated line shows, line numbers at both sides of a braille document in the formatted view when
  that setting is on, and the Cursor Locator: a rectangle, in the opposite of the colours under it, that closes in on the caret when a document is opened or
  translated, when the view changes, or when Shift is pressed alone. The web build keeps and applies them too
  (the Cursor Locator shows as one still rectangle when the system asks for reduced motion).
- **Braille pages.** Lines per page, cells per line, margins, centred headings and page numbering, shown in the
  status line as page, line and column. A page number shares the first or last line with text, which keeps three
  cells clear of it; print documents get page numbers too, and [pg] and [pv] codes can renumber pages; [pntr] gives roman page numbers ([pnta] back to arabic), and the number sign, digits and roman indicator can be changed ([svgan], [svgrn]). Print page lines follow [svles]: the American or British line, letters on continuation pages or none, and how near the page end a print page change moves to the next page. Tab stops start at fixed default places, take a fill ([stb], [#], [>]), and [ctb] moves them all to the line end; a table can carry a caption ([htbcs] ... [htbce]) drawn above its rows. Codes are read under every name in the code list (French and Spanish names too); [ifprt] and [ifbrl] keep the next word only in a print or a braille document; [vcs] and [vce] centre the text of a page vertically. Dictionary-style guide words go in the foot ([meg], [mec], [med]), [lec] and [led] set and end the print page number on continuation pages, and [remw] drops the next word. Line-numbered poetry and prose work this way: [linenum] takes the next word as a line number on the right edge (or at a chosen cell and alignment), keeps room on the right for the widest number on the page, and [svpal] sets how the text after a number goes on; [rmN:O] sets the margin a line number cannot go below. Reference points ([rps] ... [rpe]) keep the braille and print page numbers of the text they mark, for a table of contents. Letter-format fold lines ([folds]) are left blank or filled with the fold character at the fold places. A major formatting context ([mfcs] ... [mfce]) sets its level margins from the [hl] levels inside it. In a contents list with a right margin of 6, the last word of an entry can run up to its page number. Whole-line fills ([wlf], for box lines) put the text where the fill style says and fill the rest of the line, and a tab inside a centred heading is kept. Footnotes and endnotes written where they are referenced ([kdtxs] ... [kdtxe]) are held back and laid where [kdtxp] places them, or before the next print page number. Each document's styles (headings, lists, paragraphs) are laid out from its
  own style list. Running heads go on the first lines of the pages they are set for and running feet on the last
  line, centred or at a side, beside the page numbers. Blocks kept together (a heading with the lines after it, a list
  item) move to the next page whole rather than break across one. Print page numbers marked in the text show in their corner,
  with a continuation letter on later braille pages, and a print page change line where a print page begins in the
  middle of a braille page.
- **Layout commands.** Header and Footer place their text on all, odd or even pages (or end it), Set
  Page Number and Document, Page Numbering check the number in the dialog, and Apply Last Style applies the paragraph
  style last ended before the caret. A value a dialog refuses gets its message there, with what was typed kept.
  Delete Style and changing a style's codes ask first, and the last style cannot be deleted; a Layout menu code item
  with text selected asks before it replaces the selection, a pair (such as Centering) keeps the text selected
  between its codes, and Grade 1 in Math and Grade 1 with Letter Sign go at the start of every line of the selection; Clear (Del) with nothing
  selected deletes the character at the caret, Cut ends Highlight, Ctrl+U makes the character at the caret its capital
  form, and a double click selects the word alone, up to a space or a code on either side. Shortcut Preferences checks its codes in the
  dialog, Notification Settings brings back every message hidden with "do not show again", and a new hyphen table
  lays the document out again. Words are hyphenated at line ends by the document's Hyphen
  Table (None, Dashes, Dashes and Hyphens, French, French 113; the tables ship as data): at a break marked in the
  text, after or before a dash, after an internal hyphen, or (French, in braille documents) at a syllable break the
  table's automaton finds, with a hyphen inserted; a word longer than a whole line with no break point gets a hyphen after the last
  cell that leaves room for it; computer braille ([wb-cb], in force until [wb]) looks ahead: a word goes whole on the line, ends the line with a space and the continuation sign when the next computer braille word cannot follow it, moves whole to the next line, or breaks after punctuation with the continuation sign. Change Case works on the word at the caret when nothing is selected, and steps
  lower case to a capital on each word to upper case and back. Six-key entry (F2) works in print documents too. Goto checks its numbers in the dialog,
  offers the closest location when a place has no text, and goes to a print page with Use reference page number. Add Style
  checks the name in the dialog, then opens Edit Style Codes for the codes, and a style that cannot be nested gets
  its period. Rename Style checks the new name in the dialog. Code List (F5) lists all 300 codes by category,
  remembers the categories chosen, and takes a double-click as OK. A paragraph style applied takes whole paragraphs, Join Lines and
  Join Styles work on the selection, and New Paragraph inside a style ends it and starts it again. Style Level +
  and - (Alt+Right, Alt+Left) raise or lower the hierarchy level code [hlN] of the paragraph style at the caret, up
  to the most levels the [hi] code allows, and renumber every run of level codes in a selection; inside a table they
  move to the next or previous cell of the row; a failure beeps.
- **Formatter.** The braille layout follows the layout codes: tab stops ([stb], [#], [>], [ctb]), [tas] and [taa],
  [lps] and [lpr], the decimal character, the left-margin adjustment [svlma], the relative form of [hi] and its
  paragraph values, [skn], page parity [sd], magazine paragraphs [pm], anticipatory heads and print numbers [svant],
  the word-break modes [wb-no] and [wb-cb], and a print page beginning on the last lines of a page.
- **Templates and Table of Contents.** Document, Create Template keeps the document's settings and styles as a
  template, for the user alone (Templates in the settings folder) or shared with others (Shared in the program's
  templates folder, or, when the program's folder cannot be written to, the computer's own BrailleCraft Templates
  folder: %ProgramData% on Windows, /Users/Shared on macOS, /var/lib/braillecraft on Linux; in the browser, kept with
  the other settings): a text template, or with the printer or embosser setup or the document's text included a
  document file. It can name a Word style map for the template (desktop and browser), checks the name, asks before
  replacing a template, can make the new one the default, and its Table of Contents Options button opens the Table of
  Contents settings. Document, Delete Template removes one of those templates after asking; the shipped ones stay.
  File, New lists the user's templates with the shipped ones, and a new document takes its template's Contents
  settings and, from a document-file template, its text (desktop and browser). Layout, Generate
  Table of Contents (braille documents) offers the contents styles of `templates/tocdef.txt` or Custom settings,
  adds the rp codes (reference points) to the heading styles when they lack them, and puts the table at the caret (above
  a style the caret is inside), followed by the style's end codes; a later run replaces the table it made. The
  entries are the headings' reference points with their braille or print page numbers, guide dots and the
  document's headings, laid out twice so the numbers allow for the table's own pages (about 4 s for a 5,900-page
  book).
- **Pictures.** Layout, Picture, Add reads a braille graphics file (.brg, .sig, .vim or any text file of braille
  rows) and puts each picture in it at the caret as one [gd~] code, with a description you give; the status line
  and screen readers give that description and the picture's size, and the coded view shows the code as [gd].
  An image (.png, .jpg, .svg, .gif, .bmp or .tif, a BrailleCraft addition) is made into dots first: scaled to the
  braille page at the dot resolution and width you choose, its dots raised by a threshold that suits the image and can
  be changed, with a preview in braille cells; an SVG's words are left out. .bpx (a picture of another program's
  format) is refused. Align Left, Center and
  Right and the 2.5, 2.0 and 1.6 mm dot resolutions change the picture at the caret, and are checked by it; a
  resolution the embosser cannot emboss is greyed. A picture takes its height in lines, goes whole to the next page
  when it does not fit, and starts or ends a page when Device Settings' Force new page before or after graphics says
  so. Embossing sends the picture's rows with each embosser family's own graphics codes (Index, Enabling and
  VersaPoint, Mountbatten), as dot coordinates on an Index at level 6, as a dot picture cut back into cells on a
  Braillo, and drawn as dots through the system's printer on a Tiger; a model with no graphics leaves the picture's
  lines blank. The formatted view and Print draw a picture's dots (as outlined dots, square to the line height);
  on the web a Tiger whose setup prints to a printer is drawn and printed through the browser's print dialog. Letter graphics codes
  ([lg~TEXT], rows of up to 20 characters, two lines each) are laid out, drawn as text rows and sent to the embosser
  as letter graphics rows.
- **Word add-in.** On Windows and macOS, when Word is installed, BrailleCraft offers at start-up to put its Word
  add-in (BrailleCraft.dotm, built from `packaging/word`) in Word's Startup folder, and to update or replace it when
  the copies differ; its macro marks where each Word page starts as a comment the Word import reads as a print page
  break.
- **Web build.** The editing area shows the document laid out in its pages with the codes hidden, or the coded view, with
  the desktop program's caret keys. File, New offers the template list with Mark as Default, Hide, Show Template Always, Region and Show
  Hidden Templates, kept in the browser as the desktop program keeps them; the import dialog has the same list; a
  PEF file or a MusicXML score opens straight into a braille document, and Insert File puts one in as braille. Insert File keeps a Lime or MIDI
  music file in the document with a [music] code at the caret, as in the desktop program; the document file and its
  translation carry it. Save As writes PEF too.
  Document, eBraille Metadata has the desktop dialog's Required, Recommended, Additional and XML Preview pages (Allow
  editing keeps the preview as edited), and Global, PDF Importer its General, Headers, Footers, Fonts and Scraping
  Setup pages, as tabs. The About box gives the build date. Global, Fonts lists the computer's fonts where the
  browser lets the page read them (else the common fonts it has) and checks the sizes as the desktop dialog does.
- **Saving and long work.** A file is written in place, with no copy beside it; when the writing fails halfway, what it
  held is put back and the message says why. An import or a translation of more than two seconds shows a window with
  its name and the time so far; the web build says it in the status line first.
- **Crash reports.** When BrailleCraft stops on an error of its own, a box says so and where the report is
  (braillecraft-crash.txt in the temporary folder, on Windows with a minidump beside it for a fault), and offers a
  copy on the Desktop. The report is text; it is sent to no one. The web build offers it as a download, keeps the
  changed documents if it still can, and starts the page again.
- **Undo and Redo.** A step is a run of typing, the Backspaces after it with what is typed next, one other key, or
  one menu command with all it changes, a changed style list too; it brings the caret and the selection back. The last
  100 steps of each document are kept, also after a save. A step holds only what changed, so it costs little in a book.
- **Find and Replace.** Each document keeps its own Find and Replace. A search looks in the
  selection first, then offers the rest of the document and the other end of it; it can search for codes, for a
  style by its name (Replace renames a style's codes, or takes them out), or with a `*` at the end of a code standing
  for the rest of its name. Find leaves the caret at what it finds. Replace asks Yes, No, All or Stop for each match,
  each replacement is one undo step and All is one together, the caret and selection go back where they were, and
  the number of replacements is shown (with "do not show again").
- **Spell check.** Edit, Spell Check (Shift+F11) checks the selection, or from the caret to the end of the
  document, against an English word list of some 290,000 words (tables/spelling/en.words): a capitalized word is
  also looked up with its capital made small, and a word in capitals in small letters, with a first capital and with
  one more capital (MCDONALD as McDonald). Each unknown word is shown with its suggestions (one letter changed,
  added, taken out, two swapped or two made one) and can be ignored once, ignored for the rest of the session, added
  to the user dictionary (user.words in the settings folder; in the browser, kept with the other settings) or
  replaced; the replacements are one undo step and the caret and selection go back where they were. Find
  Misspelling (F11) selects the next unknown word. Both work in print documents; codes, numbers and one-letter words
  are passed over; a typographic apostrophe (isn’t, as Word files have it) counts as the apostrophe.
  The NVDA add-on and the Orca scripts speak and spell the unknown word.
- **Tables.** Table, Create puts a new table at the caret: its type (Unrelated Columns, Matrix, or
  one of the six table formats), swap and header rows and columns in the table's start code, and its rows of empty
  cells, with the caret in the first cell. With the caret in a table, Create and Table Properties change that table's
  type, swap and headers. A selection holding a table's start or end code is refused. The formatter lays tables out
  by the table's format: the cells from the start code to the end code are measured and laid in columns (header rows
  underlined, guide dots to the next column, the table repeated with its header rows on every page it runs on, or
  split across two pages when asked), as a stairstep, as a list (each cell under its column heading) or as a linear
  paragraph (cells separated by colons and semicolons), chosen by the start code or automatically (columnar, then
  listed, then linear), in the BANA or the RNIB style, with the swapped orientation when allowed; a table the
  layout cannot fit is shown as its text with the reason in the status line (Failsafe), and inside a table the
  status line names the table's layout, row and column.
- **Global, Fonts and File, New.** Fonts lists the fonts installed on the computer (typewriter fonts, a name holding
  Courier New or named Courier or Consolas, first for the print font; symbol, dingbat, braille and vertical fonts
  left out, case ignored; a name differing only in case listed once) and checks each point size, 5 to 180, in the dialog; the printed-output sizes are greyed while their
  size is set automatically. File, New remembers Show Hidden Templates. Global, Internationalization keeps its two
  Unicode choices: braille shown in a braille font can be written as Unicode braille patterns, and on Windows a
  braille document's text can be given to screen readers (UI Automation) as Unicode braille patterns. The web
  build shows the patterns too (in the editor and the translated line, the document keeping its own characters);
  there the text screen readers read is the text shown.
- **Save As.** Formatted braille (BRF in a choice of braille encodings), PEF (Portable Embosser Format), formatted
  text in a choice of code pages (the encoding or code page chosen in the Save As dialog's own Encoding box; each
  Windows code page written and read by Windows' own table, on every system; a character above U+FFFF is written
  "##" except in UTF-16), coded braille, refreshable braille (.lbf: each byte of the document's text written as the
  character of that number in UTF-8, so ASCII braille is written as it is, with a space at the end), eBraille (.ebrl, braille documents) and EPUB 3 (.epub, print documents), HTML, LaTeX, HTML with MathJax (both HTML forms written with no head, title or language on the plain HTML, and a fixed head on the MathJax page), Word (.docx, print documents: the HTML export's text with its lines wrapped, written as a Word document with headings, centred and indented paragraphs, bold, italic and underline, lists, tables, links and page breaks), OpenDocument Text (.odt) and Rich Text Format (.rtf) (BrailleCraft additions: a print document with everything its Word file holds), Markdown (.md, a BrailleCraft addition: a print document's headings, paragraphs, emphasis, links, lists and tables as Markdown; a braille document's pages as Unicode braille in fenced code blocks), PDF (.pdf, a BrailleCraft addition: the pages as File, Print draws them, with the same lines, view font, point size, line numbers, paper and margins, every font embedded, and tagged for screen readers: headings, paragraphs, lists, tables, quotations and pictures from the document's styles, the headings as bookmarks, and the language of the translation table; for a braille document also PDF with interline print), PNG (.png, a BrailleCraft addition: each of those pages as a picture of 300 dots to the inch, numbered files when there are several, with interline print too for a braille document), SVG (.svg, a BrailleCraft addition: each tactile picture in the document as a drawing for a tactile printer, one circle for each dot at the picture's dot resolution, its description the title), Word for a braille document (.docx: its pages in the braille font, one paragraph per line at the printed size and line spacing, the font embedded), and the older document format. Saving as eBraille or EPUB 3 shows the quality notice (until its box is checked) and then Document, eBraille Metadata, every time; Cancel in either stops the save. The metadata (required, recommended and additional properties, with the language, braille system and attribute dialogs, and an XML preview that can be edited) is kept in the .dxp or .dxb file (format version 2) and comes back when the document is opened again; where the metadata names no language or braille system, the document's translation table gives them (such as eng-Brai). In the package a paragraph style (a name ending in a period) is a div with the style's class; a style holding an [rps] code is a table of contents entry, one holding [lea] a print page break in the page list (page001, page002 ...), one holding [mfcs] a list, and a paragraph style whose items start with level codes ([hl1], as an imported Markdown or HTML list) a list with each item its own li. The package follows EPUB 3 so reading apps open it (a BrailleCraft rule): package.opf's unique-identifier names the dc:identifier's id; dc:title (the metadata's title, else the first heading, else the file name), dc:language (the metadata's, else the translation table's, else en) and dcterms:modified (the save time in UTC) are always written, empty metadata elements are left out, the manifest lists the content page, index.html (the nav) and the style sheet, and the spine names the content page; both pages carry the document's title, every nav entry points at an id on the content page, and the zip entries carry the save time as a valid date. The metadata keeps the format eBraille 1.0. The MCP server's export_file writes the same packages (type epub for a print document, ebrl for a braille one). File, Save eBraille is a developer build's test save (test.ebrl or test.epub in the folder the setting EBrailleTestOutputPath or EPUBTestOutputPath names) and does nothing in a release build or on the web. Saved EPUB files open again as print documents through the EPUB import, and eBraille files (.ebrl, a BrailleCraft addition) open as braille documents: the braille cells become braille ASCII as they are, each element's class becomes the template's style of that class (else a style of the class's name; h1 to h6 and p with no class their heading and paragraph styles), lists become their style with level codes, tables the table codes, line breaks line codes, print page breaks the RefPage. style or the new reference page code with the page number (print digits written as a braille number), marks and links to marks reference codes; the package's metadata becomes the document's eBraille metadata. A document saved as eBraille opens again with the same text, styles and codes. With `/ebrl=<file>` on the command line a document is saved as eBraille with its metadata and no questions. What is not known yet (the element of a style with its own entry in the style map, page list labels, the dialogs' list contents) is marked in the code. LaTeX and HTML with MathJax use the document's own
  styles. File, Save writes a document read from or saved as a document file to that file again, whatever its
  extension; an imported document asks for a name and type in a dialog titled "Save:" (File, Save As's is
  "Save as:"). Saving in the older document format writes a copy: the document keeps its own file.
- **Printing.** Print documents and braille (with interline print) through the system printer. In File, Print and
  File, Emboss, Selection lays the selected text out as a document of its own and prints or embosses all of its pages;
  a page-number range (p5, iv, 3-, -5) is matched against the pages' own numbers, nearest first with a question when
  a number had to be adjusted, and is not offered when two pages carry the same number. Bold, italic and underlined
  passages ([fts~b], [fts~i], [fts~u]) print in those styles in the Print font (braille fonts print plain). Pages
  print in the view font's printing face: the Print font, "Braille" or "SimBraille", or "RNIB Moon" for a braille
  view font when the document's table is a Moon table (ENMOCP) and that font is installed (it is shown in it too).
  Interline print stands above each braille line, in 9-point Times New Roman; line numbers print in the document
  window's font, in the coded view too (the web build prints them as well); Interline Print starts checked when the
  document's embosser layout has interline or double-size print; a document whose printer the computer no longer
  has prints with the global printer after saying so.
  Printer Setup corrects a page size outside 7 to 160 characters and 1 to 100 lines and asks before taking it (Cancel
  returns to the field); every document keeps that page size in its .dxp or .dxb file (a print document is laid out
  on it, a braille document on its embosser page; one without it takes the Global, Printer Setup page size), apart
  from the page of its embosser setup; Global, Printer Setup and Global, Embosser Setup first say, once unless asked to repeat, that
  they do not change the open document. The embosser setup sheet's General page offers the configuration location
  (current user or all users; kept with the setup) and its Device Settings page lists only the model's own firmware
  versions and shows the Braillo rows by the model's sub-model. A Tiger model is sent to its
  printer only, unless its Legacy Mode is checked. On Windows, BrailleCraft looks at start-up for printers whose
  driver is an embosser's and offers to set each one up (New Braille Embosser(s) Found); a printer you deselect
  there is not offered again. File, Emboss asks for the output file first (an Embossed Braille File, .ebf, asked again while it
  cannot be made), shows the TranSend SE dialog only when the setup names an ink printer, shows a progress window
  with Cancel while the job goes out, and ends a failed job with "Printing failed." after its own message. A document
  opened with an embosser setup that is no longer kept says so and takes none.
- **Embossing.** Embosser setups for 139 embosser models, including Index and Enabling Technologies, with page ranges and
  copies, to a printer queue, a serial port or USB serial adapter, a paired Bluetooth embosser, an embosser on the network (its address and
  port, 9100 unless you change it) or a file. Embossers on an FTDI USB connection (the EBrailler Cosmo) are
  listed and embossed to through FTDI's own driver library where it is installed. TranSend SE printers get their ink
  pass, and manual interpoint embossers a second pass for the backs. Each embosser gets the job start, margins and
  line padding its driver calls for: the Index parameter string for its firmware version, the Enabling
  codes when escape codes are allowed, and the embosser's own left, right and top margin settings. The Interpoint
  55 gets its pages drawn as dots and sent in its own protocol (single sided, interpoint or quires, with the
  vertical shift and reverse page order of its Device Settings; P55 XML text to a file named .x55, .xml or .txt), or
  on the desktop is run through PRINT55.EXE when the setup names it. Puma and Elekul 03 models send their own code
  pages (PUMA binary, ELEKUL mode, USA mode). A serial port
  gets the handshaking the setup chooses with the model's own serial settings. The web build
  embosses through Web Serial to a serial port and through WebUSB to a USB port where the browser has them (with
  XON/XOFF handshaking done by the page; an FTDI device is set to 38400 baud, 8N1, first; the Typewriter driver's
  messages go as bytes), with the progress window, and to a paired Bluetooth embosser through Web Serial; a printer
  queue, parallel port or network embosser, which a page cannot reach, gets a
  downloaded file named after the document (.ebf), and Write to File the setup's file or the name asked for. Its
  TranSend SE dialog and ink pass are the desktop program's, the ink going through the browser's print dialog. Embosser Setup fits the page to the
  embosser: lines and cells within range and lowered before the margins, a table of the old and
  new values when OK had to change them, and a question before a document is reformatted to new cells or lines.
- **Braille keyboard.** The EBrailler Cosmo's keys type as the keyboard does: a cell types its character into the
  document (with the same undo step, status line and announcement as a typed key) or the field with the focus,
  space with dots gives the arrow keys, Tab, Escape, Backspace and Enter, and the command keys run menu commands
  (Ctrl+letter, File Emboss, File Translate, the File menu). The desktop program finds the device through FTDI's
  driver library while it runs; the web build through Web Serial, once the Reading toolbar's Braille keyboard
  button has given the page the device. Keys shows "+" while it is connected. Under Wayland the arrow, Tab, Escape,
  Backspace and Enter keys go straight to the window with the focus (there is no system key simulation there); on
  macOS the system asks once for the Accessibility permission the keys need when the keyboard connects.
- **Screen readers.** The editing area gives screen readers its text (the formatted lines or the coded rows, one
  line each), the caret, the selection and every change: through UI Automation on Windows while Global,
  Internationalization, Support UI Automation is on; through the macOS accessibility
  interface for VoiceOver; through ATK and AT-SPI for Orca on Linux. On Windows a set of JAWS scripts comes with the
  program, and BrailleCraft offers to install them first thing at every start (a command line run included) when
  a JAWS installation lacks the current files, into those installations only, with "Do not ask this again" kept for
  that set of files; after installing, while a screen reader is running, it offers to restart with the same command
  line; the editing window carries its own window class,
  BrailleCraftEditor, so the scripts tell it from every other window. An NVDA add-on comes with the program too, and
  BrailleCraft offers it at start-up while NVDA runs without it or with an older one (it is in the
  `nvda` folder of the Windows download: open the `.nvda-addon` file to install it, or use NVDA's Add-on Store,
  Install from external source). It gives NVDA what the scripts give JAWS, key for key: Alt+7 the translated line,
  Alt+8 the style (twice: the table row and column), Alt+9 the location, Alt+0 the document name and status line,
  Alt+Comma and Alt+Period the line position and length, Alt+End the last word, Alt+Semicolon the review cursor on
  the translated line, Alt+U, Alt+I, Alt+P and Alt+W the braille document speaking, announcement and echo choices,
  Alt+C the braille keyboard, Alt with the arrows the table entries (in a dialog, Alt with a letter is the dialog's own
  key); F2, Alt+F3, Control+F8 and Control+H announce their new state; in a braille document typed and read characters are spoken as braille cell names, and NVDA+DownArrow
  (NVDA+A on a laptop keyboard) reads on from the caret, a line at a time as the translated line; NVDA+H lists
  the keys. The choices are also on the BrailleCraft page of NVDA's settings. On macOS a set of VoiceOver scripts
  comes in the application (`BrailleCraft.app/Contents/Resources/VoiceOver`) with `BrailleCraft.voprefs` beside the
  application in the disk image: put BrailleCraft in Applications, turn on Allow VoiceOver to be controlled with
  AppleScript in VoiceOver Utility, General, then import the file with File, Import Preferences (it is a Command
  Assignments file, so it replaces your Keyboard Commander key assignments; export yours first). Turn on Option
  Key in the Commands category (on macOS 14 and earlier, the Keyboard Commander), and at the first key let VoiceOver's
  helper `scrod` control the computer in System Settings, Privacy & Security, Accessibility. Then the Option key (the
  right one unless you choose otherwise there) with 7, 8, 9, 0, Comma, Period, Semicolon and C do what the JAWS keys do; L is the last
  word on the line and T the table entry (End and the arrows are not commander keys), and H lists the keys; Option+0
  also says which tab of the window the document is ("tab 2 of 3") when it has several. The document tabs need no
  VoiceOver assignment: their keys are the program's, and VoiceOver reads the tab bar as a tab group. VoiceOver
  has no hook for caret moves, typing or the program's own keys, so the braille-cell reading of lines and characters,
  the Alt+U, I, P and W choices and the state announcements after F2, Alt+F3, Control+F8 and Control+H have no
  VoiceOver counterpart. On Linux an Orca script comes in the `orca` folder of the program (`/opt/braillecraft/orca`
  from the .deb or .rpm, `~/.local/share/braillecraft/orca` from `packaging/linux/install.sh`): run `sh install.sh` there as the user who runs Orca, restart Orca, and the Alt keys of the
  JAWS scripts work in BrailleCraft (the key list and the current table entry with the Orca key too, without P and W), braille documents are read as braille cell names, and contracted braille is off
  while a braille document's editing area has focus. The script serves Orca 45 to 49.6 and 50.0; for Orca 51 and later the same
  folder holds a BrailleCraft user extension with the same keys and behaviour, which the installer puts in place and
  approves instead. The scripts are for the desktop program. The web build has, after its status line, a Reading
  toolbar with the same functions as buttons (the translated line, the style and table place, the location, the
  document name and status line, the line position and length, the last word, the table entry, the braille
  keyboard), each answered through a live region, so a screen reader on a phone or tablet reaches them by swipe;
  their keyboard shortcuts (Alt with 6, 7, 8, 9, comma, period, End, T and C) can be turned off and changed in the
  Reading Keys dialog, which the browser keeps.
- **Braille displays.** A braille document's cells reach a display exactly, not as a translation of the ASCII
  letters. With JAWS the scripts turn Grade 2 translation and 8-dot braille off while a braille document is in
  front; the NVDA add-on switches the braille output table to 6-dot computer braille
  there and puts yours back when you leave. With Global, Internationalization, Report Braille to Screen Readers as
  Unicode Braille Patterns on, the editing area hands the screen reader the cells as Unicode braille patterns, which
  NVDA, JAWS and Orca (with a table that carries the braille patterns, such as the UEB tables) show as their dots: on
  Windows through UI Automation, and on macOS and Linux too.
- **Formatted braille import settings.** Global, Formatted Braille Importer: where the braille and print page
  numbers stand on even and odd pages of the file, which pages have a running head or foot, the lines and cells of
  the file's pages, and Read formatted braille without interpretation, which keeps the file's lines and pages as they
  are. Until that is on, importing formatted braille first says that it may be reformatted.
- **Macros.** The desktop program carries its own Python (CPython 3.12) and, at start-up, runs every
  `__init__.py` in the `Macros` folder of the settings folder and in the `Macros` folder beside the program
  (subfolders too, a folder before its subfolders). A script registers its macros with the program's module; each
  becomes an item of the Macro menu, in the order registered, and the menu is there only when a macro is. A macro
  runs on the program's own thread and is handed the topmost document:

  ```python
  import braillecraft

  def fix_teh():
      doc = braillecraft.get_topmost_doc()
      if doc is not None and doc.is_print:
          doc.content = doc.content.replace("teh ", "the ")

  braillecraft.register_macro("Fix Teh", fix_teh)
  ```

  `Document` has `is_print` and `is_braille`, `title`, `content` (the whole text, codes marked by the characters
  U+001C to U+001F, a braille document's cells as Unicode braille; all a macro changes is one Edit, Undo step) and `styles`
  (a dict of name: [beginning codes, ending codes]; setting it replaces every style). `wx_log(level, text)` puts a
  message in the box the program shows after a macro (levels 10, 20, 30, 40, 50 as Python's logging). Python
  starts isolated: no Python installed on the computer and no PYTHON variable is used. Scripts are read once per
  run. The web build has no macros.
- **Python Options.** Global, Python Options shows the dialog (a custom library path, Include
  Built-In Library, logging level and log file, kept under their own keys): the folders put on the macros' module
  path, and Python's logging to a file; they take effect at the next start. BrailleCraft reads PDFs with its own
  reader; the Custom Python Script of Global, PDF Importer runs with these settings. The web build has the dialog too,
  and its PDF Importer dialog, whose settings its PDF import takes.
- **PDF import settings.** Global, PDF Importer has whether the dialog shows for each import, PDF/A markup, ledger
  tables, leader dots, headers and footers (height in inches or centimeters, shorter ones found by their text), headings
  by letter size, bold, italic and underline kept as emphasis, and the layout analysis values; the import goes by all
  of them. A Custom Python Script reads the PDF in place of the importer (desktop only).
- **Command line.** `braillecraft-desktop file.dxp` opens a file (a file that is not a document file through the
  import dialog, as File, Open does). Options before a file act on the files after them: `/print`,
  `/braille[:setup]`, `/simulate`, `/brf:<file>`, `/prf:<file>`, `/lbf:<file>`, `/pdf:<file>` (a BrailleCraft addition: Save As PDF), `/ebrl=<file>`; `/dumpstyles:<file>`
  writes the document's styles as plain text and `/dumptemplate:<file>` writes them as an XML style dump (not a
  template); `/RemoveEmbosserInfo`, `/RemovePrinterInfo` and `/RemovePageInfo` write a .dxp or .dxb file again in its
  place without its embosser setup and layout, its printer page size and printer data, or both. The settings are
  `/copies:<n>`, `/pagesize:<lines>x<cells>`, `/template:<name>` and `/prompt:prompt|continue|stop`: with `prompt`
  (the default) the run's messages are message boxes, with `continue` or `stop` they go to the error output; a failed
  translation never stops the run, and only `continue` closes the document it was made from.
  `/resetfilesavefolder` and `/resetfileopenfolder` show the Save and Open dialogs once, started in the Documents
  folder. Any other argument is a file argument ("Cannot open file ..." when it names none), also an unknown option
  or a `/copies` or `/pagesize` value that is not a number. Files imported for an option, and their translations,
  have the translated line off. `/help`, `?` or `/?` (also `--help`) as the first argument shows the usage and ends.
  When every file argument has an option (a file that is not found counts too), BrailleCraft does the work and ends
  without opening the editor.
- **Help.** Help, Help Topics opens the help window: Contents, Index, Search and Favorites tabs beside the page,
  which is the system's own browser engine (WebKitGTK, WKWebView or WebView2), so screen readers read it as a web
  page; F6 moves between the tabs and the page. Above the page are Hide (Show) for the tabs, Back, Forward, Stop,
  Refresh, Home, Locate (finds the page shown in the contents), Print, Font (the text a size larger each time, back
  to the smallest after the largest) and Emboss (Ctrl+E: the page translated and sent through File, Emboss's dialog,
  its documents closed afterwards; with the `BC_HELP_AUTHOR` environment variable set, Open in BrailleCraft opens the
  page as a new document instead). While a screen reader runs (Windows' screen reader flag, Orca on Linux, VoiceOver
  on macOS) a tip about F6 is shown before the help opens, until No is answered. F1 in a dialog, or the dialog's
  Help button, opens that dialog's page, and on a tab of Embosser Setup that tab's page; F1 on a highlighted menu
  item opens the item's page (on Linux and macOS too: the menus close first). Favorite Topics opens the Favorites
  tab, whose topics are kept between runs; New in BrailleCraft opens the what's-new page. The web build opens the
  same help in a tab of its own (`help/index.html`), with the same buttons; its Emboss and Ctrl+E emboss the page in
  the BrailleCraft tab that opened the help, and it shows no F6 tip (a web page cannot tell a screen reader runs).
  Every command, dialog, language and embosser model has its page. Translate Help opens the help on the web, which offers it in other
  languages through an online translation service.
- **Check for Updates.** Help, Check for Updates asks GitHub for the latest BrailleCraft release and, when it is
  newer, offers to install it: the Windows setup.exe (for everyone or just for you, as the running copy was
  installed; a copy run from the .zip gets the release page), the macOS disk image (the new application replaces the
  running one), or on Linux the AppImage in place, the Flatpak through flatpak, or the .deb, .rpm or Arch package
  through the system's package tool with its password prompt; a copy installed from the source by
  `packaging/linux/install.sh` is told to get the new source and run the script again. Each download's size and SHA-256 are checked first. The check can also run at start-up (asked
  the first time), and a version turned down is not offered again at start-up. The web build shows the newer
  version and its download page.

## Using BrailleCraft from an AI agent (MCP)

Every download carries `braillecraft-cli`, whose `mcp` command is a server for the Model Context Protocol: an AI
agent such as Claude Code or Claude Desktop can open, type into, translate, lay out, export and emboss documents
through it. The server speaks the protocol over its standard input and output (newline-delimited JSON-RPC 2.0,
protocol 2025-06-18, older clients answered in their own revision); logs go to the error output.

```
claude mcp add braillecraft -- braillecraft-cli mcp
```

or in a `.mcp.json` or the Claude Desktop configuration:

```json
{ "mcpServers": { "braillecraft": { "command": "braillecraft-cli", "args": ["mcp"] } } }
```

`braillecraft-cli mcp --in book.md` opens a file first. `--automation-read-root DIR` and `--automation-write-root
DIR` confine the files the session reads and writes to those folders. The server runs headless, with a session of
its own over the same core the program uses (the same tables, templates and embosser models, found beside the
program). Its tools: `list_commands` and `execute` (every menu command by id), `new_document`, `open_document` and
`import_file` (every kind the program opens; `speaker_notes` brings in a PowerPoint presentation's notes; `music_score`, `keyboard_music` and
`pedal_marks` say how a MusicXML score is laid out), `save_document`, `export_file` (BRF, PEF, coded and formatted text and
braille, refreshable braille, HTML, HTML with MathJax, LaTeX, Markdown, Word, PDF, the document formats), `get_text`,
`inspect_document`, `type_text`, `select_text`, `translate` and `back_translate` (the document, or a given text;
braille returned as North American ASCII and as Unicode braille patterns), `format_document` (the pages as they
would be embossed), `emboss_bytes` (the Generic driver's job, or a named embosser model's, with a banner page when asked, an Interpoint 55 through
its own dot rendering as in the program), `list_tables`, `list_templates`, `list_embossers`, `undo` and `redo`; and
resources for the document, the commands, the tables, the templates and the embossers.

### Driving the running program

The same tools can work on the documents you have open in BrailleCraft itself, with three more: `screenshot` (a
picture of the program's windows), `key` (a key pressed in the program, with Ctrl, Shift and Alt) and `click` (a
click, or a drag with `to_x` and `to_y`, as when a tab is moved along the tab bar), plus `list_documents` (each
open document with its tab's close button, where the system has one) and `activate_document`. Turn the server on in the program with **Global, MCP Server** (run it now,
the port, and whether it starts with the program), or start the program with `braillecraft-desktop --control 7991`;
then connect the agent to it:

```
claude mcp add braillecraft -- braillecraft-cli mcp --connect 7991
```

The program listens on 127.0.0.1 only and writes a key file, `control-7991.key`, in its settings folder; the
command-line program reads it from there (or from `BRAILLECRAFT_CONTROL_KEY`) and sends it with every request, so
only programs run by you on this computer reach the channel. Every request runs in the program as a menu command
does: a change an agent makes is one undo step, and the status line follows it. `new_document` and `open_document`
with `"autosave": false` make a document of the agent's own that autosave never writes. A command that opens a dialog is
started and answered at once; the agent then reads the dialog with `screenshot` and answers it with `key` and
`click`, which press real keys and buttons in whichever window has the focus (on macOS the system asks once to allow
BrailleCraft to control the computer, and `screenshot` needs Screen Recording for it). The web build has no server:
a web page cannot listen for connections, and its MCP Server item says so.

## Downloads

The repository is [github.com/BlindCraftTeam/braillecraft](https://github.com/BlindCraftTeam/braillecraft). Every push
to main runs the Build workflow. Open the repository on GitHub, then **Actions**, then the newest run of
**Build**, then the **Artifacts** list at the end of the run summary:

| Artifact | What it holds |
|---|---|
| `braillecraft-windows-installer` | The Windows installer (setup.exe), which asks whether to install for everyone (with an administrator) or just for you (no administrator needed): the program, the braille fonts for every program, the JAWS scripts, the NVDA add-on, Start menu and desktop shortcuts, and the .dxp and .dxb file types with Open, Print and Emboss; an earlier BrailleCraft installed by the .msi of 0.1 or 0.2 is removed first. An update keeps the parts you chose, removes the ones you untick and clears away the files of the version before; with BrailleCraft open it asks you to close it. Beside it a .zip of the same program to run without installing (it loads its braille fonts itself). |
| `braillecraft-macos-installer` | A disk image (.dmg) with BrailleCraft.app, one universal application for Apple Silicon and Intel Macs (macOS 11 or later), beside `BrailleCraft.voprefs` and the VoiceOver key notes. Drag the application to Applications. |
| `braillecraft-linux-packages` | A .deb (Debian, Ubuntu), an .rpm (Fedora and others), a Flatpak bundle and an AppImage that runs without installing; each carries the Orca script in its `orca` folder. With the .deb or .rpm, KDE's file manager has Print and Emboss in the menu of a .dxp or .dxb file. |
| `braillecraft-arch-package` | The Arch Linux package (.pkg.tar.zst): install it with `sudo pacman -U` and the file name, which brings in what it needs from Arch's own repositories. |
| `braillecraft-desktop-<system>` | The program as a plain folder, for trying it without an installer. |
| `braillecraft-web` | The web build, to serve from any web server. |

The builds are not signed yet. Windows SmartScreen asks before the first launch ("More info", then "Run anyway"), and
macOS asks too (System Settings, Privacy and Security, "Open Anyway").

## Building

```
packaging/python-runtime.sh "$HOME/braillecraft-python"
export PYO3_CONFIG_FILE="$HOME/braillecraft-python/pyo3.txt"
cargo build --release -p bc-desktop
```

builds the desktop program, with Rust 1.95 or later, CMake and a C++ compiler. On Linux, `packaging/linux/install.sh`
builds it and installs it for you alone, with no administrator.

The [user manual](manual) comes with the program as .docx, .epub, .html, .brl and .md. Its text has one file for each
chapter, in `manual/chapters`; `tools/manual/build_docx.py` makes the book for Word from them with WordCraft, and
`tools/manual/build_books.py` the others, the braille one with BrailleCraft itself.

The guides for contributors:

- [Building BrailleCraft](docs/building.md): what each system needs, the tests, the installers.
- [Translation tables](docs/translation-tables.md): how a table is written, and how a language is added.
- [Interface languages](docs/interface-languages.md): the menus, dialogs and messages in another language.
- [Adding an embosser](docs/embossers.md).
- [Hosting the web version](docs/self-hosting.md) on a server of your own.

## Layout

| Path | What it is |
|---|---|
| `crates/bc-core` | The core library: documents, the translation engine and its table compiler, page layout, file formats, printing and embossing data. No user interface. |
| `crates/bc-desktop` | The desktop program (wxWidgets through wxDragon): main window, menus, dialogs, translated line, status line. Builds `braillecraft-desktop`. |
| `crates/bc-web` | The core for the browser (WebAssembly). |
| `crates/bc-ocr` | Text recognition of scanned PDF pages and picture files: the page drawn by craft-pdf, its words read by the ocrs engine. |
| `crates/bc-web-ocr` | bc-ocr as the web build's own module, loaded into a worker only for a PDF with scanned pages or a picture. |
| `crates/bc-web-indesign` | indd-utils as the web build's own module, loaded only for an InDesign file (.indd, .indt). |
| `ui-web` | The web interface: menus and dialogs generated from the desktop program's tables. |
| `ui-native` | The desktop dialogs as XRC resources. |
| `tables` | The translation tables in BrailleCraft's own source format, with `index.tsv` and `languages.tsv`. |
| `templates` | The document templates, and `tocdef.txt`, the contents styles of the Table of Contents. |
| `embossers` | The embosser models. |
| `samples` | The sample documents that come with the program (written by `tools/samples/make_samples.py`). |
| `help` | The help: its pages, contents (`contents.hhc`), index (`index.hhk`) and search list (`search.json`, written and checked by `tools/help/build_help.py`), and the web build's help viewer (`index.html`). |
| `ui/fonts` | The braille and SimBraille screen fonts ("BrailleCraft North American", "BrailleCraft Sim North American"), one pair per braille encoding; encodings that show the same cells share a pair. |
| `scripts/jaws` | The JAWS scripts. |
| `scripts/nvda` | The NVDA add-on (packed by `tools/nvda/make_addon.py`). |
| `scripts/voiceover` | The VoiceOver scripts for macOS (compiled, with `BrailleCraft.voprefs`, by `tools/voiceover/build.py`; `test.py` beside it checks on a Mac what each key speaks). |
| `scripts/orca` | The Orca script for Linux, with its installer. |
| `packaging` | Icons and the installers for Windows, macOS and Linux; `packaging/word` holds the Word add-in's macro source and the script that builds it (`make_dotm.py`). |
| `manual` | The user manual in its five formats, with its chapters, pictures and fonts (made by `tools/manual`). |
| `docs` | The guides for contributors. |
| `tools` | The generators for menus, dialogs, fonts, icons, templates, language lists and the web tables. |
| `vendor/wxdragon-sys` | wxDragon's wxWidgets binding with what BrailleCraft needs added: printing, the drawn editing window with its text for screen readers on each system (UI Automation, the macOS accessibility interface, ATK), the Cursor Locator, About box texts a screen reader reaches by Tab, and F1 and the help page for systems without a browser engine. The list is in `CHANGES-BrailleCraft.txt`. |
| `vendor/pdf-extract` | The PDF text reader, with marked content, font descent and figures reported for PDF import. The list is in `CHANGES-BrailleCraft.txt`. |
| `vendor/pdfcraft-ocr` | PdfCraft's integration of the ocrs engine, trimmed to what BrailleCraft uses. The list is in `CHANGES-BrailleCraft.txt`. |
| `packaging/models` | The text recognition models' attribution and licence (CC BY-SA 4.0); `packaging/ocr-models.sh` gets the models. |
| `.github/workflows/build.yml` | Builds, tests and packages everything on every push to main. |

## Notes

- Large documents: a textbook of 1,500 pages (6 MB of Markdown) opens in about 2 seconds and lays out in about 1
  second; the import, the layout, the translation and the editing window read the text in windows rather than
  holding copies of it, so the whole program stays near 200 MB with such a book open, and the batch command line
  translates it to BRF in under 300 MB. A test in the core crate makes a book of that size and holds every pass to a
  bound. The web build keeps the same passes under the browser's memory ceiling.
- Commits carry the author's name only, with no generated-by or co-author lines.

## License and credits

BrailleCraft is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Copyright (c) 2026 BlindCraft Team and the BrailleCraft contributors. Required notices are in [NOTICE](NOTICE).

The BlindCraft name is a trademark of the BlindCraft Team and is not covered by the license above; its terms are in
[docs/brand/LICENSE-brand.txt](docs/brand/LICENSE-brand.txt). A modified version may say, in plain text, that it is
based on BrailleCraft by the BlindCraft Team.

Third-party parts (wxWidgets, wxdragon and the libraries they carry, the bundled Python runtime) keep their own licenses, listed in
[NOTICE](NOTICE). The braille fonts and the translation tables are part of BrailleCraft under the license above.
