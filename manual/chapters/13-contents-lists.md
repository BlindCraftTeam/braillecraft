# Chapter 13. Making a Table of Contents

BrailleCraft makes the contents list of a braille book from its headings, with guide dots and page numbers.

## Before you start

<!-- index: table of contents!making; contents list; Layout menu!Generate Table of Contents -->
The entries come from text in the heading styles `h1.`, `h2.` and `h3.` So give the headings their styles in the print document, then translate it. The contents list is made in the **braille** document, because only there the braille page numbers are known.

## Making the list

1. In the braille document, put the cursor where the list should stand, usually after the title page.
2. Choose **Layout, Generate Table of Contents**.
3. Under **Style to Use**, choose the format, such as **BANA Textbook**. The choice **Custom** lets you set everything yourself.
4. Set **Include Levels One Through**. With 2, the list has main headings and the headings under them.
5. Choose **OK**.

![The Generate Table of Contents dialog. Style to Use is set to BANA Textbook, and Include Levels One Through to 99. Below are greyed settings for margins and runovers of a single level and of several levels, the boxes for the centred heading and the column headings in braille, Character for Guide Dots, Place Numbers, Use, and End Codes.](../images/contents-dialog.png "Layout, Generate Table of Contents")

The page numbers already allow for the pages the list itself takes.

## When the book changes

<!-- index: table of contents!updating -->
Run the same command again. The new list takes the place of the old one, wherever the cursor is.

If you translate the print document again, the new braille document has no list yet, so make it there as the last step.

## Choosing the numbers

With **Custom**, the box **Use** offers braille page numbers or print page numbers. **Centered Heading**, **Left Column Heading** and **Right Column Heading** hold the words above the list. They are typed as braille.
