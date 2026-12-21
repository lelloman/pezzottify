//! CatalogStore trait definition.
//!
//! This trait abstracts catalog operations for the Spotify metadata database.
//! The database is primarily read-only (imported from Spotify dump).

use anyhow::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const MAX_ALBUM_TRACKLIST_PAGE_SIZE: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackEmbeddingNamespaceCoverage {
    pub namespace: String,
    pub embedded_tracks: usize,
    pub missing_tracks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackEmbeddingCoverage {
    pub available_tracks: usize,
    pub fully_embedded_tracks: usize,
    pub tracks_missing_any_embedding: usize,
    pub namespaces: Vec<TrackEmbeddingNamespaceCoverage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumTrackRef {
    pub track_id: String,
    pub audio_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumTracklist {
    pub album_rowid: i64,
    pub album_id: String,
    pub tracks: Vec<AlbumTrackRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlbumEmbeddingNamespaceCoverage {
    pub namespace: String,
    pub embedded_albums: usize,
    pub missing_albums: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AlbumEmbeddingCoverage {
    pub complete_local_albums: usize,
    pub namespaces: Vec<AlbumEmbeddingNamespaceCoverage>,
}

/// Trait for catalog storage backends.
pub trait CatalogStore: Send + Sync {
    /// Available tracks without cached lyrics whose retry cooldown has elapsed.
    fn lyrics_candidates(&self, _limit: usize, _now: i64) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn get_track_lyrics(&self, _id: &str) -> Result<Option<crate::lyrics::TrackLyrics>> {
        Ok(None)
    }
    fn save_track_lyrics(&self, _lyrics: &crate::lyrics::TrackLyrics) -> Result<()> {
        anyhow::bail!("Lyrics persistence is unsupported by this catalog")
    }

    // =========================================================================
    // Basic Entity Retrieval
    // =========================================================================

    /// Get an artist by ID, returning the serialized JSON representation.
    fn get_artist_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get an album by ID, returning the serialized JSON representation.
    fn get_album_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get a track by ID, returning the serialized JSON representation.
    fn get_track_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get a track by ID, returning the typed Track struct.
    fn get_track(&self, id: &str) -> Result<Option<super::Track>>;

    /// Get a track without live physical-media enrichment. Cache identity uses
    /// this so a hit never probes authoritative storage. Implementations that
    /// enrich in `get_track` must override it with an unprobed read.
    fn get_track_unprobed(&self, id: &str) -> Result<Option<super::Track>> {
        self.get_track(id)
    }

    // =========================================================================
    // Resolved Entity Retrieval
    // =========================================================================

    /// Get a resolved artist with all related data.
    fn get_resolved_artist_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get a resolved album with all related data.
    fn get_resolved_album_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get a resolved track with all related data.
    fn get_resolved_track_json(&self, id: &str) -> Result<Option<serde_json::Value>>;

    /// Get a resolved artist with all related data (typed version).
    fn get_resolved_artist(&self, id: &str) -> Result<Option<super::ResolvedArtist>>;

    /// Get a resolved album with all related data (typed version).
    fn get_resolved_album(&self, id: &str) -> Result<Option<super::ResolvedAlbum>>;

    /// Get a resolved track with all related data (typed version).
    fn get_resolved_track(&self, id: &str) -> Result<Option<super::ResolvedTrack>>;

    /// Get an artist's discography with pagination.
    fn get_discography(
        &self,
        id: &str,
        limit: usize,
        offset: usize,
        sort: super::DiscographySort,
        appears_on: bool,
    ) -> Result<Option<super::ArtistDiscography>>;

    // =========================================================================
    // Image URL Retrieval (Spotify CDN URLs)
    // =========================================================================

    /// Get the largest image URL for an album from album_images table.
    fn get_album_image_url(&self, album_id: &str) -> Result<Option<super::ImageUrl>>;

    /// Get the largest image URL for an artist from artist_images table.
    fn get_artist_image_url(&self, artist_id: &str) -> Result<Option<super::ImageUrl>>;

    /// Get the largest image URL for an item (tries album first, then artist).
    /// Returns the URL if found for either entity type.
    fn get_item_image_url(&self, item_id: &str) -> Result<Option<super::ImageUrl>> {
        // Try album first
        if let Some(url) = self.get_album_image_url(item_id)? {
            return Ok(Some(url));
        }
        // Then try artist
        self.get_artist_image_url(item_id)
    }

    // =========================================================================
    // File Path Resolution
    // =========================================================================

    /// Configured media root, retained for construction compatibility. No I/O.
    fn media_root(&self) -> PathBuf {
        PathBuf::new()
    }

    fn media_presence_page(
        &self,
        _after: i64,
        _limit: usize,
    ) -> Result<Vec<(i64, String, Option<String>)>> {
        Ok(Vec::new())
    }

    /// Page durable audio references for startup cache reconciliation. This is
    /// metadata only and deliberately independent of observed availability: a
    /// valid cached revision remains useful while original storage is offline.
    fn media_cache_audio_page(
        &self,
        _after: i64,
        _limit: usize,
    ) -> Result<Vec<(i64, String, String)>> {
        anyhow::bail!("audio cache reconciliation is unsupported")
    }

    /// Atomically attach/detach a validated media revision and its derived flags.
    fn compare_exchange_audio(
        &self,
        _id: &str,
        _expected: Option<&str>,
        _new: Option<&str>,
    ) -> Result<bool> {
        anyhow::bail!("media attachment is unsupported")
    }

    fn apply_media_observations(
        &self,
        _observations: &[(String, Option<String>, bool)],
        cancelled: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<super::AvailabilityRefreshResult> {
        self.refresh_availability_and_stats_with_cancel(cancelled)
    }

    /// Get the album ID for a track (needed for audio path resolution).
    fn get_track_album_id(&self, track_id: &str) -> Option<String>;

    /// Compute the availability of a track based on audio file existence.
    fn get_track_availability(&self, track_id: &str) -> super::TrackAvailability {
        self.get_track(track_id)
            .ok()
            .flatten()
            .map(|track| track.availability)
            .unwrap_or_default()
    }

    // =========================================================================
    // Counts (for metrics)
    // =========================================================================

    /// Get the number of artists in the catalog.
    fn get_artists_count(&self) -> usize;

    /// Get the number of albums in the catalog.
    fn get_albums_count(&self) -> usize;

    /// Get the number of tracks in the catalog.
    fn get_tracks_count(&self) -> usize;

    /// Read exact persisted catalog counts in O(1), or None until initialized.
    fn get_catalog_cardinality_stats(&self) -> Result<Option<super::CatalogCardinalityStats>> {
        Ok(None)
    }

    /// Explicitly rebuild persisted counts by scanning the catalog.
    fn rebuild_catalog_cardinality_stats(
        &self,
        _is_cancelled: std::sync::Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<super::CatalogCardinalityStats> {
        Err(anyhow::anyhow!(
            "catalog cardinality reconciliation not supported by this store"
        ))
    }

    /// Recompute derived availability and aggregate stats from persisted track flags.
    /// Physical observations are supplied separately by MediaManager; this operation
    /// must not access media files while holding catalog transactions.
    fn refresh_availability_and_stats(&self) -> Result<super::AvailabilityRefreshResult> {
        Err(anyhow::anyhow!(
            "refresh_availability_and_stats not supported by this catalog store"
        ))
    }

    /// Cancellable variant of availability refresh.
    ///
    /// Implementations should periodically check `is_cancelled` during long loops
    /// and abort early when it returns true.
    fn refresh_availability_and_stats_with_cancel(
        &self,
        _is_cancelled: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<super::AvailabilityRefreshResult> {
        self.refresh_availability_and_stats()
    }

    // =========================================================================
    // Search Support
    // =========================================================================

    /// Get all searchable content for building the search index.
    fn get_searchable_content(&self) -> Result<Vec<SearchableItem>>;

    /// Read one stable keyset page for search indexing. The returned rowid is
    /// an opaque per-entity cursor and must be persisted only with its type.
    fn get_searchable_content_page(
        &self,
        content_type: SearchableContentType,
        after_rowid: i64,
        limit: usize,
    ) -> Result<Vec<(i64, SearchableItem)>> {
        Ok(self
            .get_searchable_content()?
            .into_iter()
            .filter(|item| item.content_type == content_type)
            .enumerate()
            .filter_map(|(index, item)| {
                let rowid = index as i64 + 1;
                (rowid > after_rowid).then_some((rowid, item))
            })
            .take(limit)
            .collect())
    }

    /// Read one stable keyset page containing only currently available
    /// entities. Implementations backed by a database should override this so
    /// bootstrapping the playable search index does not scan the full catalog.
    fn get_available_searchable_content_page(
        &self,
        content_type: SearchableContentType,
        after_rowid: i64,
        limit: usize,
    ) -> Result<Vec<(i64, SearchableItem)>> {
        let mut cursor = after_rowid;
        let mut available = Vec::new();
        while available.len() < limit {
            let page = self.get_searchable_content_page(content_type, cursor, limit)?;
            if page.is_empty() {
                break;
            }
            cursor = page.last().map(|(rowid, _)| *rowid).unwrap_or(cursor);
            available.extend(page.into_iter().filter(|(_, item)| item.is_available));
        }
        available.truncate(limit);
        Ok(available)
    }

    // =========================================================================
    // Integrity Support
    // =========================================================================

    /// List all track IDs in the catalog.
    fn list_all_track_ids(&self) -> Result<Vec<String>>;

    /// List available track IDs with their audio URIs, paginated.
    /// Returns (track_id, audio_uri) pairs for tracks where track_available = 1.
    fn list_available_track_ids_with_audio_uri(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(String, String)>>;

    /// List available tracks that are missing at least one requested embedding namespace.
    fn list_available_tracks_missing_embeddings(
        &self,
        _namespaces: &[String],
        _limit: usize,
    ) -> Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }

    /// Count embedding coverage for available tracks across requested namespaces.
    fn get_track_embedding_coverage(
        &self,
        _namespaces: &[String],
    ) -> Result<TrackEmbeddingCoverage> {
        Ok(TrackEmbeddingCoverage {
            available_tracks: 0,
            fully_embedded_tracks: 0,
            tracks_missing_any_embedding: 0,
            namespaces: Vec::new(),
        })
    }

    /// List one bounded page of complete album tracklists ordered by album ID.
    fn list_complete_album_tracklists_page(
        &self,
        _after_album_rowid: Option<i64>,
        _limit: usize,
    ) -> Result<Vec<AlbumTracklist>> {
        Ok(Vec::new())
    }

    /// Count derived album embedding coverage over albums with complete local tracklists.
    fn get_album_embedding_coverage(
        &self,
        _namespaces: &[String],
        _media_path: &Path,
    ) -> Result<AlbumEmbeddingCoverage> {
        Ok(AlbumEmbeddingCoverage {
            complete_local_albums: 0,
            namespaces: Vec::new(),
        })
    }

    // =========================================================================
    // CRUD Operations
    // =========================================================================

    /// Create a new artist. Returns error if ID already exists.
    fn create_artist(&self, artist: &super::Artist) -> Result<()>;

    /// Update an existing artist. Returns error if not found.
    fn update_artist(&self, artist: &super::Artist) -> Result<()>;

    /// Delete an artist by ID. Returns true if deleted, false if not found.
    fn delete_artist(&self, id: &str) -> Result<bool>;

    /// Create a new album. Returns error if ID already exists.
    fn create_album(&self, album: &super::Album, artist_ids: &[String]) -> Result<()>;

    /// Update user-editable metadata for an existing album. Returns error if not found.
    fn update_album_metadata(
        &self,
        album_id: &str,
        metadata: &super::AlbumMetadataUpdate,
        artist_ids: Option<&[String]>,
    ) -> Result<()>;

    /// Delete an album by ID. Returns true if deleted, false if not found.
    fn delete_album(&self, id: &str) -> Result<bool>;

    /// Create a new track. Returns error if ID already exists or album doesn't exist.
    fn create_track(&self, track: &super::Track, artist_ids: &[String]) -> Result<()>;

    /// Update user-editable metadata for an existing track. Returns error if not found.
    fn update_track_metadata(
        &self,
        track_id: &str,
        metadata: &super::TrackMetadataUpdate,
        artist_ids: Option<&[String]>,
    ) -> Result<()>;

    /// Delete a track by ID. Returns true if deleted, false if not found.
    fn delete_track(&self, id: &str) -> Result<bool>;

    // =========================================================================
    // Availability Management
    // =========================================================================

    /// Set the audio URI for a track and update its availability flag.
    /// The audio_uri should be relative to the media base path (e.g., "tracks/{id}.ogg").
    fn set_track_audio_uri(&self, track_id: &str, audio_uri: &str) -> Result<()>;

    /// Remove local audio from a track while retaining its catalog metadata.
    fn clear_track_audio_uri(&self, track_id: &str) -> Result<()> {
        let _ = track_id;
        anyhow::bail!("Catalog store does not support clearing track audio")
    }

    /// Recompute and update album availability based on its tracks' audio files.
    /// Returns the new availability status.
    fn recompute_album_availability(&self, album_id: &str) -> Result<super::AlbumAvailability>;

    /// Recompute and update artist availability based on their albums' availability.
    /// An artist is available if they have at least one available album.
    /// Returns true if the artist is now available.
    fn recompute_artist_availability(&self, artist_id: &str) -> Result<bool>;

    /// Get the primary artist IDs for an album.
    fn get_album_artist_ids(&self, album_id: &str) -> Result<Vec<String>>;

    // =========================================================================
    // Generic Embeddings
    // =========================================================================

    /// Upsert one generic embedding for a catalog entity.
    fn upsert_entity_embedding(
        &self,
        _embedding: &super::EntityEmbeddingUpsert,
    ) -> Result<super::EntityEmbedding> {
        Err(anyhow::anyhow!(
            "upsert_entity_embedding not supported by this catalog store"
        ))
    }

    /// Get one embedding by entity and namespace.
    fn get_entity_embedding(
        &self,
        _entity_type: &str,
        _entity_id: &str,
        _namespace: &str,
        _include_vector: bool,
    ) -> Result<Option<super::EntityEmbedding>> {
        Ok(None)
    }

    /// List embeddings attached to one entity.
    fn list_entity_embeddings(
        &self,
        _entity_type: &str,
        _entity_id: &str,
        _include_vector: bool,
    ) -> Result<Vec<super::EntityEmbedding>> {
        Ok(Vec::new())
    }

    /// Every float32 vector of one entity type in one namespace.
    fn list_entity_vectors(
        &self,
        _entity_type: &str,
        _namespace: &str,
    ) -> Result<Vec<(String, Vec<f32>)>> {
        Ok(Vec::new())
    }

    /// (entity_id, namespace, metadata) of every embedding of one entity type, without vectors.
    fn list_entity_embedding_metadata(
        &self,
        _entity_type: &str,
    ) -> Result<Vec<(String, String, serde_json::Value)>> {
        Ok(Vec::new())
    }

    /// Facts about every available track, used to build steering concepts.
    fn list_concept_track_facts(&self) -> Result<Vec<super::ConceptTrackFacts>> {
        Ok(Vec::new())
    }

    /// Delete one embedding by entity and namespace.
    fn delete_entity_embedding(
        &self,
        _entity_type: &str,
        _entity_id: &str,
        _namespace: &str,
    ) -> Result<bool> {
        Err(anyhow::anyhow!(
            "delete_entity_embedding not supported by this catalog store"
        ))
    }

    /// Brute-force nearest-neighbor search inside one embedding namespace.
    fn search_entity_embeddings(
        &self,
        _namespace: &str,
        _query: &[f32],
        _entity_type: Option<&str>,
        _limit: usize,
    ) -> Result<Vec<super::EntityEmbeddingSearchResult>> {
        Ok(Vec::new())
    }

    /// Search playable tracks, applying availability before the result limit.
    fn search_available_track_embeddings(
        &self,
        namespace: &str,
        query: &[f32],
        limit: usize,
    ) -> Result<Vec<super::EntityEmbeddingSearchResult>> {
        let results = self.search_entity_embeddings(namespace, query, Some("track"), usize::MAX)?;
        let mut available = Vec::new();
        for result in results {
            if available.len() >= limit {
                break;
            }
            if self
                .get_track(&result.entity_id)?
                .is_some_and(|track| track.availability == super::TrackAvailability::Available)
            {
                available.push(result);
            }
        }
        Ok(available)
    }

    // =========================================================================
    // Popularity Data
    // =========================================================================

    /// Get Spotify popularity scores for multiple items.
    ///
    /// Returns a map of (item_id, item_type) -> popularity (0-100).
    /// Items not found in the catalog will not be included in the result.
    ///
    /// This is used by the popularity scoring job to incorporate static
    /// Spotify popularity data into the composite score calculation.
    fn get_items_popularity(
        &self,
        items: &[(String, SearchableContentType)],
    ) -> Result<std::collections::HashMap<(String, SearchableContentType), i32>>;

    // =========================================================================
    // Genre Browsing
    // =========================================================================

    /// Get all genres with their available track counts.
    /// Returns genres ordered by track count descending.
    fn get_genres_with_counts(&self) -> Result<Vec<super::GenreInfo>>;

    /// Get tracks for a specific genre with pagination.
    /// Returns tracks ordered by popularity descending.
    fn get_tracks_by_genre(
        &self,
        genre: &str,
        limit: usize,
        offset: usize,
    ) -> Result<super::GenreTracksResult>;

    /// Get random tracks for a genre (for radio/shuffle feature).
    fn get_random_tracks_by_genre(&self, genre: &str, limit: usize) -> Result<Vec<String>>;

    /// Get available track IDs from an album in disc/track order.
    fn get_available_album_track_ids(&self, _album_id: &str) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Every available track with its album and artist credits, for the library search.
    /// No default: a wrapping store that forgot to forward it would search an empty library.
    fn list_library_tracks(&self) -> Result<Vec<super::LibraryTrackRow>>;

    /// All available artist tracks, ranked by popularity and deduplicated by ISRC.
    fn get_artist_greatest_hits_track_ids(&self, _artist_id: &str) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Get the most popular available tracks credited to an artist.
    fn get_artist_top_track_ids(&self, _artist_id: &str, _limit: usize) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    // =========================================================================
    // Duration Fingerprint Matching
    // =========================================================================

    /// Find album candidates by duration fingerprint.
    ///
    /// Phase 1: Filter albums with matching track count and total duration (±0.1%).
    /// Returns album candidates with their track durations for Phase 2 comparison.
    fn find_albums_by_fingerprint(
        &self,
        track_count: i32,
        total_duration_ms: i64,
    ) -> Result<Vec<super::AlbumFingerprintCandidate>>;

    /// Get track durations for a specific album, ordered by disc/track number.
    ///
    /// Used for verifying uploaded content against a known album via duration fingerprint.
    fn get_album_track_durations(&self, album_id: &str) -> Result<Vec<i64>>;

    /// Update the fingerprint columns (track_count, total_duration_ms) for an album.
    /// Called after tracks are added/removed.
    fn update_album_fingerprint(&self, album_id: &str) -> Result<()>;

    // =========================================================================
    // Related Artists Enrichment
    // =========================================================================

    /// Get artists that need MusicBrainz ID lookup (mbid_lookup_status = 0).
    /// Returns (spotify_id, artist_rowid) pairs.
    fn get_artists_needing_mbid(&self, limit: usize) -> Result<Vec<(String, i64)>>;

    /// Get artists that have an mbid and need related artists fetched (mbid_lookup_status = 1).
    /// Returns (spotify_id, mbid, artist_rowid) tuples.
    fn get_artists_needing_related(&self, limit: usize) -> Result<Vec<(String, String, i64)>>;

    /// Get the MusicBrainz ID for an artist, when one has been resolved.
    fn get_artist_mbid(&self, artist_id: &str) -> Result<Option<String>>;

    /// Set the MusicBrainz ID for an artist and mark status = 1 (found).
    fn set_artist_mbid(&self, artist_id: &str, mbid: &str) -> Result<()>;

    /// Mark an artist's mbid as not found (status = 2).
    fn mark_artist_mbid_not_found(&self, artist_id: &str) -> Result<()>;

    /// Record a transient MusicBrainz lookup failure and schedule bounded retry.
    fn record_artist_mbid_failure(&self, artist_rowid: i64, error: &str) -> Result<()>;

    /// Record a transient Last.fm lookup failure and schedule bounded retry.
    fn record_artist_related_failure(&self, artist_rowid: i64, error: &str) -> Result<()>;

    /// Return claims held by a cancelled enrichment worker to the ready queue.
    fn release_artist_enrichment_claims(&self) -> Result<()>;

    /// Store related artist relationships and mark status = 3 (done).
    /// Each tuple is (related_artist_rowid, match_score).
    fn set_related_artists(&self, artist_rowid: i64, related: &[(i64, f64)]) -> Result<()>;

    /// Get related artists for an artist by ID, ordered by match score descending.
    fn get_related_artists(&self, artist_id: &str) -> Result<Vec<super::Artist>>;

    /// Look up an artist rowid by MusicBrainz ID.
    fn get_artist_rowid_by_mbid(&self, mbid: &str) -> Result<Option<i64>>;

    /// Resolve Work creators to catalog IDs without guessing from display names.
    fn get_artist_ids_by_mbids(&self, _mbids: &[String]) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Look up multiple artist rowids by MusicBrainz ID.
    ///
    /// Stores should override this with a single batched query. The default
    /// preserves compatibility for lightweight and test implementations.
    fn get_artist_rowids_by_mbids(&self, mbids: &[String]) -> Result<Vec<(String, i64)>> {
        let mut resolved = Vec::new();
        for mbid in mbids {
            if let Some(rowid) = self.get_artist_rowid_by_mbid(mbid)? {
                resolved.push((mbid.clone(), rowid));
            }
        }
        Ok(resolved)
    }
}

/// A searchable item for the search index.
#[derive(Debug, Clone)]
pub struct SearchableItem {
    pub id: String,
    pub name: String,
    pub content_type: SearchableContentType,
    /// Additional searchable text (genres, etc.)
    pub additional_text: Vec<String>,
    /// Whether this item is available (has audio content)
    pub is_available: bool,
    /// Spotify popularity, 0..=100.
    pub popularity: u8,
}

/// Type of searchable content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchableContentType {
    Artist,
    Album,
    Track,
}
