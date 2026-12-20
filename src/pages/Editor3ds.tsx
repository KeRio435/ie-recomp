import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Empty, Region, Sk } from "../components/ui";
import { VirtualList } from "../components/VirtualList";
import { Icon, LineIcon } from "../icons/Icon";
import { editor3dsData, gameName } from "../data/source";
import type { Editor3dsData, Game } from "../data/types";
import { errorText } from "../lib/errors";
import { cartridgeLanguages } from "../lib/format";
import { filterByQuery, foldQuery, resolveSelectedItem } from "../lib/virtualList";

// The editor for Inazuma Eleven 3 (roadmap 4.3.b): the 3DS cartridge's tables, with the DS
// editor's look, read only until the 3DS engine can load an edited table (its mods replace files
// in ARC0 archives; IE3's archive is B123). Rust: editor_3ds.rs.

type Tab = "players" | "techniques" | "items" | "curves";
const ROW = 48;
const GAP = 5;
/** The levels shown for a player's curve (the whole curve is on the curve's page). */
const MARKS = [10, 20, 30, 40, 50, 60, 70, 80, 90, 99];

export function Editor3ds({ game }: { game: Game }) {
  const { t, i18n } = useTranslation();
  const [data, setData] = useState<Editor3dsData | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [tab, setTab] = useState<Tab>("players");
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState<number | null>(null);
  const lang = i18n.language;
  useEffect(() => {
    let alive = true;
    setData(null); setError(null);
    editor3dsData(lang).then((d) => { if (alive) setData(d); }).catch((e) => { if (alive) setError(e); });
    return () => { alive = false; };
  }, [game.id, lang]);

  const which = (
    <span className="ed-game">
      {gameName(t, game)}{" "}
      <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />
    </span>
  );
  const curves = useMemo(() => new Map(data?.curves.map((c) => [c.id, c])), [data]);
  const rows = useMemo((): readonly { id: number }[] => {
    if (!data) return [];
    // By name, or by number (`12` finds record 12).
    const q = (name: string, id: number, x: string) => foldQuery(name).includes(x) || x === String(id);
    switch (tab) {
      case "players": return filterByQuery(data.players, query, (p, x) => q(p.name, p.id, x));
      case "techniques": return filterByQuery(data.techniques, query, (p, x) => q(p.name, p.id, x));
      case "items": return filterByQuery(data.items, query, (p, x) => q(p.name, p.id, x));
      case "curves": return filterByQuery(data.curves, query, (c, x) => q(t("editor.curveOf", { id: c.id }), c.id, x));
    }
  }, [data, tab, query, t]);

  const head = <div className="ttl"><h1>{t("editor.title")}</h1><span>{which}</span></div>;
  if (error != null) return <>{head}<div className="page"><Empty icon="pen" title={t("editor.unavailable")} text={errorText(error, t)} /></div></>;
  if (!data) return <div className="ttl"><h1>{t("editor.title")}</h1><span>{t("editor.loading")}</span></div>;

  const kind = (k: string) => t(`editor.kinds.${k}`);
  const curveName = (id: number) => (id ? t("editor.curveOf", { id }) : "—");
  const list = data[tab] as { id: number }[];
  const picked = resolveSelectedItem(list, rows, sel);
  const player = tab === "players" ? data.players.find((p) => p.id === picked?.id) : undefined;
  const tech = tab === "techniques" ? data.techniques.find((p) => p.id === picked?.id) : undefined;
  const item = tab === "items" ? data.items.find((p) => p.id === picked?.id) : undefined;
  const curve = tab === "curves" ? curves.get(picked?.id ?? -1) : player ? curves.get(player.curve) : undefined;
  const xpAt = (level: number) => (curve && level >= 2 ? curve.xp[level - 2] : 0);
  const row = (id: number, side: string, name: string, sub: string) => (
    <button className={`row ed-row${id === picked?.id ? " selected" : ""}`} onClick={() => setSel(id)}>
      <span className="ed-pos">{side}</span>
      <div><b>{name}</b><small>{sub}</small></div>
      <span className="ver">#{id}</span>
    </button>
  );
  const num = (n: number) => n.toLocaleString(lang);

  return (
    <>
      <div className="ttl"><h1>{t("editor.title")}</h1><span>{which} · {t("editor.readOnly")}</span></div>
      <div className="tools">
        {(["players", "techniques", "items", "curves"] as Tab[]).map((k) => (
          <Sk key={k} size="sm" on={tab === k} onClick={() => { setTab(k); setSel(null); }}>{t(`editor.${k}`)} <small>{data[k].length}</small></Sk>
        ))}
        <Sk size="sm" icon="lock" disabled>{t("editor.readOnly")}</Sk>
      </div>
      <div className="page split ed">
        <div className="list ed-list">
          <label className="search-in ed-search"><LineIcon name="search" /><input value={query} placeholder={t("editor.search")} onChange={(e) => { setQuery(e.target.value); setSel(null); }} /></label>
          <VirtualList items={rows} itemHeight={ROW} gap={GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={`${game.id}:${tab}:${query}`}
            empty={<div className="tip">{t("editor.none")}</div>} getKey={(r) => r.id} renderItem={(r) => {
              if (tab === "players") { const p = r as Editor3dsData["players"][number]; return row(p.id, `ID ${p.uid}`, p.name, curveName(p.curve)); }
              if (tab === "techniques") { const x = r as Editor3dsData["techniques"][number]; return row(x.id, kind(x.kind), x.name, kind(x.kind)); }
              if (tab === "items") { const x = r as Editor3dsData["items"][number]; return row(x.id, "", x.name, t("editor.itemIndex", { id: x.id })); }
              const c = r as Editor3dsData["curves"][number];
              return row(c.id, t("editor.members", { count: c.players }), curveName(c.id), `${t("editor.level99")}${t("editor.colon")}${num(c.xp[c.xp.length - 1])}`);
            }} />
          <div className="tip"><Icon name="lock" /> {t("editor.ie3Tip", { lang: cartridgeLanguages([data.lang]) || data.lang })}</div>
        </div>
        {picked && (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{player?.name ?? tech?.name ?? item?.name ?? curveName(picked.id)}</h2><span className="ver">#{picked.id}</span></div>
            {player && <div className="ed-grid">
              <label>{t("editor.uid")}<input value={player.uid} readOnly /></label>
              <label>{t("editor.curve")}<input value={curveName(player.curve)} readOnly /></label>
            </div>}
            {tech && <div className="ed-grid">
              <label>{t("editor.kind")}<input value={kind(tech.kind)} readOnly /></label>
              <label>{t("editor.name")}<input value={tech.name} readOnly /></label>
            </div>}
            {item && <div className="ed-grid">
              <label>{t("editor.name")}<input value={item.name} readOnly /></label>
              <label>{t("editor.itemNumber")}<input value={item.id} readOnly /></label>
            </div>}
            {curve && <>
              <div className="ed-sub">{t("editor.xpTitle")}</div>
              {tab !== "curves" && <table className="ed-table">
                <thead><tr><th>{t("editor.level")}</th>{MARKS.map((l) => <th key={l}>{l}</th>)}</tr></thead>
                <tbody><tr><th>{t("editor.xp")}</th>{MARKS.map((l) => <td key={l}>{num(xpAt(l))}</td>)}</tr></tbody>
              </table>}
              {tab === "curves" && <div className="ed-xp-grid">
                {curve.xp.map((xp, i) => <div key={i}><small>{i + 2}</small><b>{num(xp)}</b></div>)}
              </div>}
              <div className="ed-note">{t("editor.curveUsers", { count: curve.players })}</div>
            </>}
            {item && <div className="ed-note">{t("editor.itemNote")}</div>}
            {tech && <div className="ed-note">{t("editor.nameNote")}</div>}
            <div className="ed-sub">{t("editor.readFrom")}</div>
            <div className="ed-note ed-src">{data.sources.map((s) => <code key={s}>{s}</code>)}</div>
          </div>
        )}
      </div>
    </>
  );
}
