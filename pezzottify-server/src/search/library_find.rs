//! Structured search of the playable library: tracks by title words, album, artist
//! (by role), year, or all of them at once. Made for assistants, which know what they
//! are after ("Horowitz playing Scriabin's Op. 42 No. 5") and need every match, named.
//!
//! The library (available tracks) is small next to the catalog, so it is held in
//! memory and rebuilt when it is older than [`LibraryIndex::max_age`].

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::levenshtein::levenshtein_distance;
use super::Fts5LevenshteinSearchVault;
use crate::catalog_store::{ArtistRole, LibraryTrackRow};

pub const DEFAULT_LIMIT: usize = 25;
pub const MAX_LIMIT: usize = 100;
const MAX_FIELD_LEN: usize = 300;
const MATCHING_TRACKS_PER_ALBUM: usize = 5;
const MAX_ARTISTS_PER_FIELD: usize = 10;

/// A value given as one string or a list of them.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn values(&self) -> Vec<&str> {
        match self {
            OneOrMany::One(value) => vec![value.as_str()],
            OneOrMany::Many(values) => values.iter().map(String::as_str).collect(),
        }
        .into_iter()
        .filter(|value| !value.trim().is_empty())
        .collect()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindRequest {
    /// Words that must all appear somewhere: track title, album title or an artist.
    pub text: Option<String>,
    /// Words that must all appear in the track title.
    pub title: Option<String>,
    /// Words that must all appear in the album title.
    pub album: Option<String>,
    /// Artists credited in any role; each one given must be on the track.
    pub artist: Option<OneOrMany>,
    pub composer: Option<OneOrMany>,
    /// Anyone performing: main or featured artist, conductor, orchestra.
    pub performer: Option<OneOrMany>,
    pub conductor: Option<OneOrMany>,
    /// Album release year, inclusive.
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    /// `tracks` (default) or `albums`.
    pub group_by: Option<String>,
    /// `relevance` (default), `popularity`, `oldest` or `newest`.
    pub sort: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupBy {
    Tracks,
    Albums,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Relevance,
    Popularity,
    Oldest,
    Newest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum RoleFilter {
    Any,
    Composer,
    Performer,
    Conductor,
}

impl RoleFilter {
    fn field(self) -> &'static str {
        match self {
            RoleFilter::Any => "artist",
            RoleFilter::Composer => "composer",
            RoleFilter::Performer => "performer",
            RoleFilter::Conductor => "conductor",
        }
    }

    /// Whether an artist with these credits (bits of `1 << role`) can be meant in this role.
    fn known_in(self, roles: u8) -> bool {
        let has = |role: ArtistRole| roles & (1 << (role as u8)) != 0;
        match self {
            RoleFilter::Any => true,
            RoleFilter::Composer => has(ArtistRole::Composer),
            RoleFilter::Performer => ALL_ROLES
                .iter()
                .any(|role| *role != ArtistRole::Composer && has(*role)),
            RoleFilter::Conductor => has(ArtistRole::Conductor),
        }
    }

    fn accepts(self, role: ArtistRole) -> bool {
        match self {
            RoleFilter::Any => true,
            // Classical tracks often credit their composer as a main artist. Only artists
            // credited as composer somewhere are taken for one ([`Self::known_in`]).
            RoleFilter::Composer => matches!(
                role,
                ArtistRole::Composer | ArtistRole::MainArtist | ArtistRole::FeaturedArtist
            ),
            RoleFilter::Performer => role != ArtistRole::Composer,
            RoleFilter::Conductor => role == ArtistRole::Conductor,
        }
    }
}

/// A request that can't be answered as asked; the message is for the caller.
#[derive(Debug, PartialEq, Eq)]
pub struct FindError(pub String);

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CreditOut {
    pub id: String,
    pub name: String,
    pub role: &'static str,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AlbumRef {
    pub id: String,
    pub name: String,
    pub year: Option<i32>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrackOut {
    pub id: String,
    pub name: String,
    pub disc_number: i32,
    pub track_number: i32,
    pub duration_ms: i64,
    pub popularity: i32,
    pub album: AlbumRef,
    pub artists: Vec<CreditOut>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AlbumOut {
    pub id: String,
    pub name: String,
    pub year: Option<i32>,
    /// The album's main artists, as credited on its tracks.
    pub artists: Vec<ArtistRef>,
    pub matching_track_count: usize,
    /// The first few matching tracks, in album order.
    pub matching_tracks: Vec<MatchingTrack>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MatchingTrack {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FindResponse {
    /// How each artist field was understood: the library's artists it matched.
    pub matched_artists: BTreeMap<String, Vec<ArtistRef>>,
    pub total: usize,
    pub offset: usize,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracks: Option<Vec<TrackOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub albums: Option<Vec<AlbumOut>>,
}

struct IndexedArtist {
    id: String,
    name: String,
    tokens: Vec<String>,
    track_count: usize,
    /// The roles it is credited in anywhere, as bits of `1 << role`.
    roles: u8,
}

struct IndexedTrack {
    row: LibraryTrackRow,
    year: Option<i32>,
    title_tokens: Vec<String>,
    album_tokens: Vec<String>,
    /// Indexes into [`LibrarySnapshot::artists`], with the role of each credit.
    credits: Vec<(usize, ArtistRole)>,
}

/// One album's matching tracks while grouping, with what it is sorted by.
#[derive(Default)]
struct AlbumHits<'a> {
    tracks: Vec<(&'a IndexedTrack, u32)>,
    best_score: u32,
    popularity: i32,
}

/// The library at one moment, ready to search.
pub struct LibrarySnapshot {
    tracks: Vec<IndexedTrack>,
    artists: Vec<IndexedArtist>,
}

impl LibrarySnapshot {
    pub fn build(rows: Vec<LibraryTrackRow>) -> Self {
        let mut artists: Vec<IndexedArtist> = Vec::new();
        let mut artist_index: HashMap<String, usize> = HashMap::new();
        let tracks = rows
            .into_iter()
            .map(|row| {
                let credits = row
                    .artists
                    .iter()
                    .map(|credit| {
                        let index = *artist_index.entry(credit.id.clone()).or_insert_with(|| {
                            artists.push(IndexedArtist {
                                id: credit.id.clone(),
                                name: credit.name.clone(),
                                tokens: tokens(&credit.name),
                                track_count: 0,
                                roles: 0,
                            });
                            artists.len() - 1
                        });
                        artists[index].track_count += 1;
                        artists[index].roles |= 1 << (credit.role as u8);
                        (index, credit.role)
                    })
                    .collect();
                IndexedTrack {
                    year: year_of(&row.album_release_date),
                    title_tokens: tokens(&row.name),
                    album_tokens: tokens(&row.album_name),
                    credits,
                    row,
                }
            })
            .collect();
        LibrarySnapshot { tracks, artists }
    }

    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn find(&self, request: &FindRequest) -> Result<FindResponse, FindError> {
        let group_by = match request.group_by.as_deref().unwrap_or("tracks") {
            "tracks" => GroupBy::Tracks,
            "albums" => GroupBy::Albums,
            other => {
                return Err(FindError(format!(
                    "group_by must be tracks or albums, not {other}."
                )))
            }
        };
        let sort = match request.sort.as_deref().unwrap_or("relevance") {
            "relevance" => Sort::Relevance,
            "popularity" => Sort::Popularity,
            "oldest" => Sort::Oldest,
            "newest" => Sort::Newest,
            other => {
                return Err(FindError(format!(
                    "sort must be relevance, popularity, oldest or newest, not {other}."
                )))
            }
        };
        let limit = request.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let offset = request.offset.unwrap_or(0);

        let text = query_tokens("text", request.text.as_deref())?;
        let title = query_tokens("title", request.title.as_deref())?;
        let album = query_tokens("album", request.album.as_deref())?;

        let mut matched_artists = BTreeMap::new();
        // Each entry: one artist the track must credit, in a role, as any of these.
        let mut artist_filters: Vec<(RoleFilter, HashSet<usize>)> = Vec::new();
        for (role, field) in [
            (RoleFilter::Any, &request.artist),
            (RoleFilter::Composer, &request.composer),
            (RoleFilter::Performer, &request.performer),
            (RoleFilter::Conductor, &request.conductor),
        ] {
            let Some(field) = field else { continue };
            let mut understood = Vec::new();
            for value in field.values() {
                check_length(role.field(), value)?;
                let found = self.resolve_artist(value, role);
                if found.is_empty() {
                    return Err(FindError(format!(
                        "No artist in the library matches {} \"{value}\".",
                        role.field()
                    )));
                }
                understood.extend(found.iter().map(|&index| ArtistRef {
                    id: self.artists[index].id.clone(),
                    name: self.artists[index].name.clone(),
                }));
                artist_filters.push((role, found.into_iter().collect()));
            }
            if !understood.is_empty() {
                matched_artists.insert(role.field().to_string(), understood);
            }
        }

        if let (Some(from), Some(to)) = (request.year_from, request.year_to) {
            if from > to {
                return Err(FindError("year_from is after year_to.".into()));
            }
        }
        if text.is_empty()
            && title.is_empty()
            && album.is_empty()
            && artist_filters.is_empty()
            && request.year_from.is_none()
            && request.year_to.is_none()
        {
            return Err(FindError(
                "Say what to find: text, title, album, an artist, or years.".into(),
            ));
        }

        // Near spellings only when exact words find nothing: they cost the most.
        let mut hits = self.matching(request, &artist_filters, [&title, &album, &text], false);
        if hits.is_empty() && !(title.is_empty() && album.is_empty() && text.is_empty()) {
            hits = self.matching(request, &artist_filters, [&title, &album, &text], true);
        }

        match group_by {
            GroupBy::Tracks => {
                hits.sort_by(|a, b| compare_tracks(sort, a, b));
                let total = hits.len();
                let tracks = hits
                    .into_iter()
                    .skip(offset)
                    .take(limit)
                    .map(|(track, _)| self.track_out(track))
                    .collect::<Vec<_>>();
                Ok(FindResponse {
                    matched_artists,
                    total,
                    offset,
                    has_more: offset + tracks.len() < total,
                    tracks: Some(tracks),
                    albums: None,
                })
            }
            GroupBy::Albums => {
                let mut albums: Vec<AlbumHits> = Vec::new();
                let mut album_index: HashMap<&str, usize> = HashMap::new();
                for (track, score) in hits {
                    let index = *album_index
                        .entry(track.row.album_id.as_str())
                        .or_insert_with(|| {
                            albums.push(AlbumHits::default());
                            albums.len() - 1
                        });
                    let album = &mut albums[index];
                    album.best_score = album.best_score.max(score);
                    album.popularity = album.popularity.max(track.row.popularity);
                    album.tracks.push((track, score));
                }
                albums.sort_by(|a, b| {
                    let (first_a, first_b) = (a.tracks[0].0, b.tracks[0].0);
                    match sort {
                        Sort::Relevance => b
                            .best_score
                            .cmp(&a.best_score)
                            .then(b.tracks.len().cmp(&a.tracks.len())),
                        Sort::Popularity => b.popularity.cmp(&a.popularity),
                        Sort::Oldest => compare_years(first_a.year, first_b.year),
                        Sort::Newest => compare_years(first_b.year, first_a.year),
                    }
                    .then(b.popularity.cmp(&a.popularity))
                    .then_with(|| first_a.row.album_name.cmp(&first_b.row.album_name))
                    .then_with(|| first_a.row.album_id.cmp(&first_b.row.album_id))
                });
                let total = albums.len();
                let page = albums
                    .into_iter()
                    .skip(offset)
                    .take(limit)
                    .map(|AlbumHits { mut tracks, .. }| {
                        tracks.sort_by_key(|(track, _)| {
                            (track.row.disc_number, track.row.track_number)
                        });
                        self.album_out(&tracks)
                    })
                    .collect::<Vec<_>>();
                Ok(FindResponse {
                    matched_artists,
                    total,
                    offset,
                    has_more: offset + page.len() < total,
                    tracks: None,
                    albums: Some(page),
                })
            }
        }
    }

    fn matching(
        &self,
        request: &FindRequest,
        artist_filters: &[(RoleFilter, HashSet<usize>)],
        [title, album, text]: [&Vec<String>; 3],
        fuzzy: bool,
    ) -> Vec<(&IndexedTrack, u32)> {
        let mut hits = Vec::new();
        for track in &self.tracks {
            if let Some(from) = request.year_from {
                if track.year.is_none_or(|year| year < from) {
                    continue;
                }
            }
            if let Some(to) = request.year_to {
                if track.year.is_none_or(|year| year > to) {
                    continue;
                }
            }
            if !artist_filters.iter().all(|(role, wanted)| {
                track
                    .credits
                    .iter()
                    .any(|(index, credited)| wanted.contains(index) && role.accepts(*credited))
            }) {
                continue;
            }
            let mut score = 0;
            let Some(points) = match_all(title, &[&track.title_tokens], fuzzy) else {
                continue;
            };
            score += points;
            let Some(points) = match_all(album, &[&track.album_tokens], fuzzy) else {
                continue;
            };
            score += points;
            if !text.is_empty() {
                let mut fields: Vec<&Vec<String>> = vec![&track.title_tokens, &track.album_tokens];
                fields.extend(
                    track
                        .credits
                        .iter()
                        .map(|(index, _)| &self.artists[*index].tokens),
                );
                let Some(points) = match_all(text, &fields, fuzzy) else {
                    continue;
                };
                score += points;
            }
            hits.push((track, score));
        }
        hits
    }

    /// The library's artists a name (or an ID) means, credited in that role somewhere.
    /// Exact words first (each query word starting a word of the name); else spellings
    /// one or two letters off, as in Skrjabin for Scriabin.
    fn resolve_artist(&self, value: &str, role: RoleFilter) -> Vec<usize> {
        let in_role = |index: usize| role.known_in(self.artists[index].roles);
        if let Some(index) = self
            .artists
            .iter()
            .position(|artist| artist.id == value.trim())
        {
            return vec![index];
        }
        let wanted = tokens(value);
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<usize> = (0..self.artists.len())
            .filter(|&index| {
                wanted.iter().all(|word| {
                    self.artists[index]
                        .tokens
                        .iter()
                        .any(|token| token.starts_with(word.as_str()))
                })
            })
            .collect();
        if found.is_empty() {
            found = (0..self.artists.len())
                .filter(|&index| {
                    wanted.iter().all(|word| {
                        self.artists[index]
                            .tokens
                            .iter()
                            .any(|token| close_enough(word, token))
                    })
                })
                .collect();
        }
        found.retain(|&index| in_role(index));
        // A short name can match many artists: keep those with the most tracks.
        found.sort_by(|&a, &b| {
            self.artists[b]
                .track_count
                .cmp(&self.artists[a].track_count)
                .then_with(|| self.artists[a].name.cmp(&self.artists[b].name))
        });
        found.truncate(MAX_ARTISTS_PER_FIELD);
        found
    }

    fn track_out(&self, track: &IndexedTrack) -> TrackOut {
        TrackOut {
            id: track.row.id.clone(),
            name: track.row.name.clone(),
            disc_number: track.row.disc_number,
            track_number: track.row.track_number,
            duration_ms: track.row.duration_ms,
            popularity: track.row.popularity,
            album: AlbumRef {
                id: track.row.album_id.clone(),
                name: track.row.album_name.clone(),
                year: track.year,
            },
            artists: track
                .credits
                .iter()
                .map(|(index, role)| CreditOut {
                    id: self.artists[*index].id.clone(),
                    name: self.artists[*index].name.clone(),
                    role: role_name(*role),
                })
                .collect(),
        }
    }

    fn album_out(&self, tracks: &[(&IndexedTrack, u32)]) -> AlbumOut {
        let first = tracks[0].0;
        let mut artists: Vec<ArtistRef> = Vec::new();
        for (track, _) in tracks {
            for (index, role) in &track.credits {
                if *role == ArtistRole::MainArtist
                    && !artists
                        .iter()
                        .any(|artist| artist.id == self.artists[*index].id)
                {
                    artists.push(ArtistRef {
                        id: self.artists[*index].id.clone(),
                        name: self.artists[*index].name.clone(),
                    });
                }
            }
        }
        AlbumOut {
            id: first.row.album_id.clone(),
            name: first.row.album_name.clone(),
            year: first.year,
            artists,
            matching_track_count: tracks.len(),
            matching_tracks: tracks
                .iter()
                .take(MATCHING_TRACKS_PER_ALBUM)
                .map(|(track, _)| MatchingTrack {
                    id: track.row.id.clone(),
                    name: track.row.name.clone(),
                })
                .collect(),
        }
    }
}

fn compare_tracks(sort: Sort, a: &(&IndexedTrack, u32), b: &(&IndexedTrack, u32)) -> Ordering {
    let (track_a, track_b) = (a.0, b.0);
    match sort {
        Sort::Relevance => {
            b.1.cmp(&a.1)
                .then(track_b.row.popularity.cmp(&track_a.row.popularity))
        }
        Sort::Popularity => track_b.row.popularity.cmp(&track_a.row.popularity),
        Sort::Oldest => compare_years(track_a.year, track_b.year),
        Sort::Newest => compare_years(track_b.year, track_a.year),
    }
    .then_with(|| track_a.row.album_name.cmp(&track_b.row.album_name))
    .then_with(|| track_a.row.album_id.cmp(&track_b.row.album_id))
    .then(track_a.row.disc_number.cmp(&track_b.row.disc_number))
    .then(track_a.row.track_number.cmp(&track_b.row.track_number))
    .then_with(|| track_a.row.id.cmp(&track_b.row.id))
}

/// Unknown years go last either way.
fn compare_years(a: Option<i32>, b: Option<i32>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

const ALL_ROLES: [ArtistRole; 6] = [
    ArtistRole::MainArtist,
    ArtistRole::FeaturedArtist,
    ArtistRole::Composer,
    ArtistRole::Remixer,
    ArtistRole::Conductor,
    ArtistRole::Orchestra,
];

fn role_name(role: ArtistRole) -> &'static str {
    match role {
        ArtistRole::MainArtist => "main",
        ArtistRole::FeaturedArtist => "featured",
        ArtistRole::Composer => "composer",
        ArtistRole::Remixer => "remixer",
        ArtistRole::Conductor => "conductor",
        ArtistRole::Orchestra => "orchestra",
    }
}

fn year_of(release_date: &str) -> Option<i32> {
    release_date.get(..4)?.parse().ok().filter(|year| *year > 0)
}

fn check_length(field: &str, value: &str) -> Result<(), FindError> {
    if value.len() > MAX_FIELD_LEN {
        return Err(FindError(format!("{field} is too long.")));
    }
    Ok(())
}

fn query_tokens(field: &str, value: Option<&str>) -> Result<Vec<String>, FindError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    check_length(field, value)?;
    // "No." is optional: titles number parts as "No. 5", "5" or "V".
    Ok(tokens(value)
        .into_iter()
        .filter(|token| token != "no")
        .collect())
}

/// Folded words: lowercase, no accents, letters and digits split apart ("op42" is
/// "op 42"), the usual abbreviations made one ("Nr." and "n." are "no", "opus" is
/// "op"), and a roman numeral is also its number ("V." also reads "5").
fn tokens(text: &str) -> Vec<String> {
    let normalized = Fts5LevenshteinSearchVault::normalize_text(text);
    let mut out = Vec::new();
    for word in normalized.split(' ').filter(|word| !word.is_empty()) {
        let mut piece = String::new();
        let mut piece_is_digit = None;
        for character in word.chars() {
            let is_digit = character.is_ascii_digit();
            if piece_is_digit.is_some_and(|was| was != is_digit) {
                push_token(&mut out, std::mem::take(&mut piece));
            }
            piece_is_digit = Some(is_digit);
            piece.push(character);
        }
        push_token(&mut out, piece);
    }
    out
}

fn push_token(out: &mut Vec<String>, token: String) {
    if token.is_empty() {
        return;
    }
    let token = match token.as_str() {
        "nr" | "n" | "nº" | "no" | "num" | "number" | "nummer" | "numero" => "no".to_string(),
        "opus" | "op" => "op".to_string(),
        _ => token,
    };
    let numeral = roman_value(&token);
    out.push(token);
    if let Some(value) = numeral {
        out.push(value.to_string());
    }
}

/// i to xxxix, as movements and parts are numbered. A lone "i" counts too: an extra
/// reading only widens what a title matches.
fn roman_value(token: &str) -> Option<u32> {
    if token.is_empty() || token.len() > 7 || !token.chars().all(|c| matches!(c, 'i' | 'v' | 'x')) {
        return None;
    }
    let value_of = |c: char| match c {
        'i' => 1,
        'v' => 5,
        _ => 10,
    };
    let characters: Vec<u32> = token.chars().map(value_of).collect();
    let mut total = 0;
    for (index, value) in characters.iter().enumerate() {
        if characters.get(index + 1).is_some_and(|next| next > value) {
            total -= *value as i64;
        } else {
            total += *value as i64;
        }
    }
    // Only well-formed numerals: writing the value back gives the same letters.
    let total = u32::try_from(total)
        .ok()
        .filter(|total| (1..40).contains(total))?;
    (to_roman(total) == token).then_some(total)
}

fn to_roman(mut value: u32) -> String {
    let mut out = String::new();
    for (amount, letters) in [(10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while value >= amount {
            out.push_str(letters);
            value -= amount;
        }
    }
    out
}

/// A misspelling of a word: one letter off from five letters, two from eight.
fn close_enough(word: &str, token: &str) -> bool {
    let length = word.chars().count();
    if length < 5 || word.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let allowed = if length >= 8 { 2 } else { 1 };
    let token_length = token.chars().count();
    if token_length + allowed < length || length + allowed < token_length {
        return false;
    }
    levenshtein_distance(word, token) <= allowed
}

/// Whether every query word is in one of the fields, and how well: 3 for a whole word,
/// 2 for the start of one, 1 for a near spelling. Numbers must match exactly, so "5"
/// is not "15".
fn match_all(query: &[String], fields: &[&Vec<String>], fuzzy: bool) -> Option<u32> {
    let mut score = 0;
    for word in query {
        let numeric = word.chars().all(|c| c.is_ascii_digit());
        let mut best = 0;
        for token in fields.iter().flat_map(|field| field.iter()) {
            let points = if token == word {
                3
            } else if numeric {
                0
            } else if token.starts_with(word.as_str()) {
                2
            } else if fuzzy && close_enough(word, token) {
                1
            } else {
                0
            };
            best = best.max(points);
            if best == 3 {
                break;
            }
        }
        if best == 0 {
            return None;
        }
        score += best;
    }
    Some(score)
}

/// The in-memory library, rebuilt from the catalog when older than `max_age`.
pub struct LibraryIndex {
    max_age: Duration,
    current: tokio::sync::Mutex<Option<(Instant, Arc<LibrarySnapshot>)>>,
}

impl Default for LibraryIndex {
    fn default() -> Self {
        Self::new(Duration::from_secs(10 * 60))
    }
}

impl LibraryIndex {
    pub fn new(max_age: Duration) -> Self {
        Self {
            max_age,
            current: tokio::sync::Mutex::new(None),
        }
    }

    pub fn max_age(&self) -> Duration {
        self.max_age
    }

    /// The current snapshot, loading it with `load` first if missing or stale. Callers
    /// arriving during a load wait for it rather than loading again.
    pub async fn snapshot<F, Fut>(&self, load: F) -> anyhow::Result<Arc<LibrarySnapshot>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<Vec<LibraryTrackRow>>>,
    {
        let mut current = self.current.lock().await;
        if let Some((built, snapshot)) = current.as_ref() {
            if built.elapsed() < self.max_age {
                return Ok(snapshot.clone());
            }
        }
        let snapshot = Arc::new(LibrarySnapshot::build(load().await?));
        *current = Some((Instant::now(), snapshot.clone()));
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog_store::LibraryArtistCredit;

    fn credit(id: &str, name: &str, role: ArtistRole) -> LibraryArtistCredit {
        LibraryArtistCredit {
            id: id.into(),
            name: name.into(),
            role,
        }
    }

    fn track(
        id: &str,
        name: &str,
        number: i32,
        album: (&str, &str, &str),
        artists: Vec<LibraryArtistCredit>,
    ) -> LibraryTrackRow {
        LibraryTrackRow {
            id: id.into(),
            name: name.into(),
            disc_number: 1,
            track_number: number,
            popularity: 10,
            duration_ms: 120_000,
            album_id: album.0.into(),
            album_name: album.1.into(),
            album_release_date: album.2.into(),
            artists,
        }
    }

    fn library() -> LibrarySnapshot {
        let scriabin = || credit("scriabin", "Alexander Scriabin", ArtistRole::Composer);
        let horowitz = || credit("horowitz", "Vladimir Horowitz", ArtistRole::MainArtist);
        let ohlsson = || credit("ohlsson", "Garrick Ohlsson", ArtistRole::MainArtist);
        let plays = ("plays", "Horowitz Plays Scriabin (Remastered)", "1951");
        let etudes = ("etudes", "Scriabin: Complete Etudes", "2009-01-15");
        let moscow = (
            "moscow",
            "Vladimir Horowitz - Horowitz in Moscow",
            "1986-01-01",
        );
        let pop = ("pop", "Just Enough Education to Perform", "2001");
        LibrarySnapshot::build(vec![
            track(
                "h42-5",
                "Etude in C-Sharp Minor, Op. 42, No. 5: Affannato - 2014 Remastered Version",
                5,
                plays,
                vec![scriabin(), horowitz()],
            ),
            track(
                "h42-3",
                "Etude in F-Sharp Major, Op. 42, No. 3: Prestissimo",
                3,
                plays,
                vec![scriabin(), horowitz()],
            ),
            track(
                "o42-5",
                "8 Etudes, Op. 42: No. 5 in C-Sharp Minor",
                12,
                etudes,
                vec![scriabin(), ohlsson()],
            ),
            track(
                "o42-15",
                "Etude Op. 42 No. 15 in nowhere",
                13,
                etudes,
                vec![scriabin(), ohlsson()],
            ),
            track(
                "o8-12",
                "12 Etudes, Op. 8: No. 12 in D-Sharp Minor",
                9,
                etudes,
                vec![scriabin(), ohlsson()],
            ),
            track(
                "m8-12",
                "12 Etudes for piano, Op. 8: No. 12 In D-Sharp Minor - Live",
                8,
                moscow,
                vec![scriabin(), horowitz()],
            ),
            track(
                "m-scarlatti",
                "Sonata In E Major, K.380 - Live",
                1,
                moscow,
                vec![
                    horowitz(),
                    credit("scarlatti", "Domenico Scarlatti", ArtistRole::Composer),
                ],
            ),
            track(
                "trifonov-v",
                "Eight Etudes, Op. 42: V. in C Sharp Minor: Affannato",
                1,
                ("silver", "Silver Age", "2020-11-06"),
                vec![
                    credit("trifonov", "Daniil Trifonov", ArtistRole::MainArtist),
                    scriabin(),
                ],
            ),
            // As in the catalog: the composer credited as a main artist.
            track(
                "carnegie-42-5",
                "Etude No.5 in C-Sharp Minor, Op. 42 - 2013 Remastered Version",
                4,
                (
                    "carnegie",
                    "Horowitz live at Carnegie Hall 1953",
                    "2016-04-29",
                ),
                vec![
                    credit("scriabin", "Alexander Scriabin", ArtistRole::MainArtist),
                    horowitz(),
                ],
            ),
            track(
                "sunshine",
                "Ain't No Sunshine",
                1,
                pop,
                vec![credit("withers", "Bill Withers", ArtistRole::MainArtist)],
            ),
        ])
    }

    fn ids(response: &FindResponse) -> Vec<&str> {
        response
            .tracks
            .as_ref()
            .unwrap()
            .iter()
            .map(|track| track.id.as_str())
            .collect()
    }

    fn request() -> FindRequest {
        FindRequest::default()
    }

    #[test]
    fn finds_a_numbered_work_in_any_spelling_and_never_a_longer_number() {
        let library = library();
        let found = library
            .find(&FindRequest {
                title: Some("Op. 42 No. 5".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(
            ids(&found),
            vec!["h42-5", "carnegie-42-5", "o42-5", "trifonov-v"]
        );

        let found = library
            .find(&FindRequest {
                title: Some("opus 42 nr 5".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(found.total, 4);
        let found = library
            .find(&FindRequest {
                title: Some("op42 n5".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(found.total, 4);
    }

    #[test]
    fn performer_and_composer_narrow_by_role() {
        let library = library();
        let found = library
            .find(&FindRequest {
                performer: Some(OneOrMany::One("Horowitz".into())),
                composer: Some(OneOrMany::One("Scriabin".into())),
                ..request()
            })
            .unwrap();
        let mut found_ids = ids(&found);
        found_ids.sort();
        // The Carnegie Hall track credits Scriabin as a main artist: still his composition.
        assert_eq!(found_ids, vec!["carnegie-42-5", "h42-3", "h42-5", "m8-12"]);
        assert_eq!(
            found.matched_artists["performer"][0].name,
            "Vladimir Horowitz"
        );
        assert_eq!(
            found.matched_artists["composer"][0].name,
            "Alexander Scriabin"
        );

        // Scarlatti only ever composed here.
        let error = library
            .find(&FindRequest {
                performer: Some(OneOrMany::One("Scarlatti".into())),
                ..request()
            })
            .unwrap_err();
        assert!(error
            .0
            .contains("No artist in the library matches performer"));
    }

    #[test]
    fn misspelt_artists_still_resolve() {
        let library = library();
        for spelling in ["Skrjabin", "Scriabine", "Orowitz"] {
            let found = library
                .find(&FindRequest {
                    artist: Some(OneOrMany::One(spelling.into())),
                    ..request()
                })
                .unwrap();
            assert!(found.total > 0, "{spelling}");
        }
    }

    #[test]
    fn every_artist_in_a_list_must_be_credited() {
        let library = library();
        let found = library
            .find(&FindRequest {
                artist: Some(OneOrMany::Many(vec!["Horowitz".into(), "Scarlatti".into()])),
                ..request()
            })
            .unwrap();
        assert_eq!(ids(&found), vec!["m-scarlatti"]);
    }

    #[test]
    fn text_words_may_be_anywhere() {
        let library = library();
        let found = library
            .find(&FindRequest {
                text: Some("horowitz scriabin op 42 no 5".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(ids(&found), vec!["h42-5", "carnegie-42-5"]);
    }

    #[test]
    fn years_and_albums_group() {
        let library = library();
        let found = library
            .find(&FindRequest {
                composer: Some(OneOrMany::One("Scriabin".into())),
                year_from: Some(1980),
                group_by: Some("albums".into()),
                sort: Some("oldest".into()),
                ..request()
            })
            .unwrap();
        let albums = found.albums.unwrap();
        let names: Vec<_> = albums.iter().map(|album| album.id.as_str()).collect();
        assert_eq!(names, vec!["moscow", "etudes", "carnegie", "silver"]);
        assert_eq!(albums[0].matching_track_count, 1);
        assert_eq!(albums[1].matching_tracks[0].id, "o8-12", "album order");
        assert_eq!(albums[0].artists[0].name, "Vladimir Horowitz");
    }

    #[test]
    fn a_title_that_isnt_there_finds_nothing() {
        let library = library();
        let found = library
            .find(&FindRequest {
                title: Some("Etude in E flat minor Op. 42".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(found.total, 0);
    }

    #[test]
    fn pages_and_refuses_what_it_cant_do() {
        let library = library();
        let found = library
            .find(&FindRequest {
                composer: Some(OneOrMany::One("Scriabin".into())),
                limit: Some(2),
                offset: Some(2),
                ..request()
            })
            .unwrap();
        assert_eq!(found.tracks.as_ref().unwrap().len(), 2);
        assert!(found.has_more);
        assert!(library.find(&request()).is_err());
        assert!(library
            .find(&FindRequest {
                title: Some("x".into()),
                sort: Some("random".into()),
                ..request()
            })
            .is_err());
        assert!(library
            .find(&FindRequest {
                year_from: Some(2000),
                year_to: Some(1990),
                ..request()
            })
            .is_err());
    }

    #[test]
    fn tokens_fold_and_split() {
        assert_eq!(
            tokens("Études, Op.42/V"),
            vec!["etudes", "op", "42", "v", "5"]
        );
        assert_eq!(tokens("BWV1007 Nr.3"), vec!["bwv", "1007", "no", "3"]);
        assert_eq!(roman_value("iiii"), None);
        assert_eq!(roman_value("xiv"), Some(14));
    }

    #[tokio::test]
    async fn the_index_loads_once_while_fresh() {
        let index = LibraryIndex::new(Duration::from_secs(60));
        let loads = std::sync::atomic::AtomicUsize::new(0);
        for _ in 0..3 {
            let snapshot = index
                .snapshot(|| async {
                    loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok(Vec::new())
                })
                .await
                .unwrap();
            assert_eq!(snapshot.track_count(), 0);
        }
        assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
