// Pure filtering helper for Ctrl K search (imported by components/Search.tsx and unit-tested
// directly in Node). Matches every query word case- and accent-insensitively across label, group,
// hint, and hidden keywords (e.g. both original cartridge title and UI-translated edition name).

export interface SearchableItem {
  id: string;
  group: string;
  label: string;
  hint?: string;
  keywords?: string;
}

const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** The items that match every word of the query, the ones whose label starts with it first. */
export function filterItems<T extends SearchableItem>(items: T[], query: string, max = 40): T[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return items.filter((i) => i.id.startsWith("action:") || i.id.startsWith("page:")).slice(0, max);
  const scored = items.flatMap((item) => {
    const label = fold(item.label), all = `${label} ${fold(item.group)} ${fold(item.hint ?? "")} ${fold(item.keywords ?? "")}`;
    if (!words.every((w) => all.includes(w))) return [];
    return [{ item, score: (label.startsWith(words[0]) ? 0 : label.includes(words[0]) ? 1 : 2) }];
  });
  return scored.sort((a, b) => a.score - b.score).map((s) => s.item).slice(0, max);
}
