//! The FT8 map's world data (FT8MAP-5, FT8MAP-7, FT8MAP-8), from `assets/world/ft8map_data.rs`.
//! `tools/mkworld.py` writes that file from `assets/world/ne_110m_land.geojson` (Natural Earth 1:110m land,
//! public domain). The file is committed: the release job has no Pillow.

include!(concat!(env!("OUT_DIR"), "/ft8map_data.rs"));
