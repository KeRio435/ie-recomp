// Account, Cloud Saves, and IE1 Online bridge to the Rust backend (account.rs, cloud.rs).
// Offline by default: when IE_SERVER_URL is unset, accountStatus() returns configured: false
// with zero network requests and the UI renders nothing.
import { invoke } from "@tauri-apps/api/core";
import type { TFunction } from "i18next";
import * as mock from "../data/mock";
import type { Game, SaveMarks } from "../data/types";
import { inTauri } from "./backend";
import { errorText } from "./errors";
import { versionText } from "./format";
import * as preview from "./onlinePreview";

export const CLOUD_CHANGED = "ie-cloud-changed";
export const SAVES_CHANGED = "ie-saves-changed";
/** The game was started from somewhere else than the Play button (online play). */
export const GAME_STARTED = "ie-game-started";

export function notifyCloudChanged() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(CLOUD_CHANGED));
}

export function notifySavesChanged() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(SAVES_CHANGED));
}

export type SignInProvider = "password" | "discord" | "google";
export type CloudGroup = "ie2-eu" | "ie1-eu" | "ie3-eu";
export type ConflictChoice = "keep_local" | "keep_remote" | "keep_both";
export type LegalDocKind = "terms" | "privacy";
export type SanctionKind = "warn" | "mute" | "trade_ban" | "suspend" | "ban";
export type AppealStatus = "none" | "pending" | "upheld" | "overturned";
export type ReportCategory =
  | "abuse"
  | "chat"
  | "username"
  | "harassment"
  | "profanity"
  | "cheating"
  | "impersonation"
  | "other";

export interface LegalVersions {
  terms: string;
  privacy: string;
}

export interface ServerPolicy {
  paused: boolean;
  minLauncherVersion: string;
  version: string;
  onlineEnabled: boolean;
  legalVersions?: LegalVersions | null;
}

export interface ConsentRecord {
  id: string;
  docKind: LegalDocKind | string;
  docVersion: string;
  acceptedAt: string;
  ipTruncated: string;
  alreadyRecorded?: boolean;
}

export interface AccountConsents {
  currentVersions: LegalVersions;
  consents: ConsentRecord[];
  /** What is left to accept or see, with what changed; absent from a server that does not say it. */
  pending?: LegalNotice[] | null;
}

/** New terms to accept before going online, or a new privacy page to see. */
export interface LegalNotice {
  docKind: LegalDocKind;
  docVersion: string;
  /** The version accepted or seen before; null: none yet. */
  previousVersion: string | null;
  /** What changed (or the main points the first time), in the launcher's language. */
  summary: string[];
}

export interface PendingLegalDoc {
  kind: LegalDocKind;
  requiredVersion: string;
  acceptedVersion: string | null;
}

export interface AccountSanction {
  id: string;
  kind: SanctionKind | string;
  scope: string;
  reasonCode: string;
  reasonText: string;
  issuedAt: string;
  expiresAt: string | null;
  revokedAt: string | null;
  active: boolean;
  appealStatus: AppealStatus | string;
  appealText: string | null;
  appealedAt: string | null;
  decidedAt: string | null;
  decidedNote: string | null;
}

export interface SanctionAppealResult {
  id: string;
  appealStatus: AppealStatus | string;
  appealText: string;
  appealedAt: string;
}

export interface OnlineReportReceipt {
  id: string;
  targetAccountId: string;
  category: ReportCategory | string;
  status: string;
  createdAt: string;
}

export interface AccountProfile {
  id: string;
  email: string | null;
  emailVerified: boolean;
  signInMethods: string[];
  totpEnabled: boolean;
  recoveryCodesRemaining: number | null;
  ageDeclared: boolean;
  locale: string;
  createdAt: string;
  deletionScheduledFor: string | null;
  deviceId: string;
}

export interface DeviceInfo {
  id: string;
  name: string;
  platform: string;
  createdAt: string;
  lastSeenAt: string;
  current: boolean;
}

export interface AccountStatus {
  configured: boolean;
  signedIn: boolean;
  profile: AccountProfile | null;
  policy: ServerPolicy | null;
  offline: boolean;
  serverUrl?: string | null;
}

export interface DeletionScheduled {
  deletionScheduledFor: string;
}

export interface CloudUsage {
  bytes: number;
  quotaBytes: number;
}

export interface PlayingSession {
  deviceId: string;
  deviceName: string;
  until: string;
}

export interface ConflictSummary {
  code: string;
  player: string;
  team: string;
  chapter: number;
  finished: boolean;
  level: number;
  members: number;
  playFrames: number;
}

export interface SyncConflict {
  saveId: string;
  localId: string;
  group: string;
  localSha256: string;
  remoteSha256: string;
  localModified: number;
  remoteModified: string;
  remoteVersion: string;
  remoteSeq: number;
  localMarks: SaveMarks;
  remoteMarks: SaveMarks;
  localSummary: ConflictSummary | null;
  remoteSummary: ConflictSummary | null;
}

export interface CloudSaveView {
  id: string;
  group: string;
  label: string;
  localId: string | null;
  status: "synced" | "local_ahead" | "remote_ahead" | "conflict" | "remote_only";
  modified: boolean;
  imported: boolean;
  headVersionId: string | null;
  headSeq: number;
  headCreatedAt: string | null;
  summary: ConflictSummary | null;
  playingSession: PlayingSession | null;
  conflict: SyncConflict | null;
}

export interface CloudOverview {
  configured: boolean;
  signedIn: boolean;
  group: string | null;
  paused: boolean;
  maxSaves: number;
  usage: CloudUsage;
  saves: CloudSaveView[];
  conflicts: SyncConflict[];
}

export interface PushResult {
  status: "uploaded" | "up_to_date" | "conflict";
  saveId: string;
  localId: string;
  versionId: string | null;
  conflict: SyncConflict | null;
}

export interface PullResult {
  status: "downloaded" | "up_to_date" | "conflict";
  saveId: string;
  localId: string;
  versionId: string | null;
  backupId: string | null;
  conflict: SyncConflict | null;
}

export interface ResolveResult {
  strategy: ConflictChoice;
  saveId: string;
  localId: string;
  keptCopyId: string | null;
  backupId: string | null;
  versionId: string | null;
}

export interface SyncAllResult {
  pushed: number;
  pulled: number;
  upToDate: number;
  conflicts: SyncConflict[];
  overview: CloudOverview;
}

/** What one game open online offers (`game_details` of the server status). */
export interface OnlineGameDetails {
  game: string;
  cartridges: string[];
  looks: number[];
  /** Live PvP matches (ranked, challenges, spectating). */
  pvp: boolean;
  /** Made-to-measure avatars. */
  avatar: boolean;
  minProtocolVersion: number;
}

export interface OnlineServerStatus {
  enabled: boolean;
  protocolVersion: number;
  games: string[];
  cartridges: string[];
  /** Per game; empty from older servers (IE1 only, with PvP and avatars). */
  gameDetails?: OnlineGameDetails[];
  onlinePlayers: number;
  maxPlayers: number;
  queueLen: number;
  reservedSlots: number;
}

export interface OnlineSaveInfo {
  version: number;
  sha256: string;
  summary: Record<string, unknown>;
  savedAt: string;
}

export interface OnlineCharacter {
  id: string;
  game: string;
  cartridge: string;
  name: string;
  teamName: string;
  mapId: number;
  createdAt: string | null;
  save: OnlineSaveInfo | null;
  /** The look other players see on the map: an IE1 character ID (see ONLINE_LOOKS). */
  look: number;
  /** The looks the server allows. */
  looks: number[];
  /** The made-to-measure character drawn instead of the look (null: none). */
  avatar?: OnlineAvatar | null;
}

/** A made-to-measure online character (server `ie_protocol::Ie1Avatar`, engine
 *  `docs/online/IE1-AVATAR.md`): the keys the game uses for its field sprites, and colours as DS
 *  BGR555 (`r | g << 5 | b << 10`, 0..31 each) replacing the hair, skin and outfit colours. */
export interface OnlineAvatar {
  head: number;
  head_palette: number;
  body_type: number;
  outfit: number;
  body_palette: number;
  hair?: number;
  skin?: number;
  kit1?: number;
  kit2?: number;
}

/** What the avatar editor can choose from, read from the player's own cartridge (no game art in
 *  the launcher). The sheets are pictures of 32x32 cells, `columns` per row, in list order. */
export interface AvatarCatalog {
  cartridge: string;
  heads: { head: number; palettes: number[]; name: string }[];
  outfits: { outfit: number; body_types: number[]; palette: number; variants: number[] }[];
  looks: { look: number; avatar: OnlineAvatar }[];
  heads_sheet: string;
  outfits_sheet: string;
  columns: number;
}

/** An avatar drawn from the cartridge: 8 standing facings (north, then clockwise), the walk
 *  facing the screen, and the colours it shows now (BGR555). */
export interface AvatarPreview {
  standing: string[];
  walking: string[];
  walking_lengths: number[];
  colours: { hair: number | null; skin: number | null; kit1: number | null; kit2: number | null };
}

/** BGR555 (DS) to `#rrggbb`. */
export function bgr555ToHex(c: number): string {
  const ch = (v: number) => (((v & 31) << 3) | ((v & 31) >> 2)).toString(16).padStart(2, "0");
  return `#${ch(c)}${ch(c >> 5)}${ch(c >> 10)}`;
}

/** `#rrggbb` to BGR555 (DS). */
export function hexToBgr555(hex: string): number {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return 0;
  const [r, g, b] = [m[1], m[2], m[3]].map((x) => parseInt(x, 16) >> 3);
  return r | (g << 5) | (b << 10);
}

/** The server's ranges (`ie_protocol::Ie1Avatar::validate`). */
export function avatarInRange(a: OnlineAvatar): boolean {
  const colour = (c?: number) => c === undefined || (Number.isInteger(c) && c >= 0 && c <= 0x7fff);
  const within = (v: number, lo: number, hi: number) => Number.isInteger(v) && v >= lo && v <= hi;
  return within(a.head, 1, 4095) && within(a.head_palette, 1, 9999) && within(a.body_type, 0, 1) &&
    within(a.outfit, 1, 1023) && within(a.body_palette, 0, 9999) &&
    colour(a.hair) && colour(a.skin) && colour(a.kit1) && colour(a.kit2);
}

/** The looks an online character can take (server `ie_protocol::IE1_LOOKS`): IE1 character IDs
 *  whose field sprite the game draws from each player's own cartridge. Names only in the launcher
 *  (`online.looks.<id>`). Mark (1) is the default. */
export const ONLINE_LOOKS = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 30] as const;
export const DEFAULT_LOOK = 1;

export interface OnlineQueueState {
  status: "ready" | "queued" | "not_queued";
  position: number | null;
  queueLen: number | null;
  onlinePlayers: number;
  maxPlayers: number;
  estimatedWaitSecs: number | null;
}

/** What « Play online » did (`online_play`): the game started, or the server is full. */
export interface OnlinePlayState {
  status: "started" | "queued";
  position: number | null;
  queueLen: number | null;
  onlinePlayers: number | null;
  maxPlayers: number | null;
  estimatedWaitSecs: number | null;
}

/** Sent after an online session (`online-save-synced`): was the online save sent back. */
export interface OnlineSaveSynced {
  ok: boolean;
  unchanged: boolean;
  version: number | null;
  error: string | null;
  /** The server asked to wait (`429`): the launcher tries again after this many seconds. */
  retryInSecs?: number | null;
}

/** The online save of the current (or last) online session (`online-save-progress`). */
export interface OnlineSaveProgress {
  running: boolean;
  state: "idle" | "pending" | "uploading" | "uploaded" | "error";
  version: number | null;
  /** When the save was last sent during the session (Unix ms). */
  lastUploadMs: number | null;
  uploads: number;
  error: string | null;
  /** Sending stopped for the session (the server's copy changed, or the save was refused). */
  stopped: boolean;
  nextTryMs: number | null;
}

export interface OnlineTicketResult {
  status: "admitted" | "queued";
  ticket: string | null;
  expiresIn: number | null;
  protocolVersion: number | null;
  wsPath: string | null;
  position: number | null;
  queueLen: number | null;
  onlinePlayers: number | null;
  maxPlayers: number | null;
  estimatedWaitSecs: number | null;
}

export interface OnlineLiveMatchPlayer {
  characterId: string;
  name: string;
  cartridge: string;
}

export interface OnlineLiveMatch {
  matchId: string;
  mode: string;
  rated: boolean;
  phase: string;
  home: OnlineLiveMatchPlayer;
  away: OnlineLiveMatchPlayer;
  scoreHome: number;
  scoreAway: number;
  tick: number;
  spectatorCount: number;
  maxSpectators: number;
  spectatable: boolean;
  startedAtMs: number;
}

export interface OnlineLiveMatches {
  activeCount: number;
  totalSpectators: number;
  matches: OnlineLiveMatch[];
}

export interface OnlineLeaderboardEntry {
  rank: number;
  characterId: string;
  name: string;
  cartridge: string;
  elo: number;
  wins: number;
  losses: number;
  draws: number;
  updatedAt: string;
}

export interface OnlineLeaderboard {
  season: number;
  entries: OnlineLeaderboardEntry[];
}

export interface OnlineRating {
  season: number;
  elo: number;
  wins: number;
  losses: number;
  draws: number;
}

export interface OnlineMatchHistoryEntry {
  id: string;
  mode: string;
  status: string;
  opponentCharacterId: string;
  opponentName: string;
  opponentCartridge: string;
  myScore: number | null;
  opponentScore: number | null;
  eloDelta: number;
  createdAt: string;
  finishedAt: string | null;
}

export interface OnlineMyMatches {
  rating: OnlineRating;
  matches: OnlineMatchHistoryEntry[];
}

export type MatchOutcome = "win" | "loss" | "draw" | "pending";
export type EloDeltaTone = "ok" | "err" | "";

/** Formats a signed Elo delta for display ("+16", "-16", or "0"). */
export function formatEloDelta(delta: number): string {
  if (!Number.isFinite(delta)) return "0";
  const rounded = Math.trunc(delta);
  if (rounded === 0) return "0";
  return rounded > 0 ? `+${rounded}` : `${rounded}`;
}

/** Maps a signed Elo delta to a cloud-pill visual tone ("ok" positive, "err" negative, "" neutral). */
export function eloDeltaTone(delta: number): EloDeltaTone {
  if (!Number.isFinite(delta) || Math.trunc(delta) === 0) return "";
  return delta > 0 ? "ok" : "err";
}

/** Formats a football match score pair ("2 – 1") or "—" when scores are not yet recorded. */
export function formatMatchScore(
  leftScore: number | null | undefined,
  rightScore: number | null | undefined,
): string {
  if (
    typeof leftScore !== "number"
    || typeof rightScore !== "number"
    || !Number.isFinite(leftScore)
    || !Number.isFinite(rightScore)
  ) {
    return "—";
  }
  return `${Math.trunc(leftScore)} – ${Math.trunc(rightScore)}`;
}

/** Classifies a personal PvP match history entry as win, loss, draw, or pending. */
export function matchOutcome(
  entry: Pick<OnlineMatchHistoryEntry, "status" | "myScore" | "opponentScore">,
): MatchOutcome {
  if (
    entry.status !== "completed"
    || typeof entry.myScore !== "number"
    || typeof entry.opponentScore !== "number"
    || !Number.isFinite(entry.myScore)
    || !Number.isFinite(entry.opponentScore)
  ) {
    return "pending";
  }
  if (entry.myScore > entry.opponentScore) return "win";
  if (entry.myScore < entry.opponentScore) return "loss";
  return "draw";
}

/** Maps a match status string to a cloud-pill tone ("ok" active, "warn" disputed, "err" cancelled, "" completed). */
export function matchStatusTone(status: string): "ok" | "warn" | "err" | "" {
  if (status === "active") return "ok";
  if (status === "disputed") return "warn";
  if (status === "cancelled") return "err";
  return "";
}

export interface OnlineFriend {
  id: string;
  characterId: string;
  name: string;
  cartridge: string;
  online: boolean;
  mapId: number | null;
  channelId: number | null;
  since: string;
}

export interface OnlineFriendRequest {
  id: string;
  characterId: string;
  name: string;
  cartridge: string;
  createdAt: string;
}

export interface OnlineFriends {
  friends: OnlineFriend[];
  incomingRequests: OnlineFriendRequest[];
  outgoingRequests: OnlineFriendRequest[];
}

export interface OnlineFriendRequestReceipt {
  id: string;
  status: string;
  targetCharacterId: string;
  targetName: string;
}

export interface OnlineFriendAcceptResult {
  id: string;
  status: string;
  friendCharacterId: string;
}

export type ClubRole = "leader" | "officer" | "member";

export interface OnlineClubMember {
  characterId: string;
  name: string;
  cartridge: string;
  role: ClubRole | string;
  online: boolean;
  joinedAt: string | null;
}

export interface OnlineClub {
  id: string;
  name: string;
  tag: string;
  leaderCharacterId: string;
  myRole: ClubRole | string;
  createdAt: string | null;
  members: OnlineClubMember[];
}

export interface OnlineClubMembership {
  clubId: string;
  name: string;
  tag: string;
  role: ClubRole | string;
}

export interface OnlineClubLeaveResult {
  status: "left" | "disbanded" | string;
  clubId: string;
  newLeaderCharacterId: string | null;
}

export interface OnlineTradeItem {
  kind?: number;
  item_id?: number;
  qty?: number;
}

export interface OnlineTradeReceipt {
  id: string;
  partnerCharacterId: string;
  partnerName: string;
  partnerCartridge: string;
  given: OnlineTradeItem[] | unknown;
  received: OnlineTradeItem[] | unknown;
  completedAt: string;
}

export interface OnlineCoopMilestone {
  id: string;
  partyId: string;
  chapter: number;
  milestoneId: number;
  leaderCharacterId: string;
  participantCount: number;
  recordedAt: string;
}

export interface TradeOfferSummary {
  items: number;
  totalQty: number;
}

const ONLINE_PATH_ID_RE = /^[A-Za-z0-9_-]{1,64}$/;
const CLUB_TAG_RE = /^[A-Z0-9]{2,5}$/;
const CTRL_CHAR_RE = /[\u0000-\u001F\u007F-\u009F]/;

/** Returns true when `raw` is a safe path-segment UUID/ASCII identifier (no slashes, queries, or traversal). */
export function isValidOnlineId(raw: string): boolean {
  return ONLINE_PATH_ID_RE.test(raw.trim());
}

/** Sorts accepted friends with live online players first, then alphabetically by name. */
export function sortOnlineFriends(friends: readonly OnlineFriend[]): OnlineFriend[] {
  return [...friends].sort((a, b) => {
    if (a.online !== b.online) return a.online ? -1 : 1;
    const cmp = a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
    return cmp !== 0 ? cmp : a.characterId.localeCompare(b.characterId);
  });
}

export type ClubNameValidation =
  | { ok: true; name: string }
  | { ok: false; code: "online.errors.badClubName" };

/** Validates a player club name (3..=20 Unicode characters, no control characters). */
export function validateClubName(raw: string): ClubNameValidation {
  const name = raw.trim();
  const len = Array.from(name).length;
  if (len < 3 || len > 20 || CTRL_CHAR_RE.test(name)) {
    return { ok: false, code: "online.errors.badClubName" };
  }
  return { ok: true, name };
}

export type ClubTagValidation =
  | { ok: true; tag: string }
  | { ok: false; code: "online.errors.badClubTag" };

/** Normalizes and validates a player club tag (2..=5 uppercase ASCII letters or digits). */
export function validateClubTag(raw: string): ClubTagValidation {
  const tag = raw.trim().toUpperCase();
  if (!CLUB_TAG_RE.test(tag)) {
    return { ok: false, code: "online.errors.badClubTag" };
  }
  return { ok: true, tag };
}

/** Maps a club role (`leader`, `officer`, `member`) to a cloud-pill tone. */
export function clubRoleTone(role: string): "warn" | "ok" | "" {
  if (role === "leader") return "warn";
  if (role === "officer") return "ok";
  return "";
}

/** Summarizes a server trade offer (`given` or `received` JSON array of `{ kind, item_id, qty }`). */
export function summarizeTradeOffer(offer: unknown): TradeOfferSummary {
  if (!Array.isArray(offer) || offer.length === 0) {
    return { items: 0, totalQty: 0 };
  }
  let totalQty = 0;
  for (const entry of offer) {
    const qty = typeof entry === "object" && entry !== null ? (entry as OnlineTradeItem).qty : undefined;
    const n = typeof qty === "number" && Number.isFinite(qty) && qty >= 1 ? Math.trunc(qty) : 1;
    totalQty += n;
  }
  return { items: offer.length, totalQty };
}

/** Returns the solo cloud save group for a game version, or null when unsupported (JP DS/3DS). */
export function cloudGroupForGame(game: Game): CloudGroup | null {
  if (game.id === "YEEJ" || game.id.endsWith("J")) return null;
  if (game.platform === "3ds") {
    return (game.game ?? "") === "ie3" && game.region !== "JP" ? "ie3-eu" : null;
  }
  const fam = game.game ?? "ie2";
  if (fam === "ie2") return "ie2-eu";
  if (fam === "ie1") return "ie1-eu";
  return null;
}

/** The online games (`?game=` of the server, roadmap 5.8). */
export type OnlineGame = "ie1" | "ie2";
/** The cartridges of each online game: European IE1 (regions mixed), French IE2 (Feu and Glace,
 *  one world). */
export const ONLINE_GAME_CARTRIDGES: Record<OnlineGame, readonly string[]> = {
  ie1: ["YEEF", "YEEP", "YEEI", "YEES"],
  ie2: ["BEEF", "BEBF"],
};

/** The online game of a cartridge code; null when it does not play online. */
export function onlineGameOf(code: string | null | undefined): OnlineGame | null {
  const c = (code ?? "").toUpperCase();
  if (ONLINE_GAME_CARTRIDGES.ie1.includes(c)) return "ie1";
  if (ONLINE_GAME_CARTRIDGES.ie2.includes(c)) return "ie2";
  return null;
}

/** The online games the server opens (IE1 only for servers that do not say). */
export function onlineGamesOf(status: OnlineServerStatus | null | undefined): OnlineGame[] {
  const listed = (status?.games ?? []).filter((g): g is OnlineGame => g === "ie1" || g === "ie2");
  return listed.length ? listed : ["ie1"];
}

/** What `game` offers online; an older server's IE1 has PvP and avatars, other games neither. */
export function onlineGameDetails(status: OnlineServerStatus | null | undefined, game: OnlineGame): OnlineGameDetails {
  const found = status?.gameDetails?.find((d) => d.game === game);
  if (found) return found;
  return game === "ie1"
    ? { game, cartridges: [...ONLINE_GAME_CARTRIDGES.ie1], looks: [...ONLINE_LOOKS], pvp: true, avatar: true, minProtocolVersion: 1 }
    : { game, cartridges: [...ONLINE_GAME_CARTRIDGES.ie2], looks: [DEFAULT_LOOK], pvp: false, avatar: false, minProtocolVersion: 2 };
}

/** True when the launched cartridge is the other IE2 edition than the character's (Feu ↔ Glace):
 *  one game and one world, so the launcher only warns (never blocks). */
export function isOtherIe2Edition(gameId: string, characterCartridge: string): boolean {
  return onlineGameOf(gameId) === "ie2" && onlineGameOf(characterCartridge) === "ie2"
    && gameId.toUpperCase() !== characterCartridge.toUpperCase();
}

/** Chooses the online game of the Multiplayer side: the account calls that follow are about
 *  this game's character. */
export async function onlineSetGame(game: OnlineGame): Promise<void> {
  if (!inTauri) {
    preview.setPreviewGame(game);
    return;
  }
  await invoke("online_set_game", { game });
}

/** Returns true if the game is a European IE1 cartridge supported by IE1 Online multiplayer. */
export function isOnlineIe1Game(game: Game): boolean {
  return (
    game.game === "ie1"
    && (game.id === "YEEF" || game.id === "YEEP" || game.id === "YEEI" || game.id === "YEES")
  );
}

export const SERVER_LANGS = ["en", "fr", "it", "ja", "es", "de"] as const;
export type ServerLang = (typeof SERVER_LANGS)[number];

const APPEAL_TEXT_MAX_CHARS = 2000;
const APPEAL_BAD_CTRL_RE = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F-\u009F]/;

/** Normalizes any BCP-47/POSIX language tag into one of the 6 server languages, defaulting to "en". */
export function normalizeServerLang(raw?: string | null): ServerLang {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return "en";
  const primary = trimmed.split(/[-_]/)[0]?.toLowerCase() ?? "";
  return (SERVER_LANGS as readonly string[]).includes(primary) ? (primary as ServerLang) : "en";
}

/** Builds a validated server URL for a public legal document (`terms` or `privacy`) in the requested UI language. */
export function legalDocUrl(
  serverUrl: string | null | undefined,
  docKind: LegalDocKind,
  lang?: string | null,
): string | null {
  if (docKind !== "terms" && docKind !== "privacy") return null;
  let trimmed = (serverUrl ?? "").trim();
  while (trimmed.endsWith("/")) trimmed = trimmed.slice(0, -1);
  if (!trimmed || /[\s?#]/.test(trimmed)) return null;
  const isHttps = trimmed.startsWith("https://");
  const isLoopbackHttp = /^http:\/\/(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?(?:\/|$)/i.test(trimmed);
  if (!isHttps && !isLoopbackHttp) return null;
  return `${trimmed}/${docKind}?lang=${normalizeServerLang(lang)}`;
}

/** Computes legal documents (`terms` and/or `privacy`) whose current server version has not yet been explicitly accepted. */
export function pendingLegalConsents(
  consents: AccountConsents | null | undefined,
  policyVersions?: LegalVersions | null,
): PendingLegalDoc[] {
  if (!consents) return [];
  const pending: PendingLegalDoc[] = [];
  for (const kind of ["terms", "privacy"] as const) {
    const requiredVersion = (consents.currentVersions?.[kind] || policyVersions?.[kind] || "").trim();
    if (!requiredVersion) continue;
    const matching = consents.consents.filter((c) => c.docKind === kind);
    if (matching.some((c) => c.docVersion.trim() === requiredVersion)) continue;
    pending.push({
      kind,
      requiredVersion,
      acceptedVersion: matching[0]?.docVersion.trim() || null,
    });
  }
  return pending;
}

/** The notices to show: the server's own, or, from a server without them, the documents by name. */
export function legalNotices(consents: AccountConsents | null | undefined, policyVersions?: LegalVersions | null): LegalNotice[] {
  if (consents?.pending) return consents.pending.filter((n) => n.docKind === "terms" || n.docKind === "privacy");
  return pendingLegalConsents(consents, policyVersions)
    .map((d) => ({ docKind: d.kind, docVersion: d.requiredVersion, previousVersion: d.acceptedVersion, summary: [] }));
}

/** Whether the server refused to open the game because the current terms are not accepted. */
export function isTermsNotAccepted(e: unknown): boolean {
  return String(e instanceof Error ? e.message : e ?? "").includes("online.errors.termsNotAccepted");
}

/** Maps a server sanction record to its display lifecycle state (`active`, `expired`, or `revoked`). */
export function sanctionLifecycleState(
  sanction: Pick<AccountSanction, "active" | "revokedAt">,
): "active" | "expired" | "revoked" {
  if (sanction.revokedAt) return "revoked";
  return sanction.active ? "active" : "expired";
}

/** Sanction reason codes the launcher explains in the player's language (server `reason_code`). */
export const KNOWN_SANCTION_REASONS = ["chat_filter_repeated"] as const;

/**
 * The translated reason of a sanction: the i18n key and its values, or null to show the server's
 * own `reasonText`. `chat_filter_repeated` is the server's automatic chat mute (5 messages refused
 * by the filter in 10 minutes: 15 min, then 1 h, then 24 h); its length is `expiresAt - issuedAt`.
 */
export function sanctionReason(
  sanction: Pick<AccountSanction, "reasonCode" | "issuedAt" | "expiresAt">,
): { key: string; values: Record<string, number> } | null {
  if (!(KNOWN_SANCTION_REASONS as readonly string[]).includes(sanction.reasonCode)) return null;
  const issued = Date.parse(sanction.issuedAt);
  const expires = sanction.expiresAt ? Date.parse(sanction.expiresAt) : NaN;
  const minutes = Number.isFinite(issued) && Number.isFinite(expires) ? Math.round((expires - issued) / 60000) : NaN;
  if (!(minutes > 0)) return { key: `account.sanctions.reasons.${sanction.reasonCode}_open`, values: {} };
  return { key: `account.sanctions.reasons.${sanction.reasonCode}`, values: { minutes } };
}

/**
 * Time left on an active sanction that ends, as whole hours and minutes (rounded up to the
 * minute); null when it is not active, has no end, or has already ended.
 */
export function sanctionRemaining(
  sanction: Pick<AccountSanction, "active" | "revokedAt" | "expiresAt">,
  nowMs: number,
): { hours: number; minutes: number } | null {
  if (!sanction.active || sanction.revokedAt || !sanction.expiresAt) return null;
  const end = Date.parse(sanction.expiresAt);
  if (!Number.isFinite(end) || end <= nowMs) return null;
  const total = Math.ceil((end - nowMs) / 60000);
  return { hours: Math.floor(total / 60), minutes: total % 60 };
}

/** Returns true when a sanction is eligible for a DSA Art. 17 human-reviewed appeal (not lifted and not yet appealed). */
export function canAppealSanction(
  sanction: Pick<AccountSanction, "revokedAt" | "appealStatus">,
): boolean {
  return !sanction.revokedAt && (!sanction.appealStatus || sanction.appealStatus === "none");
}

export type AppealValidation =
  | { ok: true; text: string }
  | { ok: false; code: "account.badAppealText" };

/** Validates an appeal message against the server's 1..=2000 Unicode character and control-char bounds. */
export function validateAppealText(raw: string): AppealValidation {
  const text = raw.trim();
  const len = Array.from(text).length;
  if (len === 0 || len > APPEAL_TEXT_MAX_CHARS || APPEAL_BAD_CTRL_RE.test(text)) {
    return { ok: false, code: "account.badAppealText" };
  }
  return { ok: true, text };
}

/** Returns a new sanctions array with the submitted appeal applied to the matching sanction. */
export function applyAppealToSanctions(
  sanctions: AccountSanction[],
  result: SanctionAppealResult,
): AccountSanction[] {
  return sanctions.map((s) =>
    s.id === result.id
      ? {
          ...s,
          appealStatus: result.appealStatus,
          appealText: result.appealText,
          appealedAt: result.appealedAt,
        }
      : s,
  );
}

/** Translates structured errors returned by account.rs / cloud.rs, falling back to launcher errors.ts. */
export function cloudErrorText(e: unknown, t: TFunction): string {
  const raw = (e instanceof Error ? e.message : String(e ?? "")).replace(/^Error: /, "");
  if (raw.startsWith("{")) {
    try {
      const parsed = JSON.parse(raw) as { code?: string; params?: Record<string, string>; message?: string };
      // The server refused the session for good: every account view (badge, cloud bar, account
      // page, Settings) reads the status again, so none of them keeps showing « signed in ».
      if (parsed.code === "account.errors.sessionExpired") setTimeout(notifyCloudChanged, 0);
      if (
        parsed.code
        && (parsed.code.startsWith("account.errors.")
          || parsed.code.startsWith("cloud.errors.")
          || parsed.code.startsWith("online.errors."))
      ) {
        const params = { ...(parsed.params ?? {}) };
        // Cartridges are named by region and language, never by their raw code (YEEF).
        for (const k of ["character", "current"]) {
          if (/^[A-Z0-9]{4}$/.test(params[k] ?? "")) params[k] = versionText(t, params[k]).region || params[k];
        }
        const text = t(parsed.code, { ...params, defaultValue: "" });
        if (text && text !== parsed.code) return text;
        if (parsed.message) return parsed.message;
      }
    } catch { /* fall through */ }
  }
  return errorText(e, t);
}

const unconfiguredStatus: AccountStatus = {
  configured: false,
  signedIn: false,
  profile: null,
  policy: null,
  offline: false,
};

const unconfiguredOverview = (group: string | null): CloudOverview => ({
  configured: false,
  signedIn: false,
  group,
  paused: false,
  maxSaves: 3,
  usage: { bytes: 0, quotaBytes: 25_000_000 },
  saves: [],
  conflicts: [],
});

export async function accountStatus(): Promise<AccountStatus> {
  if (!inTauri) return preview.previewOnline !== null ? preview.previewStatus() : unconfiguredStatus;
  return invoke<AccountStatus>("account_status");
}

export async function accountSignIn(provider: SignInProvider): Promise<AccountProfile> {
  if (!inTauri) throw new Error("Sign-in is only available in the desktop launcher");
  const profile = await invoke<AccountProfile>("account_sign_in", { provider });
  notifyCloudChanged();
  return profile;
}

export async function accountLogout(): Promise<void> {
  if (!inTauri) return;
  await invoke("account_logout");
  notifyCloudChanged();
}

export async function accountSetAge(birthYear: number): Promise<void> {
  if (!inTauri) return;
  await invoke("account_set_age", { birthYear });
  notifyCloudChanged();
}

export async function accountConsents(): Promise<AccountConsents> {
  if (!inTauri) return mock.mockAccountConsents();
  return invoke<AccountConsents>("account_consents");
}

export async function accountAcceptConsent(docKind: LegalDocKind, docVersion: string): Promise<ConsentRecord> {
  if (!inTauri) {
    const rec = mock.mockAcceptConsent(docKind, docVersion);
    notifyCloudChanged();
    return rec;
  }
  const rec = await invoke<ConsentRecord>("account_accept_consent", { docKind, docVersion });
  notifyCloudChanged();
  return rec;
}

export async function accountSanctions(): Promise<AccountSanction[]> {
  if (!inTauri) return mock.mockAccountSanctions();
  return invoke<AccountSanction[]>("account_sanctions");
}

export async function accountAppealSanction(sanctionId: string, reason: string): Promise<SanctionAppealResult> {
  const checked = validateAppealText(reason);
  if (!checked.ok) {
    throw new Error(JSON.stringify({
      code: checked.code,
      params: {},
      message: "Write an explanation of 1 to 2,000 characters to submit an appeal",
    }));
  }
  if (!inTauri) {
    const res = mock.mockAppealSanction(sanctionId, checked.text);
    notifyCloudChanged();
    return res;
  }
  const res = await invoke<SanctionAppealResult>("account_appeal_sanction", {
    sanctionId,
    reason: checked.text,
  });
  notifyCloudChanged();
  return res;
}

export async function accountOpenLegal(
  docKind: LegalDocKind,
  lang?: string | null,
  serverUrl?: string | null,
): Promise<void> {
  const normLang = lang ? normalizeServerLang(lang) : null;
  if (!inTauri) {
    const url = legalDocUrl(serverUrl, docKind, normLang ?? "en");
    if (url && typeof window !== "undefined") window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  await invoke("account_open_legal", { docKind, lang: normLang });
}

export async function accountDevices(): Promise<DeviceInfo[]> {
  if (!inTauri) return [];
  return invoke<DeviceInfo[]>("account_devices");
}

export async function accountRemoveDevice(deviceId: string): Promise<void> {
  if (!inTauri) return;
  await invoke("account_remove_device", { deviceId });
  notifyCloudChanged();
}

export async function accountDelete(password?: string, totp?: string): Promise<DeletionScheduled> {
  if (!inTauri) throw new Error("Account deletion is only available in the desktop launcher");
  const res = await invoke<DeletionScheduled>("account_delete", {
    password: password?.trim() ? password : null,
    totp: totp?.trim() ? totp.trim() : null,
  });
  notifyCloudChanged();
  return res;
}

export interface TotpSetup {
  secret: string;
  otpauthUri: string;
  qrSvg: string;
}

export async function accountTotpSetup(password?: string): Promise<TotpSetup> {
  if (!inTauri) throw new Error("Two-factor setup is only available in the desktop launcher");
  return invoke<TotpSetup>("account_totp_setup", { password: password?.trim() ? password : null });
}

export async function accountTotpEnable(code: string): Promise<string[]> {
  if (!inTauri) throw new Error("Two-factor setup is only available in the desktop launcher");
  const codes = await invoke<string[]>("account_totp_enable", { code: code.trim() });
  notifyCloudChanged();
  return codes;
}

export async function accountCancelDeletion(): Promise<void> {
  if (!inTauri) return;
  await invoke("account_cancel_deletion");
  notifyCloudChanged();
}

export async function cloudOverview(group?: CloudGroup | null): Promise<CloudOverview> {
  if (!inTauri) return unconfiguredOverview(group ?? null);
  return invoke<CloudOverview>("cloud_overview", { group: group ?? null });
}

export async function cloudPush(localId: string, group?: CloudGroup | null): Promise<PushResult> {
  if (!inTauri) throw new Error("Cloud sync is only available in the desktop launcher");
  const res = await invoke<PushResult>("cloud_push", { localId, group: group ?? null });
  notifyCloudChanged();
  return res;
}

export async function cloudPull(remoteId: string, group?: CloudGroup | null): Promise<PullResult> {
  if (!inTauri) throw new Error("Cloud sync is only available in the desktop launcher");
  const res = await invoke<PullResult>("cloud_pull", { remoteId, group: group ?? null });
  notifyCloudChanged();
  if (res.status === "downloaded") notifySavesChanged();
  return res;
}

export async function cloudResolveConflict(conflict: SyncConflict, choice: ConflictChoice): Promise<ResolveResult> {
  if (!inTauri) throw new Error("Cloud conflict resolution is only available in the desktop launcher");
  const res = await invoke<ResolveResult>("cloud_resolve_conflict", { conflict, choice });
  notifyCloudChanged();
  notifySavesChanged();
  return res;
}

export async function cloudDeleteRemote(remoteId: string): Promise<void> {
  if (!inTauri) return;
  await invoke("cloud_delete_remote", { remoteId });
  notifyCloudChanged();
}

export async function cloudSyncAll(group?: CloudGroup | null): Promise<SyncAllResult> {
  if (!inTauri) throw new Error("Cloud sync is only available in the desktop launcher");
  const res = await invoke<SyncAllResult>("cloud_sync_all", { group: group ?? null });
  notifyCloudChanged();
  if (res.pulled > 0) notifySavesChanged();
  return res;
}

export async function onlineStatus(): Promise<OnlineServerStatus> {
  if (!inTauri) {
    if (preview.previewOnline !== null) return preview.previewServer;
    throw new Error("Online status is only available in the desktop launcher");
  }
  return invoke<OnlineServerStatus>("online_status");
}

export async function onlineLiveMatches(): Promise<OnlineLiveMatches> {
  if (!inTauri) return preview.previewLive;
  return invoke<OnlineLiveMatches>("online_live_matches");
}

export async function onlineLeaderboard(season?: number | null): Promise<OnlineLeaderboard> {
  const normalized = season != null && Number.isFinite(season) ? Math.max(1, Math.trunc(season)) : null;
  if (!inTauri) return preview.previewOnline !== null ? preview.previewLeaderboard : { season: normalized ?? 1, entries: [] };
  return invoke<OnlineLeaderboard>("online_leaderboard", { season: normalized });
}

export async function onlineMyMatches(): Promise<OnlineMyMatches> {
  if (!inTauri) {
    if (preview.previewCharacter()) return preview.previewMyMatches;
    return {
      rating: { season: 1, elo: 1000, wins: 0, losses: 0, draws: 0 },
      matches: [],
    };
  }
  return invoke<OnlineMyMatches>("online_my_matches");
}

function structuredOnlineError(code: string, message: string): Error {
  return new Error(JSON.stringify({ code, params: {}, message }));
}

export async function onlineFriends(): Promise<OnlineFriends> {
  if (!inTauri) return preview.previewCharacter() ? preview.previewFriends : { friends: [], incomingRequests: [], outgoingRequests: [] };
  return invoke<OnlineFriends>("online_friends");
}

export async function onlineSendFriendRequest(target: {
  targetName?: string | null;
  targetCharacterId?: string | null;
}): Promise<OnlineFriendRequestReceipt> {
  const id = (target.targetCharacterId ?? "").trim();
  const name = (target.targetName ?? "").trim();
  if (id) {
    if (!isValidOnlineId(id)) {
      throw structuredOnlineError("online.errors.badId", "Invalid online identifier");
    }
  } else if (!name) {
    throw structuredOnlineError("online.errors.missingTarget", "Enter a player name first");
  }
  if (!inTauri) throw new Error("Online friends are only available in the desktop launcher");
  return invoke<OnlineFriendRequestReceipt>("online_send_friend_request", {
    targetName: id ? null : name,
    targetCharacterId: id || null,
  });
}

export async function onlineAcceptFriendRequest(friendshipId: string): Promise<OnlineFriendAcceptResult> {
  const id = friendshipId.trim();
  if (!isValidOnlineId(id)) {
    throw structuredOnlineError("online.errors.badId", "Invalid online identifier");
  }
  if (!inTauri) throw new Error("Online friends are only available in the desktop launcher");
  return invoke<OnlineFriendAcceptResult>("online_accept_friend_request", { friendshipId: id });
}

export async function onlineRemoveFriend(id: string): Promise<void> {
  const clean = id.trim();
  if (!isValidOnlineId(clean)) {
    throw structuredOnlineError("online.errors.badId", "Invalid online identifier");
  }
  if (!inTauri) return;
  await invoke("online_remove_friend", { id: clean });
}

export async function onlineMyClub(): Promise<OnlineClub | null> {
  if (!inTauri) return preview.previewCharacter() ? preview.previewClub : null;
  return invoke<OnlineClub | null>("online_my_club");
}

export async function onlineCreateClub(name: string, tag: string): Promise<OnlineClub> {
  const checkedName = validateClubName(name);
  if (!checkedName.ok) {
    throw structuredOnlineError(checkedName.code, "Club name must be 3 to 20 allowed characters");
  }
  const checkedTag = validateClubTag(tag);
  if (!checkedTag.ok) {
    throw structuredOnlineError(checkedTag.code, "Club tag must be 2 to 5 letters or digits");
  }
  if (!inTauri) throw new Error("Online clubs are only available in the desktop launcher");
  return invoke<OnlineClub>("online_create_club", {
    name: checkedName.name,
    tag: checkedTag.tag,
  });
}

export async function onlineJoinClub(clubId: string): Promise<OnlineClubMembership> {
  const id = clubId.trim();
  if (!isValidOnlineId(id)) {
    throw structuredOnlineError("online.errors.badId", "Invalid online identifier");
  }
  if (!inTauri) throw new Error("Online clubs are only available in the desktop launcher");
  return invoke<OnlineClubMembership>("online_join_club", { clubId: id });
}

export async function onlineLeaveClub(): Promise<OnlineClubLeaveResult> {
  if (!inTauri) throw new Error("Online clubs are only available in the desktop launcher");
  return invoke<OnlineClubLeaveResult>("online_leave_club");
}

export async function onlineMyTrades(): Promise<OnlineTradeReceipt[]> {
  if (!inTauri) return [];
  return invoke<OnlineTradeReceipt[]>("online_my_trades");
}

export async function onlineMyCoopMilestones(): Promise<OnlineCoopMilestone[]> {
  if (!inTauri) return [];
  return invoke<OnlineCoopMilestone[]>("online_my_coop_milestones");
}

export async function onlineCharacterMe(): Promise<OnlineCharacter | null> {
  if (!inTauri) return preview.previewCharacter();
  return invoke<OnlineCharacter | null>("online_character_me");
}

/** The avatar editor's choices, drawn from the player's prepared European IE1 cartridge; null
 *  without one (the editor shows a silhouette). */
export async function avatarCatalog(cartridge: string): Promise<AvatarCatalog | null> {
  if (!inTauri) return null;
  return invoke<AvatarCatalog | null>("avatar_catalog", { cartridge });
}

/** An avatar drawn from the player's cartridge; null when it cannot be drawn. */
export async function avatarPreview(cartridge: string, avatar: OnlineAvatar): Promise<AvatarPreview | null> {
  if (!inTauri) return null;
  return invoke<AvatarPreview | null>("avatar_preview", { cartridge, avatar });
}

/** Changes (null: removes) the character's avatar; other players see it from the next connection. */
export async function onlineSetAvatar(avatar: OnlineAvatar | null): Promise<OnlineAvatar | null> {
  if (avatar && !avatarInRange(avatar)) throw structuredOnlineError("online.errors.badAvatar", "This avatar cannot be chosen");
  if (!inTauri) {
    if (preview.previewOnline !== null) return avatar;
    throw new Error("Online avatars are only available in the desktop launcher");
  }
  return invoke<OnlineAvatar | null>("online_set_avatar", { avatar });
}

export async function onlineCreateCharacter(cartridge: string, name: string, teamName: string, look: number = DEFAULT_LOOK): Promise<OnlineCharacter> {
  if (!inTauri) {
    if (preview.previewOnline !== null) return preview.previewCreate(cartridge, name, teamName, look);
    throw new Error("Online character creation is only available in the desktop launcher");
  }
  return invoke<OnlineCharacter>("online_create_character", { cartridge, name, teamName, look });
}

/** Changes the character's look; other players see it from the next connection. */
export async function onlineSetLook(look: number): Promise<number> {
  if (!inTauri) {
    if (preview.previewOnline !== null) return look;
    throw new Error("Online looks are only available in the desktop launcher");
  }
  return invoke<number>("online_set_look", { look });
}

/** The player's online preferences, saved on the account (`GET/PATCH /v1/online/preferences`).
 *  The server applies `appearOffline` and `friendRequests`; the game gets the others at launch
 *  (`NTR_ONLINE_SHOW_NAMES`...). The chat filter is always strict: not a setting. */
export interface OnlinePreferences {
  appearOffline: boolean;
  friendRequests: OnlineFriendRequests;
  friendOnlineNotify: boolean;
  defaultChatChannel: OnlineChatChannel;
  showNames: boolean;
  chatBubbles: boolean;
  /** Global chat opens at 16: the choice is not offered before. */
  chatRestrictedByAge: boolean;
}
export const FRIEND_REQUEST_CHOICES = ["everyone", "friends_of_friends", "nobody"] as const;
export type OnlineFriendRequests = (typeof FRIEND_REQUEST_CHOICES)[number];
export const CHAT_CHANNEL_CHOICES = ["local", "lang", "global"] as const;
export type OnlineChatChannel = (typeof CHAT_CHANNEL_CHOICES)[number];
export type OnlinePreferencesPatch = Partial<Omit<OnlinePreferences, "chatRestrictedByAge">>;

export async function onlinePreferences(): Promise<OnlinePreferences> {
  if (!inTauri) return preview.previewPreferences();
  return invoke<OnlinePreferences>("online_preferences");
}

/** Saves some preferences; returns them all as the server kept them. */
export async function onlineSetPreferences(patch: OnlinePreferencesPatch): Promise<OnlinePreferences> {
  if (!inTauri) return preview.previewSetPreferences(patch);
  return invoke<OnlinePreferences>("online_set_preferences", { patch });
}

export async function onlineQueueJoin(): Promise<OnlineQueueState> {
  if (!inTauri) throw new Error("Online queue is only available in the desktop launcher");
  return invoke<OnlineQueueState>("online_queue_join");
}

export async function onlineQueueStatus(): Promise<OnlineQueueState> {
  if (!inTauri) throw new Error("Online queue is only available in the desktop launcher");
  return invoke<OnlineQueueState>("online_queue_status");
}

export async function onlineQueueLeave(): Promise<void> {
  if (!inTauri) return;
  await invoke("online_queue_leave");
}

export async function onlineRequestTicket(): Promise<OnlineTicketResult> {
  if (!inTauri) throw new Error("Online ticket is only available in the desktop launcher");
  return invoke<OnlineTicketResult>("online_request_ticket");
}

/** What still keeps this account from playing online, in the order to fix it (none: ready). */
export function onlinePlayBlocker(
  profile: Pick<AccountProfile, "ageDeclared" | "emailVerified"> | null | undefined,
  gameId: string,
  characterCartridge: string,
): "age" | "email" | "cartridge" | null {
  if (profile && !profile.ageDeclared) return "age";
  if (profile && !profile.emailVerified) return "email";
  if (characterCartridge.toUpperCase() !== gameId.toUpperCase() && !isOtherIe2Edition(gameId, characterCartridge)) return "cartridge";
  return null;
}

/** One step « Play online »: account checks, online save, queue place and ticket, then the game. */
export async function onlinePlay(): Promise<OnlinePlayState> {
  if (!inTauri) throw new Error("Online play is only available in the desktop launcher");
  return invoke<OnlinePlayState>("online_play");
}

/** The online save of the current (or last) online session; null before any. */
export async function onlineSaveProgress(): Promise<OnlineSaveProgress | null> {
  if (!inTauri) return null;
  return invoke<OnlineSaveProgress | null>("online_save_progress");
}

export async function onlineSubmitReport(
  category: ReportCategory,
  targetId: string,
  reason: string,
  context?: Record<string, unknown> | null,
): Promise<OnlineReportReceipt> {
  if (!inTauri) return mock.mockSubmitReport(category, targetId);
  return invoke<OnlineReportReceipt>("online_submit_report", {
    category,
    targetId,
    reason,
    context: context ?? null,
  });
}
