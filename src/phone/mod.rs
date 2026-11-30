//! The phone's browser: the parts of the browser that only a phone shows or does (its toolbar,
//! Back, pinch to zoom, long press, the address it shows, its menu entries). The tab switcher
//! is `browser_tab_grid.rs`, the swipe along the bars `phone_swipe.rs`.

use super::*;

mod address;
mod back;
mod long_press;
mod menu;
mod pinch;
mod toolbar;

pub(crate) use address::generated_page;
pub(crate) use toolbar::bottom_bar;
