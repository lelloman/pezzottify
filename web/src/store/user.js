import { defineStore } from "pinia";
import { ref, computed } from "vue";
import { useRemoteStore } from "./remote";

// Admin permissions that grant access to admin panel
const ADMIN_PERMISSIONS = ["ManagePermissions", "ViewAnalytics", "ServerAdmin", "TriageReports", "ViewReportDiagnostics", "ManageReportIntegrations"];

export const useUserStore = defineStore("user", () => {
  const remoteStore = useRemoteStore();
  const likedAlbumIds = ref(null);
  const likedArtistsIds = ref(null);
  const likedTrackIds = ref(null);
  const playlistsData = ref(null);
  const playlistRefs = {};
  const settings = ref({});
  const permissions = ref([]);
  const serverFeatures = ref({ proxy_streaming: false });
  const notifications = ref([]);
  const downloadRequests = ref(new Map());

  // Pending settings that failed to sync - key -> { value, retryCount }
  const pendingSettings = ref({});
  const MAX_RETRY_COUNT = 3;
  const RETRY_DELAY_MS = 2000;

  const isInitialized = ref(false);
  const isInitializing = ref(false);

  // Load all user data via sync
  const initialize = async () => {
    // Return early if already initialized and not forcing refresh
    if (isInitialized.value) return true;

    // Return early if already initializing
    if (isInitializing.value) return false;

    isInitializing.value = true;

    try {
      // Use lazy import to avoid circular dependency
      const { useSyncStore } = await import("./sync");
      const syncStore = useSyncStore();

      // Initialize via sync store - this will do full sync or catch-up
      const success = await syncStore.initialize();

      if (success) {
        isInitialized.value = true;
      }
      return success;
    } catch (error) {
      console.error("Failed to initialize user data:", error);
      return false;
    } finally {
      isInitializing.value = false;
    }
  };

  const setAlbumIsLiked = async (albumId, isLiked) => {
    const success = await remoteStore.setAlbumLikeStatus(albumId, isLiked);
    if (success) {
      if (isLiked) {
        likedAlbumIds.value = [albumId, ...likedAlbumIds.value];
      } else {
        likedAlbumIds.value = likedAlbumIds.value.filter(
          (id) => id !== albumId,
        );
      }
    }
  };

  const setArtistIsLiked = async (artistId, isLiked) => {
    const success = await remoteStore.setArtistLikeStatus(artistId, isLiked);
    if (success) {
      if (isLiked) {
        likedArtistsIds.value = [artistId, ...likedArtistsIds.value];
      } else {
        likedArtistsIds.value = likedArtistsIds.value.filter(
          (id) => id !== artistId,
        );
      }
    }
  };

  const setTrackIsLiked = async (trackId, isLiked) => {
    const success = await remoteStore.setTrackLikeStatus(trackId, isLiked);
    if (success) {
      const current = likedTrackIds.value || [];
      if (isLiked) {
        likedTrackIds.value = current.includes(trackId)
          ? current
          : [trackId, ...current];
      } else {
        likedTrackIds.value = current.filter((id) => id !== trackId);
      }
    }
  };

  const getPlaylistRef = (playlistId) => {
    if (!playlistRefs[playlistId]) {
      playlistRefs[playlistId] = {
        value: computed(() => {
          if (!playlistsData.value || !playlistsData.value.by_id) return null;
          return playlistsData.value.by_id[playlistId];
        }),
        refCount: 1,
      };
    } else {
      playlistRefs[playlistId].refCount++;
    }
    return playlistRefs[playlistId].value;
  };

  const putPlaylistRef = (playlistId) => {
    if (playlistRefs[playlistId]) {
      playlistRefs[playlistId].refCount--;
      if (playlistRefs[playlistId].refCount === 0) {
        delete playlistRefs[playlistId];
      }
    }
  };

  const loadPlaylistData = async (playlistId) => {
    if (playlistsData.value && playlistsData.value.by_id[playlistId]) {
      return;
    }

    const playlistData = await remoteStore.fetchPlaylistData(playlistId);
    if (playlistData && playlistsData.value) {
      playlistsData.value.list = playlistsData.value.list.map((playlist) => {
        if (playlist.id === playlistId) {
          return playlistData;
        }
        return playlist;
      });
      playlistsData.value.by_id[playlistId] = playlistData;
    }
  };

  const createPlaylist = async (callback, trackIds = []) => {
    // Server returns just the playlist ID (string), not a full playlist object
    const newPlaylistId = await remoteStore.createNewPlaylist(trackIds);
    if (!newPlaylistId) {
      callback(null);
      return;
    }

    console.log("Creating new playlist with ID:", newPlaylistId);

    // Initialize playlistsData if not yet loaded
    if (!playlistsData.value) {
      playlistsData.value = { list: [], by_id: {} };
    }

    // Fetch the full playlist data
    const playlistData = await remoteStore.fetchPlaylistData(newPlaylistId);
    if (playlistData) {
      playlistsData.value.list = [playlistData, ...playlistsData.value.list];
      playlistsData.value.by_id[newPlaylistId] = playlistData;
      callback(playlistData);
    } else {
      // Fallback: return the ID if we couldn't fetch the full data
      callback(newPlaylistId);
    }
  };

  const deletePlaylist = async (playlistId, callback) => {
    const success = await remoteStore.deleteUserPlaylist(playlistId);
    if (success && playlistsData.value) {
      const oldValue = playlistsData.value;
      delete oldValue.by_id[playlistId];
      oldValue.list = oldValue.list.filter(
        (playlist) => playlist !== playlistId,
      );
      playlistsData.value = oldValue;
      if (playlistRefs[playlistId]) {
        delete playlistRefs[playlistId];
      }
    }
    callback(success);
  };

  const updatePlaylistName = async (playlistId, name, callback) => {
    const success = await remoteStore.updatePlaylistName(playlistId, name);
    if (
      success &&
      playlistsData.value &&
      playlistsData.value.by_id[playlistId]
    ) {
      // Update name in memory
      playlistsData.value.by_id[playlistId].name = name;

      // Update the playlist in the list
      playlistsData.value.list = playlistsData.value.list.map((p) =>
        p.id === playlistId ? { ...p, name } : p,
      );
    }
    callback(success);
  };

  const addTracksToPlaylist = async (playlistId, trackIds, callback) => {
    const success = await remoteStore.addTracksToPlaylist(playlistId, trackIds);
    console.log("user store addTracksToPlaylist success: " + success);
    if (
      success &&
      playlistsData.value &&
      playlistsData.value.by_id[playlistId]
    ) {
      const playlist = playlistsData.value.by_id[playlistId];
      playlist.tracks = [...playlist.tracks, ...trackIds];
      console.log("user store addTracksToPlaylist playlist:");
    }
    callback(success);
  };

  const removeTracksFromPlaylist = async (
    playlistId,
    tracksPositions,
    callback,
  ) => {
    const success = await remoteStore.removeTracksFromPlaylist(
      playlistId,
      tracksPositions,
    );
    if (
      success &&
      playlistsData.value &&
      playlistsData.value.by_id[playlistId]
    ) {
      const playlist = playlistsData.value.by_id[playlistId];

      const newTracks = [];
      playlist.tracks.forEach((trackId, index) => {
        if (!tracksPositions.includes(index)) {
          newTracks.push(trackId);
        }
      });
      playlist.tracks = newTracks;
    }
    callback(success);
  };

  // Settings methods
  const getSetting = (key) => {
    return settings.value[key];
  };

  const isTruthySetting = (value) => {
    return value === true || value === "true" || value === "1" || value === 1;
  };

  const normalizeSettingValue = (value) => {
    if (value === "true") return true;
    if (value === "false") return false;
    return value;
  };

  const normalizeSettings = (rawSettings) => {
    return Object.fromEntries(
      Object.entries(rawSettings || {}).map(([key, value]) => [
        key,
        normalizeSettingValue(value),
      ]),
    );
  };

  const keepRadioOnQueueEdit = computed(
    () =>
      !("keep_radio_on_queue_edit" in settings.value) ||
      isTruthySetting(settings.value.keep_radio_on_queue_edit),
  );
  const setKeepRadioOnQueueEdit = (enabled) =>
    setSetting("keep_radio_on_queue_edit", enabled);

  const isSmartContinuationEnabled = computed(() => {
    return isTruthySetting(settings.value.smart_continuation_enabled);
  });

  const canUseProxyStreaming = computed(
    () =>
      serverFeatures.value.proxy_streaming === true &&
      permissions.value.includes("UseProxyStreaming"),
  );

  // Permission makes the option visible; the user must explicitly enable it.
  const isProxyModeEnabled = computed(() => {
    if (!canUseProxyStreaming.value) return false;
    if (!("proxy_mode_enabled" in settings.value)) return false;
    return isTruthySetting(settings.value.proxy_mode_enabled);
  });

  const setProxyModeEnabled = (enabled) => {
    return setSetting("proxy_mode_enabled", enabled);
  };

  const setSmartContinuationEnabled = (enabled) => {
    return setSetting("smart_continuation_enabled", enabled);
  };

  // Check if a setting has a pending sync
  const isSettingPending = (key) => {
    return key in pendingSettings.value;
  };

  // Check if any settings are pending sync
  const hasPendingSettings = computed(() => {
    return Object.keys(pendingSettings.value).length > 0;
  });

  // Internal function to sync a single setting to the server
  const syncSettingToServer = async (key, value, retryCount = 0) => {
    const success = await remoteStore.updateUserSettings({ [key]: value });

    if (success) {
      // Remove from pending on success
      const newPending = { ...pendingSettings.value };
      delete newPending[key];
      pendingSettings.value = newPending;
      return true;
    } else {
      // Track as pending for retry
      pendingSettings.value = {
        ...pendingSettings.value,
        [key]: { value, retryCount },
      };

      // Schedule retry if under max count
      if (retryCount < MAX_RETRY_COUNT) {
        setTimeout(
          () => {
            // Only retry if still pending with same value
            const pending = pendingSettings.value[key];
            if (pending && pending.value === value) {
              syncSettingToServer(key, value, retryCount + 1);
            }
          },
          RETRY_DELAY_MS * Math.pow(2, retryCount),
        ); // Exponential backoff
      }
      return false;
    }
  };

  // Optimistic setting update - updates UI immediately, syncs in background
  const setSetting = async (key, value) => {
    // Optimistically update local state immediately
    settings.value = { ...settings.value, [key]: value };

    // Sync to server in background (don't await)
    syncSettingToServer(key, value);

    // Always return true since we updated optimistically
    return true;
  };

  // Retry all pending settings (call on reconnect or user action)
  const retryPendingSettings = async () => {
    const pending = { ...pendingSettings.value };
    for (const [key, { value }] of Object.entries(pending)) {
      await syncSettingToServer(key, value, 0);
    }
  };

  // =====================================================
  // Sync Event Apply Methods
  // These methods apply incoming sync events to local state
  // =====================================================

  const applyContentLiked = (contentType, contentId) => {
    switch (contentType) {
      case "album":
        if (likedAlbumIds.value && !likedAlbumIds.value.includes(contentId)) {
          likedAlbumIds.value = [contentId, ...likedAlbumIds.value];
        }
        break;
      case "artist":
        if (
          likedArtistsIds.value &&
          !likedArtistsIds.value.includes(contentId)
        ) {
          likedArtistsIds.value = [contentId, ...likedArtistsIds.value];
        }
        break;
      case "track":
        if (likedTrackIds.value && !likedTrackIds.value.includes(contentId)) {
          likedTrackIds.value = [contentId, ...likedTrackIds.value];
        }
        break;
    }
  };

  const applyContentUnliked = (contentType, contentId) => {
    switch (contentType) {
      case "album":
        if (likedAlbumIds.value) {
          likedAlbumIds.value = likedAlbumIds.value.filter(
            (id) => id !== contentId,
          );
        }
        break;
      case "artist":
        if (likedArtistsIds.value) {
          likedArtistsIds.value = likedArtistsIds.value.filter(
            (id) => id !== contentId,
          );
        }
        break;
      case "track":
        if (likedTrackIds.value) {
          likedTrackIds.value = likedTrackIds.value.filter(
            (id) => id !== contentId,
          );
        }
        break;
    }
  };

  const applySettingChanged = (setting) => {
    // Setting comes from sync events in tagged format: { key: "setting_key", value: settingValue }
    if (typeof setting === "object") {
      // Handle tagged format from sync events: { key: "...", value: ... }
      if ("key" in setting && "value" in setting) {
        settings.value = {
          ...settings.value,
          [setting.key]: normalizeSettingValue(setting.value),
        };
      } else {
        // Handle direct key-value pairs
        settings.value = { ...settings.value, ...normalizeSettings(setting) };
      }
    }
  };

  const applyPlaylistCreated = (playlistId, name) => {
    if (playlistsData.value) {
      const newPlaylist = {
        id: playlistId,
        name: name,
        tracks: [],
      };
      // Only add if not already present
      if (!playlistsData.value.by_id[playlistId]) {
        playlistsData.value.list = [newPlaylist, ...playlistsData.value.list];
        playlistsData.value.by_id[playlistId] = newPlaylist;
      }
    }
  };

  const applyPlaylistRenamed = (playlistId, name) => {
    if (playlistsData.value && playlistsData.value.by_id[playlistId]) {
      playlistsData.value.by_id[playlistId].name = name;
      playlistsData.value.list = playlistsData.value.list.map((p) =>
        p.id === playlistId ? { ...p, name } : p,
      );
    }
  };

  const applyPlaylistDeleted = (playlistId) => {
    if (playlistsData.value) {
      delete playlistsData.value.by_id[playlistId];
      playlistsData.value.list = playlistsData.value.list.filter(
        (p) => p.id !== playlistId,
      );
      if (playlistRefs[playlistId]) {
        delete playlistRefs[playlistId];
      }
    }
  };

  const applyPlaylistTracksUpdated = (playlistId, trackIds) => {
    if (playlistsData.value && playlistsData.value.by_id[playlistId]) {
      playlistsData.value.by_id[playlistId].tracks = trackIds;
    }
  };

  const applyPermissionGranted = (permission) => {
    if (!permissions.value.includes(permission)) {
      permissions.value = [...permissions.value, permission];
    }
  };

  const applyPermissionRevoked = (permission) => {
    permissions.value = permissions.value.filter((p) => p !== permission);
  };

  const applyPermissionsReset = (newPermissions) => {
    permissions.value = newPermissions;
  };

  const applyNotificationCreated = (notification) => {
    // Deduplicate by id, prepend new notification
    notifications.value = [
      notification,
      ...notifications.value.filter((n) => n.id !== notification.id),
    ];
  };

  const applyNotificationRead = (notificationId, readAt) => {
    notifications.value = notifications.value.map((n) =>
      n.id === notificationId ? { ...n, read_at: readAt } : n,
    );
  };

  // =====================================================
  // Download Request Sync Event Methods
  // =====================================================

  const applyDownloadRequestCreated = (payload) => {
    const newMap = new Map(downloadRequests.value);
    newMap.set(payload.content_id, {
      request_id: payload.request_id,
      content_id: payload.content_id,
      content_type: payload.content_type,
      content_name: payload.content_name,
      artist_name: payload.artist_name,
      queue_position: payload.queue_position,
      status: "PENDING",
    });
    downloadRequests.value = newMap;
  };

  const applyDownloadStatusChanged = (payload) => {
    const newMap = new Map(downloadRequests.value);
    const existing = newMap.get(payload.content_id) || {
      content_id: payload.content_id,
    };
    newMap.set(payload.content_id, {
      ...existing,
      request_id: payload.request_id,
      status: payload.status,
      queue_position: payload.queue_position ?? existing.queue_position,
      error_message: payload.error_message ?? existing.error_message,
    });
    downloadRequests.value = newMap;
  };

  const applyDownloadProgressUpdated = (payload) => {
    const newMap = new Map(downloadRequests.value);
    const existing = newMap.get(payload.content_id) || {
      content_id: payload.content_id,
    };
    newMap.set(payload.content_id, {
      ...existing,
      request_id: payload.request_id,
      progress: payload.progress,
    });
    downloadRequests.value = newMap;
  };

  const applyDownloadCompleted = (payload) => {
    const newMap = new Map(downloadRequests.value);
    const existing = newMap.get(payload.content_id) || {
      content_id: payload.content_id,
    };
    newMap.set(payload.content_id, {
      ...existing,
      request_id: payload.request_id,
      status: "COMPLETED",
    });
    downloadRequests.value = newMap;
  };

  const getDownloadRequest = (contentId) => {
    return downloadRequests.value.get(contentId) || null;
  };

  // =====================================================
  // Permission Check Helpers
  // =====================================================

  const hasPermission = (permission) => {
    return permissions.value.includes(permission);
  };

  const hasAnyAdminPermission = computed(() => {
    return ADMIN_PERMISSIONS.some((p) => permissions.value.includes(p));
  });

  const canManagePermissions = computed(() =>
    permissions.value.includes("ManagePermissions"),
  );
  const canViewAnalytics = computed(() =>
    permissions.value.includes("ViewAnalytics"),
  );
  const canServerAdmin = computed(() =>
    permissions.value.includes("ServerAdmin"),
  );
  const canRequestContent = computed(() =>
    permissions.value.includes("RequestContent"),
  );
  const unreadNotificationCount = computed(
    () => notifications.value.filter((n) => !n.read_at).length,
  );

  // =====================================================
  // Setter Methods for Full Sync
  // These methods set the full state from sync API response
  // =====================================================

  const setLikedAlbums = (albumIds) => {
    likedAlbumIds.value = albumIds;
  };

  const setLikedArtists = (artistIds) => {
    likedArtistsIds.value = artistIds;
  };

  const setLikedTracks = (trackIds) => {
    likedTrackIds.value = trackIds;
  };

  const setAllSettings = (newSettings) => {
    settings.value = normalizeSettings(newSettings);
  };

  const setPlaylists = (playlists) => {
    const by_id = {};
    playlists.forEach((playlist) => {
      by_id[playlist.id] = playlist;
    });
    playlistsData.value = {
      list: playlists,
      by_id: by_id,
    };
  };

  const setPermissions = (newPermissions) => {
    permissions.value = newPermissions;
  };

  const setServerFeatures = (features) => {
    serverFeatures.value = { proxy_streaming: false, ...(features || {}) };
  };

  const setNotifications = (notifs) => {
    notifications.value = notifs;
  };

  // Reset all state (for logout)
  const reset = () => {
    likedAlbumIds.value = null;
    likedArtistsIds.value = null;
    likedTrackIds.value = null;
    playlistsData.value = null;
    settings.value = {};
    pendingSettings.value = {};
    permissions.value = [];
    serverFeatures.value = { proxy_streaming: false };
    notifications.value = [];
    downloadRequests.value = new Map();
    isInitialized.value = false;
    isInitializing.value = false;
    // Clear playlist refs
    Object.keys(playlistRefs).forEach((key) => delete playlistRefs[key]);
  };

  return {
    // State
    likedAlbumIds,
    likedArtistsIds,
    likedTrackIds,
    playlistsData,
    settings,
    permissions,
    serverFeatures,
    notifications,
    downloadRequests,
    isInitialized,
    isInitializing,

    // Standard methods
    initialize,
    setAlbumIsLiked,
    setArtistIsLiked,
    setTrackIsLiked,
    createPlaylist,
    deletePlaylist,
    loadPlaylistData,
    updatePlaylistName,
    addTracksToPlaylist,
    removeTracksFromPlaylist,
    getPlaylistRef,
    putPlaylistRef,
    getSetting,
    setSetting,
    keepRadioOnQueueEdit,
    setKeepRadioOnQueueEdit,
    isSmartContinuationEnabled,
    setSmartContinuationEnabled,
    canUseProxyStreaming,
    isProxyModeEnabled,
    setProxyModeEnabled,
    isSettingPending,
    hasPendingSettings,
    retryPendingSettings,

    // Sync event apply methods
    applyContentLiked,
    applyContentUnliked,
    applySettingChanged,
    applyPlaylistCreated,
    applyPlaylistRenamed,
    applyPlaylistDeleted,
    applyPlaylistTracksUpdated,
    applyPermissionGranted,
    applyPermissionRevoked,
    applyPermissionsReset,
    applyNotificationCreated,
    applyNotificationRead,
    applyDownloadRequestCreated,
    applyDownloadStatusChanged,
    applyDownloadProgressUpdated,
    applyDownloadCompleted,
    getDownloadRequest,

    // Full sync setter methods
    setLikedAlbums,
    setLikedArtists,
    setLikedTracks,
    setAllSettings,
    setPlaylists,
    setPermissions,
    setServerFeatures,
    setNotifications,

    // Lifecycle
    reset,

    // Permission check helpers
    hasPermission,
    hasAnyAdminPermission,
    canManagePermissions,
    canViewAnalytics,
    canServerAdmin,
    canRequestContent,
    unreadNotificationCount,
  };
});
