# World map source

`ne_110m_land.geojson` is Natural Earth 1:110m Physical Vectors → land, from
<https://github.com/nvkelso/natural-earth-vector/blob/master/geojson/ne_110m_land.geojson>.

- Version: the current `master` file, downloaded 2026-12-06.
- Size: 138,160 bytes.
- SHA-256: `9e0729ee253ca7d7a5c4ae9395fb1902264c5377c52e224d13dd85010e2835d9`.
- Licence: public domain (<https://www.naturalearthdata.com/about/terms-of-use/>).

`tools/mkworld.py` reads it and writes `ft8map_data.rs` and `ftx-map.bin`. Both are committed: the release job has no Pillow.

```text
python3 tools/mkworld.py --out assets/world/ft8map_data.rs
python3 tools/mkworld.py --bin assets/world/ftx-map.bin
```
