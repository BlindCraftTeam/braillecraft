"""The user manual in braille, for build_books.py: BrailleCraft's own template for books in BANA formats, its translation
to contracted UEB, its page layout and its table of contents, worked through its MCP server (braillecraft-cli mcp).

The text goes in with the codes of the template's styles. A code is written here as [name]; a bracket that belongs to
the text is written with literal().
"""
import json, os, re, subprocess, sys

from book import NAME, ROOT, runs, version

TEMPLATE = 'English (UEB) - BANA'
CELLS, LINES = 40, 25
OPEN, CLOSE, BRACKET = '\x1c', '\x1f', '\ue000'


def literal(text):
    return text.replace('[', BRACKET)


class BrailleCraft:
    def __init__(self, folder):
        program = os.path.join(ROOT, 'target', 'release', 'braillecraft-cli')
        if not os.path.exists(program):
            sys.exit('build the program first: cargo build --release -p bc-cli')
        self.p = subprocess.Popen([program, 'mcp', '--automation-write-root', folder], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, encoding='utf-8')
        self.n, self.piece = 0, ''
        self.ask('initialize', protocolVersion='2025-06-18')

    def ask(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': self.n, 'method': method, 'params': params}) + '\n')
        self.p.stdin.flush()
        return json.loads(self.p.stdout.readline())['result']

    def tool(self, name, **arguments):
        result = self.ask('tools/call', name=name, arguments=arguments)
        text = result['content'][0]['text']
        if result.get('isError'):
            sys.exit(f'BrailleCraft: {name}: {text}')
        return json.loads(text) if text[:1] in '{[' else text

    def put(self, text):
        """Puts text with codes in at the end. What follows a bracket of the text goes in by itself, or the two
        brackets would be taken for a code."""
        text = re.sub(r'\[([^\[\]]*)\]', OPEN + r'\1' + CLOSE, text)
        *parts, last = text.split(BRACKET)
        for part in parts:
            self.piece += part + '['
            self.flush()
        self.piece += last

    def flush(self):
        if self.piece:
            self.tool('type_text', text=self.piece)
        self.piece = ''


    def lay(self, text):
        """The lines of the first two pages of a document of its own with this text, translated, without the running
        head, the page number and the empty lines at the end."""
        self.tool('new_document', template=TEMPLATE)
        self.put(text)
        self.flush()
        self.tool('execute', command=1109)
        pages = []
        for page in (self.tool('format_document', cells=CELLS, lines=LINES)['shown'] + [{'lines': []}] * 2)[:2]:
            lines = [line.rstrip() for line in page['lines'][1:LINES - 1]]
            while lines and not lines[-1]:
                lines.pop()
            pages.append(lines)
        return pages

    def close(self):
        self.p.stdin.close()
        self.p.wait(20)


def inline(text):
    out = ''
    for kind, words, target in runs(text):
        words = literal(words)
        if kind == 'strong':
            out += f'[fts~b]{words}[fte~b]'
        elif kind == 'em':
            out += f'[fts~i]{words}[fte~i]'
        elif kind == 'code':                       # letter by letter, as it is typed
            out += styled('Uncontracted', words)
        elif kind == 'link' and words.startswith('http'):
            out += styled('compinline', words)
        else:
            out += words
    return out


def styled(name, text):
    return f'[es~{name}]{text}[ee~{name}]'


def opening():
    return styled('MainBodySingle.', '') + styled('RunningHead.', NAME)


def note(text):
    return styled('TranscriberNote.', text)


def body(source, grouped, ruler=None):
    for b in grouped(source):
        if isinstance(b, list):
            out, count = '', {}
            for item in b:
                level = item['level']
                count = {k: v for k, v in count.items() if k <= level}
                n = count[level] = count.get(level, 0) + 1
                out += f'[hl{level + 1}]' + (f'{n}. ' if item['ordered'] else '') + inline(item['text']) + '[l]'
            yield styled('list.', out)
        elif b['kind'] == 'heading':
            yield styled(f"h{b['level']}.", inline(b['text']))
        elif b['kind'] in ('para', 'note'):
            yield styled('para.', inline(b['text']))
        elif b['kind'] == 'code':
            yield styled('list.', ''.join('[hl1]' + styled('Uncontracted', literal(re.sub('^ +', lambda m: '\u00a0' * (len(m[0]) // 2), line))) + '[l]' for line in b['lines'] if line.strip()))
        elif b['kind'] == 'picture':
            yield note(f"Figure {b['number']}. {inline(b['caption'])}. {literal(b['alt'])}")
        elif b['kind'] == 'table':
            title = f"Table {b['number']}. {inline(b['caption'])}" if b['caption'] else ''
            yield table(title, '[<]'.join('[>]'.join(inline(c) for c in row) for row in b['rows']), ruler)


START = '[htbs;r:1:1:b:n:a]'


def table(title, rows, ruler):
    """A table with its title on the same page. BrailleCraft starts a table in columns on a new page when it does not
    fit what is left of the page, so the page ends before the title then; a table written as a list goes on over the
    pages, and only its first lines stay with the title."""
    captioned = f'{START}[htbcs]{title}[l][l][htbce]{rows}[htbe]' if title else f'{START}{rows}[htbe]'
    pages = ruler.lay(opening() + captioned)
    if not any('"33' in line for line in pages[0] + pages[1]):
        return '[cp8]' + (styled('5-5.', title) if title else '') + f'{START}{rows}[htbe]'
    if pages[1]:
        return '[top]' + captioned
    return f'[cp{len(pages[0])}]{captioned}'


def index(book):
    places = lambda at: ''.join(', ' + c.label for c, _ in at)
    for letter, entries in book.index:
        yield styled('h2.', letter).replace('es~h2.', 'es~Centered.').replace('ee~h2.', 'ee~Centered.')
        yield styled('I2-IndexMultiIndent.', ''.join(
            f'[hl1]{literal(main)}{places(at)}[l]' + ''.join(f'[hl2]{literal(sub)}{places(where)}[l]' for sub, where in subs)
            for main, at, subs in entries))


def braille(book, out):
    from build_books import ABOUT, TEAM, grouped, without_typeface
    bc, ruler = BrailleCraft(out), BrailleCraft(out)
    bc.tool('new_document', template=TEMPLATE)
    line = lambda text: styled('Centered.', text)
    bc.put(styled('PrelimPageNumberSingle.', '') + '[sk4]' + line('BrailleCraft[l]User Manual') + '[sk2]' + line(ABOUT) + '[sk2]' + line('For version ' + version()) + '[sk2]' + line(TEAM)
           + '[sk2]' + line(f'In contracted Unified English Braille[l]{CELLS} cells by {LINES} lines'))
    bc.put('[top]')
    for text in body(without_typeface(book.front), grouped):
        bc.put(text)
    bc.put(note('The pictures of the print book are given as descriptions. The index names the chapter of each entry.'))
    bc.put('[top]')
    bc.flush()
    contents = bc.tool('inspect_document')['caret']
    bc.put(opening())
    for n, c in enumerate(book.chapters):
        if n:
            bc.put('[top]')
        for text in body(c.blocks, grouped, ruler):
            bc.put(text)
    bc.put('[top]' + styled('h1.', 'Index'))
    for text in index(book):
        bc.put(text)
    bc.flush()
    # the caret keeps its place in the translation, and the table of contents goes in there
    bc.tool('select_text', **{'from': contents, 'to': contents})
    bc.tool('execute', command=1109)
    bc.tool('execute', command=1413, params={'style': 'BANA Textbook', 'levels': 2, 'page_numbers': 'braille', 'left': ',*apt]', 'right': ',page'})
    path = os.path.join(out, NAME + '.brl')
    bc.tool('export_file', path=path, cells=CELLS, lines=LINES)
    bc.close()
    ruler.close()
    return path
