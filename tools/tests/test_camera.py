"""tools/camera.py's comparison on made-up photographs: the golden screens seen through a tilted, blurred, noisy camera
with its own colours. What must pass (the same screen, exposure and light changes) and what must be caught (a digit, a
label gone, a stale line, a shade). Needs numpy and Pillow: skipped without them (CI has neither)."""
import glob
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
try:
    import numpy as np
    from PIL import Image
    import camlook as cl
except ImportError:
    np = None

GOLDEN = os.path.join(HERE, "..", "..", "sim", "golden")
QUAD = [[31.0, 14.0], [530.0, 22.5], [547.0, 680.0], [12.0, 669.0]]


def screen(name):
    f = glob.glob(os.path.join(GOLDEN, f"*-{name}.png"))
    im = Image.open(f[0]).convert("RGB")
    return np.asarray(im.resize((cl.W, cl.H), 0)).astype(float)


def photograph(want, quad=QUAD, light=0.0, gain=1.0, seed=1):
    """The panel at `quad` in a 592 x 696 picture, as a camera might give it."""
    m = np.linalg.inv(cl.quad_map(quad))
    v, u = np.mgrid[0:696, 0:592] + 0.5
    d = m[2, 0] * u + m[2, 1] * v + m[2, 2]
    x, y = (m[0, 0] * u + m[0, 1] * v + m[0, 2]) / d, (m[1, 0] * u + m[1, 1] * v + m[1, 2]) / d
    lit = (want / 255) ** 2.2 @ np.array([[0.9, 0.06, 0.02], [0.08, 0.95, 0.1], [0.0, 0.08, 0.85]])
    pic = cl.sample(lit, x - 0.5, y - 0.5) * ((x > 0) & (x < cl.W) & (y > 0) & (y < cl.H))[..., None]
    pic = cl.blur(pic, 1.3) * (1 + 0.12 * (u / 592 - 0.5))[..., None] * gain + 0.0004 + light
    pic = 255 * np.clip(pic, 0, 1) ** (1 / 2.1)
    return np.clip(pic + np.random.default_rng(seed).normal(0, 1.5, pic.shape), 0, 255)


@unittest.skipIf(np is None, "needs numpy and Pillow")
class Walk(unittest.TestCase):
    def test_an_options_row_that_opens_no_page_is_left_alone(self):
        """The walk only looks: "Mark all read" under a wrong digit isn't pressed."""
        import types
        import camwalk

        class Booth:
            def __init__(self, name, value):
                self.sent = []
                self.r = types.SimpleNamespace(ui=lambda: dict(rows=[dict(name="Write a message", value=">", sel=False), dict(name=name, value=value, sel=True)]))

            def keys(self, k):
                self.sent.append(k)
        b = Booth("Mark all read", "")
        with self.assertRaises(OSError):
            camwalk.press(b, "MENU 0 5 2 MENU:long 4 MENU")
        self.assertEqual(b.sent, ["MENU 0 5 2 MENU:long 4"])
        b = Booth("Contacts", ">")
        camwalk.press(b, "MENU 0 5 2 MENU:long 3 MENU")
        self.assertEqual(b.sent, ["MENU 0 5 2 MENU:long 3", "MENU"])


@unittest.skipIf(np is None, "needs numpy and Pillow")
class Camera(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.names = ["home", "d1-quick", "d2-more", "d3-settings-group", "d6-status"]
        cls.want = {n: screen(n) for n in cls.names}
        cls.fits = [np.asarray(Image.open(f).convert("RGB").resize((cl.W, cl.H), 0)).astype(float)
                    for f in sorted(glob.glob(os.path.join(GOLDEN, "*.png")))[::4][:30]]
        guess = [[x + dx, y + dy] for (x, y), (dx, dy) in zip(QUAD, ((9, -7), (-8, 6), (7, 8), (-6, -9)))]
        cls.quad, cls.score = cl.fit_quad(photograph(cls.want["home"]), guess, cls.want["home"])
        pairs = [(cl.warp(photograph(w, seed=i), cls.quad), w) for i, w in enumerate(cls.fits + list(cls.want.values()))]
        cls.look = cl.Look().fit(pairs)

    def compare(self, shown, want, masks=(), **how):
        photo = photograph(shown, seed=99, **how)
        panel = cl.warp(photo, self.quad, *cl.nudge(photo, self.quad, want))
        return cl.compare(panel, self.look.draw(want), 1.5, masks)

    def test_the_panel_is_found(self):
        self.assertGreater(self.score, 0.85)
        off = max(abs(a - b) for p, q in zip(self.quad, QUAD) for a, b in zip(p, q))
        self.assertLess(off, 1.5, f"corners {self.quad}")

    def test_the_same_screen_matches(self):
        for n in self.names + ["d7-about", "b9-scan", "c8-channel-browser"]:
            w = screen(n)
            r = self.compare(w, w)
            self.assertTrue(r["ok"], f"{n}: {r['clumps'][:3]}")

    def test_a_little_light_in_the_room_matches(self):
        w = self.want["home"]
        self.assertTrue(self.compare(w, w, light=0.0004)["ok"])

    def test_faults_are_caught(self):
        w = self.want["d2-more"]
        y = int(np.argmax((w.max(-1) > 200).sum(1)[40:]) + 40)  # a row with bright text
        xs = np.nonzero(w[y].max(-1) > 200)[0]
        x = int(xs[len(xs) // 2])
        for what, change in {
            "a letter gone": lambda s: s.__setitem__((slice(y - 9, y + 9), slice(x - 5, x + 5)), s[2, 2]),
            "a stale line": lambda s: s.__setitem__((slice(150, 152), slice(60, 120)), 70.0),
            "a spot": lambda s: s.__setitem__((slice(200, 205), slice(200, 205)), 255.0),
            "a fill a shade off": lambda s: s.__setitem__((slice(100, 160), slice(20, 200)), s[100:160, 20:200] + [0, 25, 40]),
        }.items():
            s = w.copy()
            change(s)
            self.assertFalse(self.compare(s, w)["ok"], what)

    def test_swapped_colours_are_told(self):
        """Red and blue the wrong way round on the panel (the ST7789's MADCTL BGR bit) can't pass as the camera's look."""
        self.assertTrue(self.look.straight())
        pairs = [(cl.warp(photograph(w[..., ::-1]), self.quad), w) for w in self.fits]
        self.assertFalse(cl.Look().fit(pairs, blurs=(0.8,)).straight())

    def test_a_mask_says_why(self):
        w = self.want["home"]
        s = w.copy()
        s[200:220, 100:130] = 200
        r = self.compare(s, w, masks=[dict(box=(90, 190, 140, 230), why="moving")])
        self.assertTrue(r["ok"])
        self.assertEqual(r["masked"][0][2], "moving")
        # one that reaches out of the mask is still a difference
        s[200:220, 100:170] = 200
        self.assertFalse(self.compare(s, w, masks=[dict(box=(90, 190, 140, 230), why="moving")])["ok"])


if __name__ == "__main__":
    unittest.main()
