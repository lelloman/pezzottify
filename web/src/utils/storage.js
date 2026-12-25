export const STATICS_CACHE_PREFIX = "statics_";

function clearStaticsCache() {
  const keys = [];
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (key?.startsWith(STATICS_CACHE_PREFIX)) keys.push(key);
  }
  keys.forEach((key) => localStorage.removeItem(key));
  return keys.length;
}

/**
 * Write to localStorage without ever throwing. The catalog cache grows until
 * the quota is hit, so when a write fails drop that cache (it is refetched on
 * demand) and try once more. Returns whether the value was stored.
 */
export function persistItem(key, value) {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch (error) {
    try {
      if (clearStaticsCache() > 0) {
        localStorage.setItem(key, value);
        return true;
      }
    } catch {
      // Still no room, or storage is unavailable: report the first failure.
    }
    console.warn("Could not persist", key, error);
    return false;
  }
}
