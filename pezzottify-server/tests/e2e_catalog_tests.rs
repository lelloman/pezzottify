//! End-to-end tests for catalog endpoints
//!
//! Tests artists, albums, tracks, images, and discography endpoints.

mod common;

use common::{
    TestClient, TestServer, ALBUM_1_ID, ALBUM_1_TITLE, ALBUM_2_ID, ALBUM_2_TITLE, ARTIST_1_ID,
    ARTIST_1_NAME, ARTIST_2_ID, ARTIST_2_NAME, TRACK_1_ID, TRACK_1_TITLE, TRACK_2_ID, TRACK_3_ID,
    TRACK_4_ID, TRACK_5_ID,
};
use reqwest::StatusCode;

#[tokio::test]
async fn test_http_metrics_use_bounded_route_templates() {
    pezzottify_server::server::metrics::init_metrics();
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let probe = "cardinality-probe-secret";
    let _ = client
        .client
        .get(format!(
            "{}/v1/content/artist/{}?probe={}",
            server.base_url, ARTIST_1_ID, probe
        ))
        .send()
        .await
        .unwrap();
    let _ = client
        .client
        .get(format!(
            "{}/v1/content/artist/attacker-controlled-id?probe={}",
            server.base_url, probe
        ))
        .send()
        .await
        .unwrap();
    let _ = client
        .client
        .get(format!("{}/unmatched/{}", server.base_url, probe))
        .send()
        .await
        .unwrap();

    let paths: Vec<_> = pezzottify_server::server::metrics::REGISTRY
        .gather()
        .into_iter()
        .filter(|family| family.get_name() == "pezzottify_http_requests_total")
        .flat_map(|family| family.get_metric().to_vec())
        .flat_map(|metric| metric.get_label().to_vec())
        .filter(|label| label.get_name() == "path")
        .map(|label| label.get_value().to_owned())
        .collect();

    assert!(paths.iter().any(|path| path == "/v1/content/artist/{id}"));
    assert!(paths.iter().any(|path| path == "<unmatched>"));
    assert!(paths.iter().all(|path| !path.contains(probe)));
    assert!(paths.iter().all(|path| !path.contains(ARTIST_1_ID)));
    assert!(paths
        .iter()
        .all(|path| !path.contains("attacker-controlled-id")));
}

#[tokio::test]
async fn test_catalog_conflict_has_stable_error_contract() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated_admin(server.base_url.clone()).await;

    let response = client
        .client
        .post(format!("{}/v1/content/artist", server.base_url))
        .json(&serde_json::json!({
            "id": ARTIST_1_ID,
            "name": "Duplicate Artist"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let header_request_id = response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .to_owned();
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["code"], "catalog_item_exists");
    assert_eq!(body["request_id"], header_request_id);
}

#[tokio::test]
async fn test_catalog_missing_reference_is_a_bad_request() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated_admin(server.base_url.clone()).await;

    let response = client
        .client
        .post(format!("{}/v1/content/album", server.base_url))
        .json(&serde_json::json!({
            "id": "album-with-missing-artist",
            "name": "Invalid Album",
            "release_date": "2026",
            "release_date_precision": "year",
            "artist_ids": ["missing-artist"]
        }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(status, StatusCode::BAD_REQUEST, "response body: {body}");
    assert_eq!(body["code"], "invalid_catalog_reference");
    assert_eq!(
        body["message"],
        "Referenced Artist 'missing-artist' not found"
    );
    assert!(body["request_id"].as_str().is_some_and(|id| !id.is_empty()));
}

#[tokio::test]
async fn test_catalog_admin_crud_lifecycle_preserves_relations_and_metadata() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated_admin(server.base_url.clone()).await;
    let artist_id = "crud-contract-artist";
    let album_id = "crud-contract-album";
    let track_id = "crud-contract-track";

    let response = client
        .client
        .post(format!("{}/v1/content/artist", server.base_url))
        .json(&serde_json::json!({
            "id": artist_id,
            "name": "Contract Artist",
            "genres": ["ambient"],
            "followers_total": 10,
            "popularity": 20
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let response = client
        .client
        .put(format!("{}/v1/content/artist/{artist_id}", server.base_url))
        .json(&serde_json::json!({
            "name": "Updated Contract Artist",
            "genres": ["ambient", "electronic"],
            "followers_total": 11,
            "popularity": 21
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = client.get_artist(artist_id).await;
    assert_eq!(response.status(), StatusCode::OK);
    let artist: serde_json::Value = response.json().await.unwrap();
    assert_eq!(artist["artist"]["name"], "Updated Contract Artist");
    assert_eq!(
        artist["artist"]["genres"],
        serde_json::json!(["ambient", "electronic"])
    );

    let response = client
        .client
        .post(format!("{}/v1/content/album", server.base_url))
        .json(&serde_json::json!({
            "id": album_id,
            "name": "Contract Album",
            "album_type": "album",
            "artist_ids": [artist_id],
            "label": "Contract Label",
            "release_date": "2026",
            "release_date_precision": "year",
            "popularity": 30
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let response = client
        .client
        .put(format!("{}/v1/content/album/{album_id}", server.base_url))
        .json(&serde_json::json!({
            "name": "Updated Contract Album",
            "album_type": "single",
            "artist_ids": [artist_id],
            "label": "Updated Contract Label",
            "release_date": "2026-08-22",
            "release_date_precision": "day",
            "external_id_upc": "123456789012",
            "popularity": 31
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = client.get_album(album_id).await;
    assert_eq!(response.status(), StatusCode::OK);
    let album: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album["name"], "Updated Contract Album");
    assert_eq!(album["album_type"], "single");
    assert_eq!(album["label"], "Updated Contract Label");

    let response = client
        .client
        .post(format!("{}/v1/content/track", server.base_url))
        .json(&serde_json::json!({
            "id": track_id,
            "name": "Contract Track",
            "album_id": album_id,
            "artist_ids": [artist_id],
            "disc_number": 1,
            "track_number": 1,
            "duration_ms": 123000,
            "explicit": false,
            "popularity": 40,
            "language": "en"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let response = client
        .client
        .put(format!("{}/v1/content/track/{track_id}", server.base_url))
        .json(&serde_json::json!({
            "name": "Updated Contract Track",
            "album_id": album_id,
            "artist_ids": [artist_id],
            "disc_number": 2,
            "track_number": 3,
            "duration_ms": 124000,
            "explicit": true,
            "popularity": 41,
            "language": "it",
            "external_id_isrc": "ITABC2600001"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = client.get_track(track_id).await;
    assert_eq!(response.status(), StatusCode::OK);
    let track: serde_json::Value = response.json().await.unwrap();
    assert_eq!(track["name"], "Updated Contract Track");
    assert_eq!(track["album_id"], album_id);
    assert_eq!(track["disc_number"], 2);
    assert_eq!(track["track_number"], 3);
    assert_eq!(track["language"], "it");

    for path in [
        format!("track/{track_id}"),
        format!("album/{album_id}"),
        format!("artist/{artist_id}"),
    ] {
        let response = client
            .client
            .delete(format!("{}/v1/content/{path}", server.base_url))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT, "path={path}");
    }

    assert_eq!(
        client.get_track(track_id).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        client.get_album(album_id).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        client.get_artist(artist_id).await.status(),
        StatusCode::NOT_FOUND
    );
}

// =============================================================================
// Artist Tests
// =============================================================================

#[tokio::test]
async fn test_get_artist_returns_correct_data() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_artist(ARTIST_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);

    // Note: Response is ResolvedArtist with nested artist field
    let resolved: serde_json::Value = response.json().await.unwrap();
    assert_eq!(resolved["artist"]["id"], ARTIST_1_ID);
    assert_eq!(resolved["artist"]["name"], ARTIST_1_NAME);
}

#[tokio::test]
async fn test_get_nonexistent_artist_returns_404() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_artist("nonexistent-artist").await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_get_artist_discography() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_artist_discography(ARTIST_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);

    // Note: Response is ArtistDiscography with albums as full Album objects
    let discography: serde_json::Value = response.json().await.unwrap();
    let albums = discography["albums"].as_array().unwrap();
    let album_ids: Vec<String> = albums
        .iter()
        .map(|v| v["id"].as_str().unwrap().to_string())
        .collect();
    assert!(album_ids.contains(&ALBUM_1_ID.to_string()));
}

#[tokio::test]
async fn test_get_multiple_artists() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    // Get first artist
    let response = client.get_artist(ARTIST_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let artist1: serde_json::Value = response.json().await.unwrap();
    assert_eq!(artist1["artist"]["name"], ARTIST_1_NAME);

    // Get second artist
    let response = client.get_artist(ARTIST_2_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let artist2: serde_json::Value = response.json().await.unwrap();
    assert_eq!(artist2["artist"]["name"], ARTIST_2_NAME);
}

// =============================================================================
// Album Tests
// =============================================================================

#[tokio::test]
async fn test_get_album_returns_correct_data() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_album(ALBUM_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);

    // Note: New model returns Album directly (without artists/discs)
    let album: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album["id"], ALBUM_1_ID);
    assert_eq!(album["name"], ALBUM_1_TITLE);
    // Spotify schema uses lowercase album_type
    assert_eq!(album["album_type"], "album");
}

#[tokio::test]
async fn test_get_nonexistent_album_returns_404() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_album("nonexistent-album").await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_get_multiple_albums() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    // Get first album
    let response = client.get_album(ALBUM_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let album1: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album1["name"], ALBUM_1_TITLE);

    // Get second album
    let response = client.get_album(ALBUM_2_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let album2: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album2["name"], ALBUM_2_TITLE);
}

#[tokio::test]
async fn test_updating_album_metadata_preserves_availability() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated_admin(server.base_url.clone()).await;

    let response = client.get_album(ALBUM_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let album_before: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album_before["album_availability"], "complete");

    let response = client
        .client
        .put(format!(
            "{}/v1/content/album/{}",
            server.base_url, ALBUM_1_ID
        ))
        .json(&serde_json::json!({
            "name": "Updated Album Title",
            "album_type": "album",
            "artist_ids": [ARTIST_1_ID],
            "label": "Updated Label",
            "release_date": "2024",
            "release_date_precision": "year",
            "external_id_upc": "123456789012",
            "popularity": 75,
            "album_availability": "missing"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = client.get_album(ALBUM_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let album_after: serde_json::Value = response.json().await.unwrap();
    assert_eq!(album_after["name"], "Updated Album Title");
    assert_eq!(album_after["label"], "Updated Label");
    assert_eq!(album_after["album_availability"], "complete");
}

// =============================================================================
// Track Tests
// =============================================================================

#[tokio::test]
async fn test_get_track_returns_correct_data() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_track(TRACK_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "private, max-age=0");
    let vary = response
        .headers()
        .get_all("vary")
        .iter()
        .map(|v| v.to_str().unwrap())
        .collect::<Vec<_>>()
        .join(", ");
    assert!(vary.contains("Cookie"));
    assert!(vary.contains("Authorization"));

    let track: serde_json::Value = response.json().await.unwrap();
    assert_eq!(track["id"], TRACK_1_ID);
    assert_eq!(track["name"], TRACK_1_TITLE);
}

#[tokio::test]
async fn test_updating_all_track_metadata_preserves_playable_media() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated_admin(server.base_url.clone()).await;

    let response = client.get_track(TRACK_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let track_before: serde_json::Value = response.json().await.unwrap();
    assert_eq!(track_before["audio_uri"], "audio/test_track_001.ogg");
    assert_eq!(track_before["availability"], "available");

    let response = client
        .client
        .put(format!(
            "{}/v1/content/track/{}",
            server.base_url, TRACK_1_ID
        ))
        .json(&serde_json::json!({
            "name": "Updated Track Title",
            "album_id": ALBUM_2_ID,
            "artist_ids": [ARTIST_2_ID],
            "disc_number": 2,
            "track_number": 7,
            "duration_ms": 123456,
            "explicit": true,
            "popularity": 88,
            "language": "it",
            "external_id_isrc": "ITABC2612345",
            "audio_uri": null,
            "availability": "unavailable"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = client.get_track(TRACK_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    let track_after: serde_json::Value = response.json().await.unwrap();
    assert_eq!(track_after["name"], "Updated Track Title");
    assert_eq!(track_after["album_id"], ALBUM_2_ID);
    assert_eq!(track_after["disc_number"], 2);
    assert_eq!(track_after["track_number"], 7);
    assert_eq!(track_after["duration_ms"], 123456);
    assert_eq!(track_after["explicit"], true);
    assert_eq!(track_after["popularity"], 88);
    assert_eq!(track_after["language"], "it");
    assert_eq!(track_after["external_id_isrc"], "ITABC2612345");
    assert_eq!(track_after["audio_uri"], track_before["audio_uri"]);
    assert_eq!(track_after["availability"], track_before["availability"]);

    let response = client.stream_track(TRACK_1_ID).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.bytes().await.unwrap().is_empty());
}

#[tokio::test]
async fn test_get_resolved_track() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_resolved_track(TRACK_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);

    // ResolvedTrack has track, album, and artists (not tracks plural)
    let resolved: serde_json::Value = response.json().await.unwrap();
    assert!(resolved.get("track").is_some());
    assert!(resolved.get("album").is_some());
    assert!(resolved.get("artists").is_some());
    assert_eq!(resolved["track"]["id"], TRACK_1_ID);

    // Verify duration_ms is present and correct (test fixture sets 240000ms for TRACK_1)
    let duration = resolved["track"]["duration_ms"].as_i64();
    assert!(
        duration.is_some(),
        "duration_ms should be present in response"
    );
    assert_eq!(
        duration.unwrap(),
        240000,
        "duration_ms should be 240000ms (4 minutes)"
    );
}

#[tokio::test]
async fn test_get_nonexistent_track_returns_404() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_track("nonexistent-track").await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()["cache-control"], "no-store");
}

#[tokio::test]
async fn test_get_all_tracks() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    // Test catalog has 5 tracks
    for track_id in [TRACK_1_ID, TRACK_2_ID, TRACK_3_ID, TRACK_4_ID, TRACK_5_ID] {
        let response = client.get_track(track_id).await;
        assert_eq!(response.status(), StatusCode::OK);
    }
}

// =============================================================================
// Image Tests
// =============================================================================

#[tokio::test]
async fn test_get_image_returns_image_data() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    // Image endpoint now takes item IDs (album or artist ID)
    let response = client.get_image(ALBUM_1_ID).await;

    assert_eq!(response.status(), StatusCode::OK);

    // Verify content-type is image
    let content_type = response
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(content_type.starts_with("image/"));

    // Verify we got image bytes
    let bytes = response.bytes().await.unwrap();
    assert!(!bytes.is_empty());
}

#[tokio::test]
async fn test_get_nonexistent_image_returns_404() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client.get_image("nonexistent-image").await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

// =============================================================================
// Batch Content Tests
// =============================================================================

#[tokio::test]
async fn test_batch_content_returns_multiple_items() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [{"id": ARTIST_1_ID, "resolved": true}],
            "albums": [{"id": ALBUM_1_ID, "resolved": true}],
            "tracks": [{"id": TRACK_1_ID, "resolved": true}]
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");

    let body: serde_json::Value = response.json().await.unwrap();

    // Verify artist result
    let artist_result = &body["artists"][ARTIST_1_ID];
    assert!(
        artist_result["ok"].is_object(),
        "Expected ok wrapper for artist"
    );
    assert_eq!(artist_result["ok"]["artist"]["name"], ARTIST_1_NAME);

    // Verify album result
    let album_result = &body["albums"][ALBUM_1_ID];
    assert!(
        album_result["ok"].is_object(),
        "Expected ok wrapper for album"
    );
    assert_eq!(album_result["ok"]["album"]["name"], ALBUM_1_TITLE);

    // Verify track result
    let track_result = &body["tracks"][TRACK_1_ID];
    assert!(
        track_result["ok"].is_object(),
        "Expected ok wrapper for track"
    );
    assert_eq!(track_result["ok"]["track"]["name"], TRACK_1_TITLE);
}

#[tokio::test]
async fn test_batch_content_handles_not_found() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [{"id": "nonexistent-artist", "resolved": true}],
            "albums": [],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);

    let body: serde_json::Value = response.json().await.unwrap();

    // Verify error result for nonexistent artist
    let artist_result = &body["artists"]["nonexistent-artist"];
    assert_eq!(artist_result["error"], "not_found");
}

#[tokio::test]
async fn test_batch_content_mixed_success_and_failure() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [
                {"id": ARTIST_1_ID, "resolved": true},
                {"id": "nonexistent-artist", "resolved": true}
            ],
            "albums": [],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);

    let body: serde_json::Value = response.json().await.unwrap();

    // Verify existing artist succeeds
    assert!(body["artists"][ARTIST_1_ID]["ok"].is_object());

    // Verify nonexistent artist fails
    assert_eq!(body["artists"]["nonexistent-artist"]["error"], "not_found");
}

#[tokio::test]
async fn test_batch_content_empty_request() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [],
            "albums": [],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);

    let body: serde_json::Value = response.json().await.unwrap();

    // Verify empty maps returned
    assert!(body["artists"].as_object().unwrap().is_empty());
    assert!(body["albums"].as_object().unwrap().is_empty());
    assert!(body["tracks"].as_object().unwrap().is_empty());
}

#[tokio::test]
async fn test_batch_content_exceeds_limit() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    // Create a request with 101 items (exceeds 100 limit)
    let artists: Vec<serde_json::Value> = (0..101)
        .map(|i| serde_json::json!({"id": format!("artist-{}", i), "resolved": false}))
        .collect();

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": artists,
            "albums": [],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_batch_content_non_resolved() {
    let server = TestServer::spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [],
            "albums": [{"id": ALBUM_1_ID, "resolved": false}],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::OK);

    let body: serde_json::Value = response.json().await.unwrap();

    // Non-resolved album should return basic Album (not ResolvedAlbum with discs)
    let album_result = &body["albums"][ALBUM_1_ID]["ok"];
    assert!(album_result.is_object());
    assert_eq!(album_result["name"], ALBUM_1_TITLE);
    // Non-resolved should NOT have discs field
    assert!(album_result.get("discs").is_none());
}

#[tokio::test]
async fn test_batch_content_requires_authentication() {
    let server = TestServer::spawn().await;
    let client = TestClient::new(server.base_url.clone());

    let response = client
        .post_batch_content(serde_json::json!({
            "artists": [{"id": ARTIST_1_ID, "resolved": true}],
            "albums": [],
            "tracks": []
        }))
        .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_find_in_library_by_artist_title_and_year() {
    let server = TestServer::builder().with_available_catalog().spawn().await;
    let client = TestClient::authenticated(server.base_url.clone()).await;
    let find = |body: serde_json::Value| {
        client
            .client
            .post(format!("{}/v1/content/library/find", server.base_url))
            .json(&body)
            .send()
    };

    let response = find(serde_json::json!({"artist": "jazz ensemble", "title": "jazz"}))
        .await
        .unwrap();
    let status = response.status();
    let found: serde_json::Value = response.json().await.unwrap();
    assert_eq!(status, StatusCode::OK, "{found}");
    let mut ids: Vec<&str> = found["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|track| track["id"].as_str().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, vec![TRACK_4_ID, TRACK_5_ID]);
    assert_eq!(found["matched_artists"]["artist"][0]["id"], ARTIST_2_ID);
    assert_eq!(found["tracks"][0]["album"]["name"], ALBUM_2_TITLE);
    assert_eq!(found["tracks"][0]["album"]["year"], 2023);
    assert_eq!(found["tracks"][0]["artists"][0]["role"], "main");

    let response = find(serde_json::json!({"artist": ARTIST_1_NAME, "group_by": "albums"}))
        .await
        .unwrap();
    let found: serde_json::Value = response.json().await.unwrap();
    assert_eq!(found["albums"][0]["id"], ALBUM_1_ID);
    assert_eq!(found["albums"][0]["matching_track_count"], 3);
    assert_eq!(found["albums"][0]["matching_tracks"][0]["id"], TRACK_1_ID);

    let response = find(serde_json::json!({"text": "opening", "year_to": 2000}))
        .await
        .unwrap();
    let found: serde_json::Value = response.json().await.unwrap();
    assert_eq!(found["total"], 0);

    // A refusal says why, for the caller to read.
    let response = find(serde_json::json!({"composer": "nobody at all"}))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let refused: serde_json::Value = response.json().await.unwrap();
    assert_eq!(refused["code"], "library_find_refused");
    assert!(refused["message"]
        .as_str()
        .unwrap()
        .contains("nobody at all"));
}
