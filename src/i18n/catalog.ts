// What a language file (./locales/<code>.json) holds, read the same way by the launcher
// (index.ts) and by the check (scripts/check-i18n.mjs). A community language may be
// incomplete or a little behind: a text the launcher cannot use is left out, so that it
// shows in English. No import here: Node reads this file as it is.

/** The texts of a file by key: "home.continue" → "Continue". */
export type Texts = Record<string, string>;
interface Node { [key: string]: string | Node }

const PLURAL = /_(zero|one|two|few|many|other)$/;
/** The key without its plural form: "saves.count_one" → "saves.count". */
export const baseKey = (key: string) => key.replace(PLURAL, "");
export const pluralForm = (key: string) => key.match(PLURAL)?.[1];
/** The plural forms a language uses (Polish: one, few, many, other). */
export const pluralForms = (code: string) => new Set<string>(new Intl.PluralRules(code).resolvedOptions().pluralCategories);
/** The {{names}} of a text, in a fixed order. */
export const variables = (text: string) => [...text.matchAll(/{{\s*(\w+)\s*}}/g)].map((m) => m[1]).sort().join(",");

/** The texts of a file; `_meta` (who translated it) is not one of them. */
export function textsOf(file: Record<string, unknown>): Texts {
  const out: Texts = {};
  const walk = (value: unknown, path: string) => {
    if (typeof value === "string") out[path] = value;
    else if (value && typeof value === "object") for (const [k, v] of Object.entries(value)) walk(v, path ? `${path}.${k}` : k);
  };
  for (const [k, v] of Object.entries(file)) if (k !== "_meta") walk(v, k);
  return out;
}

/** The GitHub names of a file's translators: `"_meta": { "authors": ["name"] }`. */
export function authorsOf(file: Record<string, unknown>): string[] {
  const authors = (file._meta as { authors?: unknown } | undefined)?.authors;
  return Array.isArray(authors) ? authors.filter((a): a is string => typeof a === "string" && a !== "") : [];
}

/** The English text a key translates. A language may have plural forms English has not. */
export function englishOf(english: Texts, key: string, forms: Set<string>): string | undefined {
  if (Object.hasOwn(english, key)) return english[key];
  const form = pluralForm(key);
  const general = `${baseKey(key)}_other`;
  return form && forms.has(form) && Object.hasOwn(english, general) ? english[general] : undefined;
}

export interface Reading {
  /** The texts the launcher shows. */
  usable: Texts;
  /** Percentage of the English texts it has, plural forms counted as one; 100 only when complete. */
  done: number;
  /** English keys it has no usable text for (shown in English). */
  missing: string[];
  /** Keys English no longer has. */
  unknown: string[];
  /** Texts whose {{names}} are not those of the English one. */
  badVariables: string[];
}

export function readLanguage(code: string, texts: Texts, english: Texts): Reading {
  const forms = pluralForms(code);
  const usable: Texts = {}, unknown: string[] = [], badVariables: string[] = [];
  for (const [key, text] of Object.entries(texts)) {
    const en = englishOf(english, key, forms);
    if (en === undefined) unknown.push(key);
    else if (text.trim() === "") continue; // still to translate
    else if (variables(text) !== variables(en)) badVariables.push(key);
    else usable[key] = text;
  }
  // A plural form left out takes the language's own general form rather than an English text.
  for (const key of Object.keys(usable).filter((k) => pluralForm(k) === "other")) {
    for (const form of forms) usable[`${baseKey(key)}_${form}`] ??= usable[key];
  }
  const missing = Object.keys(english).filter((k) => !Object.hasOwn(usable, k) && (!pluralForm(k) || forms.has(pluralForm(k)!)));
  const all = new Set(Object.keys(english).map(baseKey));
  const lacking = new Set(missing.map(baseKey));
  return { usable, done: Math.floor((100 * (all.size - lacking.size)) / all.size), missing, unknown, badVariables };
}

/** The nested object i18next takes, from the texts by key. */
export function nested(texts: Texts): Node {
  const out: Node = {};
  for (const [key, text] of Object.entries(texts)) {
    const path = key.split(".");
    let at = out;
    for (const part of path.slice(0, -1)) at = (at[part] ??= {}) as Node;
    at[path[path.length - 1]] = text;
  }
  return out;
}

// ---------- Texts whose English changed since they were translated ----------

/** A short fingerprint of a text (FNV-1a, 32 bits). */
export function fingerprint(text: string): string {
  let h = 0x811c9dc5;
  for (const c of new TextEncoder().encode(text)) h = Math.imul(h ^ c, 0x01000193);
  return (h >>> 0).toString(16).padStart(8, "0");
}
/** By key, the fingerprints "English:translation" of the last time they agreed (./sources/<code>.json). */
export type Sources = Record<string, string>;

/** The keys whose English changed while their translation did not. */
export function outdated(code: string, texts: Texts, english: Texts, sources: Sources): string[] {
  const forms = pluralForms(code);
  return Object.keys(texts).filter((key) => {
    const en = englishOf(english, key, forms);
    const [then, translation] = (sources[key] ?? "").split(":");
    return en !== undefined && translation === fingerprint(texts[key]) && then !== fingerprint(en);
  });
}

/** The record after a translator's work: a new or changed translation, or a key of `reviewed`,
 *  is up to date with `english`; the others keep what they had. */
export function record(code: string, texts: Texts, english: Texts, sources: Sources, reviewed: string[] = []): Sources {
  const forms = pluralForms(code);
  const out: Sources = {};
  for (const [key, text] of Object.entries(texts)) {
    const en = englishOf(english, key, forms);
    if (en === undefined) continue;
    const tr = fingerprint(text);
    const kept = sources[key]?.split(":")[1] === tr && !reviewed.includes(key);
    out[key] = kept ? sources[key] : `${fingerprint(en)}:${tr}`;
  }
  return out;
}
