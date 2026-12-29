"""A language pack for the SPI flash, from a language's texts (tools/lang.py makes them; crates/ferrite-ui/src/lang.rs
reads it and describes the format). Standard library only: the letters' pixels are drawn ahead of time into
lang/letters.bin (`tools/lang.py letters`, which needs Pillow)."""
import os
import re
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SEED, PRIME, M32 = 0x811C9DC5, 0x01000193, 0xFFFFFFFF
FORMAT, HEAD, RUNS, BUCKET = 3, 100, 20, 32
MOST, LONG = 95, 255       # a translation's bytes: lang.rs MOST; a text of the English text pack
SLOT = 192 << 10           # layout.rs LANGUAGES
LETTERS_FILE = os.path.join(ROOT, "lang", "letters.bin")
UIS = ("rt950", "large")   # the UI's text sizes (fonts.rs): 12 px; 16 px (Ferrite XL, the RM-08)
FONTS = {"rt950": [("Regular", 12), ("Bold", 12), ("Regular", 14), ("Bold", 15)],   # BODY, BODY_B, MENU, TITLE
         "large": [("Regular", 16), ("Bold", 16), ("Bold", 18), ("Bold", 20)]}
OWN = set(map(chr, range(0x20, 0x7F))) | set("·°±\x18\x19\x1a\x1b")  # what the firmware's own fonts have


def mix(h, b):
    for c in b:
        h = ((h ^ c) * PRIME) & M32
    return h


def key(text, number=False):
    """A text's hash as the radio works it out. `number`: built around numbers, each run of digits one `{}`."""
    if number:
        return mix(mix(SEED, b"#"), re.sub(r"\d+", "{}", text).encode()) & ~1
    return mix(SEED, text.encode()) & ~1


def runs(chars):
    r = []
    for c in sorted(map(ord, chars)):
        if r and c == r[-1][0] + r[-1][1]:
            r[-1][1] += 1
        else:
            r.append([c, 1])
    return r


# ---- the letters -----------------------------------------------------------------------------------------------------
def draw_letters(chars):
    """lang/letters.bin: every letter any language needs, in both sizes' four fonts (Pillow)."""
    from fontgen import Font, crop, pack4
    chars = "".join(sorted(set(chars)))
    out = struct.pack("<H", len(chars)) + b"".join(struct.pack("<H", ord(c)) for c in chars)
    for ui in UIS:
        for weight, px in FONTS[ui]:
            f = Font(os.path.join(ROOT, "fonts", f"JetBrainsMono-{weight}.ttf"), px, chars)
            recs = []
            for c in chars:
                adv, x, y, a, w, h = crop(*f.glyphs[c])
                recs.append(struct.pack("<HHH", 0, w | h << 6 | (x & 15) << 12, adv | (y & 127) << 6) + pack4(a))
            size = (max(map(len, recs)) + 1) // 2 * 2
            out += struct.pack("<H", size) + b"".join(r.ljust(size, b"\0") for r in recs)
    return out


def read_letters():
    """{ui: [(record size, {letter: record}) for its four fonts]}"""
    with open(LETTERS_FILE, "rb") as f:
        b = f.read()
    n = struct.unpack_from("<H", b)[0]
    chars = [chr(c) for c in struct.unpack_from(f"<{n}H", b, 2)]
    at, out = 2 + 2 * n, {}
    for ui in UIS:
        out[ui] = []
        for _ in FONTS[ui]:
            size = struct.unpack_from("<H", b, at)[0]
            at += 2
            out[ui].append((size, {c: b[at + i * size:at + (i + 1) * size] for i, c in enumerate(chars)}))
            at += n * size
    assert at == len(b)
    return out


# ---- the pack --------------------------------------------------------------------------------------------------------
def pack(entries, alphabet, ui, build=""):
    """(the pack's bytes, what it holds, problems). An entry: dict(id, str, ctx, long, number). `build`: the image's
    build ID, which an update file wants every part to name (the radio takes the pack whatever it says)."""
    errors, texts, items, seen, blob = [], {}, [], {}, bytearray()
    two = {e["id"] for e in entries if e["ctx"]}
    for e in entries:
        t = e["str"]
        if e["number"]:
            t = re.sub(r"\d+", "{}", t)
        t = t.encode()
        if len(t) > (LONG if e["long"] else MOST):
            errors.append((e["id"], f"{len(t)} bytes, {LONG if e['long'] else MOST} at most"))
        h = key(e["id"], e["number"])
        if e["id"] in two:
            h |= 1
        if e["ctx"]:
            h = mix(h, struct.pack("<I", mix(SEED, e["ctx"].removeprefix("screen:").encode()))) & ~1
        if h & ~1 in seen:
            if seen[h & ~1] != e["str"]:
                errors.append((e["id"], f"the hash of {seen[h & ~1]!r} too"))
            continue
        seen[h & ~1] = e["str"]
        if t not in texts:
            blob.extend(b"\0" * (-len(blob) % 4))
            texts[t] = len(blob)
            blob.extend(t)
        items.append((h, t, len(t.decode())))
    for i in two - {e["id"] for e in entries if not e["ctx"]}:
        errors.append((i, "a meaning (msgctxt) without the plain entry"))
    n = 16
    while n * 4 * 0.7 < len(items):
        n *= 2
    table, start = [[] for _ in range(n)], HEAD + n * BUCKET
    for h, t, chars in items:
        b = h >> 8 & (n - 1)
        while len(table[b]) == 4:
            b = (b + 1) & (n - 1)
        table[b].append(struct.pack("<IHBB", h, (start + texts[t]) // 4, min(chars, 255), min(len(t), 255)))
    drawn = read_letters()[ui]
    chars = sorted({c for e in entries for c in e["str"]} - OWN - {"\n"} | set(alphabet))
    for c in [c for c in chars if c not in drawn[0][1]]:
        errors.append((c, "no letter for it (tools/lang.py letters)"))
        chars.remove(c)
    r = runs(chars)
    if len(r) > RUNS:
        errors.append(("", f"{len(r)} runs of letters, {RUNS} at most"))
    blob.extend(b"\0" * (-len(blob) % 4))
    at, fonts, pix = start + len(blob), [], b""
    for size, recs in drawn:
        fonts.append(at + len(pix) | size << 24)
        pix += b"".join(recs[c] for c in chars)
    head = struct.pack("<BBH4I", FORMAT, UIS.index(ui), n - 1, *fonts) + b"".join(struct.pack("<HH", *x) for x in r).ljust(80, b"\0")
    body = head[:HEAD] + b"".join(b"".join(b).ljust(BUCKET, b"\0") for b in table) + bytes(blob) + pix
    if start + len(blob) > 1 << 18 or len(body) + 32 > SLOT:
        errors.append(("", f"{len(body) + 32} bytes, the region holds {SLOT}"))
    header = struct.pack("<4sHH16sII", b"FLNG", 1, 0, build.encode("ascii"), len(body), zlib.crc32(body))
    return header + body, dict(entries=len(items), table=n * BUCKET, texts=len(blob), letters=len(chars), pixels=len(pix), total=len(body) + 32), errors
