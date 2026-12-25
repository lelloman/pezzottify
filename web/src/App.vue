<script setup>
import { RouterView, useRoute } from "vue-router";
import { usePlaybackStore } from "./store/playback";
import { useAuthStore } from "./store/auth";
import { useIngestionStore } from "./store/ingestion";
import { onMounted, onUnmounted, computed, watch } from "vue";
import ChatButton from "./components/chat/ChatButton.vue";
import ChatPanel from "./components/chat/ChatPanel.vue";
import IngestionMonitorModal from "./components/ingestion/IngestionMonitorModal.vue";
import MaintenanceView from "./views/MaintenanceView.vue";
import { useMaintenanceStore } from "./store/maintenance";
import { onMaintenance } from "./services/maintenanceEvents";
import {
  createPlaybackShortcuts,
  pausePlaybackDuringMaintenance,
} from "./utils/playbackShortcuts";


const playback = usePlaybackStore();
const authStore = useAuthStore();
const ingestionStore = useIngestionStore();
const maintenance = useMaintenanceStore();
const route = useRoute();

const isMaintenanceBypassRoute = computed(() => {
  const path = route.path;
  return (
    path.startsWith("/admin") ||
    path === "/login" ||
    path === "/auth/callback" ||
    path === "/logout"
  );
});

const showMaintenance = computed(
  () => maintenance.enabled && !isMaintenanceBypassRoute.value,
);

let maintenanceTimer = null;
let stopMaintenanceEvents = null;

// Only show chat when authenticated
const showChat = computed(() => authStore.sessionChecked && authStore.user);

// Initialize ingestion store when authenticated
watch(
  () => authStore.sessionChecked && authStore.user,
  (isAuthenticated) => {
    if (isAuthenticated && !ingestionStore.isInitialized) {
      ingestionStore.initialize();
    } else if (!isAuthenticated && ingestionStore.isInitialized) {
      ingestionStore.cleanup();
    }
  },
  { immediate: true }
);

const shortcuts = createPlaybackShortcuts({
  isMaintenanceActive: () => showMaintenance.value,
  playback,
});
function retrySession() {
  window.location.reload();
}
pausePlaybackDuringMaintenance(showMaintenance, playback);

onMounted(() => {
  window.addEventListener("pointerdown", shortcuts.pointerdown, true);
  window.addEventListener("keydown", shortcuts.keydown);
  window.addEventListener("keyup", shortcuts.keyup);
  maintenance.fetchStatus();
  maintenanceTimer = window.setInterval(() => maintenance.fetchStatus(), 60000);
  stopMaintenanceEvents = onMaintenance((state) => maintenance.apply(state));
});
onUnmounted(() => {
  window.removeEventListener("pointerdown", shortcuts.pointerdown, true);
  window.removeEventListener("keydown", shortcuts.keydown);
  window.removeEventListener("keyup", shortcuts.keyup);
  window.clearInterval(maintenanceTimer);
  stopMaintenanceEvents?.();
});
</script>

<template>
  <div
    v-if="authStore.sessionError && !showMaintenance"
    role="alert"
    class="sessionError"
  >
    <p>Couldn't check your session. Please try again.</p>
    <button @click="retrySession">Retry</button>
  </div>
  <RouterView v-if="!showMaintenance" id="el_routo" />
  <MaintenanceView v-else />
  <template v-if="showChat && !showMaintenance">
    <ChatButton />
    <ChatPanel />
  </template>
  <IngestionMonitorModal v-if="!showMaintenance" />
</template>

<style scoped>
.sessionError {
  padding: 2rem;
  text-align: center;
}

#el_routo {
  width: 100vw;
  height: 100vh;
  font-size: 12px;
  text-align: left;
}

nav a.router-link-exact-active {
  color: var(--color-text);
}

nav a.router-link-exact-active:hover {
  background-color: transparent;
}

nav a {
  display: inline-block;
  padding: 0 1rem;
  border-left: 1px solid var(--color-border);
}

nav a:first-of-type {
  border: 0;
}

@media (min-width: 1024px) {
  header {
    display: flex;
    place-items: center;
    padding-right: calc(var(--section-gap) / 2);
  }

  .logo {
    margin: 0 2rem 0 0;
  }

  header .wrapper {
    display: flex;
    place-items: flex-start;
    flex-wrap: wrap;
  }

  nav {
    text-align: left;
    margin-left: -1rem;
    font-size: 1rem;

    padding: 1rem 0;
    margin-top: 1rem;
  }
}
</style>
