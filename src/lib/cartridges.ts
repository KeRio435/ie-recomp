// The games as the player sees them: one entry per game (Inazuma Eleven, Inazuma Eleven 2,
// Inazuma Eleven 3), whatever the regions of its cartridges. A version (Game) is one cartridge of
// one region; the game menu, the search and the home page show its original cartridge title, its
// translated edition subtitle underneath when different, and its exact region + language badge.
import type { Game } from "../data/types";

export type Side = "fire" | "ice";
export type Edition = "ie1" | "fire" | "ice" | "ogre" | "bomb" | "spark";
type Translate = (key: string, o?: Record<string, unknown>) => string;

/** The game a version is of: "ie2" (Firestorm, Blizzard), "ie1" or "ie3". */
export const family = (g: Pick<Game, "game">) => g.game ?? "ie2";

/** Whether a version runs on Nintendo 3DS. */
export const is3ds = (g?: Pick<Game, "platform" | "game">) => g?.platform === "3ds" || g?.game === "ie3";

/** Inazuma Eleven 2's half of a version: Firestorm (BEE?) or Blizzard (BEB?); none for IE1/IE3. */
export const sideOf = (g: Pick<Game, "id" | "game">): Side | null => (family(g) !== "ie2" ? null : g.id[2] === "B" ? "ice" : "fire");

/** Canonical edition across all regions of a game, used to keep Fire/Ice and 3DS editions
 *  strictly separated when switching regions and to resolve the translated edition subtitle. */
export function editionOf(g: Pick<Game, "id" | "game" | "nameKey" | "platform">): Edition {
  const f = family(g);
  if (f === "ie1") return "ie1";
  if (f === "ie3" || is3ds(g)) {
    if (g.nameKey === "games.bomb" || g.id.startsWith("AXB")) return "bomb";
    if (g.nameKey === "games.spark" || g.id.startsWith("AXS")) return "spark";
    return "ogre";
  }
  return g.id[2] === "B" ? "ice" : "fire";
}

/** Decision Q2=B (2026-12-17): IE1 Japan (YEEJ) stays labelled "Preview" until manually verified;
 *  European IE1 cartridges (YEEF, YEEP, YEEI, YEES) have completed story coverage. Inazuma Eleven 3
 *  (3DS) is a preview too, until its own release. */
export const isPreview = (g?: Pick<Game, "id"> & Partial<Pick<Game, "platform" | "game">>): boolean => g?.id === "YEEJ" || is3ds(g);

/** Decision of 2026-12-19: without a 3DS kit (none ships with launcher 0.1.33), Inazuma Eleven 3
 *  is "Coming soon": its cartridge is recognised and kept, but the game cannot be prepared yet.
 *  With a kit (IE_3DS_KIT_DIR, bundled sdk-3ds/ or <local>/kit-3ds/), `playable` is true. */
export const isComingSoon = (g?: Pick<Game, "playable"> & Partial<Pick<Game, "platform" | "game">>): boolean =>
  is3ds(g) && g?.playable === false;

/** Original retail titles in each cartridge's own language (never translated into the UI language). */
const ORIGINAL_TITLES: Record<string, { short: string; full: string }> = {
  BEEF: { short: "Tempête de Feu", full: "Inazuma Eleven 2 - Tempête de Feu" },
  BEBF: { short: "Tempête de Glace", full: "Inazuma Eleven 2 - Tempête de Glace" },
  BEEP: { short: "Firestorm", full: "Inazuma Eleven 2: Firestorm" },
  BEBP: { short: "Blizzard", full: "Inazuma Eleven 2: Blizzard" },
  BEES: { short: "Tormenta de Fuego", full: "Inazuma Eleven 2: Tormenta de Fuego" },
  BEBS: { short: "Ventisca Eterna", full: "Inazuma Eleven 2: Ventisca Eterna" },
  BEEI: { short: "Tempesta di Fuoco", full: "Inazuma Eleven 2: Tempesta di Fuoco" },
  BEBI: { short: "Bufera di Neve", full: "Inazuma Eleven 2: Bufera di Neve" },
  YEEF: { short: "Inazuma Eleven", full: "Inazuma Eleven" },
  YEEP: { short: "Inazuma Eleven", full: "Inazuma Eleven" },
  YEEI: { short: "Inazuma Eleven", full: "Inazuma Eleven" },
  YEES: { short: "Inazuma Eleven", full: "Inazuma Eleven" },
  YEEJ: { short: "イナズマイレブン", full: "イナズマイレブン" },
  AXGP: { short: "Team Ogre Attacks!", full: "Inazuma Eleven 3: Team Ogre Attacks!" },
  AXGZ: { short: "Team Ogre Attacks!", full: "Inazuma Eleven 3: Team Ogre Attacks!" },
  AXBP: { short: "Bomb Blast", full: "Inazuma Eleven 3: Bomb Blast" },
  AXBZ: { short: "Bomb Blast", full: "Inazuma Eleven 3: Bomb Blast" },
  AXSP: { short: "Lightning Bolt", full: "Inazuma Eleven 3: Lightning Bolt" },
  AXSZ: { short: "Lightning Bolt", full: "Inazuma Eleven 3: Lightning Bolt" },
};

const stripSeriesPrefix = (title: string) =>
  title.replace(/^Inazuma Eleven(?:\s+[123])?\s*[:\-–—]\s*/i, "").trim() || title;

const normalizeTitle = (s: string) =>
  s.normalize("NFD").replace(/\p{M}/gu, "").replace(/\s+/g, " ").trim().toLowerCase();

/** A cartridge's original title in its own language, regardless of the launcher's UI language.
 *  `mode = "short"` gives the edition title ("Firestorm", "Tempête de Feu", "Team Ogre Attacks!");
 *  `mode = "full"` gives the full retail title ("Inazuma Eleven 2: Firestorm"). */
export function cartridgeTitle(
  g: Pick<Game, "id" | "title" | "nameKey">,
  mode: "short" | "full" = "short",
  t?: Translate,
): string {
  const known = ORIGINAL_TITLES[g.id];
  if (known) return known[mode];
  if (g.title) return mode === "full" ? g.title : stripSeriesPrefix(g.title);
  if (t && g.nameKey) {
    const key = mode === "full" ? g.nameKey.replace("games.", "games.full.") : g.nameKey;
    return t(key, { defaultValue: g.id });
  }
  return g.id;
}

/** The edition name translated into the current launcher UI language ("Tempête de Feu", "ファイア"…). */
export function editionName(t: Translate, g: Pick<Game, "id" | "game" | "nameKey" | "platform">): string {
  const ed = editionOf(g);
  return t(`games.edition.${ed}`, { defaultValue: cartridgeTitle(g, "short", t) });
}

/** Small grey subtitle under the original cartridge title: the same edition translated into the
 *  launcher's UI language, or `null` whenever it would duplicate the original title. */
export function cartridgeSubtitle(t: Translate, g: Pick<Game, "id" | "game" | "nameKey" | "platform" | "title">): string | null {
  const original = cartridgeTitle(g, "short", t);
  const translated = editionName(t, g);
  if (!translated || normalizeTitle(translated) === normalizeTitle(original)) return null;
  return translated;
}

/** Searchable keywords for Ctrl K so typing either the original cartridge title or the UI-translated
 *  edition name (or region / language / game code) always finds the cartridge. */
export function cartridgeSearchText(
  t: Translate,
  g: Pick<Game, "id" | "game" | "nameKey" | "platform" | "title" | "region">,
  languagesLabel = "",
): string {
  const f = family(g);
  return [
    cartridgeTitle(g, "short", t),
    cartridgeTitle(g, "full", t),
    editionName(t, g),
    t(`games.family.${f}`, { defaultValue: f }),
    g.region,
    t(`regions.${g.region}`, { defaultValue: g.region }),
    languagesLabel,
    g.id,
  ].filter(Boolean).join(" ");
}

/** Original Fire/Ice pair titles for a region (used by the Home game info popover). */
export function ie2PairNames(region: string): { fire: string; ice: string } {
  const suffix = ({ FR: "F", EU: "P", ES: "S", IT: "I" } as Record<string, string>)[region] ?? "P";
  return {
    fire: ORIGINAL_TITLES[`BEE${suffix}`]?.short ?? "Firestorm",
    ice: ORIGINAL_TITLES[`BEB${suffix}`]?.short ?? "Blizzard",
  };
}

const familyOrder: Record<string, number> = { ie1: 0, ie2: 1, ie3: 2 };

/** The games, Inazuma Eleven first, then Inazuma Eleven 2, then Inazuma Eleven 3 (then any other a kit adds). */
export function families(games: Game[]): string[] {
  return [...new Set(games.map(family))].sort((a, b) => (familyOrder[a] ?? 99) - (familyOrder[b] ?? 99) || a.localeCompare(b));
}

/** Stable key for a game's region group: plain region code for DS games ("FR", "EU", "ES", "IT",
 *  "JP"), and region + language pack for 3DS ("EU:en,fr,de", "EU:en,es,it") so European releases
 *  carrying different language sets stay distinct in the region switch and game menu. */
export function regionKey(g: Pick<Game, "game" | "platform" | "region" | "languages">): string {
  if (is3ds(g) && g.languages && g.languages.length > 0) return `${g.region}:${g.languages.join(",")}`;
  return g.region;
}

/** One region of a game: its versions, the languages of their cartridges, whether the launcher
 *  takes them and whether the player gave one of them. */
export interface RegionOf { key: string; region: string; versions: Game[]; languages: string[]; supported: boolean; owned: boolean }

/** A game's regions, in the launcher's order (FR, EU, IT, ES, JP for IE1; FR, EU, ES, IT for IE2). */
export function regionsOf(games: Game[], f: string): RegionOf[] {
  const out: RegionOf[] = [];
  for (const g of games.filter((v) => family(v) === f)) {
    const key = regionKey(g);
    let r = out.find((x) => x.key === key);
    if (!r) out.push((r = { key, region: g.region, versions: [], languages: [], supported: false, owned: false }));
    r.versions.push(g);
    for (const l of g.languages ?? []) if (!r.languages.includes(l)) r.languages.push(l);
    r.supported ||= g.supported !== false;
    r.owned ||= g.ready && g.supported !== false;
  }
  return out;
}

/** The regions of a game whose cartridge the player gave. */
export const ownedRegions = (games: Game[], f: string) => regionsOf(games, f).filter((r) => r.owned);

/** Per-edition completion status of a region (used by Compatible so 1/2 IE2 or 1/3 IE3 never
 *  displays as a blanket "Added" on the whole region). */
export interface RegionStatus {
  region: RegionOf;
  ownedCount: number;
  totalCount: number;
  state: "full" | "partial" | "none" | "unsupported";
}

export function regionStatus(r: RegionOf): RegionStatus {
  const supported = r.versions.filter((v) => v.supported !== false);
  if (!r.supported || supported.length === 0) {
    return { region: r, ownedCount: 0, totalCount: r.versions.length, state: "unsupported" };
  }
  const ownedCount = supported.filter((v) => v.ready).length;
  const totalCount = supported.length;
  const state = ownedCount === 0 ? "none" : ownedCount === totalCount ? "full" : "partial";
  return { region: r, ownedCount, totalCount, state };
}

const remembered = (f: string) => { try { return localStorage.getItem(`ie.region.${f}`); } catch { return null; } };

/** Remembers the region last played of a version's game: the menu shows it while another game is played. */
export function rememberRegion(g: Game) {
  const key = `ie.region.${family(g)}`;
  const value = regionKey(g);
  try {
    if (localStorage.getItem(key) !== value) localStorage.setItem(key, value);
  } catch { /* private mode */ }
}

/** The region in use of a game: the version played's when it is of this game, else the one played
 *  last, else the first one given; null when no cartridge of this game was given. */
export function regionInUse(games: Game[], f: string): string | null {
  const current = games.find((g) => g.current);
  const owned = ownedRegions(games, f);
  if (current && family(current) === f) {
    const k = regionKey(current);
    if (owned.some((r) => r.key === k)) return k;
  }
  const last = remembered(f);
  return owned.find((r) => r.key === last || r.region === last)?.key ?? owned[0]?.key ?? null;
}

/** The region key of a specific game id within family `f`, or null if `id` belongs to another game. */
export function regionOfGame(games: Game[], f: string, id: string): string | null {
  const g = games.find((v) => v.id === id && family(v) === f);
  return g ? regionKey(g) : null;
}

/** A game's version in a region: for Inazuma Eleven 2, the given half (Firestorm, Blizzard). */
export function versionIn(games: Game[], f: string, region: string, side: Side | null = null): Game | undefined {
  return games.find((g) => family(g) === f && (regionKey(g) === region || g.region === region) && (side === null || sideOf(g) === side));
}

export interface SwitchOptions {
  /** Keep the exact IE2 half (fire/ice) or IE3 edition (ogre/bomb/spark); defaults to true when an
   *  edition is active so clicking a region never silently flips Fire ↔ Ice or Ogre ↔ Bomb. */
  strictEdition?: boolean;
  /** Explicit edition to preserve instead of inferring from `current`. */
  edition?: Edition | null;
}

/** The version to play when the player switches a game to another region: strictly preserves the
 *  current IE2 half (Fire/Ice) or 3DS edition (Ogre/Bomb/Spark) when ready in that region, and
 *  returns `undefined` instead of silently jumping to the opposite half when not owned. */
export function switchTo(games: Game[], f: string, region: string, opts: SwitchOptions = {}): Game | undefined {
  const current = games.find((g) => g.current);
  const targetEdition: Edition | null = opts.edition !== undefined
    ? opts.edition
    : current && family(current) === f
      ? editionOf(current)
      : null;
  const strict = opts.strictEdition ?? true;
  const ready = games.filter((g) => family(g) === f && (regionKey(g) === region || g.region === region) && g.ready && g.supported !== false);
  if (targetEdition !== null) {
    const exact = ready.find((g) => editionOf(g) === targetEdition);
    if (exact) return exact;
    return strict ? undefined : ready[0];
  }
  return ready[0];
}

/** Whether `region` has a ready cartridge matching `edition` (so a Home region switch button is
 *  safely clickable without flipping Fire ↔ Ice or 3DS editions). */
export function hasEditionInRegion(r: RegionOf, edition: Edition): boolean {
  return r.versions.some((v) => editionOf(v) === edition && v.ready && v.supported !== false);
}

/** What the add-cartridge dialog was opened for: a game (none: any game) and, for Inazuma Eleven
 *  2, the half chosen (`from`: its version). The launcher still files the cartridge under the version it is. */
export interface AddFor { family?: string; side?: Side | null; from?: string }

/** The cartridge given is not the one the dialog was opened for (another half, edition or game). */
export function otherThanAsked(asked: AddFor | null, got: Game | undefined): boolean {
  if (!asked || !got || !asked.family) return false;
  if (asked.family !== family(got)) return true;
  if (asked.side && asked.side !== sideOf(got)) return true;
  return family(got) === "ie3" && !!asked.from && asked.from !== got.id;
}

/** The versions with `id` as the one played (the others unmarked). */
export const markCurrent = (games: Game[], id: string): Game[] =>
  games.map((g) => (!!g.current === (g.id === id) ? g : { ...g, current: g.id === id }));

/** Reading and choosing the version played, safe against slow or out-of-order answers: a choice
 *  shows at once (before the Rust side answers), and a read of the versions started before a
 *  later read or choice is dropped, so a slow answer can never put back the version chosen before
 *  (Feu → Glace → Feu landing on Glace). */
export interface VersionPicker {
  /** Reads the versions again (`loadGames`); only the latest read or choice is shown. */
  reload(): Promise<void>;
  /** Plays `id`: shown at once, then asked of the Rust side (`setGame`). Resolves with whether
   *  this choice is still the latest one; null when `id` is already the version shown. A refused
   *  choice reads the versions again (the Rust side's) and rejects. */
  choose(id: string): Promise<boolean> | null;
  /** The version shown, as last read or chosen. */
  shown(): string | undefined;
}

export function versionPicker(io: {
  load: () => Promise<Game[]>;
  set: (id: string) => Promise<void>;
  show: (update: (games: Game[]) => Game[]) => void;
}): VersionPicker {
  let reads = 0;
  let choices = 0;
  let shownId: string | undefined;
  const reload = async () => {
    const mine = ++reads;
    const list = await io.load();
    if (mine !== reads) return;
    shownId = list.find((g) => g.current)?.id;
    io.show(() => list);
  };
  const choose = (id: string) => {
    if (id === shownId) return null;
    const mine = ++choices;
    reads++;
    shownId = id;
    io.show((list) => markCurrent(list, id));
    return io.set(id).then(
      () => mine === choices,
      async (e) => {
        if (mine === choices) await reload().catch(() => {});
        throw e;
      },
    );
  };
  return { reload, choose, shown: () => shownId };
}
