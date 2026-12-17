// The save editor's data (Rust side: src-tauri/src/save_edit.rs). In the browser, a made-up save.
import { invoke } from "@tauri-apps/api/core";
import { inTauri } from "../lib/backend";
import type { SaveMarks } from "./types";

export interface ItemCount { id: number; count: number; name: string; kind: string; locked: boolean }
export interface PlayerLevel { uid: number; name: string; level: number; xp: number; place: number; editable: boolean }
export interface SaveSummaryView {
  code: string; player: string; team: string; chapter: number; finished: boolean; members: number; playFrames: number;
}
/** Verified IE1 in-game system settings (0x9CA sound output, 0x9CB B button; values 0 or 1). */
export interface Ie1Settings {
  sound: number;
  bButton: number;
}
export interface SaveView {
  game: "ie2" | "ie1"; editable: boolean;
  /** The save's region was checked against the editor (false: shown, never changed; older launchers send none). */
  checked?: boolean; money: number; friendship: number; teamLevel: number;
  items: ItemCount[]; players: PlayerLevel[]; catalog: [number, string, string][]; named: boolean;
  summary?: SaveSummaryView;
  ie1Settings?: Ie1Settings;
  marks?: SaveMarks;
}
export interface SaveEdit {
  money?: number; friendship?: number; items: [number, number][]; levels: [number, number][];
  sound?: number; bButton?: number;
}

/** The limits the Rust side checks too. */
export const MONEY_MAX = 999999, ITEM_MAX = 99, LEVEL_MAX = 99;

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
    { uid: 1, name: "Mark Evans", level: 24, xp: 2520, place: 1, editable: true },
    { uid: 2337, name: "Shawn Froste", level: 23, xp: 2341, place: 2, editable: true },
    { uid: 2517, name: "Eugene Conwell", level: 25, xp: 2605, place: 3, editable: true },
    { uid: 1092, name: "Bobby Shearer", level: 24, xp: 2520, place: 4, editable: true },
    { uid: 2381, name: "Darren LaChance", level: 25, xp: 4568, place: 5, editable: true },
    { uid: 2, name: "Nathan Swift", level: 12, xp: 1339, place: 0, editable: true },
  ],
  catalog: [[1, "Eau minérale", "drink"], [2, "Boisson de sport", "drink"], [9, "Lait", "drink"], [12, "Barre énergétique", "food"],
    [13, "Super tablette", "food"], [151, "Crampons Raimon", "boots"], [707, "Artilleur acrobatique", "manual"]],
};

const mockIe1: SaveView = {
  game: "ie1", editable: true, checked: true, money: 0, friendship: 0, teamLevel: 18, named: true,
  items: [], players: [], catalog: [],
  summary: { code: "YEEF", player: "Mark", team: "Raimon", chapter: 4, finished: false, members: 14, playFrames: 425 * 3600 },
  ie1Settings: { sound: 0, bButton: 0 },
  marks: { modified: false, imported: false },
};

/** "?ie1" or "?game=YEEF|YEEP|YEEI|YEES" in the address shows an Inazuma Eleven 1 save (screenshots). */
const query = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
const mockCode = query.get("game")?.toUpperCase();
const mockIsIe1 = query.has("ie1") || mockCode === "IE1" || (mockCode?.startsWith("YEE") ?? false);

export async function readSave(id: string): Promise<SaveView> {
  if (!inTauri) {
    if (mockIsIe1) {
      const checked = !mockCode || mockCode === "IE1" || ["YEEF", "YEEP", "YEEI", "YEES"].includes(mockCode);
      const view = structuredClone(mockIe1);
      if (mockCode && mockCode.length === 4 && view.summary) view.summary.code = mockCode;
      if (!checked) { view.editable = false; view.checked = false; }
      return view;
    }
    // "?game=BEEP" (unchecked IE2 region): shown, never changed.
    if (mockCode && mockCode.length === 4 && !mockCode.endsWith("F")) return { ...structuredClone(mock), editable: false, checked: false };
    return structuredClone(mock);
  }
  return invoke<SaveView>("save_edit_read", { id });
}

/** Writes the changes after a safety copy; returns the copy's id (for "Restore the previous version"). */
export async function writeSave(id: string, edit: SaveEdit): Promise<string | null> {
  if (!inTauri) {
    if (mockIsIe1) {
      let changed = false;
      if (mockIe1.ie1Settings) {
        if (edit.sound !== undefined && edit.sound !== mockIe1.ie1Settings.sound) { mockIe1.ie1Settings.sound = edit.sound; changed = true; }
        if (edit.bButton !== undefined && edit.bButton !== mockIe1.ie1Settings.bButton) { mockIe1.ie1Settings.bButton = edit.bButton; changed = true; }
      }
      if (changed && mockIe1.marks) mockIe1.marks.modified = true;
      return changed ? "mock/1765000000000.sav" : null;
    }
    // The made-up save changes for the page's session (10 n² experience for level n + 1).
    if (edit.money !== undefined) mock.money = edit.money;
    if (edit.friendship !== undefined) mock.friendship = edit.friendship;
    for (const [k, n] of edit.items) {
      const it = mock.items.find((i) => i.id === k);
      if (it) it.count = n;
      else { const c = mock.catalog.find((i) => i[0] === k); if (c) mock.items.push({ id: k, count: n, name: c[1], kind: c[2], locked: false }); }
    }
    mock.items = mock.items.filter((i) => i.count > 0).sort((a, b) => a.id - b.id);
    for (const [uid, level] of edit.levels) {
      const p = mock.players.find((x) => x.uid === uid);
      if (p) { p.level = level; p.xp = level > 1 ? 10 * (level - 1) ** 2 : 0; }
    }
    const team = mock.players.filter((p) => p.place > 0);
    mock.teamLevel = Math.round(team.reduce((n, p) => n + p.level, 0) / team.length);
    if (mock.marks) mock.marks.modified = true;
    return "mock/1765000000000.sav";
  }
  return invoke<string | null>("save_edit_write", { id, edit });
}
