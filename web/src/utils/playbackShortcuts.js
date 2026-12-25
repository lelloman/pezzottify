import { watch } from "vue";

export function isEditableTarget(target) {
  return (
    target?.tagName === "INPUT" ||
    target?.tagName === "TEXTAREA" ||
    target?.isContentEditable === true
  );
}

const CONTROL_SELECTOR =
  'button, summary, select, a[href], [tabindex]:not([tabindex="-1"])';

/**
 * Space toggles playback. A control the user tabbed to keeps Space for itself,
 * but one that merely kept focus after a mouse click does not: the browser
 * would also click it on keyup, undoing the toggle when it is the play button.
 */
export function createPlaybackShortcuts({ isMaintenanceActive, playback }) {
  let focusFromPointer = false;
  let suppressKeyup = false;

  return {
    pointerdown() {
      focusFromPointer = true;
    },
    keydown(event) {
      if (event.key === "Tab" || event.key?.startsWith("Arrow")) {
        focusFromPointer = false;
      }
      if (event.key !== " ") return;
      suppressKeyup = false;
      if (event.defaultPrevented || isMaintenanceActive()) return;
      if (isEditableTarget(event.target)) return;
      if (!focusFromPointer && event.target?.closest?.(CONTROL_SELECTOR)) {
        return;
      }
      // Chromium cancels the click from keydown, Firefox from keyup.
      event.preventDefault();
      suppressKeyup = true;
      if (!event.repeat) playback.playPause();
    },
    keyup(event) {
      if (event.key !== " " || !suppressKeyup) return;
      suppressKeyup = false;
      event.preventDefault();
    },
  };
}

export function pausePlaybackDuringMaintenance(isMaintenanceActive, playback) {
  return watch(isMaintenanceActive, (active) => {
    if (active) playback.pause();
  });
}
