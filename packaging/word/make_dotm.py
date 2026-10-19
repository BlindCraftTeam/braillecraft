"""Builds BrailleCraft.dotm, BrailleCraft's Word add-in, from BrailleCraft.bas, byte for byte the same on every run.

Usage: python3 -I make_dotm.py <out folder>        (writes <out folder>/BrailleCraft.dotm)
       python3 -I make_dotm.py --check             (builds in memory and reads the result back)

The .dotm is a Word macro-enabled template (Open XML, a zip) whose word/vbaProject.bin is written here from the
module source: a compound file (MS-CFB, version 3) holding the VBA project as MS-OVBA lays it out, with the module
source compressed (MS-OVBA 2.4.1) and no compiled code. _VBA_PROJECT gives version 0xFFFF, which tells Word that
the compiled-code cache is not there, so Word compiles the modules from their source when it loads the template
(MS-OVBA 2.3.4.1). Times in the zip and the compound file are fixed, so the output depends only on the source.
INFERENCE: Word's acceptance of a source-only project is taken from MS-OVBA and the same layout written by other
open-source office programs; it was not tried in Word here.
"""
import io
import os
import struct
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
MODULE = "BrailleCraft"
PROJECT_ID = "{6B1D7F2A-3C4E-4B8A-9D21-5E0F7A9C3B10}"
CODE_PAGE = 1252

THIS_DOCUMENT = (
    'Attribute VB_Name = "ThisDocument"\r\n'
    'Attribute VB_Base = "1Normal.ThisDocument"\r\n'
    "Attribute VB_GlobalNameSpace = False\r\n"
    "Attribute VB_Creatable = False\r\n"
    "Attribute VB_PredeclaredId = True\r\n"
    "Attribute VB_Exposed = True\r\n"
    "Attribute VB_TemplateDerived = True\r\n"
    "Attribute VB_Customizable = True\r\n"
)


# ---------------------------------------------------------------- MS-OVBA 2.4.1 compression


def _bits(pos):
    """The offset bit count of a copy token at decompressed place `pos` in its chunk."""
    n = 4
    while (1 << n) < pos:
        n += 1
    return min(n, 12)


def compress(data):
    out = bytearray(b"\x01")
    for start in range(0, len(data), 4096):
        chunk = data[start:start + 4096]
        body = bytearray()
        i = 0
        while i < len(chunk):
            flags, tokens = 0, bytearray()
            for k in range(8):
                if i >= len(chunk):
                    break
                bits = _bits(i)
                max_len = (0xFFFF >> bits) + 3
                best_len, best_off = 0, 0
                for j in range(max(0, i - (1 << bits)), i):
                    n = 0
                    while n < max_len and i + n < len(chunk) and chunk[j + n] == chunk[i + n]:
                        n += 1
                    if n > best_len:
                        best_len, best_off = n, i - j
                if best_len >= 3:
                    flags |= 1 << k
                    tokens += struct.pack("<H", ((best_off - 1) << (16 - bits)) | (best_len - 3))
                    i += best_len
                else:
                    tokens.append(chunk[i])
                    i += 1
            body.append(flags)
            body += tokens
        if len(body) + 2 <= 4098:
            out += struct.pack("<H", 0xB000 | (len(body) + 2 - 3)) + body
        else:
            # Only a full 4096-byte chunk can be stored raw (MS-OVBA 2.4.1.3.5); a shorter one always compresses
            # below the limit.
            out += struct.pack("<H", 0x3000 | 0xFFF) + chunk
    return bytes(out)


def decompress(data):
    assert data[0] == 1
    out = bytearray()
    i = 1
    while i < len(data):
        header = struct.unpack_from("<H", data, i)[0]
        size = (header & 0xFFF) + 3
        end = i + size
        i += 2
        start = len(out)
        if not header & 0x8000:
            out += data[i:i + 4096]
            i += 4096
            continue
        while i < end:
            flags = data[i]
            i += 1
            for k in range(8):
                if i >= end:
                    break
                if flags & (1 << k):
                    token = struct.unpack_from("<H", data, i)[0]
                    i += 2
                    bits = _bits(len(out) - start)
                    offset = (token >> (16 - bits)) + 1
                    length = (token & (0xFFFF >> bits)) + 3
                    for _ in range(length):
                        out.append(out[-offset])
                else:
                    out.append(data[i])
                    i += 1
    return bytes(out)


# ---------------------------------------------------------------- MS-OVBA 2.4.3 data encryption (CMG, DPB, GC)


def encrypt(data, seed):
    key = sum(PROJECT_ID.encode("ascii")) & 0xFF
    out = bytearray([seed, seed ^ 2, seed ^ key])
    unencrypted1, encrypted1, encrypted2 = key, seed ^ key, seed ^ 2
    payload = bytes((seed & 6) // 2) + struct.pack("<I", len(data)) + data
    for b in payload:
        e = ((encrypted2 + unencrypted1) & 0xFF) ^ b
        out.append(e)
        encrypted2, encrypted1, unencrypted1 = encrypted1, e, b
    return out.hex().upper()


def decrypt(text):
    d = bytes.fromhex(text)
    seed, version, key = d[0], d[0] ^ d[1], d[0] ^ d[2]
    assert version == 2
    unencrypted1, encrypted1, encrypted2 = key, d[2], d[1]
    plain = bytearray()
    for e in d[3:]:
        b = ((encrypted2 + unencrypted1) & 0xFF) ^ e
        plain.append(b)
        encrypted2, encrypted1, unencrypted1 = encrypted1, e, b
    ignored = (seed & 6) // 2
    length = struct.unpack_from("<I", plain, ignored)[0]
    return bytes(plain[ignored + 4:ignored + 4 + length])


# ---------------------------------------------------------------- the VBA project's streams


def rec(rid, data):
    return struct.pack("<HI", rid, len(data)) + data


def dir_stream(modules):
    """The dir stream before compression (MS-OVBA 2.3.4.2). `modules`: (name, document module)."""
    mb = lambda s: s.encode("cp1252")
    u16 = lambda s: s.encode("utf-16-le")
    d = bytearray()
    d += rec(0x01, struct.pack("<I", 1))  # SysKind: 32-bit Windows
    d += rec(0x02, struct.pack("<I", 0x409))  # LCID
    d += rec(0x14, struct.pack("<I", 0x409))  # LCIDINVOKE
    d += rec(0x03, struct.pack("<H", CODE_PAGE))
    d += rec(0x04, mb(MODULE))  # project name
    d += rec(0x05, b"") + rec(0x40, b"")  # doc string
    d += rec(0x06, b"") + rec(0x3D, b"")  # help file
    d += rec(0x07, struct.pack("<I", 0))
    d += rec(0x08, struct.pack("<I", 0))  # LIBFLAGS
    d += struct.pack("<HIIH", 0x09, 4, 1, 0)  # VERSION: Reserved (4), major, minor
    d += rec(0x0C, b"") + rec(0x3C, b"")  # constants
    # One reference, OLE Automation, as every Word project has.
    libid = mb("*\\G{00020430-0000-0000-C000-000000000046}#2.0#0#C:\\Windows\\System32\\stdole2.tlb#OLE Automation")
    d += rec(0x16, mb("stdole")) + rec(0x3E, u16("stdole"))
    d += rec(0x0D, struct.pack("<I", len(libid)) + libid + struct.pack("<IH", 0, 0))
    d += rec(0x0F, struct.pack("<H", len(modules)))
    d += rec(0x13, struct.pack("<H", 0xFFFF))
    for name, document in modules:
        d += rec(0x19, mb(name)) + rec(0x47, u16(name))
        d += rec(0x1A, mb(name)) + rec(0x32, u16(name))
        d += rec(0x1C, b"") + rec(0x48, b"")
        d += rec(0x31, struct.pack("<I", 0))  # the source starts the stream: no compiled code before it
        d += rec(0x1E, struct.pack("<I", 0))
        d += rec(0x2C, struct.pack("<H", 0xFFFF))
        d += rec(0x22 if document else 0x21, b"")
        d += rec(0x2B, b"")
    d += struct.pack("<HI", 0x10, 0)
    return bytes(d)


def project_stream():
    lines = [
        'ID="%s"' % PROJECT_ID,
        "Document=ThisDocument/&H00000000",
        "Module=%s" % MODULE,
        'Name="%s"' % MODULE,
        'HelpContextID="0"',
        'VersionCompatible32="393222000"',
        # Not protected, no password, visible; fixed seeds keep the output the same on every run.
        'CMG="%s"' % encrypt(struct.pack("<I", 0), 0x24),
        'DPB="%s"' % encrypt(b"\x00", 0x26),
        'GC="%s"' % encrypt(b"\xff", 0x22),
        "",
        "[Host Extender Info]",
        "&H00000001={3832D640-CF90-11CF-8E43-00A0C911005A};VBE;&H00000000",
        "",
        "[Workspace]",
        "ThisDocument=0, 0, 0, 0, C",
        "%s=0, 0, 0, 0, C" % MODULE,
        "",
    ]
    return "\r\n".join(lines).encode("cp1252")


def project_wm(names):
    out = bytearray()
    for n in names:
        out += n.encode("cp1252") + b"\x00" + n.encode("utf-16-le") + b"\x00\x00"
    return bytes(out + b"\x00\x00")


def module_source():
    text = open(os.path.join(HERE, "BrailleCraft.bas"), encoding="utf-8").read()
    return text.replace("\r\n", "\n").replace("\n", "\r\n").encode("cp1252")


# ---------------------------------------------------------------- MS-CFB version 3 writer

FREE, END, FATSECT, NOSTREAM = 0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFFFD, 0xFFFFFFFF


def cfb(tree):
    """A compound file of `tree`: {name: bytes (a stream) or dict (a storage)}."""
    entries = []  # [name, type, data, children]

    def add(name, value):
        k = len(entries)
        if isinstance(value, dict):
            entries.append([name, 1, b"", []])
            entries[k][3] = [add(n, v) for n, v in value.items()]
        else:
            entries.append([name, 2, value, []])
        return k

    entries.append(["Root Entry", 5, b"", []])
    entries[0][3] = [add(n, v) for n, v in tree.items()]

    # Streams under 4096 bytes go in the mini stream, the others in sectors of their own.
    mini, big, start = bytearray(), [], {}
    mini_fat = []
    for k, e in enumerate(entries):
        if e[1] != 2:
            continue
        if len(e[2]) < 4096:
            first = len(mini) // 64
            n = max(1, -(-len(e[2]) // 64)) if e[2] else 0
            start[k] = first if n else END
            mini_fat += [first + i + 1 for i in range(n - 1)] + ([END] if n else [])
            mini += e[2] + bytes(n * 64 - len(e[2]))
        else:
            big.append(k)
    sectors = []  # sector contents in order
    fat = []

    def put(data):
        n = -(-len(data) // 512)
        first = len(sectors)
        for i in range(n):
            sectors.append(data[i * 512:(i + 1) * 512].ljust(512, b"\x00"))
            fat.append(first + i + 1 if i < n - 1 else END)
        return first if n else END

    root_start = put(bytes(mini))
    for k in big:
        start[k] = put(entries[k][2])
    mini_fat_bytes = b"".join(struct.pack("<I", v) for v in mini_fat)
    mini_fat_bytes += struct.pack("<I", FREE) * ((-len(mini_fat)) % 128)
    mini_fat_start = put(mini_fat_bytes) if mini_fat else END

    # The directory: each storage's children as a balanced tree, ordered by name length and then the upper-case name;
    # the deepest nodes of a tree that is not full are red, the others black, which keeps it a red-black tree.
    left, right, child, color = {}, {}, {}, {}

    def build(ids, depth, deepest, full):
        if not ids:
            return NOSTREAM
        ids = sorted(ids, key=lambda k: (len(entries[k][0]), entries[k][0].upper()))
        m = len(ids) // 2
        k = ids[m]
        color[k] = 0 if depth == deepest and not full else 1
        left[k] = build(ids[:m], depth + 1, deepest, full)
        right[k] = build(ids[m + 1:], depth + 1, deepest, full)
        return k

    for k, e in enumerate(entries):
        if e[3]:
            n = len(e[3])
            deepest = n.bit_length() - 1
            child[k] = build(e[3], 0, deepest, n + 1 == 1 << n.bit_length())
    directory = bytearray()
    for k, e in enumerate(entries):
        name = e[0].encode("utf-16-le") + b"\x00\x00"
        size = len(mini) if k == 0 else len(e[2])
        first = root_start if k == 0 else start.get(k, 0)
        if e[1] == 1:
            first, size = 0, 0
        directory += name.ljust(64, b"\x00") + struct.pack(
            "<HBBIII16sIQQIQ", len(name), e[1], color.get(k, 1), left.get(k, NOSTREAM), right.get(k, NOSTREAM),
            child.get(k, NOSTREAM), b"\x00" * 16, 0, 0, 0, first, size)
    while len(directory) % 512:
        directory += b"\x00" * 64 + struct.pack("<HBBIII16sIQQIQ", 0, 0, 0, NOSTREAM, NOSTREAM, NOSTREAM, b"\x00" * 16, 0, 0, 0, 0, 0)
    dir_start = put(bytes(directory))

    # The FAT, with room for its own sectors.
    n_fat = 1
    while (len(sectors) + n_fat) > n_fat * 128:
        n_fat += 1
    fat_start = len(sectors)
    fat += [FATSECT] * n_fat
    fat += [FREE] * (n_fat * 128 - len(fat))
    fat_bytes = b"".join(struct.pack("<I", v) for v in fat)
    for i in range(n_fat):
        sectors.append(fat_bytes[i * 512:(i + 1) * 512])
    assert n_fat <= 109
    difat = [fat_start + i for i in range(n_fat)] + [FREE] * (109 - n_fat)
    header = struct.pack(
        "<8s16sHHHHH6sIIIIIIIII", bytes.fromhex("D0CF11E0A1B11AE1"), b"\x00" * 16, 0x3E, 3, 0xFFFE, 9, 6, b"\x00" * 6,
        0, n_fat, dir_start, 0, 4096, mini_fat_start, len(mini_fat_bytes) // 512 if mini_fat else 0, END, 0)
    header += b"".join(struct.pack("<I", v) for v in difat)
    return header + b"".join(sectors)


def vba_project():
    modules = [("ThisDocument", True), (MODULE, False)]
    return cfb({
        "VBA": {
            "_VBA_PROJECT": struct.pack("<HHBH", 0x61CC, 0xFFFF, 0, 0),
            "dir": compress(dir_stream(modules)),
            "ThisDocument": compress(THIS_DOCUMENT.encode("cp1252")),
            MODULE: compress(module_source()),
        },
        "PROJECT": project_stream(),
        "PROJECTwm": project_wm([m for m, _ in modules]),
    })


# ---------------------------------------------------------------- the template

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PARTS = {
    "[Content_Types].xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/>'
        '<Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.template.macroEnabledTemplate.main+xml"/>'
        '<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>'
        "</Types>"),
    "_rels/.rels": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="%s/officeDocument" Target="word/document.xml"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>'
        "</Relationships>" % REL),
    "docProps/core.xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
        'xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>BrailleCraft</dc:title>'
        "<dc:creator>BrailleCraft</dc:creator></cp:coreProperties>"),
    "word/document.xml": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<w:document xmlns:w="%s"><w:body><w:p><w:r><w:t xml:space="preserve">BrailleCraft add-in. Run the macro '
        "MarkPrintPageBreaks before saving a document for BrailleCraft to keep its print page breaks.</w:t></w:r></w:p>"
        "<w:sectPr/></w:body></w:document>" % W),
    "word/_rels/document.xml.rels": (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/>'
        "</Relationships>"),
}


def dotm():
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in list(PARTS.items()) + [("word/vbaProject.bin", vba_project())]:
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, text.encode("utf-8") if isinstance(text, str) else text)
    return buf.getvalue()


def check():
    """Reads the template back: the zip's parts, the compound file's streams (with olefile when it is installed), the
    module source through decompression, and the protection strings through decryption."""
    data = dotm()
    assert data == dotm(), "not reproducible"
    z = zipfile.ZipFile(io.BytesIO(data))
    assert sorted(z.namelist()) == sorted(list(PARTS) + ["word/vbaProject.bin"])
    for sample in (b"", b"a", b"abcabcabcabc" * 50, module_source(), bytes(range(256)) * 40, os.urandom(9000)):
        assert decompress(compress(sample)) == sample
    assert decrypt(encrypt(b"\xff", 0x22)) == b"\xff" and decrypt(encrypt(struct.pack("<I", 0), 0x24)) == b"\0\0\0\0"
    bin_ = z.read("word/vbaProject.bin")
    try:
        import olefile
    except ImportError:
        print("olefile not installed: the compound file was not read back")
        return
    ole = olefile.OleFileIO(io.BytesIO(bin_))
    streams = sorted("/".join(s) for s in ole.listdir())
    assert streams == ["PROJECT", "PROJECTwm", "VBA/BrailleCraft", "VBA/ThisDocument", "VBA/_VBA_PROJECT", "VBA/dir"], streams
    assert decompress(ole.openstream("VBA/BrailleCraft").read()) == module_source()
    assert decompress(ole.openstream("VBA/dir").read()).startswith(b"\x01\x00\x04\x00\x00\x00\x01\x00\x00\x00")
    print("ok: %d bytes, streams %s" % (len(data), ", ".join(streams)))


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        check()
    elif len(sys.argv) == 2:
        os.makedirs(sys.argv[1], exist_ok=True)
        with open(os.path.join(sys.argv[1], "BrailleCraft.dotm"), "wb") as f:
            f.write(dotm())
    else:
        raise SystemExit(__doc__)
