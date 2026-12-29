#!/usr/bin/env python3
"""The UI's languages: the texts out of the source, the .po files a translator edits, and the packs the radio reads.

    python3 tools/lang.py extract                 # target/lang/ferrite.pot: every text the screens can show
    python3 tools/lang.py merge fr                # lang/fr.po: comments refreshed, texts gone from the source named
    python3 tools/lang.py merge fr --all          # target/lang/fr.po too: with every text still to translate
    python3 tools/lang.py merge fr --from FILE    # what a translator sent back (that file, filled in) into lang/fr.po
    python3 tools/lang.py check [fr ...]          # placeholders, letters, widths, texts gone; --missing lists the rest
    python3 tools/lang.py pack fr OUT.bin [--ui large]   # one pack; `pseudo` for the stand-in language
    python3 tools/lang.py packs DIR --build ID [--ui large]   # every language and languages.json, for tools/ffw.py
    python3 tools/lang.py terms [--check]         # lang/terms/all-languages.csv from the six term files
    python3 tools/lang.py letters                 # lang/letters.bin, the letters drawn (needs Pillow; committed)

The screens stay in English: the radio looks a text up as it draws it (crates/ferrite-ui/src/lang.rs), and a text that
isn't in the pack is drawn in English. So nothing here changes the firmware, and lang/ holds only what is translated.

A .po entry's msgid is the English text as the source has it, spaces and `{}` included; the arrow keys are ↑ ↓ → ←.
`msgctxt "hint"`: its shorter form in the hint bar; `"screen:NAME"`: its meaning on one screen; `"xl"`: its shorter form
in the 16 px text. `#. at most N characters`: its place's width, by hand, over the word list's.
`#, fuzzy`: a draft no native speaker has checked (packed all the same).

`pseudo` is every text with accents and a quarter longer, in no language: on the screens (sim/tests/lang.rs) a text
still in plain English isn't translatable, and one cut short has no room for a longer word.
"""
import argparse
import csv
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
LANG = os.path.join(ROOT, "lang")
sys.path.insert(0, HERE)
import langpack  # noqa: E402
import rslex  # noqa: E402

APP, UI, CORE = "crates/ferrite-app/src/", "crates/ferrite-ui/src/", "crates/ferrite-core/src/"
# Where the screens' texts are written. Not here, so English: term/, link/ and uistate.rs (tools read them), logs; and,
# not settled yet, the quick messages (aprs_live.rs names them, they go on the air) and the ACARS labels (core's acars.rs).
SCOPE = [APP + "screens/", APP + "ui/", *(APP + f + ".rs" for f in (
    "lib aprs aprs_card aprs_live aprs_traffic acars bcast chfield data drive keys lights local lpm pager sat settings slot sstv cw").split()),
    UI + "widgets.rs", UI + "home.rs", UI + "boot.rs", *(CORE + f + ".rs" for f in "msg same sstv txplan".split()),
    "firmware/src/tasks/ui.rs"]
OUT_OF_SCOPE = re.compile(r"tests?\b|_tests|/cov/|_cov|/fuzz|sample")
# Strings in these are never on the screen
SKIP = set("assert! assert_eq! assert_ne! debug_assert! debug_assert_eq! panic! expect unreachable! env! include! "
           "include_bytes! include_str! layout! line log term_send copy_from_slice cfg!".split())
SKIP_ITEM = re.compile(r"mockup|TNC|MALFORMED|_BITS|FRAMES|DATA_TYPE")
# fw log lines are lower case with a colon ("gps: ..."); file names; menu codes; hex
NOT_TEXT = re.compile(r"^[a-z0-9 ]+: |\.png$|\.rs$|^[A-Z]\d+[a-z]?$|^cmd:|^\W*$")
# A language's name, and the letters its packs hold whether or not a translation uses them (a received message may)
LANGS = {
    "es": ("Español", "áéíñóúüÁÉÍÑÓÚÜ¿¡«»ªº"),
    "fr": ("Français", "àâæçéèêëîïôœùûüÿÀÂÆÇÉÈÊËÎÏÔŒÙÛÜŸ«»’"),
    "de": ("Deutsch", "äöüßÄÖÜẞ„“"),
    "nl": ("Nederlands", "áéëèêïíóöôúüÁÉËÈÊÏÍÓÖÔÚÜ"),
    "pl": ("Polski", "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ„”"),
    "pt-BR": ("Português (Brasil)", "ãáâàçéêíõóôúüÃÁÂÀÇÉÊÍÕÓÔÚÜ“”ªº"),
}
ARROWS = {"\x18": "↑", "\x19": "↓", "\x1a": "→", "\x1b": "←"}  # the fonts' arrow glyphs, as a translator sees them
LONG = ("txt!", "txtc!", "toast_t")  # kept in the English text pack: whole, 255 bytes at most


def text_of(*path):
    with open(os.path.join(*path), encoding="utf-8-sig", newline="") as f:
        return f.read()


def show(s):
    return "".join(ARROWS.get(c, c) for c in s)


def unshow(s):
    for k, v in ARROWS.items():
        s = s.replace(v, k)
    return s


# ---- the texts in the source -----------------------------------------------------------------------------------------
def files():
    for top in SCOPE:
        p = os.path.join(ROOT, top)
        for d, ds, fs in sorted(os.walk(p)) if os.path.isdir(p) else [(os.path.dirname(p), [], [os.path.basename(p)])]:
            for f in sorted(fs):
                r = os.path.relpath(os.path.join(d, f), ROOT).replace(os.sep, "/")
                if r.endswith(".rs") and not OUT_OF_SCOPE.search(r):
                    yield r


def is_long(l):
    return bool(l.calls) and l.calls[-1] in LONG


def units(l):
    """A literal's texts as they are drawn: a table's fields ("Watch|A+B|", "Dark\\0Daylight\\0") are texts of their
    own, a text of the English text pack is one whole."""
    if set(l.calls) & SKIP or SKIP_ITEM.search(l.item) or l.raw:
        return []
    parts = [l.value] if is_long(l) else re.split(r"[|\0\n]", l.value)
    return [s for s in parts if re.search(r"[A-Za-z]", s) and not NOT_TEXT.search(s.strip(" "))]


def source_texts(sources=None):
    """{text: dict(uses=[(place, file, line)], long)}. `sources`: [(file, its text)] in place of the checkout's."""
    got = {}
    for f, src in sources or ((f, text_of(ROOT, f)) for f in files()):
        for l in rslex.scan(src):
            where = f.replace("crates/ferrite-", "").replace("/src/", "/").replace("app/", "", 1).replace(".rs", "") + ":" + l.item
            for s in units(l):
                e = got.setdefault(show(s), dict(uses=[], long=True))
                e["uses"].append((where, f, l.line))
                e["long"] &= is_long(l) or len(s.encode()) > langpack.MOST  # (a note written in the firmware)
    return got


# ---- .po files -------------------------------------------------------------------------------------------------------
def quote(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t") + '"'


def unquote(s):
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "r": "\r", "t": "\t"}.get(m[1], m[1]), s[1:-1])


def read_po(path):
    """[dict(id, str, ctx, flags, notes, max, line)]"""
    out, e, k = [], None, None
    for n, l in enumerate(text_of(path).split("\n"), 1):
        l = l.strip()
        if not l:
            e = None
            continue
        if e is None:
            e = dict(id="", str="", ctx=None, flags=set(), notes=[], max=None, line=n)
            out.append(e)
        if l.startswith("#,"):
            e["flags"] |= {f.strip() for f in l[2:].split(",")}
        elif m := re.match(r"#\. at most (\d+) characters", l):
            e["max"] = int(m[1])
        elif re.match(r"#( |$)", l):
            e["notes"].append(l)
        elif l.startswith("#"):
            pass  # where it is: written anew by `merge`
        elif m := re.match(r'(msgctxt|msgid|msgstr)?\s*(".*")$', l):
            if m[1]:
                k = {"msgid": "id", "msgstr": "str", "msgctxt": "ctx"}[m[1]]
                e[k] = ""
            e[k] += unquote(m[2])
        else:
            raise SystemExit(f"{path}:{n}: not a .po line: {l}")
    return [e for e in out if e["id"]]


HEADER = ('msgid ""\nmsgstr ""\n"Project-Id-Version: Ferrite\\n"\n"Content-Type: text/plain; charset=UTF-8\\n"\n'
          '"Content-Transfer-Encoding: 8bit\\n"\n')


def write_po(path, lang, entries, src):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as o:
        if lang:
            o.write(f"# {LANGS[lang][0]}: drafts, not checked by a native speaker while an entry says fuzzy (lang/README.md).\n")
        o.write(HEADER + (f'"Language: {lang}\\n"\n' if lang else ""))
        for e in entries:
            u = src.get(e["id"])
            o.write("\n" + "".join(n + "\n" for n in e["notes"]))
            if u:
                o.write("#. in " + ", ".join(sorted({x[0] for x in u["uses"]})[:4]) + "\n")
            if e["max"]:
                o.write(f"#. at most {e['max']} characters\n")
            if u:
                o.write("#: " + " ".join(sorted({x[1] for x in u["uses"]})[:4]) + "\n")
            if e["flags"]:
                o.write("#, " + ", ".join(sorted(e["flags"])) + "\n")
            if e["ctx"]:
                o.write("msgctxt " + quote(e["ctx"]) + "\n")
            o.write("msgid " + quote(e["id"]) + "\nmsgstr " + quote(e["str"]) + "\n")


def po_path(lang):
    return os.path.join(LANG, lang + ".po")


def languages():
    return [l for l in LANGS if os.path.exists(po_path(l))]


def blank(s):
    return dict(id=s, str="", ctx=None, flags=set(), notes=[], max=None, line=0)


def extract(_):
    src, out = source_texts(), os.path.join(ROOT, "target", "lang", "ferrite.pot")
    write_po(out, None, [blank(s) for s in src], src)
    print(f"{os.path.relpath(out, ROOT)}: {len(src)} texts, {sum(len(e['uses']) for e in src.values())} uses, {sum(map(len, src))} characters")


def merge(a):
    src, old = source_texts(), read_po(po_path(a.lang)) if os.path.exists(po_path(a.lang)) else []
    if a.source:
        new = {(e["ctx"], e["id"]): e for e in read_po(a.source) if e["str"]}
        old = [new.pop((e["ctx"], e["id"]), e) for e in old] + list(new.values())
    for e in old:
        if e["id"] not in src:
            print(f"  gone from the source: {e['id']!r}")
    old = [e for e in old if e["id"] in src and e["str"]]
    order = {s: i for i, s in enumerate(src)}
    old.sort(key=lambda e: (order[e["id"]], e["ctx"] or ""))
    write_po(po_path(a.lang), a.lang, old, src)
    print(f"lang/{a.lang}.po: {len({e['id'] for e in old})} of {len(src)} texts translated")
    if a.all:
        have = {e["id"] for e in old}
        out = os.path.join(ROOT, "target", "lang", a.lang + ".po")
        write_po(out, a.lang, sorted(old + [blank(s) for s in src if s not in have], key=lambda e: (order[e["id"]], e["ctx"] or "")), src)
        print(f"{os.path.relpath(out, ROOT)}: all of them")


# ---- checks ----------------------------------------------------------------------------------------------------------
def word_list():
    """{text: (the widest place it has, whether every row says to leave it in English)} from lang/words/strings.csv."""
    out = {}
    with open(os.path.join(LANG, "words", "strings.csv"), encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            m = re.match(r"\d+", r["max_width"])
            w = int(m[0]) if m else 255
            keep = not r["translate"].startswith("yes")
            was = out.get(r["english"], (0, True))
            out[r["english"]] = (max(w, was[0]), keep and was[1])
    return out


def problems(entries, src, words, lang):
    """[(text, what is wrong with its translation)]"""
    bad, letters = [], langpack.OWN | set("".join(ARROWS.values())) | set(LANGS[lang][1])
    for e in entries:
        s, t = e["id"], e["str"]
        if not t:
            continue
        say = lambda w: bad.append((s, w))  # noqa: E731
        if s not in src:
            say("no longer in the source")
            continue
        long = src[s]["long"]
        if s.count("{}") != t.count("{}"):
            say(f"its {{}} don't match: {t!r}")
        if not long and "{}" in s and re.findall(r"\{\}|\d+", s) != re.findall(r"\{\}|\d+", t):
            say(f"its numbers stand in another order: {t!r}")
        if s[:1] == " " != t[:1] or s[-1:] == " " != t[-1:]:
            say(f"the spaces at its ends are the layout's: {t!r}")
        if set(t) - letters - {"\n"}:
            say(f"letters {LANGS[lang][0]} has no pixels for: {''.join(sorted(set(t) - letters))!r}")
        if len(t.encode()) > (langpack.LONG if long else langpack.MOST):
            say(f"{len(t.encode())} bytes, {langpack.LONG if long else langpack.MOST} at most")
        most, keep = words.get(s, (255, False))
        most = e["max"] or (255 if long else most)
        if len(t) > max(most, len(s)):
            say(f"too wide: {len(t)} characters, its place holds {most}: {t!r}")
        if keep and t != s:
            say("stays in English, or isn't settled (lang/words/strings.csv)")
    return bad


def check(a):
    src, words, bad = source_texts(), word_list(), 0
    for lang in a.lang or languages():
        entries = read_po(po_path(lang))
        done = {e["id"] for e in entries if e["str"]}
        draft = sum("fuzzy" in e["flags"] for e in entries)
        probs = problems(entries, src, words, lang)
        for ui in langpack.UIS:
            probs += [p for p in build(lang, ui, src)[2] if p not in probs]
        print(f"{lang}: {len(done & set(src))} of {len(src)} texts, {draft} entries are drafts, {len(probs)} problems")
        for s, w in probs:
            print(f"  {s!r}: {w}")
        bad += len(probs)
        if a.missing:
            for s in src:
                if s not in done:
                    print(f"  missing: {s!r}")
    return bool(bad)


# ---- packs -----------------------------------------------------------------------------------------------------------
ACCENTS = str.maketrans("aeioucnAEIOUCN", "àéîôûçñÀÉÎÔÛÇÑ")


def pseudo(s, long):
    """A stand-in translation: accents, about a quarter longer (as French is), `{}` and the end spaces kept."""
    core = s.strip(" ")
    t = "".join(p if p == "{}" else p.translate(ACCENTS) for p in re.split(r"(\{\})", core))
    if re.search(r"[a-z]", core):
        t += "é" * max(1, len(core) // 4)
    t = s.replace(core, t, 1)
    return t if len(t.encode()) <= (langpack.LONG if long else langpack.MOST) else s


def build(lang, ui, src=None, build_id=""):
    """(the pack's bytes, what it holds, problems)"""
    src = src or source_texts()
    if lang == "pseudo":
        words = word_list()
        entries = [dict(id=s, str=pseudo(s, e["long"]), ctx=None) for s, e in src.items() if not words.get(s, (0, False))[1]]
        # (a text with its number written out and one with {} are the same text on the radio)
        entries = list({langpack.key(e["id"], "{}" in e["id"]): e for e in reversed(entries)}.values())
        alphabet = ""
    else:
        all_ = [e for e in read_po(po_path(lang)) if e["str"] and e["id"] in src]
        xl = {e["id"]: e["str"] for e in all_ if e["ctx"] == "xl" and ui == "large"}
        entries = [dict(e, str=xl.get(e["id"], e["str"]) if not e["ctx"] else e["str"]) for e in all_ if e["ctx"] != "xl"]
        alphabet = LANGS[lang][1]
    out = []
    for e in entries:
        long = src[e["id"]]["long"]
        # (a text pack's template is looked up whole, its {} not filled yet)
        out.append(dict(id=unshow(e["id"]), str=unshow(e["str"]), ctx=e["ctx"], long=long, number="{}" in e["id"] and not long))
    return langpack.pack(out, alphabet, ui, build_id)


def write_pack(lang, path, ui, src=None, build_id=""):
    data, info, bad = build(lang, ui, src, build_id)
    for s, w in bad:
        print(f"{lang}: {s!r}: {w}", file=sys.stderr)
    if bad:
        sys.exit(1)
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)
    print(f"{path}: " + ", ".join(f"{k} {v}" for k, v in info.items()))


def pack(a):
    write_pack(a.lang, a.out, a.ui)


def packs(a):
    src, listed = source_texts(), []
    for lang in languages() + ["pseudo"] * a.pseudo:
        write_pack(lang, os.path.join(a.dir, lang + ".bin"), a.ui, src, a.build)
        listed.append({"option": lang, "name": LANGS.get(lang, ("Pseudo",))[0], "file": lang + ".bin"})
    with open(os.path.join(a.dir, "languages.json"), "w", encoding="utf-8") as f:
        json.dump(listed, f, ensure_ascii=False, indent=1)


# ---- the term files --------------------------------------------------------------------------------------------------
TERMS = [("Spanish", "es"), ("Portuguese (Brazil)", "pt-BR"), ("French", "fr"), ("German", "de"), ("Dutch", "nl"), ("Polish", "pl")]


def terms_table():
    rows = lambda *p: list(csv.DictReader(text_of(LANG, *p).splitlines(True)))  # noqa: E731
    per = [{r["term"]: r for r in rows("terms", c + ".csv")} for _, c in TERMS]
    out = [["English", "Meaning on the radio", *(n for n, _ in TERMS)]]
    for g in rows("words", "glossary.csv"):
        out.append([g["term"], g["meaning on this radio"], *(
            t[g["term"]]["translation"] + (" (?)" if t[g["term"]]["status"] == "guess" else "") for t in per)])
    import io
    s = io.StringIO()
    csv.writer(s, lineterminator="\n").writerows(out)
    return s.getvalue()


def terms(a):
    p, want = os.path.join(LANG, "terms", "all-languages.csv"), terms_table()
    if a.check:
        same = os.path.exists(p) and text_of(p) == want
        print("all-languages.csv: " + ("up to date" if same else "run tools/lang.py terms"))
        return not same
    with open(p, "w", encoding="utf-8") as f:
        f.write(want)


def letters(_):
    data = langpack.draw_letters("".join(a for _, a in LANGS.values()) + "ñÑ")
    with open(langpack.LETTERS_FILE, "wb") as f:
        f.write(data)
    print(f"lang/letters.bin: {len(data)} bytes")


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    s = p.add_subparsers(dest="cmd", required=True)
    s.add_parser("extract").set_defaults(fn=extract)
    s.add_parser("letters").set_defaults(fn=letters)
    q = s.add_parser("merge")
    q.add_argument("lang", choices=LANGS)
    q.add_argument("--all", action="store_true", help="target/lang/LANG.po as well, with every text")
    q.add_argument("--from", dest="source", metavar="FILE", help="take the translations in FILE")
    q.set_defaults(fn=merge)
    q = s.add_parser("check")
    q.add_argument("lang", nargs="*")
    q.add_argument("--missing", action="store_true")
    q.set_defaults(fn=check)
    q = s.add_parser("pack")
    q.add_argument("lang", choices=[*LANGS, "pseudo"])
    q.add_argument("out")
    q.add_argument("--ui", choices=langpack.UIS, default="rt950")
    q.set_defaults(fn=pack)
    q = s.add_parser("packs")
    q.add_argument("dir")
    q.add_argument("--ui", choices=langpack.UIS, default="rt950")
    q.add_argument("--pseudo", action="store_true")
    q.add_argument("--build", default="", help="the image's build ID (tools/ffw.py build-id): ffw.py asks for it")
    q.set_defaults(fn=packs)
    q = s.add_parser("terms")
    q.add_argument("--check", action="store_true")
    q.set_defaults(fn=terms)
    a = p.parse_args(argv)
    return a.fn(a)


if __name__ == "__main__":
    sys.exit(main())
