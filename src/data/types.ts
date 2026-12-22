// Data shown by the launcher. The saves are read by the Rust side (source.ts); the rest is
// still examples (mock.ts).

/** An illustration: the identifier of an image extracted from the player's cartridge. */
export type ArtId = string;

/** Permanent origin marks of a save (decision 0011): once set, a mark never goes away. */
export interface SaveMarks {
  modified: boolean;
  imported: boolean;
}

export interface Save {
  id: string;
  player: string;
  /** The name given by the player (otherwise "PLAYER · Chapter N"). */
  name?: string;
  /** Copy number: "(Copy)", "(Copy 2)"… */
  copy?: number;
  team: string;
  chapter: number; // 1 to 10
  /** The story is finished (the game shows chapter 10 with a bolt). */
  finished: boolean;
  level: number;
  members: number;
  playMinutes: number;
  /** Date of the last game (ISO). */
  lastPlayed: string;
  art: ArtId;
  /** The game code of the cartridge that made it: BEEF (Fire Storm, French), BEBS (Blizzard,
   *  Spanish)… Every version plays every save; the list tags those of another cartridge. */
  code?: string;
  /** True when a 3DS edition folder exists (e.g. achievements or pre-allocated save) without an active save slot. */
  empty?: boolean;
  /** Current area / location name read from an IE3 3DS save (absent for DS saves). */
  location?: string;
  /** Permanent origin marks (decision 0011: modified / imported). */
  marks?: SaveMarks;
  /** Unlocked achievement identifiers read from a 3DS edition's achievements.json and verified save. */
  unlockedAchievements?: string[];
  /** The seed of the randomizer mod it was last played with (a badge). */
  randomizer?: string;
}

export interface Mod {
  /** The name of the folder or .zip in mods/. */
  id: string;
  name: string;
  description: string;
  version: string;
  enabled: boolean;
  /** A newer version is published. Nothing fills it yet (no mod catalogue): the badge only
   *  shows when it is true. */
  hasUpdate?: boolean;
  author: string;
  /** Example (mock.ts): name and description are translation keys, with a long text and a warning. */
  example?: boolean;
  /** Comes with the game: always installed, can be turned off (Rust mods.rs). */
  builtin?: boolean;
  /** A translation of the game's text (type = translation in mod.ini): its language code. */
  language?: string;
  /** The versions it is made for (game in mod.ini: "BEEF", "BEBF"); empty or absent: all of them. */
  games?: string[];
  /** Enabled, and other enabled mods replace some of the same files (Rust mods.rs). */
  conflicts?: ModConflict[];
  /** Made by the randomizer (Mods › Randomizer, Rust randomizer.rs): its seed. */
  randomizer?: string;
  /** A native mod: code the game loads (mod.json and a library, Rust native_mods.rs). */
  native?: NativeMod;
}

/** Why a native mod cannot run here (Rust native_mods.rs `problem`). */
export type NativeModProblem = "zip" | "manifest" | "noLibrary" | "libraryMissing" | "apiNewer" | "kitTooOld";

/** A native mod's manifest as the launcher checked it. */
export interface NativeMod {
  /** `id` of mod.json (what dependencies name). */
  id: string;
  version: string;
  /** The mod API version it was built with, and the kit's (0: the kit has no native mods; absent: no kit). */
  apiVersion: number; kitApiVersion?: number;
  /** The library for this OS, inside the mod's folder. */
  library?: string;
  /** The platforms it ships a library for (windows, linux, macos). */
  platforms: string[];
  /** The functions it may hook, by cartridge ("*": every one). */
  hooks: { game: string; targets: string[] }[];
  dependencies: NativeDep[];
  problem?: NativeModProblem;
  /** Fingerprint of mod.json and the library: the trust warning comes back when it changes. */
  hash: string;
}

export interface NativeDep {
  id: string;
  /** Minimum version ("" for any). */
  version: string;
  state: "ok" | "missing" | "disabled" | "old";
}

/** Two enabled mods replace the same files: the game takes the one later in the load order. */
export interface ModConflict {
  /** The other mod. */
  id: string; name: string;
  /** What both replace (at most 30), and how many in all. */
  files: string[]; count: number;
  /** This mod's files are the ones the game uses. */
  wins: boolean;
}

export interface Achievement {
  id: string;
  icon: "save" | "flag" | "bolt" | "jersey" | "clock" | "trophy" | "ball" | "monitor" | "image" | "medal";
  /** 1 = unlocked, 0 = locked, in between = in progress. */
  progress: number;
}

export interface Shot {
  id: string;
  /** The file's image (real window), otherwise an example illustration. */
  src?: string;
  art?: ArtId;
  taken: string;
}

/** A version of a game (Rust `versions`, cartridge.rs): its id is the game code (BEEF, BEBF, BEEP,
 *  BEBP, BEES, BEBS, BEEI, BEBI for IE2; YEEF, YEEP, YEEI, YEES, YEEJ for IE1; AXGP, AXGZ, AXBP, AXBZ, AXSP, AXSZ for IE3 3DS). */
export interface Game {
  id: string;
  /** Its name in the interface (`games.<id>`); a version the launcher does not know yet (added by
   *  the kit) has none: its `title` stands in. */
  nameKey: string;
  /** The game it is a version of: "ie2" (Fire Storm, Blizzard), "ie1" or "ie3" (none: ie2). */
  game?: string;
  /** Console platform: "nds" or "3ds" (none: "nds"). */
  platform?: "nds" | "3ds";
  /** Its region, shown as a badge: FR, EU, IT, JP. */
  region: string;
  /** The languages of the cartridge's text (en, fr, it, ja, de), shown beside the region. */
  languages?: string[];
  /** The launcher takes its cartridge (false: recognised only, the Japanese IE1; shown greyed). */
  supported?: boolean;
  /** Its title in the cartridge's own language ("Inazuma Eleven 2: Firestorm"). */
  title?: string;
  /** The stem of its files (ie2firestorm, ie2firestorm-en, ie3ogre): its screenshots' names start with it. */
  stem?: string;
  /** Its save and tables are known to the editors (French IE2 and European IE1 cartridges). */
  editor?: boolean;
  /** The kit builds it (otherwise its cartridge is kept and waits). */
  playable?: boolean;
  art: ArtId;
  /** Its cartridge was given. */
  ready: boolean;
  /** The version played now. */
  current?: boolean;
  /** Its cartridge's icon (DS 32 × 32 banner or 3DS 48 × 48 SMDH), once read from the cartridge:
   *  a file path (Tauri) or a URL (browser). Without it, the illustration `art` stands in. */
  icon?: string;
}

export interface Language {
  code: string;
  /** Name of the language in that language. */
  name: string;
  /** Percentage of translated keys (computed by scripts/check-i18n.mjs). */
  done: number;
}

/** A player of the editor (Rust editor.rs): FP, TP and stats are [level 1, level 99, growth curve]. */
export interface Player {
  /** uid: its number in the teams (read-only). */
  id: number; uid: number; name: string; short: string; team: number;
  position: "" | "GK" | "DF" | "MF" | "FW"; element: Element; female: boolean;
  fp: [number, number, number]; tp: [number, number, number];
  /** Kick, body, control, guard, speed, stamina, guts. */
  stats: [number, number, number][];
  /** The 4 special techniques: [technique id, level it is learnt at (100: not by level)]. */
  techniques: [number, number][];
  /** The nickname the game's player search shows, when it has one. */
  nickname?: string | null;
  /** Its price: a line (from 1) of the recruitment tables, which other players may share (0: none). */
  price?: number;
  /** [level it joins at, cost in friendship points]: by transfer and by the search by place. */
  transfer?: [number, number] | null; search?: [number, number] | null;
}
export type Element = "" | "wind" | "wood" | "fire" | "earth";

/** A special technique of the editor: its name is text, changed by the translations. */
export interface Technique { id: number; name: string; kind: string; tp: number; power: number; element: Element; players?: number;
  /** What a partner must have: a technique (an id) or an element. Shown, not changed. */
  partner_technique?: number; partner_element?: Element }

/** What the editor shows: the game with the editor mod's changes, and the game's own records of what it changes. */
/** A team: captain (a player uid) and its 32 places, [player uid (0: empty), shirt number]. */
/** formation: a number of EditorData.formations, counted from 1 (none: the game's). */
export interface Team { id: number; name: string; captain: number; places: [number, number][]; formation?: number;
  /** The kits (a record of wearset.dat, as another team's kit; none: the game's). */
  kit?: number;
  /** Boots, boots and gloves: numbers of EditorData.items (none: the game's). */
  equipment?: [number, number, number] }

/** A match of the story (games.dat): number is the game's own, opponent a team number (EditorData.team_numbers),
 *  level the opponent's level (1 to 99). */
export interface Match { id: number; number: number; opponent: number; level: number;
  /** The field it is played on: one of the fields the game's matches use. */
  field: number;
  /** The rule: a gamerule.dat record number (EditorData.rules), a multiple of 4. */
  rule: number;
  /** The half the match starts in: 1 or 2. */
  start_half: number;
  /** Whether the "Raimon VS ..." screen comes before the kick-off. */
  vs_screen: boolean;
  /** Whether the opponent keeps the players you recruited (games.dat 0x0D = 1, friendly matches and encounters);
   *  false: they leave the opposing team (story matches). */
  keep_recruited: boolean;
  /** The music, sequence P<n>, and the script (what is said before the kick-off): those of a match of the game. */
  music: number; script: number;
  /** Inazuma Eleven 1 only: the second sequence SR_<nnn> played with the music (0: none). Always 0 in IE2. */
  music_sr?: number }

/** What a side must do to win (gamerule.dat 0x00-0x03): kind 1 the most goals, 6 lead by `count` goals,
 *  7 still standing when time runs out, 8 take the ball `count` times; count is 0 to 99. */
export interface Objective { kind: number; count: number }

/** A rule a match can have: its gamerule.dat record number and the objective's text of the 4 against 4 rules
 *  (read-only), what each side must do (the player's side first), the length of the first half and the flags
 *  (read-only). Older launchers' Rust sends only id and objective. */
export interface Rule { id: number; objective: string; objectives?: [Objective, Objective]; first_half?: number; flags?: number }

/** A formation of fmt.pkb (from 1): the role of each place (1 GK, 2 DF, 3 MF, 4 FW) and its 14 [x, y] points,
 *  x across the field and y toward the team's own goal, 0 to 4 095 (a few points of the game are off the field). */
export interface Formation { id: number; roles: number[]; places: [number, number][][] }

/** An item: value is what a drink or food gives back (999: all) or the technique a manual teaches. */
export interface Item { id: number; name: string; kind: string; value: number; price: number }
/** A shop and the items it sells (numbers of EditorData.items, 32 at most). */
export interface Shop { id: number; name: string; items: number[] }

export interface EditorData {
  players: Player[]; techniques: Technique[]; teams: Team[];
  game_players: Player[]; game_techniques: Technique[]; game_teams: Team[];
  /** The names of the formations ("4-4-2"), the first one numbered 1. */
  formations: string[];
  /** Each formation's players: [role (1 GK, 2 DF, 3 MF, 4 FW), x, y], 0 to 4 095, y toward the own goal. */
  formation_spots?: [number, number, number][][];
  /** Older launchers' Rust sends none of these. */
  matches?: Match[]; game_matches?: Match[];
  /** The rules a match can have, and [n, title] of the music sequences P<n> that have a title. */
  rules?: Rule[]; music_titles?: [number, string][];
  /** The game's rules and formations of those the mod changes, and every formation's points as the mod makes them. */
  game_rules?: Rule[]; formation_places?: Formation[]; game_formations?: Formation[];
  /** [team number, team name] of every team: the opponents a match can have. */
  team_numbers?: [number, string][];
  items?: Item[]; game_items?: Item[]; shops?: Shop[]; game_shops?: Shop[];
  /** The game the tables are of (older launchers' Rust sends none: IE2). */
  game?: "ie2" | "ie1";
}

export type {
  AccountConsents,
  AccountProfile,
  AccountSanction,
  AccountStatus,
  AppealStatus,
  CloudGroup,
  CloudOverview,
  CloudSaveView,
  ClubNameValidation,
  ClubRole,
  ClubTagValidation,
  ConflictChoice,
  ConsentRecord,
  DeviceInfo,
  EloDeltaTone,
  LegalDocKind,
  LegalVersions,
  MatchOutcome,
  OnlineCharacter,
  OnlineClub,
  OnlineClubLeaveResult,
  OnlineClubMember,
  OnlineClubMembership,
  OnlineCoopMilestone,
  OnlineFriend,
  OnlineFriendAcceptResult,
  OnlineFriendRequest,
  OnlineFriendRequestReceipt,
  OnlineFriends,
  OnlineLeaderboard,
  OnlineLeaderboardEntry,
  OnlineLiveMatch,
  OnlineLiveMatchPlayer,
  OnlineLiveMatches,
  OnlineMatchHistoryEntry,
  OnlineMyMatches,
  OnlineQueueState,
  OnlineRating,
  OnlineReportReceipt,
  OnlineServerStatus,
  OnlineTicketResult,
  OnlinePlayState,
  OnlineSaveSynced,
  OnlineSaveProgress,
  OnlineTradeItem,
  OnlineTradeReceipt,
  PendingLegalDoc,
  ReportCategory,
  SanctionAppealResult,
  SanctionKind,
  SyncConflict,
  TradeOfferSummary,
} from "../lib/cloud";

/** An Inazuma Eleven 3 player's unitstat.dat record (Rust editor_3ds.rs `Stats`): FP, TP, Kick, Body,
 *  Control, Guard, Speed, Stamina, Guts as [level 1, level 99]; the nine growth curves (read only);
 *  the four special techniques (id 0: none) with the level each is learnt at (100: not by level). */
export interface Stats3ds {
  values: [number, number][];
  curves: number[];
  techniques: { id: number; level: number }[];
}

/** An Inazuma Eleven 3 player (unitbase.dat): id the record, uid its unitno.dat id, curve its lvup_exp.dat curve (0: none). */
export interface Player3ds {
  id: number; uid: number; name: string; short: string; curve: number;
  position: "" | "GK" | "DF" | "MF" | "FW"; element: Element; female: boolean;
  /** Absent: the cartridge has no unitstat.dat. */
  stats?: Stats3ds;
}

export type TechniqueKind3ds = "dribble" | "block" | "shoot" | "catch" | "skill";

/** An Inazuma Eleven 3 special technique (command.dat, named from command.STR). */
export interface Technique3ds {
  id: number; name: string; kind: TechniqueKind3ds; element: Element; tp: number; power: number;
  /** 0: played alone; 1 or 2: the partners it needs (read only). */
  partners: number;
}

/** An Inazuma Eleven 3 team (team.pkb): 36 places of [player uid (0: empty), shirt number]. */
export interface Team3ds {
  id: number; number: number; name: string; formation: number; kit: number; captain: number;
  places: [number, number][];
}

export interface Editor3dsData {
  game: "ie3";
  /** The cartridge language the players' names are in. */
  lang: string;
  /** The languages with their own players' names, in the cartridge's order. */
  langs: string[];
  /** The players as the editor mod makes them. */
  players: Player3ds[];
  /** The game's records of the players the mod changes (names in `lang`). */
  game_players: Player3ds[];
  /** Every player the mod changes, in any language. */
  changed_ids: number[];
  techniques: Technique3ds[];
  /** The game's records of the techniques the mod changes. */
  game_techniques: Technique3ds[];
  changed_techniques: number[];
  teams: Team3ds[];
  game_teams: Team3ds[];
  changed_teams: number[];
  /** The language the techniques' and teams' names are in. */
  text_lang: string;
  items: { id: number; name: string }[];
  /** Experience needed for levels 2 to 99, and how many players use the curve. */
  curves: { id: number; xp: number[]; players: number }[];
  /** The archive paths read (`<lang>/<tree>/data_iz/logic/...`). */
  sources: string[];
  /** The players can be changed. */
  editable: boolean;
  /** Their stats and special techniques can be changed too (unitstat.dat found). */
  stats: boolean;
  techniques_editable: boolean;
  teams_editable: boolean;
}
