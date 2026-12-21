async fn home(
    Extract(session): Extract<Option<Session>>,
    State(state): State<ServerState>,
) -> impl IntoResponse {
    let stats = ServerStats {
        uptime: format_uptime(state.start_time.elapsed()),
        hash: state.hash.clone(),
        session_token: session.map(|s| s.token),
    };
    Json(stats)
}

async fn with_artist_enrichment(
    database: &DatabaseHandles,
    value: serde_json::Value,
    artist_id: String,
) -> serde_json::Value {
    let Some(handle) = &database.enrichment_read else {
        return value;
    };
    let fallback = value.clone();
    match handle
        .run(DbPriority::Interactive, move |store| {
            Ok(attach_artist_enrichment(
                attach_enrichment_status(value, "artist", &artist_id, Some(store)),
                &artist_id,
                Some(store),
            ))
        })
        .await
    {
        Ok(value) => value,
        Err(error) => {
            debug!(%error, "Failed to schedule artist enrichment read");
            fallback
        }
    }
}

async fn with_album_enrichment(
    database: &DatabaseHandles,
    value: serde_json::Value,
    album_id: String,
) -> serde_json::Value {
    let Some(handle) = &database.enrichment_read else {
        return value;
    };
    let fallback = value.clone();
    match handle
        .run(DbPriority::Interactive, move |store| {
            Ok(attach_album_enrichment(
                attach_enrichment_status(value, "album", &album_id, Some(store)),
                &album_id,
                Some(store),
            ))
        })
        .await
    {
        Ok(value) => value,
        Err(error) => {
            debug!(%error, "Failed to schedule album enrichment read");
            fallback
        }
    }
}

async fn with_track_enrichment(
    database: &DatabaseHandles,
    value: serde_json::Value,
    track_id: String,
) -> serde_json::Value {
    let Some(handle) = &database.enrichment_read else {
        return value;
    };
    let fallback = value.clone();
    match handle
        .run(DbPriority::Interactive, move |store| {
            Ok(attach_track_enrichment(
                attach_enrichment_status(value, "track", &track_id, Some(store)),
                &track_id,
                Some(store),
            ))
        })
        .await
    {
        Ok(value) => value,
        Err(error) => {
            debug!(%error, "Failed to schedule track enrichment read");
            fallback
        }
    }
}

async fn get_artist(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
) -> Response {
    debug!("get_artist: id={}", id);

    // Queue artist for organic search index expansion
    if let Some(indexer) = &organic_indexer {
        indexer.touch_artist(&id);
    }

    let id = id.clone();
    let id_for_status = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_resolved_artist_json(&id)
        })
        .await
    {
        Ok(Some(artist)) => Json(with_artist_enrichment(&database, artist, id_for_status).await)
            .into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Artist not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_album(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
) -> Response {
    // Queue album for organic search index expansion
    if let Some(indexer) = &organic_indexer {
        indexer.touch_album(&id);
    }

    let id = id.clone();
    let id_for_status = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_album_json(&id)
        })
        .await
    {
        Ok(Some(album)) => Json(with_album_enrichment(&database, album, id_for_status).await)
            .into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Album not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_resolved_album(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
) -> Response {
    // Queue album for organic search index expansion
    if let Some(indexer) = &organic_indexer {
        indexer.touch_album(&id);
    }

    let id = id.clone();
    let id_for_status = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_resolved_album_json(&id)
        })
        .await
    {
        Ok(Some(album)) => Json(with_album_enrichment(&database, album, id_for_status).await)
            .into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Album not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_artist_discography(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
    Query(query): Query<DiscographyQuery>,
) -> Response {
    // Queue artist for organic search index expansion (discography includes albums)
    if let Some(indexer) = &organic_indexer {
        indexer.touch_artist(&id);
    }

    let limit = query.limit.unwrap_or(50).min(100);
    let offset = query.offset.unwrap_or(0);
    let sort = match query.sort.as_deref() {
        Some("release_date") => DiscographySort::ReleaseDate,
        _ => DiscographySort::Popularity, // default
    };
    let appears_on = query.appears_on.unwrap_or(false);

    let id = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_discography(&id, limit, offset, sort, appears_on)
        })
        .await
    {
        Ok(Some(discography)) => Json(discography).into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Artist not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

// =========================================================================
// Genre handlers
// =========================================================================

async fn get_genres(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
) -> Response {
    match database
        .catalog_read
        .run(DbPriority::Interactive, |catalog_store| {
            catalog_store.get_genres_with_counts()
        })
        .await
    {
        Ok(genres) => Json(genres).into_response(),
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_genre_tracks(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(genre_name): Path<String>,
    Query(query): Query<GenreTracksQuery>,
) -> Response {
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_tracks_by_genre(&genre_name, limit, offset)
        })
        .await
    {
        Ok(result) => Json(result).into_response(),
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_genre_radio(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(genre_name): Path<String>,
    Query(query): Query<GenreRadioQuery>,
) -> Response {
    let count = query.count.unwrap_or(50).min(200);

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_random_tracks_by_genre(&genre_name, count)
        })
        .await
    {
        Ok(track_ids) => Json(track_ids).into_response(),
        Err(err) => ApiError::from(err).into_response(),
    }
}

/// `POST /v1/content/library/find`: structured search of the playable library
/// (`crate::search::library_find`).
async fn find_in_library(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(index): State<super::state::SharedLibraryIndex>,
    Json(request): Json<crate::search::library_find::FindRequest>,
) -> Response {
    let catalog = database.catalog_read.clone();
    let snapshot = match index
        .0
        .snapshot(|| async move {
            catalog
                .run(DbPriority::Interactive, |store| store.list_library_tracks())
                .await
                .map_err(|error| anyhow::anyhow!("{error}"))
        })
        .await
    {
        Ok(snapshot) => snapshot,
        Err(error) => return ApiError::internal("library index", error).into_response(),
    };
    // Matching walks the whole library: keep it off the async workers.
    match database
        .catalog_read
        .run(DbPriority::Interactive, move |_| Ok(snapshot.find(&request)))
        .await
    {
        Ok(Ok(found)) => Json(found).into_response(),
        Ok(Err(refused)) => {
            ApiError::bad_request("library_find_refused", refused.0).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct WorkQuery {
    #[serde(default)]
    query: String,
    limit: Option<usize>,
    #[serde(default)]
    offset: usize,
    scope: Option<String>,
}

async fn search_works(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Query(query): Query<WorkQuery>,
) -> Response {
    let Some(store) = &database.enrichment_read else {
        return Json(serde_json::json!([])).into_response();
    };
    if query.query.trim().is_empty() || query.query.len() > 500 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match store
        .run(DbPriority::Interactive, move |store| {
            store.search_works(&query.query, query.limit.unwrap_or(25).clamp(1, 100))?
                .into_iter().map(|work| {
                    let presentation = store.work_presentation(&work.id)?;
                    Ok((work, presentation))
                }).collect::<anyhow::Result<Vec<_>>>()
        })
        .await
    {
        Ok(works) => match database.catalog_read.run(DbPriority::Interactive, move |catalog| {
            works.into_iter().map(|(work, presentation)| {
                let creator_artist_ids = catalog.get_artist_ids_by_mbids(&presentation.creator_mbids)?;
                let mut value = serde_json::to_value(work)?;
                value["creator_artist_ids"] = serde_json::json!(creator_artist_ids);
                value["composition_year"] = serde_json::json!(presentation.composition_year);
                Ok(value)
            }).collect::<anyhow::Result<Vec<_>>>()
        }).await {
            Ok(works) => Json(works).into_response(),
            Err(err) => ApiError::from(err).into_response(),
        },
        Err(err) => ApiError::from(err).into_response(),
    }
}

async fn get_work(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
    Query(query): Query<WorkQuery>,
) -> Response {
    let scope = query.scope.unwrap_or_else(|| "all".into());
    if !matches!(scope.as_str(), "all" | "parts" | "related") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(store) = &database.enrichment_read else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let result = store
        .run(DbPriority::Interactive, move |store| {
            let Some(work) = store.get_work(&id)? else {
                return Ok(None);
            };
            let presentation = store.work_presentation(&id)?;
            let relations = store.work_relations(&id)?;
            let recordings = store.work_recordings(
                &id, &scope, query.limit.unwrap_or(50).clamp(1, 100), query.offset,
            )?;
            let next_offset = query.offset.saturating_add(recordings.len());
            let has_more = !store.work_recordings(&id, &scope, 1, next_offset)?.is_empty();
            Ok(Some((work, presentation, relations, recordings, next_offset, has_more)))
        })
        .await;
    match result {
        Ok(Some((work, presentation, relations, recordings, next_offset, has_more))) => {
            match database.catalog_read.run(DbPriority::Interactive, move |catalog| {
                let creator_artist_ids = catalog.get_artist_ids_by_mbids(&presentation.creator_mbids)?;
                let mut work = serde_json::to_value(work)?;
                work["creator_artist_ids"] = serde_json::json!(creator_artist_ids);
                work["composition_year"] = serde_json::json!(presentation.composition_year);
                let mut tracks = Vec::new();
                for recording in recordings {
                    if let Some(track) = catalog.get_resolved_track(&recording.track_id)? {
                        let mut value = serde_json::to_value(track)?;
                        value["recording_work"] = serde_json::json!({"id":recording.work_id,"title":recording.work_title});
                        value["relationship_scope"] = serde_json::json!(recording.scope);
                        tracks.push(value);
                    }
                }
                Ok(serde_json::json!({"work":work,"relations":relations,"tracks":tracks,"next_offset":next_offset,"has_more":has_more}))
            }).await {
                Ok(payload) => Json(payload).into_response(),
                Err(err) => ApiError::from(err).into_response(),
            }
        }
        Ok(None) => ApiError::not_found("catalog_item_not_found", "Work not found").into_response(),
        Err(err) => ApiError::from(err).into_response(),
    }
}

pub async fn get_track(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
) -> Response {
    // Queue track for organic search index expansion
    if let Some(indexer) = &organic_indexer {
        indexer.touch_track(&id);
    }

    let id = id.clone();
    let id_for_status = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_track_json(&id)
        })
        .await
    {
        Ok(Some(track)) => Json(with_track_enrichment(&database, track, id_for_status).await)
            .into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Track not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

pub async fn get_resolved_track(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Path(id): Path<String>,
) -> Response {
    // Queue track for organic search index expansion
    if let Some(indexer) = &organic_indexer {
        indexer.touch_track(&id);
    }

    let id = id.clone();
    let id_for_status = id.clone();

    match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.get_resolved_track_json(&id)
        })
        .await
    {
        Ok(Some(track)) => Json(with_track_enrichment(&database, track, id_for_status).await)
            .into_response(),
        Ok(None) => {
            ApiError::not_found("catalog_item_not_found", "Track not found").into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

/// Batch fetch multiple artists, albums, and tracks in a single request.
/// Returns per-item results with `{"ok": ...}` or `{"error": "..."}` wrapper.
async fn post_batch_content(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    State(organic_indexer): State<super::state::OptionalOrganicIndexer>,
    Json(request): Json<BatchContentRequest>,
) -> Response {
    let total_items = request.artists.len() + request.albums.len() + request.tracks.len();
    debug!(
        "post_batch_content: {} artists, {} albums, {} tracks ({} total)",
        request.artists.len(),
        request.albums.len(),
        request.tracks.len(),
        total_items
    );

    if total_items > BATCH_MAX_ITEMS {
        return (
            StatusCode::BAD_REQUEST,
            format!(
                "Batch request exceeds maximum of {} items (requested {})",
                BATCH_MAX_ITEMS, total_items
            ),
        )
            .into_response();
    }

    for item in &request.artists {
        if let Some(indexer) = &organic_indexer {
            indexer.touch_artist(&item.id);
        }
    }
    for item in &request.albums {
        if let Some(indexer) = &organic_indexer {
            indexer.touch_album(&item.id);
        }
    }
    for item in &request.tracks {
        if let Some(indexer) = &organic_indexer {
            indexer.touch_track(&item.id);
        }
    }

    let response = match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            Ok(build_batch_content(catalog_store, request))
        })
        .await
    {
        Ok(response) => response,
        Err(err) => return ApiError::from(err).into_response(),
    };

    let Some(enrichment) = &database.enrichment_read else {
        return Json(response).into_response();
    };
    let fallback = response.clone();
    match enrichment
        .run(DbPriority::Interactive, move |store| {
            Ok(enrich_batch_content(response, store))
        })
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err(error) => {
            debug!(%error, "Failed to schedule batch enrichment read");
            Json(fallback).into_response()
        }
    }
}

fn build_batch_content(
    catalog_store: &dyn CatalogStore,
    request: BatchContentRequest,
) -> BatchContentResponse {
    let mut response = BatchContentResponse {
        artists: std::collections::HashMap::with_capacity(request.artists.len()),
        albums: std::collections::HashMap::with_capacity(request.albums.len()),
        tracks: std::collections::HashMap::with_capacity(request.tracks.len()),
    };

    for item in request.artists {

        let result = if item.resolved {
            catalog_store.get_resolved_artist_json(&item.id)
        } else {
            catalog_store.get_artist_json(&item.id)
        };

        let batch_result = match result {
            Ok(Some(data)) => BatchItemResult::Ok { ok: data },
            Ok(None) => BatchItemResult::Error {
                error: "not_found".to_string(),
            },
            Err(e) => {
                error!("Batch fetch artist {}: {}", item.id, e);
                BatchItemResult::Error {
                    error: "internal_error".to_string(),
                }
            }
        };
        response.artists.insert(item.id, batch_result);
    }

    for item in request.albums {
        let result = if item.resolved {
            catalog_store.get_resolved_album_json(&item.id)
        } else {
            catalog_store.get_album_json(&item.id)
        };

        let batch_result = match result {
            Ok(Some(data)) => BatchItemResult::Ok { ok: data },
            Ok(None) => BatchItemResult::Error {
                error: "not_found".to_string(),
            },
            Err(e) => {
                error!("Batch fetch album {}: {}", item.id, e);
                BatchItemResult::Error {
                    error: "internal_error".to_string(),
                }
            }
        };
        response.albums.insert(item.id, batch_result);
    }

    for item in request.tracks {
        let result = if item.resolved {
            catalog_store.get_resolved_track_json(&item.id)
        } else {
            catalog_store.get_track_json(&item.id)
        };

        let batch_result = match result {
            Ok(Some(data)) => BatchItemResult::Ok { ok: data },
            Ok(None) => BatchItemResult::Error {
                error: "not_found".to_string(),
            },
            Err(e) => {
                error!("Batch fetch track {}: {}", item.id, e);
                BatchItemResult::Error {
                    error: "internal_error".to_string(),
                }
            }
        };
        response.tracks.insert(item.id, batch_result);
    }

    response
}

fn enrich_batch_content(
    mut response: BatchContentResponse,
    store: &dyn EnrichmentStore,
) -> BatchContentResponse {
    for (id, item) in &mut response.artists {
        if let BatchItemResult::Ok { ok } = item {
            *ok = attach_artist_enrichment(
                attach_enrichment_status(std::mem::take(ok), "artist", id, Some(store)),
                id,
                Some(store),
            );
        }
    }
    for (id, item) in &mut response.albums {
        if let BatchItemResult::Ok { ok } = item {
            *ok = attach_album_enrichment(
                attach_enrichment_status(std::mem::take(ok), "album", id, Some(store)),
                id,
                Some(store),
            );
        }
    }
    for (id, item) in &mut response.tracks {
        if let BatchItemResult::Ok { ok } = item {
            *ok = attach_track_enrichment(
                attach_enrichment_status(std::mem::take(ok), "track", id, Some(store)),
                id,
                Some(store),
            );
        }
    }
    response
}

async fn get_image(
    State(media): State<GuardedMediaManager>,
    Path(id): Path<String>,
) -> Response {
    match media.read_image(&id).await {
        Ok(image) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, image.content_type)
            .body(image.bytes.into())
            .expect("image response headers are valid"),
        Err(crate::media::MediaReadError::Database(error)) => ApiError::from(error).into_response(),
        Err(crate::media::MediaReadError::Filesystem(error)) => ApiError::from(error).into_response(),
        Err(crate::media::MediaReadError::NotFound | crate::media::MediaReadError::InvalidLocalImage) => {
            StatusCode::NOT_FOUND.into_response()
        }
        Err(crate::media::MediaReadError::Storage(_)) => {
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(crate::media::MediaReadError::Upstream) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

// =============================================================================
// Catalog Editing Handlers
// =============================================================================

#[derive(Debug, Deserialize)]
struct CreateArtistRequest {
    id: String,
    name: String,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    followers_total: i64,
    #[serde(default = "default_popularity")]
    popularity: i32,
}

#[derive(Debug, Deserialize)]
struct UpdateArtistMetadataRequest {
    name: String,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    followers_total: i64,
    #[serde(default = "default_popularity")]
    popularity: i32,
}

fn default_popularity() -> i32 {
    50
}

#[derive(Debug, Deserialize)]
struct CreateAlbumRequest {
    id: String,
    name: String,
    #[serde(default)]
    album_type: String,
    #[serde(default)]
    artist_ids: Vec<String>,
    label: Option<String>,
    release_date: Option<String>,
    release_date_precision: Option<String>,
    external_id_upc: Option<String>,
    #[serde(default = "default_popularity")]
    popularity: i32,
}

#[derive(Debug, Deserialize)]
struct UpdateAlbumMetadataRequest {
    name: String,
    #[serde(default)]
    album_type: String,
    artist_ids: Option<Vec<String>>,
    label: Option<String>,
    release_date: Option<String>,
    release_date_precision: Option<String>,
    external_id_upc: Option<String>,
    #[serde(default = "default_popularity")]
    popularity: i32,
}

#[derive(Debug, Deserialize)]
struct CreateTrackRequest {
    id: String,
    name: String,
    album_id: String,
    #[serde(default)]
    artist_ids: Vec<String>,
    #[serde(default = "default_disc")]
    disc_number: i32,
    #[serde(default = "default_track")]
    track_number: i32,
    #[serde(default)]
    duration_ms: i64,
    #[serde(default)]
    explicit: bool,
    #[serde(default = "default_popularity")]
    popularity: i32,
    language: Option<String>,
    external_id_isrc: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateTrackMetadataRequest {
    name: String,
    album_id: String,
    artist_ids: Option<Vec<String>>,
    #[serde(default = "default_disc")]
    disc_number: i32,
    #[serde(default = "default_track")]
    track_number: i32,
    #[serde(default)]
    duration_ms: i64,
    #[serde(default)]
    explicit: bool,
    #[serde(default = "default_popularity")]
    popularity: i32,
    language: Option<String>,
    external_id_isrc: Option<String>,
}

fn default_disc() -> i32 {
    1
}

fn default_track() -> i32 {
    1
}

async fn create_artist(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Json(data): Json<CreateArtistRequest>,
) -> Response {
    use crate::catalog_store::{validate_artist, Artist};

    let artist = Artist {
        id: data.id,
        name: data.name,
        genres: data.genres,
        followers_total: data.followers_total,
        popularity: data.popularity,
        available: false, // Will be updated when tracks are added
    };

    if let Err(e) = validate_artist(&artist) {
        return ApiError::bad_request("invalid_artist", e.to_string()).into_response();
    }

    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.create_artist(&artist)
        })
        .await
    {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn update_artist(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
    Json(data): Json<UpdateArtistMetadataRequest>,
) -> Response {
    use crate::catalog_store::{validate_artist, Artist};

    let artist = Artist {
        id,
        name: data.name,
        genres: data.genres,
        followers_total: data.followers_total,
        popularity: data.popularity,
        available: false, // Preserved by update logic
    };

    if let Err(e) = validate_artist(&artist) {
        return ApiError::bad_request("invalid_artist", e.to_string()).into_response();
    }

    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.update_artist(&artist)
        })
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn delete_artist(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
) -> Response {
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.delete_artist(&id)
        })
        .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => {
            ApiError::not_found("catalog_item_not_found", "Artist not found").into_response()
        }
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::internal("Failed to delete artist", error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn create_album(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Json(data): Json<CreateAlbumRequest>,
) -> Response {
    use crate::catalog_store::{validate_album, Album, AlbumAvailability, AlbumType};

    let album = Album {
        id: data.id,
        name: data.name,
        album_type: AlbumType::from_db_str(&data.album_type),
        label: data.label,
        release_date: data.release_date,
        release_date_precision: data.release_date_precision,
        external_id_upc: data.external_id_upc,
        popularity: data.popularity,
        album_availability: AlbumAvailability::Missing,
    };

    if let Err(e) = validate_album(&album) {
        return ApiError::bad_request("invalid_album", e.to_string()).into_response();
    }

    let artist_ids = data.artist_ids;
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.create_album(&album, &artist_ids)
        })
        .await
    {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn update_album(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
    Json(data): Json<UpdateAlbumMetadataRequest>,
) -> Response {
    use crate::catalog_store::{validate_album_metadata, AlbumMetadataUpdate, AlbumType};

    let metadata = AlbumMetadataUpdate {
        name: data.name,
        album_type: AlbumType::from_db_str(&data.album_type),
        label: data.label,
        release_date: data.release_date,
        release_date_precision: data.release_date_precision,
        external_id_upc: data.external_id_upc,
        popularity: data.popularity,
    };

    if let Err(e) = validate_album_metadata(&id, &metadata) {
        return ApiError::bad_request("invalid_album", e.to_string()).into_response();
    }

    let artist_ids = data.artist_ids;
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.update_album_metadata(&id, &metadata, artist_ids.as_deref())
        })
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn delete_album(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
) -> Response {
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.delete_album(&id)
        })
        .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => {
            ApiError::not_found("catalog_item_not_found", "Album not found").into_response()
        }
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::internal("Failed to delete album", error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn create_track(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Json(data): Json<CreateTrackRequest>,
) -> Response {
    use crate::catalog_store::{validate_track, Track, TrackAvailability};

    let track = Track {
        id: data.id,
        name: data.name,
        album_id: data.album_id,
        disc_number: data.disc_number,
        track_number: data.track_number,
        duration_ms: data.duration_ms,
        explicit: data.explicit,
        popularity: data.popularity,
        language: data.language,
        external_id_isrc: data.external_id_isrc,
        audio_uri: None,
        availability: TrackAvailability::default(),
    };

    if let Err(e) = validate_track(&track) {
        return ApiError::bad_request("invalid_track", e.to_string()).into_response();
    }

    let artist_ids = data.artist_ids;
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.create_track(&track, &artist_ids)
        })
        .await
    {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn update_track(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
    Json(data): Json<UpdateTrackMetadataRequest>,
) -> Response {
    use crate::catalog_store::{validate_track_metadata, TrackMetadataUpdate};

    let metadata = TrackMetadataUpdate {
        name: data.name,
        album_id: data.album_id,
        disc_number: data.disc_number,
        track_number: data.track_number,
        duration_ms: data.duration_ms,
        explicit: data.explicit,
        popularity: data.popularity,
        language: data.language,
        external_id_isrc: data.external_id_isrc,
    };

    if let Err(e) = validate_track_metadata(&id, &metadata) {
        return ApiError::bad_request("invalid_track", e.to_string()).into_response();
    }

    let artist_ids = data.artist_ids;
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.update_track_metadata(&id, &metadata, artist_ids.as_deref())
        })
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::catalog_mutation(error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn delete_track(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Path(id): Path<String>,
) -> Response {
    match database
        .catalog_write
        .run(DbPriority::Interactive, move |catalog_store| {
            catalog_store.delete_track(&id)
        })
        .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => {
            ApiError::not_found("catalog_item_not_found", "Track not found").into_response()
        }
        Err(crate::db_executor::DbRunError::Store(error)) => {
            ApiError::internal("Failed to delete track", error).into_response()
        }
        Err(error) => ApiError::from(error).into_response(),
    }
}

// Image CRUD not yet implemented
async fn create_image(
    Extract(_session): Extract<Session>,
    State(_catalog_store): State<GuardedCatalogStore>,
    Json(_data): Json<serde_json::Value>,
) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        "Image CRUD not yet implemented",
    )
        .into_response()
}

async fn update_image(
    Extract(_session): Extract<Session>,
    State(_catalog_store): State<GuardedCatalogStore>,
    Path(_id): Path<String>,
    Json(_data): Json<serde_json::Value>,
) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        "Image CRUD not yet implemented",
    )
        .into_response()
}

async fn delete_image(
    Extract(_session): Extract<Session>,
    State(_catalog_store): State<GuardedCatalogStore>,
    Path(_id): Path<String>,
) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        "Image CRUD not yet implemented",
    )
        .into_response()
}

// ============================================================================
// What's New Endpoint (user-facing changelog)
// ============================================================================

#[derive(Deserialize)]
struct WhatsNewQuery {
    #[serde(default = "default_whats_new_limit")]
    limit: usize,
}

fn default_whats_new_limit() -> usize {
    10
}

#[derive(Serialize)]
struct WhatsNewResponse {
    batches: Vec<WhatsNewBatchResponse>,
}

#[derive(Serialize)]
struct WhatsNewBatchResponse {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    closed_at: i64,
    summary: BatchSummary,
}

#[derive(Serialize, Default)]
struct BatchSummary {
    artists: EntitySummary,
    albums: EntitySummary,
    tracks: TrackSummary,
    images: EntitySummary,
}

#[derive(Serialize)]
struct EntityRef {
    id: String,
    name: String,
}

#[derive(Serialize, Default)]
struct EntitySummary {
    added: Vec<EntityRef>,
    updated_count: i32,
    deleted: Vec<EntityRef>,
}

#[derive(Serialize, Default)]
struct TrackSummary {
    added_count: i32,
    updated_count: i32,
    deleted_count: i32,
}

/// GET /v1/content/whatsnew - List recent catalog updates
async fn get_whats_new(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Query(query): Query<WhatsNewQuery>,
) -> Response {
    let limit = query.limit.min(50);

    let batches = match database
        .server
        .run(DbPriority::Interactive, move |server_store| {
            let batches = server_store.list_whatsnew_batches(limit)?;
            Ok(batches
                .into_iter()
                .filter_map(|batch| match server_store.get_whatsnew_batch_album_ids(&batch.id) {
                    Ok(album_ids) => Some((batch, album_ids)),
                    Err(error) => {
                        warn!(
                            "Failed to get album IDs for What's New batch {}: {}",
                            batch.id, error
                        );
                        None
                    }
                })
                .collect::<Vec<_>>())
        })
        .await
    {
        Ok(batches) => batches,
        Err(err) => return ApiError::from(err).into_response(),
    };

    let response_batches = match database
        .catalog_read
        .run(DbPriority::Interactive, move |catalog_store| {
            Ok(batches
                .into_iter()
                .map(|(batch, album_ids)| {
                    let albums = album_ids
                        .iter()
                        .filter_map(|id| {
                            catalog_store.get_album_json(id).ok().flatten().map(|json| {
                                let name = json
                                    .get("name")
                                    .and_then(|name| name.as_str())
                                    .unwrap_or("Unknown Album");
                                EntityRef {
                                    id: id.clone(),
                                    name: name.to_string(),
                                }
                            })
                        })
                        .collect();
                    WhatsNewBatchResponse {
                        id: batch.id,
                        name: None,
                        description: None,
                        closed_at: batch.closed_at,
                        summary: BatchSummary {
                            albums: EntitySummary {
                                added: albums,
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                    }
                })
                .collect())
        })
        .await
    {
        Ok(batches) => batches,
        Err(err) => return ApiError::from(err).into_response(),
    };

    Json(WhatsNewResponse {
        batches: response_batches,
    })
    .into_response()
}

/// Get popular albums and artists based on listening data from the last 365 days.
/// Uses a large window so that low-traffic instances still return meaningful results.
/// Results are cached for 24 hours in UserManager.
async fn get_popular_content(
    Extract(_session): Extract<Session>,
    State(catalog_store): State<GuardedCatalogStore>,
    State(database): State<DatabaseHandles>,
    Query(query): Query<PopularContentQuery>,
) -> Response {
    use std::time::SystemTime;

    // Use 365-day window - on busy instances the query limit caps results,
    // on quiet instances we get meaningful data from further back
    let now_secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let end_date = {
        let datetime =
            chrono::DateTime::from_timestamp(now_secs as i64, 0).unwrap_or_else(chrono::Utc::now);
        datetime
            .format("%Y%m%d")
            .to_string()
            .parse::<u32>()
            .unwrap_or(0)
    };

    let start_date = {
        let one_year_ago = now_secs - (365 * 24 * 60 * 60);
        let datetime = chrono::DateTime::from_timestamp(one_year_ago as i64, 0)
            .unwrap_or_else(chrono::Utc::now);
        datetime
            .format("%Y%m%d")
            .to_string()
            .parse::<u32>()
            .unwrap_or(0)
    };

    // Default and cap limits
    let albums_limit = query.albums_limit.unwrap_or(10).min(20);
    let artists_limit = query.artists_limit.unwrap_or(10).min(20);

    info!(
        "get_popular_content: date range {} - {}, limits albums={} artists={}",
        start_date, end_date, albums_limit, artists_limit
    );

    match database
        .user_manager
        .run(DbPriority::Interactive, move |user_manager| {
            user_manager.get_popular_content(
                catalog_store.as_ref(),
                start_date,
                end_date,
                albums_limit,
                artists_limit,
            )
        })
        .await
    {
        Ok(content) => {
            info!(
                "get_popular_content: returning {} albums, {} artists",
                content.albums.len(),
                content.artists.len()
            );
            Json(content).into_response()
        }
        Err(crate::db_executor::DbRunError::Store(err)) => {
            error!("Error getting popular content: {}", err);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(err) => ApiError::from(err).into_response(),
    }
}

/// Get the current weekly featured album discovery snapshot.
async fn get_featured_albums(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
    Query(query): Query<FeaturedAlbumsQuery>,
) -> Response {
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let state = database
        .server
        .run(DbPriority::Interactive, |server_store| {
            server_store.get_state(FeaturedAlbumsJob::state_key())
        })
        .await;
    let snapshot = match state {
        Ok(Some(raw)) => match serde_json::from_str::<FeaturedAlbumsSnapshot>(&raw) {
            Ok(mut snapshot) => {
                snapshot.albums.truncate(limit);
                if !snapshot.albums.is_empty() {
                    snapshot.hero_index %= snapshot.albums.len();
                }
                snapshot
            }
            Err(err) => {
                warn!("Invalid featured albums snapshot: {}", err);
                FeaturedAlbumsSnapshot {
                    week_key: FeaturedAlbumsJob::current_week_key(),
                    generated_at: 0,
                    hero_index: 0,
                    albums: Vec::new(),
                }
            }
        },
        Ok(None) => FeaturedAlbumsSnapshot {
            week_key: FeaturedAlbumsJob::current_week_key(),
            generated_at: 0,
            hero_index: 0,
            albums: Vec::new(),
        },
        Err(crate::db_executor::DbRunError::Store(err)) => {
            error!("Failed to read featured albums snapshot: {}", err);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Err(err) => return ApiError::from(err).into_response(),
    };

    let mut response = Json(snapshot).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, max-age=0"),
    );
    response
}

/// Get latest persisted catalog availability statistics snapshot.
async fn get_catalog_stats_snapshot(
    Extract(_session): Extract<Session>,
    State(database): State<DatabaseHandles>,
) -> Response {
    let key = CatalogAvailabilityStatsJob::snapshot_state_key();
    let state = database
        .server
        .run(DbPriority::Interactive, move |server_store| {
            server_store.get_state(key)
        })
        .await;
    let Some(raw) = (match state {
        Ok(v) => v,
        Err(crate::db_executor::DbRunError::Store(err)) => {
            error!(
                "Failed to read catalog stats snapshot from server store: {}",
                err
            );
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Err(err) => return ApiError::from(err).into_response(),
    }) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "catalog availability stats not available yet"
            })),
        )
            .into_response();
    };

    match serde_json::from_str::<CatalogAvailabilityStatsSnapshot>(&raw) {
        Ok(snapshot) => Json(snapshot).into_response(),
        Err(err) => {
            error!("Failed to deserialize catalog stats snapshot: {}", err);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
