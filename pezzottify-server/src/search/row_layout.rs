//! Row ids of the full-text index (schema 3 and later).
//!
//! A row id packs the item type, its popularity and its catalog position:
//!
//! ```text
//!   bits 50..52  type (artist = 1, album = 2, track = 3)
//!   bits 43..50  100 - Spotify popularity (0..=100)
//!   bits  0..43  catalog row id; ids from 2^42 up are for items added
//!                outside a full build
//! ```
//!
//! So every type occupies one contiguous range, and inside it smaller row ids
//! are more popular. FTS5 walks matches in row id order and stops at `LIMIT`,
//! which makes "the most popular matches of this type" cheap for any query,
//! and paging through every match is a keyset walk over the row id.

use super::HashedItemType;

const TYPE_SHIFT: u32 = 50;
const RANK_SHIFT: u32 = 43;
const RANK_MASK: i64 = 0x7f;
const POSITION_MASK: i64 = (1 << RANK_SHIFT) - 1;
/// Positions from here up are allocated for items inserted outside a build.
pub const LATE_POSITION_START: i64 = 1 << 42;

fn type_code(item_type: HashedItemType) -> i64 {
    match item_type {
        HashedItemType::Artist => 1,
        HashedItemType::Album => 2,
        HashedItemType::Track => 3,
    }
}

/// Row id for an item. `position` must be unique within its type and below
/// 2^43; catalog row ids are.
pub fn encode(item_type: HashedItemType, popularity: u8, position: i64) -> i64 {
    let rank = 100 - i64::from(popularity.min(100));
    (type_code(item_type) << TYPE_SHIFT) | (rank << RANK_SHIFT) | (position & POSITION_MASK)
}

pub fn popularity(rowid: i64) -> u8 {
    let rank = (rowid >> RANK_SHIFT) & RANK_MASK;
    (100 - rank.min(100)) as u8
}

pub fn item_type(rowid: i64) -> Option<HashedItemType> {
    match rowid >> TYPE_SHIFT {
        1 => Some(HashedItemType::Artist),
        2 => Some(HashedItemType::Album),
        3 => Some(HashedItemType::Track),
        _ => None,
    }
}

/// Inclusive row id range of items of `item_type` with popularity of at least
/// `min_popularity`.
pub fn range(item_type: HashedItemType, min_popularity: u8) -> (i64, i64) {
    let base = type_code(item_type) << TYPE_SHIFT;
    let max_rank = 100 - i64::from(min_popularity.min(100));
    (base, base | (max_rank << RANK_SHIFT) | POSITION_MASK)
}

/// Inclusive row id range reserved, within one type and popularity band, for
/// items inserted outside a full build.
pub fn late_range(item_type: HashedItemType, popularity: u8) -> (i64, i64) {
    let start = encode(item_type, popularity, LATE_POSITION_START);
    (start, start | POSITION_MASK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_type_and_popularity() {
        for item_type in [
            HashedItemType::Artist,
            HashedItemType::Album,
            HashedItemType::Track,
        ] {
            for popularity in [0u8, 1, 10, 55, 99, 100] {
                let rowid = encode(item_type, popularity, 256_039_007);
                assert_eq!(super::item_type(rowid), Some(item_type));
                assert_eq!(super::popularity(rowid), popularity);
                assert!(rowid > 0);
            }
        }
        assert_eq!(
            super::popularity(encode(HashedItemType::Track, 250, 1)),
            100
        );
    }

    #[test]
    fn more_popular_items_sort_first_within_a_type() {
        let famous = encode(HashedItemType::Track, 90, 999_999);
        let obscure = encode(HashedItemType::Track, 0, 1);
        assert!(famous < obscure);
        let (low, high) = range(HashedItemType::Track, 0);
        assert!(low <= famous && obscure <= high);
        let (_, popular_high) = range(HashedItemType::Track, 10);
        assert!(famous <= popular_high && obscure > popular_high);
    }

    #[test]
    fn types_do_not_overlap() {
        let (_, artist_high) = range(HashedItemType::Artist, 0);
        let (album_low, album_high) = range(HashedItemType::Album, 0);
        let (track_low, _) = range(HashedItemType::Track, 0);
        assert!(artist_high < album_low && album_high < track_low);
    }

    #[test]
    fn late_positions_stay_inside_their_popularity_band() {
        let (low, high) = late_range(HashedItemType::Album, 40);
        assert_eq!(popularity(low), 40);
        assert_eq!(popularity(high), 40);
        assert!(low > encode(HashedItemType::Album, 40, LATE_POSITION_START - 1));
    }
}
