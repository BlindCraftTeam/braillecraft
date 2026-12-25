# Adding an embosser

The embosser models are in one text file, `embossers/embossers.txt`. The desktop program and the web build read it
when they start, so nothing has to be built after a change.

## Try it without changing BrailleCraft

On the desktop, put the model in a file of your own, `myembossers.txt`, in the `embossers` folder beside the program. A
model there with the name of a shipped one takes its place.

## A model

```
"My Embosser 40"
{
  Driver = "Emb_GenericEmbosserDriver"
  MaximumCells = 42
  MaximumLines = 27
  CanDoInterpoint
  EndofPage = 1
  HelpPage = "My_Embosser.htm"
  Form "11_w" = 115 x 110 ; SinglePage ; 42 x 27 ; 40 x 25
  Form "A4"   =  83 x 117 ; SinglePage ; 33 x 29 ; 30 x 27
}
```

- The name in quotes is what Global, Embosser Setup shows. Several names, one on a line, can share one model.
- A line with a name alone turns something on. `CanDoInterpoint` means the embosser can emboss both sides of a sheet.
- A line with `=` gives a number or a text.
- What a model does not say, it takes from the model named "Generic", the first in the file.

A `Form` is a paper size:

1. its name;
2. its width and length in tenths of an inch: `115 x 110` is 11.5 by 11 inches;
3. `SinglePage`, or `DoublePage` for a sheet folded in two pages;
4. the most cells and lines that fit;
5. the cells and lines BrailleCraft suggests.

The top of `embossers.txt` describes every kind of line, with the margins, the serial port settings and what a model
can do with tactile pictures.

## The driver

The driver is the way BrailleCraft talks to the embosser. Start from a model of the same maker, as its settings are
probably nearly right. With no such model, start from "Generic", which sends the braille as plain braille ASCII with
line and page ends; most embossers print that.

`crates/bc-core/src/emboss.rs` makes what is sent. An embosser with its own commands for the page size or the number of
copies needs its part there, or an `InitSequence` line when the commands never change.

## Check it

1. Start BrailleCraft and choose the model in Global, Embosser Setup.
2. Emboss one of the documents in `samples`, first **to a file**, and compare that file with what the embosser's manual
   asks for.
3. Then emboss it on paper. Check the first and last line and cell of a page, that the second page starts where it
   should, and both sides of a sheet with interpoint.

## Its help page

Write `help/embossers/my_embosser.htm`: the name `HelpPage` gives, in small letters. Add it to `help/contents.hhc` and
`help/index.hhk`, and run `python3 tools/help/build_help.py`. A test checks that every model's page is there.

When you send the change, say which embosser and firmware you tried it with, and what you embossed.
