# Chapter 20. Embossing

An embosser is a printer that makes raised dots. BrailleCraft knows {embossers} models; [Appendix F](#appendix-f-embossers) lists them. You tell BrailleCraft about yours once. After that, embossing is as easy as printing.

## Setting up your embosser

<!-- index: embosser!setting up; Global menu!Embosser Setup -->
1. Load paper in the embosser, connect it and turn it on.
2. Choose **Global, Embosser Setup**.
3. Choose **New**.
4. At **Embosser Model**, choose yours.
5. At **Setup Name**, type a name you will know again.
6. Under **Output Options**, choose how it is connected. The next section helps.
7. Choose **OK**.
8. Back in the first dialog, choose the paper at **Form**, and check the characters per line and lines per page.
9. Choose **OK**. New documents now use this embosser.

![The Embosser Setup sheet, open at the General tab. Embosser Model is Enabling Juliet 120 V5, and Setup Name is Classroom embosser. Under Output Options are Send to Printer, Write to Port, Write to File, which is chosen, and Send to Network with an address and the port 9100. Below are the greyed Serial settings. The other tabs are Device Settings, TranSend SE and Advanced.](../images/embosser-sheet.png "The setup sheet of an embosser")

Table: How the embosser is connected
| Connection | Choose | Good to know |
|-----|----|--------|
| USB, with a printer driver installed | **Send to Printer** | Install the maker's driver first, and pick the printer in the list |
| Network or Wi-Fi | **Send to Network** | Type the address the embosser shows in its menu. The port is 9100 for most |
| Serial cable, or a USB serial adapter | **Write to Port** | Set the baud rate and the rest as the embosser's manual says |
| Bluetooth | **Write to Port** | Pair it in the system's Bluetooth settings first |
| None, or another computer | **Write to File** | BrailleCraft makes an `.ebf` file you can send to the embosser later |

The **Device Settings** tab has what is special to your model. For an Index embosser, choose the **Embosser Version** there. Leave the **Advanced** tab alone, unless the embosser's manual tells you to change something.

> **Note.** ViewPlus embossers use the driver of their maker, so they have **Send to Printer** only.

## Choosing the embosser for a document

<!-- index: embosser!for one document; interpoint; double-sided braille -->
A new document takes the embosser and the page of **Global, Embosser Setup**. To change them for one document, press Ctrl+F11 for **Document, Embosser Setup**.

![The Document Embosser Setup dialog. The list Brailler Device has No Target Embosser and Classroom embosser, which is chosen. Below are the Form, Letter (8.5 by 11 inches), 35 characters per line, 25 lines per page, a top margin and a binding margin of 0, and the check boxes Emboss in Interpoint, Emboss Banner Page and Interline Print.](../images/document-embosser.png "Document, Embosser Setup")

- **Emboss in Interpoint** embosses both sides of the sheet, if your embosser can.
- **Binding margin in characters** leaves room for holes or a comb.
- **Emboss Banner Page** makes a page before the first copy with the name of the document, the date and the time. It helps to keep jobs apart.

## Embossing a document

<!-- index: embossing; File menu!Emboss -->
1. Go to the braille document.
2. Press Ctrl+E for **File, Emboss**.
3. Set the number of copies and the pages.
4. Choose **OK**.

![The Emboss dialog. It has Copies, 1, and a Page range with the choices All, Current page, Selection, Braille page number(s) and Page sequence number(s). Below it names the Brailler Device, Classroom embosser, and the Form, Letter (8.5 by 11 inches).](../images/emboss-dialog.png "File, Emboss")

A window shows the page that is being sent, and **Cancel** there stops the job. Pages already in the embosser's own memory still come out.

Emboss one page before a whole book. Check that the lines are complete, that the top of the page is right and that both sides line up.

## When the embossing is wrong

<!-- index: embosser!problems -->
Table: Problems and what to try
| What you see | What to try |
|-----|--------|
| Nothing happens | Check the cable or the address, and that the embosser is on line. Look at Output Options |
| The wrong dots | Check the Embosser Model, and the Embosser Version on Device Settings |
| Lines run over to the next line | The characters per line are more than the paper or the embosser holds |
| The text creeps down the page | The Form is not the paper that is loaded |
| Letters are missing on a serial cable | Check the baud rate and the handshaking |
| A picture is missing | Look in [Appendix F](#appendix-f-embossers) whether the model embosses pictures |
