// Release notes for the players: src/i18n/notes/<lang>.md, one section "## X.Y.Z" per version.
// Used by scripts/release-notes.mjs (the text of a GitHub release) and check-version-notes.mjs.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

export const notesDir = join(import.meta.dirname, "..", "src", "i18n", "notes");

/** The body of the section "## <version>", or "" if it is missing or has no entry. */
export function section(text, version) {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((l) => l.trim() === `## ${version}`);
  if (start < 0) return "";
  const out = [];
  for (const line of lines.slice(start + 1)) {
    if (line.startsWith("## ")) break;
    out.push(line);
  }
  const body = out.join("\n").trim();
  return /^[-*]\s+/m.test(body) ? body : "";
}

/** Parses every "## <version>" section of a notes file, tracking total bullet count (`- ` / `* `),
 *  per-subsection (`### `) bullet counts, and duplicate version headings. */
export function parseNoteSections(text) {
  const sections = new Map();
  const duplicates = [];
  let current = null;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trimEnd();
    if (line.startsWith("## ")) {
      const ver = line.slice(3).trim();
      if (sections.has(ver)) {
        duplicates.push(ver);
        current = null;
      } else {
        const entry = { bullets: 0, subCounts: [] };
        sections.set(ver, entry);
        current = entry;
      }
      continue;
    }
    if (!current) continue;
    if (line.startsWith("### ")) {
      current.subCounts.push(0);
    } else if (/^[-*]\s+/.test(line.trim())) {
      current.bullets++;
      if (current.subCounts.length > 0) {
        current.subCounts[current.subCounts.length - 1]++;
      }
    }
  }
  return { sections, duplicates };
}

/** One block per language, English first, each after a line `<!-- lang:xx -->`; the launcher
 *  shows the block of the player's language (src/lib/updates.ts). Throws without English notes. */
export function releaseText(version, dir = notesDir) {
  const langs = readdirSync(dir).filter((f) => f.endsWith(".md")).map((f) => f.slice(0, -3))
    .sort((a, b) => (a === "en" ? -1 : b === "en" ? 1 : a.localeCompare(b)));
  const blocks = [];
  for (const lang of langs) {
    const body = section(readFileSync(join(dir, `${lang}.md`), "utf8"), version);
    if (body) blocks.push(`<!-- lang:${lang} -->\n${body}\n`);
    else if (lang === "en") throw new Error(`src/i18n/notes/en.md has no notes for ${version}`);
  }
  return blocks.join("\n");
}
