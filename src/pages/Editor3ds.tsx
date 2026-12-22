import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Empty, Region, Sk, Toggle } from "../components/ui";
import { VirtualList } from "../components/VirtualList";
import { Icon, LineIcon } from "../icons/Icon";
import { editor3dsData, editor3dsSave, gameName } from "../data/source";
import type { Editor3dsData, Element, Game, Player3ds, Team3ds, Technique3ds, TechniqueKind3ds } from "../data/types";
import { errorText } from "../lib/errors";
import { cartridgeLanguages, languageName } from "../lib/format";
import { filterByQuery, foldQuery, resolveSelectedItem } from "../lib/virtualList";
import { sameValue } from "../lib/editor3ds";

// The editor for Inazuma Eleven 3 (roadmap 4.3.b, 7.6): the 3DS cartridge's tables with the DS
// editor's look. Players (names in one language; growth, position, element, "Girl", FP, TP, stats
// at level 1 and 99, special techniques and their learning level in every language), special
// techniques (name; type, element, power, TP) and teams (name; formation, kits, captain, places)
// are saved as the editor mod `editor-<stem>` made from the player's own cartridge (whole tables,
// not for sharing). Items and curves are read only. Rust: editor_3ds.rs.

type Tab = "players" | "techniques" | "teams" | "items" | "curves";
const ROW = 48;
const GAP = 5;
/** The levels shown for a player's curve (the whole curve is on the curve's page). */
const MARKS = [10, 20, 30, 40, 50, 60, 70, 80, 90, 99];
const positions: Player3ds["position"][] = ["GK", "DF", "MF", "FW"];
const elements: Element[] = ["wind", "wood", "fire", "earth"];
const kinds: TechniqueKind3ds[] = ["shoot", "dribble", "block", "catch", "skill"];
/** Stats3ds.values rows: FP, TP, then the seven stats. */
const STAT_ROWS = ["fp", "tp", "kick", "body", "control", "guard", "speed", "stamina", "guts"] as const;
/** The longest names, in bytes of the game's letters (Rust NAME_MAX, SHORT_MAX, TECH_NAME_MAX, TEAM_NAME_MAX). */
const NAME_MAX = 27;
const SHORT_MAX = 15;
const TECH_NAME_MAX = 31;
const TEAM_NAME_MAX = 31;
/** A technique learnt by an event or a manual (Rust LEARN_EVENT). */
const LEARN_EVENT = 100;

function Num({ value, max, min = 0, onChange, label, disabled }: { value: number; max: number; min?: number; onChange: (v: number) => void; label?: string; disabled?: boolean }) {
  return <input className="ed-num" type="number" min={min} max={max} value={value} aria-label={label} readOnly={disabled}
    onChange={(e) => onChange(Math.max(min, Math.min(max, Math.round(Number(e.target.value) || 0))))} />;
}

/** A place of a team: the player typed or picked by name (a list shared by every place), and the shirt number. */
function Place({ uid, shirt, names, label, onChange, disabled }: { uid: number; shirt: number; names: Map<number, string>; label: string; onChange: (uid: number, shirt: number) => void; disabled?: boolean }) {
  const text = (u: number) => (u ? `${names.get(u) ?? "?"} · #${u}` : "");
  const [typed, setTyped] = useState(text(uid));
  useEffect(() => setTyped(text(uid)), [uid, names]); // eslint-disable-line react-hooks/exhaustive-deps
  const pick = (v: string) => {
    setTyped(v);
    if (!v.trim()) return onChange(0, 0);
    const m = /#(\d+)$/.exec(v);
    if (m && names.has(Number(m[1]))) onChange(Number(m[1]), shirt || 1);
  };
  return (
    <div className="ed-place">
      <input list="ed3-people" aria-label={label} value={typed} readOnly={disabled} onChange={(e) => pick(e.target.value)} onBlur={() => setTyped(text(uid))} />
      <Num label={label} value={shirt} max={99} disabled={disabled || !uid} onChange={(n) => onChange(uid, n)} />
    </div>
  );
}

/** Edits of one kind: records changed here and not saved yet, by id. */
function useEdits<T extends { id: number }>() {
  const [map, setMap] = useState<Map<number, T>>(new Map());
  const get = useCallback((x: T) => map.get(x.id) ?? x, [map]);
  const edit = (x: T, f: (n: T) => void) => setMap((prev) => { const n = structuredClone(prev.get(x.id) ?? x); f(n); return new Map(prev).set(x.id, n); });
  /** Back to the game's values (saved only with Save): a record the mod changes gets the game's copy. */
  const reset = (x: T, game?: T) => setMap((prev) => { const m = new Map(prev); if (game) m.set(x.id, structuredClone(game)); else m.delete(x.id); return m; });
  return { map, setMap, get, edit, reset };
}

/** The records changed: here (against the game's record), or by the mod in another language only. */
function changedOf<X extends { id: number }>(all: X[] | undefined, now: X[], gameOf: Map<number, X>, ids: number[] | undefined): Set<number> {
  const out = new Set((ids ?? []).filter((id) => !gameOf.has(id)));
  all?.forEach((orig, i) => { if (!sameValue(now[i], gameOf.get(orig.id) ?? orig)) out.add(orig.id); });
  return out;
}

export function Editor3ds({ game, onNote }: { game: Game; onNote: (n: { text: string; error?: boolean }) => void }) {
  const { t, i18n } = useTranslation();
  const [data, setData] = useState<Editor3dsData | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [tab, setTab] = useState<Tab>("players");
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState<number | null>(null);
  // The language the names are edited in: the interface's at first.
  const [lang, setLang] = useState(i18n.language);
  const P = useEdits<Player3ds>();
  const T = useEdits<Technique3ds>();
  const M = useEdits<Team3ds>();
  const [busy, setBusy] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const { setMap: setP } = P, { setMap: setT } = T, { setMap: setM } = M;
  const clear = useCallback(() => { setP(new Map()); setT(new Map()); setM(new Map()); }, [setP, setT, setM]);
  useEffect(() => setLang(i18n.language), [i18n.language]);
  const load = useCallback(() => editor3dsData(lang).then((d) => { setData(d); clear(); }), [lang, clear]);
  useEffect(() => {
    let alive = true;
    setData(null); setError(null);
    editor3dsData(lang).then((d) => { if (alive) { setData(d); clear(); } }).catch((e) => { if (alive) setError(e); });
    return () => { alive = false; };
  }, [game.id, lang, clear]);

  const which = (
    <span className="ed-game">
      {gameName(t, game)}{" "}
      <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />
    </span>
  );
  const gameP = useMemo(() => new Map(data?.game_players.map((p) => [p.id, p])), [data]);
  const gameT = useMemo(() => new Map(data?.game_techniques.map((x) => [x.id, x])), [data]);
  const gameM = useMemo(() => new Map(data?.game_teams.map((x) => [x.id, x])), [data]);
  const players = useMemo(() => data?.players.map(P.get) ?? [], [data, P.get]);
  const techniques = useMemo(() => data?.techniques.map(T.get) ?? [], [data, T.get]);
  const teams = useMemo(() => data?.teams.map(M.get) ?? [], [data, M.get]);
  const curves = useMemo(() => {
    // Each curve's players, with the changes not saved yet.
    const count = new Map<number, number>();
    for (const p of players) count.set(p.curve, (count.get(p.curve) ?? 0) + 1);
    return new Map(data?.curves.map((c) => [c.id, { ...c, players: count.get(c.id) ?? 0 }]));
  }, [data, players]);
  const changedP = useMemo(() => changedOf(data?.players, players, gameP, data?.changed_ids), [data, players, gameP]);
  const changedT = useMemo(() => changedOf(data?.techniques, techniques, gameT, data?.changed_techniques), [data, techniques, gameT]);
  const changedM = useMemo(() => changedOf(data?.teams, teams, gameM, data?.changed_teams), [data, teams, gameM]);
  const techName = useMemo(() => new Map(techniques.map((x) => [x.id, x.name])), [techniques]);
  const byUid = useMemo(() => new Map(players.map((p) => [p.uid, p.name])), [players]);
  const people = useMemo(() => players.map((p) => <option key={p.id} value={`${p.name} · #${p.uid}`} />), [players]);
  // The formations and kits teams of the game use (Rust refuses any other), each kit by its first team.
  const formations = useMemo(() => [...new Set(data?.teams.map((x) => gameM.get(x.id)?.formation ?? x.formation))].sort((a, b) => a - b), [data, gameM]);
  const kits = useMemo(() => { const m = new Map<number, string>(); data?.teams.forEach((x) => { const g = gameM.get(x.id) ?? x; if (!m.has(g.kit)) m.set(g.kit, g.name); }); return m; }, [data, gameM]);
  const rows = useMemo((): readonly { id: number }[] => {
    if (!data) return [];
    // By name, or by number (`12` finds record 12).
    const q = (name: string, id: number, x: string) => foldQuery(name).includes(x) || x === String(id);
    switch (tab) {
      case "players": return filterByQuery(players, query, (p, x) => q(p.name, p.id, x));
      case "techniques": return filterByQuery(techniques, query, (p, x) => q(p.name, p.id, x));
      case "teams": return filterByQuery(teams, query, (p, x) => q(p.name, p.id, x));
      case "items": return filterByQuery(data.items, query, (p, x) => q(p.name, p.id, x));
      case "curves": return filterByQuery([...curves.values()], query, (c, x) => q(t("editor.curveOf", { id: c.id }), c.id, x));
    }
  }, [data, players, techniques, teams, curves, tab, query, t]);

  const head = <div className="ttl"><h1>{t("editor.title")}</h1><span>{which}</span></div>;
  if (error != null) return <>{head}<div className="page"><Empty icon="pen" title={t("editor.unavailable")} text={errorText(error, t)} /></div></>;
  if (!data) return <div className="ttl"><h1>{t("editor.title")}</h1><span>{t("editor.loading")}</span></div>;

  const kind = (k: string) => t(`editor.kinds.${k}`);
  const el = (e: Element) => (e ? t(`editor.elements.${e}`) : "—");
  const curveName = (id: number) => (id ? t("editor.curveOf", { id }) : "—");
  const list: { id: number }[] = tab === "players" ? players : tab === "techniques" ? techniques : tab === "teams" ? teams : tab === "curves" ? [...curves.values()] : data.items;
  const picked = resolveSelectedItem(list, rows, sel);
  const p = tab === "players" ? players.find((x) => x.id === picked?.id) : undefined;
  const tech = tab === "techniques" ? techniques.find((x) => x.id === picked?.id) : undefined;
  const team = tab === "teams" ? teams.find((x) => x.id === picked?.id) : undefined;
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
  const textNames = languageName(data.text_lang);
  const pending = P.map.size + T.map.size + M.map.size;
  const changedCount = changedP.size + changedT.size + changedM.size;
  const editable = data.editable;
  const editP = (f: (n: Player3ds) => void) => { if (p && editable) P.edit(p, f); };
  const editT = (f: (n: Technique3ds) => void) => { if (tech && data.techniques_editable) T.edit(tech, f); };
  const editM = (f: (n: Team3ds) => void) => { if (team && data.teams_editable) M.edit(team, f); };
  const canEdit = { players: editable, techniques: data.techniques_editable, teams: data.teams_editable, items: false, curves: false }[tab];
  const resetAll = () => {
    const back = <X extends { id: number }>(g: X[]) => new Map(g.map((x) => [x.id, structuredClone(x)]));
    P.setMap(back(data.game_players)); T.setMap(back(data.game_techniques)); M.setMap(back(data.game_teams));
  };
  const save = async () => {
    setBusy(true);
    setSaveError(null);
    try {
      // Every record the mod changes (in this language) or changed here: Rust drops those like the game.
      const sent = <X extends { id: number }>(all: X[], gameOf: Map<number, X>, map: Map<number, X>, get: (x: X) => X) => all.filter((x) => gameOf.has(x.id) || map.has(x.id)).map(get);
      const n = await editor3dsSave(data.lang, sent(data.players, gameP, P.map, P.get), sent(data.techniques, gameT, T.map, T.get), sent(data.teams, gameM, M.map, M.get), data.text_lang);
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
  const tabs: Tab[] = ["players", "techniques", ...(data.teams.length ? ["teams" as const] : []), "items", "curves"];
  const tip = canEdit ? t("editor.ie3EditTip") : t("editor.ie3Tip", { lang: names });

  return (
    <>
      <div className="ttl ed-ttl"><h1>{t("editor.title")}</h1><span>{which}{editable ? changedCount > 0 && <> · {t("editor.changed", { count: changedCount })}</> : <> · {t("editor.readOnly")}</>}</span></div>
      <div className="tools">
        {tabs.map((k) => (
          <Sk key={k} size="sm" on={tab === k} onClick={() => { setTab(k); setSel(null); }}>{t(`editor.${k}`)}</Sk>
        ))}
        {editable && changedCount > 0 && <Sk size="sm" disabled={busy} onClick={resetAll}>{t("editor.resetAll")}</Sk>}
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
            {(tab === "players" || tab === "techniques" || tab === "teams") && editable && data.langs.length > 1 && (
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
              if (tab === "players") { const x = r as Player3ds; return row(x.id, x.position || `ID ${x.uid}`, x.name, `${el(x.element)} · ${curveName(x.curve)}`, changedP.has(x.id)); }
              if (tab === "techniques") { const x = r as Technique3ds; return row(x.id, kind(x.kind), x.name, `${el(x.element)} · ${t("editor.power")} ${x.power} · ${t("editor.tp")} ${x.tp}`, changedT.has(x.id)); }
              if (tab === "teams") { const x = r as Team3ds; return row(x.id, t("editor.members", { count: x.places.filter(([u]) => u).length }), x.name, t("editor.formationNo", { id: x.formation }), changedM.has(x.id)); }
              if (tab === "items") { const x = r as Editor3dsData["items"][number]; return row(x.id, "", x.name, t("editor.itemIndex", { id: x.id })); }
              const c = r as Editor3dsData["curves"][number];
              return row(c.id, t("editor.members", { count: c.players }), curveName(c.id), `${t("editor.level99")}${t("editor.colon")}${num(c.xp[c.xp.length - 1])}`);
            }} />
          <div className="tip"><Icon name={canEdit ? "save" : "lock"} /> {tip}</div>
        </div>
        {picked && (
          <div className="vp ed-detail">
            <div className="ed-head">
              <h2>{p?.name ?? tech?.name ?? team?.name ?? item?.name ?? curveName(picked.id)}</h2>
              {(p || tech || team) && canEdit ? <Sk size="sm" onClick={() => {
                if (p) P.reset(p, gameP.get(p.id)); else if (tech) T.reset(tech, gameT.get(tech.id)); else if (team) M.reset(team, gameM.get(team.id));
              }}>{t("editor.reset")}</Sk> : <span className="ver">#{picked.id}</span>}
            </div>
            {p && <div className="ed-grid">
              <label>{t("editor.name")}<input value={p.name} maxLength={NAME_MAX} readOnly={!editable} onChange={(e) => editP((n) => { n.name = e.target.value; })} /></label>
              <label>{t("editor.short")}<input value={p.short} maxLength={SHORT_MAX} readOnly={!editable} onChange={(e) => editP((n) => { n.short = e.target.value; })} /></label>
              <label>{t("editor.position")}<select value={p.position} disabled={!editable} onChange={(e) => editP((n) => { n.position = e.target.value as Player3ds["position"]; })}>
                {!p.position && <option value="">—</option>}
                {positions.map((o) => <option key={o} value={o}>{t(`editor.positions.${o}`)}</option>)}</select></label>
              <label>{t("editor.element")}<select value={p.element} disabled={!editable} onChange={(e) => editP((n) => { n.element = e.target.value as Element; })}>
                {!p.element && <option value="">—</option>}
                {elements.map((o) => <option key={o} value={o}>{el(o)}</option>)}</select></label>
              <label>{t("editor.curve")}<select value={p.curve} disabled={!editable} onChange={(e) => editP((n) => { n.curve = Number(e.target.value); })}>
                {!curves.has(p.curve) && <option value={p.curve}>{curveName(p.curve)}</option>}
                {[...curves.values()].map((c) => <option key={c.id} value={c.id}>{curveName(c.id)}</option>)}</select></label>
              <label>{t("editor.uid")}<input value={p.uid} readOnly /></label>
              <label className="ed-tog">{t("editor.female")}<Toggle on={p.female} onChange={editable ? (on) => editP((n) => { n.female = on; }) : undefined} /></label>
            </div>}
            {p && editable && <div className="ed-note">{t("editor.ie3LangNote", { lang: names })}</div>}
            {p?.stats && <>
              <table className="ed-table">
                <thead><tr><td /><th>{t("editor.level1")}</th><th>{t("editor.level99")}</th></tr></thead>
                <tbody>
                  {STAT_ROWS.map((k, s) => {
                    const label = k === "fp" || k === "tp" ? t(`editor.${k}`) : t(`editor.stats.${k}`);
                    return <tr key={k}><th>{label}</th>{[0, 1].map((i) => <td key={i}>
                      <Num label={`${label} · ${t(i ? "editor.level99" : "editor.level1")}`} value={p.stats!.values[s][i]} max={255} disabled={!data.stats} onChange={(n) => editP((m) => { m.stats!.values[s][i] = n; })} />
                    </td>)}</tr>;
                  })}
                </tbody>
              </table>
              <div className="ed-note">{t("editor.ie3StatsNote")}</div>
              <div className="ed-sub">{t("editor.moves")}</div>
              {p.stats.techniques.map(({ id, level }, i) => (
                <div key={i} className="ed-move">
                  <select aria-label={`${t("editor.moves")} ${i + 1}`} value={id} disabled={!data.stats} onChange={(e) => editP((m) => {
                    const x = m.stats!.techniques[i]; x.id = Number(e.target.value); if (!x.id) x.level = 0; else if (!x.level) x.level = 1;
                  })}>
                    <option value={0}>—</option>
                    {!techName.has(id) && id > 0 && <option value={id}>#{id}</option>}
                    {techniques.map((o) => <option key={o.id} value={o.id}>{o.name} · {kind(o.kind)}</option>)}
                  </select>
                  <label>{t("editor.learnt")}<Num value={level} min={id ? 1 : 0} max={LEARN_EVENT} disabled={!data.stats || !id} onChange={(n) => editP((m) => { m.stats!.techniques[i].level = n; })} /></label>
                </div>
              ))}
              <div className="ed-note">{t("editor.learntNote")}</div>
            </>}
            {tech && <>
              <div className="ed-grid">
                <label>{t("editor.name")}<input value={tech.name} maxLength={TECH_NAME_MAX} readOnly={!data.techniques_editable} onChange={(e) => editT((m) => { m.name = e.target.value; })} /></label>
                <label>{t("editor.kind")}<select value={tech.kind} disabled={!data.techniques_editable} onChange={(e) => editT((m) => { m.kind = e.target.value as TechniqueKind3ds; })}>
                  {kinds.map((k) => <option key={k} value={k}>{kind(k)}</option>)}</select></label>
                <label>{t("editor.element")}<select value={tech.element} disabled={!data.techniques_editable} onChange={(e) => editT((m) => { m.element = e.target.value as Element; })}>
                  {!tech.element && <option value="">—</option>}
                  {elements.map((o) => <option key={o} value={o}>{el(o)}</option>)}</select></label>
                <label>{t("editor.power")}<Num value={tech.power} max={255} disabled={!data.techniques_editable} onChange={(n) => editT((m) => { m.power = n; })} /></label>
                <label>{t("editor.tp")}<Num value={tech.tp} max={65535} disabled={!data.techniques_editable} onChange={(n) => editT((m) => { m.tp = n; })} /></label>
              </div>
              {tech.partners > 0 && <div className="kv"><span>{t("editor.together")}</span><b>{t("editor.members", { count: tech.partners + 1 })}</b></div>}
              {data.techniques_editable && <div className="ed-note">{t("editor.ie3TextNote", { lang: textNames })}</div>}
              {data.techniques_editable && <div className="ed-note">{t("editor.ie3PictureNote")}</div>}
            </>}
            {team && (() => { const last = team.places.reduce((a, [u], i) => (u ? i : a), -1); const shown = Math.min(team.places.length, Math.max(16, last + 2)); return <>
              <div className="ed-grid">
                <label>{t("editor.teamName")}<input value={team.name} maxLength={TEAM_NAME_MAX} readOnly={!data.teams_editable} onChange={(e) => editM((m) => { m.name = e.target.value; })} /></label>
                <label>{t("editor.captain")}<select value={team.captain} disabled={!data.teams_editable} onChange={(e) => editM((m) => { m.captain = Number(e.target.value); })}>
                  <option value={0}>—</option>
                  {team.captain > 0 && !team.places.some(([u]) => u === team.captain) && <option value={team.captain}>{byUid.get(team.captain) ?? `#${team.captain}`}</option>}
                  {[...new Set(team.places.map(([u]) => u).filter(Boolean))].map((u) => <option key={u} value={u}>{byUid.get(u) ?? `#${u}`}</option>)}</select></label>
                <label>{t("editor.formation")}<select value={team.formation} disabled={!data.teams_editable} onChange={(e) => editM((m) => { m.formation = Number(e.target.value); })}>
                  {!formations.includes(team.formation) && <option value={team.formation}>{t("editor.formationNo", { id: team.formation })}</option>}
                  {formations.map((f) => <option key={f} value={f}>{t("editor.formationNo", { id: f })}</option>)}</select></label>
                <label>{t("editor.kit")}<select value={team.kit} disabled={!data.teams_editable} onChange={(e) => editM((m) => { m.kit = Number(e.target.value); })}>
                  {!kits.has(team.kit) && <option value={team.kit}>#{team.kit}</option>}
                  {[...kits].map(([k, name]) => <option key={k} value={k}>{t("editor.kitOf", { name })}</option>)}</select></label>
              </div>
              <div className="ed-note">{t("editor.ie3FormationNote")}</div>
              {data.teams_editable && <div className="ed-note">{t("editor.ie3TextNote", { lang: textNames })}</div>}
              {data.teams_editable && <div className="ed-note">{t("editor.ie3PictureNote")}</div>}
              <div className="ed-sub">{t("editor.places")}</div>
              <div className="ed-place ed-place-head"><span>{t("editor.player")}</span><span>{t("editor.shirt")}</span></div>
              <datalist id="ed3-people">{people}</datalist>
              {team.places.slice(0, shown).map(([u, n], i) => (
                <Place key={i} uid={u} shirt={n} names={byUid} label={`${t("editor.places")} ${i + 1}`} disabled={!data.teams_editable}
                  onChange={(uid, shirt) => editM((m) => { m.places[i] = [uid, uid ? shirt : 0]; if (!uid && m.captain === u) m.captain = 0; })} />
              ))}
              <div className="ed-note">{t("editor.teamNote")}</div>
            </>; })()}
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
            <div className="ed-sub">{t("editor.readFrom")}</div>
            <div className="ed-note ed-src">{data.sources.map((s) => <code key={s}>{s}</code>)}</div>
          </div>
        )}
      </div>
    </>
  );
}
