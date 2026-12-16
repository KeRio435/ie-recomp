// Checks the translation files (src/i18n/locales/*.json) against English, the reference:
// - missing key: error for fullLanguages (src/i18n/index.ts), warning for community catalogs;
// - extra key: a typo, or a key removed from English (error);
// - {{...}} variables that differ from English on each exact key (including _one / _other): error.
// Prints how complete each language is. Exit code 1 on error.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const dir = join(import.meta.dirname, "..", "src", "i18n", "locales");
const indexSrc = readFileSync(join(import.meta.dirname, "..", "src", "i18n", "index.ts"), "utf8");
const fullLanguages = new Set(
  (indexSrc.match(/export\s+const\s+fullLanguages\s*=\s*\[([^\]]*)\]/)?.[1] ?? "")
    .match(/["']([\w-]+)["']/g)?.map((s) => s.slice(1, -1)) ?? ["en", "fr", "it", "ja"]
);
const plural = /_(zero|one|two|few|many|other)$/;
const leaves = (o, p = "") =>
  typeof o !== "object" || o === null ? [[p, o]] : Object.entries(o).flatMap(([k, v]) => leaves(v, p ? `${p}.${k}` : k));
const vars = (s) => [...String(s).matchAll(/{{\s*(\w+)\s*}}/g)].map((m) => m[1]).sort().join(",");

const load = (f) => {
  try { return JSON.parse(readFileSync(join(dir, f), "utf8")); }
  catch (e) { console.error(`✗ ${f}: invalid JSON (${e.message})`); process.exit(1); }
};
const ref = new Map(leaves(load("en.json")));
const refPluralBases = new Set([...ref.keys()].filter((k) => plural.test(k)).map((k) => k.replace(plural, "")));
let errors = 0;

for (const f of readdirSync(dir).filter((f) => f.endsWith(".json") && f !== "en.json").sort()) {
  const code = f.slice(0, -5);
  const categories = new Set(new Intl.PluralRules(code).resolvedOptions().pluralCategories);
  const lang = new Map(leaves(load(f)));
  const expected = [...ref.keys()].filter((k) => {
    const m = k.match(plural);
    return !m || categories.has(m[1]);
  });
  const missing = expected.filter((k) => !lang.has(k));
  const extra = [...lang.keys()].filter((k) => {
    if (ref.has(k)) return false;
    const m = k.match(plural);
    return !(m && categories.has(m[1]) && refPluralBases.has(k.replace(plural, "")));
  });
  const badVars = [...lang.keys()].filter((k) => {
    const rv = ref.get(k) ?? (plural.test(k) ? ref.get(`${k.replace(plural, "")}_other`) : undefined);
    return rv !== undefined && vars(rv) !== vars(lang.get(k));
  });
  const pct = Math.round((100 * (expected.length - missing.length)) / expected.length);
  console.log(`${f.padEnd(10)} ${String(pct).padStart(3)} %  (${expected.length - missing.length}/${expected.length})`);
  const required = fullLanguages.has(code);
  for (const k of missing) {
    console.log(`  ${required ? "✗" : "⚠"} missing: ${k}`);
    if (required) errors++;
  }
  for (const k of extra) { console.log(`  ✗ extra: ${k}`); errors++; }
  for (const k of badVars) {
    const rv = ref.get(k) ?? ref.get(`${k.replace(plural, "")}_other`);
    console.log(`  ✗ different variables: ${k} (English: ${vars(rv) || "none"})`);
    errors++;
  }
}
if (errors) { console.error(`\n${errors} error(s).`); process.exit(1); }
console.log("\nTranslations are valid.");
