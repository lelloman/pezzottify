import test from "node:test";
import assert from "node:assert/strict";
import { persistItem } from "./storage.js";

function limitedStorage(capacity) {
  const items = new Map();
  globalThis.localStorage = {
    get length() {
      return items.size;
    },
    key: (i) => [...items.keys()][i] ?? null,
    getItem: (key) => items.get(key) ?? null,
    removeItem: (key) => items.delete(key),
    setItem(key, value) {
      const next = new Map(items).set(key, String(value));
      const size = [...next].reduce((n, [k, v]) => n + k.length + v.length, 0);
      if (size > capacity) throw new Error("QuotaExceededError");
      items.set(key, String(value));
    },
  };
  return items;
}

test("a full catalog cache makes room for the write and leaves other keys", () => {
  const items = limitedStorage(100);
  items.set("volume", "0.5");
  items.set("statics_tracks_a", "x".repeat(35));
  items.set("statics_tracks_b", "x".repeat(20));
  assert.equal(persistItem("playlistsHistory", "y".repeat(40)), true);
  assert.deepEqual([...items.keys()], ["volume", "playlistsHistory"]);
});

test("a write that cannot fit reports failure instead of throwing", (t) => {
  t.mock.method(console, "warn", () => {});
  limitedStorage(10);
  assert.equal(persistItem("playlistsHistory", "y".repeat(40)), false);
});
