<!-- Written by tools/manual/make_appendices.py; edit that, not this. -->
# Appendix D. Codes

<!-- index: codes!list of -->
**Layout, Code List**, or F5, puts any of these in. Many take a number or a word inside the brackets, after the name: `[sk2]` skips two lines. The Code List also has accented letters, Greek letters and mathematical signs, which go in as themselves.

## Pages

Table: Codes for pages
| Code | What it does |
|--|------|
| `[cp]` | Conditional page |
| `[folds]` | Set number of fold lines for letter format |
| `[lea]` | Mark print page break |
| `[pg]` | Force new page |
| `[pnta]` | Start Arabic page numbering |
| `[pntr]` | Start Roman page numbering |
| `[pv]` | Set page numbering without page change |
| `[svgan]` | Set values for generated Arabic numbers |
| `[svgrn]` | Set values for generated Roman numbers |
| `[svles]` | Set parameters for treatment of reference page number |
| `[svpfd]` | Set page first displayed |
| `[svpnp]` | Set page number placement |
| `[svrfp]` | Set running-footer placement |
| `[svrfs]` | Set running-footer sideroom |
| `[svrhp]` | Set running-header placement |
| `[svrhs]` | Set running-header sideroom |
| `[svrlb]` | Set value for reserved lines at bottom |
| `[tld]` | Discontinue running header |
| `[tle]` | End definition of running header |
| `[tls]` | Start definition of running header |
| `[top]` | Assure top of page; conditional page eject |

## Lines

Table: Codes for lines
| Code | What it does |
|--|------|
| `[<]` | Force new line |
| `[l]` | Break line if text on line |
| `[p]` | New paragraph |
| `[pm]` | Begin paragraph (magazine-style) |
| `[sk]` | Skip line |
| `[skn]` | Skipped line nullify |
| `[sl]` | Skip line |
| `[st]` | Skip to specified line |
| `[svprg]` | Set paragraph treatment |
| `[svsbl]` | Set interline spacing |

## Tabs

Table: Codes for tabs
| Code | What it does |
|--|------|
| `[#]` | Go to tab stop, by number |
| `[>]` | Go to next tab stop |
| `[ctb]` | Clear tab stops |
| `[fr]` | Flush right |
| `[lpr]` | Restore line position last saved |
| `[lps]` | Save line position |
| `[run]` | Tab to runover point |
| `[stb]` | Set tab stop |
| `[svdac]` | Set decimal alignment character |
| `[svmts]` | Set minimum tab spacing |
| `[taa]` | Tab to position on same line |
| `[tab]` | Tab to position on same or next line |
| `[tas]` | Tab or space |

## Mathematics

Table: Codes for mathematics
| Code | What it does |
|--|------|
| `[be]` | Base (subscript) end |
| `[bline]` | Baseline/multipurpose indicator |
| `[bs]` | Base (subscript) start |
| `[e]` | Expression modified by directly over/under super/subscript |
| `[ecane]` | Cancellation end |
| `[ecans]` | Cancellation start |
| `[enclis]` | Enclosed list prefix |
| `[eqvn]` | Equivalent to number prefix |
| `[evb]` | Extended vertical bar |
| `[fe]` | Fraction end |
| `[fl]` | Fraction line |
| `[fs]` | Fraction start |
| `[fte~]` | Verbal passage end |
| `[fte~b]` | Bold verbal passage end |
| `[fte~i]` | Italic verbal passage end |
| `[fte~u]` | Underline verbal passage end |
| `[fts~]` | Verbal passage start |
| `[fts~b]` | Bold verbal passage start |
| `[fts~i]` | Italic verbal passage start |
| `[fts~u]` | Underline verbal passage start |
| `[i]` | Next word is grade 1 |
| `[ii]` | Next word is grade 1 (with indicator) |
| `[ixrtd]` | Index root delimiter |
| `[ixrte]` | Index root end |
| `[ixrts]` | Index root start |
| `[nr]` | New line indicated only, e.g. in binomial |
| `[one]` | Omit numeric-indicator end |
| `[ons]` | Omit numeric-indicator start |
| `[oe]` | Directly over superscript end |
| `[os]` | Directly over superscript start |
| `[pe]` | Power (superscript) end |
| `[ps]` | Power (superscript) start |
| `[rmn]` | Roman numeral indicator |
| `[sqrte]` | Square root end |
| `[sqrts]` | Square root start |
| `[tce]` | Technical context end |
| `[tcs]` | Technical context start |
| `[te]` | Technical notation end |
| `[ts]` | Technical notation start |
| `[ue]` | Directly under subscript end |
| `[us]` | Directly under subscript start |

## Computer braille

Table: Codes for computer braille
| Code | What it does |
|--|------|
| `[cap-invert]` | Inverted caps sense |
| `[cap-normal]` | Normal caps sense |
| `[cb]` | Switch to CBC |
| `[cb-&]` | Continuation indicator |
| `[cb-de]` | Down halfline (end) |
| `[cb-ds]` | Down halfline (start) |
| `[cb-ee]` | Emphasis (end) |
| `[cb-es]` | Emphasis (start) |
| `[cb-ne]` | Nemeth (end) |
| `[cb-ns]` | Nemeth (start) |
| `[cb-se]` | Shape (end) |
| `[cb-ss]` | Shape (start) |
| `[cb-t1]` | Transcriber's option symbol 1 |
| `[cb-t2]` | Transcriber's option symbol 2 |
| `[cb-ue]` | Halfline Up (end) |
| `[cb-us]` | Halfline Up (start) |
| `[cbi]` | Switch to CBC with indicator |
| `[cbn]` | Switch to CBC without indicator |
| `[cs]` | Use countable spaces |
| `[cs-off]` | Don't use countable spaces |
| `[tx]` | Resume normal text translation |
| `[txi]` | Resume normal text translation, with indicator |
| `[txn]` | Resume normal text translation, without indicator |
| `[wb]` | Resume normal word breaking |
| `[wb-cb]` | Use CBC word breaking |

## Everything else

Table: Other codes
| Code | What it does |
|--|------|
| `[/]` | Universal Null Command |
| `[:]` | Word grouping start |
| `[;]` | Word grouping end |
| `[atx]` | ASCII is all text |
| `[caplv]` | Set capital letter indication level |
| `[cz]` | Switch to computer 'grade 0' braille |
| `[d~]` | Direct braille followed by a space |
| `[ee~]` | Style (element) end |
| `[eng]` | English-language |
| `[es~]` | Style (element) start |
| `[fl-lifg]` | Foreign language is Latin, Italian, French, or German |
| `[fl-none]` | Disable foreign language treatment |
| `[fl-span]` | Foreign language is Spanish |
| `[ftlv]` | Set emphasis indication level |
| `[g1]` | Switch to grade 1 |
| `[g2]` | Switch to grade 2 |
| `[hde]` | Center text, end |
| `[hds]` | Center text, start |
| `[hi]` | Hierarchy initialization |
| `[hl]` | Hierarchy level |
| `[idle]` | Idle code (for pass-through) |
| `[ifbrl]` | Next word or code for braille documents only |
| `[ifprt]` | Next word or code for print documents only |
| `[ind]` | Set left margin (on new line) |
| `[inm]` | Set left margin (without new line) |
| `[iq]` | Informatique |
| `[kbe]` | Character block-protect end |
| `[kbs]` | Character block-protect start |
| `[ki]` | Enable/disable block break at forced line end |
| `[kpe]` | Line block-protect, end |
| `[kpf]` | Line block-protect, end all |
| `[kps]` | Line block-protect, start |
| `[lec]` | Set reference page number |
| `[led]` | Discontinue reference page number |
| `[lnb~]` | Language switch - basic |
| `[lng~]` | Language switch |
| `[mec]` | Next word is continued guideword footer |
| `[meg]` | Next word is guideword footer |
| `[mfce]` | Major format context end |
| `[mfcs]` | Major format context start |
| `[pi]` | Include graphics picture from file (obsolete) |
| `[ptye]` | Poetry mode (indented runover) end |
| `[ptys]` | Poetry mode (indented runover) start |
| `[q~]` | Direct braille |
| `[remw]` | Remove following word |
| `[rfd]` | Discontinue running footer |
| `[rfe]` | End definition of running footer |
| `[rfs]` | Start definition of running footer |
| `[rm]` | Set right margin |
| `[rpe]` | End text for table of contents |
| `[rps]` | Start text for table of contents |
| `[sc]` | Skip lines conditionally |
| `[sd]` | Force even/odd page |
| `[svant]` | Set value for anticipation of headers and page numbers |
| `[svlma]` | Set value of left margin adjustment |
| `[swa]` | Swahili language |
| `[tne]` | Transcriber's note end |
| `[tns]` | Transcriber's note start |
| `[vce]` | Vertical centering end |
| `[vcs]` | Vertical centering start |
| `[vrn~]` | Select translation variation |
| `[vse]` | Visibility suppression end |
| `[vss]` | Visibility suppression start |
| `[wb-no]` | Suspend all word breaking |
| `[xcs]` | Cancel capitalized word sequence |
| `[ypr]` | Style properties |
| `[-]` | Assisted hyphen |
| `[']` | Hard space |
