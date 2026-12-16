// Search (Ctrl K): one box to reach a page, a setting, a save, a mod or an action. Type to
// filter (every word must match, accents and capitals ignored), ↑ ↓ to choose, Enter to go,
// Esc to close.
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon, LineIcon, type FilledName } from "../icons/Icon";
import { useModalClose } from "../lib/nav";

export type SearchItem = { id: string; group: string; label: string; hint?: string; icon: FilledName; run: () => void };

const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** The items that match every word of the query, the ones whose label starts with it first. */
export function filterItems(items: SearchItem[], query: string, max = 40): SearchItem[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return items.filter((i) => i.id.startsWith("action:") || i.id.startsWith("page:")).slice(0, max);
  const scored = items.flatMap((item) => {
    const label = fold(item.label), all = `${label} ${fold(item.group)} ${fold(item.hint ?? "")}`;
    if (!words.every((w) => all.includes(w))) return [];
    return [{ item, score: (label.startsWith(words[0]) ? 0 : label.includes(words[0]) ? 1 : 2) }];
  });
  return scored.sort((a, b) => a.score - b.score).map((s) => s.item).slice(0, max);
}

export function Search({ items, onClose }: { items: SearchItem[]; onClose: () => void }) {
  const { t } = useTranslation();
  useModalClose(onClose);
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState(0);
  const list = useMemo(() => filterItems(items, query), [items, query]);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => setSel(0), [query]);
  useEffect(() => { box.current?.querySelector(".mi.on")?.scrollIntoView({ block: "nearest" }); }, [sel]);
  const go = (item?: SearchItem) => { if (item) { onClose(); item.run(); } };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(list.length - 1, s + 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(0, s - 1)); }
    else if (e.key === "Enter") { e.preventDefault(); go(list[sel]); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); e.nativeEvent.stopImmediatePropagation(); onClose(); }
  };
  let last = "";
  return (
    <div className="menu search-box" role="dialog" aria-label={t("search.title")}>
      <label className="search-in"><LineIcon name="search" />
        <input autoFocus value={query} placeholder={t("search.placeholder")} onChange={(e) => setQuery(e.target.value)} onKeyDown={onKey} />
        <i className="key">{t("keys.escape")}</i>
      </label>
      <div className="search-list" ref={box}>
        {list.length ? list.map((item, i) => {
          const head = item.group !== last ? (last = item.group) : null;
          return (
            <div key={item.id}>
              {head && <div className="search-group">{head}</div>}
              <button className={`mi${i === sel ? " on" : ""}`} onMouseEnter={() => setSel(i)} onClick={() => go(item)}>
                <Icon name={item.icon} />
                <div className="tx"><b>{item.label}</b>{item.hint && <small>{item.hint}</small>}</div>
              </button>
            </div>
          );
        }) : <p className="note">{t("search.none", { query })}</p>}
      </div>
    </div>
  );
}
