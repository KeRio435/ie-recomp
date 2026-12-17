// The games as the player sees them: one entry per game (Inazuma Eleven, Inazuma Eleven 2), whatever
// the regions of its cartridges. A version (Game) is one cartridge of one region; the game menu,
// the search and the home page show the region in use of each game, which follows the cartridge
// the player gave (the Rust side recognises it by its SHA-1 and game code, cartridge.rs).
import type { Game } from "../data/types";

export type Side = "fire" | "ice";

/** The game a version is of: "ie2" (Fire Storm, Blizzard), "ie1" or "ie3". */
export const family = (g: Game) => g.game ?? "ie2";

/** Whether a version runs on Nintendo 3DS. */
export const is3ds = (g?: Pick<Game, "platform" | "game">) => g?.platform === "3ds" || g?.game === "ie3";

/** Inazuma Eleven 2's half of a version: Fire Storm (BEE?) or Blizzard (BEB?); none for IE1/IE3. */
export const sideOf = (g: Game): Side | null => (family(g) !== "ie2" ? null : g.id[2] === "B" ? "ice" : "fire");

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

/** A game's version in a region: for Inazuma Eleven 2, the given half (Fire Storm, Blizzard). */
export function versionIn(games: Game[], f: string, region: string, side: Side | null = null): Game | undefined {
  return games.find((g) => family(g) === f && (regionKey(g) === region || g.region === region) && (side === null || sideOf(g) === side));
}

/** The version to play when the player switches a game to another region: the same half or 3DS
 *  edition as the one played when its cartridge was given, else any version of that region that was. */
export function switchTo(games: Game[], f: string, region: string): Game | undefined {
  const current = games.find((g) => g.current);
  const side = current && family(current) === f ? sideOf(current) : null;
  const edition = current && family(current) === f && is3ds(current) ? current.nameKey : null;
  const ready = games.filter((g) => family(g) === f && (regionKey(g) === region || g.region === region) && g.ready && g.supported !== false);
  if (edition) return ready.find((g) => g.nameKey === edition) ?? ready[0];
  return ready.find((g) => sideOf(g) === side) ?? ready[0];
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
