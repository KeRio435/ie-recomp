// Errors from the Rust side: a JSON string {"code", "params", "message"} (src-tauri/src/error.rs).
import { idLabel } from "../data/source";
import { versionText } from "./format";
// The text shown is the translation of `errors.<code>`, otherwise the English `message`, otherwise
// the raw text (an error from the browser or a library).
import type { TFunction } from "i18next";

interface Fail { code: string; params?: Record<string, string>; message?: string }

function parse(text: string): Fail | null {
  if (!text.startsWith("{")) return null;
  try {
    const v = JSON.parse(text) as Fail;
    return typeof v?.code === "string" ? v : null;
  } catch { return null; }
}

/** The text to show the player for an error (thrown by a command, or the `error` of an event). */
export function errorText(e: unknown, t: TFunction): string {
  const raw = (e instanceof Error ? e.message : String(e ?? "")).replace(/^Error: /, "");
  const f = parse(raw);
  if (!f) return raw;
  const key = `errors.${f.code}`;
  // Versions are sent as ids ("fire", "fireEu"): shown by their name in the player's language,
  // with their region ("Firestorm · EU").
  const params = { ...f.params };
  for (const k of ["given", "wanted"]) if (params[k]) params[k] = idLabel(t, String(params[k]));
  // A save of another version: its exact version, as the game menu shows it, original cartridge
  // title then "Region · Language" ("Inazuma Eleven — Espagne · Español (YEES)").
  if (f.code === "saves.otherGame" || f.code === "saves.otherVersion") {
    const v = versionText(t, String(params.version ?? params.code ?? ""), params.region ? String(params.region) : undefined);
    if (v.game) params.game = v.game;
    params.region = v.region;
    if (params.current) {
      const c = versionText(t, String(params.current));
      params.current = [c.game, c.region].filter(Boolean).join(" — ") || String(params.current);
    }
  }
  // A native mod that cannot run here: the reason in the player's language.
  if (f.code === "mods.nativeBlocked" && params.problem) params.problem = t(`mods.native.problem.${params.problem}`, { defaultValue: String(params.problem) });
  const text = t(key, { ...params, defaultValue: "" });
  return text && text !== key ? text : f.message || f.code;
}

/** The parameters of an error from the Rust side (`{ code: "BEBS", current: "BEEF" }`), or {}. */
export function errorParams(e: unknown): Record<string, string> {
  return parse((e instanceof Error ? e.message : String(e ?? "")).replace(/^Error: /, ""))?.params ?? {};
}

/** The code of an error from the Rust side ("prepare.alreadyRunning"), or null. */
export function errorCode(e: unknown): string | null {
  return parse((e instanceof Error ? e.message : String(e ?? "")).replace(/^Error: /, ""))?.code ?? null;
}
