<template>
  <section class="searchBrowse" :aria-busy="loading">
    <h2>{{ title }}</h2>
    <p v-if="error && !items.length" class="state" role="alert">
      Could not load results. Please try again.
    </p>
    <p v-else-if="!items.length && loading" class="state" role="status">
      Searching…
    </p>
    <p v-else-if="!items.length && done" class="state" role="status">
      No matching {{ title.toLowerCase() }}.
    </p>
    <template v-if="type === 'track'">
      <div v-for="song in items" :key="song.id" class="songRow">
        <QueueTrackRow
          :trackId="song.id"
          @play="playback.setTrack(song)"
          @menu="trackMenu?.openMenu($event, song.id)"
        />
        <span class="duration">{{ duration(song) }}</span>
      </div>
    </template>
    <div v-else class="cards">
      <SearchEntityCard
        v-for="result in items"
        :key="result.id"
        :result="result"
      />
    </div>
    <div ref="sentinel" class="sentinel" aria-hidden="true"></div>
    <p v-if="items.length && loading" class="state" role="status">
      Loading more…
    </p>
    <p v-else-if="error && items.length" class="state" role="alert">
      Could not load more.
      <button type="button" class="retry" @click="loadMore">Retry</button>
    </p>
    <Teleport to="body"><TrackContextMenu ref="trackMenu" /></Teleport>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { usePlaybackStore } from "@/store/playback";
import QueueTrackRow from "../common/QueueTrackRow.vue";
import TrackContextMenu from "../common/contextmenu/TrackContextMenu.vue";
import SearchEntityCard from "./SearchEntityCard.vue";
import { appendBrowsePage, fetchBrowsePage } from "@/services/searchBrowse";

const props = defineProps({
  query: { type: String, required: true },
  type: {
    type: String,
    required: true,
    validator: (value) => ["track", "album", "artist"].includes(value),
  },
  excludeUnavailable: Boolean,
});

const playback = usePlaybackStore();
const trackMenu = ref(null);
const sentinel = ref(null);
const items = ref([]);
const cursor = ref(null);
const done = ref(false);
const loading = ref(false);
const error = ref(false);
let controller = null;
let observer = null;

const title = computed(
  () => ({ track: "Songs", album: "Albums", artist: "Artists" })[props.type],
);

async function loadMore() {
  if (loading.value || done.value || !props.query.trim()) return;
  loading.value = true;
  error.value = false;
  controller = new AbortController();
  const signal = controller.signal;
  try {
    const page = await fetchBrowsePage({
      query: props.query,
      type: props.type,
      cursor: cursor.value,
      excludeUnavailable: props.excludeUnavailable,
      signal,
    });
    if (signal.aborted) return;
    items.value = appendBrowsePage(items.value, page);
    cursor.value = page.next_cursor || null;
    done.value = !cursor.value;
  } catch {
    if (!signal.aborted) error.value = true;
  } finally {
    if (!signal.aborted) loading.value = false;
  }
  // A short first page may leave the sentinel visible: keep filling.
  if (!signal.aborted && !error.value && !done.value && sentinelVisible()) {
    loadMore();
  }
}

function sentinelVisible() {
  const element = sentinel.value;
  if (!element) return false;
  const rect = element.getBoundingClientRect();
  return rect.top < window.innerHeight + 400;
}

function reset() {
  controller?.abort();
  controller = null;
  items.value = [];
  cursor.value = null;
  done.value = false;
  loading.value = false;
  error.value = false;
  loadMore();
}

watch(() => [props.query, props.type, props.excludeUnavailable], reset);

onMounted(() => {
  observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) loadMore();
    },
    { rootMargin: "400px" },
  );
  if (sentinel.value) observer.observe(sentinel.value);
  loadMore();
});

onBeforeUnmount(() => {
  observer?.disconnect();
  controller?.abort();
});

const duration = (song) => {
  const seconds = Math.floor(
    song.duration_ms != null ? song.duration_ms / 1000 : song.duration || 0,
  );
  return seconds
    ? `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`
    : "";
};
</script>

<style scoped>
.searchBrowse {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
h2 {
  margin: 0 0 16px;
  font-size: 24px;
  line-height: 1.2;
  font-weight: 700;
}
.songRow {
  display: flex;
  align-items: center;
  min-width: 0;
}
.songRow :deep(.queueRow) {
  flex: 1;
  min-width: 0;
}
.duration {
  font-size: 14px;
  color: var(--text-subdued);
  padding: 0 8px;
}
.cards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 8px;
}
.sentinel {
  height: 1px;
}
.state {
  color: var(--text-subdued);
  padding: 16px 0;
}
.retry {
  margin-left: 8px;
  text-decoration: underline;
  color: inherit;
}
</style>
