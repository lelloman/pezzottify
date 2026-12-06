//! Explicit scoring for quick search.
//!
//! A candidate's score is the sum of three parts, each visible and tunable:
//!   - how well its text matches the query, in tiers (exact title, title plus
//!     artist, title starting with the query, all words present, ...);
//!   - its global popularity (Spotify, 0..=100);
//!   - its local popularity (our own listening and views, 0..=1).
//!
//! Text tiers are spaced so that among equally good text matches popularity
//! decides, while a much better text match still beats a famous partial one.

use super::{Fts5LevenshteinSearchVault, HashedItemType};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct QuickCandidate {
    pub item_id: String,
    pub item_type: HashedItemType,
    /// Name as shown to users, e.g. "Your Song - Remastered 2014".
    pub display_name: String,
    /// Artist names, normalized as in the index.
    pub artist_text: String,
    /// Album names, normalized as in the index.
    pub album_text: String,
    /// Spotify popularity, 0..=100.
    pub popularity: u8,
    /// Our own popularity, 0..=1.
    pub local_popularity: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct QuickRankWeights {
    /// Score added at Spotify popularity 100.
    pub popularity: f64,
    /// Score added at local popularity 1.
    pub local_popularity: f64,
    /// Score removed per title word beyond the query's, up to ten words.
    pub extra_word_penalty: f64,
}

impl Default for QuickRankWeights {
    fn default() -> Self {
        Self {
            popularity: 1.2,
            local_popularity: 1.0,
            extra_word_penalty: 0.05,
        }
    }
}

/// Text match tiers. The gaps between them are larger than the popularity
/// difference between an unknown item and a moderately famous one.
const EXACT_TITLE: f64 = 3.0;
const TITLE_PREFIX: f64 = 2.0;
const ALL_WORDS_IN_TITLE: f64 = 1.5;
const ALL_WORDS_ANYWHERE: f64 = 1.0;
const PARTIAL: f64 = 0.8;

/// The title without version suffixes: "Your Song - Remastered 2014",
/// "Your Song (Live)" and "Your Song [Demo]" all become "your song".
pub fn base_title(display_name: &str) -> String {
    let mut cut = display_name.len();
    for separator in [" - ", " (", " [", " – "] {
        if let Some(position) = display_name.find(separator) {
            if position > 0 {
                cut = cut.min(position);
            }
        }
    }
    Fts5LevenshteinSearchVault::normalize_text(&display_name[..cut])
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// Text part of the score for an already normalized query.
pub fn text_score(query: &str, candidate: &QuickCandidate, weights: &QuickRankWeights) -> f64 {
    let query_words = words(query);
    if query_words.is_empty() {
        return 0.0;
    }
    let full_title = Fts5LevenshteinSearchVault::normalize_text(&candidate.display_name);
    let base = base_title(&candidate.display_name);
    let base_words = words(&base);
    let title_words: HashSet<&str> = words(&full_title).into_iter().collect();
    let artist_words: HashSet<&str> = words(&candidate.artist_text).into_iter().collect();
    let album_words: HashSet<&str> = words(&candidate.album_text).into_iter().collect();

    let all_in = |set: &[&str], pool: &HashSet<&str>| set.iter().all(|word| pool.contains(word));

    // "your song", "your song elton john", "elton john your song"
    let exact = !base_words.is_empty()
        && (base == query
            || full_title == query
            || (query_words.starts_with(&base_words)
                && all_in(&query_words[base_words.len()..], &artist_words))
            || (query_words.ends_with(&base_words)
                && all_in(
                    &query_words[..query_words.len() - base_words.len()],
                    &artist_words,
                )));
    if exact {
        return EXACT_TITLE;
    }

    let extra_words = base_words.len().saturating_sub(query_words.len()).min(10) as f64;
    let penalty = weights.extra_word_penalty * extra_words;
    if base_words.starts_with(&query_words) || words(&full_title).starts_with(&query_words) {
        return TITLE_PREFIX - penalty;
    }
    if all_in(&query_words, &title_words) {
        return ALL_WORDS_IN_TITLE - penalty;
    }
    let covered = query_words
        .iter()
        .filter(|word| {
            title_words.contains(*word)
                || artist_words.contains(*word)
                || album_words.contains(*word)
        })
        .count();
    if covered == query_words.len() {
        return ALL_WORDS_ANYWHERE - penalty;
    }
    PARTIAL * covered as f64 / query_words.len() as f64 - penalty
}

/// Highest score the default weights can produce: an exact title with
/// maximal global and local popularity.
pub const MAX_DEFAULT_SCORE: f64 = EXACT_TITLE + 1.2 + 1.0;

pub fn score(query: &str, candidate: &QuickCandidate, weights: &QuickRankWeights) -> f64 {
    text_score(query, candidate, weights) + popularity_score(candidate, weights)
}

fn popularity_score(candidate: &QuickCandidate, weights: &QuickRankWeights) -> f64 {
    weights.popularity * f64::from(candidate.popularity.min(100)) / 100.0
        + weights.local_popularity * candidate.local_popularity.clamp(0.0, 1.0)
}

/// Scores and sorts candidates, best first, keeping one entry per item.
pub fn rank(
    query: &str,
    candidates: Vec<QuickCandidate>,
    weights: &QuickRankWeights,
) -> Vec<(QuickCandidate, f64)> {
    rank_queries(&[(query, 0.0)], candidates, weights)
}

/// Like `rank`, but a candidate's text is matched against each query, minus
/// that query's penalty, and the best match counts. Used to let a
/// typo-corrected query score candidates, at a cost.
pub fn rank_queries(
    queries: &[(&str, f64)],
    candidates: Vec<QuickCandidate>,
    weights: &QuickRankWeights,
) -> Vec<(QuickCandidate, f64)> {
    let queries: Vec<(String, f64)> = queries
        .iter()
        .map(|(query, penalty)| (Fts5LevenshteinSearchVault::normalize_text(query), *penalty))
        .collect();
    let mut best: HashMap<(HashedItemType, String), (QuickCandidate, f64)> = HashMap::new();
    for candidate in candidates {
        let text = queries
            .iter()
            .map(|(query, penalty)| text_score(query, &candidate, weights) - penalty)
            .fold(f64::NEG_INFINITY, f64::max);
        let value = text + popularity_score(&candidate, weights);
        let key = (candidate.item_type, candidate.item_id.clone());
        match best.get(&key) {
            Some((_, existing)) if *existing >= value => {}
            _ => {
                best.insert(key, (candidate, value));
            }
        }
    }
    let mut ranked: Vec<_> = best.into_values().collect();
    ranked.sort_by(|(left, left_score), (right, right_score)| {
        right_score
            .total_cmp(left_score)
            .then_with(|| right.popularity.cmp(&left.popularity))
            .then_with(|| left.item_type.cmp(&right.item_type))
            .then_with(|| left.item_id.cmp(&right.item_id))
    });
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, name: &str, artist: &str, popularity: u8) -> QuickCandidate {
        QuickCandidate {
            item_id: id.into(),
            item_type: HashedItemType::Track,
            display_name: name.into(),
            artist_text: Fts5LevenshteinSearchVault::normalize_text(artist),
            album_text: String::new(),
            popularity,
            local_popularity: 0.0,
        }
    }

    fn ids(query: &str, candidates: Vec<QuickCandidate>) -> Vec<String> {
        rank(query, candidates, &QuickRankWeights::default())
            .into_iter()
            .map(|(candidate, _)| candidate.item_id)
            .collect()
    }

    #[test]
    fn base_title_drops_version_suffixes() {
        assert_eq!(base_title("Your Song - Remastered 2014"), "your song");
        assert_eq!(base_title("Your Song (Live)"), "your song");
        assert_eq!(base_title("Your Song [Demo]"), "your song");
        assert_eq!(base_title("(Untitled)"), "untitled");
    }

    #[test]
    fn famous_exact_title_beats_obscure_exact_and_padded_titles() {
        let ranked = ids(
            "your song",
            vec![
                track("cover", "Your Song", "Silenus Songs", 3),
                track("padded", "Your Song Your Song", "Someone", 20),
                track("elton", "Your Song - Remastered 2014", "Elton John", 78),
            ],
        );
        assert_eq!(ranked[0], "elton");
        assert_eq!(ranked[1], "cover");
    }

    #[test]
    fn title_plus_artist_counts_as_exact() {
        let ranked = ids(
            "your song elton john",
            vec![
                track("elton", "Your Song", "Elton John", 40),
                track("other", "Your Song Elton John Tribute", "Tribute Band", 60),
            ],
        );
        assert_eq!(ranked[0], "elton");
    }

    #[test]
    fn much_better_text_beats_moderate_popularity() {
        let ranked = ids(
            "goldberg variations",
            vec![
                track("exact", "Goldberg Variations", "Glenn Gould", 30),
                track("partial", "Variations on a Theme", "Popular Pianist", 60),
            ],
        );
        assert_eq!(ranked[0], "exact");
    }

    #[test]
    fn local_popularity_lifts_what_we_listen_to() {
        let mut ours = track("ours", "Creep", "Some Band", 5);
        ours.local_popularity = 1.0;
        let ranked = ids(
            "creep",
            vec![track("famous", "Creep", "Famous Band", 50), ours],
        );
        assert_eq!(ranked[0], "ours");
    }
}
