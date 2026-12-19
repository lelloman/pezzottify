//! EnrichmentStore trait definition.

use super::models::{
    AlbumEnrichment, AlbumEnrichmentV1, ArtistEnrichment, ArtistEnrichmentV1, AudioFeatures,
    EnrichmentQueueItemV1, EnrichmentStats, EntityAliasV1, EntityContributorV1,
    EntityEnrichmentStatusV1, EntityEvidenceV1, EntityExternalIdV1, EntityRelationV1,
    EntitySourceV1, EntityTagV1, TrackEnrichmentV1,
};
use anyhow::Result;

/// Trait for enrichment storage backends.
pub trait EnrichmentStore: Send + Sync {
    /// Count new Work requests, regardless of current queue status, in this UTC day.
    fn work_requests_created_on_day(&self, _day_start: i64) -> Result<usize> {
        Ok(0)
    }
    fn work_scan_offset(&self) -> Result<usize> {
        Ok(0)
    }
    fn set_work_scan_offset(&self, _offset: usize) -> Result<()> {
        Ok(())
    }
    fn get_work(&self, _id: &str) -> Result<Option<super::Work>> {
        Ok(None)
    }
    fn search_works(&self, _query: &str, _limit: usize) -> Result<Vec<super::Work>> {
        Ok(Vec::new())
    }
    fn work_presentation(&self, _id: &str) -> Result<super::WorkPresentation> {
        Ok(Default::default())
    }
    fn work_relations(&self, _id: &str) -> Result<Vec<super::WorkRelation>> {
        Ok(Vec::new())
    }
    fn work_recordings(
        &self,
        id: &str,
        scope: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<super::WorkRecording>> {
        if scope == "related" {
            return Ok(Vec::new());
        }
        let Some(work) = self.get_work(id)? else {
            return Ok(Vec::new());
        };
        Ok(self
            .list_work_track_ids(id, limit, offset)?
            .into_iter()
            .map(|track_id| super::WorkRecording {
                track_id,
                work_id: id.to_owned(),
                work_title: work.title.clone(),
                scope: "direct".into(),
            })
            .collect())
    }
    fn get_work_resolution(&self, _track_id: &str) -> Result<Option<super::WorkResolution>> {
        Ok(None)
    }
    /// (track_id, first_year, last_year) for every track linked to a dated Work.
    fn list_track_composition_years(&self) -> Result<Vec<(String, i32, i32)>> {
        Ok(Vec::new())
    }
    fn list_work_track_ids(
        &self,
        _work_id: &str,
        _limit: usize,
        _offset: usize,
    ) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn resolve_track_work(
        &self,
        _track_id: &str,
        _proposal: Option<&super::WorkProposal>,
        _evidence: &serde_json::Value,
        _unresolved_reason: &str,
    ) -> Result<super::WorkResolution> {
        anyhow::bail!("work resolution is unsupported")
    }
    // =========================================================================
    // Audio Features (tracks)
    // =========================================================================

    /// Get audio features for a track by ID.
    fn get_audio_features(&self, track_id: &str) -> Result<Option<AudioFeatures>>;

    /// Insert or update audio features for a track.
    fn upsert_audio_features(&self, features: &AudioFeatures) -> Result<()>;

    /// Insert or update audio features for multiple tracks in a single transaction.
    fn upsert_audio_features_batch(&self, features: &[AudioFeatures]) -> Result<()>;

    /// Get track IDs that exist in the catalog but not in audio_features.
    /// `catalog_track_ids` is the list of available track IDs from the catalog store.
    fn get_tracks_needing_analysis(
        &self,
        catalog_track_ids: &[String],
        limit: usize,
    ) -> Result<Vec<String>>;

    // =========================================================================
    // Artist Enrichment
    // =========================================================================

    /// Get enrichment data for an artist by ID.
    fn get_artist_enrichment(&self, artist_id: &str) -> Result<Option<ArtistEnrichment>>;

    /// Insert or update enrichment data for an artist.
    fn upsert_artist_enrichment(&self, enrichment: &ArtistEnrichment) -> Result<()>;

    /// Get artist IDs that exist in the catalog but not in artist_enrichment.
    /// `catalog_artist_ids` is the list of artist IDs from the catalog store.
    fn get_artists_needing_enrichment(
        &self,
        catalog_artist_ids: &[String],
        limit: usize,
    ) -> Result<Vec<String>>;

    // =========================================================================
    // Album Enrichment
    // =========================================================================

    /// Get enrichment data for an album by ID.
    fn get_album_enrichment(&self, album_id: &str) -> Result<Option<AlbumEnrichment>>;

    /// Insert or update enrichment data for an album.
    fn upsert_album_enrichment(&self, enrichment: &AlbumEnrichment) -> Result<()>;

    /// Get album IDs that exist in the catalog but not in album_enrichment.
    /// `catalog_album_ids` is the list of album IDs from the catalog store.
    fn get_albums_needing_enrichment(
        &self,
        catalog_album_ids: &[String],
        limit: usize,
    ) -> Result<Vec<String>>;

    // =========================================================================
    // Versioned Metadata Enrichment v1
    // =========================================================================

    fn get_artist_enrichment_v1(&self, artist_id: &str) -> Result<Option<ArtistEnrichmentV1>>;
    fn upsert_artist_enrichment_v1(&self, enrichment: &ArtistEnrichmentV1) -> Result<()>;

    fn get_album_enrichment_v1(&self, album_id: &str) -> Result<Option<AlbumEnrichmentV1>>;
    fn upsert_album_enrichment_v1(&self, enrichment: &AlbumEnrichmentV1) -> Result<()>;

    fn get_track_enrichment_v1(&self, track_id: &str) -> Result<Option<TrackEnrichmentV1>>;
    fn upsert_track_enrichment_v1(&self, enrichment: &TrackEnrichmentV1) -> Result<()>;

    fn is_enrichment_missing_or_stale(
        &self,
        entity_type: &str,
        entity_id: &str,
        stale_after_secs: i64,
        now: i64,
    ) -> Result<bool>;

    fn enqueue_enrichment_if_missing_or_stale(
        &self,
        entity_type: &str,
        entity_id: &str,
        reason: &str,
        priority: i64,
        stale_after_secs: i64,
    ) -> Result<bool>;

    fn get_enrichment_queue_item(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<Option<EnrichmentQueueItemV1>>;

    fn claim_enrichment_queue_batch(&self, limit: usize) -> Result<Vec<EnrichmentQueueItemV1>>;
    fn claim_enrichment_queue_batch_for_types(
        &self,
        limit: usize,
        entity_types: &[String],
    ) -> Result<Vec<EnrichmentQueueItemV1>>;
    fn begin_enrichment_attempt(&self, id: i64) -> Result<EnrichmentQueueItemV1>;
    fn enrichment_attempt_history(&self, id: i64) -> Result<Vec<serde_json::Value>>;
    fn record_enrichment_diagnostics(&self, id: i64, value: &serde_json::Value) -> Result<()>;
    fn release_enrichment_claim(&self, id: i64, reason: &str) -> Result<()>;
    fn retry_enrichment_manually(&self, entity_type: &str, entity_id: &str) -> Result<bool>;
    fn requeue_stale_running_enrichment_queue_items(&self, stale_after_secs: i64) -> Result<usize>;
    fn complete_enrichment_queue_item(&self, id: i64) -> Result<()>;
    fn fail_enrichment_queue_item(
        &self,
        id: i64,
        error: &str,
        retry_after_secs: Option<i64>,
    ) -> Result<()>;
    /// The reference source was too busy to answer; try later at no cost to the
    /// attempt budget.
    fn postpone_enrichment_queue_item(
        &self,
        id: i64,
        error: &str,
        retry_after_secs: i64,
    ) -> Result<()>;
    /// The reference source has no record of the entity; recheck with backoff,
    /// then give up.
    fn defer_absent_enrichment_queue_item(&self, id: i64, error: &str) -> Result<()>;

    fn get_entity_enrichment_status(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<Option<EntityEnrichmentStatusV1>>;

    fn replace_entity_tags(
        &self,
        entity_type: &str,
        entity_id: &str,
        tags: &[EntityTagV1],
    ) -> Result<()>;
    fn list_entity_tags(&self, entity_type: &str, entity_id: &str) -> Result<Vec<EntityTagV1>>;

    fn replace_entity_contributors(
        &self,
        entity_type: &str,
        entity_id: &str,
        contributors: &[EntityContributorV1],
    ) -> Result<()>;
    fn list_entity_contributors(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<Vec<EntityContributorV1>>;

    fn replace_entity_relations(
        &self,
        entity_type: &str,
        entity_id: &str,
        relations: &[EntityRelationV1],
    ) -> Result<()>;
    fn list_visible_entity_relations(
        &self,
        entity_type: &str,
        entity_id: &str,
        min_confidence: f64,
    ) -> Result<Vec<EntityRelationV1>>;

    fn replace_entity_sources(
        &self,
        entity_type: &str,
        entity_id: &str,
        sources: &[EntitySourceV1],
    ) -> Result<()>;

    fn replace_entity_aliases(
        &self,
        entity_type: &str,
        entity_id: &str,
        aliases: &[EntityAliasV1],
    ) -> Result<()>;

    fn replace_entity_external_ids(
        &self,
        entity_type: &str,
        entity_id: &str,
        external_ids: &[EntityExternalIdV1],
    ) -> Result<()>;

    fn replace_entity_evidence(
        &self,
        entity_type: &str,
        entity_id: &str,
        evidence: &[EntityEvidenceV1],
    ) -> Result<()>;

    fn list_entity_evidence(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<Vec<EntityEvidenceV1>>;

    // =========================================================================
    // Statistics
    // =========================================================================

    /// Get summary statistics for the enrichment database.
    fn get_enrichment_stats(&self) -> Result<EnrichmentStats>;
}
