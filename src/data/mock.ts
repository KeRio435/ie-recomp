// Example data: in the browser (npm run dev), and for what the Rust side does not read yet
// (roadmap 2.3.e-4).
// The names and numbers follow a real case: 3 saves, the first one at chapter 3.
import type { Editor3dsData, EditorData, Formation, Game, Mod, Player, Save, Shot } from "./types";
import type { QuickSave } from "./source";

const hoursAgo = (h: number) => new Date(Date.now() - h * 3600_000).toISOString();

export const saves: Save[] = [
  { id: "1", player: "Mark", team: "Raimon", chapter: 3, finished: false, level: 18, members: 16, playMinutes: 760, lastPlayed: hoursAgo(2), art: "a18" },
  { id: "2", player: "Mark", copy: 1, team: "Raimon", chapter: 2, finished: false, level: 11, members: 12, playMinutes: 425, lastPlayed: hoursAgo(26), art: "a02" },
  { id: "3", player: "Mark", team: "Raimon", chapter: 1, finished: false, level: 1, members: 11, playMinutes: 12, lastPlayed: hoursAgo(24 * 38), art: "a13", randomizer: "hello" },
];

/** Sample IE3 3DS save for browser dev preview (?game=ie3 / ?game=AXGP): mirrors real ina3O_save.dat fields. */
export const ie3Save: Save = {
  id: "ie3ogre",
  player: "Mark",
  team: "Inazuma Japan",
  chapter: 4,
  finished: false,
  level: 28,
  members: 22,
  playMinutes: 745,
  lastPlayed: hoursAgo(1),
  art: "a12",
  code: "AXGP",
  location: "Raimon Gate",
  unlockedAchievements: [
    "first_launch",
    "kickoff_story",
    "first_save",
    "first_4v4_win",
    "first_11v11_win",
    "chapter_02",
    "chapter_03",
    "chapter_04",
    "widescreen_match",
    "photographer",
  ],
};

// Only mods a player can really have: the ones the launcher makes (the editor's, a randomizer), the one
// that comes with the game, and the engine's own native example (examples/native-mods). Nothing invented.
export const mods: Mod[] = [
  { id: "editor-ie2fr", name: "Editor", description: "3 players, special techniques, teams, formations, matches, match rules, items and shops changed in the launcher's editor.",
    version: "1", enabled: true, author: "", games: ["BEEF", "BEBF"], conflicts: [{ id: "randomizer-ie2fr-hello", name: "", files: ["data_iz/logic/unitbase.dat"], count: 1, wins: false }] },
  { id: "randomizer-ie2fr-hello", name: "Randomizer hello", description: "Randomizer: seed hello, default options.", version: "1.0", enabled: true, author: "ie_randomizer",
    randomizer: "hello", games: ["BEEF", "BEBF"], conflicts: [{ id: "editor-ie2fr", name: "", files: ["data_iz/logic/unitbase.dat"], count: 1, wins: true }] },
  { id: "TexteHD-en", name: "HD text (choose a font)", description: "Draws the game's text again at high resolution, in the same place, with the font chosen in the mod's options (Atkinson Hyperlegible or Rubik). By default, “The game's letters”: nothing is replaced, the text stays the DS's. Visible with the 3D resolution above ×1.",
    version: "1.1", enabled: true, author: "ie2-recomp", builtin: true, games: ["BEEP", "BEBP"] },
  { id: "debug-overlay", name: "Debug overlay", description: "A panel with the files and overlays the game loads, for modders.", version: "1.0.0", enabled: false, author: "IE Recomp",
    native: { id: "debug-overlay", version: "1.0.0", apiVersion: 1, kitApiVersion: 1, library: "native/debug_overlay.dll", platforms: ["linux", "macos", "windows"],
      hooks: [{ game: "*", targets: ["FS_OpenFileEx", "FS_StartOverlay"] }], dependencies: [], hash: "a83f06d2c9e14b77" } },
];

// Mods set aside in mods/.deleted/ (uninstalled, or replaced by a newer version).
export const deletedMods: Mod[] = [
  { id: "1-randomizer-ie2fr-raimon", name: "Randomizer raimon", description: "Randomizer: seed raimon, default options.", version: "1.0", enabled: false, author: "ie_randomizer", randomizer: "raimon", games: ["BEEF", "BEBF"] },
];

// Saves set aside in saves/deleted/ (restorable from the Saves page).
export const deletedSaves: Save[] = [
  { id: "mark-4.sav", player: "Mark", name: "Before the final", team: "Raimon", chapter: 9, finished: false, level: 46, members: 28, playMinutes: 2210, lastPlayed: hoursAgo(24 * 9), art: "a04" },
];

// Quick saves (savestates/): two sets, without mods and with one set of mods.
const savedAt = (h: number) => Date.now() - h * 3600_000;
export const states: QuickSave[] = [
  { id: "ie2firestorm-slot1.state", slot: 1, mods: null, saved: savedAt(0.5), size: 6_291_456, damaged: false, art: "a16", place: "Inazuma Town · Riverside" },
  { id: "ie2firestorm-slot2.state", slot: 2, mods: null, saved: savedAt(30), size: 6_291_456, damaged: false, art: "a02", place: "Raimon Junior High" },
  { id: "ie2firestorm-slot5.state", slot: 5, mods: null, saved: savedAt(24 * 12), size: 6_029_312, damaged: false, art: "a25", place: null },
  { id: "mods-3f2a9c41d07be815/ie2firestorm-slot1.state", slot: 1, mods: "3f2a9c41d07be815", modNames: ["Randomizer hello v1.0"], saved: savedAt(52), size: 6_291_456, damaged: false, art: "a12", place: "Hokkaido" },
];

// Named as the game names them: the version, then the date.
export const shots: Shot[] = [
  { id: "ie2firestorm-20261210-101500.png", art: "a02", taken: hoursAgo(1) },
  { id: "ie2firestorm-20261210-093100.png", art: "a16", taken: hoursAgo(1.4) },
  { id: "ie2blizzard-20261209-171200.png", art: "a12", taken: hoursAgo(18) },
  { id: "ie2blizzard-20261209-160000.png", art: "a25", taken: hoursAgo(19) },
  { id: "ie2firestorm-en-20261208-210000.png", art: "a16", taken: hoursAgo(40) },
  { id: "ie1-20261207-140000.png", art: "a13", taken: hoursAgo(68) },
  { id: "ie1-20261207-134500.png", art: "a04", taken: hoursAgo(68.3) },
  { id: "ie2firestorm-20261205-201000.png", art: "a05", taken: hoursAgo(110) },
  { id: "ie2firestorm-20261205-200000.png", art: "a18", taken: hoursAgo(110.2) },
];

// Screenshots set aside in .deleted/.
export const deletedShots: Shot[] = [
  { id: "ie2firestorm-20261201-120000.png", art: "a25", taken: hoursAgo(220) },
];

// IE2 French (both halves) and IE1 French are given; IE2's European Firestorm too, so the game
// menu shows the region switch (FR / EU·EN) of a game given in two regions.
export const games: Game[] = [
  // The icons: public/art/icon-BEEF.png and icon-BEBF.png if you put them there (ignored by Git).
  // ?game=<code> shows another one as the version played (BEEP, YEEI...).
  { id: "BEEF", nameKey: "games.fire", game: "ie2", platform: "nds", region: "FR", languages: ["fr"], title: "Inazuma Eleven 2 - Tempête de Feu", stem: "ie2firestorm", editor: true, art: "a18", ready: true, current: true, icon: "/art/icon-BEEF.png" },
  { id: "BEBF", nameKey: "games.ice", game: "ie2", platform: "nds", region: "FR", languages: ["fr"], title: "Inazuma Eleven 2 - Tempête de Glace", stem: "ie2blizzard", editor: true, art: "a05", ready: true, icon: "/art/icon-BEBF.png" },
  { id: "BEEP", nameKey: "games.fireEu", game: "ie2", platform: "nds", region: "EU", languages: ["en"], title: "Inazuma Eleven 2: Firestorm", stem: "ie2firestorm-en", editor: true, art: "a18", ready: true, icon: "/art/icon-BEEP.png" },
  { id: "BEBP", nameKey: "games.iceEu", game: "ie2", platform: "nds", region: "EU", languages: ["en"], title: "Inazuma Eleven 2: Blizzard", stem: "ie2blizzard-en", editor: true, art: "a05", ready: false, icon: "/art/icon-BEBP.png" },
  { id: "BEES", nameKey: "games.fireEs", game: "ie2", platform: "nds", region: "ES", languages: ["es"], title: "Inazuma Eleven 2: Tormenta de Fuego", stem: "ie2firestorm-es", editor: true, art: "a18", ready: false, icon: "/art/icon-BEES.png" },
  { id: "BEBS", nameKey: "games.iceEs", game: "ie2", platform: "nds", region: "ES", languages: ["es"], title: "Inazuma Eleven 2: Ventisca Eterna", stem: "ie2blizzard-es", editor: true, art: "a05", ready: false, icon: "/art/icon-BEBS.png" },
  { id: "BEEI", nameKey: "games.fireIt", game: "ie2", platform: "nds", region: "IT", languages: ["it"], title: "Inazuma Eleven 2: Tempesta di Fuoco", stem: "ie2firestorm-it", editor: true, art: "a18", ready: false, icon: "/art/icon-BEEI.png" },
  { id: "BEBI", nameKey: "games.iceIt", game: "ie2", platform: "nds", region: "IT", languages: ["it"], title: "Inazuma Eleven 2: Bufera di Neve", stem: "ie2blizzard-it", editor: true, art: "a05", ready: false, icon: "/art/icon-BEBI.png" },
  { id: "YEEF", nameKey: "games.ie1", game: "ie1", platform: "nds", region: "FR", languages: ["fr"], title: "Inazuma Eleven", stem: "ie1", editor: true, art: "a12", ready: true, icon: "/art/icon-YEEF.png" },
  { id: "YEEP", nameKey: "games.ie1Eu", game: "ie1", platform: "nds", region: "EU", languages: ["en"], title: "Inazuma Eleven", stem: "ie1en", editor: true, art: "a12", ready: false, icon: "/art/icon-YEEP.png" },
  { id: "YEEI", nameKey: "games.ie1It", game: "ie1", platform: "nds", region: "IT", languages: ["it"], title: "Inazuma Eleven", stem: "ie1it", editor: true, art: "a12", ready: false, icon: "/art/icon-YEEI.png" },
  { id: "YEES", nameKey: "games.ie1Es", game: "ie1", platform: "nds", region: "ES", languages: ["es"], title: "Inazuma Eleven", stem: "ie1es", editor: true, art: "a12", ready: false, icon: "/art/icon-YEES.png" },
  { id: "YEEJ", nameKey: "games.ie1Jp", game: "ie1", platform: "nds", region: "JP", languages: ["ja"], title: "イナズマイレブン", stem: "ie1jp", editor: false, art: "a12", ready: false, icon: "/art/icon-YEEJ.png" },
  { id: "AXGP", nameKey: "games.ogre", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "fr", "de"], title: "Inazuma Eleven 3: Team Ogre Attacks!", stem: "ie3ogre", editor: false, playable: true, art: "a25", ready: false },
  { id: "AXGZ", nameKey: "games.ogre", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "es", "it"], title: "Inazuma Eleven 3: Team Ogre Attacks!", stem: "ie3ogre-esit", editor: false, playable: true, art: "a25", ready: false },
  { id: "AXBP", nameKey: "games.bomb", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "fr", "de"], title: "Inazuma Eleven 3: Bomb Blast", stem: "ie3bomb", editor: false, playable: true, art: "a12", ready: false },
  { id: "AXBZ", nameKey: "games.bomb", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "es", "it"], title: "Inazuma Eleven 3: Bomb Blast", stem: "ie3bomb-esit", editor: false, playable: true, art: "a12", ready: false },
  { id: "AXSP", nameKey: "games.spark", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "fr", "de"], title: "Inazuma Eleven 3: Lightning Bolt", stem: "ie3spark", editor: false, playable: true, art: "a02", ready: false },
  { id: "AXSZ", nameKey: "games.spark", game: "ie3", platform: "3ds", region: "EU", languages: ["en", "es", "it"], title: "Inazuma Eleven 3: Lightning Bolt", stem: "ie3spark-esit", editor: false, playable: true, art: "a02", ready: false },
];

export const version = { current: "0.2.0", available: "0.3.0" };

// The editor in the browser: made-up players and techniques (the real ones come from the player's cartridge).
const player = (id: number, name: string, position: Player["position"], element: Player["element"], lead: number): Player => ({
  id, uid: id + 10, name, short: name.split(" ")[0], team: 1, position, element, female: false, fp: [60, 180, 2], tp: [50, 160, 3],
  stats: Array.from({ length: 7 }, (_, i) => [12 + (i === lead ? 6 : 0), 60 + (i === lead ? 18 : 0), 2] as [number, number, number]),
  techniques: [[1, 1], [2, 12], [0, 0], [0, 0]], nickname: name.split(" ")[0], price: 20, transfer: [8, 90], search: [7, 28],
});
// Made-up formation points: each place's 14 points spread around its spot, as if following the ball up the field.
const spots442: [number, number, number][] = [[1, 2048, 3985], [2, 448, 3090], [2, 1398, 3270], [2, 2603, 3270], [2, 3584, 3062], [3, 352, 2271], [3, 1270, 2534],
  [3, 3680, 2271], [3, 2603, 2534], [4, 2027, 2007], [4, 1504, 2118]];
const spots352: [number, number, number][] = [[1, 2048, 3985], [2, 900, 3200], [2, 2048, 3300], [2, 3196, 3200], [3, 300, 2500], [3, 1200, 2650], [3, 2048, 2450],
  [3, 2896, 2650], [3, 3796, 2500], [4, 1500, 1900], [4, 2596, 1900]];
const mockFormation = (id: number, spots: [number, number, number][]): Formation => ({
  id, roles: spots.map(([r]) => r),
  places: spots.map(([r, x, y]) => Array.from({ length: 14 }, (_, j) => {
    const reach = r === 1 ? 0.15 : 1;
    return [Math.round(x + reach * (j % 2 ? 1 : -1) * (j % 5) * 70), Math.round(y - reach * (j - 4) * 150)] as [number, number];
  })),
});
export const editor: EditorData = {
  players: [player(1, "Léo Martin", "GK", "earth", 3), player(2, "Hugo Petit", "DF", "wood", 1), player(3, "Sam Leroy", "MF", "wind", 2),
    player(4, "Noé Garnier", "FW", "fire", 0)],
  techniques: [{ id: 1, name: "Big Wall", kind: "catch", tp: 20, power: 40, element: "earth" },
    { id: 2, name: "Comet Kick", kind: "shoot", tp: 30, power: 55, element: "fire", players: 2, partner_technique: 3 },
    { id: 3, name: "Gust Step", kind: "dribble", tp: 15, power: 30, element: "wind" }],
  teams: [{ id: 1, name: "Blue Harbour", captain: 11, places: Array.from({ length: 32 }, (_, i) => (i < 4 ? [11 + i, i + 1] : [0, 0]) as [number, number]), formation: 1, kit: 1, equipment: [151, 151, 201] },
    { id: 9, name: "Thunder Peak", captain: 0, places: Array.from({ length: 32 }, () => [0, 0] as [number, number]), formation: 2, kit: 37, equipment: [151, 151, 201] }],
  game_players: [], game_techniques: [], game_teams: [],
  formations: ["4-4-2", "3-5-2", "4-5-1", "3-4-3"],
  formation_spots: [spots442, spots352],
  formation_places: [mockFormation(1, spots442), mockFormation(2, spots352)],
  game_formations: [],
  matches: [{ id: 35, number: 37, opponent: 70, level: 1, field: 0x49, rule: 104, start_half: 1, vs_screen: false, keep_recruited: false, music: 10, script: 0x1000023 },
    { id: 36, number: 38, opponent: 1, level: 2, field: 0x45, rule: 4, start_half: 1, vs_screen: true, keep_recruited: false, music: 11, script: 0x1000024 }],
  game_matches: [],
  rules: [{ id: 4, objective: "", objectives: [{ kind: 1, count: 1 }, { kind: 1, count: 1 }], first_half: 1800, flags: 0x23 },
    { id: 8, objective: "", objectives: [{ kind: 1, count: 1 }, { kind: 1, count: 1 }], first_half: 1800, flags: 0x3F },
    { id: 104, objective: "Score first!", objectives: [{ kind: 6, count: 1 }, { kind: 6, count: 1 }], first_half: 900, flags: 0x73A1 }],
  game_rules: [],
  music_titles: [[10, "Team theme"], [11, "Match theme"]],
  team_numbers: [[1, "Blue Harbour"], [70, "???"]],
  items: [{ id: 1, name: "Mineral water", kind: "drink", value: 25, price: 25 }, { id: 2, name: "Sports drink", kind: "drink", value: 50, price: 70 },
    { id: 11, name: "Cereal bar", kind: "food", value: 25, price: 30 }, { id: 291, name: "Comet Kick", kind: "manual", value: 2, price: 1300 },
    { id: 151, name: "Harbour boots", kind: "boots", value: 16385, price: 100 }, { id: 201, name: "Harbour gloves", kind: "gloves", value: 16425, price: 100 }],
  game_items: [],
  shops: [{ id: 3, name: "Corner Shop - Harbour", items: [1, 2, 11] }],
  game_shops: [],
};

// The editor of Inazuma Eleven 1 in the browser (`?game=ie1`): the same made-up records, with IE1's music (P<n>
// and a second sequence SR_<nnn>) and no music player titles.
export const editorIe1: EditorData = {
  ...editor,
  game: "ie1",
  matches: [{ id: 1, number: 1, opponent: 70, level: 20, field: 1, rule: 52, start_half: 2, vs_screen: false, keep_recruited: false, music: 1, music_sr: 1, script: 94000100 },
    { id: 2, number: 2, opponent: 1, level: 3, field: 1, rule: 48, start_half: 1, vs_screen: true, keep_recruited: false, music: 1, music_sr: 1, script: 94000200 },
    { id: 5, number: 5, opponent: 1, level: 18, field: 9, rule: 16, start_half: 1, vs_screen: true, keep_recruited: false, music: 4, music_sr: 0, script: 94000500 }],
  rules: [16, 48, 52].map((id) => ({ id, objective: "", objectives: [{ kind: 1, count: 1 }, { kind: 1, count: 1 }], first_half: 1800, flags: 0x23 })),
  music_titles: [],
};

// The game's logs (logs/game/, report.rs): the launcher's header, then the game's output.
const logHeader = (game: string, code: string, title: string, started: string, diagnostic: boolean) =>
  `IE Recomp launcher 0.1.31, kit 0.1.60\nGame: ${title} (${code}, ${game})\nPlatform: Windows x86_64\nStarted: ${started.replace("_", " ").replace(/-(\d\d)-(\d\d)$/, ":$1:$2")} UTC\n` +
  `Diagnostic mode: ${diagnostic ? "on" : "off"}\nEnvironment: ${diagnostic ? "NTR_PACING_LOG=1 NTR_LOG_3D=1 NTR_LOG_WM=1" : "-"}\n----\n`;
const gameOutput = (diagnostic: boolean) => {
  const lines = ["[host] Direct3D 12: NVIDIA GeForce RTX 3060 (driver 32.0.15.6094)", "[host] window 1280x960, vsync auto (display 60 Hz)",
    "[mods] 2 enabled: editor-ie2fr, randomizer-ie2fr-hello", "[save] saves/mark-1.sav (65536 bytes)", "[audio] 48000 Hz, queue target 50 ms"];
  for (let s = 0; diagnostic && s < 40; s++) {
    lines.push(`[pacing] ${(59.9 + (s % 3) * 0.03).toFixed(2)} fps, 60 shown, ${s === 17 ? 3 : 0} caught up, audio queue min ${(38 + (s * 7) % 9).toFixed(1)} ms, target 50.0 ms`);
    if (s % 5 === 0) lines.push(`[3d] swap: ${1180 + s * 3} polygons drawn, ${4012 + s * 11} vertices, ${210 + s} culled, 12 clipped away; DISP3DCNT 0x1003`);
    if (s === 17) lines.push("[audio] the sound ran out 2 times in the last second (queue target 50 ms)");
  }
  lines.push("[host] quit (window closed)");
  return lines.join("\n") + "\n";
};
export const logs: { name: string; game: string; started: string; modified: number; text: string }[] = [
  ["ie2firestorm", "BEEF", "Inazuma Eleven 2 - Tempête de Feu", "2026-12-10_14-03-22", 0.5, true],
  ["ie2firestorm", "BEEF", "Inazuma Eleven 2 - Tempête de Feu", "2026-12-09_20-41-07", 18, false],
  ["ie2blizzard", "BEBF", "Inazuma Eleven 2 - Tempête de Glace", "2026-12-08_17-12-55", 45, false],
  ["ie1", "YEEF", "Inazuma Eleven", "2026-12-07_13-45-10", 70, false],
].map(([game, code, title, started, h, diag]) => ({
  name: `${game}-${started}.log`, game: game as string, started: started as string, modified: Date.now() - (h as number) * 3600_000,
  text: logHeader(game as string, code as string, title as string, started as string, diag as boolean) + gameOutput(diag as boolean),
}));

/** The bug report filled in (`?bug=filled`) for browser preview without bundled artwork. */
export async function mockReportDraft() {
  return {
    title: "The game freezes after the second half kick-off",
    description: "Chapter 4, match against Shuriken. After the half-time scene the field shows but nothing moves; the music goes on. It happens every time with this save.",
    discordUser: "mark_evans",
    shots: [] as { name: string; data: string }[],
  };
}

// Account legal consents, DSA sanctions/appeals, and player reports (browser mock only; desktop uses Tauri commands).
const mockConsentsState = {
  currentVersions: { terms: "2026-12-22", privacy: "2026-12-22.2" },
  consents: [] as { id: string; docKind: "terms" | "privacy"; docVersion: string; acceptedAt: string; ipTruncated: string; alreadyRecorded?: boolean }[],
};

const mockLegalNotices: { docKind: "terms" | "privacy"; docVersion: string; previousVersion: string | null; summary: string[] }[] = [
  { docKind: "terms", docVersion: "2026-12-22", previousVersion: "2026-12-16", summary: [
    "A ban follows the person: deleting a banned account does not end the ban.",
    "You can appeal a sanction even when you can no longer sign in.",
  ] },
  { docKind: "privacy", docVersion: "2026-12-22.2", previousVersion: "2026-12-22", summary: [
    "Old versions of your online save are now deleted: the last 10 and everything newer than 30 days stay.",
  ] },
];

const mockSanctionsState: {
  id: string; kind: string; scope: string; reasonCode: string; reasonText: string;
  issuedAt: string; expiresAt: string | null; revokedAt: string | null; active: boolean;
  appealStatus: string; appealText: string | null; appealedAt: string | null;
  decidedAt: string | null; decidedNote: string | null;
}[] = [];

export function mockAccountConsents() {
  return {
    currentVersions: { ...mockConsentsState.currentVersions },
    consents: mockConsentsState.consents.map((c) => ({ ...c })),
    pending: mockLegalNotices.filter((n) => !mockConsentsState.consents.some((c) => c.docKind === n.docKind && c.docVersion === n.docVersion)),
  };
}

export function mockAcceptConsent(docKind: "terms" | "privacy", docVersion: string) {
  const existing = mockConsentsState.consents.find((c) => c.docKind === docKind && c.docVersion === docVersion);
  if (existing) return { ...existing, alreadyRecorded: true };
  const rec = {
    id: `mock-consent-${mockConsentsState.consents.length + 1}`,
    docKind,
    docVersion,
    acceptedAt: new Date().toISOString(),
    ipTruncated: "127.0.0.0/24",
    alreadyRecorded: false,
  };
  mockConsentsState.consents.unshift(rec);
  return { ...rec };
}

export function mockAccountSanctions() {
  return mockSanctionsState.map((s) => ({ ...s }));
}

export function mockAppealSanction(sanctionId: string, reason: string) {
  const target = mockSanctionsState.find((s) => s.id === sanctionId);
  if (target?.revokedAt) {
    throw new Error(JSON.stringify({ code: "account.sanctionRevoked", params: {}, message: "This sanction has already been lifted" }));
  }
  if (target && target.appealStatus !== "none") {
    throw new Error(JSON.stringify({ code: "account.appealAlreadySubmitted", params: {}, message: "An appeal has already been submitted for this sanction" }));
  }
  const appealedAt = new Date().toISOString();
  const appealText = reason.trim();
  if (target) {
    target.appealStatus = "pending";
    target.appealText = appealText;
    target.appealedAt = appealedAt;
  }
  return { id: sanctionId, appealStatus: "pending", appealText, appealedAt };
}

export function mockSubmitReport(category: string, targetId: string) {
  return {
    id: `mock-report-${Date.now()}`,
    targetAccountId: targetId.trim(),
    category: category.trim(),
    status: "open",
    createdAt: new Date().toISOString(),
  };
}


/** The IE3 browser in the browser preview: made-up records, never the cartridge's. */
const curveXp = (k: number) => Array.from({ length: 98 }, (_, i) => Math.round(k * (i + 2) ** 2.4));
export const editor3ds: Editor3dsData = {
  game: "ie3", lang: "en", langs: ["en", "fr", "de"], editable: true, game_players: [], changed_ids: [],
  players: ([
    [1, 1, "Mark Evans", "Mark", 3, "GK", "earth"], [2, 2, "Nathan Swift", "Nathan", 2, "DF", "wind"],
    [3, 3, "Jack Wallside", "Jack", 4, "DF", "earth"], [4, 4, "Jude Sharp", "Jude", 2, "MF", "wind"],
    [5, 5, "Axel Blaze", "Axel", 3, "FW", "fire"], [6, 6, "Shawn Frost", "Shawn", 3, "FW", "wind"],
    [7, 9, "Kevin Dragonfly", "Kevin", 1, "FW", "wood"], [8, 12, "Max Carson", "Max", 1, "MF", "wind"],
    [9, 20, "Celia Hills", "Celia", 1, "MF", "wind"],
  ] as const).map(([id, uid, name, short, curve, position, element]) => ({
    id, uid, name, short, curve, position, element, female: id === 9,
    stats: {
      values: [[40 + id, 120 + id], [80 + id, 130 + id], ...[0, 1, 2, 3, 4, 5, 6].map((k) => [8 + ((id * 7 + k * 5) % 20), 60 + ((id * 13 + k * 11) % 40)])] as [number, number][],
      curves: [1, 2, 3, 2, 1, 3, 2, 4, 1],
      techniques: [{ id: [1, 4, 4, 3, 2, 2, 3, 3, 5][id - 1], level: 1 }, { id: id % 2 ? 5 : 0, level: id % 2 ? 18 : 0 }, { id: 0, level: 0 }, { id: id === 1 ? 6 : 0, level: id === 1 ? 100 : 0 }],
    },
  })),
  techniques: ([
    [1, "God Hand", "catch", "earth", 22, 11], [2, "Fire Tornado", "shoot", "fire", 30, 40],
    [3, "Illusion Ball", "dribble", "wood", 18, 25], [4, "The Wall", "block", "earth", 20, 30],
    [5, "Speed Star", "skill", "wind", 0, 0], [6, "Majin The Hand", "catch", "earth", 40, 36],
  ] as const).map(([id, name, kind, element, tp, power]) => ({ id, name, kind, element, tp, power, partners: 0 })),
  game_techniques: [], changed_techniques: [],
  teams: ([[0, 1, "Raimon", 1, 10], [1, 2, "Team A", 2, 11], [2, 3, "Team B", 1, 12]] as const).map(([id, number, name, formation, kit]) => ({
    id, number, name, formation, kit, captain: id === 0 ? 1 : 0,
    places: Array.from({ length: 36 }, (_, k): [number, number] => (id === 0 && k < 9 ? [[1, 2, 3, 4, 5, 6, 9, 12, 20][k], k + 1] : [0, 0])),
  })),
  game_teams: [], changed_teams: [], text_lang: "en", stats: true, techniques_editable: true, teams_editable: true,
  items: [{ id: 1, name: "Sports Drink" }, { id: 2, name: "Rice Ball" }, { id: 3, name: "Training Boots" }],
  curves: [1, 2, 3, 4].map((id) => ({ id, xp: curveXp(0.6 + id * 0.15), players: id === 4 ? 1 : 2 + (id % 2) })),
  sources: ["inazuma3_ogre/data_iz/logic/lvup_exp.dat", "en/inazuma3_ogre/data_iz/logic/unitbase.dat", "en/inazuma3_ogre/data_iz/logic/unitno.dat",
    "en/inazuma3_ogre/data_iz/logic/unitstat.dat", "en/inazuma3_ogre/data_iz/logic/command.dat", "en/inazuma3_ogre/data_iz/logic/command.STR",
    "en/inazuma3_ogre/data_iz/logic/team.pkb", "en/inazuma3_ogre/data_iz/logic/item.dat"],
};

/** An example spoiler of the randomizer (made-up names: never the game's). */
export function randomizerSpoiler(seed: string): string {
  return [`IE randomizer v1, BEEF, seed ${seed}, default options`, "[techniques]", "Player A: Technique 1 (lv 1), Technique 7 (lv 12), Technique 3 (lv 25)",
    "Player B: Technique 9 (lv 1), Technique 2 (lv 18)", "[recruits]", "Player C (FW): kick 71, guard 40, speed 66 at 99", "[opponents]",
    "Team D (12): Player E, Player F, Player G, Player H", "[formations]", "Team D (12): 3-5-2 (4)", "[kits]", "Team D (12): kit 41",
    "[shops]", "Shop 1 (0): Item 4, Item 9, Item 2", "[recruit costs]", "transfer_prices: 114 lines", "search_prices: 226 lines", ""].join("\n");
}
