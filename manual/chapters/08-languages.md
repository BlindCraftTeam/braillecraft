# Chapter 8. Languages and Braille Codes

Each language has its own rules for writing braille, and some have several. BrailleCraft keeps these rules in translation tables. This chapter tells how to choose the right ones for a document.

## The language of a document

<!-- index: translation tables; Document menu!Translation Tables; languages!of a document -->
A new document gets its language from its template. To change it:

1. Choose **Document, Translation Tables**.
2. If your language is not listed, choose its region at the top of the menu first, or **All Regions/All Languages**. Then open the menu again.
3. Choose the language. A check mark shows the one in use.

![The Document menu open at Translation Tables. The submenu begins with the regions Western Hemisphere, Europe, Asia, Africa, Pacific and All Regions/All Languages. Below are languages in alphabetical order, from Biblical language studies to Spanish, with a check mark at English/Unified (UEB).](../images/translation-tables.png "Document, Translation Tables lists the languages of a region")

The change holds for this document only, and is saved with it. [Appendix E](#appendix-e-languages-and-braille-codes) lists all the languages.

> **Note.** Styles belong to the template, not to the language. For a new document it is better to start from the template of the language than to change the language later.

## Which English?

<!-- index: English braille codes; UEB; EBAE -->
BrailleCraft has more than one code for English.

Table: Codes for English
| In the menu | What it is |
|-----|-------|
| English/Unified (UEB) | Unified English Braille, in use in English-speaking countries today |
| English/American (Pre-UEB) | The American code used before UEB |
| English/British (pre-UEB) | The British code used before UEB |
| English/Moon | The Moon alphabet of raised shapes |

Choose UEB for anything new, unless your reader asks for an older code.

## Contracted or uncontracted

<!-- index: contracted braille; uncontracted braille; grade 1 and grade 2; Document menu!Learning Tables -->
Contracted braille, also called grade 2, writes common words and groups of letters with short signs. Uncontracted braille, or grade 1, writes every letter.

- **Document, Learning Tables, Uncontracted** sets the whole document to uncontracted braille.
- **Document, Learning Tables, Fully Contracted** sets it back.

## Tables for people learning braille

<!-- index: learning tables; teaching braille; braille!learning -->
Most courses teach a few contractions at a time. A learning table uses only the contractions taught up to one step of a course, so you can write material your student can read today.

1. Choose **Document, Learning Tables**, then the course.
2. Choose the level your student has reached.
3. Press Ctrl+T to translate.

![The Document menu open at Learning Tables. The submenu has Uncontracted, then courses such as RNZFB STAR Level, S.A. Syllabus Level, UK UEB Fingerprint, NLS I.M.B.T. (UEB), TSBVI and Mangold Method, and last Fully Contracted, which is checked.](../images/learning-tables.png "The learning tables for UEB")

When the student moves on, choose the next level and translate again. The print document stays the same.

## A passage in another language

<!-- index: languages!more than one in a document; language codes -->
A document can hold several languages. Many templates have a text style for common ones, such as `French` or `Spanish` in the basic UEB template. Select the words, press F8 and choose the style.

For any language, put the codes in yourself. `[lnb~fra]` switches to French, and `[lnb]` goes back:

```
The title is [lnb~fra]Le Petit Prince[lnb] in French.
```

The short name after the wavy line is in the list in [Appendix E](#appendix-e-languages-and-braille-codes).

## A few words without contractions

<!-- index: Layout menu!Translation Codes; computer braille -->
**Layout, Translation Codes** changes the translation from the cursor on.

Table: Translation codes
| Item | Key | The text after it |
|----|---|-------|
| **Grade 0** | Alt+0 | Computer braille, letter for letter |
| **Grade 1** | Alt+1 | No contractions |
| **Grade 2** | Alt+2 | Normal contracted braille again |
| **CBC** | Alt+3 | Computer Braille Code, in the American pre-UEB tables |

End the passage with Alt+2. For one word only, put `[i]` before it: that word is written without contractions, and the next one as usual.

## Chinese, Japanese and Korean

<!-- index: Chinese; Japanese; Korean; Pinyin -->
Chinese characters typed, pasted or opened in a file are written out by their sound, as braille needs them: in Pinyin for Mandarin, in Jyutping for Cantonese, in kana with spaces between the words for Japanese, and in Hangul for Korean. The document's language decides which. **Global, Import Options** lets you choose one yourself.

Names and rare words can be read in more than one way, so have someone who knows the language read the result.
