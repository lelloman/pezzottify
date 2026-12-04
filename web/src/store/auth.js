import { defineStore } from "pinia";
import axios from "axios";
import * as ws from "../services/websocket";
import * as oidc from "../services/oidc";
import { useSyncStore } from "./sync";
import { usePlaybackSessionStore } from "./playbackSession";

export const useAuthStore = defineStore("auth", {
  state: () => ({
    user: null,
    sessionChecked: false,
    sessionError: false,
  }),
  getters: {
    isAuthenticated: (state) => !!state.user,
  },
  actions: {
    /**
     * Initiate OIDC login flow.
     * Redirects the browser to the OIDC provider.
     * Passes last used username as login hint if available.
     */
    async loginWithOidc() {
      const loginHint = oidc.getLastUsername();
      await oidc.login(loginHint);
    },

    /**
     * Handle OIDC callback after redirect from provider.
     * Called from the callback route.
     */
    async handleOidcCallback() {
      try {
        const user = await oidc.handleCallback();
        if (user) {
          // Verify the session with the backend
          return await this.checkSession();
        }
        return false;
      } catch (error) {
        console.error("OIDC callback failed:", error);
        return false;
      }
    },

    /**
     * Check if the user has a valid session.
     * Supports both OIDC tokens and password-based cookie sessions.
     */
    async checkSession() {
      this.sessionError = false;
      try {
        // If user is already set (e.g., from password login), just verify with backend
        // Also try session endpoint even without OIDC tokens (cookie-based auth)
        const response = await axios.get("/v1/auth/session");
        if (localStorage.getItem('ai_chat_owner') !== response.data.user_handle) {
          const { useChatStore } = await import('./chat');
          useChatStore().resetSession();
        const { useFeedbackStore } = await import("./feedback");
        await useFeedbackStore().account(null);
          localStorage.setItem('ai_chat_owner', response.data.user_handle);
        }
        const { useFeedbackStore } = await import("./feedback");
        if (this.user?.handle !== response.data.user_handle) await useFeedbackStore().account(response.data.user_handle);
        this.user = {
          handle: response.data.user_handle,
          permissions: response.data.permissions,
        };
        this.sessionChecked = true;

        // Connect to WebSocket after confirming session
        const syncStore = useSyncStore();
        ws.registerHandler("sync", syncStore.handleSyncMessage);

        const playbackSessionStore = usePlaybackSessionStore();
        ws.registerHandler("playback", (type, payload) =>
          playbackSessionStore.handleMessage(type, payload),
        );

        // Wire up playback session store <-> playback store before the
        // socket opens, so commands arriving early are not dropped.
        const { usePlaybackStore } = await import("./playback");
        const playbackStore = usePlaybackStore();
        playbackSessionStore.setPlaybackStore(playbackStore);
        playbackStore.setSessionStore(playbackSessionStore);

        // The socket authenticates with the session cookie, which only the
        // session endpoint rewrites. Token refreshes elsewhere leave it stale,
        // so refresh it before every reconnect.
        ws.setReconnectPreparer(() => axios.get("/v1/auth/session"));
        ws.connect();
        playbackSessionStore.initialize();

        // Announce persisted playback state (e.g. after page refresh)
        if (playbackStore.currentTrackId) {
          playbackSessionStore.notifyPlaybackStarted();
        }

        return true;
      } catch (error) {
        if (![401, 403].includes(error?.response?.status)) {
          this.sessionError = true;
          throw error;
        }
        // 401/403 means no valid session
        console.debug("Session check failed:", error?.response?.status);
        const { useChatStore } = await import('./chat');
        useChatStore().resetSession();
        const { useFeedbackStore } = await import("./feedback");
        await useFeedbackStore().account(null);
        localStorage.removeItem('ai_chat_owner');
        this.user = null;
        this.sessionChecked = true;
        return false;
      }
    },

    /**
     * Attempt to refresh tokens.
     * Returns true if refresh was successful.
     */
    async refreshTokens() {
      try {
        const newUser = await oidc.refreshTokens();
        if (newUser) {
          // Verify the new session with the backend
          return await this.checkSession();
        }
        return false;
      } catch (error) {
        console.error("Token refresh failed:", error);
        return false;
      }
    },

    async logout() {
      // Stop AI work and its separate authenticated MCP socket before switching accounts.
      const { useChatStore } = await import('./chat');
      useChatStore().resetSession();
      const { useFeedbackStore } = await import("./feedback");
      await useFeedbackStore().account(null);
      localStorage.removeItem('ai_chat_owner');
      // Save the current username for login hint before clearing auth
      if (this.user?.handle) {
        oidc.storeLastUsername(this.user.handle);
      }

      // Unregister handlers and disconnect WebSocket before clearing auth
      ws.unregisterHandler("sync");
      ws.unregisterHandler("playback");
      ws.setReconnectPreparer(null);
      ws.disconnect();

      // Cleanup sync state and reset user store
      try {
        const { useSyncStore } = await import("./sync");
        const { useUserStore } = await import("./user");
        const syncStore = useSyncStore();
        const userStore = useUserStore();

        syncStore.cleanup();
        userStore.reset();

        const { usePlaybackSessionStore } = await import("./playbackSession");
        const playbackSessionStore = usePlaybackSessionStore();
        playbackSessionStore.cleanup();
      } catch (error) {
        console.error("Failed to cleanup stores:", error);
      }

      // Call server logout to clear the auth_token cookie (for password login)
      try {
        await axios.post("/v1/auth/logout");
      } catch (error) {
        // Ignore errors - user might not have a server session
        console.debug("Server logout:", error?.response?.status || error);
      }

      // Clear OIDC tokens
      await oidc.logout(false);

      this.user = null;
      this.sessionChecked = false;
    },

    /**
     * Initialize the auth store on app startup.
     * Checks for existing OIDC session.
     */
    async initialize() {
      await this.checkSession();
    },
  },
});
