// After a community translation is added or updated: records which English each of its texts
// translates (src/i18n/sources/<code>.json), so that a later change of the English is noticed.
//
//   npm run i18n:record                        # every community language
//   npm run i18n:record -- pl                  # one of them
//   npm run i18n:record -- pl --from <commit>  # translated from the English of that commit
//   npm run i18n:record -- pl home.play        # home.play was read again and is still right
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { record, textsOf } from "../src/i18n/catalog.ts";

const root = join(import.meta.dirname, "..");
const i18n = join(root, "src", "i18n");
const json = (path) => JSON.parse(readFileSync(path, "utf8"));
const full = readFileSync(join(i18n, "index.ts"), "utf8").match(/fullLanguages = \[([^\]]*)\]/)[1];

const args = process.argv.slice(2);
const at = args.indexOf("--from");
const from = at < 0 ? null : args.splice(at, 2)[1];
const now = textsOf(json(join(i18n, "locales", "en.json")));
const english = from
  // The English of then, for the texts that still exist; a text of today that did not exist then keeps today's.
  ? { ...now, ...Object.fromEntries(Object.entries(textsOf(JSON.parse(execFileSync("git", ["show", `${from}:src/i18n/locales/en.json`], { cwd: root, encoding: "utf8", maxBuffer: 1 << 26 })))).filter(([k]) => k in now)) }
  : now;

const community = readdirSync(join(i18n, "locales")).filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5)).filter((c) => !full.includes(`"${c}"`));
const [code, ...reviewed] = args;
if (code && !community.includes(code)) { console.error(`${code}: no community language of that name (${community.join(", ")})`); process.exit(1); }
mkdirSync(join(i18n, "sources"), { recursive: true });
for (const c of code ? [code] : community) {
  const path = join(i18n, "sources", `${c}.json`);
  const out = record(c, textsOf(json(join(i18n, "locales", `${c}.json`))), english, existsSync(path) ? json(path) : {}, reviewed);
  writeFileSync(path, `${JSON.stringify(out, null, 1)}\n`);
  console.log(`${c}: ${Object.keys(out).length} texts recorded`);
}
