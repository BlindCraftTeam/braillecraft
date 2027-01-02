# Chapter 16. Tactile Pictures

BrailleCraft makes raised-dot pictures from drawings and puts them in a document. An embosser that can emboss graphics brings them out on the page.

## Choosing a picture

<!-- index: pictures!choosing; tactile graphics -->
Fingers cannot read everything eyes can see. The best pictures are simple: thick lines, few shapes, no shading and plenty of space. Ask first whether the reader needs the picture at all, or whether a good description says more.

Leave words out of the picture, because print letters made of dots cannot be read by touch. Write the words in braille above or below it.

## Adding a picture

<!-- index: pictures!adding; Layout menu!Picture -->
1. Put the cursor where the picture should stand.
2. Choose **Layout, Picture, Add** and pick an image: PNG, JPEG, SVG, GIF, BMP or TIFF.
3. In the **Picture from Image** dialog, change the settings until the preview is clear.
4. Choose **OK**.
5. Type a description of the picture. Screen readers give it, and so does the status line.

![The Picture from Image dialog. At the top are Dot resolution, 2.5 mm, Width in cells, 40, Raise dots darker than, 50 percent, and the check box Raise the light parts instead. A line says 40 cells by 18 lines, 26% of the dots raised. The preview below shows a chart with four bars of raised dots.](../images/picture-dialog.png "A bar chart in the Picture from Image dialog")

Table: Settings in Picture from Image
| Setting | When to change it |
|----|-------|
| **Dot resolution** | A smaller distance between dots shows finer detail |
| **Width in cells** | To make the picture smaller |
| **Raise dots darker than** | Lower it when thin or pale lines are missing. Raise it when shading fills the picture |
| **Raise the light parts instead** | For light lines on a dark background |

You can read the preview with the arrow keys on a braille display, a line of cells for each row.

![A braille document with the bar chart in it, drawn as raised dots across the page. The status line gives its description, bar-chart, and its size, 40 cells by 18 lines.](../images/picture-page.png "The picture in a braille document")

## Placing a picture

<!-- index: pictures!aligning -->
Put the cursor on the picture and open **Layout, Picture** again. You can align the picture to the left, the centre or the right, and change its dot resolution. Only the resolutions your embosser has are offered.

A picture that does not fit on the page goes to the next one. In interpoint it always goes on the front of a sheet, because its dots leave no room for braille on the back.

## Sending a picture to a tactile printer

<!-- index: pictures!swell paper; SVG files -->
Swell paper and other tactile printers take a drawing. Choose **File, Save as** with the type **Tactile pictures (.svg)**. Each picture in the document becomes a file, one black circle for each dot. Print it at its own size, with no fitting to the page.
