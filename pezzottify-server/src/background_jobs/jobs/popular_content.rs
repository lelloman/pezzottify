//! Popular content pre-computation job.
//!
//! This job periodically computes popular albums and artists based on
//! listening data and caches the results in UserManager for fast retrieval.
//!
//! ## Local popularity for search
//!
//! Every item our users played or viewed gets a score from 0 to 1, from:
//! 1. **Listening** (75% weight): finished plays over the last year, each
//!    play's weight halving every 90 days;
//! 2. **Impressions** (25% weight): artist, album and track page views.
//!
//! Each source is scaled against the highest value of the same item type, so
//! tracks are not dwarfed by artists (whose plays sum over all their tracks).
//! When an item has no value for a source, its weight goes to the other.
//! Spotify popularity is not part of it: the search index carries it already.
//! Each run replaces all scores, so items nobody plays any more drop out.

use crate::background_jobs::{
    context::JobContext,
    job::{
        BackgroundJob, HookEvent, JobError, JobExecutionPolicy, JobResourceClass, JobSchedule,
        ShutdownBehavior,
    },
    JobAuditLogger,
};
use crate::config::PopularContentJobSettings;
use crate::db_executor::DbPriority;
use crate::search::HashedItemType;
use crate::user::user_models::{PopularAlbum, PopularArtist, PopularContent};
use std::collections::HashMap;
use std::time::Duration;
use tracing::{debug, info};

/// Weights for local search popularity.
const LISTENING_WEIGHT: f64 = 0.75;
const IMPRESSION_WEIGHT: f64 = 0.25;
/// Plays older than this do not count towards search popularity.
const SEARCH_LISTENING_LOOKBACK_DAYS: i64 = 365;
/// A play's weight halves every this many days.
const SEARCH_LISTENING_HALF_LIFE_DAYS: f64 = 90.0;

/// Background job that pre-computes popular content.
///
/// This job runs on startup and then periodically to ensure popular
/// content data is fresh. It aggregates listening statistics to find
/// the most popular albums and artists, and computes composite
/// popularity scores for search ranking.
pub struct PopularContentJob {
    /// Interval in hours between runs
    interval_hours: u64,
    /// Number of top albums to compute
    albums_limit: usize,
    /// Number of top artists to compute
    artists_limit: usize,
    /// Number of days of listening data to consider
    lookback_days: u32,
    /// Number of days of impression data to consider (default: 365)
    impression_lookback_days: u32,
    /// Number of days to retain impression data before pruning (default: 365)
    impression_retention_days: u32,
}

impl PopularContentJob {
    /// Create a new PopularContentJob with default settings.
    pub fn new() -> Self {
        Self::from_settings(&PopularContentJobSettings::default())
    }

    /// Create a new PopularContentJob from settings.
    pub fn from_settings(settings: &PopularContentJobSettings) -> Self {
        Self {
            interval_hours: settings.interval_hours,
            albums_limit: settings.albums_limit,
            artists_limit: settings.artists_limit,
            lookback_days: settings.lookback_days,
            impression_lookback_days: settings.impression_lookback_days,
            impression_retention_days: settings.impression_retention_days,
        }
    }

    /// Create a new PopularContentJob with custom settings (deprecated: use from_settings).
    #[deprecated(note = "Use from_settings instead for better configurability")]
    pub fn with_config(albums_limit: usize, artists_limit: usize, lookback_days: u32) -> Self {
        Self {
            interval_hours: 6,
            albums_limit,
            artists_limit,
            lookback_days,
            impression_lookback_days: 365,
            impression_retention_days: 365,
        }
    }

    /// Compute the date range for the listening lookback period.
    fn compute_date_range(&self) -> (u32, u32) {
        use chrono::{Duration as ChronoDuration, Local};

        let end = Local::now();
        let start = end - ChronoDuration::days(self.lookback_days as i64);

        let start_date = start.format("%Y%m%d").to_string().parse().unwrap_or(0);
        let end_date = end.format("%Y%m%d").to_string().parse().unwrap_or(0);

        (start_date, end_date)
    }

    /// Compute the impression min date for aggregation.
    fn compute_impression_min_date(&self) -> i64 {
        use chrono::{Duration as ChronoDuration, Local};
        let end = Local::now();
        let start = end - ChronoDuration::days(self.impression_lookback_days as i64);
        start.format("%Y%m%d").to_string().parse().unwrap_or(0)
    }

    /// Compute the impression prune date.
    fn compute_impression_prune_date(&self) -> i64 {
        use chrono::{Duration as ChronoDuration, Local};
        let end = Local::now();
        let cutoff = end - ChronoDuration::days(self.impression_retention_days as i64);
        cutoff.format("%Y%m%d").to_string().parse().unwrap_or(0)
    }

    /// Weight of a play on `date` (YYYYMMDD), seen from `today`.
    fn play_weight(date: u32, today: chrono::NaiveDate) -> f64 {
        let Some(played) = chrono::NaiveDate::parse_from_str(&date.to_string(), "%Y%m%d").ok()
        else {
            return 0.0;
        };
        let age_days = (today - played).num_days().max(0) as f64;
        0.5f64.powf(age_days / SEARCH_LISTENING_HALF_LIFE_DAYS)
    }

    /// Combine normalized listening and impression scores. A missing source's
    /// weight goes to the other one.
    fn compute_local_score(listening_score: Option<f64>, impression_score: Option<f64>) -> f64 {
        let w_listening = if listening_score.is_some() {
            LISTENING_WEIGHT
        } else {
            0.0
        };
        let w_impression = if impression_score.is_some() {
            IMPRESSION_WEIGHT
        } else {
            0.0
        };
        let total = w_listening + w_impression;
        if total == 0.0 {
            return 0.0;
        }
        (listening_score.unwrap_or(0.0) * w_listening
            + impression_score.unwrap_or(0.0) * w_impression)
            / total
    }

    /// Score every played or viewed item, each type on its own scale.
    ///
    /// `plays` holds decayed play totals per item; `impressions` raw view
    /// counts. Returns (id, type, plays + views rounded, score).
    fn local_popularity_items(
        plays: &HashMap<(String, HashedItemType), f64>,
        impressions: &HashMap<(String, HashedItemType), u64>,
    ) -> Vec<(String, HashedItemType, u64, f64)> {
        let mut max_plays: HashMap<HashedItemType, f64> = HashMap::new();
        for ((_, item_type), value) in plays {
            let max = max_plays.entry(*item_type).or_insert(0.0);
            *max = max.max(*value);
        }
        let mut max_impressions: HashMap<HashedItemType, u64> = HashMap::new();
        for ((_, item_type), value) in impressions {
            let max = max_impressions.entry(*item_type).or_insert(0);
            *max = (*max).max(*value);
        }
        let keys: std::collections::BTreeSet<(String, HashedItemType)> =
            plays.keys().chain(impressions.keys()).cloned().collect();
        keys.into_iter()
            .map(|key| {
                let item_type = key.1;
                let played = plays.get(&key).copied().unwrap_or(0.0);
                let viewed = impressions.get(&key).copied().unwrap_or(0);
                let listening = (played > 0.0).then(|| {
                    played
                        / max_plays
                            .get(&item_type)
                            .copied()
                            .unwrap_or(1.0)
                            .max(f64::EPSILON)
                });
                let impression = (viewed > 0).then(|| {
                    viewed as f64
                        / max_impressions.get(&item_type).copied().unwrap_or(1).max(1) as f64
                });
                let score = Self::compute_local_score(listening, impression);
                (key.0, item_type, played.round() as u64 + viewed, score)
            })
            .collect()
    }

    /// Recompute and replace the search popularity of every played or viewed
    /// item, then prune old impressions. Returns how many items were scored.
    fn update_search_popularity(&self, ctx: &JobContext) -> Result<usize, JobError> {
        use chrono::{Duration as ChronoDuration, Local};
        let Some(search_db) = &ctx.search_db else {
            return Ok(0);
        };
        let today = Local::now().date_naive();
        let start = today - ChronoDuration::days(SEARCH_LISTENING_LOOKBACK_DAYS);
        let start_date: u32 = start.format("%Y%m%d").to_string().parse().unwrap_or(0);
        let end_date: u32 = today.format("%Y%m%d").to_string().parse().unwrap_or(0);

        let daily = ctx
            .user_db
            .run_blocking(DbPriority::Background, move |store| {
                store.get_daily_track_play_counts(start_date, end_date)
            })
            .map_err(|e| {
                JobError::ExecutionFailed(format!("Failed to get daily play counts: {e}"))
            })?;
        let mut track_plays: HashMap<String, f64> = HashMap::new();
        for day in &daily {
            *track_plays.entry(day.track_id.clone()).or_insert(0.0) +=
                day.play_count as f64 * Self::play_weight(day.date, today);
        }

        if ctx.is_cancelled() {
            return Err(JobError::Cancelled);
        }

        // Credit each track's plays to its album and its artists.
        let track_ids: Vec<String> = track_plays.keys().cloned().collect();
        let owners = ctx
            .catalog_db
            .run_blocking(DbPriority::Background, move |store| {
                Ok(track_ids
                    .into_iter()
                    .map(|track_id| {
                        let album = store.get_track_album_id(&track_id);
                        let artists: Vec<String> = store
                            .get_resolved_track_json(&track_id)
                            .ok()
                            .flatten()
                            .and_then(|json| {
                                json.get("artists").and_then(|a| a.as_array()).cloned()
                            })
                            .unwrap_or_default()
                            .iter()
                            .filter_map(|artist| {
                                artist
                                    .get("artist")
                                    .and_then(|a| a.get("id"))
                                    .and_then(|id| id.as_str())
                                    .map(str::to_string)
                            })
                            .collect();
                        (track_id, album, artists)
                    })
                    .collect::<Vec<_>>())
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        let mut plays: HashMap<(String, HashedItemType), f64> = HashMap::new();
        for (track_id, album, artists) in owners {
            let value = track_plays.get(&track_id).copied().unwrap_or(0.0);
            if let Some(album) = album {
                *plays.entry((album, HashedItemType::Album)).or_insert(0.0) += value;
            }
            for artist in artists {
                *plays.entry((artist, HashedItemType::Artist)).or_insert(0.0) += value;
            }
            *plays
                .entry((track_id, HashedItemType::Track))
                .or_insert(0.0) += value;
        }

        let impression_min_date = self.compute_impression_min_date();
        let impressions = search_db
            .run_blocking(DbPriority::Background, move |search_vault| {
                Ok(search_vault.get_impression_totals(impression_min_date))
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;

        if ctx.is_cancelled() {
            return Err(JobError::Cancelled);
        }

        let items = Self::local_popularity_items(&plays, &impressions);
        let scored = items.len();
        let prune_date = self.compute_impression_prune_date();
        let pruned = search_db
            .run_blocking(DbPriority::Background, move |search_vault| {
                search_vault.replace_popularity(&items);
                Ok(search_vault.prune_impressions(prune_date))
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        info!(
            scored,
            pruned, "Replaced search popularity; pruned old impressions"
        );
        Ok(scored)
    }
}

impl Default for PopularContentJob {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundJob for PopularContentJob {
    fn id(&self) -> &'static str {
        "popular_content"
    }

    fn name(&self) -> &'static str {
        "Popular Content"
    }

    fn description(&self) -> &'static str {
        "Pre-compute popular albums and artists based on listening data"
    }

    fn schedule(&self) -> JobSchedule {
        // Run on startup and every configured interval
        JobSchedule::Combined {
            cron: None,
            interval: Some(Duration::from_secs(self.interval_hours * 60 * 60)),
            hooks: vec![HookEvent::OnStartup],
        }
    }

    fn execution_policy(&self) -> JobExecutionPolicy {
        JobExecutionPolicy::new(JobResourceClass::CpuBound)
            .with_queue_timeout(Duration::from_secs(30))
            .with_max_runtime(Duration::from_secs(30 * 60))
            .with_circuit_breaker(3, Duration::from_secs(30 * 60))
    }

    fn shutdown_behavior(&self) -> ShutdownBehavior {
        // This job can be cancelled - it's not critical
        ShutdownBehavior::Cancellable
    }

    fn execute(&self, ctx: &JobContext) -> Result<(), JobError> {
        let audit = JobAuditLogger::new(ctx.server_db.clone(), self.id());
        let (start_date, end_date) = self.compute_date_range();

        info!(
            "Computing popular content for date range {} to {}",
            start_date, end_date
        );

        // Check for cancellation
        if ctx.is_cancelled() {
            return Err(JobError::Cancelled);
        }

        audit.log_started(Some(serde_json::json!({
            "start_date": start_date,
            "end_date": end_date,
            "albums_limit": self.albums_limit,
            "artists_limit": self.artists_limit,
            "lookback_days": self.lookback_days,
        })));

        // Search popularity has its own, longer window, so it is updated
        // even when the home page lists below have no recent plays.
        let search_items_scored = match self.update_search_popularity(ctx) {
            Ok(scored) => scored,
            Err(JobError::Cancelled) => return Err(JobError::Cancelled),
            Err(error) => {
                audit.log_failed(&error.to_string(), None);
                return Err(error);
            }
        };

        // =====================================================================
        // Compute popular albums from top tracks
        // =====================================================================
        let track_limit = self.albums_limit * 5;
        let top_tracks = match ctx
            .user_db
            .run_blocking(DbPriority::Background, move |store| {
                store.get_top_tracks(start_date, end_date, track_limit)
            }) {
            Ok(tracks) => tracks,
            Err(e) => {
                let error_msg = format!("Failed to get top tracks: {}", e);
                audit.log_failed(&error_msg, None);
                return Err(JobError::ExecutionFailed(error_msg));
            }
        };

        debug!(
            "Found {} top tracks for album computation",
            top_tracks.len()
        );

        // Aggregate play counts by album
        let mut album_plays: HashMap<String, u64> = HashMap::new();
        let track_ids = top_tracks
            .iter()
            .map(|track| track.track_id.clone())
            .collect::<Vec<_>>();
        let album_ids = ctx
            .catalog_db
            .run_blocking(DbPriority::Background, move |store| {
                Ok(track_ids
                    .iter()
                    .map(|track_id| store.get_track_album_id(track_id))
                    .collect::<Vec<_>>())
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        for (track_stats, album_id) in top_tracks.iter().zip(album_ids) {
            if let Some(album_id) = album_id {
                *album_plays.entry(album_id).or_insert(0) += track_stats.play_count;
            }
        }

        // Sort and get top albums
        let mut album_list: Vec<_> = album_plays.into_iter().collect();
        album_list.sort_by_key(|item| std::cmp::Reverse(item.1));
        let top_album_ids: Vec<_> = album_list.into_iter().take(self.albums_limit).collect();

        // Check for cancellation
        if ctx.is_cancelled() {
            return Err(JobError::Cancelled);
        }

        // =====================================================================
        // Compute popular artists from ALL track play counts
        // This ensures artists with many medium-popularity tracks aren't
        // underrepresented compared to artists with one viral hit.
        // =====================================================================
        let all_track_counts = match ctx
            .user_db
            .run_blocking(DbPriority::Background, move |store| {
                store.get_all_track_play_counts(start_date, end_date)
            }) {
            Ok(counts) => counts,
            Err(e) => {
                let error_msg = format!("Failed to get all track play counts: {}", e);
                audit.log_failed(&error_msg, None);
                return Err(JobError::ExecutionFailed(error_msg));
            }
        };

        debug!(
            "Found {} unique tracks for artist computation",
            all_track_counts.len()
        );

        if all_track_counts.is_empty() {
            info!(
                "No listening data found for the date range, skipping popular content computation"
            );
            audit.log_completed(Some(serde_json::json!({
                "skipped": true,
                "reason": "no_listening_data",
                "albums_count": 0,
                "artists_count": 0,
            })));
            return Ok(());
        }

        // Aggregate play counts by artist from ALL tracks
        let mut artist_plays: HashMap<String, u64> = HashMap::new();
        let counted_track_ids = all_track_counts
            .iter()
            .map(|track| track.track_id.clone())
            .collect::<Vec<_>>();
        let resolved_tracks = ctx
            .catalog_db
            .run_blocking(DbPriority::Background, move |store| {
                Ok(counted_track_ids
                    .iter()
                    .map(|track_id| store.get_resolved_track_json(track_id).ok().flatten())
                    .collect::<Vec<_>>())
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        for (track_count, track_json) in all_track_counts.iter().zip(resolved_tracks) {
            if let Some(track_json) = track_json {
                if let Some(artists) = track_json.get("artists").and_then(|a| a.as_array()) {
                    for track_artist in artists {
                        if let Some(artist_id) = track_artist
                            .get("artist")
                            .and_then(|a| a.get("id"))
                            .and_then(|id| id.as_str())
                        {
                            *artist_plays.entry(artist_id.to_string()).or_insert(0) +=
                                track_count.play_count;
                        }
                    }
                }
            }
        }

        // Check for cancellation
        if ctx.is_cancelled() {
            return Err(JobError::Cancelled);
        }

        // Sort and get top artists
        let mut artist_list: Vec<_> = artist_plays.into_iter().collect();
        artist_list.sort_by_key(|item| std::cmp::Reverse(item.1));
        let top_artist_ids: Vec<_> = artist_list.into_iter().take(self.artists_limit).collect();

        // =====================================================================
        // Build PopularAlbum objects from resolved album JSON
        // =====================================================================
        let mut popular_albums = Vec::with_capacity(top_album_ids.len());
        let album_ids = top_album_ids
            .iter()
            .map(|(album_id, _)| album_id.clone())
            .collect::<Vec<_>>();
        let resolved_albums = ctx
            .catalog_db
            .run_blocking(DbPriority::Background, move |store| {
                Ok(album_ids
                    .iter()
                    .map(|album_id| store.get_resolved_album_json(album_id).ok().flatten())
                    .collect::<Vec<_>>())
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        for ((album_id, play_count), album_json) in top_album_ids.iter().zip(resolved_albums) {
            if ctx.is_cancelled() {
                return Err(JobError::Cancelled);
            }
            if let Some(album_json) = album_json {
                let name = album_json
                    .get("album")
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("Unknown Album")
                    .to_string();

                let artist_names: Vec<String> = album_json
                    .get("artists")
                    .and_then(|a| a.as_array())
                    .map(|artists| {
                        artists
                            .iter()
                            .filter_map(|artist| {
                                artist
                                    .get("name")
                                    .and_then(|n| n.as_str())
                                    .map(|s| s.to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                popular_albums.push(PopularAlbum {
                    id: album_id.clone(),
                    name,
                    artist_names,
                    play_count: *play_count,
                });
            }
        }

        // =====================================================================
        // Build PopularArtist objects from resolved artist JSON
        // =====================================================================
        let mut popular_artists = Vec::with_capacity(top_artist_ids.len());
        let artist_ids = top_artist_ids
            .iter()
            .map(|(artist_id, _)| artist_id.clone())
            .collect::<Vec<_>>();
        let resolved_artists = ctx
            .catalog_db
            .run_blocking(DbPriority::Background, move |store| {
                Ok(artist_ids
                    .iter()
                    .map(|artist_id| store.get_resolved_artist_json(artist_id).ok().flatten())
                    .collect::<Vec<_>>())
            })
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        for ((artist_id, play_count), artist_json) in top_artist_ids.iter().zip(resolved_artists) {
            if ctx.is_cancelled() {
                return Err(JobError::Cancelled);
            }
            if let Some(artist_json) = artist_json {
                let name = artist_json
                    .get("artist")
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("Unknown Artist")
                    .to_string();

                popular_artists.push(PopularArtist {
                    id: artist_id.clone(),
                    name,
                    play_count: *play_count,
                });
            }
        }

        // =====================================================================
        // Store the results in UserManager's cache
        // =====================================================================
        let content = PopularContent {
            albums: popular_albums.clone(),
            artists: popular_artists.clone(),
        };

        ctx.user_manager.set_popular_content_cache(content);

        info!(
            "Popular content computed and cached: {} albums, {} artists",
            popular_albums.len(),
            popular_artists.len()
        );

        audit.log_completed(Some(serde_json::json!({
            "albums_count": popular_albums.len(),
            "artists_count": popular_artists.len(),
            "tracks_analyzed": all_track_counts.len(),
            "search_items_scored": search_items_scored,
        })));

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_job_metadata() {
        let job = PopularContentJob::new();

        assert_eq!(job.id(), "popular_content");
        assert_eq!(job.name(), "Popular Content");
        assert!(!job.description().is_empty());
        assert_eq!(job.shutdown_behavior(), ShutdownBehavior::Cancellable);
    }

    #[test]
    fn test_job_schedule() {
        let job = PopularContentJob::new();

        match job.schedule() {
            JobSchedule::Combined {
                cron,
                interval,
                hooks,
            } => {
                assert!(cron.is_none());
                assert!(interval.is_some());
                assert_eq!(interval.unwrap(), Duration::from_secs(6 * 60 * 60));
                assert!(hooks.contains(&HookEvent::OnStartup));
            }
            _ => panic!("Expected Combined schedule"),
        }
    }

    #[test]
    fn execution_policy_serializes_popularity_computation() {
        let policy = PopularContentJob::new().execution_policy();

        assert_eq!(policy.resource_class, JobResourceClass::CpuBound);
        assert_eq!(policy.queue_timeout, Duration::from_secs(30));
        assert_eq!(policy.max_runtime, Some(Duration::from_secs(30 * 60)));
        let breaker = policy.circuit_breaker.unwrap();
        assert_eq!(breaker.failure_threshold, 3);
        assert_eq!(breaker.cooldown, Duration::from_secs(30 * 60));
    }

    #[test]
    fn test_default_config() {
        let job = PopularContentJob::default();

        assert_eq!(job.albums_limit, 20);
        assert_eq!(job.artists_limit, 20);
        assert_eq!(job.lookback_days, 30);
        assert_eq!(job.impression_lookback_days, 365);
        assert_eq!(job.impression_retention_days, 365);
    }

    #[test]
    fn test_custom_config() {
        let settings = crate::config::PopularContentJobSettings {
            interval_hours: 6,
            albums_limit: 10,
            artists_limit: 15,
            lookback_days: 7,
            impression_lookback_days: 365,
            impression_retention_days: 365,
        };
        let job = PopularContentJob::from_settings(&settings);

        assert_eq!(job.albums_limit, 10);
        assert_eq!(job.artists_limit, 15);
        assert_eq!(job.lookback_days, 7);
        // Impression days use defaults in with_config
        assert_eq!(job.impression_lookback_days, 365);
        assert_eq!(job.impression_retention_days, 365);
    }

    #[test]
    fn test_date_range_computation() {
        let settings = crate::config::PopularContentJobSettings {
            interval_hours: 6,
            albums_limit: 10,
            artists_limit: 10,
            lookback_days: 30,
            impression_lookback_days: 365,
            impression_retention_days: 365,
        };
        let job = PopularContentJob::from_settings(&settings);
        let (start, end) = job.compute_date_range();

        // Basic sanity check - end should be >= start
        assert!(end >= start);

        // Dates should be in YYYYMMDD format (8 digits)
        assert!((10000000..=99999999).contains(&start));
        assert!((10000000..=99999999).contains(&end));
    }

    #[test]
    fn local_score_redistributes_missing_sources() {
        let both = PopularContentJob::compute_local_score(Some(1.0), Some(1.0));
        assert!((both - 1.0).abs() < 1e-9);
        let half = PopularContentJob::compute_local_score(Some(0.5), Some(0.5));
        assert!((half - 0.5).abs() < 1e-9);
        let listening = PopularContentJob::compute_local_score(Some(0.4), None);
        assert!((listening - 0.4).abs() < 1e-9);
        let viewed = PopularContentJob::compute_local_score(None, Some(0.8));
        assert!((viewed - 0.8).abs() < 1e-9);
        assert_eq!(PopularContentJob::compute_local_score(None, None), 0.0);
    }

    #[test]
    fn play_weight_halves_every_ninety_days() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let weight = |date| PopularContentJob::play_weight(date, today);
        assert!((weight(20261206) - 1.0).abs() < 1e-9);
        assert!((weight(20260907) - 0.5).abs() < 1e-9);
        assert!((weight(20260609) - 0.25).abs() < 1e-9);
        assert_eq!(weight(20261207), 1.0, "future dates count fully");
        assert_eq!(weight(1), 0.0, "unparseable dates count nothing");
    }

    #[test]
    fn local_popularity_scales_each_type_separately() {
        let plays = HashMap::from([
            (("track_a".to_string(), HashedItemType::Track), 4.0),
            (("track_b".to_string(), HashedItemType::Track), 1.0),
            (("artist".to_string(), HashedItemType::Artist), 50.0),
        ]);
        let impressions = HashMap::from([
            (("album".to_string(), HashedItemType::Album), 3),
            (("track_b".to_string(), HashedItemType::Track), 10),
        ]);
        let items: HashMap<_, _> = PopularContentJob::local_popularity_items(&plays, &impressions)
            .into_iter()
            .map(|(id, item_type, count, score)| ((id, item_type), (count, score)))
            .collect();
        assert_eq!(items.len(), 4);
        let score = |id: &str, item_type| items[&(id.to_string(), item_type)].1;
        // The artist's 50 plays do not shrink the tracks' scale.
        assert!((score("track_a", HashedItemType::Track) - 1.0).abs() < 1e-9);
        assert!((score("artist", HashedItemType::Artist) - 1.0).abs() < 1e-9);
        // track_b: a quarter of the top track's plays, the most views.
        let expected_b = 0.75 * 0.25 + 0.25 * 1.0;
        assert!((score("track_b", HashedItemType::Track) - expected_b).abs() < 1e-9);
        // Viewed only.
        assert!((score("album", HashedItemType::Album) - 1.0).abs() < 1e-9);
        assert_eq!(items[&("track_b".to_string(), HashedItemType::Track)].0, 11);
    }
}
