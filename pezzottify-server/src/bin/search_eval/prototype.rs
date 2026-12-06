//! Prototype of the redesigned quick search, built on the current index.
//!
//! Candidates per type: the most popular items whose title contains the query
//! as a phrase, the most popular items containing every word, and the best
//! text matches containing every word. They are scored by `quick_rank`.
//!
//! The real implementation reads popularity from row ids and stops early; here
//! every match is looked up in the catalog, so only the ranking is meaningful.

use anyhow::Result;
use pezzottify_server::search::quick_rank::{self, QuickCandidate, QuickRankWeights};
use pezzottify_server::search::{Fts5LevenshteinSearchVault, HashedItemType};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};

/// Most popular matches kept per type from each expression.
const POPULAR_PER_TYPE: usize = 100;
/// Best text matches kept from the all-words expression.
const TEXT_BEST: usize = 320;

fn parse_type(value: &str) -> Option<HashedItemType> {
    match value {
        "track" => Some(HashedItemType::Track),
        "album" => Some(HashedItemType::Album),
        "artist" => Some(HashedItemType::Artist),
        _ => None,
    }
}

fn catalog_table(item_type: HashedItemType) -> &'static str {
    match item_type {
        HashedItemType::Track => "tracks",
        HashedItemType::Album => "albums",
        HashedItemType::Artist => "artists",
    }
}

fn phrase(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// (rowid, type, item id) of up to `cap` matches, in index order.
fn matches(
    index: &Connection,
    expression: &str,
    cap: usize,
) -> Result<Vec<(i64, HashedItemType, String)>> {
    let mut stmt = index.prepare_cached(
        "SELECT rowid, item_type, item_id FROM search_index WHERE search_index MATCH ?1 LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![expression, cap as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .filter_map(|row| row.ok())
        .filter_map(|(rowid, item_type, id)| Some((rowid, parse_type(&item_type)?, id)))
        .collect();
    Ok(rows)
}

fn best_text_matches(
    index: &Connection,
    expression: &str,
) -> Result<Vec<(i64, HashedItemType, String)>> {
    let mut stmt = index.prepare_cached(
        "SELECT rowid, item_type, item_id FROM search_index
         WHERE search_index MATCH ?1 AND rank MATCH 'bm25(0.0, 0.0, 0.0, 10.0, 6.0, 3.0, 1.0)'
         ORDER BY rank LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![expression, TEXT_BEST as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .filter_map(|row| row.ok())
        .filter_map(|(rowid, item_type, id)| Some((rowid, parse_type(&item_type)?, id)))
        .collect();
    Ok(rows)
}

fn popularity(catalog: &Connection, item_type: HashedItemType, id: &str) -> Result<u8> {
    let sql = format!(
        "SELECT popularity FROM {} WHERE id = ?1",
        catalog_table(item_type)
    );
    let mut stmt = catalog.prepare_cached(&sql)?;
    let value: Option<i64> = stmt.query_row([id], |row| row.get(0)).optional()?;
    Ok(value.unwrap_or(0).clamp(0, 100) as u8)
}

fn local_popularity(index: &Connection, item_type: HashedItemType, id: &str) -> f64 {
    let type_str = match item_type {
        HashedItemType::Track => "track",
        HashedItemType::Album => "album",
        HashedItemType::Artist => "artist",
    };
    index
        .prepare_cached("SELECT score FROM item_popularity WHERE item_id = ?1 AND item_type = ?2")
        .and_then(|mut stmt| stmt.query_row([id, type_str], |row| row.get::<_, f64>(0)))
        .unwrap_or(0.0)
}

pub fn search(
    index: &Connection,
    catalog: &Connection,
    query: &str,
    limit: usize,
    match_cap: usize,
) -> Result<Vec<(HashedItemType, String)>> {
    let normalized = Fts5LevenshteinSearchVault::normalize_text(query);
    let tokens: Vec<_> = normalized.split_whitespace().collect();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let title_phrase = format!("primary_name : {}", phrase(&normalized));
    let all_words = tokens
        .iter()
        .map(|token| phrase(token))
        .collect::<Vec<_>>()
        .join(" AND ");

    let mut popularity_cache: HashMap<(HashedItemType, String), u8> = HashMap::new();
    let mut selected: HashMap<i64, (HashedItemType, String)> = HashMap::new();

    for expression in [&title_phrase, &all_words] {
        let mut by_type: HashMap<HashedItemType, Vec<(u8, i64, String)>> = HashMap::new();
        for (rowid, item_type, id) in matches(index, expression, match_cap)? {
            let key = (item_type, id.clone());
            let value = match popularity_cache.get(&key) {
                Some(value) => *value,
                None => {
                    let value = popularity(catalog, item_type, &id)?;
                    popularity_cache.insert(key, value);
                    value
                }
            };
            by_type
                .entry(item_type)
                .or_default()
                .push((value, rowid, id));
        }
        for (item_type, mut items) in by_type {
            items.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));
            for (_, rowid, id) in items.into_iter().take(POPULAR_PER_TYPE) {
                selected.insert(rowid, (item_type, id));
            }
        }
    }
    for (rowid, item_type, id) in best_text_matches(index, &all_words)? {
        selected.insert(rowid, (item_type, id));
    }

    let mut candidates = Vec::with_capacity(selected.len());
    let mut seen = HashSet::new();
    let mut row_stmt = index.prepare_cached(
        "SELECT display_name, artist_text, album_text FROM search_index WHERE rowid = ?1",
    )?;
    for (rowid, (item_type, id)) in selected {
        if !seen.insert((item_type, id.clone())) {
            continue;
        }
        let Some((display_name, artist_text, album_text)) = row_stmt
            .query_row([rowid], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .optional()?
        else {
            continue;
        };
        let value = match popularity_cache.get(&(item_type, id.clone())) {
            Some(value) => *value,
            None => popularity(catalog, item_type, &id)?,
        };
        candidates.push(QuickCandidate {
            local_popularity: local_popularity(index, item_type, &id),
            item_id: id,
            item_type,
            display_name,
            artist_text,
            album_text,
            popularity: value,
        });
    }

    Ok(
        quick_rank::rank(query, candidates, &QuickRankWeights::default())
            .into_iter()
            .take(limit)
            .map(|(candidate, _)| (candidate.item_type, candidate.item_id))
            .collect(),
    )
}
