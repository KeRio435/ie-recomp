// Zero-dependency virtual list math and filtering/selection helpers for long editor lists (LCH-I-03).

export interface VirtualWindowInput {
  totalCount: number;
  scrollTop: number;
  viewportHeight: number;
  itemHeight: number;
  gap?: number;
  overscan?: number;
}

export interface VirtualWindow {
  /** Inclusive first rendered item index. */
  start: number;
  /** Exclusive last rendered item index. */
  end: number;
  /** Top spacer padding (px) matching the unrendered prefix. */
  paddingTop: number;
  /** Bottom spacer padding (px) matching the unrendered suffix. */
  paddingBottom: number;
  /** Total content height (px) across all items and gaps. */
  totalHeight: number;
}

const DEFAULT_FALLBACK_VISIBLE = 12;

/**
 * Computes the visible slice `[start, end)` and top/bottom padding for a fixed-height flex column
 * with an optional `gap`. Keeping `paddingTop + renderedHeight + paddingBottom === totalHeight`
 * prevents scrollbar jumps as rows enter and leave the window.
 */
export function computeVirtualWindow(input: VirtualWindowInput): VirtualWindow {
  const totalCount = Math.max(0, Math.floor(input.totalCount));
  const itemHeight = Math.max(1, input.itemHeight);
  const gap = Math.max(0, input.gap ?? 0);
  const overscan = Math.max(0, Math.floor(input.overscan ?? 6));
  const viewportHeight = Math.max(0, input.viewportHeight);

  if (totalCount === 0) {
    return { start: 0, end: 0, paddingTop: 0, paddingBottom: 0, totalHeight: 0 };
  }

  const stride = itemHeight + gap;
  const totalHeight = totalCount * stride - gap;
  const clampedScroll = Math.max(0, Math.min(input.scrollTop, totalHeight));
  const firstVisible = Math.min(totalCount - 1, Math.floor(clampedScroll / stride));
  const visibleCount = viewportHeight > 0
    ? Math.ceil((viewportHeight + gap) / stride) + 1
    : DEFAULT_FALLBACK_VISIBLE;

  const start = Math.max(0, firstVisible - overscan);
  const end = Math.min(totalCount, firstVisible + visibleCount + overscan);
  const paddingTop = start * stride;
  const paddingBottom = Math.max(0, (totalCount - end) * stride);

  return { start, end, paddingTop, paddingBottom, totalHeight };
}

/**
 * Returns the minimal `scrollTop` that keeps row `index` fully inside the viewport.
 */
export function scrollOffsetForIndex(
  index: number,
  opts: { scrollTop: number; viewportHeight: number; itemHeight: number; gap?: number },
): number {
  const scrollTop = Math.max(0, opts.scrollTop);
  if (index < 0 || opts.viewportHeight <= 0) return scrollTop;
  const itemHeight = Math.max(1, opts.itemHeight);
  const gap = Math.max(0, opts.gap ?? 0);
  const stride = itemHeight + gap;
  const itemTop = index * stride;
  const itemBottom = itemTop + itemHeight;
  if (itemTop < scrollTop) return itemTop;
  if (itemBottom > scrollTop + opts.viewportHeight) return Math.max(0, itemBottom - opts.viewportHeight);
  return scrollTop;
}

/** Accent- and case-insensitive normalization used by editor list search. */
export function foldQuery(s: string): string {
  return s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
}

/** Filters `items` with a normalized search query, skipping filtering when `query` is blank. */
export function filterByQuery<T>(
  items: readonly T[],
  query: string,
  match: (item: T, normalizedQuery: string) => boolean,
): readonly T[] {
  const q = foldQuery(query.trim());
  if (!q) return items;
  return items.filter((item) => match(item, q));
}

/**
 * Resolves the active record in an editor tab: prefers the explicitly selected ID (falling back to
 * `all` so renaming a record while a search filter is active never drops focus), otherwise selects
 * the first matching filtered row.
 */
export function resolveSelectedItem<T extends { id: number }>(
  all: readonly T[],
  filtered: readonly T[],
  selectedId: number | null,
): T | undefined {
  if (selectedId !== null) {
    return filtered.find((x) => x.id === selectedId) ?? all.find((x) => x.id === selectedId) ?? filtered[0];
  }
  return filtered[0];
}
