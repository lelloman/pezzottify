import test from "node:test";
import assert from "node:assert/strict";
import { appendBrowsePage } from "./searchBrowse.js";

test("appending a browse page skips items already shown", () => {
  const first = appendBrowsePage([], {
    items: [
      { type: "Album", id: "a" },
      { type: "Album", id: "b" },
    ],
  });
  const second = appendBrowsePage(first, {
    items: [
      { type: "Album", id: "b" },
      { type: "Artist", id: "b" },
      { type: "Album", id: "c" },
      { type: "Album" },
    ],
  });
  assert.deepEqual(
    second.map((item) => `${item.type}:${item.id}`),
    ["Album:a", "Album:b", "Artist:b", "Album:c"],
  );
  assert.equal(appendBrowsePage(second, null).length, 4);
});
