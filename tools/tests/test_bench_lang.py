"""tools/bench-lang.py on a pretend radio: which commands and keys it sends, and the times it reads.

    python3 -m unittest discover -s tools/tests"""
import importlib.util
import os
import unittest

TOOLS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
spec = importlib.util.spec_from_file_location("bench_lang", os.path.join(TOOLS, "bench-lang.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)


class Radio:
    """Redraws take 100 (English) or 130 tenths of a ms, a line down 20 or 31."""

    def __init__(self):
        self.sent, self.rows, self.on, self.page = [], [], True, "Home"

    def drew(self, tenths):
        self.rows.append(f"{self.page} new 0 0 0 live 1 {tenths} {tenths}")

    def cmd(self, line):
        self.sent.append(line)
        if line == "draws clear":
            self.rows = []
        elif line.startswith("draws"):
            i = int(line.split()[1])
            return (["Another page new 1 999 999 live 0 0 0", *self.rows, "end"][i]) + "\n"
        else:
            self.on = line == "lang on"
            self.drew(130 if self.on else 100)
        return "ok\n"

    def press(self, key, long=False):
        self.sent.append(key + ":long" * long)
        if key == "DOWN":
            self.drew(31 if self.on else 20)

    def keys(self, seq):
        self.sent.append(seq)
        self.page = "Settings group" if seq else "Home"

    def ui(self):
        return {"screen": {"name": self.page}}


class Bench(unittest.TestCase):
    def test_the_times(self):
        r = Radio()
        got = dict(bench.measure(r, 2, wait=0))
        self.assertEqual(got["home"], {"off": [10.0, 10.0], "on": [13.0, 13.0]})
        self.assertEqual(got["MENU 0, a line down"], {"off": [2.0, 2.0], "on": [3.1, 3.1]})
        self.assertNotIn("home, a line down", got)
        self.assertRegex(bench.table(got.items()), r"MENU 0 7, a line down +2\.0 +3\.1 +1\.1")
        self.assertEqual(r.sent.count("DOWN"), r.sent.count("UP"))

    def test_nothing_it_sends_changes_the_radio(self):
        r = Radio()
        bench.measure(r, 1, wait=0)
        allowed = {"BACK:long", "DOWN", "UP", "lang on", "lang off", *(k for _, k, _ in bench.SCREENS)}
        self.assertEqual({s for s in r.sent if not s.startswith("draws")} - allowed, set())
        self.assertFalse([k for _, k, _ in bench.SCREENS if "OK" in k or k.startswith("MENU 0 9 7")], "no reset page")

    def test_a_redraw_not_timed_is_a_dash(self):
        self.assertIn("-", bench.table([("home", {"off": [None], "on": [1.0]})]).split("\n")[1])


if __name__ == "__main__":
    unittest.main()
