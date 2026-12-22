// The launcher's look has one source: src/styles/tokens.css. This check fails when a stylesheet or
// a component writes a colour, a text size, a corner or an easing curve of its own, or uses a token
// that does not exist. Data that happens to be a colour (the characters' hair, the drawing of the
// fire) carries « style-ok: why » on its line or the line above, or « style-ok-file: why » for a whole
// drawing.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const COLOUR = /#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})\b|\b(?:rgba?|hsla?|oklch|lab)\(/i;
const cssRules = [
  [COLOUR, "raw colour"],
  [/font-size:(?!\s*(?:var\(|inherit|[\d.]+em))/, "raw text size"],
  [/font:\s*[^;}]*\d(px|rem|pt)/, "raw text size"],
  [/border-radius:[^;}]*\d+px/, "raw corner"],
  [/cubic-bezier\(/, "raw easing"],
];
const codeRules = [
  [COLOUR, "raw colour"],
  [/fontSize:\s*["'\d]/, "raw text size"],
];

/** The problems of one file's text: [line number, what, the line]. */
export function problems(text, kind, tokens) {
  if (text.includes("style-ok-file:")) return []; // a drawing whose colours are its own
  const rules = kind === "css" ? cssRules : codeRules;
  const lines = text.split("\n");
  // Comments go, their lines stay.
  const bare = text.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " ")).replace(kind === "css" ? /$^/ : /(^|[ \t])\/\/.*$/gm, "").split("\n");
  const found = [];
  bare.forEach((line, i) => {
    if (lines[i].includes("style-ok:") || lines[i - 1]?.includes("style-ok:")) return;
    // A mask's black is opacity, not a colour; an svg picture inside a url() draws in white.
    const l = line.replace(/(-webkit-)?mask-image:[^;]*;/g, "").replace(/url\("data:[^"]*"\)/g, "");
    for (const [rule, what] of rules) if (rule.test(l)) found.push([i + 1, what, lines[i].trim()]);
    if (tokens) for (const m of l.matchAll(/var\((--[\w-]+)\)/g)) if (!tokens.has(m[1])) found.push([i + 1, `unknown token ${m[1]}`, lines[i].trim()]);
  });
  return found;
}

function files(dir, ext) {
  return readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? files(p, ext) : ext.some((e) => p.endsWith(e)) ? [p] : [];
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const tokens = new Set([...readFileSync(join(root, "src/styles/tokens.css"), "utf8").matchAll(/(--[\w-]+):/g)].map((m) => m[1]));
  tokens.add("--i2"); // an icon's second tone, set where the icon is used
  let bad = 0;
  const all = [...files(join(root, "src"), [".css"]).filter((f) => !f.endsWith("tokens.css")).map((f) => [f, "css"]),
    ...files(join(root, "src"), [".tsx"]).map((f) => [f, "tsx"])];
  for (const [f, kind] of all) {
    for (const [line, what, text] of problems(readFileSync(f, "utf8"), kind, tokens)) {
      console.error(`${relative(root, f)}:${line}: ${what} — ${text.slice(0, 140)}`);
      bad++;
    }
  }
  if (bad) {
    console.error(`\n${bad} value(s) outside src/styles/tokens.css. Use a token, or add one there if the design needs it.`);
    process.exit(1);
  }
  console.log(`Style: ${all.length} files take every colour, size and corner from tokens.css.`);
}
