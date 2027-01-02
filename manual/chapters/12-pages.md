# Chapter 12. Pages and Page Numbers

This chapter is about the page itself: its size, its numbers, the lines at its top and foot, and what stays together on it.

## The size of the page

<!-- index: page size; cells per line; lines per page; Document menu!Embosser Setup -->
A braille page is measured in cells across and lines down. Forty cells by twenty-five lines is common in the United States, on paper 11.5 by 11 inches.

Set it in **Document, Embosser Setup**, or press Ctrl+F11. Change **Characters per line** and **Lines per page**. This works without an embosser too. When you choose **OK**, the document is laid out again on the new page.

A print document has a page size of its own, in **Document, Printer Setup**.

## Page numbers

<!-- index: page numbers!placing; Document menu!Page Numbering; print page numbers -->
A braille book often has two numbers on a page: the number of the braille page, and the number of the page in the print book. BrailleCraft calls the second one the *reference* page number.

![The Page Numbering dialog. Four rows of choices, Page Numbering for Even Pages and for Odd Pages and Reference Page Numbering for Even Pages and for Odd Pages, each offer None, Upper Left, Upper Right, Lower Left and Lower Right. The braille numbers are at Lower Right and the reference numbers at Upper Right. Below is the box First page number to display.](../images/page-numbering.png "Document, Page Numbering")

**Document, Page Numbering** sets the corner for each, on even and on odd pages. The two cannot share a corner. To leave the number off the first page, type 2 at **First page number to display**.

To start the count at another number, put the cursor where that page begins and choose **Layout, Set Page Number**. Choose **Roman** for the pages before the first chapter, and **Arabic** for the book itself.

## Print page numbers

<!-- index: print page numbers!marking; reference page; Layout menu!Page Codes -->
A student who uses the braille book in class needs to find page 47 when the teacher says so. Mark where each print page begins:

1. Put the cursor at that place.
2. Press Alt+Enter.
3. Type the print page number and a space after it.

When the new print page begins in the middle of a braille page, a line of dots 3-6 with the number shows the place. The number stands in the corner too. When one print page fills several braille pages, the later ones get a letter before the number: 47, a47, b47.

Files such as EPUB and Word can bring these numbers with them. See **Print Page Breaks** in [Chapter 5](#chapter-5-opening-files).

## Headers and footers

<!-- index: running heads; headers and footers; Layout menu!Header -->
A header is a line that stands at the top of each page, such as the title of the book.

1. Put the cursor at the start of the document.
2. Choose **Layout, Header**.
3. Type the text and choose **All Pages**, **Odd Pages** or **Even Pages**.

![The Header dialog with the box Header text and the choices All Pages, Even Pages, Odd Pages and No Header.](../images/header-dialog.png "Layout, Header")

To stop it from some page on, go there and choose **No Header**. **Layout, Footer** does the same for the last line of the page.

## Starting a new page

<!-- index: new page; page breaks; Ctrl+Enter key -->
Press Ctrl+Enter to start a new page. BrailleCraft fills each page and begins the next by itself, so you need this only where a page must begin, as for a new chapter.

## Keeping text together

<!-- index: block protect; keeping text together; Layout menu!Page Codes -->
A short table or a verse should not be cut in two by the end of the page. Select it and choose **Layout, Page Codes, Block Protect**. If it does not fit, all of it goes to the next page. The heading and list styles do this already.

## A title page

<!-- index: title page; vertical centring -->
To centre the text of a page from top to bottom:

1. Type the title page, and press Ctrl+Enter after it.
2. Select the text and the page break.
3. Choose **Layout, Page Codes, Vertical Centering**.

Give each line the style `tp.title.` or `tp.general.` to centre it across the page as well.

## Words at the end of the line

<!-- index: hyphenation; Document menu!Hyphen Table -->
Braille words are usually not divided. **Document, Hyphen Table** decides whether a line may break after a dash, after a hyphen that is already in a word, or, in French, between syllables.
