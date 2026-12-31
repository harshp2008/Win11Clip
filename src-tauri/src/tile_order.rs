//! Where an incoming-image tile sits in the history list, and where its image lands when it
//! arrives: in the same place, so nothing around it moves (Harsh, 25 Dec: "make a fake spot
//! for the incoming image(s) ... and show them in the correct order").
//!
//! The list is the unpinned history, newest first. A tile goes directly above the first item
//! that is older than it; the image that replaces the tile is inserted at exactly that index.
//! "Older" uses the sender's order between clips that came through tiles (so three images
//! copied together keep their order when they finish 2, 1, 3, and two senders interleave by
//! the time each copied), and this computer's clock for everything else (a local copy made
//! after a tile opened sits above it).
//!
//! The popup does the same in `src/utils/tileOrder.ts`; both are checked against the same
//! cases in `src-tauri/tests/data/tile_order_cases.json`.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// When a tile opened here, and the sender's order for its clip. Stored with the item that
/// replaced the tile (`ClipboardItem::slot`), so later tiles still sort against it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileKey {
    /// This computer's clock (Unix ms) when the tile opened.
    pub opened_ms: i64,
    /// clipsync's `order` `[wall_ms, counter]` and the sender's id, when clipsync gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<(u64, u64, String)>,
}

/// Whether `a` is older than `b`. Two clips that both have a sender's order compare by it;
/// otherwise by when their tiles opened.
pub fn key_older(a: &TileKey, b: &TileKey) -> bool {
    match (&a.order, &b.order) {
        (Some(x), Some(y)) => x < y,
        _ => a.opened_ms < b.opened_ms,
    }
}

/// Whether a history item is older than `tile`: an item that came through a tile (`slot`)
/// compares by its key, any other by its time (`timestamp_ms`, this computer's clock).
pub fn item_older(timestamp_ms: i64, slot: Option<&TileKey>, tile: &TileKey) -> bool {
    match slot {
        Some(key) => key_older(key, tile),
        None => timestamp_ms <= tile.opened_ms,
    }
}

/// The index in the unpinned list (newest first) that `tile` sits at: directly above the first
/// older item, or at the end.
pub fn position<'a>(
    items: impl IntoIterator<Item = (i64, Option<&'a TileKey>)>,
    tile: &TileKey,
) -> usize {
    let mut index = 0;
    for (timestamp_ms, slot) in items {
        if item_older(timestamp_ms, slot, tile) {
            return index;
        }
        index += 1;
    }
    index
}

/// Tiles that sit at the same index: newest first, as the list is.
pub fn newest_first(a: &TileKey, b: &TileKey) -> Ordering {
    if key_older(b, a) {
        Ordering::Less
    } else if key_older(a, b) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(opened_ms: i64, order: Option<u64>) -> TileKey {
        TileKey {
            opened_ms,
            order: order.map(|w| (w, 0, "tablet".to_owned())),
        }
    }

    #[test]
    fn a_tile_goes_above_items_older_than_it() {
        let tile = key(100, Some(5));
        assert_eq!(position([(90, None), (80, None)], &tile), 0);
        // A copy made after the tile opened stays above it.
        assert_eq!(position([(120, None), (90, None)], &tile), 1);
        assert_eq!(position([(120, None)], &tile), 1);
        assert_eq!(position(Vec::<(i64, Option<&TileKey>)>::new(), &tile), 0);
    }

    #[test]
    fn three_finishing_out_of_order_keep_the_senders_order() {
        let (a, b, c) = (key(100, Some(1)), key(101, Some(2)), key(102, Some(3)));
        // B arrived first: it sits at 0 (above the old item).
        let mut list: Vec<(i64, Option<TileKey>)> = vec![(50, None)];
        let at = |list: &Vec<(i64, Option<TileKey>)>, t: &TileKey| {
            position(list.iter().map(|(ts, s)| (*ts, s.as_ref())), t)
        };
        let i = at(&list, &b);
        list.insert(i, (200, Some(b.clone())));
        // A goes below B, C above it.
        assert_eq!(at(&list, &a), 1);
        assert_eq!(at(&list, &c), 0);
        let i = at(&list, &a);
        list.insert(i, (300, Some(a.clone())));
        let i = at(&list, &c);
        list.insert(i, (400, Some(c.clone())));
        let order: Vec<_> = list.iter().map(|(_, s)| s.clone()).collect();
        assert_eq!(order, vec![Some(c), Some(b), Some(a), None]);
    }

    #[test]
    fn without_a_senders_order_the_opening_time_decides() {
        let older = key(100, None);
        let newer = key(200, Some(1));
        assert!(key_older(&older, &newer));
        assert!(!key_older(&newer, &older));
        assert_eq!(newest_first(&newer, &older), Ordering::Less);
    }
}
