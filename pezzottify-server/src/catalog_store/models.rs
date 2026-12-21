//! Catalog models for Spotify-schema SQLite storage.
//!
//! These models are designed to work with the Spotify database schema
//! where primary keys are integer rowids with unique text Spotify IDs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// =============================================================================
// Enumerations
// =============================================================================

/// Artist role on a track (integer-backed for DB storage)
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[repr(i32)]
pub enum ArtistRole {
    MainArtist = 0,
    FeaturedArtist = 1,
    Composer = 2,
    Remixer = 3,
    Conductor = 4,
    Orchestra = 5,
}

impl ArtistRole {
    /// Convert from database integer representation
    pub fn from_db_int(i: i32) -> Self {
        match i {
            0 => ArtistRole::MainArtist,
            1 => ArtistRole::FeaturedArtist,
            2 => ArtistRole::Composer,
            3 => ArtistRole::Remixer,
            4 => ArtistRole::Conductor,
            5 => ArtistRole::Orchestra,
            _ => ArtistRole::MainArtist, // Default fallback
        }
    }

    /// Convert to database integer representation
    pub fn to_db_int(self) -> i32 {
        self as i32
    }
}

/// Album type classification
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AlbumType {
    Album,
    Single,
    Compilation,
    #[serde(rename = "appears_on")]
    AppearsOn,
}

impl AlbumType {
    /// Convert from database string representation (Spotify uses lowercase)
    pub fn from_db_str(s: &str) -> Self {
        match s {
            "album" => AlbumType::Album,
            "single" => AlbumType::Single,
            "compilation" => AlbumType::Compilation,
            "appears_on" => AlbumType::AppearsOn,
            _ => AlbumType::Album, // Default fallback
        }
    }

    /// Convert to database string representation
    pub fn to_db_str(&self) -> &'static str {
        match self {
            AlbumType::Album => "album",
            AlbumType::Single => "single",
            AlbumType::Compilation => "compilation",
            AlbumType::AppearsOn => "appears_on",
        }
    }
}

/// Album availability status based on track audio file presence
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlbumAvailability {
    /// No tracks have audio files available
    #[default]
    Missing,
    /// Some tracks have audio, some are missing
    Partial,
    /// All tracks have audio files available
    Complete,
}

impl AlbumAvailability {
    /// Convert from database string representation
    pub fn from_db_str(s: &str) -> Self {
        match s {
            "complete" => AlbumAvailability::Complete,
            "partial" => AlbumAvailability::Partial,
            _ => AlbumAvailability::Missing,
        }
    }

    /// Convert to database string representation
    pub fn to_db_str(&self) -> &'static str {
        match self {
            AlbumAvailability::Complete => "complete",
            AlbumAvailability::Partial => "partial",
            AlbumAvailability::Missing => "missing",
        }
    }
}

// =============================================================================
// Core Entities
// =============================================================================

/// Artist entity
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub genres: Vec<String>,
    pub followers_total: i64,
    pub popularity: i32,
    /// Whether the artist has at least one available track
    pub available: bool,
}

/// Album entity
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub album_type: AlbumType,
    pub label: Option<String>,
    /// Release date as string: "2023-05-15", "2023-05", or "2023"
    pub release_date: Option<String>,
    /// Precision of release_date: "year", "month", or "day"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_date_precision: Option<String>,
    /// Universal Product Code for cross-referencing
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id_upc: Option<String>,
    pub popularity: i32,
    /// Availability status based on track audio file presence
    #[serde(default)]
    pub album_availability: AlbumAvailability,
}

/// User-editable album metadata.
///
/// Operational state such as availability is deliberately excluded so a
/// metadata edit cannot overwrite values maintained from local media state.
#[derive(Clone, Debug)]
pub struct AlbumMetadataUpdate {
    pub name: String,
    pub album_type: AlbumType,
    pub label: Option<String>,
    pub release_date: Option<String>,
    pub release_date_precision: Option<String>,
    pub external_id_upc: Option<String>,
    pub popularity: i32,
}

/// Track availability state
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrackAvailability {
    /// Track audio file is available for streaming
    #[default]
    Available,
    /// Track audio file is not available (missing)
    Unavailable,
    /// Track is currently being fetched/downloaded
    Fetching,
    /// Track fetch failed
    FetchError,
}

impl TrackAvailability {
    /// Get the snake_case string representation (matches serde serialization)
    pub fn as_str(&self) -> &'static str {
        match self {
            TrackAvailability::Available => "available",
            TrackAvailability::Unavailable => "unavailable",
            TrackAvailability::Fetching => "fetching",
            TrackAvailability::FetchError => "fetch_error",
        }
    }
}

/// Track entity
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub album_id: String,
    pub disc_number: i32,
    pub track_number: i32,
    pub duration_ms: i64,
    pub explicit: bool,
    pub popularity: i32,
    /// ISO 639-1 language code or "zxx" for instrumental
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// International Standard Recording Code for cross-referencing
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id_isrc: Option<String>,
    /// Relative path to audio file (e.g., "audio/7e/c2/Yj/trackid.ogg")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_uri: Option<String>,
    /// Track availability state (computed from audio file existence)
    #[serde(default)]
    pub availability: TrackAvailability,
}

/// User-editable track metadata.
///
/// Media attachment and availability are deliberately excluded and are
/// managed together through the catalog store's media operation.
#[derive(Clone, Debug)]
pub struct TrackMetadataUpdate {
    pub name: String,
    pub album_id: String,
    pub disc_number: i32,
    pub track_number: i32,
    pub duration_ms: i64,
    pub explicit: bool,
    pub popularity: i32,
    pub language: Option<String>,
    pub external_id_isrc: Option<String>,
}

// =============================================================================
// Image Types (for lazy download from Spotify CDN)
// =============================================================================

/// Image URL from Spotify CDN
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageUrl {
    pub url: String,
    pub width: i32,
    pub height: i32,
}

// =============================================================================
// Relationship Types
// =============================================================================

/// Artist with their role on a track
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackArtist {
    pub artist: Artist,
    pub role: ArtistRole,
}

/// Disc grouping for album tracks
#[derive(Clone, Debug, Serialize)]
pub struct Disc {
    pub number: i32,
    pub tracks: Vec<Track>,
}

// =============================================================================
// Resolved/Composite Types (API Responses)
// =============================================================================

/// Full artist with all related data
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedArtist {
    pub artist: Artist,
    pub related_artists: Vec<Artist>,
}

/// Full album with tracks and artists
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedAlbum {
    pub album: Album,
    pub artists: Vec<Artist>,
    pub discs: Vec<Disc>,
}

/// Track with its artists and album info
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedTrack {
    pub track: Track,
    pub album: Album,
    pub artists: Vec<TrackArtist>,
}

/// Generic embedding attached to a catalog entity.
///
/// Embeddings are intentionally model-agnostic. The namespace identifies the
/// Facts about one available track used to build steering concepts.
#[derive(Clone, Debug, PartialEq)]
pub struct ConceptTrackFacts {
    pub track_id: String,
    /// Main artist (lowest role, then lowest rowid), used to cap examples per artist.
    pub artist_id: Option<String>,
    /// Year of the earliest release among all catalog tracks sharing this ISRC, falling
    /// back to the track's own album date.
    pub recording_year: Option<i32>,
    /// Genre tags of all credited artists.
    pub genres: Vec<String>,
}

/// embedding family/version, while metadata/model JSON describe how it was
/// produced and how callers should interpret it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntityEmbedding {
    pub entity_type: String,
    pub entity_id: String,
    pub namespace: String,
    pub dim: usize,
    pub dtype: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vector: Option<Vec<f32>>,
    pub vector_norm: f64,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub model: Value,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
pub struct EntityEmbeddingUpsert {
    pub entity_type: String,
    pub entity_id: String,
    pub namespace: String,
    pub vector: Vec<f32>,
    pub dtype: String,
    pub metadata: Value,
    pub model: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct EntityEmbeddingSearchResult {
    pub entity_type: String,
    pub entity_id: String,
    pub namespace: String,
    pub score: f32,
    pub dim: usize,
    pub dtype: String,
    pub vector_norm: f64,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub model: Value,
    pub updated_at: i64,
}

/// Sort order for discography
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiscographySort {
    #[default]
    Popularity,
    ReleaseDate,
}

/// One playable track of the library, with what a structured search filters on.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryTrackRow {
    pub id: String,
    pub name: String,
    pub disc_number: i32,
    pub track_number: i32,
    pub popularity: i32,
    pub duration_ms: i64,
    pub album_id: String,
    pub album_name: String,
    /// As stored: `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
    pub album_release_date: String,
    /// Every credited artist with its role, in credit order.
    pub artists: Vec<LibraryArtistCredit>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryArtistCredit {
    pub id: String,
    pub name: String,
    pub role: ArtistRole,
}

/// Artist's discography with pagination
#[derive(Clone, Debug, Serialize)]
pub struct ArtistDiscography {
    pub albums: Vec<Album>,
    pub total: usize,
    pub has_more: bool,
}

// =============================================================================
// Genre Types
// =============================================================================

/// Genre information with track count
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenreInfo {
    #[serde(default)]
    pub artwork_url: Option<String>,
    pub name: String,
    pub track_count: usize,
}

/// Result for paginated genre tracks query
#[derive(Clone, Debug, Serialize)]
pub struct GenreTracksResult {
    pub artwork_url: Option<String>,
    pub track_ids: Vec<String>,
    pub total: usize,
    pub has_more: bool,
}

/// Availability counts for one catalog entity type.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AvailabilityCount {
    pub total: usize,
    pub available: usize,
    pub unavailable: usize,
}

/// Aggregate catalog availability statistics.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct CatalogAvailabilityStats {
    pub artists: AvailabilityCount,
    pub albums: AvailabilityCount,
    pub tracks: AvailabilityCount,
}

/// Persisted exact catalog cardinalities maintained by database triggers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogCardinalityStats {
    pub artists: usize,
    pub albums: usize,
    pub tracks: usize,
    pub mutation_version: i64,
    pub updated_at: i64,
}

/// Number of rows repaired during availability reconciliation.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AvailabilityRepairSummary {
    pub tracks_updated: usize,
    pub albums_updated: usize,
    pub artists_updated: usize,
}

/// Availability update for a single item, used to sync search availability index.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AvailabilityItemUpdate {
    pub id: String,
    pub available: bool,
}

/// Result of a full availability refresh and stats computation.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AvailabilityRefreshResult {
    pub stats: CatalogAvailabilityStats,
    pub repaired: AvailabilityRepairSummary,
    pub track_updates: Vec<AvailabilityItemUpdate>,
    pub album_updates: Vec<AvailabilityItemUpdate>,
    pub artist_updates: Vec<AvailabilityItemUpdate>,
}

// =============================================================================
// Duration Fingerprint Types
// =============================================================================

/// Album candidate for duration fingerprint matching (Phase 2)
#[derive(Clone, Debug, Serialize)]
pub struct AlbumFingerprintCandidate {
    /// Album ID
    pub id: String,
    /// Album name
    pub name: String,
    /// Primary artist name
    pub artist_name: String,
    /// Release date (for disambiguation)
    pub release_date: Option<String>,
    /// Track count
    pub track_count: i32,
    /// Total duration in milliseconds
    pub total_duration_ms: i64,
    /// Track durations ordered by disc_number, track_number
    pub track_durations: Vec<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_artist_role_roundtrip() {
        let roles = vec![
            ArtistRole::MainArtist,
            ArtistRole::FeaturedArtist,
            ArtistRole::Composer,
            ArtistRole::Remixer,
            ArtistRole::Conductor,
            ArtistRole::Orchestra,
        ];
        for role in roles {
            let db_int = role.to_db_int();
            let parsed = ArtistRole::from_db_int(db_int);
            assert_eq!(role, parsed);
        }
    }

    #[test]
    fn test_album_type_roundtrip() {
        let types = vec![
            AlbumType::Album,
            AlbumType::Single,
            AlbumType::Compilation,
            AlbumType::AppearsOn,
        ];
        for album_type in types {
            let db_str = album_type.to_db_str();
            let parsed = AlbumType::from_db_str(db_str);
            assert_eq!(album_type, parsed);
        }
    }

    #[test]
    fn test_album_type_json_serialization() {
        // Verify serde serializes to lowercase
        let album = AlbumType::Album;
        let json = serde_json::to_string(&album).unwrap();
        assert_eq!(json, "\"album\"");

        let single = AlbumType::Single;
        let json = serde_json::to_string(&single).unwrap();
        assert_eq!(json, "\"single\"");

        let appears_on = AlbumType::AppearsOn;
        let json = serde_json::to_string(&appears_on).unwrap();
        assert_eq!(json, "\"appears_on\"");
    }

    #[test]
    fn test_artist_role_json_serialization() {
        // ArtistRole should serialize as string representation
        let role = ArtistRole::MainArtist;
        let json = serde_json::to_string(&role).unwrap();
        // Default derive serialization
        assert!(json.contains("MainArtist"));
    }
}
