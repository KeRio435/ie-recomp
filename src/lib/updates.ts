// Updates as seen by the interface (roadmap 2.3.c): the status (versions), the update in
// progress and its steps. Rust side: src-tauri/src/updates.rs.
import { useCallback, useEffect, useRef, useState } from "react";
import { inTauri } from "./backend";
import { launcherSettings, newer, runUpdate, updateStatus, type LauncherSettings, type UpdateDone, type UpdateStatus, type UpdateStep } from "../data/source";

export type Target = "kit" | "launcher";
export interface Running { target: Target; step: UpdateStep | null }

const CACHE_TTL_MS = 5 * 60_000;
let onlineCache: UpdateStatus | null = null;
let onlineCachedAt = 0;
let localCache: UpdateStatus | null = null;
let onlineInflight: Promise<UpdateStatus> | null = null;
let localInflight: Promise<UpdateStatus> | null = null;
const statusListeners = new Set<(s: UpdateStatus) => void>();

/** Returns the cached online update status if still fresh in this session. */
export function peekUpdateStatus(): UpdateStatus | null {
  return onlineCache && Date.now() - onlineCachedAt < CACHE_TTL_MS ? onlineCache : null;
}

/** Clears cached update status (called after installing a kit or launcher update). */
export function clearUpdateStatusCache() {
  onlineCache = null;
  onlineCachedAt = 0;
  localCache = null;
}

/** Deduplicated, session-cached update status. `localOnly: true` reads installed versions without
 *  contacting GitHub; `force: true` bypasses the session cache (backend still uses ETag). */
export function getUpdateStatus(opts?: { force?: boolean; localOnly?: boolean }): Promise<UpdateStatus> {
  const force = opts?.force ?? false;
  const localOnly = opts?.localOnly ?? false;
  if (localOnly) {
    if (!force && onlineCache) return Promise.resolve(onlineCache);
    if (!force && localCache) return Promise.resolve(localCache);
    if (localInflight) return localInflight;
    const req = updateStatus({ localOnly: true })
      .then((s) => { localCache = s; return s; })
      .finally(() => { if (localInflight === req) localInflight = null; });
    localInflight = req;
    return req;
  }
  if (!force && onlineCache && Date.now() - onlineCachedAt < CACHE_TTL_MS) {
    return Promise.resolve(onlineCache);
  }
  if (onlineInflight) return onlineInflight;
  const req = updateStatus({ localOnly: false })
    .then((s) => {
      onlineCache = s;
      localCache = s;
      onlineCachedAt = Date.now();
      statusListeners.forEach((f) => f(s));
      return s;
    })
    .finally(() => { if (onlineInflight === req) onlineInflight = null; });
  onlineInflight = req;
  return req;
}

/** Whether this installation manages its own updates (not catalog-managed and not portable). */
export function canSelfUpdate(status: UpdateStatus | null): boolean {
  return status != null && status.managed == null && !status.portable;
}

/** The version ready to install for self-updating builds, or null for managed/portable installs. */
export function availableUpdate(status: UpdateStatus | null): string | null {
  if (!canSelfUpdate(status)) return null;
  return newer(status!.launcher) ? status!.launcher.latest ?? null
    : newer(status!.kit) ? status!.kit.latest ?? null
    : null;
}

/** Reads update status respecting `checkUpdates`: reuses online cache if fresh, otherwise stays
 *  local-only when automatic update checks are turned off. */
export function getUpdateStatusForSettings(settings: Pick<LauncherSettings, "checkUpdates"> | null | undefined): Promise<UpdateStatus> {
  return getUpdateStatus({ localOnly: settings?.checkUpdates === false });
}

export function useUpdates() {
  const [status, setStatus] = useState<UpdateStatus | null>(() => peekUpdateStatus());
  const [checking, setChecking] = useState(false);
  const [running, setRunning] = useState<Running | null>(null);
  /** The raw error (Rust JSON or text): shown with errorText (lib/errors.ts). */
  const [error, setError] = useState<string | null>(null);
  // The update in progress waits for its end (`update-done`): it is resolved from the listener.
  const waiting = useRef<((d: UpdateDone) => void) | null>(null);

  useEffect(() => {
    statusListeners.add(setStatus);
    return () => { statusListeners.delete(setStatus); };
  }, []);

  const refresh = useCallback((force = false) => {
    setChecking(true);
    return getUpdateStatus({ force }).then((s) => { setStatus(s); return s; }).finally(() => setChecking(false));
  }, []);
  // The player may turn the automatic check off (Settings › Launcher): then it only runs when
  // asked (What's new, Settings › Updates).
  const auto = useRef<boolean | null>(null);
  useEffect(() => {
    let alive = true;
    launcherSettings().catch(() => null).then((s) => {
      if (!alive) return;
      auto.current = s?.checkUpdates ?? true;
      if (auto.current) refresh(false).catch((e) => console.error("Update check failed", e));
    });
    const onChange = (e: Event) => { auto.current = (e as CustomEvent<LauncherSettings>).detail.checkUpdates; };
    window.addEventListener("launcher-settings", onChange);
    return () => { alive = false; window.removeEventListener("launcher-settings", onChange); };
  }, [refresh]);

  // Checks again on its own: every 30 minutes, and when the window comes back to the front if the
  // last check is more than 10 minutes old. One small GitHub request each time (the public API
  // allows 60 an hour); nothing while an update is running.
  const lastCheck = useRef(Date.now());
  const busy = useRef(false);
  busy.current = !!running;
  const externalUpdates = useRef(false);
  externalUpdates.current = status != null && !canSelfUpdate(status);
  useEffect(() => {
    const check = (minAge: number) => {
      if (!auto.current || externalUpdates.current || busy.current || Date.now() - lastCheck.current < minAge) return;
      lastCheck.current = Date.now();
      refresh(true).catch((e) => console.error("Update check failed", e));
    };
    const every = window.setInterval(() => check(0), 30 * 60_000);
    const onFocus = () => check(10 * 60_000);
    window.addEventListener("focus", onFocus);
    return () => { window.clearInterval(every); window.removeEventListener("focus", onFocus); };
  }, [refresh]);

  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    let offs: (() => void)[] = [];
    void import("@tauri-apps/api/event")
      .then(async ({ listen }): Promise<(() => void)[]> => {
        if (!alive) return [];
        return Promise.all([
          listen<UpdateStep>("update-step", (e) => { if (alive) setRunning((r) => (r ? { ...r, step: e.payload } : r)); }),
          listen<UpdateDone>("update-done", (e) => { if (alive) { waiting.current?.(e.payload); waiting.current = null; } }),
        ]);
      })
      .then((fs) => {
        if (alive) offs = fs;
        else fs.forEach((f) => f());
      })
      .catch(() => {});
    return () => { alive = false; offs.forEach((f) => f()); };
  }, []);

  /** One update, to the end; returns false on failure (the message is in `error`). */
  const run = useCallback((target: Target) => new Promise<boolean>((resolve) => {
    setError(null);
    setRunning({ target, step: null });
    waiting.current = (d) => {
      setRunning(null);
      if (d.ok) clearUpdateStatusCache();
      else setError(d.error ?? "?");
      resolve(d.ok);
    };
    runUpdate(target).catch((e) => { waiting.current = null; setRunning(null); setError(String(e)); resolve(false); });
  }), []);

  /** Everything newer: the kit first, then the launcher (which restarts). */
  const runAll = useCallback(async (onKit?: () => void) => {
    const s = status;
    if (!s || !canSelfUpdate(s)) return;
    if (newer(s.kit)) {
      if (!(await run("kit"))) return;
      onKit?.();
    }
    if (newer(s.launcher)) await run("launcher");
    else await refresh(true);
  }, [status, run, refresh]);

  const available = availableUpdate(status);
  return { status, checking, running, error, refresh, run, runAll, available, setError };
}

/** The block of one language in a release text: the lines after `<!-- lang:xx -->` (written by
 *  scripts/release-notes.mjs and the game's tools/release_notes.py), else English, else everything. */
export function notesIn(md: string | null | undefined, lang: string): string {
  const blocks = new Map<string, string[]>();
  let current: string[] | null = null;
  for (const line of (md ?? "").split(/\r?\n/)) {
    const m = line.trim().match(/^<!--\s*lang:([\w-]+)\s*-->$/);
    if (m) { current = []; blocks.set(m[1].toLowerCase(), current); continue; }
    current?.push(line);
  }
  const pick = blocks.get(lang.toLowerCase()) ?? blocks.get(lang.split("-")[0].toLowerCase()) ?? blocks.get("en");
  return pick ? pick.join("\n") : md ?? "";
}

/** A version's notes (GitHub Markdown) in the given language, as plain headings and lists,
 *  without links or mentions. An entry "**Title**: text" keeps its title apart. */
export function notesOf(md: string | null | undefined, lang = "en"): { title?: string; items: { title?: string; text: string }[] }[] {
  const out: { title?: string; items: { title?: string; text: string }[] }[] = [];
  for (const raw of notesIn(md, lang).split(/\r?\n/)) {
    const line = raw.trim()
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1") // [text](link) → text
      .replace(/\s+by @\S+ in \S+$/, "")        // "by @x in https://…" from generated notes
      .replace(/https?:\/\/\S+/g, "").trim();
    if (!line || line.startsWith("**Full Changelog") || line.startsWith("<!--")) continue;
    const h = line.match(/^#{1,4}\s*(.+)$/);
    if (h) { out.push({ title: h[1], items: [] }); continue; }
    const li = line.match(/^[-*]\s+(.+)$/);
    if (!out.length) out.push({ items: [] });
    const text = li ? li[1] : line;
    const b = text.match(/^\*\*(.+?)\*\*\s*[:：]?\s*(.*)$/);
    out[out.length - 1].items.push(b ? { title: b[1].replace(/\s*:$/, ""), text: b[2] } : { text });
  }
  return out.filter((s) => s.items.length);
}
