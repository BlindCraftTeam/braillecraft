# Interface languages

BrailleCraft's menus, dialogs and messages are written in English and can be shown in any language that has a catalog:
one text file, `tables/ui/TAG.po`, where TAG is the language's tag (`de`, `pt-BR`). It is an ordinary gettext catalog,
so any editor for `.po` files opens it, and so does a plain text editor. The desktop program and the web page use the
same file, and nothing has to be built after changing it.

## Add a language

1. Start its catalog. This writes `tables/ui/de.po` with every text of the program:

   ```bash
   python3 tools/ui/make_catalog.py de
   ```

2. Fill in the two names in its header, the language's own name and its English one:

   ```po
   "X-Native-Name: Deutsch\n"
   "X-English-Name: German\n"
   ```

3. Translate. Each `msgid` is the English text and the `msgstr` after it is the translation. The program shows the
   English for a text whose `msgstr` is empty or which is marked `#, fuzzy`, so a catalog can be used before it is
   finished.
4. Run the command of step 1 again. It says what is wrong and how many texts are translated, and it adds the texts the
   program has gained since.
5. Start the program and choose the language in Global, Internationalization.

A language for one country, such as `pt-BR`, is laid over the catalog of `pt` when there is one: it needs only the
texts that differ.

## Rules for the texts

- **Places for values.** `{name}`, `{}` and `%d` stand for something the program puts in, a file's name for example.
  Keep them exactly as they are. Those with names may stand in another order; `{}` are filled from first to last.
- **The letter for Alt.** The `&` stands before the letter that chooses the item with Alt. Put it before a letter of the
  translation, a different one for each item of a menu or dialog. `&&` is an ampersand that is shown.
- **Line ends.** `\n` at the start or the end of a text stays there.
- **Length.** The dialogs keep their places, so a much longer text can be cut off. Start the program with
  `BC_LAYOUT_CHECK=report.txt`: it writes down every text that does not fit and every control that covers another.
- **Shortcuts** and the endings of file types are not in the catalog; the program adds them.

## What stays in English

Names of translation tables, templates, styles and courses are part of their files. The details of a table's own
errors, and the crash report, are for whoever repairs them. The help is written in English.

## Screen readers

The scripts for JAWS, NVDA, Orca and VoiceOver find the status line, the document window and some dialogs by their
words. While the language is not English the program writes those words to `ui-words.ini` in its settings folder, and
the scripts read them there. A translator has nothing to do for this.

## Texts in the code

A text that is shown is written in the code in English, inside `tr!`:

```rust
let text = bc_core::tr!("Page {page} of {pages}", page, pages);
```

`mark!` marks a text that is looked up later, where it is shown, for example one in a constant. In the web page
(`ui-web/app.js`) the same are ``tr`Page ${page} of ${pages}` `` or `tr("text")`, and `mark("text")`. The functions that
show a message look their text up themselves. After adding or changing a text, write the list of texts again; the build
fails when it is not up to date:

```bash
python3 tools/ui/make_catalog.py
```

To find a text that was left out, make a catalog in which every text stands in ⟦brackets⟧ and choose it, "Marked", in
Global, Internationalization. A text without brackets is not looked up. Remove the file afterwards:

```bash
python3 tools/ui/make_catalog.py --pseudo tables/ui/qaa.po
```
