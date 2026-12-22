import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { createPortal } from "react-dom";
import { Empty, Region, Sk, Tag, Toggle } from "../components/ui";
import { SaveEditor } from "../components/SaveEditor";
import { FormationEditor } from "../components/FormationEditor";
import { VirtualList } from "../components/VirtualList";
import { Icon, LineIcon } from "../icons/Icon";
import { editorData, editorSave, gameName } from "../data/source";
import type { EditorData, Formation, Game, Element, Item, Match, Objective, Player, Rule, Save, Shop, Team, Technique } from "../data/types";
import { errorText } from "../lib/errors";
import { cartridgeLanguages } from "../lib/format";
import { OBJECTIVES, ROLE_COLORS, clock, countMatters, firstHalf, spotsOfPlaces, withKind } from "../lib/editorRules";
import { filterByQuery, foldQuery, resolveSelectedItem } from "../lib/virtualList";

// The editor (roadmap 4.3.b): the players and special techniques of the player's cartridge,
// changed here and kept as the "editor" mod (BPS patches: no game data in it). Rust: editor.rs.

type Tab = "players" | "techniques" | "teams" | "formations" | "matches" | "items" | "shops";
const SHOP_ITEMS = 32;
const gives = ["drink", "food", "meal"];
const positions: Player["position"][] = ["GK", "DF", "MF", "FW"];
const elements: Element[] = ["wind", "wood", "fire", "earth"];
const stats = ["kick", "body", "control", "guard", "speed", "stamina", "guts"] as const;
const EDITOR_ROW_HEIGHT = 48;
const EDITOR_ROW_GAP = 5;

function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => same(v, b[i]));
  }
  const oa = a as Record<string, unknown>, ob = b as Record<string, unknown>;
  const ka = Object.keys(oa).filter((k) => oa[k] !== undefined);
  const kb = Object.keys(ob).filter((k) => ob[k] !== undefined);
  return ka.length === kb.length && ka.every((k) => Object.prototype.hasOwnProperty.call(ob, k) && same(oa[k], ob[k]));
}

/** The stat tables' columns (level 1, level 99, growth curve). */
const cols = ["editor.level1", "editor.level99", "editor.curve"];

function Num({ value, max, onChange, label }: { value: number; max: number; onChange: (v: number) => void; label?: string }) {
  return <input className="ed-num" type="number" min={0} max={max} value={value} aria-label={label}
    onChange={(e) => onChange(Math.max(0, Math.min(max, Math.round(Number(e.target.value) || 0))))} />;
}

/** The formation's players on the team's half of the field (fmt.pkb: role and first point of each player). */
function Pitch({ spots, title }: { spots: [number, number, number][]; title: string }) {
  return (
    <svg className="ed-pitch" viewBox="0 1700 4096 2496" role="img" aria-label={title}>
      <rect x="40" y="1740" width="4016" height="2416" className="ed-pitch-line" />
      <line x1="40" y1="2048" x2="4056" y2="2048" className="ed-pitch-line" />
      <circle cx="2048" cy="2048" r="380" className="ed-pitch-line" />
      <rect x="1100" y="3560" width="1896" height="596" className="ed-pitch-line" />
      {spots.map(([role, x, y], i) => <circle key={i} cx={x} cy={y} r="120" fill={ROLE_COLORS[role] ?? ROLE_COLORS[0]} />)}
    </svg>
  );
}

/** A place of a team: the player typed or picked by name (a list shared by every place), and the shirt number. */
function Place({ uid, number, names, onChange }: { uid: number; number: number; names: Map<number, string>; onChange: (uid: number, number: number) => void }) {
  const label = (u: number) => (u ? `${names.get(u) ?? "?"} · #${u}` : "");
  const [text, setText] = useState(label(uid));
  useEffect(() => setText(label(uid)), [uid, names]); // eslint-disable-line react-hooks/exhaustive-deps
  const pick = (v: string) => {
    setText(v);
    if (!v.trim()) return onChange(0, 0);
    const m = /#(\d+)$/.exec(v);
    if (m && names.has(Number(m[1]))) onChange(Number(m[1]), number || 1);
  };
  return (
    <div className="ed-place">
      <input list="ed-people" value={text} onChange={(e) => pick(e.target.value)} onBlur={() => setText(label(uid))} />
      <Num value={number} max={255} onChange={(n) => onChange(uid, n)} />
    </div>
  );
}

export function Editor({ game, chosenSave, running = false, onNote }: {
  game: Game;
  /** The save chosen on the Saves page: the techniques a player already knows are changed there. */
  chosenSave?: Save | null;
  running?: boolean;
  onNote: (n: { text: string; error?: boolean }) => void;
}) {
  const { t } = useTranslation();
  // The version whose tables are edited, with its region and language ("Tempête de Feu FR Français").
  const which = (
    <span className="ed-game">
      {gameName(t, game)}{" "}
      <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />
    </span>
  );
  const [data, setData] = useState<EditorData | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("players");
  const [query, setQuery] = useState("");
  const [sel, setSel] = useState<number | null>(null);
  const [players, setPlayers] = useState<Map<number, Player>>(new Map());   // unsaved changes
  const [techs, setTechs] = useState<Map<number, Technique>>(new Map());
  const [teams, setTeams] = useState<Map<number, Team>>(new Map());
  const [matches, setMatches] = useState<Map<number, Match>>(new Map());
  const [items, setItems] = useState<Map<number, Item>>(new Map());
  const [shops, setShops] = useState<Map<number, Shop>>(new Map());
  const [rules, setRules] = useState<Map<number, Rule>>(new Map());
  const [forms, setForms] = useState<Map<number, Formation>>(new Map());
  const [busy, setBusy] = useState(false);
  // The save editor opened from a player's techniques (its uid), over the whole window.
  const [knownFor, setKnownFor] = useState<number | null>(null);

  const load = async (isAlive?: () => boolean) => {
    const d = await editorData();
    if (isAlive && !isAlive()) return;
    setData(d);
    setPlayers(new Map()); setTechs(new Map()); setTeams(new Map());
    setMatches(new Map()); setItems(new Map()); setShops(new Map());
    setRules(new Map()); setForms(new Map());
    setError(null);
  };
  // Read again for another version; a region whose tables are not checked is not read at all.
  useEffect(() => {
    let alive = true;
    setSaveError(null);
    if (game.editor !== false) {
      load(() => alive).catch((e) => { if (alive) setError(e); });
    } else {
      setData(null);
      setError(null);
    }
    return () => { alive = false; };
  }, [game.id, game.editor]);

  const gameP = useMemo(() => new Map(data?.game_players.map((p) => [p.id, p])), [data]);
  const gameT = useMemo(() => new Map(data?.game_techniques.map((x) => [x.id, x])), [data]);
  const gameTm = useMemo(() => new Map(data?.game_teams.map((x) => [x.id, x])), [data]);
  const gameM = useMemo(() => new Map(data?.game_matches?.map((x) => [x.id, x])), [data]);
  const gameI = useMemo(() => new Map(data?.game_items?.map((x) => [x.id, x])), [data]);
  const gameS = useMemo(() => new Map(data?.game_shops?.map((x) => [x.id, x])), [data]);
  const gameR = useMemo(() => new Map(data?.game_rules?.map((x) => [x.id, x])), [data]);
  const gameF = useMemo(() => new Map(data?.game_formations?.map((x) => [x.id, x])), [data]);
  const allR = useMemo(() => data?.rules ?? [], [data]);
  const allF = useMemo(() => data?.formation_places ?? [], [data]);
  const allM = useMemo(() => data?.matches ?? [], [data]);
  const allI = useMemo(() => data?.items ?? [], [data]);
  const allS = useMemo(() => data?.shops ?? [], [data]);
  const itemName = useMemo(() => new Map(data?.items?.map((x) => [x.id, x.name])), [data]);
  // Each kit once, named after the first team that wears it in the game (the order of team.pkb).
  const kits = useMemo(() => { const m = new Map<number, string>(); data?.teams.forEach((x) => { const g = gameTm.get(x.id) ?? x; if (g.kit !== undefined && !m.has(g.kit)) m.set(g.kit, g.name); }); return m; }, [data, gameTm]);
  const teamOf = useMemo(() => new Map(data?.team_numbers), [data]);
  const byUid = useMemo(() => new Map(data?.players.map((p) => [p.uid, p.name])), [data]);
  const techName = useMemo(() => new Map(data?.techniques.map((x) => [x.id, x.name])), [data]);
  const peopleOptions = useMemo(
    () => (data?.players ?? []).map((p, i) => <option key={`${p.id}-${p.uid}-${i}`} value={`${p.name} · #${p.uid}`} />),
    [data],
  );
  const player = (p: Player) => players.get(p.id) ?? p;
  const tech = (x: Technique) => techs.get(x.id) ?? x;
  const team = (x: Team) => teams.get(x.id) ?? x;
  const match = (x: Match) => matches.get(x.id) ?? x;
  const item = (x: Item) => items.get(x.id) ?? x;
  const shop = (x: Shop) => shops.get(x.id) ?? x;
  const rule = (x: Rule) => rules.get(x.id) ?? x;
  const form = (x: Formation) => forms.get(x.id) ?? x;
  // Changed from the game: saved in the mod (and not put back) or changed here.
  const changedP = (p: Player) => { const g = gameP.get(p.id); return g ? !same(g, player(p)) : players.has(p.id); };
  const changedT = (x: Technique) => { const g = gameT.get(x.id); return g ? !same(g, tech(x)) : techs.has(x.id); };
  const changedTm = (x: Team) => { const g = gameTm.get(x.id); return g ? !same(g, team(x)) : teams.has(x.id); };
  const changedM = (x: Match) => { const g = gameM.get(x.id); return g ? !same(g, match(x)) : matches.has(x.id); };
  const changedI = (x: Item) => { const g = gameI.get(x.id); return g ? !same(g, item(x)) : items.has(x.id); };
  const changedS = (x: Shop) => { const g = gameS.get(x.id); return g ? !same(g, shop(x)) : shops.has(x.id); };
  const changedF = (x: Formation) => { const g = gameF.get(x.id); return g ? !same(g, form(x)) : forms.has(x.id) && !same(x, form(x)); };

  const rowsP = useMemo(
    () => (data && tab === "players"
      ? filterByQuery(data.players, query, (p, q) => {
        const cur = players.get(p.id) ?? p;
        return foldQuery(cur.name).includes(q) || foldQuery(cur.short).includes(q);
      })
      : []),
    [data, tab, query, players],
  );
  const rowsT = useMemo(
    () => (data && tab === "techniques" ? filterByQuery(data.techniques, query, (x, q) => foldQuery(x.name).includes(q)) : []),
    [data, tab, query],
  );
  const rowsTm = useMemo(
    () => (data && tab === "teams" ? filterByQuery(data.teams, query, (x, q) => foldQuery((teams.get(x.id) ?? x).name).includes(q)) : []),
    [data, tab, query, teams],
  );
  const formationName = (id: number) => data?.formations[id - 1] ?? `#${id}`;
  const rowsF = useMemo(
    () => (data && tab === "formations" ? filterByQuery(allF, query, (x, q) => foldQuery(data.formations[x.id - 1] ?? "").includes(q) || String(x.id) === q) : []),
    [data, tab, allF, query],
  );
  const rowsM = useMemo(
    () => (data && tab === "matches"
      ? filterByQuery(allM, query, (x, q) => {
        const cur = matches.get(x.id) ?? x;
        const opp = teamOf.get(cur.opponent) ?? `#${cur.opponent}`;
        return foldQuery(opp).includes(q) || String(x.number) === q;
      })
      : []),
    [data, tab, allM, query, matches, teamOf],
  );
  const rowsI = useMemo(
    () => (data && tab === "items" ? filterByQuery(allI, query, (x, q) => foldQuery(x.name).includes(q)) : []),
    [data, tab, allI, query],
  );
  const rowsS = useMemo(
    () => (data && tab === "shops" ? filterByQuery(allS, query, (x, q) => foldQuery(x.name).includes(q)) : []),
    [data, tab, allS, query],
  );
  const changedCount = useMemo(() => {
    if (!data) return 0;
    const countChanged = <T extends { id: number }>(
      list: readonly T[],
      base: Map<number, T>,
      edits: Map<number, T>,
    ) => list.reduce((n, r) => {
      const g = base.get(r.id);
      const cur = edits.get(r.id) ?? r;
      return n + ((g ? !same(g, cur) : edits.has(r.id)) ? 1 : 0);
    }, 0);
    return countChanged(data.players, gameP, players)
      + countChanged(data.techniques, gameT, techs)
      + countChanged(data.teams, gameTm, teams)
      + countChanged(allM, gameM, matches)
      + countChanged(allI, gameI, items)
      + countChanged(allS, gameS, shops)
      + countChanged(allR, gameR, rules)
      + countChanged(allF, gameF, forms);
  }, [data, gameP, players, gameT, techs, gameTm, teams, allM, gameM, matches, allI, gameI, items, allS, gameS, shops, allR, gameR, rules, allF, gameF, forms]);

  if (game.editor === false) return (
    <>
      <div className="ttl"><h1>{t("editor.title")}</h1><span>{which}</span></div>
      <div className="page"><Empty icon="lock" title={t("editor.regionTitle", { region: game.region })} text={t("editor.regionText", { game: gameName(t, game), region: game.region })} /></div>
    </>
  );
  if (error != null) return (
    <>
      <div className="ttl"><h1>{t("editor.title")}</h1><span>{which}</span></div>
      <div className="page"><Empty icon="pen" title={t("editor.unavailable")} text={errorText(error, t)} /></div>
    </>
  );
  if (!data) return <div className="ttl"><h1>{t("editor.title")}</h1><span>{t("editor.loading")}</span></div>;

  // Inazuma Eleven 1: a match plays two sequences, P<n> and a second one SR_<nnn> (0: none); no music player titles.
  const ie1 = data.game === "ie1";
  const titles = data.music_titles ?? [];
  const pTrack = (n: number) => `P${String(n).padStart(2, "0")}`;
  const srTrack = (n: number) => `SR_${String(n).padStart(3, "0")}`;
  const musicOf = (m: Match) => (ie1 && m.music_sr ? `${pTrack(m.music)} + ${srTrack(m.music_sr)}` : pTrack(m.music));
  const opponent = (n: number) => teamOf.get(n) ?? `#${n}`;
  const pending = players.size + techs.size + teams.size + matches.size + items.size + shops.size + rules.size + forms.size;

  const save = async () => {
    setBusy(true);
    setSaveError(null);
    try {
      // Every record that the mod changes or that was changed here: Rust drops those like the game.
      const ps = data.players.filter((p) => gameP.has(p.id) || players.has(p.id)).map(player);
      const ts = data.techniques.filter((x) => gameT.has(x.id) || techs.has(x.id)).map(tech);
      const tms = data.teams.filter((x) => gameTm.has(x.id) || teams.has(x.id)).map(team);
      const ms = allM.filter((x) => gameM.has(x.id) || matches.has(x.id)).map(match);
      const is = allI.filter((x) => gameI.has(x.id) || items.has(x.id)).map(item);
      const ss = allS.filter((x) => gameS.has(x.id) || shops.has(x.id)).map(shop);
      const rs = allR.filter((x) => gameR.has(x.id) || rules.has(x.id)).map(rule);
      const fs = allF.filter((x) => gameF.has(x.id) || forms.has(x.id)).map(form);
      const n = await editorSave(ps, ts, tms, ms, is, ss, rs, fs);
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

  const p = tab === "players" ? resolveSelectedItem(data.players, rowsP, sel) : undefined;
  const x = tab === "techniques" ? resolveSelectedItem(data.techniques, rowsT, sel) : undefined;
  const tm = tab === "teams" ? resolveSelectedItem(data.teams, rowsTm, sel) : undefined;
  const mt = tab === "matches" ? resolveSelectedItem(allM, rowsM, sel) : undefined;
  const editM = (change: Partial<Match>) => { if (mt) setMatches((prev) => new Map(prev).set(mt.id, { ...(prev.get(mt.id) ?? mt), ...change })); };
  const resetM = () => { if (!mt) return; setMatches((prev) => { const m = new Map(prev); const g = gameM.get(mt.id); if (g) m.set(mt.id, { ...g }); else m.delete(mt.id); return m; }); };
  // Every record back to the game's values (saved only with Save): the mod's records get the game's copy.
  const resetAll = () => {
    const back = <T extends { id: number }>(game: T[] | undefined) => new Map((game ?? []).map((x) => [x.id, structuredClone(x)]));
    setPlayers(back(data.game_players)); setTechs(back(data.game_techniques)); setTeams(back(data.game_teams));
    setMatches(back(data.game_matches)); setItems(back(data.game_items)); setShops(back(data.game_shops));
    setRules(back(data.game_rules)); setForms(back(data.game_formations));
  };
  const fm = tab === "formations" ? resolveSelectedItem(allF, rowsF, sel) : undefined;
  const resetF = () => { if (!fm) return; setForms((prev) => { const m = new Map(prev); const g = gameF.get(fm.id); if (g) m.set(fm.id, structuredClone(g)); else m.delete(fm.id); return m; }); };
  // The match's rule, shared by every match that has it: its objectives and first half.
  const ruleOf = (id: number) => allR.find((r) => r.id === id);
  const editR = (r: Rule, change: Partial<Rule>) => setRules((prev) => new Map(prev).set(r.id, { ...(prev.get(r.id) ?? r), ...change }));
  const resetR = (r: Rule) => setRules((prev) => { const m = new Map(prev); const g = gameR.get(r.id); if (g) m.set(r.id, structuredClone(g)); else m.delete(r.id); return m; });
  // The players' spots of a team's formation, with the points changed here and not saved yet.
  const spotsOf = (id: number): [number, number, number][] | undefined => {
    const f = forms.get(id);
    return f ? spotsOfPlaces(f.roles, f.places) : data.formation_spots?.[id - 1];
  };
  const it = tab === "items" ? resolveSelectedItem(allI, rowsI, sel) : undefined;
  const editI = (f: (q: Item) => void) => { if (!it) return; setItems((prev) => { const n = { ...(prev.get(it.id) ?? it) }; f(n); return new Map(prev).set(it.id, n); }); };
  const resetI = () => { if (!it) return; setItems((prev) => { const m = new Map(prev); const g = gameI.get(it.id); if (g) m.set(it.id, { ...g }); else m.delete(it.id); return m; }); };
  const sh = tab === "shops" ? resolveSelectedItem(allS, rowsS, sel) : undefined;
  const editS = (f: (q: Shop) => void) => { if (!sh) return; setShops((prev) => { const n = structuredClone(prev.get(sh.id) ?? sh); f(n); return new Map(prev).set(sh.id, n); }); };
  const resetS = () => { if (!sh) return; setShops((prev) => { const m = new Map(prev); const g = gameS.get(sh.id); if (g) m.set(sh.id, structuredClone(g)); else m.delete(sh.id); return m; }); };
  const editTm = (f: (q: Team) => void) => { if (!tm) return; setTeams((prev) => { const n = structuredClone(prev.get(tm.id) ?? tm); f(n); return new Map(prev).set(tm.id, n); }); };
  const resetTm = () => { if (!tm) return; setTeams((prev) => { const m = new Map(prev); const g = gameTm.get(tm.id); if (g) m.set(tm.id, structuredClone(g)); else m.delete(tm.id); return m; }); };
  const editP = (f: (q: Player) => void) => { if (!p) return; setPlayers((prev) => { const n = structuredClone(prev.get(p.id) ?? p); f(n); return new Map(prev).set(p.id, n); }); };
  const editT = (f: (q: Technique) => void) => { if (!x) return; setTechs((prev) => { const n = { ...(prev.get(x.id) ?? x) }; f(n); return new Map(prev).set(x.id, n); }); };
  const resetP = () => { if (!p) return; setPlayers((prev) => { const m = new Map(prev); const g = gameP.get(p.id); if (g) m.set(p.id, structuredClone(g)); else m.delete(p.id); return m; }); };
  const resetT = () => { if (!x) return; setTechs((prev) => { const m = new Map(prev); const g = gameT.get(x.id); if (g) m.set(x.id, { ...g }); else m.delete(x.id); return m; }); };
  const el = (e: Element) => (e ? t(`editor.elements.${e}`) : "—");
  const listResetKey = `${game.id}:${tab}:${query}`;
  const emptyList = <div className="tip">{t("editor.none")}</div>;

  return (
    <>
      <div className="ttl ed-ttl"><h1>{t("editor.title")}</h1><span>{which}{changedCount > 0 && <> · {t("editor.changed", { count: changedCount })}</>}</span></div>
      <div className="tools">
        {(["players", "techniques", "teams", ...(allF.length ? ["formations"] : []), ...(data.matches ? ["matches"] : []), ...(data.items ? ["items", "shops"] : [])] as Tab[]).map((k) => (
          <Sk key={k} size="sm" on={tab === k} onClick={() => { setTab(k); setSel(null); }}>{t(`editor.${k}`)}</Sk>
        ))}
        {changedCount > 0 && <Sk size="sm" disabled={busy} onClick={resetAll}>{t("editor.resetAll")}</Sk>}
        <Sk size="sm" icon="save" on={pending > 0} disabled={busy} onClick={save}>{pending ? t("editor.save", { count: pending }) : t("editor.saveNone")}</Sk>
      </div>
      <div className="page split ed">
        <div className="list ed-list">
          <div className="ed-scope" role="note"><Icon name="lock" /><div><b>{t("editor.scope")}</b><span>{t("editor.tip")}</span></div></div>
          {saveError && (
            <div className="msg-err ed-err" role="alert">
              <span>{saveError}</span>
              <button type="button" className="sk icb" title={t("app.close")} onClick={() => setSaveError(null)}><LineIcon name="x" /></button>
            </div>
          )}
          <label className="search-in ed-search"><LineIcon name="search" /><input value={query} placeholder={t("editor.search")} onChange={(e) => { setQuery(e.target.value); setSel(null); }} /></label>
          {tab === "players" && (
            <VirtualList items={rowsP} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = player(r);
              return (
                <button className={`row ed-row${r.id === p?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{v.position}</span>
                  <div><b>{v.name}{changedP(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{v.short} · {el(v.element)}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "techniques" && (
            <VirtualList items={rowsT} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = tech(r);
              return (
                <button className={`row ed-row${r.id === x?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t(`editor.kinds.${v.kind}`)}</span>
                  <div><b>{v.name}{changedT(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{el(v.element)} · {t("editor.power")} {v.power} · {t("editor.tp")} {v.tp}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "teams" && (
            <VirtualList items={rowsTm} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = team(r);
              return (
                <button className={`row ed-row${r.id === tm?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t("editor.members", { count: v.places.filter(([u]) => u).length })}</span>
                  <div><b>{v.name}{changedTm(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{t("editor.captain")}{t("editor.colon")}{byUid.get(v.captain) ?? "—"}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "formations" && (
            <VirtualList items={rowsF} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const by = data.teams.filter((x) => team(x).formation === r.id);
              return (
                <button className={`row ed-row${r.id === fm?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t("editor.members", { count: r.roles.length })}</span>
                  <div><b>{formationName(r.id)}{changedF(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{by.length ? by.slice(0, 3).map((x) => team(x).name).join(", ") + (by.length > 3 ? "…" : "") : t("editor.fmNoTeam")}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "matches" && (
            <VirtualList items={rowsM} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = match(r);
              return (
                <button className={`row ed-row${r.id === mt?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t("editor.matchNumber", { number: r.number })}</span>
                  <div><b>{opponent(v.opponent)}{changedM(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{t("editor.opponent")} · {t("editor.opponentLevel")} {v.level}{ie1 && ` · ${musicOf(v)}`}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "items" && (
            <VirtualList items={rowsI} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = item(r);
              return (
                <button className={`row ed-row${r.id === it?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t(`editor.itemKinds.${v.kind}`)}</span>
                  <div><b>{v.name}{changedI(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{t("editor.price")} {v.price}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
          {tab === "shops" && (
            <VirtualList items={rowsS} itemHeight={EDITOR_ROW_HEIGHT} gap={EDITOR_ROW_GAP} className="ed-rows" innerClassName="ed-rows-inner" resetKey={listResetKey} empty={emptyList} getKey={(r) => r.id} renderItem={(r) => {
              const v = shop(r);
              return (
                <button className={`row ed-row${r.id === sh?.id ? " selected" : ""}`} onClick={() => setSel(r.id)}>
                  <span className="ed-pos">{t("editor.itemCount", { count: v.items.length })}</span>
                  <div><b>{v.name || `#${r.id}`}{changedS(r) && <Tag tone="solid">{t("editor.edited")}</Tag>}</b><small>{v.items.slice(0, 3).map((i) => itemName.get(i) ?? `#${i}`).join(", ")}</small></div>
                  <span className="ver">#{r.id}</span>
                </button>
              );
            }} />
          )}
        </div>
        {p && (() => { const v = player(p); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{v.name}</h2><Sk size="sm" onClick={resetP}>{t("editor.reset")}</Sk></div>
            <div className="ed-grid">
              <label>{t("editor.name")}<input value={v.name} maxLength={v.nickname != null ? 23 : 31} onChange={(e) => editP((n) => { n.name = e.target.value; })} /></label>
              <label>{t("editor.short")}<input value={v.short} maxLength={31} onChange={(e) => editP((n) => { n.short = e.target.value; })} /></label>
              {v.nickname != null && <label>{t("editor.nickname")}<input value={v.nickname} maxLength={15} title={t("editor.nicknameNote")} onChange={(e) => editP((n) => { n.nickname = e.target.value; })} /></label>}
              <label>{t("editor.position")}<select value={v.position} onChange={(e) => editP((n) => { n.position = e.target.value as Player["position"]; })}>
                {positions.map((o) => <option key={o} value={o}>{t(`editor.positions.${o}`)}</option>)}</select></label>
              <label>{t("editor.element")}<select value={v.element} onChange={(e) => editP((n) => { n.element = e.target.value as Element; })}>
                {elements.map((o) => <option key={o} value={o}>{el(o)}</option>)}</select></label>
              <label className="ed-tog">{t("editor.female")}<Toggle on={v.female} onChange={(on) => editP((n) => { n.female = on; })} /></label>
            </div>
            <table className="ed-table">
              <thead><tr><td /><th>{t("editor.level1")}</th><th>{t("editor.level99")}</th><th>{t("editor.curve")}</th></tr></thead>
              <tbody>
                {(["fp", "tp"] as const).map((k) => (
                  <tr key={k}><th>{t(`editor.${k}`)}</th>{[0, 1, 2].map((i) => <td key={i}><Num label={`${t(`editor.${k}`)} · ${t(cols[i])}`} value={v[k][i]} max={i === 2 ? 5 : 999} onChange={(n) => editP((m) => { m[k][i] = n; })} /></td>)}</tr>
                ))}
                {stats.map((k, s) => (
                  <tr key={k}><th>{t(`editor.stats.${k}`)}</th>{[0, 1, 2].map((i) => <td key={i}><Num label={`${t(`editor.stats.${k}`)} · ${t(cols[i])}`} value={v.stats[s][i]} max={i === 2 ? 5 : 255} onChange={(n) => editP((m) => { m.stats[s][i] = n; })} /></td>)}</tr>
                ))}
              </tbody>
            </table>
            {(v.transfer || v.search) && <>
              <div className="ed-sub">{t("editor.recruit")}</div>
              <table className="ed-table">
                <thead><tr><td /><th>{t("editor.recruitLevel")}</th><th>{t("editor.recruitCost")}</th></tr></thead>
                <tbody>
                  {(["transfer", "search"] as const).map((k) => { const x = v[k]; return x && (
                    <tr key={k}><th>{t(k === "search" ? "editor.searchPlace" : "editor.transfer")}</th>
                      <td><Num label={`${t(k === "search" ? "editor.searchPlace" : "editor.transfer")} · ${t("editor.recruitLevel")}`} value={x[0]} max={99} onChange={(n) => editP((m) => { m[k]![0] = Math.max(1, n); })} /></td>
                      <td><Num label={`${t(k === "search" ? "editor.searchPlace" : "editor.transfer")} · ${t("editor.recruitCost")}`} value={x[1]} max={65535} onChange={(n) => editP((m) => { m[k]![1] = n; })} /></td></tr>); })}
                </tbody>
              </table>
              <div className="ed-note">{t("editor.recruitNote", { count: data.players.filter((o) => o.price === v.price).length })}</div>
            </>}
            <div className="ed-sub">{t("editor.moves")}</div>
            <div className="ed-known">
              <span>{t("editor.knownNote", { name: v.short || v.name })}</span>
              {chosenSave
                ? <Sk size="sm" icon="sliders" disabled={running} onClick={() => setKnownFor(v.uid)}>{t("editor.knownEdit", { name: v.short || v.name })}</Sk>
                : <small>{t("editor.knownNoSave")}</small>}
            </div>
            {v.techniques.map(([id, level], i) => (
              <div key={i} className="ed-move">
                <select aria-label={`${t("editor.moves")} ${i + 1}`} value={id} onChange={(e) => editP((m) => { m.techniques[i][0] = Number(e.target.value); if (!m.techniques[i][0]) m.techniques[i][1] = 0; else if (!m.techniques[i][1]) m.techniques[i][1] = 1; })}>
                  <option value={0}>—</option>
                  {!techName.has(id) && id > 0 && <option value={id}>#{id}</option>}
                  {data.techniques.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
                </select>
                <label>{t("editor.learnt")}<Num value={level} max={100} onChange={(n) => editP((m) => { m.techniques[i][1] = n; })} /></label>
              </div>
            ))}
            <div className="ed-note">{t("editor.learntNote")}</div>
          </div>); })()}
        {x && (() => { const v = tech(x); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{v.name}</h2><Sk size="sm" onClick={resetT}>{t("editor.reset")}</Sk></div>
            <div className="kv"><span>{t("editor.kind")}</span><b>{t(`editor.kinds.${v.kind}`)}</b></div>
            {(v.players ?? 1) > 1 && <div className="kv"><span>{t("editor.together")}</span><b>{t("editor.members", { count: v.players })}</b></div>}
            {v.partner_technique !== undefined && <div className="kv"><span>{t("editor.partner")}</span><b>{t("editor.partnerTechnique", { name: techName.get(v.partner_technique) ?? `#${v.partner_technique}` })}</b></div>}
            {v.partner_element && <div className="kv"><span>{t("editor.partner")}</span><b>{t("editor.partnerElement", { element: el(v.partner_element) })}</b></div>}
            <div className="ed-grid">
              <label>{t("editor.tp")}<Num value={v.tp} max={999} onChange={(n) => editT((m) => { m.tp = n; })} /></label>
              <label>{t("editor.power")}<Num value={v.power} max={999} onChange={(n) => editT((m) => { m.power = n; })} /></label>
              <label>{t("editor.element")}<select value={v.element} onChange={(e) => editT((m) => { m.element = e.target.value as Element; })}>
                {elements.map((o) => <option key={o} value={o}>{el(o)}</option>)}</select></label>
            </div>
            <div className="ed-note">{t("editor.nameNote")}</div>
          </div>); })()}
        {tm && (() => { const v = team(tm); const last = v.places.reduce((a, [u], i) => (u ? i : a), -1); const shown = Math.min(v.places.length, Math.max(16, last + 2)); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{v.name}</h2><Sk size="sm" onClick={resetTm}>{t("editor.reset")}</Sk></div>
            <div className="ed-grid">
              <label>{t("editor.teamName")}<input value={v.name} maxLength={31} onChange={(e) => editTm((n) => { n.name = e.target.value; })} /></label>
              <label>{t("editor.captain")}<select value={v.captain} onChange={(e) => editTm((n) => { n.captain = Number(e.target.value); })}>
                {!v.places.some(([u]) => u === v.captain) && <option value={v.captain}>{byUid.get(v.captain) ?? `#${v.captain}`}</option>}
                {[...new Set(v.places.map(([u]) => u).filter(Boolean))].map((u) => <option key={u} value={u}>{byUid.get(u) ?? `#${u}`}</option>)}</select></label>
              {v.formation !== undefined && data.formations.length > 0 && <label>{t("editor.formation")}<select value={v.formation} onChange={(e) => editTm((n) => { n.formation = Number(e.target.value); })}>
                {data.formations.map((f, i) => ({ f, id: i + 1 })).filter(({ f, id }) => /^[0-9-]+$/.test(f) || id === v.formation)
                  .map(({ f, id }) => <option key={id} value={id}>{t("editor.formationName", { name: f, id })}</option>)}</select></label>}
              {v.kit !== undefined && <label>{t("editor.kit")}<select value={v.kit} onChange={(e) => editTm((n) => { n.kit = Number(e.target.value); })}>
                {[...kits].map(([k, name]) => <option key={k} value={k}>{t("editor.kitOf", { name })}</option>)}</select></label>}
              {v.equipment && allI.length > 0 && (["boots", "boots", "gloves"] as const).map((kind, i) => (
                <label key={i}>{t(i === 1 ? "editor.boots2" : `editor.${kind}`)}<select value={v.equipment![i]} onChange={(e) => editTm((n) => { n.equipment![i] = Number(e.target.value); })}>
                  {!allI.some((o) => o.id === v.equipment![i] && o.kind === kind) && <option value={v.equipment![i]}>{itemName.get(v.equipment![i]) ?? `#${v.equipment![i]}`}</option>}
                  {allI.filter((o) => o.kind === kind).map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}</select></label>
              ))}
            </div>
            {v.formation !== undefined && spotsOf(v.formation)?.length ? (<>
              <Pitch spots={spotsOf(v.formation)!} title={t("editor.formationName", { name: data.formations[v.formation - 1], id: v.formation })} />
              {allF.some((f) => f.id === v.formation) && <Sk size="sm" icon="pen" onClick={() => { setTab("formations"); setQuery(""); setSel(v.formation!); }}>{t("editor.fmOpen")}</Sk>}
            </>) : null}
            <div className="ed-sub">{t("editor.places")}</div>
            <div className="ed-place ed-place-head"><span>{t("editor.player")}</span><span>{t("editor.shirt")}</span></div>
            <datalist id="ed-people">{peopleOptions}</datalist>
            {v.places.slice(0, shown).map(([u, n], i) => (
              <Place key={i} uid={u} number={n} names={byUid} onChange={(uid, number) => editTm((m) => { m.places[i] = [uid, number]; })} />
            ))}
            <div className="ed-note">{t("editor.teamNote")}</div>
          </div>); })()}
        {it && (() => { const v = item(it); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{v.name}</h2><Sk size="sm" onClick={resetI}>{t("editor.reset")}</Sk></div>
            <div className="kv"><span>{t("editor.kind")}</span><b>{t(`editor.itemKinds.${v.kind}`)}</b></div>
            {v.kind === "manual" && <div className="kv"><span>{t("editor.teaches")}</span><b>{techName.get(v.value) ?? `#${v.value}`}</b></div>}
            <div className="ed-grid">
              <label>{t("editor.price")}<Num value={v.price} max={65535} onChange={(n) => editI((m) => { m.price = n; })} /></label>
              {gives.includes(v.kind) && <label>{t("editor.gives")}<Num value={v.value} max={999} onChange={(n) => editI((m) => { m.value = n; })} /></label>}
            </div>
            <div className="ed-note">{t(gives.includes(v.kind) ? "editor.givesNote" : "editor.itemNote")}</div>
          </div>); })()}
        {sh && (() => { const v = shop(sh); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{v.name || `#${sh.id}`}</h2><Sk size="sm" onClick={resetS}>{t("editor.reset")}</Sk></div>
            <div className="ed-sub">{t("editor.sells")}</div>
            {v.items.map((id, i) => (
              <div key={i} className="ed-move">
                <select aria-label={`${t("editor.sells")} ${i + 1}`} value={id} onChange={(e) => editS((m) => { m.items[i] = Number(e.target.value); })}>
                  {!itemName.has(id) && <option value={id}>#{id}</option>}
                  {allI.map((o) => <option key={o.id} value={o.id}>{o.name} · {item(o).price}</option>)}
                </select>
                {v.items.length > 1 && <Sk size="sm" onClick={() => editS((m) => { m.items.splice(i, 1); })}>{t("editor.remove")}</Sk>}
              </div>
            ))}
            {v.items.length < SHOP_ITEMS && allI.length > 0 && <Sk size="sm" onClick={() => editS((m) => { m.items.push(allI[0].id); })}>{t("editor.addItem")}</Sk>}
            <div className="ed-note">{t("editor.shopNote")}</div>
          </div>); })()}
        {fm && (() => { const v = form(fm); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{t("editor.formationName", { name: formationName(fm.id), id: fm.id })}</h2></div>
            {v.places.length ? (
              <FormationEditor key={fm.id} formation={v} original={gameF.get(fm.id) ?? fm} name={formationName(fm.id)}
                usedBy={data.teams.filter((x) => team(x).formation === fm.id).map((x) => team(x).name)}
                onChange={(places) => setForms((prev) => new Map(prev).set(fm.id, { ...v, places }))} onReset={resetF} />
            ) : <div className="ed-note">{t("editor.fmEmpty")}</div>}
          </div>); })()}
        {mt && (() => { const v = match(mt); return (
          <div className="vp ed-detail">
            <div className="ed-head"><h2>{t("editor.matchNumber", { number: mt.number })}</h2><Sk size="sm" onClick={resetM}>{t("editor.reset")}</Sk></div>
            <div className="ed-grid">
              <label>{t("editor.opponent")}<select value={v.opponent} onChange={(e) => editM({ opponent: Number(e.target.value) })}>
                {!teamOf.has(v.opponent) && <option value={v.opponent}>#{v.opponent}</option>}
                {(data.team_numbers ?? []).map(([n, name]) => <option key={n} value={n}>{name} · #{n}</option>)}</select></label>
              <label>{t("editor.opponentLevel")}<Num value={v.level} max={99} onChange={(n) => editM({ level: Math.max(1, n) })} /></label>
              <label>{t("editor.field")}<select value={v.field} onChange={(e) => editM({ field: Number(e.target.value) })}>
                {[...new Set([v.field, ...allM.map((o) => gameM.get(o.id)?.field ?? o.field)])].sort((a, b) => a - b).map((f) => (
                  <option key={f} value={f}>{t("editor.fieldOf", { id: f, matches: allM.filter((o) => (gameM.get(o.id)?.field ?? o.field) === f).map((o) => o.number).slice(0, 4).join(", ") })}</option>))}</select></label>
              <label>{t("editor.rule")}<select value={v.rule} onChange={(e) => editM({ rule: Number(e.target.value) })}>
                {!(data.rules ?? []).some((r) => r.id === v.rule) && <option value={v.rule}>{t("editor.ruleName", { id: v.rule })}</option>}
                {(data.rules ?? []).map((r) => { const used = allM.filter((o) => (gameM.get(o.id) ?? o).rule === r.id).map((o) => o.number);
                  return <option key={r.id} value={r.id}>{[t("editor.ruleName", { id: r.id }), r.objective, used.length ? t("editor.usedBy", { matches: used.slice(0, 4).join(", ") + (used.length > 4 ? "…" : "") }) : ""].filter(Boolean).join(" · ")}</option>; })}</select></label>
              <label>{t("editor.startHalf")}<select value={v.start_half} onChange={(e) => editM({ start_half: Number(e.target.value) })}>
                {![1, 2].includes(v.start_half) && <option value={v.start_half}>#{v.start_half}</option>}
                <option value={1}>{t("editor.firstHalf")}</option><option value={2}>{t("editor.secondHalf")}</option></select></label>
              <label>{t("editor.music")}<select value={v.music} onChange={(e) => editM({ music: Number(e.target.value) })}>
                {[...new Set([v.music, ...allM.map((o) => (gameM.get(o.id) ?? o).music)])].sort((a, b) => a - b).map((n) => {
                  const title = titles.length ? titles.find(([k]) => k === n)?.[1] : undefined;
                  return <option key={n} value={n}>{[pTrack(n), title].filter(Boolean).join(" · ")}</option>; })}</select></label>
              {ie1 && <label>{t("editor.musicSr")}<select value={v.music_sr ?? 0} onChange={(e) => editM({ music_sr: Number(e.target.value) })}>
                {[...new Set([0, v.music_sr ?? 0, ...allM.map((o) => (gameM.get(o.id) ?? o).music_sr ?? 0)])].sort((a, b) => a - b).map((n) => {
                  const used = n ? allM.filter((o) => (gameM.get(o.id) ?? o).music_sr === n).map((o) => o.number) : [];
                  return <option key={n} value={n}>{n ? [srTrack(n), used.length ? t("editor.usedBy", { matches: used.slice(0, 4).join(", ") + (used.length > 4 ? "…" : "") }) : ""].filter(Boolean).join(" · ") : t("editor.noMusicSr")}</option>; })}</select></label>}
              <label>{t("editor.script")}<select value={v.script} onChange={(e) => editM({ script: Number(e.target.value) })}>
                {[...new Set([v.script, ...allM.map((o) => (gameM.get(o.id) ?? o).script)])].map((id) => [id, allM.findIndex((o) => (gameM.get(o.id) ?? o).script === id)])
                  .sort((a, b) => (a[1] < 0 ? Infinity : a[1]) - (b[1] < 0 ? Infinity : b[1])).map(([id]) => {
                  const from = allM.filter((o) => (gameM.get(o.id) ?? o).script === id);
                  const label = from.length ? t(from.length > 1 ? "editor.scriptOfMany" : "editor.scriptOf", { number: from[0].number, opponent: opponent((gameM.get(from[0].id) ?? from[0]).opponent), count: from.length - 1 }) : `#${id.toString(16).toUpperCase()}`;
                  return <option key={id} value={id}>{label}</option>; })}</select></label>
              <label className="ed-tog">{t("editor.vsScreen")}<Toggle on={v.vs_screen} onChange={(on) => editM({ vs_screen: on })} /></label>
              <label className="ed-tog" title={t("editor.keepRecruitedHint")}>
                <span>{t("editor.keepRecruited")} <Tag tone="warn" size="sm" title={t("editor.experimentalHint")}>{t("editor.experimental")}</Tag></span>
                <Toggle on={v.keep_recruited} onChange={(on) => editM({ keep_recruited: on })} /></label>
            </div>
            <div className="ed-note">{t("editor.matchNote")}</div>
            <div className="ed-note">{t("editor.matchMoreNote")}</div>
            <div className="ed-note">{t("editor.keepRecruitedHint")} {t("editor.experimentalHint")}</div>
            {(() => { const r0 = ruleOf(v.rule); if (!r0?.objectives || r0.first_half === undefined) return null; const r = rule(r0); const sides = r.objectives!;
              const users = allM.filter((o) => match(o).rule === r.id && o.id !== mt.id).map((o) => o.number);
              const g = gameR.get(r.id) ?? r0; const changedR = !same(g, r);
              const half = r.first_half ?? 0; const setHalf = (s: number) => editR(r0, { first_half: firstHalf(s) });
              return (<>
                <div className="ed-head ed-rule-head"><div className="ed-sub">{t("editor.ruleTitle", { id: r.id })}{changedR && <> <Tag tone="solid">{t("editor.edited")}</Tag></>}</div>
                  <Sk size="sm" disabled={!changedR && !rules.has(r.id)} onClick={() => resetR(r0)}>{t("editor.reset")}</Sk></div>
                {r.objective && <div className="kv"><span>{t("editor.ruleText")}</span><b>{r.objective}</b></div>}
                <div className="ed-grid ed-rule">
                  {sides.map((o, side) => (
                    <div key={side} className="ed-obj">
                      <label>{t(side ? "editor.sideOpponent" : "editor.sideYou")}<select value={o.kind} onChange={(e) => { const n = [...sides] as [Objective, Objective]; n[side] = withKind(o, Number(e.target.value)); editR(r0, { objectives: n }); }}>
                        {!(o.kind in OBJECTIVES) && <option value={o.kind}>{t("editor.objectives.other", { kind: o.kind })}</option>}
                        {Object.entries(OBJECTIVES).map(([k, x]) => <option key={k} value={k}>{t(`editor.objectives.${x.key}`)}</option>)}</select></label>
                      {countMatters(o.kind) && <label>{t(o.kind === 8 ? "editor.objectiveSteals" : "editor.objectiveGoals")}<Num value={o.count} max={99} onChange={(n) => { const s2 = [...sides] as [Objective, Objective]; s2[side] = { ...o, count: Math.max(1, n) }; editR(r0, { objectives: s2 }); }} /></label>}
                      <small className="ed-note">{t(`editor.objectiveHelp.${OBJECTIVES[o.kind]?.key ?? "other"}`, { count: o.count })}</small>
                    </div>
                  ))}
                  <label>{t("editor.firstHalf1")}
                    <span className="ed-time">
                      <Num value={Math.floor(half / 60)} max={1092} onChange={(m) => setHalf(m * 60 + (half % 60))} /><span>{t("editor.minutes")}</span>
                      <Num value={half % 60} max={59} onChange={(s) => setHalf(Math.floor(half / 60) * 60 + s)} /><span>{t("editor.seconds")}</span>
                    </span></label>
                  <div className="kv"><span>{t("editor.ruleFlags")}</span><b>0x{(r.flags ?? 0).toString(16).toUpperCase().padStart(4, "0")}</b></div>
                </div>
                <div className="ed-note">{t("editor.firstHalfNote", { seconds: half, clock: clock(half) })}</div>
                <div className="ed-note">{users.length ? t("editor.ruleShared", { matches: users.slice(0, 6).join(", ") + (users.length > 6 ? "…" : ""), count: users.length }) : t("editor.ruleAlone")}</div>
                {r.objective && <div className="ed-note">{t("editor.ruleTextNote")}</div>}
              </>); })()}
            {ie1 && <div className="ed-note">{t("editor.musicSrNote", { music: musicOf(v) })}</div>}
          </div>); })()}
      </div>
      {knownFor !== null && chosenSave && createPortal(<>
        <div className="veil" onClick={() => setKnownFor(null)} />
        <SaveEditor save={chosenSave} running={running} focusUid={knownFor} onClose={() => setKnownFor(null)} />
      </>, document.querySelector(".app") ?? document.body)}
    </>
  );
}
