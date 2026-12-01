//! FLEX pager support.

use crate::data::{Event, Src};

pub fn flex_event(e: &Event) -> bool {
    e.src == Src::Flex

}
pub fn flex_hit(capcode: u32, baud: u16, text: &[u8]) -> Event {
    Event {
        src: Src::Flex,
        ago_s: 0,
        freq: 0,
        slot: 0,
        unread: true,
        id: capcode,
        x: baud,
        y: 0,
        pos: None,
        name: ferrite_ui::text::Buf::new(),
        text: ferrite_ui::text::Buf::from(text),
    }
}
