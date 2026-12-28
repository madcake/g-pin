mod lifecycle;
mod logic;
mod recs;
mod save;
mod zoom;

pub use logic::*;
pub use recs::*;
pub use zoom::*;

use super::PinterestApp;
use crate::models::{ClosedTabEntry, OpenPinTab};

pub(super) const MAX_CLOSED_TABS_HISTORY: usize = 20;
pub(super) const PIN_RECS_PAGE_SIZE: usize = 25;

impl PinterestApp {
    pub(super) fn sync_feed_selection_with_active_tab(&mut self) {
        let Some(active_pin_id) = self
            .active_tab_idx
            .and_then(|idx| self.open_tabs.get(idx))
            .map(|t| t.pin.id.as_str())
        else {
            return;
        };
        if let Some(feed_idx) = self
            .feed_items
            .iter()
            .position(|entry| entry.pin.id == active_pin_id)
        {
            self.selected_feed_idx = Some(feed_idx);
        }
    }

    pub(super) fn scroll_active_tab_into_view(&self) {
        if let Some(idx) = self.active_tab_idx {
            if idx < self.open_tabs.len() {
                self.tab_bar_scroll.scroll_to_item(idx);
            }
        }
    }

    pub(super) fn record_closed_tabs(
        &mut self,
        removed: impl IntoIterator<Item = (usize, OpenPinTab)>,
    ) {
        for (original_index, tab) in removed {
            self.closed_tabs.push(ClosedTabEntry {
                pin: tab.pin,
                is_board_pin: tab.is_board_pin,
                is_locked: tab.is_locked,
                original_index,
                zoom: tab.target_zoom,
                pan_x: tab.target_pan_x,
                pan_y: tab.target_pan_y,
            });
        }
        if self.closed_tabs.len() > MAX_CLOSED_TABS_HISTORY {
            let excess = self.closed_tabs.len() - MAX_CLOSED_TABS_HISTORY;
            self.closed_tabs.drain(0..excess);
        }
    }
}
