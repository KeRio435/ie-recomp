// Account, Cloud Saves, and IE1 Online bridge to the Rust backend (account.rs, cloud.rs).
// Offline by default: when IE_SERVER_URL is unset, accountStatus() returns configured: false
// with zero network requests and the UI renders nothing.
import { invoke } from "@tauri-apps/api/core";
import type { TFunction } from "i18next";
import type { Game, SaveMarks } from "../data/types";
import { inTauri } from "./backend";
import { errorText } from "./errors";

export const CLOUD_CHANGED = "ie-cloud-changed";
export const SAVES_CHANGED = "ie-saves-changed";

export function notifyCloudChanged() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(CLOUD_CHANGED));
}

export function notifySavesChanged() {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(SAVES_CHANGED));
}

export type SignInProvider = "password" | "discord" | "google";
export type CloudGroup = "ie2-eu" | "ie1-eu";
export type ConflictChoice = "keep_local" | "keep_remote" | "keep_both";

export interface ServerPolicy {
  paused: boolean;
  minLauncherVersion: string;
  version: string;
  onlineEnabled: boolean;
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

export interface OnlineServerStatus {
  enabled: boolean;
  protocolVersion: number;
  games: string[];
  cartridges: string[];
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
}

export interface OnlineQueueState {
  status: "ready" | "queued" | "not_queued";
  position: number | null;
  queueLen: number | null;
  onlinePlayers: number;
  maxPlayers: number;
  estimatedWaitSecs: number | null;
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

/** Returns the solo cloud save group for a game version, or null when unsupported (IE3 3DS, JP IE1). */
export function cloudGroupForGame(game: Game): CloudGroup | null {
  if (game.platform === "3ds" || game.id === "YEEJ") return null;
  const fam = game.game ?? "ie2";
  if (fam === "ie2") return "ie2-eu";
  if (fam === "ie1") return "ie1-eu";
  return null;
}

/** Returns true if the game is a European IE1 cartridge supported by IE1 Online multiplayer. */
export function isOnlineIe1Game(game: Game): boolean {
  return game.game === "ie1" && (game.id === "YEEF" || game.id === "YEEP" || game.id === "YEEI");
}

/** Translates structured errors returned by account.rs / cloud.rs, falling back to launcher errors.ts. */
export function cloudErrorText(e: unknown, t: TFunction): string {
  const raw = (e instanceof Error ? e.message : String(e ?? "")).replace(/^Error: /, "");
  if (raw.startsWith("{")) {
    try {
      const parsed = JSON.parse(raw) as { code?: string; params?: Record<string, string>; message?: string };
      if (parsed.code && (parsed.code.startsWith("account.") || parsed.code.startsWith("cloud.") || parsed.code.startsWith("online."))) {
        const text = t(parsed.code, { ...(parsed.params ?? {}), defaultValue: "" });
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
  if (!inTauri) return unconfiguredStatus;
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
  if (!inTauri) throw new Error("Online status is only available in the desktop launcher");
  return invoke<OnlineServerStatus>("online_status");
}

export async function onlineCharacterMe(): Promise<OnlineCharacter | null> {
  if (!inTauri) return null;
  return invoke<OnlineCharacter | null>("online_character_me");
}

export async function onlineCreateCharacter(cartridge: string, name: string, teamName: string): Promise<OnlineCharacter> {
  if (!inTauri) throw new Error("Online character creation is only available in the desktop launcher");
  return invoke<OnlineCharacter>("online_create_character", { cartridge, name, teamName });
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
