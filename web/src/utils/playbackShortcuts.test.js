import test from "node:test";
import assert from "node:assert/strict";
import { nextTick, ref } from "vue";
import {
  createPlaybackShortcuts,
  isEditableTarget,
  pausePlaybackDuringMaintenance,
} from "./playbackShortcuts.js";

function fakePlayback() {
  return {
    pauses: 0,
    toggles: 0,
    pause() {
      this.pauses++;
    },
    playPause() {
      this.toggles++;
    },
  };
}

function space(target, extra = {}) {
  return {
    key: " ",
    target,
    defaultPrevented: false,
    preventDefault() {
      this.defaultPrevented = true;
    },
    ...extra,
  };
}

test("entering maintenance pauses loaded playback and blocks the space shortcut", async () => {
  const maintenanceActive = ref(false);
  const playback = fakePlayback();
  const stop = pausePlaybackDuringMaintenance(maintenanceActive, playback);

  maintenanceActive.value = true;
  await nextTick();

  assert.equal(playback.pauses, 1);
  createPlaybackShortcuts({
    isMaintenanceActive: () => maintenanceActive.value,
    playback,
  }).keydown(space({ tagName: "BODY" }));
  assert.equal(playback.toggles, 0);
  stop();
});

test("the space shortcut still toggles playback outside maintenance", () => {
  const playback = fakePlayback();
  createPlaybackShortcuts({
    isMaintenanceActive: () => false,
    playback,
  }).keydown(space({ tagName: "BODY" }));
  assert.equal(playback.toggles, 1);
});

test("editable targets keep the space shortcut for typing", () => {
  const playback = fakePlayback();
  assert.equal(isEditableTarget({ tagName: "INPUT" }), true);
  assert.equal(
    isEditableTarget({ tagName: "DIV", isContentEditable: true }),
    true,
  );
  createPlaybackShortcuts({
    isMaintenanceActive: () => false,
    playback,
  }).keydown(space({ tagName: "TEXTAREA" }));
  assert.equal(playback.toggles, 0);
});

test("space on a mouse-focused button toggles once and cancels its click", () => {
  const playback = fakePlayback();
  const shortcuts = createPlaybackShortcuts({
    isMaintenanceActive: () => false,
    playback,
  });
  const button = { tagName: "BUTTON", closest: () => button };
  shortcuts.pointerdown();
  const down = space(button);
  const up = space(button);
  shortcuts.keydown(down);
  shortcuts.keydown(space(button, { repeat: true }));
  shortcuts.keyup(up);
  assert.equal(playback.toggles, 1);
  assert.equal(down.defaultPrevented, true);
  assert.equal(up.defaultPrevented, true);
});

test("space on a button reached with Tab is left to the button", () => {
  const playback = fakePlayback();
  const shortcuts = createPlaybackShortcuts({
    isMaintenanceActive: () => false,
    playback,
  });
  const button = { tagName: "BUTTON", closest: () => button };
  shortcuts.pointerdown();
  shortcuts.keydown({ key: "Tab", target: button });
  const down = space(button);
  shortcuts.keydown(down);
  assert.equal(playback.toggles, 0);
  assert.equal(down.defaultPrevented, false);
});
