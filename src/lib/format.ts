import type { TFunction } from "i18next";
import type { Save } from "../data/types";
import { gameName, gameOfCode, regionOfCode } from "../data/source";
import { cartridgeTitle } from "./cartridges";

/** "2 h ago", "yesterday", or the short date (03/12) depending on the language. */
export function ago(t: TFunction, iso: string, lang: string): string {
  const h = (Date.now() - new Date(iso).getTime()) / 3600_000;
  if (h < 1) return t("time.now");
  if (h < 24) return t("time.hours", { count: Math.floor(h) });
  if (h < 48) return t("time.yesterday");
  return new Intl.DateTimeFormat(lang, { day: "2-digit", month: "2-digit" }).format(new Date(iso));
}

/** A sentence that names the team. A save whose team has no name yet (IE3 writes « ??? » until the
 *  player gives one, toSave) is told without that part. */
export function withTeam(t: TFunction, key: "home.summary" | "home.cardInfo" | "home.menuInfo" | "saves.team", team: string, values: Record<string, string | number>): string {
  if (team) return t(key, { ...values, team });
  const none = "\u0000";
  return t(key, { ...values, team: none }).split(" · ").filter((part) => !part.includes(none)).join(" · ");
}

/** Play time: "12 h 40". */
export function playTime(t: TFunction, minutes: number): string {
  return t("time.play", { h: Math.floor(minutes / 60), m: String(minutes % 60).padStart(2, "0") });
}

/** A save's name on screen: the player's, or "Mark · Chapter 3", then "(Copy 2)". */
export function saveName(t: TFunction, s: Save): string {
  const [base, copy] = saveNameParts(t, s);
  return copy ? `${base} ${copy}` : base;
}

/** The name and "(Copy 2)" apart, to cut the name without ever cutting the copy number. */
export function saveNameParts(t: TFunction, s: Save): [string, string | null] {
  const base = s.name ?? (s.chapter === 0 ? s.player : s.chapter === 1 && s.level === 1 ? t("saves.newGame") : t("home.cardName", { player: s.player, chapter: s.chapter }));
  if (!s.copy) return [base, null];
  return [base, `(${s.copy === 1 ? t("saves.copy") : t("saves.copyN", { n: s.copy })})`];
}

/** A readable size: "64 KB", "23.4 MB", "1 GB" (comma or point depending on the language). */
export function size(t: TFunction, bytes: number, lang: string): string {
  const units: [string, number][] = [["gb", 1024 ** 3], ["mb", 1024 ** 2], ["kb", 1024]];
  const [unit, div] = units.find(([, d]) => bytes >= d) ?? ["kb", 1024];
  const v = bytes / div;
  const n = new Intl.NumberFormat(lang, { maximumFractionDigits: v < 10 && unit !== "kb" ? 1 : 0 }).format(v);
  return t(`size.${unit}`, { n });
}

/** Where a save comes from, when it is not the cartridge of the version shown: « Firestorm · EU »
 *  for a European save shown under Tempête de Feu, « Blizzard · ES » for a Spanish one; null for
 *  the version's own saves. */
export function saveOrigin(t: TFunction, code: string | undefined, current: string): string | null {
  if (!code || code === current || code.length !== 4) return null;
  const known = gameOfCode(code);
  if (known) return t("saves.origin", { version: gameName(t, known), region: known.region });
  const version = code.startsWith("BEB") ? "ice" : code.startsWith("BEE") ? "fire" : code.startsWith("YEE") ? "ie1" : null;
  if (!version) return code;
  return t("saves.origin", { version: t(`saves.versionShort.${version}`), region: regionOfCode(code) });
}

/** Whether another cartridge than the version played made this save (another region, or the
 *  other half of IE2): it is listed under « Other versions » and only played after a warning. */
export const isOtherVersion = (s: Pick<Save, "code">, current: string) => !!s.code && s.code.length === 4 && s.code !== current;

/** The exact version of a game code, as the game menu shows it: its original cartridge title, then
 *  « Region · Language » (« Inazuma Eleven — Espagne · Español »). `region`: the region code to
 *  show for a code the launcher does not know. */
export function versionText(t: TFunction, code: string, region?: string): { game: string; region: string } {
  const g = gameOfCode(code);
  const r = g?.region ?? region ?? (code.length === 4 ? regionOfCode(code) : "");
  return {
    game: g ? cartridgeTitle(g, "full", t) : "",
    region: [r ? t(`regions.${r}`, { defaultValue: r }) : "", cartridgeLanguages(g?.languages)].filter(Boolean).join(" · "),
  };
}

/** A language's name in that language (Rust: cartridge.rs, language_name): the languages of a
 *  cartridge's text are shown so, whatever the launcher's language. */
const languageNames: Record<string, string> = { en: "English", fr: "Français", it: "Italiano", ja: "日本語", es: "Español", de: "Deutsch", nl: "Nederlands", ko: "한국어" };
export const languageName = (code: string) => languageNames[code] ?? code;

/** The languages of a version's cartridge, by their names: "English", "Français, Deutsch". */
export const cartridgeLanguages = (languages?: string[]) => (languages ?? []).map(languageName).join(", ");

/** Compact cartridge language label for tight chrome (e.g. TitleBar): full native name when a
 *  cartridge carries one language ("English", "Français"), uppercase codes when it carries several
 *  ("EN/FR/DE") so the bar stays compact while keeping region + language visible. */
export const cartridgeLanguagesCompact = (languages?: string[]) => {
  const list = (languages ?? []).filter(Boolean);
  if (list.length <= 1) return cartridgeLanguages(list);
  return list.map((c) => c.toUpperCase()).join("/");
};

/** Escapes quotes, backslashes, and line breaks for safe use inside CSS `url("...")`. */
export const cssUrl = (src: string) =>
  `url("${src.replace(/[\r\n\0]/g, "").replace(/["\\]/g, "\\$&")}")`;

/** "22 Dec, 14:03", in the launcher's language. */
export function formatDate(isoOrMs: string | number | null | undefined, lang: string): string {
  if (!isoOrMs) return "—";
  const d = new Date(isoOrMs);
  if (Number.isNaN(d.getTime())) return String(isoOrMs);
  return new Intl.DateTimeFormat(lang, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(d);
}

/** "2 h ago"; a dash when there is no date. */
export function formatRelativeDate(iso: string | null | undefined, t: TFunction, lang: string): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return String(iso);
  return ago(t, iso, lang);
}
