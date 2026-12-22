// Launcher translations: one JSON file per language in ./locales.
// English is the reference and the default language: any sentence missing from a
// language shows in English. Adding a language: docs/adding-a-language.md.
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import type { Language } from "../data/types";
import { authorsOf, nested, readLanguage, textsOf } from "./catalog";

/** The languages of the project: those of the supported cartridges, complete and checked by
 *  `npm run check-i18n`. Every other file of ./locales is a community language. */
export const fullLanguages = ["en", "fr", "it", "ja", "es", "de"];

// Loads every file in ./locales automatically (fr.json, en.json, es.json…).
const files = import.meta.glob<{ default: Record<string, unknown> }>("./locales/*.json", { eager: true });
const catalogs = Object.fromEntries(Object.entries(files).map(([path, mod]) => [path.match(/\/([\w-]+)\.json$/)![1], mod.default]));
const english = textsOf(catalogs.en);

const known: Language[] = [];
export const resources: Record<string, Record<string, unknown>> = {};
for (const [code, file] of Object.entries(catalogs)) {
  const { usable, done } = readLanguage(code, textsOf(file), english);
  resources[code] = nested(usable);
  const name = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
  known.push({ code, name: name.charAt(0).toUpperCase() + name.slice(1), done, community: !fullLanguages.includes(code), authors: authorsOf(file) });
}
known.sort((a, b) => Number(b.code === "en") - Number(a.code === "en") || Number(a.community) - Number(b.community) || a.name.localeCompare(b.name));

/** The languages of the Language menu: English, the project's, then the community's. */
export const languages = (): Language[] => known;

// The chosen language; defaults strictly to English at first launch (Settings › Language changes it).
const saved = localStorage.getItem("language");
const start = saved && resources[saved] ? saved : "en";
document.documentElement.lang = start;
i18n.use(initReactI18next).init({
  resources: Object.fromEntries(Object.entries(resources).map(([c, r]) => [c, { translation: r }])),
  lng: start,
  fallbackLng: "en",
  interpolation: { escapeValue: false }, // React already escapes the text
  returnNull: false,
});

/** The languages of the game's pause menu (`[ui] language` in ie2firestorm.ini). */
export const gameLanguages = ["en", "fr", "it", "ja", "es", "de"];

/** The pause menu's language for a launcher language: the same one, or English when the game
 *  does not have it (a community language). */
export const gameLanguageOf = (code: string) => (gameLanguages.includes(code) ? code : "en");

/** Changes the launcher's language; the game's pause menu follows. */
export function setLanguage(code: string) {
  void import("../data/source").then((s) => s.setGameSettings({ "ui.language": gameLanguageOf(code) })).catch(() => {});
  localStorage.setItem("language", code);
  void i18n.changeLanguage(code);
  document.documentElement.lang = code;
}

export default i18n;
