//! The FT8 monitor's map views (FT8MAP-1 to FT8MAP-20): a fixed Mercator world map and a great-circle
//! (azimuthal equidistant) disc around the radio's own grid. The heard fields come from
//! [`crate::ftx_recent::RecentFields`]; the current band's confirmed QSOs are red dots from the QSO log.
//!
//! Both views draw the whole image themselves (a palette through [`ferrite_ui::theme::map`], then
//! [`ferrite_ui::gfx::blend`]), never `lcd.fill` for the map: `fill` treats the map as a theme colour and
//! outlines `LINE`/`DIM` in night red. Updates after the first draw only repaint the old and new fields' boxes.

use crate::data::{Data, Pos};
use crate::ftx_recent::{self, RecentFields, CAP as RING_CAP};
use crate::screens::lists::grid_pos;
use core::cell::RefCell;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
use core::f32::consts::PI;
use ferrite_core::ftx_qso::band_id;
use ferrite_core::sat::fmath::{atan2, cos, floor, sin, sqrt};
use ferrite_ui::gfx::*;
use ferrite_ui::theme;

use crate::screens::shared::Mix;

/// The map strap: rows 48..283, with the caption on 283..300 (FT8MAP-5, FT8MAP-12).
pub(crate) const MAP_Y: i32 = 48;
pub(crate) const MAP_H: i32 = 235;
pub(crate) const MAP_W: i32 = ferrite_core::ftx_map::MERC_W as i32;
/// The great-circle disc, in the map's own coordinates: centre (120, 117), radius 114 px = 180 degrees.
const GC_CX: f32 = 120.0;
const GC_CY: f32 = 117.0;
const GC_R: f32 = 114.0;

// The map is drawn from the theme's own tokens (FT8MAP-15): sea is the surface ground, land a green
// blended into it, heard fields amber, QSOs red, and the radio blue. Under night red the blends become
// distinct red levels; under Colour the same levels follow the chosen colour; daylight and cyberpunk get
// their own light and neon grounds.

/// A field's box in the map's local coordinates (x 0..239, y 0..234), inclusive.
#[derive(Clone, Copy, Default)]
struct Box2 {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    any: bool,
}

fn ceilf(x: f32) -> f32 {
    -floor(-x)
}

fn roundf(x: f32) -> f32 {
    floor(x + 0.5)
}

impl Box2 {
    fn add(&mut self, x: f32, y: f32) {
        let x0 = floor(x) as i32 - 1;
        let y0 = floor(y) as i32 - 1;
        let x1 = ceilf(x) as i32 + 1;
        let y1 = ceilf(y) as i32 + 1;
        if !self.any {
            *self = Box2 { x0, y0, x1, y1, any: true };
        } else {
            self.x0 = self.x0.min(x0);
            self.y0 = self.y0.min(y0);
            self.x1 = self.x1.max(x1);
            self.y1 = self.y1.max(y1);
        }
    }

    fn clip(&mut self) -> Option<(i32, i32, i32, i32)> {
        if !self.any {
            return None;
        }
        let x0 = self.x0.max(0);
        let y0 = self.y0.max(0);
        let x1 = self.x1.min(MAP_W - 1);
        let y1 = self.y1.min(MAP_H - 1);
        (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1, y1))
    }
}

/// The themed palette, mixed once a draw (FT8MAP-15): the two heard alphas over sea and land.
struct Palette {
    sea: u16,
    land: u16,
    heard: u16,
    qso: u16,
    me: u16,
}

impl Palette {
    fn new() -> Self {
        let sea = theme::map(SURFACE);
        Self {
            sea,
            land: blend(sea, theme::map(GREEN), 8),
            heard: theme::map(AMBER),
            qso: theme::map(RED),
            me: theme::map(BLUE),
        }
    }
}

/// The palette as the current theme draws it, for the tests and the theme coverage check.
#[cfg(test)]
pub(crate) fn colors() -> (u16, u16, u16, u16, u16) {
    let p = Palette::new();
    (p.sea, p.land, p.heard, p.qso, p.me)
}

/// FT8MAP-11, FT8MAP-15: the alpha a filled heard triangle would use. Kept for a future terrain map;
/// today the current band is solid and the other bands are outlines only (see [`cell_row`]).
#[allow(dead_code)]
pub(crate) const fn heard_alpha(current: bool) -> u8 {
    if current { 7 } else { 3 }
}

/// What the map last drew: its 32 drawn cells (field + band + triangle, as the ring encodes them) and the
/// identity that would make their boxes wrong (view, own grid, clock, theme, band). About 90 B in
/// `RadioData`; no 7 KB base map is kept (FT8MAP-12, FT8MAP-13).
pub struct MapMarks(RefCell<Marks>);

struct Marks {
    valid: bool,
    view: u8,
    own: [u8; 4],
    clock: bool,
    theme: u8,
    theme_color: u8,
    /// The previous frame's `band_id`, for erasing its red dots (FT8MAP-17).
    band: u8,
    cells: [u16; RING_CAP],
    len: u8,
    qso_n: u16,
    qso_ver: u32,
    /// The log's clear counter: a cleared and refilled log redraws whole, even at the same count.
    qso_gen: u32,
}

const _: () = assert!(core::mem::size_of::<MapMarks>() <= 128);

impl Default for MapMarks {
    fn default() -> Self {
        Self::new()
    }
}

impl MapMarks {
    pub const fn new() -> Self {
        Self(RefCell::new(Marks {
            valid: false,
            view: 0,
            own: [0; 4],
            clock: false,
            theme: 0,
            theme_color: 0,
            band: 0,
            cells: [0; RING_CAP],
            len: 0,
            qso_n: 0,
            qso_ver: 0,
            qso_gen: 0,
        }))
    }

    /// A confirmed QSO: the map redraws its red dots (FT8MAP-17).
    pub fn qso_changed(&self) {
        let mut m = self.0.borrow_mut();
        m.qso_ver = m.qso_ver.wrapping_add(1);
    }

    pub fn qso_version(&self) -> u32 {
        self.0.borrow().qso_ver
    }

    /// The page was cleared: the next draw is whole, not a patch.
    pub fn invalidate(&self) {
        self.0.borrow_mut().valid = false;
    }
}

/// A record's key within its field: which triangle, independent of the band (for current-band priority).
fn key(entry: u16) -> u16 {
    ftx_recent::field_of(entry) << 3 | ftx_recent::triangle_of(entry) as u16
}

/// The cells to draw, current band first in priority but drawn in any order: a non-current entry with the same
/// field and triangle is skipped when the current band has it (FT8MAP-19).
fn draw_cells(ring: Option<&RecentFields>, current_code: Option<u8>) -> ([u16; RING_CAP], usize) {
    let mut out = [0u16; RING_CAP];
    let mut n = 0usize;
    let Some(ring) = ring else { return (out, 0) };
    let len = ring.len();
    let mut keys = [0u16; RING_CAP];
    let mut nk = 0usize;
    // Current band's cells first, then the other bands' cells for a field + triangle the current band does not
    // already have (FT8MAP-19). One cell per field + triangle per frame.
    for pass in 0..2 {
        let mut i = 0;
        while i < len && n < RING_CAP {
            let e = ring.at(i).unwrap_or(0);
            let is_cur = Some(ftx_recent::band_of(e)) == current_code;
            let wanted = if pass == 0 { is_cur } else { !is_cur };
            if wanted && !out[..n].contains(&e) {
                let k = key(e);
                if !keys[..nk].contains(&k) {
                    keys[nk] = k;
                    nk += 1;
                    out[n] = e;
                    n += 1;
                }
            }
            i += 1;
        }
    }
    (out, n)
}

/// The current band's unique confirmed QSO grids, for the caption's `QSO` count and the red dots. A grid can be
/// in several records; it is drawn once (FT8MAP-17).
#[inline(never)]
pub(crate) fn qso_grids(data: &dyn Data, band: u8, out: &mut [u32]) -> usize {
    let mut n = 0usize;
    let total = data.ftx_qsos();
    for i in 0..total {
        let Some(q) = data.ftx_qso(i) else { continue };
        if q.doubtful || band_id(q.freq) != band || q.peer_grid == [0; 4] {
            continue;
        }
        if grid_pos(&q.peer_grid).is_none() {
            continue;
        }
        let g = u32::from_le_bytes(q.peer_grid);
        if !out[..n].contains(&g) {
            if n == out.len() {
                break;
            }
            out[n] = g;
            n += 1;
        }
    }
    n
}

/// The caption's `fields` count: the current band's unique field + triangle (FT8MAP-20).
pub(crate) fn field_count(ring: Option<&RecentFields>, current_code: Option<u8>) -> u16 {
    let Some(ring) = ring else { return 0 };
    let Some(code) = current_code else { return 0 };
    let mut keys = [0u16; RING_CAP];
    let mut n = 0usize;
    for i in 0..ring.len() {
        let e = ring.at(i).unwrap_or(0);
        if ftx_recent::band_of(e) != code {
            continue;
        }
        let k = key(e);
        if !keys[..n].contains(&k) {
            keys[n] = k;
            n += 1;
        }
    }
    n as u16
}

/// Where this draw reads the map. On the radio the tables are the SPI part; a host build with no part uses the
/// tables built into it, so the tests and the simulator keep the map.
struct MapSrc<'a> {
    data: &'a dyn Data,
    spi: bool,
    /// Recent SPI pages, so a map draw is not one flash read a byte.
    cache: RefCell<[(u32, [u8; 64]); 4]>,
}

/// 0: not checked yet, 1: the SPI map is good, 2: it is missing or damaged. Checked once per power-on.
static MAP_CHECK: AtomicU8 = AtomicU8::new(0);

fn map_on_spi(data: &dyn Data) -> bool {
    match MAP_CHECK.load(Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let ok = ferrite_core::ftx_map::check(&mut |a, b| data.data_read(a, b));
            MAP_CHECK.store(if ok { 1 } else { 2 }, Relaxed);
            ok
        }
    }
}

impl<'a> MapSrc<'a> {
    fn open(data: &'a dyn Data) -> Self {
        let spi = map_on_spi(data);
        Self { data, spi, cache: RefCell::new([(u32::MAX, [0; 64]); 4]) }
    }

    /// One equirectangular land row, 90 bytes, in storage order.
    fn land_row(&self, v: usize, out: &mut [u8; 90]) -> bool {
        let off = ferrite_core::ftx_map::LAND_OFF + (v * 90) as u32;
        if self.spi {
            return ferrite_core::ftx_map::read_body(&mut |a, b| self.data.data_read(a, b), off, out);
        }
        self.bytes(off, out)
    }

    fn bytes(&self, off: u32, buf: &mut [u8]) -> bool {
        if self.spi {
            return self.spi_bytes(off, buf);
        }
        #[cfg(not(target_os = "none"))]
        {
            host_bytes(off, buf)
        }
        #[cfg(target_os = "none")]
        {
            let _ = (off, buf);
            false
        }
    }

    fn byte(&self, off: u32) -> u8 {
        let mut b = [0u8; 1];
        if self.bytes(off, &mut b) { b[0] } else { 0 }
    }

    fn spi_bytes(&self, off: u32, buf: &mut [u8]) -> bool {
        let mut done = 0usize;
        while done < buf.len() {
            let at = off + done as u32;
            let page = at / 64;
            let slot = (page as usize) % 4;
            let mut cache = self.cache.borrow_mut();
            if cache[slot].0 != page {
                let mut piece = [0u8; 64];
                let base = page * 64;
                let n = (ferrite_core::ftx_map::BODY as u32 - base).min(64) as usize;
                if n == 0 || !ferrite_core::ftx_map::read_body(&mut |a, b| self.data.data_read(a, b), base, &mut piece[..n]) {
                    return false;
                }
                cache[slot] = (page, piece);
            }
            let i = (at % 64) as usize;
            let n = (64 - i).min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&cache[slot].1[i..i + n]);
            done += n;
        }
        true
    }
}

#[cfg(not(target_os = "none"))]
fn host_bytes(off: u32, buf: &mut [u8]) -> bool {
    use crate::screens::ftx_map_data::{LAND, MERC, MERC_Y};
    let land = LAND.len();
    let merc = land + MERC.len();
    let all = merc + MERC_Y.len();
    let start = off as usize;
    if start + buf.len() > all {
        return false;
    }
    for (i, d) in buf.iter_mut().enumerate() {
        let at = start + i;
        *d = if at < land {
            LAND[at]
        } else if at < merc {
            MERC[at - land]
        } else {
            MERC_Y[at - merc]
        };
    }
    true
}

/// A latitude/longitude (degrees) to the Mercator bitmap's pixel (FT8MAP-5). The latitude is clamped to ±84°
/// before the `u8` table is read: a 4-character square's centre can be at ±89.5°.
pub fn merc_xy(lat: i32, lon: i32) -> (i32, i32) {
    merc_xy_on(None, lat, lon)
}

fn merc_xy_on(src: Option<&MapSrc<'_>>, lat: i32, lon: i32) -> (i32, i32) {
    let lat = lat.clamp(-840_000_000, 840_000_000);
    let idx = ((lat as i64 + 900_000_000) * 2 + 5_000_000) / 10_000_000;
    let x = ((lon as i64 + 1_800_000_000) * MAP_W as i64 + 1_800_000_000) / 3_600_000_000;
    (x.clamp(0, (MAP_W - 1) as i64) as i32, merc_y(src, idx.clamp(0, 360) as usize) as i32)
}

fn merc_y(src: Option<&MapSrc<'_>>, idx: usize) -> u8 {
    match src {
        Some(s) => s.byte(ferrite_core::ftx_map::MERC_Y_OFF + idx as u32),
        None => {
            #[cfg(not(target_os = "none"))]
            {
                crate::screens::ftx_map_data::MERC_Y[idx]
            }
            #[cfg(target_os = "none")]
            {
                let _ = idx;
                0
            }
        }
    }
}

fn merc_pt(src: &MapSrc<'_>, lat: f32, lon: f32) -> (f32, f32) {
    let lat = lat.clamp(-84.0, 84.0);
    let idx = roundf((lat + 90.0) * 2.0).clamp(0.0, 360.0) as usize;
    let y = merc_y(Some(src), idx) as f32;
    let x = (lon + 180.0) / 360.0 * MAP_W as f32;
    (x, y)
}

/// The great-circle (azimuthal equidistant) projection: the radio at (120, 117), north up, `c / π * R` from
/// the centre (FT8MAP-6). Returns the local point and the angular distance.
fn gc_point(lat: f32, lon: f32, own_lat: f32, own_lon: f32) -> Option<(f32, f32, f32)> {
    let p1 = own_lat.to_radians();
    let l1 = own_lon.to_radians();
    let p2 = lat.to_radians();
    let l2 = lon.to_radians();
    let dp = p2 - p1;
    let dl = l2 - l1;
    let a = sin(dp * 0.5) * sin(dp * 0.5) + cos(p1) * cos(p2) * sin(dl * 0.5) * sin(dl * 0.5);
    let c = 2.0 * atan2(sqrt(a), sqrt(1.0 - a));
    if c > PI + 0.0005 {
        return None;
    }
    let th = atan2(sin(dl) * cos(p2), cos(p1) * sin(p2) - sin(p1) * cos(p2) * cos(dl));
    let r = c / PI * GC_R;
    Some((GC_CX + r * sin(th), GC_CY - r * cos(th), c))
}

/// A great-circle point as the disc draws it (FT8MAP-6), for the tests and the fixed point checks.
pub fn project_gc(lat: f32, lon: f32, own_lat: f32, own_lon: f32) -> Option<(f32, f32)> {
    gc_point(lat, lon, own_lat, own_lon).map(|(x, y, _)| (x, y))
}

fn gc_vertex(lat: f32, lon: f32, own_lat: f32, own_lon: f32) -> Option<(f32, f32)> {
    gc_point(lat, lon, own_lat, own_lon).and_then(|(x, y, c)| (c <= PI - 0.0005).then_some((x, y)))
}

fn land_uv(lat: f32, lon: f32) -> (usize, usize) {
    let mut lon = lon;
    while lon < -180.0 {
        lon += 360.0;
    }
    while lon >= 180.0 {
        lon -= 360.0;
    }
    let u = (((lon + 180.0) / 360.0 * 720.0) as i32).clamp(0, 719) as usize;
    let v = (((90.0 - lat.clamp(-90.0, 90.0)) / 180.0 * 360.0) as i32).clamp(0, 359) as usize;
    (u, v)
}

/// Whether the inverse sample of disc pixel `(x, y)` is land, from the tables built into a host build.
#[cfg(test)]
pub(crate) fn gc_sample_land(x: i32, y: i32, own_lat: f32, own_lon: f32) -> Option<bool> {
    let (lat, lon) = gc_latlon(x, y, own_lat, own_lon)?;
    let (u, v) = land_uv(lat, lon);
    let bit = crate::screens::ftx_map_data::LAND[v * 90 + u / 8];
    Some(bit & (0x80 >> (u % 8)) != 0)
}

fn land_at(src: &MapSrc<'_>, lat: f32, lon: f32) -> bool {
    let (u, v) = land_uv(lat, lon);
    let bit = src.byte(ferrite_core::ftx_map::LAND_OFF + (v * 90 + u / 8) as u32);
    bit & (0x80 >> (u % 8)) != 0
}

/// The latitude and longitude a disc pixel samples. `None` outside the disc. Same inverse as the old per-pixel draw.
fn gc_latlon(x: i32, y: i32, own_lat: f32, own_lon: f32) -> Option<(f32, f32)> {
    let dx = x as f32 - GC_CX;
    let dy = GC_CY - y as f32;
    let r = sqrt(dx * dx + dy * dy);
    if r > GC_R {
        return None;
    }
    let c = r / GC_R * PI;
    // Forward: x = cx + r sin θ, y = cy - r cos θ, so dx = r sin θ and dy = cy - y = r cos θ.
    let th = atan2(dx, dy);
    let p1 = own_lat.to_radians();
    let l1 = own_lon.to_radians();
    let v = (cos(c) * sin(p1) + sin(c) * cos(p1) * cos(th)).clamp(-1.0, 1.0);
    let phi = atan2(v, sqrt(1.0 - v * v));
    let lam = l1 + atan2(sin(th) * sin(c) * cos(p1), cos(c) - sin(p1) * sin(phi));
    Some((phi.to_degrees(), lam.to_degrees()))
}

fn gc_base(src: &MapSrc<'_>, x: i32, y: i32, own_lat: f32, own_lon: f32, pal: &Palette) -> u16 {
    match gc_latlon(x, y, own_lat, own_lon) {
        Some((lat, lon)) if land_at(src, lat, lon) => pal.land,
        _ => pal.sea,
    }
}

/// Pixels whose inverse sample falls in land cell `(u, v)`. The cell is half a degree, so the corner box plus a
/// two-pixel margin holds them; each candidate is accepted only by the same inverse the old draw used.
fn for_land_cell(u: usize, v: usize, own_lat: f32, own_lon: f32, mut f: impl FnMut(i32, i32)) {
    let lon0 = -180.0 + u as f32 * 0.5;
    let lat1 = 90.0 - v as f32 * 0.5;
    let corners = [(lat1, lon0), (lat1, lon0 + 0.5), (lat1 - 0.5, lon0), (lat1 - 0.5, lon0 + 0.5), (lat1 - 0.25, lon0 + 0.25)];
    let mut x0 = MAP_W;
    let mut y0 = MAP_H;
    let mut x1 = -1;
    let mut y1 = -1;
    let mut boxed = true;
    for &(lat, lon) in &corners {
        match gc_point(lat, lon, own_lat, own_lon) {
            Some((x, y, _)) => {
                let x = x as i32;
                let y = y as i32;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
            None => boxed = false,
        }
    }
    if !boxed {
        x0 = 0;
        y0 = 0;
        x1 = MAP_W - 1;
        y1 = MAP_H - 1;
    } else {
        x0 = (x0 - 2).max(0);
        y0 = (y0 - 2).max(0);
        x1 = (x1 + 2).min(MAP_W - 1);
        y1 = (y1 + 2).min(MAP_H - 1);
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            if let Some((lat, lon)) = gc_latlon(x, y, own_lat, own_lon) {
                if land_uv(lat, lon) == (u, v) {
                    f(x, y);
                }
            }
        }
    }
}

fn merc_base(src: &MapSrc<'_>, x: i32, y: i32, pal: &Palette) -> u16 {
    let byte = src.byte(ferrite_core::ftx_map::MERC_OFF + (y as usize * 30 + (x as usize) / 8) as u32);
    if byte & (0x80 >> (x as usize % 8)) != 0 {
        pal.land
    } else {
        pal.sea
    }
}

/// A triangle's horizontal span at pixel centre `yc`: two edge crossings, clipped by the caller.
fn tri_span(v: &[(i16, i16); 3], yc: f32) -> Option<(i32, i32)> {
    let mut xs = [0.0f32; 3];
    let mut n = 0usize;
    for i in 0..3 {
        let (x0, y0) = (v[i].0 as f32, v[i].1 as f32);
        let (x1, y1) = (v[(i + 1) % 3].0 as f32, v[(i + 1) % 3].1 as f32);
        if (y0 <= yc && yc < y1) || (y1 <= yc && yc < y0) {
            let t = (yc - y0) / (y1 - y0);
            xs[n] = x0 + t * (x1 - x0);
            n += 1;
        }
    }
    if n < 2 {
        return None;
    }
    let (mut a, mut b) = (xs[0], xs[1]);
    if a > b {
        core::mem::swap(&mut a, &mut b);
    }
    Some((ceilf(a) as i32, floor(b) as i32))
}

/// One pixel of a cell outline (absolute screen x, clipped to the row buffer).
fn outline_px(row: &mut [u16], x0: i32, x: f32, heard: u16) {
    let x = roundf(x) as i32;
    if x >= x0 && x < x0 + row.len() as i32 {
        row[(x - x0) as usize] = heard;
    }
}

/// A cell's row: the current band is solid, the other bands are a one-pixel outline (FT8MAP-19).
fn cell_row(row: &mut [u16], x0: i32, c: &Cell, y: i32, heard: u16) {
    if c.current {
        let span = tri_span(&c.tri, y as f32 + 0.5);
        let Some((a, b)) = span else { return };
        let (a, b) = (a.max(x0), b.min(x0 + row.len() as i32 - 1));
        for x in a..=b {
            let i = (x - x0) as usize;
            row[i] = blend(row[i], heard, 15);
        }
        return;
    }
    // Outline only: all three edges, so the other bands stay readable without hiding the current one.
    let yc = y as f32 + 0.5;
    for i in 0..3 {
        let (ax, ay) = (c.tri[i].0 as f32, c.tri[i].1 as f32);
        let (bx, by) = (c.tri[(i + 1) % 3].0 as f32, c.tri[(i + 1) % 3].1 as f32);
        if (by - ay).abs() < 0.01 {
            if ay >= y as f32 && ay < y as f32 + 1.0 {
                let (mut a, mut b) = (ax, bx);
                if a > b {
                    core::mem::swap(&mut a, &mut b);
                }
                let a = ceilf(a) as i32;
                let b = floor(b) as i32;
                for x in a.max(x0)..=b.min(x0 + row.len() as i32 - 1) {
                    row[(x - x0) as usize] = heard;
                }
            }
        } else if (ay <= yc && yc < by) || (by <= yc && yc < ay) {
            let t = (yc - ay) / (by - ay);
            outline_px(row, x0, ax + t * (bx - ax), heard);
        }
    }
}

/// A projected cell: its screen triangle and whether the current band draws it.
#[derive(Clone, Copy)]
struct Cell {
    /// Screen pixels: the map is 240 x 235, so 16 bits keep the whole scratch table in 512 B.
    tri: [(i16, i16); 3],
    current: bool,
    field: u16,
}

impl Cell {
    fn bbox(&self) -> Box2 {
        let mut b = Box2::default();
        for &(x, y) in &self.tri {
            b.add(x as f32, y as f32);
        }
        b
    }
}

#[inline(never)]
fn cells_merc(src: &MapSrc<'_>, entries: &[u16], current_code: Option<u8>) -> ([Cell; RING_CAP], usize) {
    let mut out = [Cell { tri: [(0, 0); 3], current: false, field: 0 }; RING_CAP];
    let mut n = 0usize;
    for &e in entries {
        let field = ftx_recent::field_of(e);
        let (verts, _) = ftx_recent::triangle_vertices(field, ftx_recent::triangle_of(e));
        let mut tri = [(0.0, 0.0); 3];
        let mut ok = true;
        for i in 0..3 {
            let (lat, lon) = verts[i];
            // A field vertex beyond ±84° would fall off the Mercator table: skip the whole triangle (FT8MAP-5).
            if lat.abs() > 84.0 {
                ok = false;
                break;
            }
            tri[i] = merc_pt(src, lat, lon);
        }
        if ok {
            let tri = [(tri[0].0 as i16, tri[0].1 as i16), (tri[1].0 as i16, tri[1].1 as i16), (tri[2].0 as i16, tri[2].1 as i16)];
            out[n] = Cell { tri, current: Some(ftx_recent::band_of(e)) == current_code, field };
            n += 1;
        }
    }
    (out, n)
}

#[inline(never)]
fn cells_gc(entries: &[u16], current_code: Option<u8>, own: Pos) -> ([Cell; RING_CAP], usize) {
    let own_lat = own.lat as f32 / 1e7;
    let own_lon = own.lon as f32 / 1e7;
    let mut out = [Cell { tri: [(0, 0); 3], current: false, field: 0 }; RING_CAP];
    let mut n = 0usize;
    for &e in entries {
        let field = ftx_recent::field_of(e);
        let (verts, _) = ftx_recent::triangle_vertices(field, ftx_recent::triangle_of(e));
        let mut tri = [(0.0, 0.0); 3];
        let mut ok = true;
        for i in 0..3 {
            let (lat, lon) = verts[i];
            match gc_vertex(lat, lon, own_lat, own_lon) {
                Some(p) => tri[i] = p,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            let tri = [(tri[0].0 as i16, tri[0].1 as i16), (tri[1].0 as i16, tri[1].1 as i16), (tri[2].0 as i16, tri[2].1 as i16)];
            out[n] = Cell { tri, current: Some(ftx_recent::band_of(e)) == current_code, field };
            n += 1;
        }
    }
    (out, n)
}


// The drawing, one file per UI (ui/UI-LAYERS.md). Its contract: `draw`.
super::layout!("ftx_map");
pub(crate) use layout::draw;
