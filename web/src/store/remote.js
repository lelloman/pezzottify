import { defineStore } from "pinia";
import axios from "axios";
import { getCsrfToken } from "@/services/csrf";
import { authorizationHeaderValue } from "@/services/authorization";

export const useRemoteStore = defineStore("remote", () => {
  const setBlockHttpCache = (value) => {
    if (value) {
      axios.defaults.headers.common["Cache-Control"] =
        "no-cache, no-store, must-revalidate";
      axios.defaults.headers.common["Pragma"] = "no-cache";
      axios.defaults.headers.common["Expires"] = "0";
    } else {
      delete axios.defaults.headers.common["Cache-Control"];
      delete axios.defaults.headers.common["Pragma"];
      delete axios.defaults.headers.common["Expires"];
    }
  };

  // User data fetching
  const fetchLikedAlbums = async () => {
    try {
      const response = await axios.get("/v1/user/liked/album");
      return response.data;
    } catch (error) {
      console.error("Failed to load liked albums:", error);
      return [];
    }
  };

  const fetchLikedArtists = async () => {
    try {
      const response = await axios.get("/v1/user/liked/artist");
      return response.data;
    } catch (error) {
      console.error("Failed to load liked artists:", error);
      return [];
    }
  };

  const fetchUserPlaylists = async () => {
    try {
      const response = await axios.get("/v1/user/playlists");
      return response.data;
    } catch (error) {
      console.error("Failed to load playlists:", error);
      return [];
    }
  };

  // Like/unlike operations
  const setAlbumLikeStatus = async (albumId, isLiked) => {
    try {
      if (isLiked) {
        await axios.post(`/v1/user/liked/album/${albumId}`);
      } else {
        await axios.delete(`/v1/user/liked/album/${albumId}`);
      }
      return true;
    } catch (error) {
      console.error("Failed to update album liked status:", error);
      return false;
    }
  };

  const setArtistLikeStatus = async (artistId, isLiked) => {
    try {
      if (isLiked) {
        await axios.post(`/v1/user/liked/artist/${artistId}`);
      } else {
        await axios.delete(`/v1/user/liked/artist/${artistId}`);
      }
      return true;
    } catch (error) {
      console.error("Failed to update artist liked status:", error);
      return false;
    }
  };

  const setTrackLikeStatus = async (trackId, isLiked) => {
    try {
      if (isLiked) {
        await axios.post(`/v1/user/liked/track/${trackId}`);
      } else {
        await axios.delete(`/v1/user/liked/track/${trackId}`);
      }
      return true;
    } catch (error) {
      console.error("Failed to update track liked status:", error);
      return false;
    }
  };

  // Playlist operations
  const fetchPlaylistData = async (playlistId) => {
    try {
      const response = await axios.get(`/v1/user/playlist/${playlistId}`);
      return response.data;
    } catch (error) {
      console.error("Failed to load playlist data:", error);
      return null;
    }
  };

  const createNewPlaylist = async (trackIds = []) => {
    try {
      const response = await axios.post("/v1/user/playlist", {
        name: "New Playlist",
        track_ids: trackIds,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to create new playlist:", error);
      return null;
    }
  };

  const deleteUserPlaylist = async (playlistId) => {
    try {
      await axios.delete(`/v1/user/playlist/${playlistId}`);
      return true;
    } catch (error) {
      console.error("Failed to delete playlist:", error);
      return false;
    }
  };

  const updatePlaylistName = async (playlistId, name) => {
    try {
      await axios.put(`/v1/user/playlist/${playlistId}`, {
        name: name,
      });
      return true;
    } catch (error) {
      console.error("Failed to update playlist name:", error);
      return false;
    }
  };

  const addTracksToPlaylist = async (playlistId, trackIds) => {
    try {
      await axios.put(`/v1/user/playlist/${playlistId}/add`, {
        tracks_ids: trackIds,
      });
      return true;
    } catch (error) {
      console.error("Failed to add tracks to playlist:", error);
      return false;
    }
  };

  const removeTracksFromPlaylist = async (playlistId, tracksPositions) => {
    try {
      await axios.put(`/v1/user/playlist/${playlistId}/remove`, {
        tracks_positions: tracksPositions,
      });
      return true;
    } catch (error) {
      console.error("Failed to remove tracks from playlist:", error);
      return false;
    }
  };

  // User settings operations
  const fetchUserSettings = async () => {
    try {
      const response = await axios.get("/v1/user/settings");
      return response.data.settings;
    } catch (error) {
      console.error("Failed to fetch user settings:", error);
      return {};
    }
  };

  const updateUserSettings = async (settings) => {
    try {
      // Convert from { key: value } format to server's expected format:
      // { settings: [{ key: "setting_key", value: settingValue }] }
      const settingsArray = Object.entries(settings).map(([key, value]) => ({
        key,
        value: value === "true" ? true : value === "false" ? false : value,
      }));
      await axios.put("/v1/user/settings", { settings: settingsArray });
      return true;
    } catch (error) {
      console.error("Failed to update user settings:", error);
      return false;
    }
  };

  // Track operations
  const fetchTrack = async (trackId) => {
    try {
      const response = await axios.get(`/v1/content/track/${trackId}`);
      return response.data;
    } catch (error) {
      console.error("Error fetching track data:", error);
      return null;
    }
  };

  const fetchResolvedTrack = async (trackId) => {
    try {
      const response = await axios.get(`/v1/content/track/${trackId}/resolved`);
      return response.data;
    } catch (error) {
      console.error("Error fetching resolved track data:", error);
      return null;
    }
  };

  // Album operations
  const fetchResolvedAlbum = async (albumId) => {
    try {
      const response = await axios.get(`/v1/content/album/${albumId}/resolved`);
      return response.data;
    } catch (error) {
      console.error("Error fetching album data:", error);
      return null;
    }
  };

  const fetchAlbum = async (albumId) => {
    try {
      const response = await axios.get(`/v1/content/album/${albumId}`);
      return response.data;
    } catch (error) {
      console.error("Error fetching album data:", error);
      return null;
    }
  };

  // Artist operations
  const fetchArtist = async (artistId) => {
    try {
      const response = await axios.get(`/v1/content/artist/${artistId}`);
      return response.data;
    } catch (error) {
      console.error("Error fetching artist data:", error);
      return null;
    }
  };

  const fetchArtistDiscography = async (
    artistId,
    { limit = 50, offset = 0, sort = "popularity", appears_on } = {},
  ) => {
    try {
      const params = { limit, offset, sort };
      if (appears_on) params.appears_on = true;
      const response = await axios.get(
        `/v1/content/artist/${artistId}/discography`,
        { params },
      );
      return response.data;
    } catch (error) {
      console.error("Error fetching artist albums:", error);
      return null;
    }
  };

  // Genre operations
  const fetchGenres = async () => {
    try {
      const response = await axios.get("/v1/content/genres");
      return response.data;
    } catch (error) {
      console.error("Error fetching genres:", error);
      return [];
    }
  };

  const fetchGenreTracks = async (genreName, limit = 20, offset = 0) => {
    try {
      const response = await axios.get(
        `/v1/content/genre/${encodeURIComponent(genreName)}/tracks`,
        { params: { limit, offset } },
      );
      return response.data;
    } catch (error) {
      console.error("Error fetching genre tracks:", error);
      return null;
    }
  };

  const fetchGenreRadio = async (genreName, count = 50, signal) => {
    try {
      const response = await axios.get(
        `/v1/content/genre/${encodeURIComponent(genreName)}/radio`,
        { params: { count }, signal, timeout: 60000 },
      );
      return response.data;
    } catch (error) {
      console.error("Error fetching genre radio:", error);
      throw error;
    }
  };

  const fetchWorkVersions = async (workId, signal) => {
    const tracks = [];
    let offset = 0;
    while (true) {
      const { data } = await axios.get(
        `/v1/content/work/${encodeURIComponent(workId)}`,
        { params: { limit: 100, offset }, signal, timeout: 60000 },
      );
      tracks.push(...data.tracks.map((entry) => entry.track));
      if (!data.has_more) return tracks;
      if (!Number.isInteger(data.next_offset) || data.next_offset <= offset) {
        throw new Error("Work pagination did not advance");
      }
      offset = data.next_offset;
    }
  };

  const fetchArtistGreatestHits = async (artistId, signal) => {
    const response = await axios.get(
      `/v1/content/artist/${encodeURIComponent(artistId)}/greatest-hits`,
      { signal, timeout: 60000 },
    );
    return response.data.track_ids;
  };

  const fetchRadioContinuation = async (
    context,
    trackIds,
    excludeTrackIds,
    signal,
  ) => {
    const response = await axios.post(
      "/v1/content/radio/continue",
      {
        source: context.source,
        seed: context.seed,
        settings: context.settings,
        context_track_ids: trackIds.slice(-10),
        exclude_track_ids: excludeTrackIds,
        count: 10,
      },
      { signal, timeout: 20000 },
    );
    return response.data.track_ids;
  };

  // `request` is built by utils/gravity.buildContinuationRequest. Returns the
  // recommended ids plus the server's steering diagnostics (everything but track_ids).
  // Steering concepts (genres, instruments, moods, eras) usable in destination mixes.
  const fetchConcepts = async ({ q, family, limit = 500 } = {}, signal) => {
    const params = { limit };
    if (q) params.q = q;
    if (family) params.family = family;
    const response = await axios.get("/v1/content/concepts", {
      params,
      signal,
      timeout: 20000,
    });
    return response.data?.concepts || [];
  };

  const getTrackLyrics = async (id, signal) => {
    const response = await axios.get(
      `/v1/content/track/${encodeURIComponent(id)}/lyrics`,
      { signal, timeout: 20000 },
    );
    return response.data;
  };

  const downloadLyrics = async (entityType, id) => {
    const response = await axios.post(
      `/v1/content/lyrics/${encodeURIComponent(entityType)}/${encodeURIComponent(id)}/download`,
      {},
      { timeout: 20000 },
    );
    return response.data;
  };

  const fetchContinuationRecommendations = async (request) => {
    try {
      const response = await axios.post(
        "/v1/content/recommendations/continuation",
        request,
        { timeout: 20000 },
      );
      const { track_ids: trackIds, ...diagnostics } = response.data || {};
      return {
        trackIds: trackIds || [],
        diagnostics: Object.keys(diagnostics).length ? diagnostics : null,
      };
    } catch (error) {
      console.error("Error fetching continuation recommendations:", error);
      return { trackIds: [], diagnostics: null };
    }
  };

  const fetchRadioTrackIds = async (
    entityType,
    entityId,
    count = 50,
    signal,
  ) => {
    try {
      const response = await axios.get(
        `/v1/content/radio/${encodeURIComponent(entityType)}/${encodeURIComponent(entityId)}`,
        { params: { count }, signal, timeout: 60000 },
      );
      return response.data.track_ids || [];
    } catch (error) {
      console.error("Error fetching radio tracks:", error);
      throw error;
    }
  };

  const fetchRadioOptions = async () => {
    try {
      const response = await axios.get("/v1/content/radio/options");
      return response.data;
    } catch (error) {
      console.error("Error fetching radio options:", error);
      return null;
    }
  };

  const buildRadioTrackIds = async (request, signal) => {
    try {
      const response = await axios.post("/v1/content/radio/build", request, {
        signal,
        timeout: 60000,
      });
      return response.data.track_ids || [];
    } catch (error) {
      console.error("Error building radio tracks:", error);
      throw error;
    }
  };

  // Impression tracking (for popularity scoring)
  const recordImpression = async (itemType, itemId) => {
    try {
      await axios.post("/v1/user/impression", {
        item_type: itemType,
        item_id: itemId,
      });
    } catch (error) {
      // Silent fail - impression tracking is non-critical
      console.debug("Failed to record impression:", error);
    }
  };

  // Notification operations
  const markNotificationRead = async (notificationId) => {
    try {
      await axios.post(`/v1/user/notifications/${notificationId}/read`);
      return true;
    } catch (error) {
      console.error("Failed to mark notification as read:", error);
      return false;
    }
  };

  // Sync API operations
  const fetchSyncState = async () => {
    try {
      const response = await axios.get("/v1/sync/state");
      return response.data;
    } catch (error) {
      console.error("Error fetching sync state:", error);
      throw error;
    }
  };

  const fetchSyncEvents = async (since) => {
    try {
      const response = await axios.get("/v1/sync/events", {
        params: { since },
      });
      return response.data;
    } catch (error) {
      // Return error info for 410 Gone handling
      if (error.response && error.response.status === 410) {
        return { error: "events_pruned", status: 410 };
      }
      console.error("Error fetching sync events:", error);
      throw error;
    }
  };

  // =====================================================
  // Admin API - User Management (ManagePermissions)
  // =====================================================

  const fetchAdminUsers = async () => {
    try {
      console.log("Fetching admin users...");
      const response = await axios.get("/v1/admin/users");
      console.log("Admin users response:", response.data);
      return response.data;
    } catch (error) {
      console.error("Failed to fetch users:", error);
      if (error.response) {
        console.error("Response status:", error.response.status);
        console.error("Response data:", error.response.data);
      }
      return null;
    }
  };

  const createUser = async (userHandle) => {
    try {
      const response = await axios.post("/v1/admin/users", {
        user_handle: userHandle,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to create user:", error);
      if (error.response?.status === 409) {
        return { error: "User handle already exists" };
      }
      return { error: "Failed to create user" };
    }
  };

  const deleteUser = async (userHandle) => {
    try {
      await axios.delete(`/v1/admin/users/${userHandle}`);
      return { success: true };
    } catch (error) {
      console.error("Failed to delete user:", error);
      if (error.response?.status === 400) {
        return { error: "Cannot delete your own account" };
      }
      return { error: "Failed to delete user" };
    }
  };

  const fetchUserRoles = async (userHandle) => {
    try {
      const response = await axios.get(`/v1/admin/users/${userHandle}/roles`);
      return response.data;
    } catch (error) {
      console.error("Failed to fetch user roles:", error);
      return null;
    }
  };

  const addUserRole = async (userHandle, role) => {
    try {
      await axios.post(`/v1/admin/users/${userHandle}/roles`, { role });
      return true;
    } catch (error) {
      console.error("Failed to add user role:", error);
      return false;
    }
  };

  const removeUserRole = async (userHandle, role) => {
    try {
      await axios.delete(`/v1/admin/users/${userHandle}/roles/${role}`);
      return true;
    } catch (error) {
      console.error("Failed to remove user role:", error);
      return false;
    }
  };

  const fetchUserPermissions = async (userHandle) => {
    try {
      const response = await axios.get(
        `/v1/admin/users/${userHandle}/permissions`,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch user permissions:", error);
      return null;
    }
  };

  const grantPermission = async (
    userHandle,
    permission,
    durationSeconds = null,
    countdown = null,
  ) => {
    try {
      const body = { permission };
      if (durationSeconds !== null) body.duration_seconds = durationSeconds;
      if (countdown !== null) body.countdown = countdown;
      const response = await axios.post(
        `/v1/admin/users/${userHandle}/permissions`,
        body,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to grant permission:", error);
      return null;
    }
  };

  const revokePermission = async (permissionId) => {
    try {
      await axios.delete(`/v1/admin/permissions/${permissionId}`);
      return true;
    } catch (error) {
      console.error("Failed to revoke permission:", error);
      return false;
    }
  };

  const fetchUserCredentialsStatus = async (userHandle) => {
    try {
      const response = await axios.get(
        `/v1/admin/users/${userHandle}/credentials`,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch user credentials status:", error);
      return null;
    }
  };

  const setUserPassword = async (userHandle, password) => {
    try {
      await axios.put(`/v1/admin/users/${userHandle}/password`, { password });
      return { success: true };
    } catch (error) {
      console.error("Failed to set user password:", error);
      return { error: "Failed to set password" };
    }
  };

  const deleteUserPassword = async (userHandle) => {
    try {
      await axios.delete(`/v1/admin/users/${userHandle}/password`);
      return { success: true };
    } catch (error) {
      console.error("Failed to delete user password:", error);
      return { error: "Failed to delete password" };
    }
  };

  // =====================================================
  // Admin API - Analytics (ViewAnalytics)
  // =====================================================

  const fetchDailyListening = async (startDate = null, endDate = null) => {
    try {
      const params = {};
      if (startDate) params.start_date = startDate;
      if (endDate) params.end_date = endDate;
      const response = await axios.get("/v1/admin/listening/daily", { params });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch daily listening stats:", error);
      return null;
    }
  };

  const fetchTopTracks = async (
    startDate = null,
    endDate = null,
    limit = 50,
  ) => {
    try {
      const params = { limit };
      if (startDate) params.start_date = startDate;
      if (endDate) params.end_date = endDate;
      const response = await axios.get("/v1/admin/listening/top-tracks", {
        params,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch top tracks:", error);
      return null;
    }
  };

  const fetchTrackStats = async (trackId, startDate = null, endDate = null) => {
    try {
      const params = {};
      if (startDate) params.start_date = startDate;
      if (endDate) params.end_date = endDate;
      const response = await axios.get(`/v1/admin/listening/track/${trackId}`, {
        params,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch track stats:", error);
      return null;
    }
  };

  const fetchUserListeningSummary = async (
    userHandle,
    startDate = null,
    endDate = null,
  ) => {
    try {
      const params = {};
      if (startDate) params.start_date = startDate;
      if (endDate) params.end_date = endDate;
      const response = await axios.get(
        `/v1/admin/listening/users/${userHandle}/summary`,
        { params },
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch user listening summary:", error);
      return null;
    }
  };

  const fetchOnlineUsers = async () => {
    try {
      const response = await axios.get("/v1/admin/online-users");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch online users:", error);
      return null;
    }
  };

  // =====================================================
  // Admin API - Server Control (ServerAdmin)
  // =====================================================

  const rebootServer = async () => {
    try {
      await axios.post("/v1/admin/reboot");
      return true;
    } catch (error) {
      console.error("Failed to reboot server:", error);
      return false;
    }
  };

  const fetchMaintenance = async () => {
    try {
      const response = await axios.get("/v1/admin/maintenance");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch maintenance mode:", error);
      return null;
    }
  };

  const updateMaintenance = async (config) => {
    try {
      const response = await axios.put("/v1/admin/maintenance", config);
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to update maintenance mode:", error);
      return {
        error:
          error.response?.data?.error || "Failed to update maintenance mode",
      };
    }
  };

  const fetchStorageReport = async () => {
    try {
      const response = await axios.get("/v1/admin/storage");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch storage report:", error);
      return null;
    }
  };

  const fetchBackgroundJobs = async () => {
    try {
      const response = await axios.get("/v1/admin/jobs");
      return response.data.jobs;
    } catch (error) {
      console.error("Failed to fetch background jobs:", error);
      return null;
    }
  };

  const fetchAudioEmbeddingCoverage = async () => {
    try {
      const response = await axios.get("/v1/admin/embeddings/coverage");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch audio embedding coverage:", error);
      return null;
    }
  };

  const fetchPushRegistrations = async () => {
    try {
      const response = await axios.get("/v1/admin/push/registrations");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch push registrations:", error);
      return null;
    }
  };

  // Resolves to { outcome: "delivered" | "gone" | "failed", detail } or { error }.
  const sendTestPushNotification = async (
    registrationId,
    { title, body } = {},
  ) => {
    try {
      const response = await axios.post(
        `/v1/admin/push/registrations/${encodeURIComponent(registrationId)}/test`,
        { title: title || null, body: body || null },
      );
      return response.data;
    } catch (error) {
      console.error("Failed to send test push notification:", error);
      return {
        error:
          error.response?.data?.message || "Failed to send test notification",
      };
    }
  };

  const triggerBackgroundJob = async (jobId, params = null) => {
    try {
      const body = params ? { params } : {};
      const response = await axios.post(
        `/v1/admin/jobs/${jobId}/trigger`,
        body,
      );
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to trigger background job:", error);
      if (error.response?.status === 404) {
        return { error: "Job not found" };
      }
      if (error.response?.status === 409) {
        return { error: "Job is already running" };
      }
      return { error: error.response?.data?.error || "Failed to trigger job" };
    }
  };

  const cancelBackgroundJob = async (jobId) => {
    try {
      const response = await axios.post(`/v1/admin/jobs/${jobId}/cancel`);
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to cancel background job:", error);
      if (error.response?.status === 404) {
        return { error: "Job not found" };
      }
      if (error.response?.status === 409) {
        return { error: "Job is not running" };
      }
      return { error: error.response?.data?.error || "Failed to cancel job" };
    }
  };

  const fetchJobAuditLog = async (limit = 50, offset = 0) => {
    try {
      const response = await axios.get("/v1/admin/jobs/audit", {
        params: { limit, offset },
      });
      return response.data.entries;
    } catch (error) {
      console.error("Failed to fetch job audit log:", error);
      return null;
    }
  };

  const fetchJobAuditLogByJob = async (jobId, limit = 50, offset = 0) => {
    try {
      const response = await axios.get(`/v1/admin/jobs/${jobId}/audit`, {
        params: { limit, offset },
      });
      return response.data.entries;
    } catch (error) {
      console.error("Failed to fetch job audit log:", error);
      return null;
    }
  };

  const fetchRelevanceFilter = async () => {
    try {
      const response = await axios.get("/v1/admin/search/relevance-filter");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch relevance filter:", error);
      return null;
    }
  };

  const updateRelevanceFilter = async (config) => {
    try {
      await axios.put("/v1/admin/search/relevance-filter", config);
      return { success: true };
    } catch (error) {
      console.error("Failed to update relevance filter:", error);
      return {
        error: error.response?.data?.error || "Failed to update filter",
      };
    }
  };

  // =====================================================
  // User Download API
  // =====================================================

  const fetchDownloadLimits = async () => {
    try {
      const response = await axios.get("/v1/download/limits");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download limits:", error);
      return null;
    }
  };

  const fetchMyDownloadRequests = async (limit = 100, offset = 0) => {
    try {
      const response = await axios.get("/v1/download/my-requests", {
        params: { limit, offset },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch my download requests:", error);
      return null;
    }
  };

  const fetchDownloadStatus = async () => {
    try {
      const response = await axios.get("/v1/download/status");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download status:", error);
      return null;
    }
  };

  const requestTrackDownload = async (trackId) => {
    try {
      const response = await axios.post("/v1/download/request/track", {
        track_id: trackId,
      });
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to request track download:", error);
      if (error.response?.data) {
        return { error: error.response.data };
      }
      return { error: "Failed to request download" };
    }
  };

  // =====================================================
  // Admin API - Download Manager (DownloadManagerAdmin)
  // =====================================================

  const fetchDownloadStats = async () => {
    try {
      const response = await axios.get("/v1/download/admin/stats");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download stats:", error);
      return null;
    }
  };

  const fetchProxyDownloadStatus = async () => {
    try {
      const response = await axios.get("/v1/download/admin/proxy");
      return response.data;
    } catch (error) {
      console.error("Failed to fetch proxy download status:", error);
      return null;
    }
  };

  const fetchDownloadQueue = async () => {
    try {
      // Fetch non-completed requests (includes both parent items and standalone tracks)
      const response = await axios.get("/v1/download/admin/requests", {
        params: {
          limit: 200,
          offset: 0,
          exclude_completed: true,
          top_level_only: false,
        },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download queue:", error);
      return null;
    }
  };

  const fetchDownloadCompleted = async (limit = 100, offset = 0) => {
    try {
      // Fetch top-level completed requests
      const response = await axios.get("/v1/download/admin/requests", {
        params: { limit, offset, status: "COMPLETED", top_level_only: true },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch completed downloads:", error);
      return null;
    }
  };

  const fetchFailedDownloads = async (limit = 50, offset = 0) => {
    try {
      // Fetch top-level failed requests
      const response = await axios.get("/v1/download/admin/requests", {
        params: { limit, offset, status: "FAILED", top_level_only: true },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch failed downloads:", error);
      return null;
    }
  };

  const fetchDownloadActivity = async (limit = 50) => {
    try {
      const response = await axios.get("/v1/download/admin/activity", {
        params: { limit },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download activity:", error);
      return null;
    }
  };

  /**
   * Fetch aggregated download statistics over time.
   * @param {string} period - "hourly" (48h), "daily" (30d), or "weekly" (12w). Default: daily
   * @param {number|null} since - Optional custom start time (unix timestamp)
   * @param {number|null} until - Optional custom end time (unix timestamp)
   * @returns {Object|null} Stats history with entries and totals, or null on error
   */
  const fetchDownloadStatsHistory = async (
    period = "daily",
    since = null,
    until = null,
  ) => {
    try {
      const params = { period };
      if (since !== null) params.since = since;
      if (until !== null) params.until = until;
      const response = await axios.get("/v1/download/admin/stats/history", {
        params,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download stats history:", error);
      return null;
    }
  };

  const fetchDownloadRequests = async (limit = 100, offset = 0) => {
    try {
      const response = await axios.get("/v1/download/admin/requests", {
        params: { limit, offset },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download requests:", error);
      return null;
    }
  };

  const fetchDownloadAuditLog = async (limit = 100, offset = 0) => {
    try {
      const response = await axios.get("/v1/download/admin/audit", {
        params: { limit, offset },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch download audit log:", error);
      return null;
    }
  };

  const fetchDownloadAuditForItem = async (itemId) => {
    try {
      const response = await axios.get(
        `/v1/download/admin/audit/item/${itemId}`,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch audit for item:", error);
      return null;
    }
  };

  const fetchDownloadAuditForUser = async (userId) => {
    try {
      const response = await axios.get(
        `/v1/download/admin/audit/user/${userId}`,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch audit for user:", error);
      return null;
    }
  };

  const retryDownload = async (itemId, force = false) => {
    try {
      const response = await axios.post(
        `/v1/download/admin/retry/${itemId}`,
        null,
        {
          params: { force },
        },
      );
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to retry download:", error);
      if (error.response?.status === 400) {
        return { error: error.response.data || "Item not eligible for retry" };
      }
      if (error.response?.status === 404) {
        return { error: "Item not found" };
      }
      return { error: "Failed to retry download" };
    }
  };

  const deleteDownloadRequest = async (itemId) => {
    try {
      await axios.delete(`/v1/download/admin/request/${itemId}`);
      return { success: true };
    } catch (error) {
      console.error("Failed to delete download request:", error);
      if (error.response?.status === 400) {
        return { error: error.response.data || "Cannot delete item" };
      }
      if (error.response?.status === 404) {
        return { error: "Item not found" };
      }
      return { error: "Failed to delete download request" };
    }
  };

  const requestAlbumDownload = async (albumId, albumName, artistName) => {
    try {
      const response = await axios.post("/v1/download/request/album", {
        album_id: albumId,
        album_name: albumName,
        artist_name: artistName,
      });
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to request album download:", error);
      if (error.response?.data) {
        return { error: error.response.data };
      }
      return { error: "Failed to request download" };
    }
  };

  // =====================================================
  // Admin API - Changelog Batches (EditCatalog)
  // =====================================================

  const fetchChangelogBatches = async (isOpen = null) => {
    try {
      const params = {};
      if (isOpen !== null) params.is_open = isOpen;
      const response = await axios.get("/v1/admin/changelog/batches", {
        params,
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch changelog batches:", error);
      return null;
    }
  };

  const fetchChangelogBatch = async (batchId) => {
    try {
      const response = await axios.get(`/v1/admin/changelog/batch/${batchId}`);
      return response.data;
    } catch (error) {
      console.error("Failed to fetch changelog batch:", error);
      return null;
    }
  };

  const createChangelogBatch = async (name, description = null) => {
    try {
      const body = { name };
      if (description) body.description = description;
      const response = await axios.post("/v1/admin/changelog/batch", body);
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to create changelog batch:", error);
      if (error.response?.status === 409) {
        return { error: "A batch is already open. Close it first." };
      }
      return { error: "Failed to create batch" };
    }
  };

  const closeChangelogBatch = async (batchId) => {
    try {
      const response = await axios.post(
        `/v1/admin/changelog/batch/${batchId}/close`,
      );
      return { success: true, data: response.data };
    } catch (error) {
      console.error("Failed to close changelog batch:", error);
      if (error.response?.status === 400) {
        return { error: "Batch is already closed" };
      }
      if (error.response?.status === 404) {
        return { error: "Batch not found" };
      }
      return { error: "Failed to close batch" };
    }
  };

  const deleteChangelogBatch = async (batchId) => {
    try {
      await axios.delete(`/v1/admin/changelog/batch/${batchId}`);
      return { success: true };
    } catch (error) {
      console.error("Failed to delete changelog batch:", error);
      if (error.response?.status === 400) {
        return {
          error:
            "Cannot delete batch with changes. Only empty batches can be deleted.",
        };
      }
      if (error.response?.status === 404) {
        return { error: "Batch not found" };
      }
      return { error: "Failed to delete batch" };
    }
  };

  const fetchChangelogBatchChanges = async (batchId) => {
    try {
      const response = await axios.get(
        `/v1/admin/changelog/batch/${batchId}/changes`,
      );
      return response.data;
    } catch (error) {
      console.error("Failed to fetch batch changes:", error);
      return null;
    }
  };

  // =====================================================
  // Admin API - Bug Reports (ServerAdmin)
  // =====================================================

  const fetchBugReports = async (limit = 50, offset = 0) => {
    try {
      const response = await axios.get("/v1/admin/bug-reports", {
        params: { limit, offset },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch bug reports:", error);
      return null;
    }
  };

  const getBugReport = async (id) => {
    try {
      const response = await axios.get(`/v1/admin/bug-report/${id}`);
      return response.data;
    } catch (error) {
      console.error("Failed to get bug report:", error);
      return null;
    }
  };

  const deleteBugReport = async (id) => {
    try {
      await axios.delete(`/v1/admin/bug-report/${id}`);
      return { success: true };
    } catch (error) {
      console.error("Failed to delete bug report:", error);
      if (error.response?.status === 404) {
        return { error: "Bug report not found" };
      }
      return { error: "Failed to delete bug report" };
    }
  };

  // =====================================================
  // Admin API - Ingestion (EditCatalog)
  // =====================================================

  /**
   * Upload a file for ingestion with progress tracking.
   * @param {File} file - The file to upload
   * @param {string|null} contextType - Optional context type (e.g., "download_request")
   * @param {string|null} contextId - Optional context ID
   * @param {function|null} onProgress - Optional callback (progress: number 0-100) => void
   * @returns {Promise<{job_id?: string, error?: string}>}
   */
  const uploadIngestionFile = async (
    file,
    contextType = null,
    contextId = null,
    onProgress = null,
  ) => {
    const formData = new FormData();
    formData.append("file", file);
    if (contextType) formData.append("context_type", contextType);
    if (contextId) formData.append("context_id", contextId);

    const { getIdToken } = await import("@/services/oidc");
    const idToken = await getIdToken();

    return new Promise((resolve) => {
      const xhr = new XMLHttpRequest();

      // Track upload progress
      if (onProgress) {
        xhr.upload.onprogress = (event) => {
          if (event.lengthComputable) {
            const percent = Math.round((event.loaded / event.total) * 100);
            onProgress(percent);
          }
        };
      }

      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            const result = JSON.parse(xhr.responseText);
            resolve(result);
          } catch {
            resolve({ error: "Invalid response from server" });
          }
        } else {
          try {
            const errorData = JSON.parse(xhr.responseText);
            resolve({
              error: errorData.error || `Upload failed: ${xhr.status}`,
            });
          } catch {
            resolve({ error: `Upload failed: ${xhr.status}` });
          }
        }
      };

      xhr.onerror = () => {
        console.error("Failed to upload file for ingestion: Network error");
        resolve({ error: "Network error during upload" });
      };

      xhr.ontimeout = () => {
        console.error("Failed to upload file for ingestion: Timeout");
        resolve({ error: "Upload timed out" });
      };

      xhr.open("POST", "/v1/ingestion/upload");
      if (idToken) {
        xhr.setRequestHeader(
          "Authorization",
          authorizationHeaderValue(idToken),
        );
      }
      const csrfToken = getCsrfToken();
      if (csrfToken) {
        xhr.setRequestHeader("X-CSRF-Token", csrfToken);
      }
      xhr.send(formData);
    });
  };

  const fetchIngestionMyJobs = async (limit = 50) => {
    try {
      const response = await axios.get("/v1/ingestion/my-jobs", {
        params: { limit },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch ingestion jobs:", error);
      return null;
    }
  };

  const fetchIngestionJob = async (jobId) => {
    try {
      const response = await axios.get(`/v1/ingestion/job/${jobId}`);
      return response.data;
    } catch (error) {
      console.error("Failed to fetch ingestion job:", error);
      return null;
    }
  };

  const processIngestionJob = async (jobId) => {
    try {
      const response = await axios.post(`/v1/ingestion/job/${jobId}/process`);
      return response.data;
    } catch (error) {
      console.error("Failed to process ingestion job:", error);
      return { error: error.response?.data?.error || "Failed to process job" };
    }
  };

  const convertIngestionJob = async (jobId) => {
    try {
      const response = await axios.post(`/v1/ingestion/job/${jobId}/convert`);
      return response.data;
    } catch (error) {
      console.error("Failed to convert ingestion job:", error);
      return { error: error.response?.data?.error || "Failed to convert job" };
    }
  };

  const deleteIngestionJob = async (jobId) => {
    try {
      const response = await axios.delete(`/v1/ingestion/job/${jobId}`);
      return response.data;
    } catch (error) {
      console.error("Failed to delete ingestion job:", error);
      return { error: error.response?.data?.error || "Failed to delete job" };
    }
  };

  const fetchIngestionReviews = async (limit = 50) => {
    try {
      const response = await axios.get("/v1/ingestion/reviews", {
        params: { limit },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch ingestion reviews:", error);
      return null;
    }
  };

  const resolveIngestionReview = async (jobId, selectedOption) => {
    try {
      const response = await axios.post(
        `/v1/ingestion/review/${jobId}/resolve`,
        {
          selected_option: selectedOption,
        },
      );
      return response.data;
    } catch (error) {
      console.error("Failed to resolve ingestion review:", error);
      return {
        error: error.response?.data?.error || "Failed to resolve review",
      };
    }
  };

  const fetchIngestionAdminJobs = async (limit = 50) => {
    try {
      const response = await axios.get("/v1/ingestion/admin/jobs", {
        params: { limit },
      });
      return response.data;
    } catch (error) {
      console.error("Failed to fetch admin ingestion jobs:", error);
      return null;
    }
  };

  /**
   * Fetch detailed job information including files, candidates, and review.
   * @param {string} jobId - Job ID
   * @returns {Object|null} Job details or null on error
   */
  const fetchIngestionJobDetails = async (jobId) => {
    try {
      const response = await axios.get(`/v1/ingestion/job/${jobId}/details`);
      return response.data;
    } catch (error) {
      console.error("Failed to fetch ingestion job details:", error);
      return null;
    }
  };

  return {
    setBlockHttpCache,
    fetchLikedAlbums,
    fetchLikedArtists,
    fetchUserPlaylists,
    setAlbumLikeStatus,
    setArtistLikeStatus,
    setTrackLikeStatus,
    fetchPlaylistData,
    createNewPlaylist,
    deleteUserPlaylist,
    updatePlaylistName,
    addTracksToPlaylist,
    removeTracksFromPlaylist,
    fetchUserSettings,
    updateUserSettings,
    fetchTrack,
    fetchResolvedTrack,
    fetchResolvedAlbum,
    fetchAlbum,
    fetchArtist,
    fetchArtistDiscography,
    fetchGenres,
    fetchGenreTracks,
    fetchGenreRadio,
    fetchContinuationRecommendations,
    downloadLyrics,
    getTrackLyrics,
    fetchConcepts,
    fetchArtistGreatestHits,
    fetchWorkVersions,
    fetchRadioContinuation,
    fetchRadioTrackIds,
    fetchRadioOptions,
    buildRadioTrackIds,
    recordImpression,
    // Notifications
    markNotificationRead,
    // Sync API
    fetchSyncState,
    fetchSyncEvents,
    // Admin API - User Management
    fetchAdminUsers,
    createUser,
    deleteUser,
    fetchUserRoles,
    addUserRole,
    removeUserRole,
    fetchUserPermissions,
    grantPermission,
    revokePermission,
    fetchUserCredentialsStatus,
    setUserPassword,
    deleteUserPassword,
    // Admin API - Analytics
    fetchDailyListening,
    fetchTopTracks,
    fetchTrackStats,
    fetchUserListeningSummary,
    fetchOnlineUsers,
    // Admin API - Server Control
    rebootServer,
    fetchMaintenance,
    updateMaintenance,
    fetchStorageReport,
    fetchBackgroundJobs,
    fetchAudioEmbeddingCoverage,
    fetchPushRegistrations,
    sendTestPushNotification,
    triggerBackgroundJob,
    cancelBackgroundJob,
    fetchJobAuditLog,
    fetchJobAuditLogByJob,
    fetchRelevanceFilter,
    updateRelevanceFilter,
    // User Download API
    fetchDownloadLimits,
    fetchMyDownloadRequests,
    fetchDownloadStatus,
    requestTrackDownload,
    // Admin API - Download Manager
    fetchDownloadStats,
    fetchProxyDownloadStatus,
    fetchDownloadQueue,
    fetchDownloadCompleted,
    fetchFailedDownloads,
    fetchDownloadActivity,
    fetchDownloadStatsHistory,
    fetchDownloadRequests,
    fetchDownloadAuditLog,
    fetchDownloadAuditForItem,
    fetchDownloadAuditForUser,
    retryDownload,
    deleteDownloadRequest,
    requestAlbumDownload,
    // Admin API - Changelog Batches
    fetchChangelogBatches,
    fetchChangelogBatch,
    createChangelogBatch,
    closeChangelogBatch,
    deleteChangelogBatch,
    fetchChangelogBatchChanges,
    // Admin API - Bug Reports
    fetchBugReports,
    getBugReport,
    deleteBugReport,
    // Admin API - Ingestion
    uploadIngestionFile,
    fetchIngestionMyJobs,
    fetchIngestionJob,
    fetchIngestionJobDetails,
    processIngestionJob,
    convertIngestionJob,
    deleteIngestionJob,
    fetchIngestionReviews,
    resolveIngestionReview,
    fetchIngestionAdminJobs,
  };
});
