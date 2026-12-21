// The save editor's data and pure diff/serialization helpers (Rust side: src-tauri/src/save_edit.rs).
// In the browser, realistic IE2, European IE1 and European IE3 (3DS) saves with 6-slot learnt
// techniques are provided (synthetic data, no real save).
import { invoke } from "@tauri-apps/api/core";
import { inTauri } from "../lib/backend";
import { foldQuery } from "../lib/virtualList";
import type { SaveMarks } from "./types";

/** Number of learned special technique slots per player record (+0x38, 6 x u16 command.dat IDs). */
export const TECHNIQUE_SLOTS = 6;
export const TECHNIQUE_KINDS = ["shoot", "dribble", "block", "catch", "skill"] as const;
export type TechniqueKind = (typeof TECHNIQUE_KINDS)[number];
export type TechniqueSlots = [number, number, number, number, number, number];
export type TechniqueEntry = [number, string, string];

export interface ItemCount { id: number; count: number; name: string; kind: string; locked: boolean }
/** IE3 (3DS) trained bonuses of a player: FP/TP (u16, record +0x18/+0x1A) and 7 stats (u8, +0x4F..+0x55). */
export interface Ie3PlayerStats {
  fpBonus: number; tpBonus: number;
  kick: number; body: number; guard: number; control: number; speed: number; guts: number; stamina: number;
}
export type Ie3StatKey = keyof Ie3PlayerStats;
/** The order shown in the editor (the save's byte order is kick, body, guard, control, speed, guts, stamina). */
export const IE3_STAT_KEYS: readonly Ie3StatKey[] = ["fpBonus", "tpBonus", "kick", "body", "guard", "control", "speed", "guts", "stamina"];
/** The limits the Rust side checks too: FP/TP bonuses 0..999, each stat 0..255. */
export const IE3_FP_TP_MAX = 999, IE3_STAT_MAX = 255;
export const ie3StatMax = (k: Ie3StatKey): number => (k === "fpBonus" || k === "tpBonus" ? IE3_FP_TP_MAX : IE3_STAT_MAX);
/** IE3 names: at most 23 (player) and 22 (team) encoded bytes; the Rust side checks the exact encoding. */
export const IE3_PLAYER_NAME_MAX = 23, IE3_TEAM_NAME_MAX = 22;

export interface PlayerLevel {
  uid: number; name: string; level: number; xp: number; place: number; editable: boolean;
  /** Six learned special technique slots (`command.dat` IDs, 0 = empty; record +0x38). */
  techniques?: TechniqueSlots;
  /** IE3 only: move evolution use counters (u8[6] at record +0x44). */
  moveEvolutionUses?: number[];
  /** IE3 only: trained FP/TP and 7-stat bonuses. */
  ie3Stats?: Ie3PlayerStats;
}
export interface SaveSummaryView {
  code: string; player: string; team: string; chapter: number; finished: boolean; members: number; playFrames: number;
  /** IE3 only: the current area. */
  location?: string;
}
/** Verified IE1 in-game system settings (0x9CA sound output, 0x9CB B button; values 0 or 1). */
export interface Ie1Settings {
  sound: number;
  bButton: number;
}
export interface SaveView {
  game: "ie2" | "ie1" | "ie3"; editable: boolean;
  /** The save's region was checked against the editor (false: shown, never changed; older launchers send none). */
  checked?: boolean; money: number; friendship: number; teamLevel: number;
  items: ItemCount[]; players: PlayerLevel[]; catalog: [number, string, string][];
  /** Available special techniques from `command.dat`: (id, name, kind). Omitted when empty. */
  techniques?: TechniqueEntry[];
  named: boolean;
  summary?: SaveSummaryView;
  ie1Settings?: Ie1Settings;
  marks?: SaveMarks;
}
export interface SaveEdit {
  money?: number; friendship?: number;
  items: [number, number][];
  levels: [number, number][];
  /** Optional learned-technique edits: (player uid, 6 `command.dat` technique IDs, 0 = empty). */
  techniques?: [number, TechniqueSlots][];
  sound?: number; bButton?: number;
  /** IE3 only: player and team names (written to the save's body and to its summary). */
  playerName?: string; teamName?: string;
  /** IE3 only: trained bonus edits (player uid, all 9 values). */
  ie3Stats?: [number, Ie3PlayerStats][];
  /** IE3 only: technique use counters (player uid, the 6 counters of record +0x44). */
  moveEvolutionUses?: [number, EvolutionUses][];
}

export interface SaveEditDraft {
  money: string;
  friendship: string;
  items: Readonly<Record<number, string>>;
  levels: Readonly<Record<number, string>>;
  techniques: Readonly<Record<number, TechniqueSlots>>;
  sound: number | null;
  bButton: number | null;
  /** IE3 only. */
  playerName?: string;
  teamName?: string;
  /** IE3 only: per player uid, the 9 trained bonus values as text. */
  stats?: Readonly<Record<number, Readonly<Record<Ie3StatKey, string>>>>;
  /** IE3 only: per player uid, the 6 technique use counters as text. */
  evolution?: Readonly<Record<number, readonly string[]>>;
}

/** IE3 (3DS) technique use counters: one `u8` per technique slot (record +0x44), 0..255 (the Rust
 *  side's `IE3_EVOLUTION_MAX`). The game raises one when the technique is used; how many uses make
 *  a technique evolve is not known yet, so the editor only shows and sets the count. */
export type EvolutionUses = [number, number, number, number, number, number];
export const IE3_EVOLUTION_MAX = 255;

/** The 6 counters of a player, normalized (missing or out-of-range values read as 0). */
export function normalizeEvolutionUses(uses?: readonly number[]): EvolutionUses {
  const out: EvolutionUses = [0, 0, 0, 0, 0, 0];
  for (let i = 0; i < TECHNIQUE_SLOTS; i++) {
    const v = uses?.[i];
    out[i] = typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= IE3_EVOLUTION_MAX ? v : 0;
  }
  return out;
}

/** Builds the initial IE3 use-counter draft from a loaded `SaveView` (players without counters are skipped). */
export function initialEvolutionDraft(players: readonly PlayerLevel[]): Record<number, string[]> {
  const out: Record<number, string[]> = {};
  for (const p of players) {
    if (!p.moveEvolutionUses) continue;
    out[p.uid] = normalizeEvolutionUses(p.moveEvolutionUses).map(String);
  }
  return out;
}

/** Immutably sets one counter of a player's draft (text, checked when saving). */
export function setEvolutionUse(uses: readonly string[] | undefined, slotIndex: number, value: string): string[] {
  const next = Array.from({ length: TECHNIQUE_SLOTS }, (_, i) => uses?.[i] ?? "0");
  if (Number.isInteger(slotIndex) && slotIndex >= 0 && slotIndex < TECHNIQUE_SLOTS) next[slotIndex] = value;
  return next;
}

/** Builds the initial IE3 trained bonus draft from a loaded `SaveView` (players without stats are skipped). */
export function initialStatsDraft(players: readonly PlayerLevel[]): Record<number, Record<Ie3StatKey, string>> {
  const out: Record<number, Record<Ie3StatKey, string>> = {};
  for (const p of players) {
    if (!p.ie3Stats) continue;
    const s = p.ie3Stats;
    out[p.uid] = Object.fromEntries(IE3_STAT_KEYS.map((k) => [k, String(s[k])])) as Record<Ie3StatKey, string>;
  }
  return out;
}

/** True when the trimmed name is not empty and fits (in characters; the Rust side checks the bytes). */
export const nameOk = (v: string, max: number): boolean => {
  const n = [...v.trim()].length;
  return n > 0 && n <= max && !/[\u0000-\u001f\u007f]/.test(v);
};

/** The limits the Rust side checks too. */
export const MONEY_MAX = 999999, ITEM_MAX = 99, LEVEL_MAX = 99;

/** Checks that a decimal text field is an integer within `[min, max]`. */
export const inRange = (v: string, max: number, min = 0): boolean => /^\d+$/.test(v) && +v >= min && +v <= max;

/** Normalizes any technique array into an exact 6-slot tuple of non-negative u16 IDs (`0` = empty). */
export function normalizeTechniqueSlots(slots?: readonly number[]): TechniqueSlots {
  const out: TechniqueSlots = [0, 0, 0, 0, 0, 0];
  if (!slots) return out;
  for (let i = 0; i < TECHNIQUE_SLOTS; i++) {
    const raw = slots[i];
    out[i] = typeof raw === "number" && Number.isInteger(raw) && raw > 0 && raw <= 0xFFFF ? raw : 0;
  }
  return out;
}

/** True when two player technique arrays hold the exact same 6 IDs in the same order. */
export function techniqueSlotsEqual(a?: readonly number[], b?: readonly number[]): boolean {
  const na = normalizeTechniqueSlots(a);
  const nb = normalizeTechniqueSlots(b);
  for (let i = 0; i < TECHNIQUE_SLOTS; i++) {
    if (na[i] !== nb[i]) return false;
  }
  return true;
}

/** Immutably updates one of a player's 6 learned technique slots (`0` clears the slot). */
export function setTechniqueSlot(
  slots: readonly number[] | undefined,
  slotIndex: number,
  techniqueId: number,
): TechniqueSlots {
  const next = normalizeTechniqueSlots(slots);
  if (!Number.isInteger(slotIndex) || slotIndex < 0 || slotIndex >= TECHNIQUE_SLOTS) return next;
  next[slotIndex] = Number.isInteger(techniqueId) && techniqueId > 0 && techniqueId <= 0xFFFF ? techniqueId : 0;
  return next;
}

/** Counts how many of the 6 learned technique slots are filled (`> 0`). */
export function countLearnedTechniques(slots?: readonly number[]): number {
  const norm = normalizeTechniqueSlots(slots);
  let n = 0;
  for (let i = 0; i < TECHNIQUE_SLOTS; i++) {
    if (norm[i] > 0) n++;
  }
  return n;
}

/** Builds the initial per-player technique draft map from a loaded `SaveView`. */
export function initialTechniqueDraft(players: readonly PlayerLevel[]): Record<number, TechniqueSlots> {
  const out: Record<number, TechniqueSlots> = {};
  for (const p of players) {
    out[p.uid] = normalizeTechniqueSlots(p.techniques);
  }
  return out;
}

/**
 * Computes the minimal `SaveEdit.techniques` diff for players whose 6 learned technique slots
 * changed from the loaded save, validating every non-zero ID against `validTechniqueIds` when given.
 */
export function diffPlayerTechniques(
  players: readonly PlayerLevel[],
  draft: Readonly<Record<number, TechniqueSlots>>,
  validTechniqueIds?: ReadonlySet<number>,
): { edits: [number, TechniqueSlots][]; valid: boolean } {
  const edits: [number, TechniqueSlots][] = [];
  const seen = new Set<number>();
  let valid = true;
  for (const p of players) {
    if (seen.has(p.uid)) continue;
    seen.add(p.uid);
    const current = draft[p.uid];
    if (!current) continue;
    const orig = normalizeTechniqueSlots(p.techniques);
    const next = normalizeTechniqueSlots(current);
    if (techniqueSlotsEqual(orig, next)) continue;
    if (validTechniqueIds) {
      for (const tid of next) {
        if (tid !== 0 && !validTechniqueIds.has(tid)) {
          valid = false;
          break;
        }
      }
    }
    edits.push([p.uid, next]);
  }
  return { edits, valid };
}

/**
 * Computes the serialized `SaveEdit` payload, validation status, and dirty flag (`hasChanges`)
 * matching `src-tauri/src/save_edit.rs` rules for IE2, European IE1 and European IE3 (3DS) saves.
 */
export function buildSaveEdit(
  view: SaveView | null,
  draft: SaveEditDraft,
): { edit: SaveEdit; valid: boolean; hasChanges: boolean } {
  const edit: SaveEdit = { items: [], levels: [], techniques: [] };
  let valid = true;
  if (view?.editable) {
    if (!inRange(draft.money, MONEY_MAX) || !inRange(draft.friendship, MONEY_MAX)) {
      valid = false;
    } else {
      if (+draft.money !== view.money) edit.money = +draft.money;
      if (+draft.friendship !== view.friendship) edit.friendship = +draft.friendship;
    }
    const ie3 = view.game === "ie3";
    // IE3 items need no cartridge but are never removed nor added (1..99, owned ones only).
    if (view.named || ie3) {
      const itemsById = new Map(view.items.map((i) => [i.id, i]));
      for (const [id, v] of Object.entries(draft.items)) {
        const existing = itemsById.get(+id);
        if (existing?.locked || (ie3 && !existing)) continue;
        if (!inRange(v, ITEM_MAX, ie3 ? 1 : 0)) { valid = false; continue; }
        if (+v !== (existing?.count ?? 0)) edit.items.push([+id, +v]);
      }
    }
    if (ie3) {
      if (draft.playerName !== undefined && draft.playerName.trim() !== (view.summary?.player ?? "")) {
        if (nameOk(draft.playerName, IE3_PLAYER_NAME_MAX)) edit.playerName = draft.playerName.trim(); else valid = false;
      }
      if (draft.teamName !== undefined && draft.teamName.trim() !== (view.summary?.team ?? "")) {
        if (nameOk(draft.teamName, IE3_TEAM_NAME_MAX)) edit.teamName = draft.teamName.trim(); else valid = false;
      }
      const stats: [number, Ie3PlayerStats][] = [];
      for (const p of view.players) {
        const d = draft.stats?.[p.uid];
        if (!p.ie3Stats || !d) continue;
        if (!IE3_STAT_KEYS.every((k) => inRange(d[k], ie3StatMax(k)))) { valid = false; continue; }
        const next = Object.fromEntries(IE3_STAT_KEYS.map((k) => [k, +d[k]])) as unknown as Ie3PlayerStats;
        if (IE3_STAT_KEYS.some((k) => next[k] !== p.ie3Stats![k])) stats.push([p.uid, next]);
      }
      if (stats.length > 0) edit.ie3Stats = stats;
      const uses: [number, EvolutionUses][] = [];
      for (const p of view.players) {
        const d = draft.evolution?.[p.uid];
        if (!p.moveEvolutionUses || !d) continue;
        if (d.length !== TECHNIQUE_SLOTS || !d.every((v) => inRange(v, IE3_EVOLUTION_MAX))) { valid = false; continue; }
        const next = d.map(Number) as EvolutionUses;
        const orig = normalizeEvolutionUses(p.moveEvolutionUses);
        if (next.some((v, i) => v !== orig[i])) uses.push([p.uid, next]);
      }
      if (uses.length > 0) edit.moveEvolutionUses = uses;
    }
    if (view.named) {
      const playersByUid = new Map(view.players.map((p) => [p.uid, p]));
      for (const [uid, v] of Object.entries(draft.levels)) {
        const existing = playersByUid.get(+uid);
        if (!existing?.editable) continue;
        if (!inRange(v, LEVEL_MAX, 1)) { valid = false; continue; }
        if (+v !== existing.level) edit.levels.push([+uid, +v]);
      }
      const catalog = view.techniques ?? [];
      if (catalog.length > 0) {
        const validIds = new Set(catalog.map(([id]) => id));
        const techDiff = diffPlayerTechniques(view.players, draft.techniques, validIds);
        if (!techDiff.valid) valid = false;
        edit.techniques = techDiff.edits;
      }
    }
    if (view.game === "ie1" && view.ie1Settings) {
      if (draft.sound !== null && draft.sound !== view.ie1Settings.sound) edit.sound = draft.sound;
      if (draft.bButton !== null && draft.bButton !== view.ie1Settings.bButton) edit.bButton = draft.bButton;
    }
  }
  const hasChanges = edit.money !== undefined
    || edit.friendship !== undefined
    || edit.items.length > 0
    || edit.levels.length > 0
    || (edit.techniques?.length ?? 0) > 0
    || edit.sound !== undefined
    || edit.bButton !== undefined
    || edit.playerName !== undefined
    || edit.teamName !== undefined
    || (edit.ie3Stats?.length ?? 0) > 0
    || (edit.moveEvolutionUses?.length ?? 0) > 0;
  return { edit, valid, hasChanges };
}

/**
 * Filters a cartridge's `command.dat` techniques by kind (`"all"` or `"shoot" | "dribble" | ...`)
 * and accent-/case-insensitive search query (matching technique name or numeric `#id`).
 */
export function filterTechniques(
  catalog: readonly TechniqueEntry[],
  query: string,
  kind: string,
): TechniqueEntry[] {
  const q = foldQuery(query.trim()).replace(/^#/, "");
  return catalog.filter(([id, name, k]) => {
    if (kind !== "all" && k !== kind) return false;
    if (!q) return true;
    return foldQuery(name).includes(q) || String(id) === q;
  });
}

const mockTechniquesIe2: TechniqueEntry[] = [
  [143, "Tornade de Feu", "shoot"],
  [146, "Main Céleste", "catch"],
  [162, "Main Magique", "catch"],
  [164, "Poing de la Justice", "catch"],
  [168, "Poing Ardent", "catch"],
  [180, "Dribble Rafale", "dribble"],
  [195, "Tourbillon Vivant", "dribble"],
  [210, "Patinoire", "block"],
  [215, "Muraille Géante", "block"],
  [220, "Tacle de la Mort", "block"],
  [265, "Blizzard Éternel", "shoot"],
  [270, "Loup Légendaire", "shoot"],
  [284, "Manchot Empereur n° 2", "shoot"],
  [292, "Tir Ricochet", "shoot"],
  [310, "Économies", "skill"],
  [315, "Passeur +", "skill"],
];

const mockTechniquesIe1: TechniqueEntry[] = [
  [143, "Tornade de Feu", "shoot"],
  [146, "Main Céleste", "catch"],
  [162, "Main Magique", "catch"],
  [168, "Poing Ardent", "catch"],
  [180, "Dribble Rafale", "dribble"],
  [190, "Illusion Ball", "dribble"],
  [215, "Le Mur", "block"],
  [220, "Tacle de la Mort", "block"],
  [284, "Manchot Empereur n° 2", "shoot"],
  [310, "Économies", "skill"],
];

const mock: SaveView = {
  game: "ie2", editable: true, checked: true, money: 5280, friendship: 653, teamLevel: 24, named: true,
  summary: { code: "BEEF", player: "Mark", team: "Raimon", chapter: 3, finished: false, members: 16, playFrames: 760 * 3600 },
  marks: { modified: false, imported: false },
  items: [
    { id: 1, count: 9, name: "Eau minérale", kind: "drink", locked: false },
    { id: 2, count: 6, name: "Boisson de sport", kind: "drink", locked: false },
    { id: 12, count: 15, name: "Barre énergétique", kind: "food", locked: false },
    { id: 94, count: 1, name: "Cahier caché", kind: "key", locked: true },
    { id: 151, count: 53, name: "Crampons Raimon", kind: "boots", locked: false },
    { id: 707, count: 2, name: "Artilleur acrobatique", kind: "manual", locked: false },
  ],
  players: [
    { uid: 1, name: "Mark Evans", level: 24, xp: 2520, place: 1, editable: true, techniques: [146, 162, 164, 168, 0, 0] },
    { uid: 2337, name: "Shawn Froste", level: 23, xp: 2341, place: 2, editable: true, techniques: [265, 210, 270, 0, 0, 0] },
    { uid: 2517, name: "Eugene Conwell", level: 25, xp: 2605, place: 3, editable: true, techniques: [180, 143, 0, 0, 0, 0] },
    { uid: 1092, name: "Bobby Shearer", level: 24, xp: 2520, place: 4, editable: true, techniques: [220, 215, 0, 0, 0, 0] },
    { uid: 2381, name: "Darren LaChance", level: 25, xp: 4568, place: 5, editable: true, techniques: [146, 162, 0, 0, 0, 0] },
    { uid: 2, name: "Nathan Swift", level: 12, xp: 1339, place: 0, editable: true, techniques: [180, 195, 0, 0, 0, 0] },
    // The first player of the editor's mock (uid 11), so its "techniques he knows" button opens on him.
    { uid: 11, name: "Léo Martin", level: 14, xp: 980, place: 0, editable: true, techniques: [162, 0, 0, 0, 0, 0] },
  ],
  catalog: [[1, "Eau minérale", "drink"], [2, "Boisson de sport", "drink"], [9, "Lait", "drink"], [12, "Barre énergétique", "food"],
    [13, "Super tablette", "food"], [151, "Crampons Raimon", "boots"], [707, "Artilleur acrobatique", "manual"]],
  techniques: mockTechniquesIe2,
};

const mockIe1: SaveView = {
  game: "ie1", editable: true, checked: true, money: 2450, friendship: 410, teamLevel: 18, named: true,
  items: [
    { id: 1, count: 6, name: "Eau minérale", kind: "drink", locked: false },
    { id: 12, count: 4, name: "Barre énergétique", kind: "food", locked: false },
  ],
  players: [
    { uid: 1, name: "Mark Evans", level: 19, xp: 1580, place: 1, editable: true, techniques: [146, 168, 162, 0, 0, 0] },
    { uid: 10, name: "Axel Blaze", level: 20, xp: 1740, place: 2, editable: true, techniques: [143, 0, 0, 0, 0, 0] },
    { uid: 14, name: "Jude Sharp", level: 18, xp: 1420, place: 3, editable: true, techniques: [190, 284, 0, 0, 0, 0] },
    { uid: 2, name: "Nathan Swift", level: 16, xp: 1120, place: 4, editable: true, techniques: [180, 0, 0, 0, 0, 0] },
    { uid: 4, name: "Jack Wallside", level: 17, xp: 1260, place: 5, editable: true, techniques: [215, 0, 0, 0, 0, 0] },
  ],
  catalog: [[1, "Eau minérale", "drink"], [12, "Barre énergétique", "food"]],
  techniques: mockTechniquesIe1,
  summary: { code: "YEEF", player: "Mark", team: "Raimon", chapter: 4, finished: false, members: 14, playFrames: 425 * 3600 },
  ie1Settings: { sound: 0, bButton: 0 },
  marks: { modified: false, imported: false },
};

const mockTechniquesIe3: TechniqueEntry[] = [
  [120, "The Wall", "block"],
  [143, "Fire Tornado", "shoot"],
  [146, "Majin The Hand", "catch"],
  [162, "God Hand", "catch"],
  [182, "Heat Tackle", "dribble"],
  [265, "Eternal Blizzard", "shoot"],
  [310, "Savings", "skill"],
  [422, "Fist of Justice", "catch"],
];

const ie3Stats = (fpBonus: number, tpBonus: number, s: number[]): Ie3PlayerStats => ({
  fpBonus, tpBonus, kick: s[0], body: s[1], guard: s[2], control: s[3], speed: s[4], guts: s[5], stamina: s[6],
});

const mockIe3: SaveView = {
  game: "ie3", editable: true, checked: true, money: 12400, friendship: 860, teamLevel: 31, named: true,
  items: [
    { id: 1, count: 12, name: "", kind: "", locked: false },
    { id: 3, count: 4, name: "", kind: "", locked: false },
    { id: 151, count: 1, name: "", kind: "", locked: false },
    { id: 640, count: 2, name: "", kind: "", locked: false },
  ],
  players: [
    { uid: 1, name: "Mark Evans", level: 32, xp: 9610, place: 1, editable: true, techniques: [422, 162, 146, 0, 0, 0],
      moveEvolutionUses: [40, 12, 3, 0, 0, 0], ie3Stats: ie3Stats(24, 10, [2, 6, 8, 4, 3, 7, 5]) },
    { uid: 2, name: "Nathan Swift", level: 30, xp: 8410, place: 2, editable: true, techniques: [182, 0, 0, 0, 0, 0],
      moveEvolutionUses: [9, 0, 0, 0, 0, 0], ie3Stats: ie3Stats(8, 16, [3, 2, 1, 6, 9, 2, 4]) },
    { uid: 10, name: "Axel Blaze", level: 33, xp: 10240, place: 3, editable: true, techniques: [143, 0, 0, 0, 0, 0],
      moveEvolutionUses: [55, 0, 0, 0, 0, 0], ie3Stats: ie3Stats(12, 20, [9, 4, 1, 3, 5, 6, 2]) },
    { uid: 7, name: "Jack Wallside", level: 29, xp: 7840, place: 4, editable: true, techniques: [120, 0, 0, 0, 0, 0],
      moveEvolutionUses: [18, 0, 0, 0, 0, 0], ie3Stats: ie3Stats(30, 0, [1, 9, 7, 2, 1, 4, 8]) },
    { uid: 2337, name: "Shawn Froste", level: 24, xp: 5290, place: 0, editable: true, techniques: [265, 0, 0, 0, 0, 0],
      moveEvolutionUses: [0, 0, 0, 0, 0, 0], ie3Stats: ie3Stats(0, 0, [0, 0, 0, 0, 0, 0, 0]) },
  ],
  catalog: [],
  techniques: mockTechniquesIe3,
  summary: { code: "AXGP", player: "Mark", team: "Inazuma Japan", chapter: 4, finished: false, members: 18,
    playFrames: 612 * 3600, location: "Liocott Island" },
  marks: { modified: false, imported: false },
};

/** "?ie1" or "?game=YEEF|YEEP|YEEI|YEES" in the address shows an Inazuma Eleven 1 save, "?ie3" or
 * "?game=AXGP|AXGZ|AXBP|AXBZ|AXSP|AXSZ" an Inazuma Eleven 3 (3DS) save (screenshots). */
const query = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
const mockCode = query.get("game")?.toUpperCase();
const mockIsIe1 = query.has("ie1") || mockCode === "IE1" || (mockCode?.startsWith("YEE") ?? false);
const mockIsIe3 = query.has("ie3") || mockCode === "IE3" || (mockCode?.startsWith("AX") ?? false);

function applyMockEdit(target: SaveView, edit: SaveEdit): boolean {
  let changed = false;
  if (edit.money !== undefined && edit.money !== target.money) { target.money = edit.money; changed = true; }
  if (edit.friendship !== undefined && edit.friendship !== target.friendship) { target.friendship = edit.friendship; changed = true; }
  for (const [k, n] of edit.items) {
    const it = target.items.find((i) => i.id === k);
    if (it) { if (it.count !== n) { it.count = n; changed = true; } }
    else { const c = target.catalog.find((i) => i[0] === k); if (c && n > 0) { target.items.push({ id: k, count: n, name: c[1], kind: c[2], locked: false }); changed = true; } }
  }
  target.items = target.items.filter((i) => i.count > 0).sort((a, b) => a.id - b.id);
  for (const [uid, level] of edit.levels) {
    const p = target.players.find((x) => x.uid === uid);
    if (p && p.level !== level) { p.level = level; p.xp = level > 1 ? 10 * (level - 1) ** 2 : 0; changed = true; }
  }
  for (const [uid, techs] of edit.techniques ?? []) {
    const p = target.players.find((x) => x.uid === uid);
    if (p && !techniqueSlotsEqual(p.techniques, techs)) {
      p.techniques = normalizeTechniqueSlots(techs);
      changed = true;
    }
  }
  for (const [uid, stats] of edit.ie3Stats ?? []) {
    const p = target.players.find((x) => x.uid === uid);
    if (p) { p.ie3Stats = { ...stats }; changed = true; }
  }
  for (const [uid, uses] of edit.moveEvolutionUses ?? []) {
    const p = target.players.find((x) => x.uid === uid);
    if (p) { p.moveEvolutionUses = [...uses]; changed = true; }
  }
  if (target.summary && edit.playerName !== undefined) { target.summary.player = edit.playerName; changed = true; }
  if (target.summary && edit.teamName !== undefined) { target.summary.team = edit.teamName; changed = true; }
  if (target.ie1Settings) {
    if (edit.sound !== undefined && edit.sound !== target.ie1Settings.sound) { target.ie1Settings.sound = edit.sound; changed = true; }
    if (edit.bButton !== undefined && edit.bButton !== target.ie1Settings.bButton) { target.ie1Settings.bButton = edit.bButton; changed = true; }
  }
  const team = target.players.filter((p) => p.place > 0);
  if (team.length > 0) target.teamLevel = Math.round(team.reduce((n, p) => n + p.level, 0) / team.length);
  if (changed && target.marks) target.marks.modified = true;
  return changed;
}

/** Reads a save; `lang` (the interface's language) picks the names of a cartridge holding several (IE3). */
export async function readSave(id: string, lang?: string): Promise<SaveView> {
  if (!inTauri) {
    if (mockIsIe3) {
      const view = structuredClone(mockIe3);
      if (mockCode && mockCode.length === 4 && view.summary) view.summary.code = mockCode;
      return view;
    }
    if (mockIsIe1) {
      const checked = !mockCode || mockCode === "IE1" || ["YEEF", "YEEP", "YEEI", "YEES"].includes(mockCode);
      const view = structuredClone(mockIe1);
      if (mockCode && mockCode.length === 4 && view.summary) view.summary.code = mockCode;
      if (!checked) { view.editable = false; view.checked = false; }
      return view;
    }
    // "?game=BEBD" (unchecked IE2 region): shown, never changed.
    if (mockCode && mockCode.length === 4 && !["BEEF", "BEBF", "BEEP", "BEBP", "BEEI", "BEBI", "BEES", "BEBS"].includes(mockCode)) {
      return { ...structuredClone(mock), editable: false, checked: false };
    }
    return structuredClone(mock);
  }
  return invoke<SaveView>("save_edit_read", { id, lang: lang ?? null });
}

/** Writes the changes after a safety copy; returns the copy's id (for "Restore the previous version"). */
export async function writeSave(id: string, edit: SaveEdit, lang?: string): Promise<string | null> {
  if (!inTauri) {
    const changed = applyMockEdit(mockIsIe3 ? mockIe3 : mockIsIe1 ? mockIe1 : mock, edit);
    return changed ? (mockIsIe3 ? "ie3ogre/1765000000000" : "mock/1765000000000.sav") : null;
  }
  return invoke<string | null>("save_edit_write", { id, edit, lang: lang ?? null });
}
