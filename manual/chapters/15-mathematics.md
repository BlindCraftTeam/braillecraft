# Chapter 15. Mathematics

BrailleCraft writes mathematics in UEB, in Nemeth Code, and in the mathematics codes of many other languages. The template you start from decides which.

- For mathematics in UEB, use any UEB template.
- For Nemeth Code inside UEB text, use **English (UEB) - BANA with Nemeth**.

## Bringing mathematics in

<!-- index: mathematics!opening; formulas; LaTeX files; MathType; Word documents!equations -->
Often the formulas are already in a file. These come in as mathematics by themselves:

- equations in Word documents, those of the old Equation Editor and MathType too
- LaTeX files
- formulas between dollar signs in Markdown files
- MathML, in its own files and in EPUB books, web pages and DAISY books
- formulas in PowerPoint and OpenDocument files

AsciiMath is a simple way to type mathematics in any text editor: `x^2`, `(a+b)/2`, `sqrt(x)`. Save it in a file with the ending `.asciimath`, and open that.

## Writing mathematics yourself

<!-- index: mathematics!writing; Layout menu!Math Codes; fractions; roots; exponents -->
Type the signs you have on the keyboard, and use **Layout, Math Codes** for the rest. An item that is a pair goes around the text you select.

To write a half as a fraction:

1. Type `1` and select it.
2. Choose **Layout, Math Codes, Fraction**. The codes `[fs]1[fl][fe]` now stand in the text.
3. Move past `[fl]` and type `2`.

Table: Mathematics in codes
| You want | You write |
|-----|-------|
| One half | `[fs]1[fl]2[fe]` |
| x squared | `x[ps]2[pe]` |
| a with the index 1 | `a[bs]1[be]` |
| The square root of x | `[sqrts]x[sqrte]` |
| The cube root of x | `[ixrts]3[ixrtd]x[ixrte]` |

Use the real minus sign, multiplication sign and the like. They are in the **Code List**, F5, under the category **Math**. In the formatted view, a fraction shows with its line, and a power stands raised.

## Nemeth Code

<!-- index: Nemeth Code -->
In the template with Nemeth, select each formula and give it the style `math`. BrailleCraft then puts the opening and closing Nemeth Code indicators around it and translates the formula in Nemeth. For longer passages, the style `math-NLE` closes the passage on a line of its own. The samples *Math in UEB* and *Math in Nemeth* show both codes.

![A print document with the heading Fractions, Powers and Roots. Each formula stands between the signs that open and close Nemeth Code, such as 1/5+3/5=4/5 and the area of a circle.](../images/nemeth-print.png "Mathematics in a print document, for Nemeth Code")

![The same page translated. Lines of braille cells show the text in UEB and each formula in Nemeth Code between its opening and closing indicators.](../images/nemeth-braille.png "The braille, with Nemeth Code inside UEB text")

## Checking mathematics

A small mistake changes the meaning of a formula. Compare the braille with the print, formula by formula, or ask someone who knows the code to read it.
