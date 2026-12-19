//! Metadata enrichment queue background job.
//!
//! The job uses the existing agent LLM settings to turn catalog context into
//! typed v1 enrichment rows plus queryable child tables.

use crate::agent::{CompletionOptions, LlmProvider, Message, OllamaProvider, OpenAIProvider};
use crate::background_jobs::{
    context::JobContext,
    job::{
        BackgroundJob, JobError, JobExecutionPolicy, JobResourceClass, JobSchedule,
        ShutdownBehavior,
    },
    JobAuditLogger,
};
use crate::catalog_store::ResolvedTrack;
use crate::config::{AgentSettings, MetadataEnrichmentJobSettings};
use crate::db_executor::DbPriority;
use crate::enrichment_store::{
    AlbumEnrichmentV1, ArtistEnrichmentV1, EnrichmentQueueItemV1, EnrichmentStore, EntityAliasV1,
    EntityContributorV1, EntityEvidenceV1, EntityExternalIdV1, EntityRelationV1, EntitySourceV1,
    EntityTagV1, TrackEnrichmentV1,
};
use crate::user::user_models::TrackPlayCount;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tracing::{info, warn};

#[path = "grounded_metadata.rs"]
mod grounded;
#[path = "enrichment_intervention.rs"]
mod intervention;

const ENRICHMENT_STALE_AFTER_SECS: i64 = 90 * 24 * 60 * 60;
const MAX_RUNTIME: Duration = Duration::from_secs(2 * 60 * 60);
// Stop claiming items early enough to release the rest of the batch and
// finish as a success instead of being cancelled by the scheduler.
const SOFT_RUNTIME: Duration = Duration::from_secs(105 * 60);
const ALL_TIME_LISTENING_START_DATE: u32 = 0;
const ALL_TIME_LISTENING_END_DATE: u32 = 99_991_231;
const LISTENING_BACKFILL_REASON: &str = "listening_backfill";
const GENERATED_SOURCE_STATUS: &str = "llm_inferred_v2";
const WIKIDATA_SOURCE_STATUS: &str = "wikidata";

#[derive(Debug, Deserialize, Default)]
struct MetadataEnrichmentRunParams {
    batch_size: Option<usize>,
    entity_types: Option<Vec<String>>,
    /// Evaluate only these tracks, without claiming queues or writing Works.
    work_dry_run_track_ids: Option<Vec<String>>,
    /// Explicit operator action: reopen a completed/terminal cycle.
    retry_entities: Option<Vec<RetryEntity>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RetryEntity {
    entity_type: String,
    entity_id: String,
}

fn normalize_entity_types(entity_types: Option<Vec<String>>) -> Vec<String> {
    entity_types
        .unwrap_or_default()
        .into_iter()
        .map(|entity_type| entity_type.trim().to_ascii_lowercase())
        .filter(|entity_type| {
            matches!(
                entity_type.as_str(),
                "artist" | "album" | "track" | "work_resolution"
            )
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListeningBackfillCandidate {
    entity_type: String,
    entity_id: String,
    priority: i64,
}

#[derive(Debug, Clone)]
struct ListenedTrackContext {
    track_id: String,
    play_count: u64,
    album_id: Option<String>,
    artist_ids: Vec<String>,
}

fn listening_priority(play_count: u64) -> i64 {
    play_count.min(i64::MAX as u64) as i64
}

fn wants_entity_type(selected: &HashSet<String>, entity_type: &str) -> bool {
    selected.is_empty() || selected.contains(entity_type)
}

fn listening_backfill_candidates(
    tracks: &[ListenedTrackContext],
    selected_entity_types: &[String],
) -> Vec<ListeningBackfillCandidate> {
    let selected = selected_entity_types
        .iter()
        .cloned()
        .collect::<HashSet<String>>();
    let mut candidates = Vec::new();

    if wants_entity_type(&selected, "track") {
        candidates.extend(
            tracks
                .iter()
                .filter(|track| !track.track_id.trim().is_empty() && track.play_count > 0)
                .map(|track| ListeningBackfillCandidate {
                    entity_type: "track".to_string(),
                    entity_id: track.track_id.clone(),
                    priority: listening_priority(track.play_count),
                }),
        );
    }

    if wants_entity_type(&selected, "album") {
        let mut album_plays: HashMap<String, u64> = HashMap::new();
        for track in tracks {
            let Some(album_id) = track.album_id.as_ref() else {
                continue;
            };
            if album_id.trim().is_empty() || track.play_count == 0 {
                continue;
            }
            let entry = album_plays.entry(album_id.clone()).or_insert(0);
            *entry = entry.saturating_add(track.play_count);
        }
        candidates.extend(album_plays.into_iter().map(|(album_id, play_count)| {
            ListeningBackfillCandidate {
                entity_type: "album".to_string(),
                entity_id: album_id,
                priority: listening_priority(play_count),
            }
        }));
    }

    if wants_entity_type(&selected, "artist") {
        let mut artist_plays: HashMap<String, u64> = HashMap::new();
        for track in tracks {
            if track.play_count == 0 {
                continue;
            }
            let mut seen_for_track = HashSet::new();
            for artist_id in &track.artist_ids {
                if artist_id.trim().is_empty() || !seen_for_track.insert(artist_id) {
                    continue;
                }
                let entry = artist_plays.entry(artist_id.clone()).or_insert(0);
                *entry = entry.saturating_add(track.play_count);
            }
        }
        candidates.extend(artist_plays.into_iter().map(|(artist_id, play_count)| {
            ListeningBackfillCandidate {
                entity_type: "artist".to_string(),
                entity_id: artist_id,
                priority: listening_priority(play_count),
            }
        }));
    }

    candidates.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| a.entity_type.cmp(&b.entity_type))
            .then_with(|| a.entity_id.cmp(&b.entity_id))
    });
    candidates
}

fn track_context_from_resolved(
    track_count: &TrackPlayCount,
    resolved: Option<ResolvedTrack>,
) -> ListenedTrackContext {
    match resolved {
        Some(resolved) => ListenedTrackContext {
            track_id: track_count.track_id.clone(),
            play_count: track_count.play_count,
            album_id: Some(resolved.album.id),
            artist_ids: resolved
                .artists
                .into_iter()
                .map(|artist| artist.artist.id)
                .collect(),
        },
        None => ListenedTrackContext {
            track_id: track_count.track_id.clone(),
            play_count: track_count.play_count,
            album_id: None,
            artist_ids: Vec::new(),
        },
    }
}

#[derive(Clone)]
pub struct MetadataEnrichmentJob {
    pub(super) settings: MetadataEnrichmentJobSettings,
    pub(super) agent: AgentSettings,
    pub(super) work_knowledge: std::sync::Arc<dyn super::work_knowledge::WorkKnowledgeLookup>,
    pub(super) soft_runtime: Duration,
}

impl MetadataEnrichmentJob {
    pub fn from_settings(settings: &MetadataEnrichmentJobSettings, agent: AgentSettings) -> Self {
        Self {
            settings: settings.clone(),
            agent,
            work_knowledge: std::sync::Arc::new(super::work_knowledge::WikidataWorkLookup),
            soft_runtime: SOFT_RUNTIME,
        }
    }

    fn build_listening_backfill_candidates(
        &self,
        ctx: &JobContext,
        selected_entity_types: &[String],
    ) -> Result<Vec<ListeningBackfillCandidate>, JobError> {
        let track_counts = ctx
            .user_db
            .run_blocking(DbPriority::Background, |store| {
                store.get_all_track_play_counts(
                    ALL_TIME_LISTENING_START_DATE,
                    ALL_TIME_LISTENING_END_DATE,
                )
            })
            .map_err(|e| {
                JobError::ExecutionFailed(format!("Failed to get listening counts: {e}"))
            })?;

        if track_counts.is_empty() {
            return Ok(Vec::new());
        }

        let needs_resolved_tracks = selected_entity_types.is_empty()
            || selected_entity_types
                .iter()
                .any(|entity_type| matches!(entity_type.as_str(), "artist" | "album"));
        let resolved_tracks = if needs_resolved_tracks {
            let track_ids = track_counts
                .iter()
                .map(|track| track.track_id.clone())
                .collect::<Vec<_>>();
            ctx.catalog_db
                .run_blocking(DbPriority::Background, move |store| {
                    track_ids
                        .iter()
                        .map(|track_id| store.get_resolved_track(track_id))
                        .collect::<anyhow::Result<Vec<_>>>()
                })
                .map_err(|e| {
                    JobError::ExecutionFailed(format!("Failed to resolve listened tracks: {e}"))
                })?
        } else {
            std::iter::repeat_n(None, track_counts.len()).collect()
        };
        let tracks = track_counts
            .iter()
            .zip(resolved_tracks)
            .map(|(track_count, resolved)| track_context_from_resolved(track_count, resolved))
            .collect::<Vec<_>>();

        Ok(listening_backfill_candidates(
            &tracks,
            selected_entity_types,
        ))
    }

    fn seed_listening_backfill(
        &self,
        ctx: &JobContext,
        store: &dyn EnrichmentStore,
        selected_entity_types: &[String],
    ) -> Result<usize, JobError> {
        let candidates = self.build_listening_backfill_candidates(ctx, selected_entity_types)?;
        let mut seeded = 0usize;
        for candidate in candidates {
            if ctx.is_cancelled() {
                return Err(JobError::Cancelled);
            }
            let reason = LISTENING_BACKFILL_REASON;
            let stale_after_secs = ENRICHMENT_STALE_AFTER_SECS;
            let queued = store
                .enqueue_enrichment_if_missing_or_stale(
                    &candidate.entity_type,
                    &candidate.entity_id,
                    reason,
                    candidate.priority,
                    stale_after_secs,
                )
                .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
            if queued {
                seeded += 1;
            }
        }
        Ok(seeded)
    }

    async fn enrich_queue_item_without_llm(
        &self,
        ctx: &JobContext,
        store: &dyn EnrichmentStore,
        item: &EnrichmentQueueItemV1,
    ) -> Result<(), ItemError> {
        if item.entity_type == "work_resolution" {
            self.enrich_work_without_llm(ctx, store, &item.entity_id)
                .await?;
            store
                .complete_enrichment_queue_item(item.id)
                .map_err(|e| ItemError::retryable(e.to_string()))?;
            return Ok(());
        }
        self.enrich_grounded(ctx, store, None, item).await
    }

    async fn enrich_queue_item(
        &self,
        ctx: &JobContext,
        store: &dyn EnrichmentStore,
        provider: &dyn LlmProvider,
        item: &EnrichmentQueueItemV1,
    ) -> Result<(), ItemError> {
        if item.entity_type == "work_resolution" {
            self.enrich_work(ctx, store, provider, &item.entity_id)
                .await?;
            store
                .complete_enrichment_queue_item(item.id)
                .map_err(|e| ItemError::retryable(e.to_string()))?;
            return Ok(());
        }
        self.enrich_grounded(ctx, store, Some(provider), item).await
    }

    fn store_metadata(
        &self,
        store: &dyn EnrichmentStore,
        provider: Option<&dyn LlmProvider>,
        input: MetadataStorageInput,
    ) -> std::result::Result<(), ItemError> {
        let MetadataStorageInput {
            entity_type,
            entity_id,
            output,
            raw_payload,
            default_external_ids,
        } = input;
        let entity_type = entity_type.as_str();
        let entity_id = entity_id.as_str();
        let now = now_secs();
        match entity_type {
            "artist" => {
                let wikidata_profile = store
                    .get_artist_enrichment_v1(entity_id)
                    .map_err(|e| {
                        ItemError::retryable(format!(
                            "artist enrichment pre-merge read failed: {e}"
                        ))
                    })?
                    .filter(|_| output.source_status.as_deref() != Some("source_backed_v3"))
                    .filter(is_wikidata_backed_profile);
                store
                    .upsert_artist_enrichment_v1(&artist_profile_from_output(
                        entity_id,
                        &output,
                        wikidata_profile.as_ref(),
                        now,
                    ))
                    .map_err(|e| {
                        ItemError::retryable(format!("artist enrichment write failed: {e}"))
                    })?
            }
            "album" => store
                .upsert_album_enrichment_v1(&AlbumEnrichmentV1 {
                    album_id: entity_id.to_string(),
                    album_kind: output.album_kind,
                    original_release_date: output.original_release_date,
                    recording_start_date: output.recording_start_date,
                    recording_end_date: output.recording_end_date,
                    release_country: output.release_country,
                    label: output.label,
                    catalog_number: output.catalog_number,
                    is_live: output.is_live,
                    is_compilation: output.is_compilation,
                    is_soundtrack: output.is_soundtrack,
                    is_concept_album: output.is_concept_album,
                    is_remix_album: output.is_remix_album,
                    is_archival: output.is_archival,
                    confidence: output.confidence,
                    summary: output.summary.clone(),
                    notes: output.notes.clone(),
                    enriched_at: now,
                    last_verified_at: Some(now),
                    source_status: output
                        .source_status
                        .clone()
                        .or_else(|| Some(GENERATED_SOURCE_STATUS.to_string())),
                })
                .map_err(|e| ItemError::retryable(format!("album enrichment write failed: {e}")))?,
            "track" => store
                .upsert_track_enrichment_v1(&TrackEnrichmentV1 {
                    track_id: entity_id.to_string(),
                    track_kind: output.track_kind,
                    work_title: output.work_title,
                    composition_date: output.composition_date,
                    recording_date: output.recording_date,
                    language: output.language,
                    is_instrumental: output.is_instrumental,
                    is_live: output.is_live,
                    is_cover: output.is_cover,
                    is_remix: output.is_remix,
                    is_remaster: output.is_remaster,
                    is_arrangement: output.is_arrangement,
                    movement_number: output.movement_number,
                    movement_title: output.movement_title,
                    key_signature: output.key_signature,
                    opus_number: output.opus_number,
                    catalog_number: output.catalog_number,
                    form: output.form,
                    confidence: output.confidence,
                    summary: output.summary.clone(),
                    notes: output.notes.clone(),
                    performance_context: output.performance_context,
                    enriched_at: now,
                    last_verified_at: Some(now),
                    source_status: output
                        .source_status
                        .clone()
                        .or_else(|| Some(GENERATED_SOURCE_STATUS.to_string())),
                })
                .map_err(|e| ItemError::retryable(format!("track enrichment write failed: {e}")))?,
            other => {
                return Err(ItemError::permanent(format!(
                    "unsupported enrichment entity type: {other}"
                )));
            }
        }

        store
            .replace_entity_tags(entity_type, entity_id, &output.tags)
            .map_err(|e| ItemError::retryable(format!("tag replacement failed: {e}")))?;
        store
            .replace_entity_contributors(entity_type, entity_id, &output.contributors)
            .map_err(|e| ItemError::retryable(format!("contributor replacement failed: {e}")))?;
        store
            .replace_entity_relations(entity_type, entity_id, &output.relations)
            .map_err(|e| ItemError::retryable(format!("relation replacement failed: {e}")))?;
        store
            .replace_entity_sources(
                entity_type,
                entity_id,
                &sources_with_llm(output.sources, provider, now, output.confidence),
            )
            .map_err(|e| ItemError::retryable(format!("source replacement failed: {e}")))?;
        store
            .replace_entity_aliases(entity_type, entity_id, &output.aliases)
            .map_err(|e| ItemError::retryable(format!("alias replacement failed: {e}")))?;
        let mut external_ids = default_external_ids;
        external_ids.extend(output.external_ids);
        store
            .replace_entity_external_ids(entity_type, entity_id, &dedupe_external_ids(external_ids))
            .map_err(|e| ItemError::retryable(format!("external id replacement failed: {e}")))?;
        store
            .replace_entity_evidence(
                entity_type,
                entity_id,
                &evidence_with_llm_response(
                    output.evidence,
                    raw_payload,
                    output.summary.as_deref().or(output.notes.as_deref()),
                ),
            )
            .map_err(|e| ItemError::retryable(format!("evidence replacement failed: {e}")))?;
        Ok(())
    }
}

impl BackgroundJob for MetadataEnrichmentJob {
    fn id(&self) -> &'static str {
        "metadata_enrichment_v1"
    }

    fn name(&self) -> &'static str {
        "Metadata Enrichment v1"
    }

    fn description(&self) -> &'static str {
        "Process queued artist, album, and track metadata enrichment requests"
    }

    fn schedule(&self) -> JobSchedule {
        if self.settings.manual_only {
            JobSchedule::Manual
        } else {
            JobSchedule::Interval(Duration::from_secs(self.settings.interval_hours * 60 * 60))
        }
    }

    fn execution_policy(&self) -> JobExecutionPolicy {
        JobExecutionPolicy::new(JobResourceClass::IoBound)
            .with_queue_timeout(Duration::from_secs(60))
            .with_max_runtime(MAX_RUNTIME)
            .with_circuit_breaker(3, Duration::from_secs(60 * 60))
    }

    fn shutdown_behavior(&self) -> ShutdownBehavior {
        ShutdownBehavior::Cancellable
    }

    fn execute(&self, ctx: &JobContext) -> Result<(), JobError> {
        self.execute_with_params(ctx, None)
    }

    fn execute_with_params(&self, ctx: &JobContext, params: Option<Value>) -> Result<(), JobError> {
        // Runs for up to SOFT_RUNTIME of network and LLM calls, so it must not
        // occupy a database executor slot: an executor timeout abandons the
        // closure without stopping it, and the single enrichment write lane
        // would stay blocked. Each store call is a short SQLite operation.
        let store = ctx.enrichment_store.as_ref().ok_or_else(|| {
            JobError::ExecutionFailed("Enrichment store not available in job context".to_string())
        })?;
        self.execute_with_store(ctx, params, store.as_ref())
    }
}

impl MetadataEnrichmentJob {
    pub(super) fn execute_with_store(
        &self,
        ctx: &JobContext,
        params: Option<Value>,
        store: &dyn EnrichmentStore,
    ) -> Result<(), JobError> {
        let params = match params {
            Some(value) => serde_json::from_value::<MetadataEnrichmentRunParams>(value)
                .map_err(|e| JobError::ExecutionFailed(format!("Invalid params: {e}")))?,
            None => MetadataEnrichmentRunParams::default(),
        };
        if let Some(entities) = params.retry_entities {
            if params.work_dry_run_track_ids.is_some()
                || entities.is_empty()
                || entities.len() > 50
                || entities.iter().any(|e| {
                    e.entity_id.trim().is_empty()
                        || e.entity_id.len() > 200
                        || !matches!(
                            e.entity_type.as_str(),
                            "artist" | "album" | "track" | "work_resolution"
                        )
                })
            {
                return Err(JobError::ExecutionFailed("retry_entities must contain 1–50 valid entities and cannot be combined with a dry run".into()));
            }
            let mut results = Vec::new();
            for entity in entities {
                let reopened = store
                    .retry_enrichment_manually(&entity.entity_type, &entity.entity_id)
                    .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                results.push(serde_json::json!({"entity_type":entity.entity_type,"entity_id":entity.entity_id,"reopened":reopened}));
            }
            JobAuditLogger::new(ctx.server_db.clone(), self.id())
                .log_completed(Some(serde_json::json!({"manual_retry":results})));
            return Ok(());
        }
        let batch_size = params.batch_size.unwrap_or(self.settings.batch_size).max(1);
        if let Some(ids) = params.work_dry_run_track_ids {
            if ids.is_empty()
                || ids.len() > 50
                || ids.iter().any(|id| id.trim().is_empty() || id.len() > 200)
            {
                return Err(JobError::ExecutionFailed(
                    "work_dry_run_track_ids must contain 1–50 track IDs".into(),
                ));
            }
            if !self.agent.enabled {
                return Err(JobError::ExecutionFailed(
                    "Work evaluation requires an enabled LLM provider".into(),
                ));
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
            let provider = build_intervention_provider(&self.agent);
            let audit = JobAuditLogger::new(ctx.server_db.clone(), self.id());
            audit.log_started(Some(
                serde_json::json!({"work_dry_run":true,"track_ids":ids}),
            ));
            let mut results = Vec::new();
            for id in ids {
                audit.log_progress(serde_json::json!({"phase":"work_research_started","work_dry_run":true,"track_id":id}));
                let result = runtime.block_on(enrich_until_cancelled(
                    &ctx.cancellation_token,
                    store,
                    &[],
                    self.research_work(ctx, store, provider.as_ref(), &id),
                ))?;
                let report = match result {
                    Ok(evaluation) => serde_json::json!({"track_id":id,"evaluation":evaluation}),
                    Err(error) => serde_json::json!({"track_id":id,"error":format!("{error:?}")}),
                };
                audit.log_progress(serde_json::json!({"phase":"work_research_finished","work_dry_run":true,"result":report}));
                results.push(report);
            }
            audit.log_completed(Some(
                serde_json::json!({"work_dry_run":true,"results":results}),
            ));
            return Ok(());
        }
        let entity_types = normalize_entity_types(params.entity_types);
        let selected_entity_types = if entity_types.is_empty() {
            vec![
                "artist".to_string(),
                "album".to_string(),
                "track".to_string(),
                "work_resolution".to_string(),
            ]
        } else {
            entity_types.clone()
        };

        let requeued_stale_running = store
            .requeue_stale_running_enrichment_queue_items(self.settings.retry_after_secs as i64)
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        if requeued_stale_running > 0 {
            info!(
                "Requeued {} stale running metadata enrichment items",
                requeued_stale_running
            );
        }
        let audit = JobAuditLogger::new(ctx.server_db.clone(), self.id());
        audit.log_started(Some(serde_json::json!({
            "batch_size": batch_size,
            "entity_types": selected_entity_types.clone(),
            "requeued_stale_running": requeued_stale_running,
        })));

        let claim_batch = || {
            if entity_types.is_empty() {
                store.claim_enrichment_queue_batch(batch_size)
            } else {
                store.claim_enrichment_queue_batch_for_types(batch_size, &entity_types)
            }
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))
        };

        let mut batch = claim_batch()?;
        // Discover Works independently of pending enrichment and retries.
        // The scan enforces its persistent daily admission budget.
        let mut seeded =
            if entity_types.is_empty() || entity_types.iter().any(|t| t == "work_resolution") {
                self.seed_work_resolution(ctx, store, batch_size)?
            } else {
                0
            };
        if batch.is_empty() {
            // Preserve listening backfill when the original queue was idle;
            // newly discovered Works must not suppress higher-priority discovery.
            seeded += self.seed_listening_backfill(ctx, store, &entity_types)?;
            if seeded > 0 {
                batch = claim_batch()?;
            }
        }

        if batch.is_empty() {
            audit.log_completed(Some(serde_json::json!({
                "processed": 0,
                "seeded": seeded,
                "batch_size": batch_size,
                "entity_types": selected_entity_types.clone(),
                "requeued_stale_running": requeued_stale_running,
            })));
            return Ok(());
        }

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| {
                JobError::ExecutionFailed(format!(
                    "Failed to create metadata enrichment runtime: {e}"
                ))
            })?;

        let provider = if self.agent.enabled {
            Some(build_provider(&self.agent))
        } else {
            None
        };
        let intervention_provider = self
            .agent
            .enabled
            .then(|| build_intervention_provider(&self.agent));
        let deadline = std::time::Instant::now() + self.soft_runtime;
        let mut deferred = 0usize;
        let mut processed = 0usize;
        let mut retryable_failures = 0usize;
        let mut permanent_failures = 0usize;
        let mut absent = 0usize;
        let mut unavailable = 0usize;
        let mut terminal_failures = 0usize;
        for (index, item) in batch.iter().enumerate() {
            if std::time::Instant::now() >= deadline {
                for item in &batch[index..] {
                    store
                        .release_enrichment_claim(item.id, "Deferred by runtime budget")
                        .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                }
                deferred = batch.len() - index;
                info!(
                    "Metadata enrichment reached its {:?} runtime budget; deferred {} items",
                    self.soft_runtime, deferred
                );
                break;
            }
            let result = runtime.block_on(enrich_until_cancelled(
                &ctx.cancellation_token,
                store,
                &batch[index..],
                async {
                    let item = store
                        .begin_enrichment_attempt(item.id)
                        .map_err(|e| ItemError::retryable(e.to_string()))?;
                    audit.log_progress(serde_json::json!({"phase":"enrichment_item_started","queue_id":item.id,"entity_type":item.entity_type,"entity_id":item.entity_id,"stage":item.stage,"cycle":item.cycle,"normal_attempts":item.normal_attempts,"agent_attempts":item.agent_attempts}));
                    if item.stage.as_deref() == Some("agent") {
                        self.intervene(ctx, store, intervention_provider.as_deref(), &item)
                            .await
                    } else {
                        self.run_normal_attempt(ctx, store, provider.as_deref(), &item)
                            .await
                    }
                },
            ))?;

            match result {
                Ok(()) => processed += 1,
                Err(ItemError::Retryable(message)) => {
                    warn!(
                        "Metadata enrichment failed for {} {}: {}",
                        item.entity_type, item.entity_id, message
                    );
                    store
                        .fail_enrichment_queue_item(
                            item.id,
                            &message,
                            Some(self.settings.retry_after_secs as i64),
                        )
                        .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                    retryable_failures += 1;
                }
                Err(ItemError::Absent(message)) => {
                    info!(
                        "Metadata enrichment deferred for {} {}: {}",
                        item.entity_type, item.entity_id, message
                    );
                    store
                        .defer_absent_enrichment_queue_item(item.id, &message)
                        .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                    absent += 1;
                }
                Err(ItemError::Unavailable(message)) => {
                    info!(
                        "Metadata enrichment postponed for {} {}: {}",
                        item.entity_type, item.entity_id, message
                    );
                    store
                        .postpone_enrichment_queue_item(
                            item.id,
                            &message,
                            self.settings.retry_after_secs as i64,
                        )
                        .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                    unavailable += 1;
                }
                Err(ItemError::Permanent(message)) => {
                    warn!(
                        "Metadata enrichment permanently failed for {} {}: {}",
                        item.entity_type, item.entity_id, message
                    );
                    store
                        .fail_enrichment_queue_item(item.id, &message, None)
                        .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
                    permanent_failures += 1;
                }
            }
            if let Some(q) = store
                .get_enrichment_queue_item(&item.entity_type, &item.entity_id)
                .map_err(|e| JobError::ExecutionFailed(e.to_string()))?
            {
                if q.status == "failed_enrichment" {
                    terminal_failures += 1;
                }
                audit.log_progress(serde_json::json!({"phase":"enrichment_item_finished","queue_id":q.id,"entity_type":q.entity_type,"entity_id":q.entity_id,"status":q.status,"stage":q.stage,"cycle":q.cycle,"normal_attempts":q.normal_attempts,"agent_attempts":q.agent_attempts,"last_error":q.last_error}));
            }
        }

        let summary = format!(
            "Metadata enrichment completed {processed} items successfully ({retryable_failures} retryable errors, \
             {permanent_failures} permanent errors, {absent} absent from source, {unavailable} postponed by a busy source, \
             {deferred} deferred)"
        );
        if processed == 0 {
            warn!("{summary}");
        } else {
            info!("{summary}");
        }
        audit.log_completed(Some(serde_json::json!({
            "processed": processed,
            "attempted": processed + retryable_failures + permanent_failures,
            "succeeded": processed,
            "terminal_failures": terminal_failures,
            "retry_scheduled": retryable_failures + permanent_failures - terminal_failures,
            "retryable_failures": retryable_failures,
            "permanent_failures": permanent_failures,
            "deferred": deferred,
            "absent_from_source": absent,
            "source_unavailable": unavailable,
            "seeded": seeded,
            "batch_size": batch_size,
            "entity_types": selected_entity_types.clone(),
            "requeued_stale_running": requeued_stale_running,
            "provider": provider.as_ref().map(|provider| provider.name()).unwrap_or("deterministic"),
            "model": provider.as_ref().map(|provider| provider.model()).unwrap_or("wikidata"),
            "intervention_provider":intervention_provider.as_ref().map(|provider|provider.name()),
            "intervention_model":intervention_provider.as_ref().map(|provider|provider.model()),
        })));
        Ok(())
    }
}

#[derive(Debug)]
pub(super) enum ItemError {
    Retryable(String),
    Permanent(String),
    /// The reference source has no record of the entity; neither retrying
    /// soon nor agent research can verify it.
    Absent(String),
    /// The reference source is overloaded. The entity was not looked up, so
    /// this must not count against it.
    Unavailable(String),
}

impl ItemError {
    pub(super) fn from_source(error: anyhow::Error) -> Self {
        let message = format!("{error:#}");
        if error.is::<super::source_knowledge::SourceBusy>() {
            Self::Unavailable(message)
        } else {
            Self::Retryable(message)
        }
    }

    fn retryable(message: String) -> Self {
        Self::Retryable(message)
    }

    fn permanent(message: String) -> Self {
        Self::Permanent(message)
    }
}

struct MetadataStorageInput {
    entity_type: String,
    entity_id: String,
    output: MetadataOutput,
    raw_payload: Value,
    default_external_ids: Vec<EntityExternalIdV1>,
}

#[derive(Debug, Default)]
struct MetadataOutput {
    kind: Option<String>,
    birth_date: Option<String>,
    death_date: Option<String>,
    foundation_date: Option<String>,
    dissolution_date: Option<String>,
    origin_place: Option<String>,
    origin_country: Option<String>,
    primary_language: Option<String>,
    is_person: Option<bool>,
    is_group: Option<bool>,
    is_composer: Option<bool>,
    is_performer: Option<bool>,
    is_conductor: Option<bool>,
    is_producer: Option<bool>,
    album_kind: Option<String>,
    original_release_date: Option<String>,
    recording_start_date: Option<String>,
    recording_end_date: Option<String>,
    release_country: Option<String>,
    label: Option<String>,
    catalog_number: Option<String>,
    is_live: Option<bool>,
    is_compilation: Option<bool>,
    is_soundtrack: Option<bool>,
    is_concept_album: Option<bool>,
    is_remix_album: Option<bool>,
    is_archival: Option<bool>,
    track_kind: Option<String>,
    work_title: Option<String>,
    composition_date: Option<String>,
    recording_date: Option<String>,
    language: Option<String>,
    is_instrumental: Option<bool>,
    is_cover: Option<bool>,
    is_remix: Option<bool>,
    is_remaster: Option<bool>,
    is_arrangement: Option<bool>,
    movement_number: Option<i64>,
    movement_title: Option<String>,
    key_signature: Option<String>,
    opus_number: Option<String>,
    form: Option<String>,
    confidence: Option<f64>,
    summary: Option<String>,
    bio: Option<String>,
    notes: Option<String>,
    performance_context: Option<String>,
    source_status: Option<String>,
    tags: Vec<EntityTagV1>,
    contributors: Vec<EntityContributorV1>,
    relations: Vec<EntityRelationV1>,
    aliases: Vec<EntityAliasV1>,
    external_ids: Vec<EntityExternalIdV1>,
    sources: Vec<EntitySourceV1>,
    evidence: Vec<EntityEvidenceV1>,
}

#[derive(Debug, Deserialize, Default)]
struct RawMetadataOutput {
    kind: Option<String>,
    birth_date: Option<String>,
    death_date: Option<String>,
    foundation_date: Option<String>,
    dissolution_date: Option<String>,
    origin_place: Option<String>,
    origin_country: Option<String>,
    primary_language: Option<String>,
    is_person: Option<bool>,
    is_group: Option<bool>,
    is_composer: Option<bool>,
    is_performer: Option<bool>,
    is_conductor: Option<bool>,
    is_producer: Option<bool>,
    album_kind: Option<String>,
    original_release_date: Option<String>,
    recording_start_date: Option<String>,
    recording_end_date: Option<String>,
    release_country: Option<String>,
    label: Option<String>,
    catalog_number: Option<String>,
    is_live: Option<bool>,
    is_compilation: Option<bool>,
    is_soundtrack: Option<bool>,
    is_concept_album: Option<bool>,
    is_remix_album: Option<bool>,
    is_archival: Option<bool>,
    track_kind: Option<String>,
    work_title: Option<String>,
    composition_date: Option<String>,
    recording_date: Option<String>,
    language: Option<String>,
    is_instrumental: Option<bool>,
    is_cover: Option<bool>,
    is_remix: Option<bool>,
    is_remaster: Option<bool>,
    is_arrangement: Option<bool>,
    movement_number: Option<i64>,
    movement_title: Option<String>,
    key_signature: Option<String>,
    opus_number: Option<String>,
    form: Option<String>,
    confidence: Option<f64>,
    summary: Option<String>,
    bio: Option<String>,
    notes: Option<String>,
    performance_context: Option<String>,
    source_status: Option<String>,
    #[serde(default)]
    tags: Vec<TagOutput>,
    #[serde(default)]
    contributors: Vec<ContributorOutput>,
    #[serde(default)]
    relations: Vec<RelationOutput>,
    #[serde(default)]
    aliases: Vec<AliasOutput>,
    #[serde(default)]
    external_ids: Vec<ExternalIdOutput>,
    #[serde(default)]
    sources: Vec<SourceOutput>,
    #[serde(default)]
    evidence: Vec<EvidenceOutput>,
}

impl RawMetadataOutput {
    fn normalized(self, entity_type: &str, entity_id: &str) -> MetadataOutput {
        MetadataOutput {
            kind: clean_opt_string(self.kind),
            birth_date: clean_opt_string(self.birth_date),
            death_date: clean_opt_string(self.death_date),
            foundation_date: clean_opt_string(self.foundation_date),
            dissolution_date: clean_opt_string(self.dissolution_date),
            origin_place: clean_opt_string(self.origin_place),
            origin_country: clean_opt_string(self.origin_country),
            primary_language: clean_opt_string(self.primary_language),
            is_person: self.is_person,
            is_group: self.is_group,
            is_composer: self.is_composer,
            is_performer: self.is_performer,
            is_conductor: self.is_conductor,
            is_producer: self.is_producer,
            album_kind: clean_opt_string(self.album_kind),
            original_release_date: clean_opt_string(self.original_release_date),
            recording_start_date: clean_opt_string(self.recording_start_date),
            recording_end_date: clean_opt_string(self.recording_end_date),
            release_country: clean_opt_string(self.release_country),
            label: clean_opt_string(self.label),
            catalog_number: clean_opt_string(self.catalog_number),
            is_live: self.is_live,
            is_compilation: self.is_compilation,
            is_soundtrack: self.is_soundtrack,
            is_concept_album: self.is_concept_album,
            is_remix_album: self.is_remix_album,
            is_archival: self.is_archival,
            track_kind: clean_opt_string(self.track_kind),
            work_title: clean_opt_string(self.work_title),
            composition_date: clean_opt_string(self.composition_date),
            recording_date: clean_opt_string(self.recording_date),
            language: clean_opt_string(self.language),
            is_instrumental: self.is_instrumental,
            is_cover: self.is_cover,
            is_remix: self.is_remix,
            is_remaster: self.is_remaster,
            is_arrangement: self.is_arrangement,
            movement_number: self.movement_number,
            movement_title: clean_opt_string(self.movement_title),
            key_signature: clean_opt_string(self.key_signature),
            opus_number: clean_opt_string(self.opus_number),
            form: clean_opt_string(self.form),
            confidence: clamp_confidence(self.confidence),
            summary: clean_opt_string(self.summary),
            bio: clean_opt_string(self.bio),
            notes: clean_opt_string(self.notes),
            performance_context: clean_opt_string(self.performance_context),
            source_status: clean_opt_string(self.source_status),
            tags: self
                .tags
                .into_iter()
                .filter_map(TagOutput::into_model)
                .collect(),
            contributors: self
                .contributors
                .into_iter()
                .filter_map(ContributorOutput::into_model)
                .collect(),
            relations: self
                .relations
                .into_iter()
                .filter_map(|relation| relation.into_model(entity_type, entity_id))
                .collect(),
            aliases: self
                .aliases
                .into_iter()
                .filter_map(AliasOutput::into_model)
                .collect(),
            external_ids: self
                .external_ids
                .into_iter()
                .filter_map(ExternalIdOutput::into_model)
                .collect(),
            sources: self
                .sources
                .into_iter()
                .filter_map(SourceOutput::into_model)
                .collect(),
            evidence: self
                .evidence
                .into_iter()
                .filter_map(EvidenceOutput::into_model)
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct TagOutput {
    tag_type: Option<String>,
    tag: Option<String>,
    confidence: Option<f64>,
    source: Option<String>,
}

impl TagOutput {
    fn into_model(self) -> Option<EntityTagV1> {
        Some(EntityTagV1 {
            tag_type: clean_opt_string(self.tag_type)?,
            tag: clean_opt_string(self.tag)?,
            confidence: clamp_confidence(self.confidence),
            source: clean_opt_string(self.source),
        })
    }
}

#[derive(Debug, Deserialize)]
struct ContributorOutput {
    contributor_name: Option<String>,
    contributor_id: Option<String>,
    role: Option<String>,
    confidence: Option<f64>,
}

impl ContributorOutput {
    fn into_model(self) -> Option<EntityContributorV1> {
        Some(EntityContributorV1 {
            contributor_name: clean_opt_string(self.contributor_name)?,
            contributor_id: clean_opt_string(self.contributor_id),
            role: clean_opt_string(self.role)?,
            confidence: clamp_confidence(self.confidence),
        })
    }
}

#[derive(Debug, Deserialize)]
struct RelationOutput {
    relation_type: Option<String>,
    target_entity_type: Option<String>,
    target_entity_id: Option<String>,
    external_target_name: Option<String>,
    external_target_url: Option<String>,
    confidence: Option<f64>,
    evidence: Option<Value>,
}

impl RelationOutput {
    fn into_model(self, entity_type: &str, entity_id: &str) -> Option<EntityRelationV1> {
        let confidence = clamp_confidence(self.confidence);
        let target_entity_type = clean_opt_string(self.target_entity_type);
        let target_entity_id = clean_opt_string(self.target_entity_id);
        let external_target_name = clean_opt_string(self.external_target_name);
        let external_target_url = clean_opt_string(self.external_target_url);
        if target_entity_id.is_none()
            && external_target_name.is_none()
            && external_target_url.is_none()
        {
            return None;
        }
        Some(EntityRelationV1 {
            source_entity_type: entity_type.to_string(),
            source_entity_id: entity_id.to_string(),
            relation_type: clean_opt_string(self.relation_type)?,
            target_entity_type,
            target_entity_id,
            external_target_name,
            external_target_url,
            visible: confidence.unwrap_or(0.0) >= 0.8,
            confidence,
            evidence: self.evidence,
        })
    }
}

#[derive(Debug, Deserialize)]
struct AliasOutput {
    alias: Option<String>,
    locale: Option<String>,
    source: Option<String>,
    confidence: Option<f64>,
}

impl AliasOutput {
    fn into_model(self) -> Option<EntityAliasV1> {
        Some(EntityAliasV1 {
            alias: clean_opt_string(self.alias)?,
            locale: clean_opt_string(self.locale),
            source: clean_opt_string(self.source),
            confidence: clamp_confidence(self.confidence),
        })
    }
}

#[derive(Debug, Deserialize)]
struct ExternalIdOutput {
    provider: Option<String>,
    external_id: Option<String>,
    url: Option<String>,
    confidence: Option<f64>,
}

impl ExternalIdOutput {
    fn into_model(self) -> Option<EntityExternalIdV1> {
        let external_id = clean_opt_string(self.external_id);
        let url = clean_opt_string(self.url);
        if external_id.is_none() && url.is_none() {
            return None;
        }
        Some(EntityExternalIdV1 {
            provider: clean_opt_string(self.provider)?,
            external_id,
            url,
            confidence: clamp_confidence(self.confidence),
        })
    }
}

#[derive(Debug, Deserialize)]
struct SourceOutput {
    source_name: Option<String>,
    source_url: Option<String>,
    retrieved_at: Option<i64>,
    confidence: Option<f64>,
}

impl SourceOutput {
    fn into_model(self) -> Option<EntitySourceV1> {
        Some(EntitySourceV1 {
            source_name: clean_opt_string(self.source_name)?,
            source_url: clean_opt_string(self.source_url),
            retrieved_at: self.retrieved_at,
            confidence: clamp_confidence(self.confidence),
        })
    }
}

#[derive(Debug, Deserialize)]
struct EvidenceOutput {
    source_name: Option<String>,
    source_url: Option<String>,
    snippet: Option<String>,
    raw_payload: Option<Value>,
}

impl EvidenceOutput {
    fn into_model(self) -> Option<EntityEvidenceV1> {
        let snippet = clean_opt_string(self.snippet);
        let raw_payload = self.raw_payload;
        if snippet.is_none() && raw_payload.is_none() {
            return None;
        }
        Some(EntityEvidenceV1 {
            source_name: clean_opt_string(self.source_name),
            source_url: clean_opt_string(self.source_url),
            snippet,
            raw_payload,
        })
    }
}

fn is_wikidata_backed_profile(profile: &ArtistEnrichmentV1) -> bool {
    profile
        .source_status
        .as_deref()
        .map(|status| status.split('+').any(|part| part == WIKIDATA_SOURCE_STATUS))
        .unwrap_or(false)
}

fn artist_profile_from_output(
    artist_id: &str,
    output: &MetadataOutput,
    wikidata: Option<&ArtistEnrichmentV1>,
    now: i64,
) -> ArtistEnrichmentV1 {
    ArtistEnrichmentV1 {
        artist_id: artist_id.to_string(),
        kind: wikidata
            .and_then(|profile| profile.kind.clone())
            .or_else(|| output.kind.clone()),
        birth_date: wikidata
            .and_then(|profile| profile.birth_date.clone())
            .or_else(|| output.birth_date.clone()),
        death_date: wikidata
            .and_then(|profile| profile.death_date.clone())
            .or_else(|| output.death_date.clone()),
        foundation_date: wikidata
            .and_then(|profile| profile.foundation_date.clone())
            .or_else(|| output.foundation_date.clone()),
        dissolution_date: wikidata
            .and_then(|profile| profile.dissolution_date.clone())
            .or_else(|| output.dissolution_date.clone()),
        origin_place: wikidata
            .and_then(|profile| profile.origin_place.clone())
            .or_else(|| output.origin_place.clone()),
        origin_country: wikidata
            .and_then(|profile| profile.origin_country.clone())
            .or_else(|| output.origin_country.clone()),
        primary_language: output
            .primary_language
            .clone()
            .or_else(|| wikidata.and_then(|profile| profile.primary_language.clone())),
        is_person: wikidata
            .and_then(|profile| profile.is_person)
            .or(output.is_person),
        is_group: wikidata
            .and_then(|profile| profile.is_group)
            .or(output.is_group),
        is_composer: output
            .is_composer
            .or_else(|| wikidata.and_then(|profile| profile.is_composer)),
        is_performer: output
            .is_performer
            .or_else(|| wikidata.and_then(|profile| profile.is_performer)),
        is_conductor: output
            .is_conductor
            .or_else(|| wikidata.and_then(|profile| profile.is_conductor)),
        is_producer: output
            .is_producer
            .or_else(|| wikidata.and_then(|profile| profile.is_producer)),
        confidence: match (
            wikidata.and_then(|profile| profile.confidence),
            output.confidence,
        ) {
            (Some(wikidata_confidence), Some(output_confidence)) => {
                Some(wikidata_confidence.max(output_confidence))
            }
            (Some(wikidata_confidence), None) => Some(wikidata_confidence),
            (None, output_confidence) => output_confidence,
        },
        summary: output
            .summary
            .clone()
            .or_else(|| wikidata.and_then(|profile| profile.summary.clone())),
        bio: output
            .bio
            .clone()
            .or_else(|| wikidata.and_then(|profile| profile.bio.clone())),
        enriched_at: now,
        last_verified_at: Some(now),
        source_status: Some(artist_source_status(
            output.source_status.as_deref(),
            wikidata,
        )),
    }
}

fn artist_source_status(
    output_status: Option<&str>,
    wikidata: Option<&ArtistEnrichmentV1>,
) -> String {
    let output_status = output_status.unwrap_or(GENERATED_SOURCE_STATUS);
    if wikidata.is_some()
        && !output_status
            .split('+')
            .any(|part| part == WIKIDATA_SOURCE_STATUS)
    {
        format!("{WIKIDATA_SOURCE_STATUS}+{output_status}")
    } else {
        output_status.to_string()
    }
}

pub(super) fn build_provider(agent: &AgentSettings) -> Box<dyn LlmProvider> {
    match agent.llm.provider.as_str() {
        "openai" => {
            let provider = match &agent.llm.api_key_command {
                Some(command) => OpenAIProvider::with_key_command(
                    agent.llm.base_url.clone(),
                    agent.llm.model.clone(),
                    command.clone(),
                ),
                None => OpenAIProvider::new(
                    agent.llm.base_url.clone(),
                    agent.llm.model.clone(),
                    agent.llm.api_key.clone(),
                ),
            };
            Box::new(
                provider
                    .with_reasoning_effort(agent.llm.reasoning_effort.clone())
                    .with_thinking_budget(agent.llm.thinking_budget_tokens),
            )
        }
        _ => Box::new(OllamaProvider::new(
            agent.llm.base_url.clone(),
            agent.llm.model.clone(),
        )),
    }
}

pub(super) fn build_intervention_provider(agent: &AgentSettings) -> Box<dyn LlmProvider> {
    let mut settings = agent.clone();
    if let Some(model) = &agent.llm.intervention_model {
        settings.llm.model = model.clone();
        // Model-specific extraction controls must not leak into another backend.
        settings.llm.reasoning_effort = agent.llm.intervention_reasoning_effort.clone();
        settings.llm.thinking_budget_tokens = None;
    } else if agent.llm.intervention_reasoning_effort.is_some() {
        settings.llm.reasoning_effort = agent.llm.intervention_reasoning_effort.clone();
    }
    build_provider(&settings)
}

/// Never parse a partial answer (or reasoning-only response) as durable metadata.
pub(super) fn require_complete_answer(
    response: &crate::agent::CompletionResponse,
) -> Result<(), ItemError> {
    if response.finish_reason != crate::agent::llm::FinishReason::Stop {
        return Err(ItemError::retryable(format!(
            "LLM did not finish its answer ({:?}); no enrichment saved",
            response.finish_reason
        )));
    }
    if response.message.content.trim().is_empty() {
        return Err(ItemError::retryable("LLM returned no final answer".into()));
    }
    Ok(())
}

fn sources_with_llm(
    mut sources: Vec<EntitySourceV1>,
    provider: Option<&dyn LlmProvider>,
    now: i64,
    confidence: Option<f64>,
) -> Vec<EntitySourceV1> {
    let Some(provider) = provider else {
        return sources;
    };
    sources.push(EntitySourceV1 {
        source_name: format!("llm:{}:{}", provider.name(), provider.model()),
        source_url: None,
        retrieved_at: Some(now),
        confidence,
    });
    sources
}

fn evidence_with_llm_response(
    mut evidence: Vec<EntityEvidenceV1>,
    raw_payload: Value,
    snippet: Option<&str>,
) -> Vec<EntityEvidenceV1> {
    evidence.push(EntityEvidenceV1 {
        source_name: Some("enrichment_result".to_string()),
        source_url: None,
        snippet: snippet.map(|s| s.chars().take(512).collect()),
        raw_payload: Some(raw_payload),
    });
    evidence
}

fn dedupe_external_ids(external_ids: Vec<EntityExternalIdV1>) -> Vec<EntityExternalIdV1> {
    let mut deduped = Vec::new();
    for external_id in external_ids {
        let exists = deduped.iter().any(|existing: &EntityExternalIdV1| {
            existing.provider == external_id.provider
                && existing.external_id == external_id.external_id
                && existing.url == external_id.url
        });
        if !exists {
            deduped.push(external_id);
        }
    }
    deduped
}

fn clean_opt_string(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && value != "null")
}

fn clamp_confidence(value: Option<f64>) -> Option<f64> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
}

fn extract_json_object(content: &str) -> Option<String> {
    let start = content.find('{')?;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in content[start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let end = start + offset + ch.len_utf8();
                    return Some(content[start..end].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// Drop an in-flight network future on cancellation, then release every item
// claimed by this batch that has not yet completed. No transaction spans await.
async fn enrich_until_cancelled<T>(
    cancellation: &tokio_util::sync::CancellationToken,
    store: &dyn EnrichmentStore,
    unfinished: &[EnrichmentQueueItemV1],
    work: impl std::future::Future<Output = T>,
) -> Result<T, JobError> {
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => {
            for item in unfinished {
                store.release_enrichment_claim(item.id, "Interrupted by shutdown")
                    .map_err(|error| JobError::ExecutionFailed(error.to_string()))?;
            }
            Err(JobError::Cancelled)
        }
        result = work => Ok(result),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn enrichment_rejects_truncated_or_empty_final_answers() {
        use crate::agent::llm::{CompletionResponse, FinishReason};
        let mut response = CompletionResponse {
            message: crate::agent::Message::assistant("{\"summary\":\"plausible but incomplete\"}"),
            finish_reason: FinishReason::MaxTokens,
            usage: None,
        };
        assert!(super::require_complete_answer(&response).is_err());
        response.finish_reason = FinishReason::Stop;
        assert!(super::require_complete_answer(&response).is_ok());
        response.message.content.clear();
        assert!(super::require_complete_answer(&response).is_err());
        response.message.content = "{}".into();
        response.finish_reason = FinishReason::Error;
        assert!(super::require_complete_answer(&response).is_err());
    }

    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn shutdown_cancels_pending_enrichment_and_requeues_unfinished_batch() {
        let temp = tempfile::TempDir::new().unwrap();
        let (ctx, _, store) = test_job_context(&temp);
        for id in ["done", "active", "waiting"] {
            store
                .enqueue_enrichment_if_missing_or_stale("track", id, "test", 1, 3600)
                .unwrap();
        }
        let batch = store.claim_enrichment_queue_batch(3).unwrap();
        store.complete_enrichment_queue_item(batch[0].id).unwrap();
        let token = ctx.cancellation_token.clone();
        let cancel = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            token.cancel();
        });
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            enrich_until_cancelled(
                &ctx.cancellation_token,
                store.as_ref(),
                &batch[1..],
                std::future::pending::<()>(),
            ),
        )
        .await
        .unwrap();
        cancel.await.unwrap();
        assert!(matches!(result, Err(JobError::Cancelled)));
        assert_eq!(
            store
                .get_enrichment_queue_item("track", &batch[0].entity_id)
                .unwrap()
                .unwrap()
                .status,
            "completed"
        );
        for item in &batch[1..] {
            assert_eq!(
                store
                    .get_enrichment_queue_item("track", &item.entity_id)
                    .unwrap()
                    .unwrap()
                    .status,
                "queued"
            );
        }
        assert_eq!(store.claim_enrichment_queue_batch(3).unwrap().len(), 2);
    }

    #[tokio::test]
    async fn completed_enrichment_keeps_its_result() {
        let temp = tempfile::TempDir::new().unwrap();
        let (ctx, _, store) = test_job_context(&temp);
        assert_eq!(
            enrich_until_cancelled(&ctx.cancellation_token, store.as_ref(), &[], async { 42 })
                .await
                .unwrap(),
            42
        );
    }

    #[test]
    fn metadata_enrichment_manual_only_disables_automatic_schedule() {
        let settings = MetadataEnrichmentJobSettings {
            manual_only: true,
            ..Default::default()
        };
        let job = MetadataEnrichmentJob::from_settings(&settings, Default::default());
        assert!(matches!(job.schedule(), JobSchedule::Manual));
        assert!(matches!(
            MetadataEnrichmentJob::from_settings(&Default::default(), Default::default())
                .schedule(),
            JobSchedule::Interval(_)
        ));
    }

    #[test]
    fn execution_policy_isolates_remote_metadata_enrichment() {
        let job = MetadataEnrichmentJob::from_settings(
            &MetadataEnrichmentJobSettings::default(),
            AgentSettings::default(),
        );
        let policy = job.execution_policy();

        assert_eq!(policy.resource_class, JobResourceClass::IoBound);
        assert_eq!(policy.queue_timeout, Duration::from_secs(60));
        assert_eq!(policy.max_runtime, Some(Duration::from_secs(2 * 60 * 60)));
        let breaker = policy.circuit_breaker.unwrap();
        assert_eq!(breaker.failure_threshold, 3);
        assert_eq!(breaker.cooldown, Duration::from_secs(60 * 60));
    }

    fn track_context(
        track_id: &str,
        play_count: u64,
        album_id: Option<&str>,
        artist_ids: &[&str],
    ) -> ListenedTrackContext {
        ListenedTrackContext {
            track_id: track_id.to_string(),
            play_count,
            album_id: album_id.map(str::to_string),
            artist_ids: artist_ids.iter().map(|id| id.to_string()).collect(),
        }
    }

    #[test]
    fn listening_backfill_candidates_aggregate_and_sort_all_types() {
        let tracks = vec![
            track_context("t1", 3, Some("album1"), &["artist1", "artist2"]),
            track_context("t2", 7, Some("album1"), &["artist1"]),
            track_context("t3", 5, Some("album2"), &["artist2", "artist2"]),
        ];

        let candidates = listening_backfill_candidates(&tracks, &[]);

        assert_eq!(
            candidates,
            vec![
                ListeningBackfillCandidate {
                    entity_type: "album".to_string(),
                    entity_id: "album1".to_string(),
                    priority: 10,
                },
                ListeningBackfillCandidate {
                    entity_type: "artist".to_string(),
                    entity_id: "artist1".to_string(),
                    priority: 10,
                },
                ListeningBackfillCandidate {
                    entity_type: "artist".to_string(),
                    entity_id: "artist2".to_string(),
                    priority: 8,
                },
                ListeningBackfillCandidate {
                    entity_type: "track".to_string(),
                    entity_id: "t2".to_string(),
                    priority: 7,
                },
                ListeningBackfillCandidate {
                    entity_type: "album".to_string(),
                    entity_id: "album2".to_string(),
                    priority: 5,
                },
                ListeningBackfillCandidate {
                    entity_type: "track".to_string(),
                    entity_id: "t3".to_string(),
                    priority: 5,
                },
                ListeningBackfillCandidate {
                    entity_type: "track".to_string(),
                    entity_id: "t1".to_string(),
                    priority: 3,
                },
            ]
        );
    }

    #[test]
    fn listening_backfill_candidates_respect_entity_type_filter_and_clamp_priority() {
        let tracks = vec![track_context("t1", u64::MAX, Some("album1"), &["artist1"])];

        let candidates = listening_backfill_candidates(&tracks, &["artist".to_string()]);

        assert_eq!(
            candidates,
            vec![ListeningBackfillCandidate {
                entity_type: "artist".to_string(),
                entity_id: "artist1".to_string(),
                priority: i64::MAX,
            }]
        );
    }

    fn listening_event(
        user_id: usize,
        track_id: &str,
        started_at: u64,
    ) -> crate::user::ListeningEvent {
        crate::user::ListeningEvent {
            id: None,
            user_id,
            track_id: track_id.to_string(),
            session_id: Some(format!("session-{track_id}-{started_at}")),
            started_at,
            ended_at: Some(started_at + 180),
            duration_seconds: 180,
            track_duration_seconds: 180,
            completed: true,
            seek_count: 0,
            pause_count: 0,
            playback_context: None,
            client_type: None,
            date: 20260524,
        }
    }

    fn test_job_context(
        temp_dir: &tempfile::TempDir,
    ) -> (
        JobContext,
        Arc<crate::user::SqliteUserStore>,
        Arc<crate::enrichment_store::SqliteEnrichmentStore>,
    ) {
        let registry = crate::backup::DbRegistry::new();
        let catalog_store: Arc<dyn crate::catalog_store::CatalogStore> =
            Arc::new(crate::catalog_store::NullCatalogStore);
        let user_store_impl = Arc::new(
            crate::user::SqliteUserStore::new(temp_dir.path().join("user.db"), &registry).unwrap(),
        );
        let user_store: Arc<dyn crate::user::FullUserStore> = user_store_impl.clone();
        let server_store: Arc<dyn crate::server_store::ServerStore> = Arc::new(
            crate::server_store::SqliteServerStore::new(
                temp_dir.path().join("server.db"),
                &registry,
            )
            .unwrap(),
        );
        let user_manager = Arc::new(crate::user::UserManager::new(user_store.clone()));
        let enrichment_store_impl = Arc::new(
            crate::enrichment_store::SqliteEnrichmentStore::new(
                temp_dir.path().join("enrichment.db"),
                &registry,
            )
            .unwrap(),
        );
        let enrichment_store: Arc<dyn EnrichmentStore> = enrichment_store_impl.clone();
        let ctx = JobContext::new(
            tokio_util::sync::CancellationToken::new(),
            catalog_store,
            user_store,
            server_store,
            user_manager,
        )
        .with_enrichment_store(enrichment_store);

        (ctx, user_store_impl, enrichment_store_impl)
    }

    #[test]
    fn empty_queue_seeds_listened_tracks_and_claims_batch() {
        use crate::user::{UserListeningStore, UserStore};

        let temp_dir = tempfile::TempDir::new().unwrap();
        let (ctx, user_store, enrichment_store) = test_job_context(&temp_dir);
        let user_id = user_store.create_user("listener").unwrap();
        user_store
            .record_listening_event(listening_event(user_id, "track1", 1_000))
            .unwrap();
        user_store
            .record_listening_event(listening_event(user_id, "track1", 2_000))
            .unwrap();
        user_store
            .record_listening_event(listening_event(user_id, "track2", 3_000))
            .unwrap();
        user_store
            .record_listening_event(listening_event(user_id, "track3", 4_000))
            .unwrap();

        let job = MetadataEnrichmentJob::from_settings(
            &MetadataEnrichmentJobSettings {
                manual_only: false,
                interval_hours: 6,
                batch_size: 2,
                retry_after_secs: 60,
                work_daily_enqueue_limit: 400,
            },
            AgentSettings {
                enabled: false,
                ..AgentSettings::default()
            },
        );

        job.execute_with_params(
            &ctx,
            Some(serde_json::json!({
                "entity_types": ["track"]
            })),
        )
        .unwrap();

        let items = ["track1", "track2", "track3"]
            .into_iter()
            .map(|track_id| {
                enrichment_store
                    .get_enrichment_queue_item("track", track_id)
                    .unwrap()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(items.iter().filter(|item| item.attempts == 1).count(), 2);
        assert_eq!(items.iter().filter(|item| item.attempts == 0).count(), 1);
        assert_eq!(
            items
                .iter()
                .filter(|item| item.reason.as_deref() == Some(LISTENING_BACKFILL_REASON))
                .count(),
            3
        );
        assert_eq!(
            enrichment_store
                .get_enrichment_queue_item("track", "track1")
                .unwrap()
                .unwrap()
                .priority,
            2
        );
    }

    #[test]
    fn runtime_budget_releases_unprocessed_claims_and_succeeds() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let (ctx, _user_store, enrichment_store) = test_job_context(&temp_dir);
        for track_id in ["track1", "track2"] {
            enrichment_store
                .enqueue_enrichment_if_missing_or_stale("track", track_id, "test", 0, 0)
                .unwrap();
        }
        let mut job = MetadataEnrichmentJob::from_settings(
            &MetadataEnrichmentJobSettings {
                manual_only: false,
                interval_hours: 6,
                batch_size: 10,
                retry_after_secs: 60,
                work_daily_enqueue_limit: 0,
            },
            AgentSettings {
                enabled: false,
                ..AgentSettings::default()
            },
        );
        job.soft_runtime = Duration::ZERO;

        job.execute_with_params(&ctx, Some(serde_json::json!({"entity_types": ["track"]})))
            .unwrap();

        for track_id in ["track1", "track2"] {
            let item = enrichment_store
                .get_enrichment_queue_item("track", track_id)
                .unwrap()
                .unwrap();
            assert_eq!(item.status, "queued");
            assert_eq!(item.normal_attempts, 0);
        }
    }

    #[test]
    fn empty_queue_with_no_listening_data_seeds_nothing() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let (ctx, _user_store, enrichment_store) = test_job_context(&temp_dir);
        let job = MetadataEnrichmentJob::from_settings(
            &MetadataEnrichmentJobSettings {
                manual_only: false,
                interval_hours: 6,
                batch_size: 2,
                retry_after_secs: 60,
                work_daily_enqueue_limit: 400,
            },
            AgentSettings {
                enabled: false,
                ..AgentSettings::default()
            },
        );

        job.execute_with_params(
            &ctx,
            Some(serde_json::json!({
                "entity_types": ["track"]
            })),
        )
        .unwrap();

        assert!(enrichment_store
            .claim_enrichment_queue_batch(10)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn extract_json_object_handles_fences_and_nested_strings() {
        let content = "```json\n{\"summary\":\"brace } in string\",\"nested\":{\"ok\":true}}\n```";
        assert_eq!(
            extract_json_object(content).unwrap(),
            "{\"summary\":\"brace } in string\",\"nested\":{\"ok\":true}}"
        );
    }

    #[test]
    fn normalizes_confidence_and_empty_strings() {
        let output = RawMetadataOutput {
            summary: Some("  ".to_string()),
            confidence: Some(2.0),
            tags: vec![TagOutput {
                tag_type: Some(" genre ".to_string()),
                tag: Some("  Jazz ".to_string()),
                confidence: Some(-0.5),
                source: Some("llm".to_string()),
            }],
            ..RawMetadataOutput::default()
        }
        .normalized("artist", "a1");

        assert_eq!(output.summary, None);
        assert_eq!(output.confidence, Some(1.0));
        assert_eq!(output.tags.len(), 1);
        assert_eq!(output.tags[0].tag_type, "genre");
        assert_eq!(output.tags[0].tag, "Jazz");
        assert_eq!(output.tags[0].confidence, Some(0.0));
    }

    #[test]
    fn artist_profile_merge_preserves_wikidata_facts_and_uses_llm_fillers() {
        let wikidata = ArtistEnrichmentV1 {
            artist_id: "artist1".to_string(),
            kind: Some("person".to_string()),
            birth_date: Some("1945-03-23".to_string()),
            death_date: None,
            foundation_date: None,
            dissolution_date: None,
            origin_place: Some("Ionia".to_string()),
            origin_country: Some("Italy".to_string()),
            primary_language: None,
            is_person: Some(true),
            is_group: Some(false),
            is_composer: None,
            is_performer: None,
            is_conductor: None,
            is_producer: None,
            confidence: Some(1.0),
            summary: Some("Wikidata description".to_string()),
            bio: None,
            enriched_at: 10,
            last_verified_at: Some(10),
            source_status: Some(WIKIDATA_SOURCE_STATUS.to_string()),
        };
        let output = MetadataOutput {
            kind: Some("group".to_string()),
            birth_date: Some("1900".to_string()),
            origin_place: Some("Wrong place".to_string()),
            primary_language: Some("it".to_string()),
            is_person: Some(false),
            is_group: Some(true),
            is_composer: Some(true),
            is_performer: Some(true),
            confidence: Some(0.6),
            summary: Some("LLM summary".to_string()),
            bio: Some("LLM bio".to_string()),
            ..MetadataOutput::default()
        };

        let merged = artist_profile_from_output("artist1", &output, Some(&wikidata), 20);

        assert_eq!(merged.kind.as_deref(), Some("person"));
        assert_eq!(merged.birth_date.as_deref(), Some("1945-03-23"));
        assert_eq!(merged.origin_place.as_deref(), Some("Ionia"));
        assert_eq!(merged.origin_country.as_deref(), Some("Italy"));
        assert_eq!(merged.primary_language.as_deref(), Some("it"));
        assert_eq!(merged.is_person, Some(true));
        assert_eq!(merged.is_group, Some(false));
        assert_eq!(merged.is_composer, Some(true));
        assert_eq!(merged.summary.as_deref(), Some("LLM summary"));
        assert_eq!(merged.bio.as_deref(), Some("LLM bio"));
        assert_eq!(merged.confidence, Some(1.0));
        assert_eq!(
            merged.source_status.as_deref(),
            Some("wikidata+llm_inferred_v2")
        );
    }

    #[test]
    fn relation_visibility_requires_high_confidence() {
        let relation = RelationOutput {
            relation_type: Some("cover_of".to_string()),
            target_entity_type: None,
            target_entity_id: None,
            external_target_name: Some("Original".to_string()),
            external_target_url: None,
            confidence: Some(0.79),
            evidence: None,
        }
        .into_model("track", "t1")
        .unwrap();
        assert!(!relation.visible);

        let relation = RelationOutput {
            relation_type: Some("cover_of".to_string()),
            target_entity_type: None,
            target_entity_id: None,
            external_target_name: Some("Original".to_string()),
            external_target_url: None,
            confidence: Some(0.8),
            evidence: None,
        }
        .into_model("track", "t1")
        .unwrap();
        assert!(relation.visible);
    }
}
