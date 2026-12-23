"""A photograph of the panel against the simulator's picture of the same screen (tools/camera.py; numpy only).

Three steps, each kept apart so it can be tested on its own:

- Geometry: where the panel is in the camera's picture, as a projective map from panel pixels to photo pixels, found by
  fitting the simulator's picture to the photo of the same screen (`fit_quad`). The camera and the radio don't move in
  a run, so it is fitted once on a busy screen and only nudged by part of a pixel for each photo (`nudge`).
- Look: how the camera sees the panel's colours, one fit over several screens of a run (`Look.fit`): the panel's light
  through the lens' blur, mixed between the channels, uneven over the panel, and bent by the camera's curve. After it
  the simulator's picture can be drawn as the camera would see it.
- Compare: the photo minus that drawing, less what the camera's noise and a little misregistration explain; what is
  left in clumps is a difference (`compare`). A clump inside a masked box doesn't count and is reported as masked.

Panel pictures are (H, W, 3) floats, 0-255; boxes are (x0, y0, x1, y1), the far edges not included.
"""
import numpy as np

W, H = 240, 320


def rgb565(raw):
    """RGB565 little-endian bytes as an (H, W, 3) float picture."""
    v = np.frombuffer(raw, dtype="<u2").reshape(H, W).astype(np.int32)
    return np.stack([(v >> 11 & 31) * 255 / 31, (v >> 5 & 63) * 255 / 63, (v & 31) * 255 / 31], axis=-1)


# ---- Geometry ----

def homography(src, dst):
    """The projective map (3 x 3) taking the four points `src` to `dst`."""
    a, b = [], []
    for (x, y), (u, v) in zip(src, dst):
        a += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
        b += [u, v]
    return np.append(np.linalg.solve(np.array(a, float), np.array(b, float)), 1).reshape(3, 3)


def quad_map(quad):
    """Panel pixels to photo pixels, from the photo's corners of the panel (top left, top right, bottom right, bottom
    left)."""
    return homography([(0, 0), (W, 0), (W, H), (0, H)], quad)


def sample(img, x, y):
    """`img` (h, w[, c]) at float positions, bilinear; outside, the edge."""
    h, w = img.shape[:2]
    x, y = np.clip(x, 0, w - 1.001), np.clip(y, 0, h - 1.001)
    xi, yi = x.astype(int), y.astype(int)
    fx, fy = x - xi, y - yi
    if img.ndim == 3:
        fx, fy = fx[..., None], fy[..., None]
    return (img[yi, xi] * (1 - fx) * (1 - fy) + img[yi, xi + 1] * fx * (1 - fy)
            + img[yi + 1, xi] * (1 - fx) * fy + img[yi + 1, xi + 1] * fx * fy)


def at_quad(photo, quad, x, y):
    """The photo at panel positions x, y."""
    m = quad_map(quad)
    d = m[2, 0] * x + m[2, 1] * y + m[2, 2]
    u = (m[0, 0] * x + m[0, 1] * y + m[0, 2]) / d
    v = (m[1, 0] * x + m[1, 1] * y + m[1, 2]) / d
    return sample(photo, u - 0.5, v - 0.5)


def warp(photo, quad, dx=0.0, dy=0.0, over=3):
    """The photo's panel as a W x H picture: each panel pixel the mean of over x over samples inside it."""
    s = (np.arange(over) + 0.5) / over
    out = 0
    for oy in s:
        for ox in s:
            x, y = np.meshgrid(np.arange(W) + ox + dx, np.arange(H) + oy + dy)
            out = out + at_quad(photo, quad, x, y)
    return out / over ** 2


def blur(img, s):
    """A Gaussian blur of `s` pixels (the edge repeated)."""
    if s <= 0:
        return img
    r = max(1, int(3 * s + 0.5))
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / s) ** 2)
    k /= k.sum()
    for axis in (0, 1):
        pad = [(0, 0)] * img.ndim
        pad[axis] = (r, r)
        p = np.pad(img, pad, mode="edge")
        out = 0
        for i, w in enumerate(k):
            sl = [slice(None)] * img.ndim
            sl[axis] = slice(i, i + img.shape[axis])
            out = out + w * p[tuple(sl)]
        img = out
    return img


def grey(img):
    return img @ np.array([0.3, 0.6, 0.1])


def box(img, r):
    """The mean over (2 r + 1) x (2 r + 1) pixels (the edge repeated): a wide blur, cheaply."""
    for ax in (0, 1):
        pad = [(0, 0)] * img.ndim
        pad[ax] = (r + 1, r)
        c = np.cumsum(np.pad(img, pad, mode="edge"), axis=ax)
        n = c.shape[ax]
        img = (np.take(c, range(2 * r + 1, n), ax) - np.take(c, range(0, n - 2 * r - 1), ax)) / (2 * r + 1)
    return img


def _norm(a):
    a = a - box(a, 12)
    return a / (np.sqrt(box(a * a, 12)) + 4)


def _agree(a, b):
    return float((a * b).sum() / np.sqrt((a * a).sum() * (b * b).sum() + 1e-9))


def score(photo, quad, want):
    """How well the photo's panel at `quad` matches `want` (both grey, blurred alike, `want` maybe at every second
    pixel), -1 to 1: local contrast only, so the exposure and the backlight's unevenness don't matter."""
    step = H // want.shape[0]
    x, y = np.meshgrid(np.arange(0, W, step) + 0.5, np.arange(0, H, step) + 0.5)
    return _agree(_norm(at_quad(photo, quad, x, y)), want)


def fit_quad(photo, quad, want, log=None):
    """The panel's corners in the photo near the guess `quad` (within about 25 photo pixels), with their score:
    each corner coordinate walked to the best score, on blurred pictures first, then sharper ones."""
    photo, want = grey(photo), grey(want) ** 0.6
    q = np.array(quad, float)
    for s, step in ((6, 12), (4, 6), (2.5, 3), (1.5, 1.5), (0.8, 0.7), (0.5, 0.3), (0.5, 0.12)):
        px = np.hypot(q[1][0] - q[0][0], q[1][1] - q[0][1]) / W  # photo pixels to a panel pixel
        sharp, step2 = photo, 2 if s > 1 else 1
        photo_s = blur(sharp, s * px)
        want_s = _norm(blur(want, s)[::step2, ::step2] if step2 == 1 else (blur(want, s)[::2, ::2] + blur(want, s)[1::2, 1::2]) / 2)
        best = score(photo_s, q, want_s)
        for _ in range(12):
            was = best
            moves = [np.full((4, 2), 1.0) * d for d in ((1, 0), (0, 1))]  # the whole panel
            moves += [np.array([[a, 0], [b, 0], [b, 0], [a, 0]], float) for a, b in ((1, 0), (0, 1))]  # the sides
            moves += [np.array([[0, a], [0, a], [0, b], [0, b]], float) for a, b in ((1, 0), (0, 1))]
            for i in range(4):  # each corner
                for d in ((1, 0), (0, 1)):
                    m = np.zeros((4, 2))
                    m[i] = d
                    moves.append(m)
            for m in moves:
                for sign in (step, -step):
                    while True:
                        c = score(photo_s, q + m * sign, want_s)
                        if c <= best + 1e-6:
                            break
                        q, best = q + m * sign, c
            if best - was < 1e-4:
                break
        if log:
            log(f"  blur {s}: {best:.4f}")
    return q.tolist(), best


def nudge(photo, quad, want, most=1.0):
    """(dx, dy) in panel pixels that line the photo up best with `want`, at most `most` each way."""
    p, w = grey(photo), grey(want) ** 0.6
    b = _norm(blur(w, 0.6))
    best, at, step = -2, (0.0, 0.0), 0.5
    while step > 0.05:
        x0, y0 = at
        for dx in (x0 - step, x0, x0 + step):
            for dy in (y0 - step, y0, y0 + step):
                if abs(dx) > most or abs(dy) > most:
                    continue
                a = _norm(warp(p, quad, dx, dy, over=1))
                c = _agree(a, b)
                if c > best:
                    best, at = c, (dx, dy)
        step /= 2
    return at


# ---- The camera's look ----

def _place():
    y, x = np.mgrid[0:H, 0:W]
    return x / W * 2 - 1, y / H * 2 - 1


class Look:
    """The simulator's picture as the camera sees the panel, a channel at a time:

        seen = 255 * (mix . light * (1 + a slope over the panel) + spill + dark) ^ power, flattening near 255

    where light is the panel's value to the power GAMMA, blurred by the lens. Few enough numbers (P a channel) that a
    colour no calibration screen had comes out right too; a small correction (a ridge fit on the same terms) then takes up
    what the formula leaves."""
    GAMMA, P = 2.2, 11

    def __init__(self, blur_px=0.8, par=None, coef=None, noise=3.0):
        self.blur_px, self.noise = blur_px, noise
        self.par = None if par is None else np.array(par)
        self.coef = None if coef is None else np.array(coef)

    def _terms(self, want):
        light = blur((want / 255) ** self.GAMMA, self.blur_px)
        px, py = _place()
        spill = box(box(light.mean(-1), 12), 12)
        return np.stack([light[..., 0], light[..., 1], light[..., 2], px, py, px * px, py * py, px * py, spill], -1)

    @staticmethod
    def _model(p, t):
        lit = (t[:, :3] @ np.abs(p[:3])) * (1 + t[:, 3:8] @ p[3:8]) + abs(p[8]) * t[:, 8] + abs(p[9])
        v = np.maximum(lit, 1e-9) ** abs(p[10])
        return 255 * v / (1 + v ** 8) ** 0.125

    def _extra(self, t, y):
        f = [np.ones(len(t)), t[:, 3], t[:, 4], t[:, 8]]
        for k in range(3):
            v = np.clip(t[:, k], 0, 1)
            f += [v, v ** 0.5, v ** 0.25]
        f += [y / 255, (y / 255) ** 2]
        return np.stack(f, 1)

    def fit(self, pairs, blurs=(0.45, 0.65, 0.85, 1.05), rounds=12, most=24000):
        """From (photo's panel, simulator's picture) pairs of the same screens: the numbers and the blur that leave the
        least, pixels that don't fit (a real difference) counting for less. Returns self."""
        rng = np.random.default_rng(0)
        # the dark background is most of every screen: half the pixels from where something is drawn
        picks = []
        for _, w in pairs:
            busy = np.nonzero(box(np.abs(w - np.median(w, axis=(0, 1))).max(-1), 1).ravel() > 12)[0]
            n = max(500, most // len(pairs) // 2)
            picks.append(np.concatenate([rng.choice(busy, min(n, len(busy)), replace=False), rng.choice(W * H, n, replace=False)]))
        y = np.concatenate([p.reshape(-1, 3)[k] for (p, _), k in zip(pairs, picks)])
        best = None
        for b in blurs:
            self.blur_px = b
            t = np.concatenate([self._terms(w).reshape(-1, 9)[k] for (_, w), k in zip(pairs, picks)])
            par, coef, left = [], [], 0
            for c in range(3):
                p = np.array([0.08, 0.08, 0.08, 0, 0, 0, 0, 0, 0.01, 0.002, 0.45])
                p[c] = 0.8
                p, wt = self._walk(p, t, y[:, c], rounds)
                m = self._model(p, t)
                x = self._extra(t, m)
                xw = x * wt[:, None]
                k = np.linalg.solve(xw.T @ x + 0.003 * wt.sum() * np.eye(x.shape[1]), xw.T @ (y[:, c] - m))
                left += float((wt * (y[:, c] - m - x @ k) ** 2).sum() / wt.sum())
                par.append(p)
                coef.append(k)
            if best is None or left < best[0]:
                best = (left, b, np.array(par), np.array(coef))
        left, self.blur_px, self.par, self.coef = best
        self.left = float(np.sqrt(left / 3))
        return self

    def _walk(self, p, t, y, rounds):
        """Levenberg-Marquardt with weights that fall for pixels far off."""
        lam, wt = 0.01, np.ones(len(y))
        r = y - self._model(p, t)
        for _ in range(rounds):
            s = np.median(np.abs(r)) + 1
            wt = 1 / (1 + (r / (3 * s)) ** 2)
            j = np.stack([(self._model(p + d, t) - self._model(p, t)) / 1e-4 for d in np.eye(self.P) * 1e-4], 1)
            a, g = (j * wt[:, None]).T @ j, (j * wt[:, None]).T @ r
            for _ in range(6):
                q = p + np.linalg.solve(a + lam * np.diag(np.diag(a) + 1e-6), g)
                r2 = y - self._model(q, t)
                if (wt * r2 ** 2).sum() < (wt * r ** 2).sum():
                    p, r, lam = q, r2, lam / 4
                    break
                lam *= 5
        return p, wt

    def straight(self):
        """Each of the camera's channels sees mostly its own colour of the panel: a panel with red and blue swapped
        would fit too, but not like this."""
        m = np.abs(self.par[:, :3])
        return all(m[c].argmax() == c for c in range(3))

    def draw(self, want):
        t = self._terms(want).reshape(-1, 9)
        out = []
        for p, k in zip(self.par, self.coef):
            m = self._model(p, t)
            out.append(m + self._extra(t, m) @ k)
        return np.clip(np.stack(out, 1).reshape(H, W, 3), 0, 255)

    def dump(self):
        return dict(blur_px=self.blur_px, par=self.par.tolist(), coef=self.coef.tolist(), noise=self.noise)


# ---- The comparison ----

# What counts as a difference: a clump of at least CLUMP panel pixels whose smoothed excess is over LIMIT (camera
# levels, 0-255, after the allowance). tools/tests/test_camera.py holds what they must catch and what they must let pass.
LIMIT, CLUMP, EDGE = 9.0, 10, 2


def clumps(mask):
    """The connected clumps of a boolean picture (8 neighbours): [(pixels, box)], the largest first."""
    lab = np.zeros(mask.shape, int)
    out = []
    ys, xs = np.nonzero(mask)
    todo = set(zip(ys.tolist(), xs.tolist()))
    while todo:
        stack, n = [todo.pop()], 0
        y0 = x0 = 1 << 30
        y1 = x1 = -1
        while stack:
            y, x = stack.pop()
            n += 1
            lab[y, x] = len(out) + 1
            y0, y1, x0, x1 = min(y0, y), max(y1, y), min(x0, x), max(x1, x)
            for ny in (y - 1, y, y + 1):
                for nx in (x - 1, x, x + 1):
                    if (ny, nx) in todo:
                        todo.remove((ny, nx))
                        stack.append((ny, nx))
        out.append((n, (x0, y0, x1 + 1, y1 + 1)))
    return sorted(out, reverse=True)


def excess(panel, seen, noise):
    """What the photo's panel differs by from the drawing `seen`, less the allowance: the camera's noise, and near an
    edge a part of the edge (a fifth of a pixel of misregistration, the lens' blur changing over the panel)."""
    d = panel - seen
    d = d - np.median(d, axis=(0, 1))  # the room's light in the dark parts
    lo = hi = seen
    for ax in (0, 1):
        lo = np.minimum(np.minimum(np.roll(lo, 1, ax), np.roll(lo, -1, ax)), lo)
        hi = np.maximum(np.maximum(np.roll(hi, 1, ax), np.roll(hi, -1, ax)), hi)
    allow = 2 * noise + 0.22 * (hi - lo) + 0.05 * seen
    e = np.sign(d) * np.maximum(np.abs(d) - allow, 0)
    e = blur(e, 1.0)
    for ax in (0, 1):  # the outermost pixels are half bezel in the photo: a difference there must be plain
        e = np.moveaxis(e, ax, 0)
        e[:EDGE] *= 0.3
        e[-EDGE:] *= 0.3
        e = np.moveaxis(e, 0, ax)
    return e, d


def compare(panel, seen, noise=3.0, masks=()):
    """The photo's panel against the simulator's picture as the camera would see it: dict(ok, clumps: the differences
    as (pixels, box), masked: those inside a mask with its reason, heat: the picture of the excess)."""
    e, _ = excess(panel, seen, noise)
    heat = np.abs(e).max(-1)
    # A mask hides only what is under it (and the lens's blur, 2 px round it): a difference reaching out of one counts.
    hot, open_, masked = heat > LIMIT, [], []
    clear = np.ones_like(hot)
    for m in masks:
        x0, y0, x1, y1 = (int(v) for v in m["box"])
        part = (slice(max(0, y0 - 2), y1 + 2), slice(max(0, x0 - 2), x1 + 2))
        under = np.zeros_like(hot)
        under[part] = hot[part]
        masked += [(n, box, m["why"]) for n, box in clumps(under & clear) if n >= CLUMP]
        clear[part] = False
    open_ = [(n, box) for n, box in clumps(hot & clear) if n >= CLUMP]
    return dict(ok=not open_, clumps=open_, masked=masked, heat=heat)
