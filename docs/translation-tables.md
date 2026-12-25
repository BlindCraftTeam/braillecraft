# Translation tables

A translation table turns print into braille, or braille back into print. Each is a plain text file, `tables/NAME.bmt`,
which the program compiles in memory when a document first uses it (`crates/bc-core/src/engine/compile.rs`). Nothing
has to be built after changing one: start the program again.

## A small table

This is a whole table. It writes the letters, the numbers with a number sign, and two contractions of English braille.
The braille is written as braille ASCII: `&` is the sign for "and", `+` the sign for "ing" and `#` the number sign.

```bmt
table "A small example"
default-char " "
writer 0
output 4

state in-word numeric

class letter "abcdefghijklmnopqrstuvwxyz"
class digit "0123456789"
class space " "
class punct ".,"
class code "\x1c\x1d\x1e\x1f"
set word-end = space | punct

char "bcdefghijklmnopqrstuvwxyz" then set in-word clear numeric
char " .," then clear in-word clear numeric

rule "a" -> "a" then set in-word clear numeric
rule "and" -> "&" when !in-word followed-by @word-end then set in-word
rule "ing" -> "+" when in-word

rule "1" -> "#a" when !numeric then set numeric
rule "1" -> "a" when numeric
rule "2" -> "#b" when !numeric then set numeric
rule "2" -> "b" when numeric

# the document's codes, passed through as they are
rule "\x1c" -> "\x1c" {word} {copy}
rule "\x1d" -> "\x1d"
rule "\x1e" -> "\x1e"
rule "\x1f" -> {cmd c}

scan flag 28
scan newline 1
scan form-feed "\x15"
scan paragraph "p"
scan trailing-blanks 1
scan format-word 28
scan format-word2 27
```

With it:

| Print | Braille |
|---|---|
| `and so` | `& so` |
| `band` | `band` |
| `sing` | `s+` |
| `12 21` | `#ab #ba` |

A test reads this table and these four lines from this page, so they stay true (`cargo test -p bc-core documented_table`).

## How a text is translated

The text is read from left to right, one character at a time.

1. The rules that start with that character are tried, the longest first, then in the order they are written.
2. A rule fits when its text matches, its state tests hold (`when`) and what comes next is right (`followed-by`).
3. The first that fits writes its output, changes the state (`then`) and takes its characters.
4. When none fits, the character's own `char` line says what is written; without a `default` it is written as it is.

A rule cannot look back. What came before is kept in **states**, switches that are on or off: "in a word", "in a
number", "in capitals". Every rule and every `char` line can test and change them.

## The lines of a table

One statement on a line. `#` starts a comment. Texts are in double quotes, with `\"`, `\\`, `\n`, and `\xNN` for a
character by its number. Characters are those of the program's character table, `tables/characters.txt`.

| Line | What it does |
|---|---|
| `table "title"` | The table's title, up to 39 characters. |
| `state name ...` | Names states, up to 128 in a table. All are off when a text starts. |
| `class name "characters"` | Names a group of characters, up to 64 groups. Classes named before it can be used in place of the text. |
| `set name = a \| b \| c` | What may come next: alternatives with `\|` between them, each a class, a `"text"`, `any` or another `@set`, one after another. |
| `char "characters" default "x" then ...` | What each of these characters writes when no rule fits, and the states it changes. Both parts can be left out. |
| `rule "text" -> "output" ...` | A rule; its parts are below. |
| `default-char " "` | What a character that is in no class is read as. |
| `scan name value` | A setting of the scanner, which prepares the text before the rules (capitals, spaces, new paragraphs). The names are in `apply_scan` in `compile.rs`. |
| `writer`, `output`, `raw`, `unknown`, `tail-extra` | How the output is written. Copy them from a table of the same direction. |

The parts of a rule, after the output, in any order:

| Part | What it does |
|---|---|
| `when name !name` | The states that must be on, and with `!` those that must be off. |
| `followed-by class` | The class the next character must have; two classes for the next two characters; `@set` for a set. |
| `then set name clear name toggle name` | The states it changes. |
| `consume n` | How many characters it takes, when that is not all it matched. |

The output can also have actions in braces between its texts, such as `{copy}` (the character itself), `{drop-space}`
and `{push name}` / `{pop name}` (keep a state and bring it back). The full list is at the top of `compile.rs`.

The end of the text counts as a space.

A document's codes, such as a new line or the start of a style, are in the text too, between the characters `\x1c` and
`\x1f`. A table has to pass them on, or they come out as braille. The four rules under "the document's codes" and the
`scan` lines above do that; every table needs them.

A mistake in a table is reported with its line: a name that was not declared, too many states, a rule for a character
in no class, or two rules that would always fit at the same place.

Many of the shipped tables name their states `s1`, `s2`... and their classes `c00`, `c01`... They work the same way;
in a table you write, use names that say what they are.

## Adding a language

You need a table for print to braille, and one for braille to print if there is one.

1. Write the tables: `tables/LANGUAGE-forward.bmt` and `tables/LANGUAGE-back.bmt`.
2. Add a line for each to `tables/index.tsv`, with a tab between the fields:
   - the **rules code** documents name the table by: six letters or digits that no other line has;
   - the **scan code**, which with the rules code names the pair;
   - the table's file name without `.bmt`;
   - the language's name.
3. Add the language to `tables/languages.tsv`, at its place in the alphabet, again with tabs:
   - the name shown in the menu;
   - its regions: any of America, Europe, Asia, Africa and Pacific;
   - its language code;
   - the rules and scan codes for print to braille, then those for braille to print;
   - the learning steps, `CODE=shown name` with ` | ` between them, or nothing;
   - the language and braille system an eBraille file names, such as `afr-Brai` and `system`.
4. Write its help page, `help/languages/CODE.htm` with the language code, and add it to `help/contents.hhc` and
   `help/index.hhk`.
5. Run `python3 tools/help/build_help.py`, then `cargo test -p bc-core`. The tests compile every table and check that
   every language has its tables and its page.

The language is then in Document, Translation Tables, on the desktop and in the web build.

Write the rules from the braille authority's published rule book, and say which one in a comment at the top of the
table. Don't copy the tables of another program unless its licence allows it.

## Hyphenation and spelling

- `tables/hyphenation` holds the hyphenation patterns, one `.hct` file for a language.
- `tables/spelling` holds the word lists of the spell check, written by `tools/spelling/convert.py`.
