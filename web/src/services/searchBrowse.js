import axios from "axios";

export const BROWSE_PAGE_SIZE = 50;

/**
 * Fetch one page of every item of a type matching a query.
 * Returns { items, next_cursor }; pass next_cursor back to continue.
 */
export async function fetchBrowsePage({
  query,
  type,
  cursor = null,
  limit = BROWSE_PAGE_SIZE,
  excludeUnavailable = false,
  signal,
}) {
  const params = { q: query, type, limit };
  if (cursor) params.cursor = cursor;
  if (excludeUnavailable) params.exclude_unavailable = true;
  const { data } = await axios.get("/v1/content/search/browse", {
    params,
    signal,
  });
  return data;
}

/**
 * Append a page to the items loaded so far, skipping any item already shown.
 */
export function appendBrowsePage(items, page) {
  const seen = new Set(items.map((item) => `${item.type}:${item.id}`));
  const added = (page?.items || []).filter((item) => {
    const key = `${item.type}:${item.id}`;
    if (!item.id || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  return [...items, ...added];
}
