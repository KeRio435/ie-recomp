import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Empty, Region, Sk, Toggle } from "../components/ui";
import { VirtualList } from "../components/VirtualList";
import { Icon, LineIcon } from "../icons/Icon";
import { editor3dsData, editor3dsSave, gameName } from "../data/source";
import type { Editor3dsData, Element, Game, Player3ds } from "../data/types";
import { errorText } from "../lib/errors";
import { cartridgeLanguages, languageName } from "../lib/format";
import { filterByQuery, foldQuery, resolveSelectedItem } from "../lib/virtualList";

// The editor for Inazuma Eleven 3 (roadmap 4.3.b): the 3DS cartridge's tables with the DS editor's
// look. The players can be changed (names in one language; growth, position, element and "Girl"
// in every language), saved as the editor mod `editor-<stem>` made from the player's own cartridge
// (whole tables, not for sharing). Techniques, items and curves are read only. Rust: editor_3ds.rs.

type Tab = "players" | "techniques" | "items" | "curves";
const ROW = 48;
const GAP = 5;
/** The levels shown for a player's curve (the whole curve is on the curve's page). */
const MARKS = [10, 20, 30, 40, 50, 60, 70, 80, 90, 99];
const positions: Player3ds["position"][] = ["GK", "DF", "MF", "FW"];
const elements: Element[] = ["wind", "wood", "fire", "earth"];
/** The longest names, in bytes of the game's letters (Rust NAME_MAX, SHORT_MAX). */
const NAME_MAX = 27;
const SHORT_MAX = 15;

const same = (a: Player3ds, b: Player3ds) =>
  a.name === b.name && a.short === b.short && a.curve === b.curve && a.position === b.position && a.element === b.element && a.female === b.female;

export function Editor3ds({ game, onNote }: { game: Game; onNote: (n: { text: string; error?: boolean }) => void }) {
  const { t, i18n } = useTranslation();
  const [data, setData] = useState<Editor3dsData | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [tab, setTab] = useState<Tab>("players");
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState<number | null>(null);
  // The language the players' names are edited in: the interface's at first.
  const [lang, setLang] = useState(i18n.language);
  // Players changed here and not saved yet.
  const [edits, setEdits] = useState<Map<number, Player3ds>>(new Map());
  const [busy, setBusy] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  useEffect(() => setLang(i18n.language), [i18n.language]);
  const load = useCallback(() => editor3dsData(lang).then((d) => { setData(d); setEdits(new Map()); }), [lang]);
  useEffect(() => {
    let alive = true;
    setData(null); setError(null);
    editor3dsData(lang).then((d) => { if (alive) { setData(d); setEdits(new Map()); } }).catch((e) => { if (alive) setError(e); });
    return () => { alive = false; };
  }, [game.id, lang]);

  const which = (
    <span className="ed-game">
      {gameName(t, game)}{" "}
      <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />
    </span>
  );
  const gameP = useMemo(() => new Map(data?.game_players.map((p) => [p.id, p])), [data]);
  const player = useCallback((p: Player3ds) => edits.get(p.id) ?? p, [edits]);
  const players = useMemo(() => data?.players.map(player) ?? [], [data, player]);
  const curves = useMemo(() => {
    // Each curve's players, with the changes not saved yet.
    const count = new Map<number, number>();
    for (const p of players) count.set(p.curve, (count.get(p.curve) ?? 0) + 1);
    return new Map(data?.curves.map((c) => [c.id, { ...c, players: count.get(c.id) ?? 0 }]));
  }, [data, players]);
  // Changed: here (against the game's record), or by the mod in another language only.
  const changed = useMemo(() => {
    if (!data) return new Set<number>();
    const ids = new Set(data.changed_ids.filter((id) => !gameP.has(id)));
    data.players.forEach((orig, i) => { if (!same(players[i], gameP.get(orig.id) ?? orig)) ids.add(orig.id); });
    return ids;
  }, [data, players, gameP]);
  const rows = useMemo((): readonly { id: number }[] => {
    if (!data) return [];
    // By name, or by number (`12` finds record 12).
    const q = (name: string, id: number, x: string) => foldQuery(name).includes(x) || x === String(id);
    switch (tab) {
      case "players": return filterByQuery(players, query, (p, x) => q(p.name, p.id, x));
      case "techniques": return filterByQuery(data.techniques, query, (p, x) => q(p.name, p.id, x));
      case "items": return filterByQuery(data.items, query, (p, x) => q(p.name, p.id, x));
      case "curves": return filterByQuery([...curves.values()], query, (c, x) => q(t("editor.curveOf", { id: c.id }), c.id, x));
    }
  }, [data, players, curves, tab, query, t]);

  const head = <div className="ttl"><h1>{t("editor.title")}</h1><span>{which}</span></div>;
  if (error != null) return <>{head}<div className="page"><Empty icon="pen" title={t("editor.unavailable")} text={errorText(error, t)} /></div></>;
  if (!data) return <div className="ttl"><h1>{t("editor.title")}</h1><span>{t("editor.loading")}</span></div>;

  const kind = (k: string) => t(`editor.kinds.${k}`);
  const el = (e: Element) => (e ? t(`editor.elements.${e}`) : "—");
  const curveName = (id: number) => (id ? t("editor.curveOf", { id }) : "—");
  const list = tab === "players" ? players : tab === "curves" ? [...curves.values()] : (data[tab] as { id: number }[]);
  const picked = resolveSelectedItem(list, rows, sel);
  const p = tab === "players" ? players.find((x) => x.id === picked?.id) : undefined;
  const tech = tab === "techniques" ? data.techniques.find((x) => x.id === picked?.id) : undefined;
  const item = tab === "items" ? data.items.find((x) => x.id === picked?.id) : undefined;
  const curve = tab === "curves" ? curves.get(picked?.id ?? -1) : p ? curves.get(p.curve) : undefined;
  const xpAt = (level: number) => (curve && level >= 2 ? curve.xp[level - 2] : 0);
  const row = (id: number, side: string, name: string, sub: string, edited = false) => (
    <button className={`row ed-row${id === picked?.id ? " selected" : ""}`} onClick={() => setSel(id)}>
      <span className="ed-pos">{side}</span>
      <div><b>{name}</b><small>{sub}{edited && <> · {t("editor.edited")}</>}</small></div>
      <span className="ver">#{id}</span>
    </button>
  );
  const num = (n: number) => n.toLocaleString(i18n.language);
  const names = languageName(data.lang);
  const pending = edits.size;
  const editable = data.editable;

  const edit = (f: (q: Player3ds) => void) => {
    if (!p) return;
    setEdits((prev) => { const n = { ...(prev.get(p.id) ?? p) }; f(n); return new Map(prev).set(p.id, n); });
  };
  // The game's values (saved only with Save): a player the mod changes gets the game's copy.
  const reset = () => {
    if (!p) return;
    setEdits((prev) => { const m = new Map(prev); const g = gameP.get(p.id); if (g) m.set(p.id, { ...g }); else m.delete(p.id); return m; });
  };
  const resetAll = () => setEdits(new Map(data.game_players.map((g) => [g.id, { ...g }])));
  const save = async () => {
    setBusy(true);
    setSaveError(null);
    try {
      // Every player the mod changes (in this language) or changed here: Rust drops those like the game.
      const n = await editor3dsSave(data.lang, data.players.filter((x) => gameP.has(x.id) || edits.has(x.id)).map(player));
      await load();
      onNote({ text: n ? t("editor.saved", { count: n }) : t("editor.savedNone") });
    } catch (e) {
      const msg = errorText(e, t);
      setSaveError(msg);
      onNote({ text: msg, error: true });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="ttl ed-ttl"><h1>{t("editor.title")}</h1><span>{which}{editable ? changed.size > 0 && <> · {t("editor.changed", { count: changed.size })}</> : <> · {t("editor.readOnly")}</>}</span></div>
      <div className="tools">
        {(["players", "techniques", "items", "curves"] as Tab[]).map((k) => (
          <Sk key={k} size="sm" on={tab === k} onClick={() => { setTab(k); setSel(null); }}>{t(`editor.${k}`)}</Sk>
        ))}
        {editable && changed.size > 0 && <Sk size="sm" disabled={busy} onClick={resetAll}>{t("editor.resetAll")}</Sk>}
        {editable
          ? <Sk size="sm" icon="save" on={pending > 0} disabled={busy} onClick={save}>{pending ? t("editor.save", { count: pending }) : t("editor.saveNone")}</Sk>
          : <Sk size="sm" icon="lock" disabled>{t("editor.readOnly")}</Sk>}
      </div>
      <div className="page split ed">
        <div className="list ed-list">
          {saveError && (
            <div className="msg-err ed-err" role="alert">
              <span>{saveError}</span>
              <button type="button" className="sk icb" title={t("app.close")} onClick={() => setSaveError(null)}><LineIcon name="x" /></button>
            </div>
          )}
          <div className="ed-find">
            <label className="search-in ed-search"><LineIcon name="search" /><input value={query} placeholder={t("editor.search")} onChange={(e) => { setQuery(e.target.value); setSel(null); }} /></label>
            {tab === "players" && editable && data.langs.length > 1 && (
              <label className="ed-lang" title={pending ? t("editor.ie3LangPending") : undefined}>
                {t("editor.ie3NamesIn")}
                <select value={data.lang} disabled={pending > 0 || busy} onChange={(e) => setLang(e.target.value)}>
                  {data.langs.map((l) => <option key={l} value={l}>{languageName(l)}</option>)}
                </select>
              </label>
            )}
          </div>
          <VirtualList items={rows} itemHeight={ROW} gap={GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={`${game.id}:${tab}:${query}`}
            empty={<div className="tip">{t("editor.none")}</div>} getKey={(r) => r.id} renderItem={(r) => {
              if (tab === "players") { const x = r as Player3ds; return row(x.id, x.position || `ID ${x.uid}`, x.name, `${el(x.element)} · ${curveName(x.curve)}`, changed.has(x.id)); }
              if (tab === "techniques") { const x = r as Editor3dsData["techniques"][number]; return row(x.id, kind(x.kind), x.name, kind(x.kind)); }
              if (tab === "items") { const x = r as Editor3dsData["items"][number]; return row(x.id, "", x.name, t("editor.itemIndex", { id: x.id })); }
              const c = r as Editor3dsData["curves"][number];
              return row(c.id, t("editor.members", { count: c.players }), curveName(c.id), `${t("editor.level99")}${t("editor.colon")}${num(c.xp[c.xp.length - 1])}`);
            }} />
          <div className="tip"><Icon name={editable && tab === "players" ? "save" : "lock"} /> {editable && tab === "players" ? t("editor.ie3EditTip") : t("editor.ie3Tip", { lang: names })}</div>
        </div>
        {picked && (
          <div className="vp ed-detail">
            <div className="ed-head">
              <h2>{p?.name ?? tech?.name ?? item?.name ?? curveName(picked.id)}</h2>
              {p && editable ? <Sk size="sm" onClick={reset}>{t("editor.reset")}</Sk> : <span className="ver">#{picked.id}</span>}
            </div>
            {p && <div className="ed-grid">
              <label>{t("editor.name")}<input value={p.name} maxLength={NAME_MAX} readOnly={!editable} onChange={(e) => edit((n) => { n.name = e.target.value; })} /></label>
              <label>{t("editor.short")}<input value={p.short} maxLength={SHORT_MAX} readOnly={!editable} onChange={(e) => edit((n) => { n.short = e.target.value; })} /></label>
              <label>{t("editor.position")}<select value={p.position} disabled={!editable} onChange={(e) => edit((n) => { n.position = e.target.value as Player3ds["position"]; })}>
                {!p.position && <option value="">—</option>}
                {positions.map((o) => <option key={o} value={o}>{t(`editor.positions.${o}`)}</option>)}</select></label>
              <label>{t("editor.element")}<select value={p.element} disabled={!editable} onChange={(e) => edit((n) => { n.element = e.target.value as Element; })}>
                {!p.element && <option value="">—</option>}
                {elements.map((o) => <option key={o} value={o}>{el(o)}</option>)}</select></label>
              <label>{t("editor.curve")}<select value={p.curve} disabled={!editable} onChange={(e) => edit((n) => { n.curve = Number(e.target.value); })}>
                {!curves.has(p.curve) && <option value={p.curve}>{curveName(p.curve)}</option>}
                {[...curves.values()].map((c) => <option key={c.id} value={c.id}>{curveName(c.id)}</option>)}</select></label>
              <label>{t("editor.uid")}<input value={p.uid} readOnly /></label>
              <label className="ed-tog">{t("editor.female")}<Toggle on={p.female} onChange={editable ? (on) => edit((n) => { n.female = on; }) : undefined} /></label>
            </div>}
            {p && editable && <div className="ed-note">{t("editor.ie3LangNote", { lang: names })}</div>}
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
            {p && <div className="ed-note">{t("editor.ie3StatsNote")}</div>}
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
