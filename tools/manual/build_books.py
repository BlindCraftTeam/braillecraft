#!/usr/bin/env python3
"""Makes the user manual in Markdown, HTML, EPUB and braille (.brl) from manual/chapters/*.md.

  build_books.py [--out DIR] [md html epub brl]

With no formats named, all four are made. book.py reads the chapters; build_docx.py makes the Word document.

- Markdown: one file, its pictures in images beside it.
- HTML: one page, its pictures in images and its fonts in fonts beside it.
- EPUB: EPUB 3, a file for each chapter, with everything inside.
- Braille: 40 cells by 25 lines, translated, laid out and given its table of contents by BrailleCraft itself
  (braillecraft-cli mcp, from target/release). A picture is its description, in a transcriber's note.

The index of these books names the chapter of each entry, since their pages differ from reader to reader.
"""
import argparse, datetime, html, json, os, re, subprocess, sys, tempfile, uuid, zipfile

from book import CHAPTERS, MANUAL, NAME, ROOT, blocks, chapter, files, runs, slug, version

ABOUT = 'Write, translate, check and emboss braille on Windows, macOS, Linux and the web'
TEAM = 'BlindCraft Team'


# ---- the whole book -------------------------------------------------------------------------------------------------

class Chapter:
    def __init__(self, path, taken):
        self.name = os.path.basename(path)[:-3]
        self.blocks = blocks(chapter(path))
        for b in self.blocks:
            if b['kind'] == 'heading':
                # a heading that comes twice gets a number, as GitHub gives it
                base = slug(b['text'])
                taken[base] = n = taken.get(base, -1) + 1
                b['id'] = f'{base}-{n}' if n else base
        self.title = self.blocks[0]['text']
        self.id = self.blocks[0]['id']
        m = re.match(r'((?:Chapter|Appendix) \w+)\. (.*)', self.title)
        self.label, self.words = (m[1], m[2]) if m else (self.title, self.title)


class Book:
    def __init__(self):
        taken = {}
        everything = [Chapter(f, taken) for f in files()]
        self.front, self.chapters = everything[0], everything[1:]
        figures = tables = 0
        self.where = {}                            # a heading's id: the chapter it is in
        index = {}
        for c in self.chapters:
            here = c.id
            for b in c.blocks:
                if b['kind'] == 'heading':
                    here = b['id']
                    self.where[here] = c
                elif b['kind'] == 'picture':
                    figures += 1
                    b['number'] = figures
                elif b['kind'] == 'table' and b['caption']:
                    tables += 1
                    b['number'] = tables
                for entry in b['index']:
                    main, _, sub = entry.partition('!')
                    places = index.setdefault(main, {}).setdefault(sub, [])
                    if all(p[0] is not c for p in places):
                        places.append((c, here))
            for target in re.findall(r'\]\(#([^)]+)\)', json.dumps([{k: v for k, v in b.items() if k in ('text', 'rows')} for b in c.blocks])):
                if target not in taken:
                    sys.exit(f'{c.name}: no heading #{target}')
        fold = lambda s: (re.sub(r'\W', '', s.lower()), s)
        letters = {}
        for main in sorted(index, key=fold):
            letters.setdefault(main[0].upper(), []).append((main, index[main].pop('', []), sorted(index[main].items(), key=lambda e: fold(e[0]))))
        self.index = sorted(letters.items())


def lists(items):
    """A run of list items as nested (ordered, [(item, inner lists)])."""
    out, i = [], 0
    while i < len(items):
        level, ordered, entries = items[i]['level'], items[i]['ordered'], []
        while i < len(items) and items[i]['level'] >= level and (items[i]['level'] > level or items[i]['ordered'] == ordered):
            j = i + 1
            while j < len(items) and items[j]['level'] > level:
                j += 1
            entries.append((items[i], lists(items[i + 1:j])))
            i = j
        out.append((ordered, entries))
    return out


def grouped(source):
    """The blocks with each run of list items as one ('items', [...])."""
    out = []
    for b in source:
        if b['kind'] == 'item':
            if out and isinstance(out[-1], list) and not b['first']:
                out[-1].append(b)
            else:
                out.append([b])
        else:
            out.append(b)
    return out


def without_typeface(front):
    """The copyright page less its title and the lines on the typeface, for the books that have none."""
    return [b for b in front.blocks[1:] if 'typeface' not in b.get('text', '')]


# ---- Markdown -------------------------------------------------------------------------------------------------------

def markdown(book, out):
    lines = [f'# {NAME}', '', f'{ABOUT}.', '']

    def text(words):
        return re.sub(r'\]\(\.\./images/', '](images/', words)

    def rows(table):
        cell = lambda c: c.replace('|', '\\|')
        yield '| ' + ' | '.join(map(cell, table[0])) + ' |'
        yield '|' + ' --- |' * len(table[0])
        for row in table[1:]:
            yield '| ' + ' | '.join(map(cell, row)) + ' |'

    def add(c, source=None):
        for b in grouped(source or c.blocks):
            if isinstance(b, list):
                count = {}
                for item in b:
                    count = {k: v for k, v in count.items() if k <= item['level']}
                    n = count[item['level']] = count.get(item['level'], 0) + 1
                    lines.append('   ' * item['level'] + (f'{n}. ' if item['ordered'] else '- ') + text(item['text']))
            elif b['kind'] == 'heading':
                lines.append('#' * (b['level'] + 1) + ' ' + b['text'])
            elif b['kind'] == 'para':
                lines.append(text(b['text']))
            elif b['kind'] == 'note':
                lines.append('> ' + text(b['text']))
            elif b['kind'] == 'code':
                lines.extend(['```text', *b['lines'], '```'])
            elif b['kind'] == 'picture':
                lines.extend([f"![{b['alt']}](images/{os.path.basename(b['path'])})", '', f"Figure {b['number']}. {b['caption']}"])
            elif b['kind'] == 'table':
                if b['caption']:
                    lines.extend([f"Table {b['number']}. {b['caption']}", ''])
                lines.extend(rows(b['rows']))
            lines.append('')

    add(book.front, without_typeface(book.front))
    lines.extend(['## Contents', ''])
    for c in book.chapters:
        lines.append(f'- [{c.title}](#{c.id})')
        lines.extend(f"   - [{b['text']}](#{b['id']})" for b in c.blocks if b['kind'] == 'heading' and b['level'] == 2)
    lines.extend(['- [Index](#index)', ''])
    for c in book.chapters:
        add(c)
    lines.extend(['## Index', ''])
    links = lambda places: ''.join(f', [{c.label}](#{at})' for c, at in places)
    for letter, entries in book.index:
        lines.extend([f'### {letter}', ''])
        for main, places, subs in entries:
            lines.append(f'- {main}{links(places)}')
            lines.extend(f'   - {sub}{links(at)}' for sub, at in subs)
        lines.append('')
    path = os.path.join(out, NAME + '.md')
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(lines).rstrip() + '\n')
    return path


# ---- HTML and EPUB --------------------------------------------------------------------------------------------------

STYLE = '''@font-face { font-family: "Atkinson Hyperlegible"; src: url("fonts/AtkinsonHyperlegible-Regular.ttf"); }
@font-face { font-family: "Atkinson Hyperlegible"; font-weight: bold; src: url("fonts/AtkinsonHyperlegible-Bold.ttf"); }
@font-face { font-family: "Atkinson Hyperlegible"; font-style: italic; src: url("fonts/AtkinsonHyperlegible-Italic.ttf"); }
@font-face { font-family: "Atkinson Hyperlegible"; font-weight: bold; font-style: italic; src: url("fonts/AtkinsonHyperlegible-BoldItalic.ttf"); }
@font-face { font-family: "Atkinson Hyperlegible Mono"; font-weight: 200 800; src: url("fonts/AtkinsonHyperlegibleMono.ttf"); }
body { font-family: "Atkinson Hyperlegible", sans-serif; line-height: 1.55; overflow-wrap: break-word; }
h1, h2, h3, h4, h5 { line-height: 1.25; break-after: avoid; }
.label { display: block; font-size: 0.55em; }
code { font-family: "Atkinson Hyperlegible Mono", monospace; font-size: 0.95em; }
pre { padding: 0.7em 1em; white-space: pre-wrap; border: 1px solid; }
.note { margin: 1.2em 0; padding: 0.7em 1em; border-left: 0.3em solid; }
.note p { margin: 0; }
figure { margin: 1.5em 0; break-inside: avoid; }
figure img { max-width: 100%; height: auto; }
figcaption, caption { font-size: 0.95em; text-align: left; margin: 0.4em 0; }
table { border-collapse: collapse; margin: 1.2em 0; width: 100%; }
caption { padding-bottom: 0.4em; }
th, td { text-align: left; vertical-align: top; padding: 0.4em 0.7em 0.4em 0; border-bottom: 1px solid; }
li { margin: 0.25em 0; }
.index ul, .contents ul { list-style: none; padding-left: 1.2em; }
.index > ul, .contents > ul { padding-left: 0; }
'''

PAGE_STYLE = ''':root { color-scheme: light dark; --ink: #1a1a1a; --paper: #fff; --blue: #0b3d7a; --link: #0b4fa0; --pale: #e9f0f9; --rule: #5b7fa8; }
@media (prefers-color-scheme: dark) { :root { --ink: #ececec; --paper: #15181d; --blue: #a9cbff; --link: #a9cbff; --pale: #222b38; --rule: #7f9cc0; } }
body { margin: 0; color: var(--ink); background: var(--paper); font-size: 1.125rem; }
header, nav, main, footer { max-width: 46rem; margin: 0 auto; padding: 0 1.2rem; }
header { padding-top: 3rem; }
h1, h2, h3, h5 { color: var(--blue); }
h1 { font-size: 2.6rem; margin-bottom: 0.2rem; }
h2 { font-size: 2rem; margin-top: 4rem; padding-bottom: 0.5rem; border-bottom: 2px solid var(--blue); }
h3 { font-size: 1.4rem; margin-top: 2.2rem; }
h4 { font-size: 1.15rem; margin-top: 1.6rem; }
a { color: var(--link); text-underline-offset: 0.15em; }
a:focus-visible { outline: 3px solid var(--link); outline-offset: 2px; }
.skip { position: absolute; left: -999rem; }
.skip:focus { left: 1rem; top: 1rem; padding: 0.5rem 1rem; background: var(--paper); }
pre, .note, thead th { background: var(--pale); }
pre, .note, th, td { border-color: var(--rule); }
thead th { padding-left: 0.5em; }
td, tbody th { padding-left: 0.5em; }
@media (max-width: 40rem) { body { font-size: 1rem; } h1 { font-size: 2rem; } h2 { font-size: 1.6rem; } th, td { overflow-wrap: anywhere; } }
figure img { border: 1px solid var(--rule); }
.index > ul { columns: 2; column-gap: 2rem; }
@media (max-width: 40rem) { .index > ul { columns: 1; } }
@media print { nav a, main a { color: inherit; } h2 { break-before: page; } .skip { display: none; } }
'''


class Pages:
    """Blocks as HTML. lift is how far headings go down below the book's title; link gives a heading's address."""

    def __init__(self, lift, link, images):
        self.lift, self.link, self.images = lift, link, images

    def inline(self, text):
        out = ''
        for kind, words, target in runs(text):
            words = html.escape(words, quote=False)
            if kind == 'link':
                out += f'<a href="{html.escape(self.link(target[1:]) if target.startswith("#") else target)}">{words}</a>'
            elif kind == 'text':
                out += words
            else:
                tag = {'strong': 'b', 'em': 'em', 'code': 'code'}[kind]
                out += f'<{tag}>{words}</{tag}>'
        return out

    def list(self, group):
        out = []
        for ordered, entries in lists(group):
            tag = 'ol' if ordered else 'ul'
            out.append(f'<{tag}>')
            for item, inner in entries:
                out.append(f"<li>{self.inline(item['text'])}" + (self.nested(inner) if inner else '') + '</li>')
            out.append(f'</{tag}>')
        return '\n'.join(out)

    def nested(self, inner):
        out = ''
        for ordered, entries in inner:
            tag = 'ol' if ordered else 'ul'
            out += f'\n<{tag}>' + ''.join(f"<li>{self.inline(i['text'])}{self.nested(more)}</li>" for i, more in entries) + f'</{tag}>\n'
        return out

    def heading(self, b):
        n = b['level'] + self.lift
        m = re.match(r'((?:Chapter|Appendix) \w+\.) (.*)', b['text'])
        words = f'<span class="label">{m[1]}</span> {self.inline(m[2])}' if b['level'] == 1 and m else self.inline(b['text'])
        return f'<h{n} id="{b["id"]}">{words}</h{n}>'

    def table(self, b):
        first, rows = b['rows'][0], b['rows'][1:]
        out = ['<table>']
        if b['caption']:
            out.append(f"<caption>Table {b['number']}. {self.inline(b['caption'])}</caption>")
        out.append('<thead><tr>' + ''.join(f'<th scope="col">{self.inline(c)}</th>' for c in first) + '</tr></thead>')
        out.append('<tbody>')
        for row in rows:
            out.append(f'<tr><th scope="row">{self.inline(row[0])}</th>' + ''.join(f'<td>{self.inline(c)}</td>' for c in row[1:]) + '</tr>')
        out.extend(['</tbody>', '</table>'])
        return '\n'.join(out)

    def picture(self, b):
        from PIL import Image
        name = os.path.basename(b['path'])
        self.images.add(name)
        w, h = Image.open(os.path.join(CHAPTERS, b['path'])).size        # taken at two dots to a point of the screen
        return (f'<figure>\n<img src="images/{name}" width="{w // 2}" height="{h // 2}" alt="{html.escape(b["alt"])}"/>\n'
                f"<figcaption>Figure {b['number']}. {self.inline(b['caption'])}</figcaption>\n</figure>")

    def body(self, source):
        out = []
        for b in grouped(source):
            if isinstance(b, list):
                out.append(self.list(b))
                continue
            kind = b['kind']
            if kind == 'heading':
                out.append(self.heading(b))
            elif kind == 'para':
                out.append(f"<p>{self.inline(b['text'])}</p>")
            elif kind == 'note':
                out.append(f"<div class=\"note\"><p>{self.inline(b['text'])}</p></div>")
            elif kind == 'code':
                out.append('<pre><code>' + html.escape('\n'.join(b['lines']), quote=False) + '</code></pre>')
            elif kind == 'picture':
                out.append(self.picture(b))
            elif kind == 'table':
                out.append(self.table(b))
        return '\n'.join(out)

    def index(self, book):
        links = lambda places: ''.join(f', <a href="{self.link(at)}">{c.label}</a>' for c, at in places)
        n, out = 2 + self.lift, []
        for letter, entries in book.index:
            out.append(f'<h{n} id="index-{letter.lower()}">{letter}</h{n}>\n<ul>')
            for main, places, subs in entries:
                out.append(f'<li>{html.escape(main)}{links(places)}' + ('\n<ul>' + ''.join(f'<li>{html.escape(s)}{links(at)}</li>' for s, at in subs) + '</ul>' if subs else '') + '</li>')
            out.append('</ul>')
        return '\n'.join(out)

    def contents(self, book, deep=True):
        out = ['<ul>']
        for c in book.chapters:
            inner = [b for b in c.blocks if b['kind'] == 'heading' and b['level'] == 2] if deep else []
            out.append(f'<li><a href="{self.link(c.id)}">{html.escape(c.title)}</a>' + ('\n<ul>' + '\n'.join(
                f'<li><a href="{self.link(b["id"])}">{self.inline(b["text"])}</a></li>' for b in inner) + '</ul>' if inner else '') + '</li>')
        out.append(f'<li><a href="{self.link("index")}">Index</a></li>\n</ul>')
        return '\n'.join(out)


def web_page(book, out):
    pages = Pages(1, lambda at: '#' + at, set())
    chapters = '\n'.join(f'<section aria-labelledby="{c.id}">\n{pages.body(c.blocks)}\n</section>' for c in book.chapters)
    text = f'''<!DOCTYPE html>
<html lang="en-US">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{NAME}</title>
<meta name="description" content="How to use BrailleCraft {version()}: {ABOUT[0].lower() + ABOUT[1:]}.">
<meta name="author" content="{TEAM}">
<style>
{STYLE}{PAGE_STYLE}</style>
</head>
<body>
<a class="skip" href="#{book.chapters[0].id}">Skip to Chapter 1</a>
<header>
<h1>{NAME}</h1>
<p>{ABOUT}</p>
{pages.body(book.front.blocks[1:])}
</header>
<nav class="contents" aria-labelledby="contents">
<h2 id="contents">Contents</h2>
{pages.contents(book)}
</nav>
<main>
{chapters}
<section class="index" aria-labelledby="index">
<h2 id="index">Index</h2>
{pages.index(book)}
</section>
</main>
</body>
</html>
'''
    path = os.path.join(out, NAME + '.html')
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        f.write(text.replace('"/>', '">'))
    return path


EPUB_STYLE = '''h1, h2, h3 { color: #0b3d7a; }
h1 { border-bottom: 2px solid #0b3d7a; padding-bottom: 0.4em; }
.note, pre, thead th { background: #e9f0f9; color: #1a1a1a; }
.note { border-left-color: #0b3d7a; }
pre, th, td { border-color: #5b7fa8; }
th, td { padding-left: 0.4em; }
.title { text-align: center; }
.title h1 { border: 0; margin-top: 2em; }
.cover { margin: 0; text-align: center; }
.cover img { max-width: 100%; height: auto; }
'''


def cover():
    """The cover: the title over the program's two cells, white on blue."""
    import io
    from PIL import Image, ImageDraw, ImageFont
    im = Image.new('RGB', (1600, 2300), '#0b3d7a')
    draw = ImageDraw.Draw(im)
    font = lambda style, size: ImageFont.truetype(os.path.join(MANUAL, 'fonts', f'AtkinsonHyperlegible-{style}.ttf'), size)
    draw.text((140, 330), 'BrailleCraft', font=font('Bold', 230), fill='white')
    draw.text((146, 620), 'User Manual', font=font('Regular', 130), fill='white')
    # ⠃⠉, the b and c of BrailleCraft
    for left, dots in ((400, (1, 2)), (880, (1, 4))):
        for dot in range(1, 7):
            x, y = left + (dot > 3) * 170, 1060 + (dot - 1) % 3 * 170
            box = (x, y, x + 110, y + 110)
            draw.ellipse(box, fill='white') if dot in dots else draw.ellipse(box, outline='white', width=8)
    draw.text((146, 1900), f'Version {version()}', font=font('Regular', 70), fill='white')
    draw.text((146, 2010), TEAM, font=font('Regular', 70), fill='white')
    data = io.BytesIO()
    im.quantize(64).save(data, 'PNG', optimize=True)
    return data.getvalue()


def epub(book, out):
    images = set()
    file_of = {at: c.name + '.xhtml' for at, c in book.where.items()}
    file_of['index'] = 'index.xhtml'
    pages = Pages(0, lambda at: f'{file_of[at]}#{at}', images)
    now = datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')

    def page(title, body, kind='', role=''):
        kind = f' epub:type="{kind}"' if kind else ''
        role = f' role="{role}"' if role else ''
        return f'''<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en-US" xml:lang="en-US">
<head>
<title>{html.escape(title)}</title>
<link rel="stylesheet" type="text/css" href="style.css"/>
</head>
<body>
<section{kind}{role} aria-label="{html.escape(title)}">
{body}
</section>
</body>
</html>
'''

    docs = [('cover', page('Cover', f'<p class="cover"><img src="images/cover.png" alt="Cover: BrailleCraft User Manual, version {version()}, {TEAM}. Two braille cells, b and c, in white on blue." role="doc-cover"/></p>', 'cover')),
            ('title', page('Title page', f'<div class="title"><h1>{NAME}</h1>\n<p>{ABOUT}</p>\n<p>For version {version()}</p>\n<p>{TEAM}</p></div>', 'titlepage')),
            ('copyright', page('Copyright', '<h1>Copyright</h1>\n' + pages.body(book.front.blocks[2:]), 'copyright-page'))]
    for c in book.chapters:
        kind = 'glossary' if 'Glossary' in c.title else 'appendix' if c.title.startswith('Appendix') else 'chapter'
        docs.append((c.name, page(c.title, pages.body(c.blocks), kind, 'doc-' + kind)))
    docs.append(('index', page('Index', f'<div class="index"><h1 id="index">Index</h1>\n{pages.index(book)}</div>', 'index', 'doc-index')))
    nav = f'''<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en-US" xml:lang="en-US">
<head>
<title>Contents</title>
<link rel="stylesheet" type="text/css" href="style.css"/>
</head>
<body>
<nav epub:type="toc" role="doc-toc" id="toc">
<h1 id="contents">Contents</h1>
{pages.contents(book).replace('<ul>', '<ol>').replace('</ul>', '</ol>')}
</nav>
<nav epub:type="landmarks" id="landmarks" hidden="hidden">
<h2>Landmarks</h2>
<ol>
<li><a epub:type="cover" href="cover.xhtml">Cover</a></li>
<li><a epub:type="toc" href="nav.xhtml#toc">Contents</a></li>
<li><a epub:type="bodymatter" href="{book.chapters[0].name}.xhtml">Start of the book</a></li>
<li><a epub:type="index" href="index.xhtml">Index</a></li>
</ol>
</nav>
</body>
</html>
'''
    fonts = sorted(os.listdir(os.path.join(MANUAL, 'fonts')))
    manifest = ['<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>',
                '<item id="style" href="style.css" media-type="text/css"/>',
                '<item id="cover-image" href="images/cover.png" media-type="image/png" properties="cover-image"/>']
    manifest += [f'<item id="d-{n}" href="{n}.xhtml" media-type="application/xhtml+xml"/>' for n, _ in docs]
    manifest += [f'<item id="i-{os.path.splitext(n)[0]}" href="images/{n}" media-type="image/png"/>' for n in sorted(images)]
    manifest += [f'<item id="f-{n.partition(".")[0]}" href="fonts/{n}" media-type="{"font/ttf" if n.endswith(".ttf") else "text/plain"}"/>' for n in fonts]
    spine = [f'<itemref idref="d-{n}"/>' for n, _ in docs]
    spine.insert(3, '<itemref idref="nav"/>')
    features = ('alternativeText', 'structuralNavigation', 'tableOfContents', 'index', 'readingOrder', 'displayTransformability', 'ARIA')
    package = f'''<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id" xml:lang="en-US">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="id">urn:uuid:{uuid.uuid5(uuid.NAMESPACE_URL, 'https://github.com/BlindCraftTeam/braillecraft/manual/' + version())}</dc:identifier>
<dc:title>{NAME}</dc:title>
<dc:creator>{TEAM}</dc:creator>
<dc:publisher>{TEAM}</dc:publisher>
<dc:language>en-US</dc:language>
<dc:description>How to use BrailleCraft {version()}: {ABOUT[0].lower() + ABOUT[1:]}.</dc:description>
<dc:subject>Braille</dc:subject>
<dc:rights>MIT License or Apache License 2.0</dc:rights>
<meta property="dcterms:modified">{now}</meta>
<meta property="schema:accessMode">textual</meta>
<meta property="schema:accessMode">visual</meta>
<meta property="schema:accessModeSufficient">textual</meta>
''' + '\n'.join(f'<meta property="schema:accessibilityFeature">{f}</meta>' for f in features) + f'''
<meta property="schema:accessibilityHazard">none</meta>
<meta property="schema:accessibilitySummary">All of the book can be read as text. Headings, lists, tables and notes are marked, every picture has a description, and the contents and the index are links.</meta>
<meta name="cover" content="cover-image"/>
</metadata>
<manifest>
{chr(10).join(manifest)}
</manifest>
<spine>
{chr(10).join(spine)}
</spine>
</package>
'''
    path = os.path.join(out, NAME + '.epub')
    stamp = datetime.datetime.now().timetuple()[:6]
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        def put(name, data, how=zipfile.ZIP_DEFLATED):
            z.writestr(zipfile.ZipInfo(name, stamp), data, how)
        put('mimetype', 'application/epub+zip', zipfile.ZIP_STORED)
        put('META-INF/container.xml', '<?xml version="1.0" encoding="UTF-8"?>\n<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
            '<rootfiles><rootfile full-path="EPUB/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>\n')
        put('EPUB/package.opf', package)
        put('EPUB/nav.xhtml', nav)
        put('EPUB/style.css', STYLE + EPUB_STYLE)
        for n, text in docs:
            put(f'EPUB/{n}.xhtml', text)
        put('EPUB/images/cover.png', cover())
        for n in sorted(images):
            put('EPUB/images/' + n, open(os.path.join(MANUAL, 'images', n), 'rb').read())
        for n in fonts:
            put('EPUB/fonts/' + n, open(os.path.join(MANUAL, 'fonts', n), 'rb').read())
    return path


if __name__ == '__main__':
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument('formats', nargs='*', help='md, html, epub, brl; all when none is named')
    a.add_argument('--out', default=MANUAL, help='where the books go')
    args = a.parse_args()
    make = {'md': markdown, 'html': web_page, 'epub': epub}
    if 'brl' in args.formats or not args.formats:
        from braille import braille
        make['brl'] = braille
    if unknown := set(args.formats) - set(make):
        a.error('no such format: ' + ', '.join(sorted(unknown)))
    os.makedirs(args.out, exist_ok=True)
    for name in args.formats or make:
        print(make[name](Book(), os.path.realpath(args.out)))
