// The pages of Settings, and what the search finds in them.
import type { FilledName } from "../../icons/Icon";

// The Android page stays hidden while the Android app is private (the owner's choice, 2026-12-11):
// set to true to show it again.
const ANDROID_PAGE = false;

export const sections: [string, FilledName][] = ([
  ["online", "jersey"], ["display", "monitor"], ["controls", "pad"], ["play", "ball"], ["saves", "save"], ["launcher", "sliders"],
  ["accessibility", "eye"], ["android", "phone"], ["advanced", "bolt"], ["about", "info"],
] as [string, FilledName][]).filter(([id]) => ANDROID_PAGE || id !== "android");

/** Pages merged into another one: an address or a link to the old name still opens the setting. */
const merged: Record<string, string> = { language: "launcher", updates: "launcher", folders: "saves", credits: "about" };

/** The page asked by an address, a link or the search; Display when there is none of that name. */
export function sectionOf(id: string | undefined): string {
  const now = merged[id ?? ""] ?? id;
  return sections.some(([s]) => s === now) ? now! : "display";
}

/** The Settings pages of the Solo side only: the Multiplayer side has no solo saves, difficulty or
 *  Android export. The account is a window on the Solo side and a page on the Multiplayer one. */
export const soloOnlySettings = ["saves", "android", "play", "about"];
/** Pages of the Multiplayer side only. */
export const multiOnlySettings = ["online"];

/** Resolves keyboard ArrowUp/ArrowDown/Home/End navigation across Settings sidebar sections. */
export function nextSettingsSection(ids: readonly string[], current: string, key: string): string | null {
  if (!ids.length) return null;
  if (key === "Home") return ids[0];
  if (key === "End") return ids[ids.length - 1];
  const idx = ids.indexOf(current);
  const base = idx >= 0 ? idx : 0;
  if (key === "ArrowDown") return ids[(base + 1) % ids.length];
  if (key === "ArrowUp") return ids[(base - 1 + ids.length) % ids.length];
  return null;
}

/** The settings the search finds: page, translation key (settings.<key>.name), icon. */
export const searchableSettings: [string, string, FilledName][] = [
  ...["mode", "widescreen", "secondWindow", "layout", "swap", "resolution3d", "filter", "fpsCap", "interpolate", "textures", "vsync", "renderer", "antialiasing", "upscaler"].map((k): [string, string, FilledName] => ["display", k, "monitor"]),
  ...["appearOffline", "friendRequests", "friendOnlineNotify", "showNames", "chatBubbles", "chatChannel"].map((k): [string, string, FilledName] => ["online", `online.${k}`, "jersey"]),
  ["controls", "buttonIcons", "pad"],
  ["controls", "binder", "pad"],
  ...["difficulty", "matchStats", "speedrunTimer"].map((k): [string, string, FilledName] => ["play", `play.${k}`, "ball"]),
  ...["backups", "folders", "importInstall"].map((k): [string, string, FilledName] => ["saves", k, "save"]),
  ...["language", "gameText", "gameLanguage", "onPlay", "checkUpdates"].map((k): [string, string, FilledName] => ["launcher", k, "sliders"]),
  ...(ANDROID_PAGE ? [["android", "android", "phone"] as [string, string, FilledName]] : []),
  ...["uiScale", "reduceMotion", "highContrast"].map((k): [string, string, FilledName] => ["accessibility", k, "eye"]),
  ...["colorFilter", "menuSize", "reduceFlashes", "holdToggles"].map((k): [string, string, FilledName] => ["accessibility", `gameA11y.${k}`, "eye"]),
  ...["rebuild", "gameLogs", "diagnostic", "warnOtherVersion"].map((k): [string, string, FilledName] => ["advanced", k, "bolt"]),
  ["about", "licences", "info"],
];
