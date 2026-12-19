//! The FTX map views' drawing on the RT-950 Pro (`ui-rt950`, the default UI).

use super::*;
use crate::data::{Data, Pos};
use crate::ftx;
use crate::screens::ftx::Ftx;
use ferrite_ui::assets::UI_12;
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;
use ferrite_ui::theme;
use ufmt::uwrite;

pub(super) fn own_marker(lcd_row: &mut [u16], x0: i32, y: i32, own: (i32, i32), pal: &Palette) {
    let (ox, oy) = own;
    for dy in -4..=4 {
        for dx in -4..=4 {
            let x = ox + dx;
            let yy = oy + dy;
            if !(0..MAP_W).contains(&x) || yy != y || x < x0 || x >= x0 + lcd_row.len() as i32 {
                continue;
            }
            let i = (x - x0) as usize;
            lcd_row[i] = BLACK;
        }
    }
    for dy in -3..=3 {
        for dx in -3..=3 {
            if dx * dx + dy * dy > 9 {
                continue;
            }
            let x = ox + dx;
            let yy = oy + dy;
            if !(0..MAP_W).contains(&x) || yy != y || x < x0 || x >= x0 + lcd_row.len() as i32 {
                continue;
            }
            lcd_row[(x - x0) as usize] = pal.me;
        }
    }
}

pub(super) fn draw_dot(lcd: &mut impl Panel, x: i32, y: i32, c: u16) {
    if !(0..MAP_W).contains(&x) || !(0..MAP_H).contains(&y) {
        return;
    }
    let x0 = (x - 1).clamp(0, MAP_W - 1);
    let x1 = (x + 1).clamp(0, MAP_W - 1);
    let y0 = (y - 1).clamp(0, MAP_H - 1);
    let y1 = (y + 1).clamp(0, MAP_H - 1);
    lcd.window(x0, MAP_Y + y0, x1, MAP_Y + y1);
    let w = (x1 - x0 + 1) as u32;
    for _ in y0..=y1 {
        lcd.push(c, w);
    }
}

pub(super) fn mercator_dot(src: &MapSrc<'_>, g: u32) -> Option<(i32, i32)> {
    let grid = g.to_le_bytes();
    let p = grid_pos(&grid)?;
    Some(merc_xy_on(Some(src), p.lat, p.lon))
}

pub(super) fn gc_dot(g: u32, own: Pos) -> Option<(i32, i32)> {
    let grid = g.to_le_bytes();
    let p = grid_pos(&grid)?;
    let (x, y) = project_gc(p.lat as f32 / 1e7, p.lon as f32 / 1e7, own.lat as f32 / 1e7, own.lon as f32 / 1e7)?;
    ((0.0..MAP_W as f32).contains(&x) && (0.0..MAP_H as f32).contains(&y)).then_some((x as i32, y as i32))
}

#[inline(never)]
pub(super) fn draw_mercator_full(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, cells: &[Cell], own: Option<(i32, i32)>, dots: &[u32]) {
    let mut y = 0;
    while y < MAP_H {
        for half in 0..2i32 {
            let x0 = half * 120;
            let mut row = [pal.sea; 120];
            for (i, px) in row.iter_mut().enumerate() {
                *px = merc_base(src, x0 + i as i32, y, pal);
            }
            for c in cells {
                cell_row(&mut row, x0, c, y, pal.heard);
            }
            if let Some(own) = own {
                own_marker(&mut row, x0, y, own, pal);
            }
            lcd.window(x0, MAP_Y + y, x0 + 119, MAP_Y + y);
            lcd.push_buf(&row);
        }
        y += 1;
    }
    for &g in dots {
        if let Some((x, y)) = mercator_dot(src, g) {
            draw_dot(lcd, x, y, pal.qso);
        }
    }
}

/// The great-circle base (FT8MAP-14): sea first, then `LAND` read in storage order and each land cell projected
/// onto the pixels whose inverse sample falls in it. Heard cells, the own marker and QSO dots go on afterwards.
#[inline(never)]
pub(super) fn draw_gc_full(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, cells: &[Cell], own: Pos, dots: &[u32]) {
    let own_lat = own.lat as f32 / 1e7;
    let own_lon = own.lon as f32 / 1e7;
    for y in 0..MAP_H {
        lcd.window(0, MAP_Y + y, MAP_W - 1, MAP_Y + y);
        lcd.push(pal.sea, MAP_W as u32);
    }
    let mut row = [0u8; 90];
    for v in 0..360 {
        if !src.land_row(v, &mut row) {
            break;
        }
        for u in 0..720 {
            if row[u / 8] & (0x80 >> (u % 8)) == 0 {
                continue;
            }
            for_land_cell(u, v, own_lat, own_lon, |x, y| {
                lcd.window(x, MAP_Y + y, x, MAP_Y + y);
                lcd.push(pal.land, 1);
            });
        }
    }
    draw_cells_gc(src, lcd, pal, cells, own);
    for &g in dots {
        if let Some((x, y)) = gc_dot(g, own) {
            draw_dot(lcd, x, y, pal.qso);
        }
    }
}

/// Repaint one box of the base image (Mercator or the disc), for erasing old cells and old red dots.
#[inline(never)]
pub(super) fn repaint_box_merc(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, b: (i32, i32, i32, i32)) {
    let (x0, y0, x1, y1) = b;
    for y in y0..=y1 {
        for half in 0..2i32 {
            let hx = half * 120;
            let a = x0.max(hx);
            let e = x1.min(hx + 119);
            if a > e {
                continue;
            }
            let mut row = [pal.sea; 120];
            for x in a..=e {
                row[(x - hx) as usize] = merc_base(src, x, y, pal);
            }
            lcd.window(a, MAP_Y + y, e, MAP_Y + y);
            lcd.push_buf(&row[(a - hx) as usize..=(e - hx) as usize]);
        }
    }
}

#[inline(never)]
pub(super) fn repaint_box_gc(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, own: Pos, b: (i32, i32, i32, i32)) {
    let (x0, y0, x1, y1) = b;
    let own_lat = own.lat as f32 / 1e7;
    let own_lon = own.lon as f32 / 1e7;
    for y in y0..=y1 {
        for half in 0..2i32 {
            let hx = half * 120;
            let a = x0.max(hx);
            let e = x1.min(hx + 119);
            if a > e {
                continue;
            }
            let mut row = [pal.sea; 120];
            for x in a..=e {
                row[(x - hx) as usize] = gc_base(src, x, y, own_lat, own_lon, pal);
            }
            lcd.window(a, MAP_Y + y, e, MAP_Y + y);
            lcd.push_buf(&row[(a - hx) as usize..=(e - hx) as usize]);
        }
    }
}

/// Draw the cells of one field atomically in their box, so that two of its triangles never erase each other.
#[inline(never)]
pub(super) fn draw_field_merc(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, cells: &[Cell], field: u16) {
    let mut b = Box2::default();
    for c in cells.iter().filter(|c| c.field == field) {
        for &(x, y) in &c.tri {
            b.add(x as f32, y as f32);
        }
    }
    let Some((x0, y0, x1, y1)) = b.clip() else { return };
    for y in y0..=y1 {
        for half in 0..2i32 {
            let hx = half * 120;
            let a = x0.max(hx);
            let e = x1.min(hx + 119);
            if a > e {
                continue;
            }
            let mut row = [pal.sea; 120];
            for x in a..=e {
                row[(x - hx) as usize] = merc_base(src, x, y, pal);
            }
            for c in cells.iter().filter(|c| c.field == field) {
                cell_row(&mut row, hx, c, y, pal.heard);
            }
            lcd.window(a, MAP_Y + y, e, MAP_Y + y);
            lcd.push_buf(&row[(a - hx) as usize..=(e - hx) as usize]);
        }
    }
}

/// Draw all new cells in one pass over their union box. Great-circle field boxes can overlap (a field near
/// the rim projects far across the disc), so drawing them one at a time would let a later box erase an
/// earlier field.
#[inline(never)]
pub(super) fn draw_cells_gc(src: &MapSrc<'_>, lcd: &mut impl Panel, pal: &Palette, cells: &[Cell], own: Pos) {
    let own_lat = own.lat as f32 / 1e7;
    let own_lon = own.lon as f32 / 1e7;
    let mut b = Box2::default();
    for c in cells {
        for &(x, y) in &c.tri {
            b.add(x as f32, y as f32);
        }
    }
    let Some((x0, y0, x1, y1)) = b.clip() else { return };
    for y in y0..=y1 {
        for half in 0..2i32 {
            let hx = half * 120;
            let a = x0.max(hx);
            let e = x1.min(hx + 119);
            if a > e {
                continue;
            }
            let mut row = [pal.sea; 120];
            for x in a..=e {
                row[(x - hx) as usize] = gc_base(src, x, y, own_lat, own_lon, pal);
            }
            for c in cells {
                cell_row(&mut row, hx, c, y, pal.heard);
            }
            lcd.window(a, MAP_Y + y, e, MAP_Y + y);
            lcd.push_buf(&row[(a - hx) as usize..=(e - hx) as usize]);
        }
    }
}

pub(super) fn clear_strap(lcd: &mut impl Panel) {
    lcd.fill(0, MAP_Y, MAP_W, 300 - MAP_Y, BG);
}

pub(super) fn centre_text(lcd: &mut impl Panel, text: &[u8], y: i32, color: u16) {
    let x = (MAP_W - text4_width(text, &UI_12)) / 2;
    lcd.text4(x, y, text, &UI_12, color, BG);
}

#[inline(never)]
pub(super) fn draw_caption(lcd: &mut impl Panel, s: Ftx, own: Option<[u8; 4]>, fields: u16, qsos: u16) {
    lcd.fill(0, 283, MAP_W, 17, BG);
    let name = ftx::band_label(&s);
    lcd.text4(6, 296, name.as_bytes(), &UI_12, SUB, BG);
    let bx = 6 + text4_width(name.as_bytes(), &UI_12) + 4;
    // The raw constant: `fill` runs it through `theme::map` itself, so the block matches the triangles once.
    lcd.fill(bx, 290, 6, 6, AMBER);
    let mut text = Buf::<32>::new();
    let _ = uwrite!(text, "{} fields  {} QSO", fields, qsos);
    lcd.text4(bx + 10, 296, text.as_bytes(), &UI_12, SUB, BG);
    if let Some(g) = own {
        let w = text4_width(&g, &UI_12);
        lcd.text4(MAP_W - 6 - w, 296, &g, &UI_12, TEXT, BG);
    } else {
        let w = text4_width(b"Set grid", &UI_12);
        lcd.text4(MAP_W - 6 - w, 296, b"Set grid", &UI_12, AMBER, BG);
    }
}

pub(super) fn same_cells(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && a.iter().all(|e| b.contains(e))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn remember(m: &mut Marks, view: u8, own: [u8; 4], clock: bool, theme: u8, color: u8, band: u8, qn: u16, gen: u32, entries: &[u16]) {
    let n = entries.len().min(RING_CAP);
    m.cells[..n].copy_from_slice(&entries[..n]);
    m.len = n as u8;
    m.valid = true;
    m.view = view;
    m.own = own;
    m.clock = clock;
    m.theme = theme;
    m.theme_color = color;
    m.band = band;
    m.qso_n = qn;
    m.qso_gen = gen;
}

/// Draw the monitor page's map view. `cleared` says the page was emptied (a new screen, settings round trip).
#[inline(never)]
pub(crate) fn draw(s: Ftx, app: &mut crate::App, lcd: &mut impl Panel, data: &dyn Data, cleared: bool) {
    // The map writes pixels row by row and can never be replayed by `canvas::fresh`. Make that recording pass
    // fall over at once: a full great-circle pass would otherwise be computed here and thrown away, then
    // computed again by the direct pass (twice the work and twice the watch-dog window).
    if lcd.offscreen() {
        lcd.window(0, 0, 0, 0);
        return;
    }
    // A recording pass may be thrown away (`canvas::fresh` falls back when the screen writes pixels itself);
    let clock = app.sat_now().is_some();
    let own_grid = ftx::effective_grid4(app, data);
    let own_g = own_grid.unwrap_or([0; 4]);
    let ring = data.ftx_recent();
    let ring_ver = ring.map_or(0, |r| r.version());
    let band = band_id(ftx::rx_freq(&s));
    let current_code = ftx_recent::band_code(band);
    let marks = data.map_marks();
    let qver = marks.map_or(0, |m| m.qso_version());
    let qso_gen = data.ftx_qso_clear_gen();
    let theme_id = theme::get();
    let color = theme::color();
    let hash = (Mix::new()
        .h(&s.view)
        .h(&s.band)
        .h(&ring_ver)
        .h(&own_grid)
        .h(&clock)
        .h(&qver)
        .h(&qso_gen)
        .h(&theme_id)
        .h(&color)
        .h(&data.version())
        .get())
        | 0x8000_0000;
    if !app.dirty(crate::screens::shared::R_MAP, hash) {
        return;
    }
    if !clock {
        if let Some(m) = marks {
            m.invalidate();
        }
        clear_strap(lcd);
        centre_text(lcd, b"Waiting for clock", MAP_Y + MAP_H / 2, SUB);
        draw_caption(lcd, s, own_grid, 0, 0);
        return;
    }
    let pal = Palette::new();
    let mut grids = [0u32; 64];
    let qn = qso_grids(data, band, &mut grids);
    let qsos = qn as u16;
    let (entries, n) = draw_cells(ring, current_code);
    let fields = field_count(ring, current_code);
    if s.view == 2 && own_grid.is_none() {
        if let Some(m) = marks {
            m.invalidate();
        }
        clear_strap(lcd);
        centre_text(lcd, b"Set grid", MAP_Y + MAP_H / 2, AMBER);
        draw_caption(lcd, s, own_grid, fields, qsos);
        return;
    }
    let src = MapSrc::open(data);
    let (cells, cn) = if s.view == 2 {
        cells_gc(&entries[..n], current_code, grid_pos(&own_grid.unwrap()).unwrap())
    } else {
        cells_merc(&src, &entries[..n], current_code)
    };
    let full = cleared
        || marks.is_none()
        || {
            let m = marks.unwrap().0.borrow();
            !m.valid
                || m.view != s.view
                || m.own != own_g
                || m.clock != clock
                || m.theme != theme_id
                || m.theme_color != color
                || qn < m.qso_n as usize
                || m.qso_gen != qso_gen
        };
    /// The old cells to erase, copied out of [`MapMarks`] before it is updated.
    #[derive(Clone, Copy)]
    struct Patch {
        old: [u16; RING_CAP],
        old_len: u8,
        band_changed: bool,
        old_band: u8,
    }
    let mut patch: Option<Patch> = None;
    if !full {
        let mm = marks.unwrap();
        let mut m = mm.0.borrow_mut();
        let mut old = [0u16; RING_CAP];
        let old_len = m.len;
        old[..old_len as usize].copy_from_slice(&m.cells[..old_len as usize]);
        let band_changed = m.band != band;
        let cells_changed = !same_cells(&old[..old_len as usize], &entries[..n]);
        if band_changed || cells_changed {
            patch = Some(Patch { old, old_len, band_changed, old_band: m.band });
        }
        remember(&mut m, s.view, own_g, clock, theme_id, color, band, qn as u16, qso_gen, &entries[..n]);
    } else if let Some(mm) = marks {
        remember(
            &mut mm.0.borrow_mut(),
            s.view,
            own_g,
            clock,
            theme_id,
            color,
            band,
            qn as u16,
            qso_gen,
            &entries[..n],
        );
    }

    if s.view == 2 {
        let own = grid_pos(&own_grid.unwrap()).unwrap();
        if let Some(p) = patch {
            // Erase all old fields' boxes; then the old band's red dots (FT8MAP-13, FT8MAP-17).
            let (old_cells, ocn) = cells_gc(&p.old[..p.old_len as usize], current_code, own);
            for c in &old_cells[..ocn] {
                if let Some(b) = c.bbox().clip() {
                    repaint_box_gc(&src, lcd, &pal, own, b);
                }
            }
            if p.band_changed {
                let mut old_grids = [0u32; 64];
                let old_n = qso_grids(data, p.old_band, &mut old_grids);
                for &g in &old_grids[..old_n] {
                    if let Some((x, y)) = gc_dot(g, own) {
                        let b = (x - 1, y - 1, x + 1, y + 1);
                        repaint_box_gc(&src, lcd, &pal, own, (b.0.max(0), b.1.max(0), b.2.min(MAP_W - 1), b.3.min(MAP_H - 1)));
                    }
                }
            }
            draw_cells_gc(&src, lcd, &pal, &cells[..cn], own);
        } else if full {
            draw_gc_full(&src, lcd, &pal, &cells[..cn], own, &grids[..qn]);
        }
        {
            // A patched box may have covered the centre: draw the own marker again (FT8MAP-13). Nine by nine
            // pixels, so doing it on every map draw is cheap and cannot leave the centre patched over.
            let own_xy = (GC_CX as i32, GC_CY as i32);
            let mut row = [pal.sea; 240];
            let x0 = (own_xy.0 - 4).max(0);
            let x1 = (own_xy.0 + 4).min(MAP_W - 1);
            for y in (own_xy.1 - 4).max(0)..=(own_xy.1 + 4).min(MAP_H - 1) {
                for x in x0..=x1 {
                    row[x as usize] = gc_base(&src, x, y, own.lat as f32 / 1e7, own.lon as f32 / 1e7, &pal);
                }
                own_marker(&mut row, 0, y, own_xy, &pal);
                lcd.window(x0, MAP_Y + y, x1, MAP_Y + y);
                lcd.push_buf(&row[x0 as usize..x1 as usize + 1]);
            }
        }
        // Dots go on top of every triangle. With the cells unchanged, drawing them again is enough.
        for &g in &grids[..qn] {
            if let Some((x, y)) = gc_dot(g, own) {
                draw_dot(lcd, x, y, pal.qso);
            }
        }
    } else {
        let own_xy = own_grid.and_then(|g| grid_pos(&g)).map(|p| merc_xy_on(Some(&src), p.lat, p.lon));
        if let Some(p) = patch {
            let (old_cells, ocn) = cells_merc(&src, &p.old[..p.old_len as usize], current_code);
            for c in &old_cells[..ocn] {
                if let Some(b) = c.bbox().clip() {
                    repaint_box_merc(&src, lcd, &pal, b);
                }
            }
            if p.band_changed {
                let mut old_grids = [0u32; 64];
                let old_n = qso_grids(data, p.old_band, &mut old_grids);
                for &g in &old_grids[..old_n] {
                    if let Some((x, y)) = mercator_dot(&src, g) {
                        let b = (x - 1, y - 1, x + 1, y + 1);
                        repaint_box_merc(&src, lcd, &pal, (b.0.max(0), b.1.max(0), b.2.min(MAP_W - 1), b.3.min(MAP_H - 1)));
                    }
                }
            }
            let mut fields_done = [0u16; RING_CAP];
            let mut nd = 0usize;
            for c in &cells[..cn] {
                if !fields_done[..nd].contains(&c.field) {
                    fields_done[nd] = c.field;
                    nd += 1;
                    draw_field_merc(&src, lcd, &pal, &cells[..cn], c.field);
                }
            }
        } else if full {
            draw_mercator_full(&src, lcd, &pal, &cells[..cn], own_xy, &grids[..qn]);
        }
        if let Some(own) = own_xy {
            // The marker is part of the base image, so a patch that missed it is repainted with the field boxes.
            if full {
                // already drawn with each row
            } else if patch.is_none() {
                // only the dots moved: the marker is still there
            } else {
                // The marker may have sat in an erased box; draw it again in its own 9 x 9 box.
                let mut row = [pal.sea; 240];
                let x0 = (own.0 - 4).max(0);
                let x1 = (own.0 + 4).min(MAP_W - 1);
                for y in (own.1 - 4).max(0)..=(own.1 + 4).min(MAP_H - 1) {
                    for x in x0..=x1 {
                        row[x as usize] = merc_base(&src, x, y, &pal);
                    }
                    own_marker(&mut row, 0, y, own, &pal);
                    lcd.window(x0, MAP_Y + y, x1, MAP_Y + y);
                    lcd.push_buf(&row[x0 as usize..x1 as usize + 1]);
                }
            }
        }
        for &g in &grids[..qn] {
            if let Some((x, y)) = mercator_dot(&src, g) {
                draw_dot(lcd, x, y, pal.qso);
            }
        }
    }
    draw_caption(lcd, s, own_grid, fields, qsos);
}
