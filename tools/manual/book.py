"""Reads the user manual's chapters (manual/chapters/*.md) for the programs that make the book in each format.

The chapters are plain Markdown, read in the order of their file names. What is used of Markdown: #, ## and ### headings,
paragraphs, - and 1. lists, **names of things on the screen**, *emphasis*, `codes and keys typed`, [links](#heading) and
web links, tables with a "Table: caption" line above them, pictures ![what the picture shows](../images/name.png
"caption"), ``` blocks, and > notes. A line <!-- index: entry; entry!under it --> gives the next block's index entries.
"""
import glob, os, re

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
MANUAL = os.path.join(ROOT, 'manual')
CHAPTERS = os.path.join(MANUAL, 'chapters')
NAME = 'BrailleCraft User Manual'


def slug(text):
    """The anchor GitHub gives a heading."""
    text = re.sub(r'[`*]', '', text).strip().lower()
    return re.sub(r'[^\w\- ]', '', text).replace(' ', '-')


INLINE = re.compile(r'(\*\*.+?\*\*|\*[^*\s][^*]*?\*|``.+?``|`[^`]+`|\[[^\]]+\]\([^)]+\)|<https?://[^>]+>|\\[\\`*\[\]<>|])')


def runs(text):
    """Inline Markdown as (kind, text, target) pieces."""
    out = []
    for part in INLINE.split(text):
        if not part:
            continue
        if part.startswith('**'):
            out.append(('strong', part[2:-2], None))
        elif part.startswith('``'):
            out.append(('code', part[2:-2].strip(), None))
        elif part.startswith('`'):
            out.append(('code', part[1:-1], None))
        elif part.startswith('*') and len(part) > 2:
            out.append(('em', part[1:-1], None))
        elif part.startswith('[') and '](' in part:
            label, target = part[1:-1].split('](', 1)
            out.append(('link', label, target))
        elif part.startswith('<http'):
            out.append(('link', part[1:-1], part[1:-1]))
        elif part.startswith('\\'):
            out.append(('text', part[1:], None))
        else:
            out.append(('text', part, None))
    return out


def blocks(source):
    """A chapter's blocks: dicts with a kind and what it holds."""
    lines, i, out, index, caption = source.split('\n'), 0, [], [], None

    def add(kind, **more):
        nonlocal index
        out.append({'kind': kind, 'index': index, **more})
        index = []

    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif line.startswith('<!--'):
            comment = line
            while '-->' not in comment:
                i += 1
                comment += ' ' + lines[i].strip()
            m = re.match(r'<!--\s*index:(.*?)-->', comment)
            if m:
                index += [e.strip() for e in m[1].split(';') if e.strip()]
            i += 1
        elif m := re.match(r'(#{1,4}) (.*)', line):
            add('heading', level=len(m[1]), text=m[2].strip())
            i += 1
        elif line.startswith('```'):
            code = []
            i += 1
            while not lines[i].startswith('```'):
                code.append(lines[i])
                i += 1
            add('code', lines=code)
            i += 1
        elif line.startswith('Table: '):
            caption = line[7:].strip()
            i += 1
        elif line.startswith('|'):
            rows = []
            while i < len(lines) and lines[i].startswith('|'):
                cells = [c.strip().replace('\\|', '|') for c in re.split(r'(?<!\\)\|', lines[i].strip())[1:-1]]
                rows.append(cells)
                i += 1
            widths = [len(c) for c in rows[1]]
            del rows[1]
            add('table', rows=rows, widths=widths, caption=caption)
            caption = None
        elif m := re.match(r'!\[(.*?)\]\((\S+) "(.*)"\)$', line):
            add('picture', alt=m[1], path=m[2], caption=m[3])
            i += 1
        elif line.startswith('>'):
            text = []
            while i < len(lines) and lines[i].startswith('>'):
                text.append(lines[i][1:].strip())
                i += 1
            add('note', text=' '.join(text))
        elif re.match(r'\s*(- |\d+\. )', line):
            number = 0
            while i < len(lines) and (m := re.match(r'(\s*)(- |\d+\. )(.*)', lines[i])):
                text = m[3]
                i += 1
                while i < len(lines) and re.match(r'\s+\S', lines[i]) and not re.match(r'\s*(- |\d+\. )', lines[i]):
                    text += ' ' + lines[i].strip()
                    i += 1
                number += 1
                add('item', ordered=m[2] != '- ', level=len(m[1]) // 3, first=number == 1, text=text)
        else:
            text = [line.strip()]
            i += 1
            while i < len(lines) and lines[i].strip() and not re.match(r'(#|- |\d+\. |\||>|```|!\[|<!--|Table: )', lines[i]):
                text.append(lines[i].strip())
                i += 1
            add('para', text=' '.join(text))
    for b, after in zip(out, out[1:]):
        b['keep'] = b['kind'] == 'para' and after['kind'] in ('item', 'code', 'table')
    return out


def chapter(path):
    """A chapter's text with the facts it names in braces filled in."""
    def lines(*name):
        return [l for l in open(os.path.join(ROOT, *name), encoding='utf-8') if l.strip() and not l.startswith('#')]
    facts = {'version': version(), 'languages': str(len(lines('tables', 'languages.tsv'))), 'embossers': str(sum(l.startswith('{') for l in lines('embossers', 'embossers.txt')))}
    return re.sub(r'\{(version|languages|embossers)\}', lambda m: facts[m[1]], open(path, encoding='utf-8').read())


def version():
    return re.search(r'(?m)^version = "(.+?)"', open(os.path.join(ROOT, 'Cargo.toml')).read())[1]


def files():
    """The chapters' files in the order of the book; the first is the copyright page."""
    return sorted(glob.glob(os.path.join(CHAPTERS, '[0-9]*.md')))
