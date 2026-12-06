use super::auth::{AuthToken, AuthTokenValue, UserAuthCredentials};
use super::device::{Device, DeviceRegistration, DeviceSharePolicy};
use super::permissions::{Permission, PermissionGrant, UserRole};
use super::settings::UserSetting;
use super::sync_events::UserSyncSnapshot;
use super::user_models::{
    BandwidthSummary, BandwidthUsage, DailyListeningStats, DailyTrackPlayCount, LikedContentType,
    ListeningEvent, ListeningSummary, TrackListeningStats, TrackPlayCount,
    UserListeningHistoryEntry, UserPlaylist,
};
use anyhow::Result;

pub trait UserAuthCredentialsStore: Send + Sync {
    /// Returns the user's authentication credentials given the user handle.
    /// Returns Ok(None) if the user does not exist.
    /// Returns Err if there is a database error.
    fn get_user_auth_credentials(&self, user_handle: &str) -> Result<Option<UserAuthCredentials>>;

    /// Updates the user's authentication credentials.
    /// Returns None if the user does not exist.
    fn update_user_auth_credentials(&self, credentials: UserAuthCredentials) -> Result<()>;
}

pub trait UserAuthTokenStore: Send + Sync {
    /// Returns a user's authentication token given an AuthTokenValue.
    /// Returns Ok(None) if the token does not exist.
    /// Returns Err if there is a database error.
    fn get_user_auth_token(&self, token: &AuthTokenValue) -> Result<Option<AuthToken>>;

    /// Deletes an auth token given the token value.
    /// Returns Ok(None) if the token does not exist.
    /// Returns Err if there is a database error.
    fn delete_user_auth_token(&self, token: &AuthTokenValue) -> Result<Option<AuthToken>>;

    /// Updates an auth token with the laatest timestamp.
    /// Returns None if the token does not exist.
    fn update_user_auth_token_last_used_timestamp(&self, token: &AuthTokenValue) -> Result<()>;

    /// Adds a new auth token.
    /// Returns None if the token already exists.
    fn add_user_auth_token(&self, token: AuthToken) -> Result<()>;

    /// Returns all user's authentication tokens.
    /// Returns Err if there is a database error.
    fn get_all_user_auth_tokens(&self, user_handle: &str) -> Result<Vec<AuthToken>>;

    /// Prunes unused auth tokens that haven't been used for the specified duration.
    /// Returns the number of tokens that were deleted.
    fn prune_unused_auth_tokens(&self, unused_for_days: u64) -> Result<usize>;
}

pub trait UserStore: UserAuthTokenStore + UserAuthCredentialsStore + Send + Sync {
    /// Creates a new user and returns the user id.
    fn create_user(&self, user_handle: &str) -> Result<usize>;

    /// Deletes a user and all associated data.
    /// Returns Ok(true) if user was deleted, Ok(false) if user didn't exist.
    fn delete_user(&self, user_id: usize) -> Result<bool>;

    // Returns a full user object for the given user id.
    // Returns Ok(None) if the user does not exist.
    // Returns Err if there is a database error.
    fn get_user_handle(&self, user_id: usize) -> Result<Option<String>>;

    /// Returns all users' handles.
    /// Returns Err if there is a database error.
    fn get_all_user_handles(&self) -> Result<Vec<String>>;

    /// Returns a user's handle given the user id.
    /// Returns Ok(None) if the user does not exist.
    /// Returns Err if there is a database error.
    fn get_user_id(&self, user_handle: &str) -> Result<Option<usize>>;

    /// Returns a user's id given the OIDC subject (sub claim).
    /// Returns Ok(None) if no user has that oidc_subject.
    /// Returns Err if there is a database error.
    fn get_user_id_by_oidc_subject(&self, oidc_subject: &str) -> Result<Option<usize>>;

    /// Sets the OIDC subject for a user.
    /// Returns Err if there is a database error.
    fn set_user_oidc_subject(&self, user_id: usize, oidc_subject: &str) -> Result<()>;

    /// Returns a user's OIDC subject given the user id.
    /// Returns Ok(None) if the user has no OIDC subject set.
    /// Returns Err if there is a database error.
    fn get_user_oidc_subject(&self, user_id: usize) -> Result<Option<String>>;

    /// Clears the OIDC subject for a user.
    /// Returns Err if there is a database error.
    fn clear_user_oidc_subject(&self, user_id: usize) -> Result<()>;

    /// Returns if the user liked the content with the given id,
    /// Returns Ok(None) if the user does not exist.
    /// Returns Err if there is a database error.
    fn is_user_liked_content(&self, user_id: usize, content_id: &str) -> Result<Option<bool>>;

    /// Sets the liked status of the content with the given id.
    /// Returns None if the user does not exist.
    fn set_user_liked_content(
        &self,
        user_id: usize,
        content_id: &str,
        content_type: LikedContentType,
        liked: bool,
    ) -> Result<()>;

    /// Returns the users's playlists.
    fn get_user_playlists(&self, user_id: usize) -> Result<Vec<String>>;

    /// Returns the user's liked content.
    /// Returns None if the user does not exist.
    fn get_user_liked_content(
        &self,
        user_id: usize,
        content_type: LikedContentType,
    ) -> Result<Vec<String>>;

    /// Creates a new user playlist.
    fn create_user_playlist(
        &self,
        user_id: usize,
        playlist_name: &str,
        creator_id: usize,
        track_ids: Vec<String>,
    ) -> Result<String>;

    /// Updates a user playlist.
    fn update_user_playlist(
        &self,
        playlist_id: &str,
        user_id: usize,
        playlist_name: Option<String>,
        track_ids: Option<Vec<String>>,
    ) -> Result<()>;

    /// Deletes a user playlist given the playlist id and its owner's id.
    fn delete_user_playlist(&self, playlist_id: &str, user_id: usize) -> Result<()>;

    /// Get a user playlist given the playlist id and its owner's id.
    fn get_user_playlist(&self, playlist_id: &str, user_id: usize) -> Result<UserPlaylist>;

    /// Returns all roles assigned to a user.
    fn get_user_roles(&self, user_id: usize) -> Result<Vec<UserRole>>;

    /// Assigns a role to a user.
    fn add_user_role(&self, user_id: usize, role: UserRole) -> Result<()>;

    /// Removes a role from a user.
    fn remove_user_role(&self, user_id: usize, role: UserRole) -> Result<()>;

    /// Adds an extra permission grant to a user. Returns the grant id.
    fn add_user_extra_permission(&self, user_id: usize, grant: PermissionGrant) -> Result<usize>;

    /// Removes an extra permission grant by its id.
    /// Returns the user_id and permission that was deleted, or None if not found.
    fn remove_user_extra_permission(
        &self,
        permission_id: usize,
    ) -> Result<Option<(usize, Permission)>>;

    /// Decrements the countdown of an extra permission grant.
    /// Returns true if the permission still has uses remaining, false otherwise.
    fn decrement_permission_countdown(&self, permission_id: usize) -> Result<bool>;

    /// Resolves all permissions for a user (roles + active extra permissions).
    fn resolve_user_permissions(&self, user_id: usize) -> Result<Vec<Permission>>;
}

/// Trait for bandwidth usage tracking operations
pub trait UserBandwidthStore: Send + Sync {
    /// Records bandwidth usage for a user. Uses upsert to aggregate with existing data for the same day/category.
    fn record_bandwidth_usage(
        &self,
        user_id: usize,
        date: u32,
        endpoint_category: &str,
        bytes_sent: u64,
        request_count: u64,
    ) -> Result<()>;

    /// Gets bandwidth usage records for a user within a date range.
    /// Both start_date and end_date are inclusive and in YYYYMMDD format.
    fn get_user_bandwidth_usage(
        &self,
        user_id: usize,
        start_date: u32,
        end_date: u32,
    ) -> Result<Vec<BandwidthUsage>>;

    /// Gets summarized bandwidth usage for a user within a date range.
    fn get_user_bandwidth_summary(
        &self,
        user_id: usize,
        start_date: u32,
        end_date: u32,
    ) -> Result<BandwidthSummary>;

    /// Gets bandwidth usage for all users (admin only) within a date range.
    fn get_all_bandwidth_usage(
        &self,
        start_date: u32,
        end_date: u32,
    ) -> Result<Vec<BandwidthUsage>>;

    /// Gets the total bandwidth summary across all users within a date range.
    fn get_total_bandwidth_summary(
        &self,
        start_date: u32,
        end_date: u32,
    ) -> Result<BandwidthSummary>;

    /// Prunes bandwidth usage records older than the specified number of days.
    /// Returns the number of records deleted.
    fn prune_bandwidth_usage(&self, older_than_days: u32) -> Result<usize>;
}

/// Trait for listening statistics tracking operations
pub trait UserListeningStore: Send + Sync {
    /// Records a listening event. If session_id already exists, returns Ok without inserting
    /// (idempotent for offline queue retry). Returns the event id and whether it was created.
    fn record_listening_event(&self, event: ListeningEvent) -> Result<(usize, bool)>;

    /// Gets listening events for a user within a date range (paginated).
    /// Both start_date and end_date are inclusive and in YYYYMMDD format.
    fn get_user_listening_events(
        &self,
        user_id: usize,
        start_date: u32,
        end_date: u32,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> Result<Vec<ListeningEvent>>;

    /// Gets summarized listening stats for a user within a date range.
    fn get_user_listening_summary(
        &self,
        user_id: usize,
        start_date: u32,
        end_date: u32,
    ) -> Result<ListeningSummary>;

    /// Gets a user's listening history (recently played tracks, aggregated by track).
    fn get_user_listening_history(
        &self,
        user_id: usize,
        limit: usize,
    ) -> Result<Vec<UserListeningHistoryEntry>>;

    /// Gets listening stats for a specific track within a date range (admin).
    fn get_track_listening_stats(
        &self,
        track_id: &str,
        start_date: u32,
        end_date: u32,
    ) -> Result<TrackListeningStats>;

    /// Actual listening seconds recorded for a track since a Unix timestamp.
    fn get_track_listening_seconds_since(&self, track_id: &str, since: i64) -> Result<u64> {
        let _ = (track_id, since);
        Ok(0)
    }

    /// Gets daily aggregated listening stats within a date range (admin).
    fn get_daily_listening_stats(
        &self,
        start_date: u32,
        end_date: u32,
    ) -> Result<Vec<DailyListeningStats>>;

    /// Gets top tracks by play count within a date range (admin).
    fn get_top_tracks(
        &self,
        start_date: u32,
        end_date: u32,
        limit: usize,
    ) -> Result<Vec<TrackListeningStats>>;

    /// Gets all track play counts within a date range (no limit).
    /// Returns lightweight (track_id, play_count) pairs for aggregation.
    /// Used for computing artist popularity where we need ALL tracks, not just top N.
    fn get_all_track_play_counts(
        &self,
        start_date: u32,
        end_date: u32,
    ) -> Result<Vec<TrackPlayCount>>;

    /// Finished plays per track and day within a date range, for weighting
    /// plays by age. The default treats every play as happening on
    /// `end_date`.
    fn get_daily_track_play_counts(
        &self,
        start_date: u32,
        end_date: u32,
    ) -> Result<Vec<DailyTrackPlayCount>> {
        Ok(self
            .get_all_track_play_counts(start_date, end_date)?
            .into_iter()
            .map(|count| DailyTrackPlayCount {
                track_id: count.track_id,
                date: end_date,
                play_count: count.play_count,
            })
            .collect())
    }

    /// Prunes listening events older than the specified number of days.
    /// Returns the number of events deleted.
    fn prune_listening_events(&self, older_than_days: u32) -> Result<usize>;
}

/// Trait for user settings storage operations.
///
/// The trait works with typed `UserSetting` enum values.
/// Implementations handle serialization to/from strings internally.
pub trait UserSettingsStore: Send + Sync {
    /// Gets a user setting by key.
    /// Returns Ok(None) if the setting does not exist.
    /// Returns Err if the stored value cannot be parsed.
    fn get_user_setting(&self, user_id: usize, key: &str) -> Result<Option<UserSetting>>;

    /// Sets a user setting. Creates or updates the setting.
    fn set_user_setting(&self, user_id: usize, setting: UserSetting) -> Result<()>;

    /// Gets all settings for a user.
    /// Unknown keys in the database are skipped (for forward compatibility).
    fn get_all_user_settings(&self, user_id: usize) -> Result<Vec<UserSetting>>;

    /// Gets all user IDs that have a specific setting with a specific value.
    fn get_user_ids_with_setting(&self, key: &str, value: &str) -> Result<Vec<usize>>;
}

/// Trait for device storage operations
pub trait DeviceStore: Send + Sync {
    /// Register a new device or get existing one by device_uuid.
    /// If device exists, updates device_type/name/os_info and last_seen.
    /// Returns the device ID.
    fn register_or_update_device(&self, registration: &DeviceRegistration) -> Result<usize>;

    /// Get device by ID
    fn get_device(&self, device_id: usize) -> Result<Option<Device>>;

    /// Get device by UUID
    fn get_device_by_uuid(&self, device_uuid: &str) -> Result<Option<Device>>;

    /// Get all devices for a user
    fn get_user_devices(&self, user_id: usize) -> Result<Vec<Device>>;

    /// Update device's associated user (called on login)
    fn associate_device_with_user(&self, device_id: usize, user_id: usize) -> Result<()>;

    /// Update last_seen timestamp
    fn touch_device(&self, device_id: usize) -> Result<()>;

    /// Prune orphaned devices (user_id IS NULL) that haven't been seen for the specified days.
    /// Returns the number of devices deleted.
    fn prune_orphaned_devices(&self, inactive_for_days: u32) -> Result<usize>;

    /// Prune all inactive devices (regardless of user_id) that haven't been seen for the specified days.
    /// Returns the number of devices deleted.
    fn prune_inactive_devices(&self, inactive_for_days: u32) -> Result<usize>;

    /// Enforce per-user device limit by pruning oldest devices (by last_seen).
    /// Called after associating a device with a user during login.
    /// Returns the number of devices deleted.
    fn enforce_user_device_limit(&self, user_id: usize, max_devices: usize) -> Result<usize>;

    /// Get the share policy for a device (defaults to deny everyone if missing).
    fn get_device_share_policy(&self, device_id: usize) -> Result<DeviceSharePolicy>;

    /// Set the share policy for a device.
    fn set_device_share_policy(&self, device_id: usize, policy: &DeviceSharePolicy) -> Result<()>;
}

use super::sync_events::{StoredEvent, UserEvent};
use crate::notifications::NotificationStore;

/// Called after an event is durably appended through `append_event`.
pub type EventListener = std::sync::Arc<dyn Fn(usize, &StoredEvent) + Send + Sync>;

/// Trait for sync event storage operations
pub trait UserEventStore: Send + Sync {
    /// Appends an event to the user's event log.
    /// Returns the stored event with sequence number and server timestamp.
    fn append_event(&self, user_id: usize, event: &UserEvent) -> Result<StoredEvent>;

    /// Register a listener called after each `append_event` commit. Returns false
    /// when the store does not support listeners.
    fn set_event_listener(&self, listener: EventListener) -> bool {
        let _ = listener;
        false
    }

    /// Gets events since a given sequence number.
    /// Returns events with seq > since_seq, ordered by seq ascending.
    fn get_events_since(&self, user_id: usize, since_seq: i64) -> Result<Vec<StoredEvent>>;

    /// Gets the current (latest) sequence number for a user.
    /// Returns 0 if no events exist.
    fn get_current_seq(&self, user_id: usize) -> Result<i64>;

    /// Gets the minimum available sequence number for a user.
    /// Returns None if no events exist.
    /// Used to detect if requested sequence has been pruned.
    fn get_min_seq(&self, user_id: usize) -> Result<Option<i64>>;

    /// Deletes events older than the given Unix timestamp.
    /// Returns the number of deleted events.
    fn prune_events_older_than(&self, before_timestamp: i64) -> Result<u64>;

    /// Atomically update a like and append its sync event.
    fn set_liked_content_with_event(
        &self,
        user_id: usize,
        content_id: &str,
        content_type: LikedContentType,
        liked: bool,
        operation_id: Option<&str>,
    ) -> Result<StoredEvent> {
        let _ = (user_id, content_id, content_type, liked, operation_id);
        anyhow::bail!("Atomic user sync mutations are not supported")
    }

    /// Atomically create a playlist and append its sync event.
    fn create_playlist_with_event(
        &self,
        user_id: usize,
        playlist_name: &str,
        creator_id: usize,
        track_ids: Vec<String>,
        operation_id: Option<&str>,
    ) -> Result<(String, StoredEvent)> {
        let _ = (user_id, playlist_name, creator_id, track_ids, operation_id);
        anyhow::bail!("Atomic user sync mutations are not supported")
    }

    /// Atomically update a playlist and append all corresponding sync events.
    fn update_playlist_with_events(
        &self,
        playlist_id: &str,
        user_id: usize,
        playlist_name: Option<String>,
        track_ids: Option<Vec<String>>,
        operation_id: Option<&str>,
    ) -> Result<Vec<StoredEvent>> {
        let _ = (playlist_id, user_id, playlist_name, track_ids, operation_id);
        anyhow::bail!("Atomic user sync mutations are not supported")
    }

    /// Atomically delete a playlist and append its sync event.
    ///
    /// Deletion is intentionally non-idempotent: a missing or foreign playlist
    /// returns `UserServiceError::NotFound`, and no sync event is appended.
    fn delete_playlist_with_event(
        &self,
        playlist_id: &str,
        user_id: usize,
        operation_id: Option<&str>,
    ) -> Result<StoredEvent> {
        let _ = (playlist_id, user_id, operation_id);
        anyhow::bail!("Atomic user sync mutations are not supported")
    }

    /// Atomically update a batch of settings and append their sync events.
    fn set_settings_with_events(
        &self,
        user_id: usize,
        settings: Vec<UserSetting>,
        operation_id: Option<&str>,
    ) -> Result<Vec<StoredEvent>> {
        let _ = (user_id, settings, operation_id);
        anyhow::bail!("Atomic user sync mutations are not supported")
    }

    /// Atomically change a role and append the resulting permission snapshot event.
    fn set_user_role_with_event(
        &self,
        user_id: usize,
        role: UserRole,
        enabled: bool,
    ) -> Result<StoredEvent> {
        let _ = (user_id, role, enabled);
        anyhow::bail!("Atomic permission mutations are not supported")
    }

    /// Atomically add an extra permission and append its grant event.
    fn add_extra_permission_with_event(
        &self,
        user_id: usize,
        grant: PermissionGrant,
    ) -> Result<(usize, StoredEvent)> {
        let _ = (user_id, grant);
        anyhow::bail!("Atomic permission mutations are not supported")
    }

    /// Atomically remove an extra permission and append its revocation event.
    fn remove_extra_permission_with_event(
        &self,
        permission_id: usize,
    ) -> Result<Option<(usize, Permission, StoredEvent)>> {
        let _ = permission_id;
        anyhow::bail!("Atomic permission mutations are not supported")
    }

    /// Read all full-sync state and its sequence in one consistent transaction.
    fn get_sync_snapshot(&self, user_id: usize) -> Result<UserSyncSnapshot> {
        let _ = user_id;
        anyhow::bail!("Consistent user sync snapshots are not supported")
    }
}

/// Maximum UnifiedPush registrations kept per user; the oldest is evicted.
pub const MAX_PUSH_REGISTRATIONS_PER_USER: usize = 20;

/// UnifiedPush/Web Push registrations. See docs/unifiedpush.md.
pub trait PushRegistrationStore: Send + Sync {
    /// Insert or update the registration for `endpoint`, owned by `user_id`. An
    /// endpoint owned by another user is moved to `user_id`. Keeps at most
    /// [`MAX_PUSH_REGISTRATIONS_PER_USER`] registrations per user.
    fn upsert_push_registration(
        &self,
        user_id: usize,
        endpoint: &str,
        p256dh: &str,
        auth: &str,
        device_id: Option<&str>,
    ) -> Result<()> {
        let _ = (user_id, endpoint, p256dh, auth, device_id);
        anyhow::bail!("Push registrations are not supported")
    }

    /// Delete `endpoint` if it belongs to `user_id`. Returns whether it existed.
    fn delete_push_registration(&self, user_id: usize, endpoint: &str) -> Result<bool> {
        let _ = (user_id, endpoint);
        anyhow::bail!("Push registrations are not supported")
    }

    /// Registrations of `user_id`, oldest first.
    fn list_push_registrations(&self, user_id: usize) -> Result<Vec<super::PushRegistration>> {
        let _ = user_id;
        Ok(Vec::new())
    }

    /// Every registration with its owner and device, newest first (admin view).
    fn list_all_push_registrations(&self) -> Result<Vec<super::PushRegistrationOverview>> {
        Ok(Vec::new())
    }

    /// Remove `endpoint` regardless of owner (the push service reported it gone).
    fn remove_push_endpoint(&self, endpoint: &str) -> Result<bool> {
        let _ = endpoint;
        anyhow::bail!("Push registrations are not supported")
    }

    /// Record a delivery attempt. A failure starts (or continues) a failure run;
    /// once the run is at least `max_failure_secs` old the registration is removed.
    fn record_push_delivery(
        &self,
        endpoint: &str,
        delivered: bool,
        now: i64,
        max_failure_secs: i64,
    ) -> Result<super::PushDeliveryRecord> {
        let _ = (endpoint, delivered, now, max_failure_secs);
        anyhow::bail!("Push registrations are not supported")
    }
}

/// Combined trait for user storage with bandwidth, listening tracking, settings, devices, events, and notifications
pub trait FullUserStore:
    UserStore
    + UserBandwidthStore
    + UserListeningStore
    + UserSettingsStore
    + DeviceStore
    + UserEventStore
    + NotificationStore
    + PushRegistrationStore
{
}

// Blanket implementation for any type that implements all user store traits
impl<
        T: UserStore
            + UserBandwidthStore
            + UserListeningStore
            + UserSettingsStore
            + DeviceStore
            + UserEventStore
            + NotificationStore
            + PushRegistrationStore,
    > FullUserStore for T
{
}
