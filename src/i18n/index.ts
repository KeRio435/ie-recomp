// Launcher translations: one JSON file per language in ./locales.
// English is the reference and the default language: any sentence missing from a
// language shows in English. Adding a language: docs/adding-a-language.md.
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import type { Language } from "../data/types";

// Loads every file in ./locales automatically (fr.json, en.json, es.json…).
const files = import.meta.glob<{ default: Record<string, unknown> }>("./locales/*.json", { eager: true });

export const resources: Record<string, Record<string, unknown>> = {};
for (const [path, mod] of Object.entries(files)) {
  const code = path.match(/\/([\w-]+)\.json$/)![1];
  resources[code] = mod.default;
}

/** The "leaf" keys of a file (home.continue…), plurals grouped. */
export function leafKeys(obj: unknown, prefix = ""): string[] {
  if (typeof obj !== "object" || obj === null) return [prefix];
  return Object.entries(obj as Record<string, unknown>).flatMap(([k, v]) =>
    leafKeys(v, prefix ? `${prefix}.${k}` : k));
}
const base = (k: string) => k.replace(/_(zero|one|two|few|many|other)$/, "");

/** How complete each language is compared with English, for the Language menu. */
export function languages(): Language[] {
  const ref = new Set(leafKeys(resources.en).map(base));
  return Object.entries(resources).map(([code, res]) => {
    const have = new Set(leafKeys(res).map(base));
    const done = Math.round((100 * [...ref].filter((k) => have.has(k)).length) / ref.size);
    const name = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
    return { code, name: name.charAt(0).toUpperCase() + name.slice(1), done };
  }).sort((a, b) => (a.code === "en" ? -1 : b.code === "en" ? 1 : a.name.localeCompare(b.name)));
}

/** The languages of the project: those of the supported cartridges, complete and checked by
 *  `npm run check-i18n`. A community catalog (es.json…) is offered in the menu but never picked
 *  by itself. */
export const fullLanguages = ["en", "fr", "it", "ja"];

/** The first of the system's languages (`navigator.languages`, "it-IT" → "it") that is a full
 *  language of the project, else English. */
export function systemLanguage(wanted: readonly string[] = navigator.languages ?? [navigator.language]): string {
  for (const tag of wanted) {
    const code = tag.toLowerCase().split(/[-_]/)[0];
    if (fullLanguages.includes(code) && resources[code]) return code;
  }
  return "en";
}

// The chosen language; at first launch, the system's.
const saved = localStorage.getItem("language");
const start = saved && resources[saved] ? saved : systemLanguage();
document.documentElement.lang = start;
i18n.use(initReactI18next).init({
  resources: Object.fromEntries(Object.entries(resources).map(([c, r]) => [c, { translation: r }])),
  lng: start,
  fallbackLng: "en",
  interpolation: { escapeValue: false }, // React already escapes the text
  returnNull: false,
});

/** The languages of the game's pause menu (`[ui] language` in ie2firestorm.ini): the full
 *  languages. A game kit without one (before Italian and Japanese) shows its menu in English. */
export const gameLanguages = ["en", "fr", "it", "ja", "pl"];

/** Changes the launcher's language; the game's pause menu follows when it has it. */
export function setLanguage(code: string) {
  if (gameLanguages.includes(code)) void import("../data/source").then((s) => s.setGameSettings({ "ui.language": code })).catch(() => {});
  localStorage.setItem("language", code);
  void i18n.changeLanguage(code);
  document.documentElement.lang = code;
}

export default i18n;
