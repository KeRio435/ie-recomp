// The version in src-tauri/Cargo.toml must have its notes for the players, in English and in
// every translation (src/i18n/notes/): raising the number and saying what it changes go together.
// Also enforces structural parity across languages (I18N-32): no duplicate or empty sections, no
// unknown versions in translations, and matching bullet (`- ` / `* `) and subsection counts vs en.md.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { notesDir, parseNoteSections } from "./notes-lib.mjs";

/** Checks all `<lang>.md` release notes in `dir` against `en.md` and `version`. */
export function checkVersionNotes(dir, version) {
  const problems = [];
  const files = readdirSync(dir).filter((f) => f.endsWith(".md")).sort();
  if (!existsSync(join(dir, "en.md"))) {
    return { problems: ["en.md is absent from release notes directory"], langs: [], checkedSections: 0 };
  }

  const en = parseNoteSections(readFileSync(join(dir, "en.md"), "utf8"));
  for (const ver of en.duplicates) {
    problems.push(`en.md: duplicate section ## ${ver}`);
  }
  for (const [ver, info] of en.sections) {
    if (info.bullets === 0) problems.push(`en.md: section ## ${ver} has no bullet entries`);
  }
  if (!en.sections.has(version) || en.sections.get(version).bullets === 0) {
    problems.push(`en.md: no notes for ${version}`);
  }

  let checkedSections = en.sections.size;
  for (const file of files) {
    if (file === "en.md") continue;
    const parsed = parseNoteSections(readFileSync(join(dir, file), "utf8"));
    for (const ver of parsed.duplicates) {
      problems.push(`${file}: duplicate section ## ${ver}`);
    }
    if (!parsed.sections.has(version) || parsed.sections.get(version).bullets === 0) {
      problems.push(`${file}: no notes for ${version}`);
    }
    for (const [ver, info] of parsed.sections) {
      checkedSections++;
      if (info.bullets === 0) {
        problems.push(`${file}: section ## ${ver} has no bullet entries`);
        continue;
      }
      const ref = en.sections.get(ver);
      if (!ref) {
        problems.push(`${file}: section ## ${ver} is absent from en.md`);
        continue;
      }
      if (info.bullets !== ref.bullets) {
        problems.push(`${file}: section ## ${ver} has ${info.bullets} bullet(s), en.md has ${ref.bullets}`);
      } else if (info.subCounts.join(",") !== ref.subCounts.join(",")) {
        problems.push(
          `${file}: section ## ${ver} subsection bullets [${info.subCounts.join(",")}] differ from en.md [${ref.subCounts.join(",")}]`,
        );
      }
    }
  }

  return { problems, langs: files.map((f) => f.slice(0, -3)), checkedSections };
}

export function runCheck() {
  const root = join(import.meta.dirname, "..");
  const version = readFileSync(join(root, "src-tauri", "Cargo.toml"), "utf8").match(/^version = "([^"]+)"/m)[1];
  const indexSrc = readFileSync(join(root, "src", "i18n", "index.ts"), "utf8");
  const fullLanguages = (indexSrc.match(/export\s+const\s+fullLanguages\s*=\s*\[([^\]]*)\]/)?.[1] ?? "")
    .match(/["']([\w-]+)["']/g)?.map((s) => s.slice(1, -1)) ?? ["en", "fr", "it", "ja", "es", "de"];
  const { problems, langs, checkedSections } = checkVersionNotes(notesDir, version);
  for (const lang of fullLanguages) {
    if (!langs.includes(lang)) {
      problems.push(`${lang}.md: missing release notes for full language "${lang}"`);
    }
  }
  if (problems.length) {
    for (const p of problems) console.error(`✗ ${p}`);
    process.exit(1);
  }
  console.log(`Release notes for ${version}: ready (${langs.join(", ")}, ${checkedSections} sections verified for bullet parity).`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  runCheck();
}
