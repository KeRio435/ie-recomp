// Native mods (code mods): the trust warning before the first enabling, and the checks shown on
// the Mods page (Rust native_mods.rs does the same checks and refuses a mod that cannot run).
import type { Mod } from "../data/types";

const TRUST_KEY = "ie.nativeModsTrusted";

function read(): string[] {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(TRUST_KEY) : null;
    const v: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch { return []; }
}

/** The player ticked « Don't show this message again » for this build of the mod (its hash). */
export function nativeTrusted(hash: string): boolean {
  return !!hash && read().includes(hash);
}

/** Remembers a build of a mod as trusted: a new mod.json or library asks again. */
export function trustNative(hash: string): void {
  if (!hash) return;
  const list = read().filter((h) => h !== hash);
  list.push(hash);
  try { localStorage.setItem(TRUST_KEY, JSON.stringify(list.slice(-200))); } catch { /* private mode / quota */ }
}

/** A native mod that cannot be turned on here (no library for this OS, a newer API…). */
export function nativeBlocked(m: Mod): boolean {
  return !!m.native?.problem;
}

/** The dependencies not satisfied (missing, turned off, too old). */
export function unmetDependencies(m: Mod) {
  return (m.native?.dependencies ?? []).filter((d) => d.state !== "ok");
}

/** Turning this mod on first shows the trust warning. */
export function needsTrustPrompt(m: Mod | undefined, on: boolean): boolean {
  return !!m?.native && on && !m.enabled && !nativeBlocked(m) && !nativeTrusted(m.native.hash);
}
