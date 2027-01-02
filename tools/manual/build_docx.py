#!/usr/bin/env python3
"""Makes the user manual's Word document (.docx) from docs/manual/*.md with WordCraft.

  build_docx.py [--wordcraft PATH] [--out DIR] [--only 03,07]

The chapters are plain Markdown, read in the order of their file names, so the other formats can come from the same
text. What is used of Markdown: #, ## and ### headings, paragraphs, - and 1. lists, **names of things on the screen**,
*emphasis*, `codes and keys typed`, [links](#heading) and web links, tables with a "Table: caption" line above them,
pictures ![what the picture shows](images/name.png "caption"), ``` blocks, and > notes. A line
<!-- index: entry; entry!under it --> gives the next block's index entries.

WordCraft is worked through its MCP server (wordcraft-cli mcp --headless). One step follows it: the fonts, which are
free (SIL Open Font License), are embedded in the file, so the book looks the same on every computer.
"""
import argparse, glob, json, os, re, shutil, subprocess, sys, tempfile, uuid, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SRC = os.path.join(ROOT, 'docs', 'manual')
BLUE, INK, PALE, RULE = '0B3D7A', '1A1A1A', 'E9F0F9', '5B7FA8'
BODY, CODE = 'Atkinson Hyperlegible', 'DejaVu Sans Mono'
PAGE = {'width': 504, 'height': 720}          # 7 by 10 inches
MARGINS = {'top': 72, 'bottom': 66, 'left': 62, 'right': 54, 'mirror': True}
TEXT_WIDTH = PAGE['width'] - MARGINS['left'] - MARGINS['right']


# ---- reading the chapters -------------------------------------------------------------------------------------------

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


# ---- WordCraft ------------------------------------------------------------------------------------------------------

class WordCraft:
    """One WordCraft document, worked through the MCP server; commands go in batches."""

    def __init__(self, program, folder):
        env = dict(os.environ, WORDCRAFT_REGION='en-US')
        self.p = subprocess.Popen([program, 'mcp', '--headless', '--automation-read-root', folder,
                                   '--automation-write-root', folder], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, encoding='utf-8', env=env, cwd=folder)
        self.n, self.queue, self.at = 0, [], 0
        self.ask('initialize', protocolVersion='2025-06-18', capabilities={},
                 clientInfo={'name': 'braillecraft-manual', 'version': '1'})
        self.p.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        self.tool('new_document', template='blank')

    def ask(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': self.n, 'method': method, 'params': params}) + '\n')
        self.p.stdin.flush()
        for line in self.p.stdout:
            answer = json.loads(line)
            if answer.get('id') == self.n:
                if 'error' in answer:
                    sys.exit(f'WordCraft: {method}: {answer["error"]}')
                return answer['result']
        sys.exit('WordCraft ended')

    def tool(self, name, may_fail=False, **arguments):
        result = self.ask('tools/call', name=name, arguments=arguments)
        text = ''.join(c.get('text', '') for c in result.get('content', []))
        try:
            answer = json.loads(text)
        except ValueError:
            answer = text
        if result.get('isError') and may_fail:
            return None
        if result.get('isError'):
            if name == 'batch' and isinstance(answer, list):
                answer = [a for a in answer if not a.get('ok')]
                answer = answer, arguments['commands'][len(json.loads(text)) - 1]
            sys.exit(f'WordCraft: {name}: {str(answer)[:2000]}')
        return answer

    def plain(self):
        """What is typed next has no character style or formatting of its own."""
        self.do('styles.inspectorClear', level='characterStyle')
        self.do('styles.inspectorClear', level='characterFormatting')

    def do(self, command, **params):
        self.queue.append({'command': command, 'params': params})
        if len(self.queue) >= 400:
            self.flush()

    def flush(self):
        if self.queue:
            queue, self.queue = self.queue, []
            return self.tool('batch', commands=queue)

    def now(self, command, **params):
        self.flush()
        return self.tool('execute', command=command, params=params)

    def here(self):
        """The number of the block the caret is in."""
        return self.now('caret.set', pos=self.now('select.collapse')['anchor'])['anchor']['path'][0]

    def close(self):
        self.p.stdin.close()
        self.p.wait(20)


class Book:
    def __init__(self, wc, work):
        self.wc, self.work = wc, work
        self.marks, self.names, self.links = [], [], []
        self.fresh = True                      # the caret stands in an empty paragraph nothing was put in yet
        self.figure = self.table = 0
        self.block = 0
        self.item, self.after_table = None, False
        self.cell, self.off = [], 0            # the table cell and the place in the paragraph (bytes of UTF-8)

    # every paragraph and every table is one block; the count gives each its place for index entries and bookmarks
    def start(self, style, item=None, again=False):
        """A new paragraph in the style; item is the kind of list (True: numbered) it is an item of."""
        do, before, self.item = self.wc.do, self.item, item
        if item is not None and before == item and not again:
            # the next item of the same list takes its numbers or bullets along
            do('text.newParagraph')
            self.block += 1
            self.wc.plain()
            self.off = 0
            return
        if before is not None:
            do('para.spacing', after=10)
        if not self.fresh:
            self.wc.do('text.newParagraph')
            self.block += 1
            if before is not None:
                do('para.numbering' if before else 'para.bullets', off=True)
            self.wc.do('para.reset')
            self.wc.plain()
        self.wc.do('para.style', style=style)
        if self.after_table and not style.startswith('Heading'):
            do('para.spacing', before=12)
        if item is not None:
            do('para.numbering', kind='numbered') if item else do('para.bullets')
            do('para.restartNumbering') if item else None
        self.fresh, self.off, self.after_table = False, 0, False

    def note_index(self, entries):
        for entry in entries:
            self.marks.append((self.block, entry))

    def write(self, text, plain=None):
        do = self.wc.do
        for kind, words, target in runs(text):
            size = len(words.encode())
            if kind == 'link' and target.startswith('#'):
                # a link inside the book is made once every heading has its bookmark
                self.links.append((target[1:], [self.block, *self.cell], self.off, self.off + size))
                kind = 'text'
            self.off += size
            if kind == 'text':
                do('text.insert', text=words)
            elif kind == 'link':
                do('insert.link', url=target, text=words)
                self.wc.plain()
            else:
                props = {'strong': {'bold': True}, 'em': {'italic': True}, 'code': {'font': CODE, 'size': (plain or 11.5) - 1.5}}[kind]
                style = {'strong': 'Strong', 'em': 'Emphasis'}.get(kind)
                if style:
                    do('styles.apply', style=style)
                else:
                    do('format.set', props=props)
                do('text.insert', text=words)
                self.wc.plain()

    def caption(self, label, text):
        self.start('Caption')
        self.wc.do('text.insert', text=label + ' ')
        self.wc.do('insert.field', instr=f'SEQ {label} \\* ARABIC', result=str(getattr(self, label.lower())))
        self.wc.plain()
        self.wc.do('text.insert', text='. ')
        self.off = len(label) + 1 + 3 + 2      # a field counts for 3
        self.write(text, 10.5)

    def heading(self, b):
        level, text = b['level'], b['text']
        self.start(f'Heading {level}')
        self.note_index(b['index'])
        self.names.append((self.block, slug(text)))
        m = re.match(r'((?:Chapter|Appendix) \w+)\. (.*)', text)
        if level == 1 and m:
            self.wc.do('format.set', props={'size': 14})
            self.wc.do('text.insert', text=m[1] + '.')
            self.wc.do('text.lineBreak')
            self.wc.do('format.set', props={'size': 27})
            self.wc.do('text.insert', text=m[2])
        else:
            self.wc.do('text.insert', text=re.sub(r'[`*]', '', text))

    def add(self, b):
        do, kind = self.wc.do, b['kind']
        if kind == 'heading':
            self.heading(b)
        elif kind == 'para':
            self.start('Normal')
            self.note_index(b['index'])
            self.write(b['text'])
            if b.get('keep'):                      # it leads into the list or table after it
                do('para.keepNext', value=True)
        elif kind == 'note':
            self.start('Notice')
            self.note_index(b['index'])
            self.write(b['text'])
        elif kind == 'item':
            self.start('List Paragraph', self.item if b['level'] else b['ordered'], again=b['first'])
            self.note_index(b['index'])
            do('para.listLevel', level=b['level'])
            self.write(b['text'])
        elif kind == 'code':
            self.start('Code')
            self.note_index(b['index'])
            for i, line in enumerate(b['lines']):
                if i:
                    do('text.lineBreak')
                do('text.insert', text=line)
        elif kind == 'picture':
            self.figure += 1
            name = os.path.basename(b['path'])
            shutil.copy(os.path.join(SRC, b['path']), self.work)
            self.start('Picture')
            self.note_index(b['index'])
            width, height = picture_size(os.path.join(self.work, name))
            do('insert.picture', path=os.path.join(self.work, name), width=width, alt=b['alt'])
            do('select.collapse', end=True)
            do('caret.docEnd')
            self.caption('Figure', b['caption'])
        elif kind == 'table':
            self.add_table(b)

    def add_table(self, b):
        do, rows = self.wc.do, b['rows']
        if b['caption']:
            self.table += 1
            self.caption('Table', b['caption'])
            do('para.keepNext', value=True)
        self.start('Normal')
        self.note_index(b['index'])
        do('insert.spreadsheet', values=[['' for _ in rows[0]] for _ in rows], header=True, style='Manual Table')
        total = sum(b['widths'])
        for c, w in enumerate(b['widths']):
            do('caret.set', pos={'story': 'body', 'path': [self.block, 0, c, 0], 'off': 0})
            do('table.selectColumn')
            do('table.columnWidth', width=round(TEXT_WIDTH * w / total, 1))
        for r, row in enumerate(rows):
            for c, cell in enumerate(row):
                do('caret.set', pos={'story': 'body', 'path': [self.block, r, c, 0], 'off': 0})
                do('para.style', style='Table Text')
                self.cell, self.off = [r, c, 0], 0
                self.write(cell if r else f'**{cell}**', 10.5)
                if len(rows) <= 9 and r < len(rows) - 1:        # a short table stays on one page
                    do('para.keepNext', value=True)
        # a row stays whole on its page
        do('table.selectTable')
        do('table.properties', allowBreak=False)
        do('table.altText', title=b['caption'] or '', text=(b['caption'] or '').rstrip('.') + '. Columns: '
           + ', '.join(re.sub(r'[`*]', '', c) for c in rows[0]) + '.')
        do('caret.docEnd')
        self.cell = []
        # the paragraph Word needs after a table takes the text that follows
        self.block += 1
        do('para.reset')
        self.wc.plain()
        self.fresh = self.after_table = True

    def section(self, kind='nextPage'):
        if self.item is not None:
            self.wc.do('para.spacing', after=10)
        self.wc.do('layout.break', kind=kind)
        if self.item is not None:
            self.wc.do('para.numbering' if self.item else 'para.bullets', off=True)
        self.item, self.after_table = None, False
        self.block += 1
        self.wc.do('para.reset')
        self.wc.plain()
        self.fresh = True


def bookmark(name):
    """A bookmark's name holds letters, digits and _ only, 40 at most, and starts with a letter."""
    return ('h_' + re.sub(r'\W', '_', name))[:40]


def picture_size(path):
    """The size on the page: pictures are taken at two dots to a point of the screen. One is made small enough to stay
    with its text where it can be, but no smaller than its words can be read."""
    from PIL import Image
    w, h = Image.open(path).size
    scale = min(0.31, 380 / w, 330 / h, max(265 / h, 0.235))
    return round(w * scale, 1), round(h * scale, 1)


def styles(wc):
    def para(style, chr=None, **para):
        wc.do('styles.modify', style=style, chr=chr or {}, para=para)

    wc.do('tools.autocorrect', enabled=False)
    wc.do('layout.size', **PAGE)
    wc.do('layout.margins', **MARGINS)
    wc.do('hf.position', header=36, footer=34)
    for name, based in (('Notice', 'Normal'), ('Code', 'Normal'), ('Table Text', 'Normal'), ('Picture', 'Normal'),
                        ('Front Title', 'Normal'), ('Index Letter', 'Normal')):
        wc.do('styles.create', name=name, basedOn=based)
    multiple = lambda v: {'rule': 'multiple', 'value': v}
    para('Normal', {'font': BODY, 'size': 11.5, 'color': INK}, spaceAfter=8, lineSpacing=multiple(1.22), widowControl=True)
    para('Title', {'font': BODY, 'size': 44, 'bold': True, 'color': BLUE}, spaceBefore=150, spaceAfter=6)
    para('Subtitle', {'font': BODY, 'size': 20, 'color': INK}, spaceAfter=12)
    para('Heading 1', {'font': BODY, 'size': 27, 'bold': True, 'color': BLUE}, spaceBefore=18, spaceAfter=20,
         lineSpacing=multiple(1.05), keepNext=True, keepLines=True,
         borders={'bottom': {'style': 'single', 'width': 1.5, 'color': BLUE, 'space': 8}})
    para('Heading 2', {'font': BODY, 'size': 17, 'bold': True, 'color': BLUE}, spaceBefore=18, spaceAfter=6,
         lineSpacing=multiple(1.1), keepNext=True, keepLines=True)
    para('Heading 3', {'font': BODY, 'size': 13, 'bold': True, 'color': INK}, spaceBefore=12, spaceAfter=4,
         lineSpacing=multiple(1.1), keepNext=True, keepLines=True)
    para('List Paragraph', spaceAfter=4)
    para('Notice', {}, indentLeft=12, indentRight=6, spaceBefore=6, spaceAfter=12, shading=PALE, keepLines=True,
         borders={'left': {'style': 'single', 'width': 3, 'color': BLUE, 'space': 8}})
    para('Code', {'font': CODE, 'size': 9.5}, indentLeft=12, spaceBefore=4, spaceAfter=10, lineSpacing=multiple(1.15),
         shading='F4F4F4', keepLines=True)
    para('Table Text', {'size': 10.5}, spaceBefore=2, spaceAfter=2, lineSpacing=multiple(1.1))
    para('Picture', spaceBefore=8, spaceAfter=4, keepNext=True, lineSpacing=multiple(1))
    para('Caption', {'font': BODY, 'size': 10.5, 'italic': False, 'color': INK}, spaceBefore=2, spaceAfter=12,
         lineSpacing=multiple(1.1), keepLines=True)
    para('Header', {'size': 10, 'color': '3A3A3A'}, spaceAfter=0)
    para('Footer', {'size': 10, 'color': '3A3A3A'}, spaceAfter=0)
    para('TOC Heading', {'font': BODY, 'size': 27, 'bold': True, 'color': BLUE}, spaceBefore=18, spaceAfter=16)
    para('TOC 1', {'bold': True}, spaceBefore=6, spaceAfter=2)
    para('TOC 2', {}, indentLeft=14, spaceAfter=1, lineSpacing=multiple(1.1))
    para('Index Letter', {'size': 13, 'bold': True, 'color': BLUE}, spaceBefore=8, spaceAfter=2, keepNext=True)
    para('Front Title', {'size': 17, 'bold': True, 'color': BLUE}, spaceAfter=10)
    wc.do('styles.modify', style='Hyperlink', chr={'color': '0B4FA0', 'underline': 'single'})
    wc.do('styles.modify', style='Emphasis', chr={'italic': True})
    none = {'edges': 'all', 'style': 'none'}
    line = {'edges': 'insideH', 'style': 'single', 'width': 0.5, 'color': 'A9B8CA'}
    wc.do('table.newStyle', name='Manual Table', apply=False,
          wholeTable={'vAlign': 'center', 'borders': [none, line, {'edges': 'top', 'style': 'single', 'width': 1, 'color': BLUE},
                                  {'edges': 'bottom', 'style': 'single', 'width': 1, 'color': BLUE}]},
          headerRow={'fill': PALE, 'bold': True, 'color': BLUE,
                     'borders': [{'edges': 'bottom', 'style': 'single', 'width': 1, 'color': BLUE}]})


def heads(book, page):
    """Running heads and page numbers: the book's name on left pages, the chapter's on right pages, the page number at
    the outer edge. A section's first page has no head, and its number is in the middle. page, from 0, is the first page
    of the contents; own_heads gives the sections before and after them what is theirs."""
    wc = book.wc

    def line(command, page, side, words=None, field=None):
        wc.now(command, page=page)
        wc.do('para.style', style='Header' if 'Header' in command else 'Footer')
        wc.do('para.align', value=side)
        if words:
            wc.do('text.insert', text=words)
        elif field == 'PAGE':
            wc.do('insert.pageField')
        else:
            wc.do('insert.field', instr=field, result='')
        wc.now('insert.closeHeader')

    line('insert.editFooter', page, 'center', field='PAGE')
    line('insert.editHeader', page + 1, 'left', words='BrailleCraft User Manual')
    line('insert.editFooter', page + 1, 'left', field='PAGE')
    line('insert.editHeader', page + 2, 'right', field='STYLEREF "Heading 1"')
    line('insert.editFooter', page + 2, 'right', field='PAGE')


def own_heads(path):
    """WordCraft puts every head in the first section, and the sections after it go on with them. The title page and the
    copyright page have none in a book, so the heads move to the contents; the contents' right pages say Contents."""
    tmp = path + '.tmp'
    with zipfile.ZipFile(path) as src, zipfile.ZipFile(tmp, 'w', zipfile.ZIP_DEFLATED) as out:
        doc = src.read('word/document.xml').decode()
        sections = list(re.finditer(r'<w:sectPr\b[^>]*>', doc))
        refs = re.compile(r'(?:<w:(?:header|footer)Reference [^>]*/>)+')
        first = refs.match(doc, sections[0].end())
        right = re.search(r'<w:headerReference w:type="default" r:id="(\w+)"/>', first[0])
        rels = src.read('word/_rels/document.xml.rels').decode()
        part = re.search(rf'<Relationship Id="{right[1]}"[^>]*Target="(.*?)"', rels)[1]
        own = re.sub(r'(</w:pPr>).*(</w:p>)', r'\1<w:r><w:t>Contents</w:t></w:r>\2', src.read('word/' + part).decode(), flags=re.S)
        cuts = [(sections[2].end(), right[0]),
                (sections[1].end(), first[0].replace(right[0], '<w:headerReference w:type="default" r:id="rIdContents"/>'))]
        for at, text in cuts:
            doc = doc[:at] + text + doc[at:]
        doc = doc[:first.start()] + doc[first.end():]
        # the empty paragraph the index left at the very end
        end = doc.rindex('<w:p>') if doc.rfind('<w:p>') > doc.rfind('<w:p ') else doc.rindex('<w:p ')
        if re.fullmatch(r'<w:p\b[^>]*>(?:(?!<w:t\b|<w:fldChar|<w:sectPr|<w:drawing).)*</w:p>', doc[end:doc.index('</w:p>', end) + 6], re.S):
            doc = doc[:end] + doc[doc.index('</w:p>', end) + 6:]
        for item in src.infolist():
            data = src.read(item.filename)
            if item.filename == 'word/document.xml':
                data = doc.encode()
            elif item.filename == 'word/_rels/document.xml.rels':
                data = rels.replace('</Relationships>', '<Relationship Id="rIdContents" Type="http://schemas.openxmlformats.org/'
                                    'officeDocument/2006/relationships/header" Target="headerContents.xml"/></Relationships>').encode()
            elif item.filename == '[Content_Types].xml':
                data = data.decode().replace('</Types>', '<Override PartName="/word/headerContents.xml" ContentType="application/vnd.'
                                             'openxmlformats-officedocument.wordprocessingml.header+xml"/></Types>').encode()
            out.writestr(item, data)
        out.writestr('word/headerContents.xml', own)
    os.replace(tmp, path)


def embed_fonts(path, faces):
    """Puts the fonts in the document (ECMA-376 part 4, 2.8.1: the first 32 bytes are mixed with a key)."""
    rel_type = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/font'
    tmp = path + '.tmp'
    with zipfile.ZipFile(path) as src, zipfile.ZipFile(tmp, 'w', zipfile.ZIP_DEFLATED) as out:
        names = src.namelist()
        table = src.read('word/fontTable.xml').decode() if 'word/fontTable.xml' in names else (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<w:fonts xmlns:w="http://schemas.openxmlformats.org/'
            'wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
            '</w:fonts>')
        rels, n, parts = [], 0, {}
        for family, files in faces.items():
            entry = ''
            for kind, file in files.items():
                n += 1
                key = str(uuid.uuid5(uuid.NAMESPACE_URL, f'{family} {kind}')).upper()
                mix = bytes.fromhex(key.replace('-', ''))[::-1]
                data = bytearray(open(file, 'rb').read())
                for i in range(32):
                    data[i] ^= mix[i % 16]
                parts[f'word/fonts/font{n}.odttf'] = bytes(data)
                rels.append(f'<Relationship Id="rId{n}" Type="{rel_type}" Target="fonts/font{n}.odttf"/>')
                entry += f'<w:embed{kind} r:id="rId{n}" w:fontKey="{{{key}}}"/>'
            table = re.sub(rf'<w:font w:name="{family}".*?</w:font>|<w:font w:name="{family}"/>', '', table, flags=re.S)
            table = table.replace('</w:fonts>', f'<w:font w:name="{family}">{entry}</w:font></w:fonts>')
        if 'xmlns:r=' not in table:
            table = table.replace('<w:fonts ', '<w:fonts xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" ', 1)
        for item in src.infolist():
            data = src.read(item.filename)
            if item.filename in ('word/fontTable.xml', 'word/_rels/fontTable.xml.rels'):
                continue
            if item.filename == '[Content_Types].xml':
                text = data.decode()
                if 'Extension="odttf"' not in text:
                    text = re.sub(r'(<Types[^>]*>)', r'\1<Default Extension="odttf" ContentType="application/vnd.'
                                  r'openxmlformats-officedocument.obfuscatedFont"/>', text, count=1)
                if '/word/fontTable.xml' not in text:
                    text = text.replace('</Types>', '<Override PartName="/word/fontTable.xml" ContentType="application/vnd.'
                                        'openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>')
                data = text.encode()
            elif item.filename == 'word/_rels/document.xml.rels' and b'/fontTable"' not in data:
                data = data.replace(b'</Relationships>', b'<Relationship Id="rIdFonts" Type="http://schemas.openxmlformats.org'
                                    b'/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/></Relationships>')
            elif item.filename == 'word/settings.xml' and b'embedTrueTypeFonts' not in data:
                data = re.sub(rb'(<w:settings[^>]*>(?:<w:writeProtection[^>]*/>)?(?:<w:view [^>]*/>)?(?:<w:zoom[^>]*/>)?'
                              rb'(?:<w:removePersonalInformation[^>]*/>)?(?:<w:removeDateAndTime[^>]*/>)?)',
                              rb'\1<w:embedTrueTypeFonts/>', data, count=1)
            out.writestr(item, data)
        out.writestr('word/fontTable.xml', table)
        out.writestr('word/_rels/fontTable.xml.rels', '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<Relationships '
                     'xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(rels) + '</Relationships>')
        for name, data in parts.items():
            out.writestr(name, data)
    os.replace(tmp, path)


def font_files(family):
    """The family's files on this computer, by the name Word gives each of its four faces."""
    found = {}
    for style, kind in (('Regular', 'Regular'), ('Book', 'Regular'), ('Bold', 'Bold'), ('Italic', 'Italic'), ('Bold Italic', 'BoldItalic')):
        r = subprocess.run(['fc-match', '-f', '%{family}|%{style}|%{file}', f'{family}:style={style}'], capture_output=True, text=True)
        name, have, file = r.stdout.split('|')
        if family in name.split(',') and style in have.split(','):
            found.setdefault(kind, file)
    return found


def chapter(path):
    """A chapter's text with the facts it names in braces filled in."""
    def lines(*name):
        return [l for l in open(os.path.join(ROOT, *name), encoding='utf-8') if l.strip() and not l.startswith('#')]
    facts = {'version': version(), 'languages': str(len(lines('tables', 'languages.tsv'))), 'embossers': str(sum(l.startswith('{') for l in lines('embossers', 'embossers.txt')))}
    return re.sub(r'\{(version|languages|embossers)\}', lambda m: facts[m[1]], open(path, encoding='utf-8').read())


def version():
    return re.search(r'(?m)^version = "(.+?)"', open(os.path.join(ROOT, 'Cargo.toml')).read())[1]


def build(program, out, only=None):
    work = tempfile.mkdtemp(prefix='manual-', dir=out)
    try:
        wc = WordCraft(program, work)
        book, do = Book(wc, work), wc.do
        styles(wc)
        do('file.properties', title='BrailleCraft User Manual', author='BlindCraft Team', subject='How to use BrailleCraft '
           + version(), keywords='braille, translation, embossing, accessibility')
        do('review.language', lang='en-US', default=True, scope='document')
        files = sorted(glob.glob(os.path.join(SRC, '[0-9]*.md')))
        front = [f for f in files if os.path.basename(f).startswith('00')]
        body = [f for f in files if f not in front and (not only or os.path.basename(f)[:2] in only)]

        # title page and the page with the copyright on its back
        book.start('Title'); do('text.insert', text='BrailleCraft')
        book.start('Subtitle'); do('text.insert', text='User Manual')
        book.start('Normal'); do('text.insert', text='Write, translate, check and emboss braille on Windows, macOS, Linux and the web')
        logo = os.path.join(ROOT, 'packaging', 'icons', 'png', 'braillecraft-512.png')
        if os.path.exists(logo):
            shutil.copy(logo, work)
            book.start('Normal'); do('para.set', props={'spaceBefore': 60, 'spaceAfter': 60})
            do('insert.picture', path=os.path.join(work, os.path.basename(logo)), width=84,
               alt='The BrailleCraft icon: two braille cells, white dots on blue.')
            do('caret.docEnd')
        book.start('Normal'); do('text.insert', text='For version ' + version())
        book.start('Normal'); do('text.insert', text='BlindCraft Team')
        first = True
        for f in front:
            for b in blocks(chapter(f)):
                if b['kind'] == 'heading' and first:       # the copyright page's own title is no chapter
                    book.start('Front Title'); do('para.pageBreakBefore', value=True)
                    do('text.insert', text=b['text'])
                    first = False
                else:
                    book.add(b)
        book.section('oddPage')
        do('layout.pageNumberFormat', format='lowerRoman', start=3)
        do('layout.differentFirstPage')
        do('layout.differentOddEven')
        contents = book.block
        book.start('Normal')
        book.section('oddPage')
        do('layout.pageNumberFormat', format='decimal', start=1)
        for n, f in enumerate(body):
            if n:
                book.section()
                if n == 1:
                    do('layout.pageNumberFormat', start=None)
            for b in blocks(chapter(f)):
                book.add(b)
        book.section()
        book.start('Normal')
        last = book.block
        wc.flush()

        for block, name in book.names:
            # over the first letters: a bookmark that reached the next paragraph would move the links counted there
            do('select.range', anchor={'story': 'body', 'path': [block], 'off': 0}, focus={'story': 'body', 'path': [block], 'off': 3})
            do('insert.bookmark', name=bookmark(name))
        names = {n for _, n in book.names}
        missing = sorted({l[0] for l in book.links} - names)
        if missing and not only:
            sys.exit('links to headings that are not there: ' + ', '.join(missing))
        for name, place, begin, end in reversed(book.links):
            if name in names:
                do('select.range', anchor={'story': 'body', 'path': place, 'off': begin},
                   focus={'story': 'body', 'path': place, 'off': end})
                do('insert.link', bookmark=bookmark(name))
        for block, entry in book.marks:
            do('caret.set', pos={'story': 'body', 'path': [block], 'off': 0})
            main, _, sub = entry.partition('!')
            do('references.markEntry', entry=main, **({'subentry': sub} if sub else {}))
        do('caret.set', pos={'story': 'body', 'path': [last], 'off': 0})
        do('references.index', type='indented', columns=2, headings=True)
        do('caret.set', pos={'story': 'body', 'path': [contents], 'off': 0})
        wc.flush()
        wc.now('references.toc', levels=2, title='Contents', tabLeader='dot', hyperlinks=True)
        heads(book, 2)
        wc.now('references.updateFields', all=True)
        blocks_now = wc.tool('inspect_document')['blocks']
        end = max(i for i, b in enumerate(blocks_now) if b.get('text') == 'Index')
        do('styles.modify', style='List Entry', chr={'size': 10.5}, para={'spaceAfter': 2, 'lineSpacing': {'rule': 'multiple', 'value': 1.1}})
        for b in blocks_now[end + 1:]:
            if re.fullmatch(r'[A-Z]', b.get('text', '')):
                do('caret.set', pos={'story': 'body', 'path': [b['index']], 'off': 0})
                do('para.style', style='Index Letter')
        wc.flush()
        path = os.path.join(work, 'BrailleCraft User Manual.docx')
        wc.tool('save_document', path=path)
        report = wc.now('file.accessibility')
        wc.close()
        own_heads(path)
        embed_fonts(path, {f: font_files(f) for f in (BODY, CODE)})
        final = os.path.join(out, os.path.basename(path))
        os.replace(path, final)
        print(f'{final}: {book.figure} pictures, {book.table} tables, {len(book.marks)} index entries')
        for issue in report.get('issues', []):
            print('accessibility:', issue['kind'], issue['issue'], issue.get('where', ''))
        return final
    finally:
        shutil.rmtree(work, ignore_errors=True)


def find_wordcraft():
    if path := shutil.which('wordcraft-cli'):
        return path
    r = subprocess.run(['flatpak', 'info', '--user', '--show-location', 'ai.storyteller.wordcraft'], capture_output=True, text=True)
    return os.path.join(r.stdout.strip(), 'files', 'bin', 'wordcraft-cli') if r.returncode == 0 else None


if __name__ == '__main__':
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument('--wordcraft', default=find_wordcraft(), help='the wordcraft-cli program')
    a.add_argument('--out', default=os.path.join(ROOT, 'target', 'manual'), help='where the book goes')
    a.add_argument('--only', help='chapters to build, as 03,07, to look at a few pages')
    args = a.parse_args()
    if not args.wordcraft:
        sys.exit('WordCraft is needed (https://github.com/storytold/wordcraft)')
    os.makedirs(args.out, exist_ok=True)
    build(args.wordcraft, os.path.realpath(args.out), args.only and set(args.only.split(',')))
