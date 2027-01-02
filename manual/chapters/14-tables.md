# Chapter 14. Tables

A print table uses lines and narrow columns that the eye takes in at once. A finger reads one cell after another, so a braille table has to be laid out with care. BrailleCraft can do it in several ways.

## Making a table

<!-- index: tables!making; Table menu!Create -->
1. Put the cursor where the table should stand.
2. Choose **Table, Create**.
3. Set **Total Rows** and **Total Columns**, and count the heading row in.
4. Set how many of them are **Header rows** and **Header columns**.
5. Leave the type at **Table: [Automatic]** and choose **OK**.

![The Table Properties dialog. The list Table type holds Unrelated Columns, Matrix, Table: [Automatic], which is chosen, Table: Columnar, Table: Stairstep and Table: Listed. Below are X/Y (Row/Column) Swap set to Do Not Swap, and the numbers Total Rows 3, Total Columns 4, Header rows 1 and Header columns 1.](../images/table-properties.png "Table, Create opens the Table Properties dialog")

The cursor goes to the first cell. Type, and move on with Tab.

Table: Keys inside a table
| Key | Where it goes |
|-----|-------|
| Tab | The next cell. After the last cell, out of the table |
| Shift+Tab | The start of this cell, then the cell before |
| Alt+Right and Alt+Left Arrow | The next or previous cell of the row |
| Alt+Down and Alt+Up Arrow | The cell below or above |

![A print document with a small table titled The three longest rivers. Its columns are River, Continent, Miles and Kilometers, and its rows are for the Nile in Africa and the Amazon in South America.](../images/table-print.png "A table in a print document")

![The same table after translation, in braille cells. The columns stand side by side with a line of cells under each column heading, and guide dots lead from a short entry to the next column.](../images/table-braille.png "The same table in braille, laid out in columns")

## Ways to lay out a table

<!-- index: tables!layouts of; stairstep table; listed table; linear table -->
Table: The layouts of a braille table
| Layout | How it reads | Good for |
|---|------|-----|
| Automatic | BrailleCraft takes the first one that fits | Most tables |
| Columnar | Columns side by side, as in print | Few columns with short entries |
| Stairstep | Each column starts two cells further in, on a new line | Long entries |
| Listed | Each entry with its column heading before it | Many columns |
| Linear | Each row as a paragraph | Tables with much text |
| Two-Page | The columns spread over two facing pages | Wide tables that must stay whole |

To try another, put the cursor in the table, choose **Table, Table Properties** and change the type. The text in the cells stays as it is.

**X/Y Swap** turns the table on its side, so that rows become columns. Do this when a table has few rows and many columns, and tell the reader in a transcriber's note.

When a table does not fit in the layout you chose, the status line says why, and the table shows as plain text until you choose another layout or a wider page.
