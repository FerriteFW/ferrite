"""The language tools: the texts out of the source, the .po checks, the pack (tools/lang.py, langpack.py, rslex.py).

    python3 -m unittest discover -s tools/tests"""
import contextlib
import io
import os
import re
import struct
import sys
import tempfile
import unittest
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import lang  # noqa: E402
import langpack  # noqa: E402

SRC = r'''
//! "not a text"
fn page(b: &mut Buf) {
    // "nor this"
    w::title(lcd, "Open");
    w::note(lcd, "Turn the \x18 key, \"twice\"");
    uwrite!(b, "{} of {} pages", n, m);
    assert!(n > 0, "never drawn");
}
#[cfg(test)]
mod tests { fn t() { w::title(lcd, "Only a test"); } }
'''


def entry(s, t, ctx=None, long=False, number=False):
    return dict(id=s, str=t, ctx=ctx, long=long, number=number)


def find(pack, text, ctx=None, number=False):
    """A text's translation, looked up as lang.rs does (its bucket, then the next)."""
    b = pack[32:]
    h = langpack.key(text, number)
    if ctx:
        h = langpack.mix(h | 1, struct.pack("<I", langpack.mix(langpack.SEED, ctx.encode()))) & ~1
    mask = struct.unpack_from("<H", b, 2)[0]
    k = h >> 8 & mask
    while True:
        for i in range(4):
            e, off, _, n = struct.unpack_from("<IHBB", b, langpack.HEAD + k * 32 + i * 8)
            if e & ~1 == h and n:
                return b[off * 4:off * 4 + n].decode()
            if not n:
                return None
        k = (k + 1) & mask


class Texts(unittest.TestCase):
    def test_the_screens_texts_and_no_others(self):
        self.assertEqual(sorted(lang.source_texts([("crates/ferrite-app/src/screens/x.rs", SRC)])),
                         ["Open", 'Turn the ↑ key, "twice"', "{} of {} pages"])

    def test_quick_messages_and_acars_labels_are_left_out(self):
        src = lang.source_texts()
        for s in ("On my way", "QSL, thanks"):
            self.assertNotIn(s, src)
        self.assertFalse(any(f.endswith("core/src/acars.rs") for e in src.values() for _, f, _ in e["uses"]))
        self.assertGreater(len(src), 3000)


class Problems(unittest.TestCase):
    def check(self, s, t, ctx=None, most=None, words=None):
        src = {s: dict(uses=[("x:f", "x.rs", 1)], long=False)}
        e = dict(id=s, str=t, ctx=ctx, flags=set(), notes=[], max=most, line=1)
        return " ".join(str(p) for p in lang.problems([e], src, words or {}, "fr"))

    def test_a_good_one(self):
        self.assertEqual(self.check("{} of {} pages", "{} sur {} pages"), "")

    def test_a_placeholder_lost(self):
        self.assertIn("{}", self.check("{} of {} pages", "{} pages"))

    def test_too_wide_for_its_place(self):
        self.assertIn("too wide", self.check("Open", "Ouverture", most=6))
        self.assertIn("too wide", self.check("Open", "Ouverture", words={"Open": (6, False)}))
        self.assertEqual(self.check("Open", "Ouvrir", most=6, words={"Open": (4, False)}), "", "the hand's limit wins")

    def test_too_long_for_the_pack(self):
        self.assertTrue(self.check("Open", "o" * 96))

    def test_a_letter_there_is_none_for(self):
        self.assertTrue(self.check("Open", "Открыть"))

    def test_a_text_gone_from_the_source(self):
        e = dict(id="Old", str="Vieux", ctx=None, flags=set(), notes=[], max=None, line=1)
        self.assertTrue(lang.problems([e], {}, {}, "fr"))


class Files(unittest.TestCase):
    def test_a_po_file_reads_back(self):
        src = {'Say "hi"\n': dict(uses=[("x:f", "x.rs", 1)], long=False), "Open": dict(uses=[("x:f", "x.rs", 1)], long=False)}
        es = [dict(id='Say "hi"\n', str="«é»\t\\", ctx=None, flags={"fuzzy"}, notes=["# a note"], max=None),
              dict(id="Open", str="Ouvrir", ctx="hint", flags=set(), notes=[], max=9)]
        with tempfile.TemporaryDirectory() as d:
            lang.write_po(os.path.join(d, "fr.po"), "fr", es, src)
            back = lang.read_po(os.path.join(d, "fr.po"))
        self.assertEqual([{k: e[k] for k in es[0]} for e in back], es)

    def test_the_files_in_the_repo_check(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            bad = lang.main(["check"])
        self.assertFalse(bad, out.getvalue())
        self.assertRegex(out.getvalue(), r"fr: .* 0 problems[\s\S]*pl: .* 0 problems")
        with contextlib.redirect_stdout(out):
            self.assertFalse(lang.main(["terms", "--check"]), "run tools/lang.py terms")


class Pack(unittest.TestCase):
    def test_what_goes_in_comes_out(self):
        es = [entry("Open", "Ouvert"), entry("Open", "Ouvrir", ctx="hint"), entry("{} of {}", "{} sur {}", number=True),
              *(entry(f"Text {'abcdefghij'[i // 10]}{'abcdefghij'[i % 10]}", f"é{i}") for i in range(100))]
        for ui in langpack.UIS:
            p, info, bad = langpack.pack(es, "éà", ui)
            self.assertEqual(bad, [])
            self.assertEqual((info["entries"], info["total"]), (103, len(p)))
            self.assertEqual((p[:4], struct.unpack_from("<II", p, 24)), (b"FLNG", (len(p) - 32, zlib.crc32(p[32:]))))
            self.assertEqual(p[33], langpack.UIS.index(ui))
            self.assertEqual((find(p, "Open"), find(p, "Open", "hint")), ("Ouvert", "Ouvrir"))
            self.assertEqual(find(p, "3 of 12", number=True), "{} sur {}")
            self.assertEqual([find(p, e["id"]) for e in es[3:]], [e["str"] for e in es[3:]])
            self.assertIsNone(find(p, "Close"))

    def test_the_update_file_takes_the_packs(self):
        """`ffw.py combine --languages`: a pack that names the build is taken, one that doesn't is refused."""
        import ffw
        with tempfile.TemporaryDirectory() as d, contextlib.redirect_stdout(io.StringIO()):
            for build, good in (("1234567", True), ("", False)):
                lang.main(["packs", d, "--pseudo", "--build", build])
                got = ffw.read_languages_dir(d)
                self.assertEqual([g[0] for g in got], ["fr", "pl", "pseudo"])
                for _, _, b, at, most in got:
                    h = ffw.part_header(b)
                    self.assertEqual((h[2] == "1234567", h[3] + ffw.PART_HEADER), (good, len(b)))
                    self.assertIsNone(ffw.spi_target_problem("spi/lang-fr.bin", at, len(b), most))

    def test_what_cannot_go_in_is_said(self):
        for es, why in (([entry("a", "é" * 48)], "95 at most"), ([entry("Open", "Ouvrir", ctx="hint")], "without the plain"),
                        ([entry("a", "Ж")], "no letter")):
            self.assertIn(why, str(langpack.pack(es, "", "rt950")[2]))

    def test_the_stand_in_keeps_numbers_and_spaces(self):
        t = lang.pseudo(" {} of {} pages ", False)
        self.assertRegex(t, r"^ \{\} .*\{\} .* $")
        self.assertGreater(len(t), len(" {} of {} pages "))
        self.assertTrue(re.search("[^\x00-\x7f]", t))

    def test_every_language_fits_the_region(self):
        src = lang.source_texts()
        for ui in langpack.UIS:
            for l in [*lang.languages(), "pseudo"]:
                data, _, bad = lang.build(l, ui, src)
                self.assertEqual(bad, [], f"{l} {ui}")
                self.assertLessEqual(len(data), langpack.SLOT)


if __name__ == "__main__":
    unittest.main()
