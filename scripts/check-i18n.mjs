// 3-way i18n check (roadmap 2.3.e, LCH-I-02):
// 1. Translation catalogs (src/i18n/locales/*.json) vs English:
//    - the project's languages (fullLanguages in src/i18n/index.ts): a missing key, an extra key or
//      {{...}} variables differing from English on any key (including _one / _other) is an error;
//    - the community's (every other file): never an error, what cannot be used shows in English.
//      One line each; `npm run check-i18n -- pl` lists the texts to translate, or to translate
//      again because their English changed (src/i18n/sources/<code>.json, `npm run i18n:record`).
// 2. Rust error bijection (src-tauri/src/error.rs MESSAGES <-> en.json errors.*) and static
//    fail("...") calls across src-tauri/src/**/*.rs: every code must match in both directions.
// 3. Static t("...") / i18n.t("...") string literals across src/**/*.{ts,tsx}: every static key
//    must resolve to a leaf key or plural base in en.json.
// 4. Optional `--orphans` (I18N-33): informative report of en.json keys not referenced by static
//    literals, dynamic `t(\`...\${...}\`)` templates, or documented dynamic namespaces (add
//    `--strict-orphans` to fail with exit code 1 when orphans exist).
// Zero external dependencies (Node built-ins only). Exit code 1 on error.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";
import { authorsOf, englishOf, outdated, pluralForms, readLanguage, textsOf } from "../src/i18n/catalog.ts";

const root = join(import.meta.dirname, "..");
const localesDir = join(root, "src", "i18n", "locales");
const sourcesDir = join(root, "src", "i18n", "sources");
const plural = /_(zero|one|two|few|many|other)$/;

const leaves = (o, p = "") =>
  typeof o !== "object" || o === null ? [[p, o]] : Object.entries(o).flatMap(([k, v]) => leaves(v, p ? `${p}.${k}` : k));

const vars = (s) => [...String(s).matchAll(/{{\s*(\w+)\s*}}/g)].map((m) => m[1]).sort().join(",");

function walkFiles(dir, exts, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) walkFiles(full, exts, out);
    else if (exts.some((ext) => name.endsWith(ext))) out.push(full);
  }
  return out.sort();
}

/** Unescapes a Rust or JS string literal body (without surrounding quotes). */
function unescapeLiteral(body) {
  let out = "";
  for (let i = 0; i < body.length; i++) {
    if (body[i] !== "\\" || i + 1 >= body.length) {
      out += body[i];
      continue;
    }
    const next = body[++i];
    if (next === "n") out += "\n";
    else if (next === "r") out += "\r";
    else if (next === "t") out += "\t";
    else if (next === "\\" || next === '"' || next === "'") out += next;
    else out += `\\${next}`;
  }
  return out;
}

/** Strips // and /* * / comments from Rust/TS source while preserving string literals and newlines. */
function stripComments(src, { backticks = false } = {}) {
  let out = "";
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    const next = src[i + 1];
    if (ch === "/" && next === "/") {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < src.length && !(src[i] === "*" && src[i + 1] === "/")) {
        if (src[i] === "\n") out += "\n";
        i++;
      }
      i += 2;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      out += ch;
      i++;
      while (i < src.length) {
        const c = src[i];
        if (c === "\n") break;
        out += c;
        i++;
        if (c === "\\" && i < src.length) {
          out += src[i++];
        } else if (c === quote) {
          break;
        }
      }
      continue;
    }
    if (backticks && ch === "`") {
      out += ch;
      i++;
      while (i < src.length) {
        const c = src[i];
        out += c;
        i++;
        if (c === "\\" && i < src.length) {
          out += src[i++];
        } else if (c === "$" && src[i] === "{") {
          out += src[i++];
          let depth = 1;
          while (i < src.length && depth > 0) {
            if (src[i] === "/" && src[i + 1] === "/") {
              while (i < src.length && src[i] !== "\n") i++;
              continue;
            }
            if (src[i] === "/" && src[i + 1] === "*") {
              i += 2;
              while (i < src.length && !(src[i] === "*" && src[i + 1] === "/")) {
                if (src[i] === "\n") out += "\n";
                i++;
              }
              i += 2;
              continue;
            }
            if (src[i] === '"' || src[i] === "'") {
              const q = src[i];
              out += src[i++];
              while (i < src.length && src[i] !== "\n") {
                const sc = src[i++];
                out += sc;
                if (sc === "\\" && i < src.length) out += src[i++];
                else if (sc === q) break;
              }
              continue;
            }
            if (src[i] === "{") depth++;
            else if (src[i] === "}") depth--;
            out += src[i++];
          }
        } else if (c === "`") {
          break;
        }
      }
      continue;
    }
    out += ch;
    i++;
  }
  return out;
}

/** Parses `pub const MESSAGES: &[(&str, &str)] = &[ ... ];` from src-tauri/src/error.rs. */
export function parseErrorMessages(errorRs) {
  const clean = stripComments(errorRs);
  const start = clean.indexOf("pub const MESSAGES");
  if (start < 0) throw new Error("Could not locate pub const MESSAGES in src-tauri/src/error.rs");
  const open = clean.indexOf("&[", clean.indexOf("=", start));
  const close = clean.indexOf("];", open);
  if (open < 0 || close < 0) throw new Error("Could not parse MESSAGES slice bounds in src-tauri/src/error.rs");
  const body = clean.slice(open + 2, close);
  const entries = [];
  const tupleRe = /\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)/g;
  let m;
  while ((m = tupleRe.exec(body)) !== null) {
    entries.push([unescapeLiteral(m[1]), unescapeLiteral(m[2])]);
  }
  return entries;
}

/** Extracts static `fail("code")` string literal codes from Rust source. */
export function extractRustFailCodes(rustSrc) {
  const clean = stripComments(rustSrc);
  const codes = [];
  const re = /\bfail\s*\(\s*"((?:[^"\\]|\\.)*)"\s*\)/g;
  let m;
  while ((m = re.exec(clean)) !== null) {
    const line = clean.slice(0, m.index).split("\n").length;
    codes.push({ code: unescapeLiteral(m[1]), line });
  }
  return codes;
}

/** Parses a balanced argument list starting right after `(` and returns top-level arg snippets. */
function splitCallArgs(src, openIdx) {
  const args = [];
  let depthParen = 1;
  let depthBrace = 0;
  let depthBracket = 0;
  let start = openIdx + 1;
  let i = openIdx + 1;
  while (i < src.length && depthParen > 0) {
    const ch = src[i];
    if (ch === '"' || ch === "'" || ch === "`") {
      const quote = ch;
      i++;
      while (i < src.length) {
        if (src[i] === "\\") { i += 2; continue; }
        if (quote !== "`" && src[i] === "\n") break;
        if (quote === "`" && src[i] === "$" && src[i + 1] === "{") {
          let tpl = 1;
          i += 2;
          while (i < src.length && tpl > 0) {
            if (src[i] === "{") tpl++;
            else if (src[i] === "}") tpl--;
            i++;
          }
          continue;
        }
        if (src[i] === quote) { i++; break; }
        i++;
      }
      continue;
    }
    if (ch === "(") depthParen++;
    else if (ch === ")") {
      depthParen--;
      if (depthParen === 0) {
        const piece = src.slice(start, i).trim();
        if (piece) args.push(piece);
        return { args, end: i };
      }
    } else if (ch === "{") depthBrace++;
    else if (ch === "}") depthBrace--;
    else if (ch === "[") depthBracket++;
    else if (ch === "]") depthBracket--;
    else if (ch === "," && depthParen === 1 && depthBrace === 0 && depthBracket === 0) {
      args.push(src.slice(start, i).trim());
      start = i + 1;
    }
    i++;
  }
  return { args, end: i };
}

/** Extracts static string literal keys from a first-argument expression (literals and ternaries). */
function extractKeysFromExpr(expr) {
  let e = expr.trim();
  // Strip balanced outer parentheses.
  while (e.startsWith("(") && e.endsWith(")")) {
    let depth = 0;
    let balanced = true;
    for (let i = 0; i < e.length - 1; i++) {
      if (e[i] === "(") depth++;
      else if (e[i] === ")") { depth--; if (depth === 0) { balanced = false; break; } }
    }
    if (!balanced) break;
    e = e.slice(1, -1).trim();
  }
  const lit = e.match(/^("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`(?:[^`$\\]|\\.)*`)$/);
  if (lit) return [unescapeLiteral(lit[1].slice(1, -1))];

  // Split top-level ternary `cond ? whenTrue : whenFalse`.
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  let qPos = -1;
  let nestedTernary = 0;
  let colonPos = -1;
  for (let i = 0; i < e.length; i++) {
    const ch = e[i];
    if (ch === '"' || ch === "'" || ch === "`") {
      const quote = ch;
      i++;
      while (i < e.length) {
        if (e[i] === "\\") { i += 2; continue; }
        if (e[i] === quote) break;
        i++;
      }
      continue;
    }
    if (ch === "(") depthParen++;
    else if (ch === ")") depthParen--;
    else if (ch === "{") depthBrace++;
    else if (ch === "}") depthBrace--;
    else if (ch === "[") depthBracket++;
    else if (ch === "]") depthBracket--;
    else if (depthParen === 0 && depthBrace === 0 && depthBracket === 0) {
      if (ch === "?" && e[i + 1] !== "." && e[i + 1] !== "?") {
        if (qPos < 0) qPos = i;
        else nestedTernary++;
      } else if (ch === "?" && e[i + 1] === "?") {
        i++;
      } else if (ch === ":" && qPos >= 0) {
        if (nestedTernary === 0) { colonPos = i; break; }
        nestedTernary--;
      }
    }
  }
  if (qPos >= 0 && colonPos > qPos) {
    return [
      ...extractKeysFromExpr(e.slice(qPos + 1, colonPos)),
      ...extractKeysFromExpr(e.slice(colonPos + 1)),
    ];
  }
  return [];
}

/** Scans a segment of comment-stripped TS/TSX source for `t(...)` / `i18n.t(...)` calls. */
function scanTCalls(clean, start, end, results) {
  let i = start;
  while (i < end) {
    const ch = clean[i];
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i++;
      while (i < end && clean[i] !== "\n") {
        if (clean[i] === "\\") { i += 2; continue; }
        if (clean[i] === quote) { i++; break; }
        i++;
      }
      continue;
    }
    if (ch === "`") {
      i++;
      while (i < end) {
        if (clean[i] === "\\") { i += 2; continue; }
        if (clean[i] === "$" && clean[i + 1] === "{") {
          const exprStart = i + 2;
          let depth = 1;
          let j = exprStart;
          while (j < end && depth > 0) {
            if (clean[j] === '"' || clean[j] === "'") {
              const q = clean[j++];
              while (j < end && clean[j] !== "\n") {
                if (clean[j] === "\\") { j += 2; continue; }
                if (clean[j] === q) { j++; break; }
                j++;
              }
              continue;
            }
            if (clean[j] === "{") depth++;
            else if (clean[j] === "}") depth--;
            j++;
          }
          scanTCalls(clean, exprStart, j - 1, results);
          i = j;
          continue;
        }
        if (clean[i] === "`") { i++; break; }
        i++;
      }
      continue;
    }
    // Match `t(` or `i18n.t(` (not preceded by identifier chars, `.` other than `i18n.`, or `function `).
    if (ch === "t" && clean[i + 1] === "(") {
      const before = clean.slice(Math.max(start, i - 24), i);
      const isI18nDot = /(?:^|[^\w$])i18n\.\s*$/.test(before);
      const isBareIdent = !/[\w$.]\s*$/.test(before) && !/\bfunction\s+$/.test(before);
      if (isI18nDot || isBareIdent) {
        const line = clean.slice(0, i).split("\n").length;
        const { args } = splitCallArgs(clean, i + 1);
        if (args.length > 0) {
          const hasDefault = args.length > 1 && /\bdefaultValue\s*:/.test(args[1]);
          if (!hasDefault) {
            for (const key of extractKeysFromExpr(args[0])) {
              results.push({ key, line });
            }
          }
        }
      }
    }
    i++;
  }
}

/** Extracts static `t("...")` and `i18n.t("...")` calls from a TypeScript/TSX source string. */
export function extractStaticTKeys(tsSrc) {
  const clean = stripComments(tsSrc, { backticks: true });
  const results = [];
  scanTCalls(clean, 0, clean.length, results);
  return results;
}

/** Dynamic translation key namespaces resolved programmatically at runtime rather than via static
 *  `t("...")` literals: Rust `error.rs` bijection, save/engine achievement IDs, keyboard key codes,
 *  derived full game titles, built-in example mods, and backend API error codes. */
export const DYNAMIC_KEY_PATTERNS = [
  /^errors\./,
  /^achievements\./,
  /^keys\./,
  /^games\.full\./,
  /^(?:account|cloud|online)\.errors\./,
];

/** Scans comment-stripped TS/TSX source for string literals and dynamic `t(\`...\${...}\`)` templates. */
function scanTsRefs(clean, start, end, strings, templates) {
  let i = start;
  while (i < end) {
    const ch = clean[i];
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i++;
      const litStart = i;
      while (i < end && clean[i] !== "\n") {
        if (clean[i] === "\\") { i += 2; continue; }
        if (clean[i] === quote) break;
        i++;
      }
      strings.add(unescapeLiteral(clean.slice(litStart, i)));
      if (i < end && clean[i] === quote) i++;
      continue;
    }
    if (ch === "`") {
      const before = clean.slice(Math.max(start, i - 32), i);
      const isTCall = /(?:^|[^\w$.])(?:i18n\.)?t\s*\(\s*$/.test(before);
      i++;
      let tpl = "";
      let hasExpr = false;
      while (i < end) {
        if (clean[i] === "\\") {
          tpl += clean[i + 1] ?? "";
          i += 2;
          continue;
        }
        if (clean[i] === "$" && clean[i + 1] === "{") {
          hasExpr = true;
          tpl += "${}";
          const exprStart = i + 2;
          let depth = 1;
          let j = exprStart;
          while (j < end && depth > 0) {
            if (clean[j] === '"' || clean[j] === "'") {
              const q = clean[j++];
              while (j < end && clean[j] !== "\n") {
                if (clean[j] === "\\") { j += 2; continue; }
                if (clean[j] === q) { j++; break; }
                j++;
              }
              continue;
            }
            if (clean[j] === "`") {
              j++;
              while (j < end) {
                if (clean[j] === "\\") { j += 2; continue; }
                if (clean[j] === "`") { j++; break; }
                j++;
              }
              continue;
            }
            if (clean[j] === "{") depth++;
            else if (clean[j] === "}") depth--;
            j++;
          }
          scanTsRefs(clean, exprStart, j - 1, strings, templates);
          i = j;
          continue;
        }
        if (clean[i] === "`") { i++; break; }
        tpl += clean[i++];
      }
      if (hasExpr && isTCall) templates.push(tpl);
      else if (!hasExpr) strings.add(tpl);
      continue;
    }
    i++;
  }
}

/** Extracts double-quoted string literals from Rust source without mistaking `'a` lifetimes for strings. */
function scanRustStringLiterals(rustSrc, strings) {
  let i = 0;
  while (i < rustSrc.length) {
    const ch = rustSrc[i];
    const next = rustSrc[i + 1];
    if (ch === "/" && next === "/") {
      while (i < rustSrc.length && rustSrc[i] !== "\n") i++;
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < rustSrc.length && !(rustSrc[i] === "*" && rustSrc[i + 1] === "/")) i++;
      i += 2;
      continue;
    }
    if (ch === '"') {
      i++;
      const litStart = i;
      while (i < rustSrc.length && rustSrc[i] !== "\n") {
        if (rustSrc[i] === "\\") { i += 2; continue; }
        if (rustSrc[i] === '"') break;
        i++;
      }
      strings.add(unescapeLiteral(rustSrc.slice(litStart, i)));
      if (i < rustSrc.length && rustSrc[i] === '"') i++;
      continue;
    }
    i++;
  }
}

/** Detects potentially unreferenced keys in `enKeys` across TS/TSX and Rust sources (I18N-33). */
export function findOrphanKeys({
  enKeys,
  tsSources = [],
  rustSources = [],
  dynamicPatterns = DYNAMIC_KEY_PATTERNS,
}) {
  const strings = new Set();
  const templatePatterns = [];

  for (const src of tsSources) {
    const clean = stripComments(src, { backticks: true });
    const tCalls = [];
    scanTCalls(clean, 0, clean.length, tCalls);
    for (const { key } of tCalls) strings.add(key);
    const tpls = [];
    scanTsRefs(clean, 0, clean.length, strings, tpls);
    for (const tpl of tpls) {
      const parts = tpl.split("${}");
      if (parts[0] && /^[a-zA-Z][\w-]*\./.test(parts[0])) {
        const reStr = "^" + parts.map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("[\\w.-]+") + "$";
        templatePatterns.push(new RegExp(reStr));
      }
    }
  }
  for (const src of rustSources) {
    scanRustStringLiterals(src, strings);
  }

  const baseKeys = [...new Set([...enKeys].map((k) => k.replace(plural, "")))];
  return baseKeys
    .filter((k) =>
      !strings.has(k)
      && !templatePatterns.some((re) => re.test(k))
      && !dynamicPatterns.some((re) => re.test(k))
    )
    .sort();
}

/** The lines about a community language: its progress, then with `detail` every text to look at. */
export function communityReport(code, file, enFile, sources, detail = false) {
  const texts = textsOf(file), english = textsOf(enFile), forms = pluralForms(code);
  const { done, missing, unknown, badVariables } = readLanguage(code, texts, english);
  const changed = outdated(code, texts, english, sources ?? {});
  const unrecorded = Object.keys(texts).filter((k) => englishOf(english, k, forms) !== undefined && !sources?.[k]).length;
  const counts = [[missing, "in English"], [changed, "with a new English text"], [badVariables, "with wrong {{variables}}"], [unknown, "no longer used"]]
    .filter(([list]) => list.length).map(([list, what]) => `${list.length} ${what}`);
  const lines = [`${`${code}.json`.padEnd(10)} ${String(done).padStart(3)} %  community, by ${authorsOf(file).join(", ") || "?"}${counts.length ? `: ${counts.join(", ")}` : ""}`];
  if (unrecorded) lines.push(`  ⚠ ${unrecorded} text(s) not recorded yet: npm run i18n:record -- ${code}`);
  if (detail) {
    const wrong = new Set(badVariables);
    const show = (title, keys) => { if (keys.length) lines.push("", `${title} (${keys.length})`, ...keys.flatMap((k) => [`  ${k}`, `    English: ${englishOf(english, k, forms) ?? "—"}`, ...(k in texts ? [`    Now:     ${texts[k]}`] : [])])); };
    show("To translate", missing.filter((k) => !wrong.has(k)));
    show("The English text changed: translate again", changed);
    show("The words between {{ }} must be those of the English text", badVariables);
    show("No longer used: can be deleted", unknown);
  }
  return lines;
}

export function runCheck({ orphans = false, strictOrphans = false, detail = [] } = {}) {
  const indexSrc = readFileSync(join(root, "src", "i18n", "index.ts"), "utf8");
  const fullLanguages = new Set(
    (indexSrc.match(/export\s+const\s+fullLanguages\s*=\s*\[([^\]]*)\]/)?.[1] ?? "")
      .match(/["']([\w-]+)["']/g)?.map((s) => s.slice(1, -1)) ?? ["en", "fr", "it", "ja", "es", "de"]
  );
  const load = (f) => {
    try { return JSON.parse(readFileSync(join(localesDir, f), "utf8")); }
    catch (e) { console.error(`✗ ${f}: invalid JSON (${e.message})`); process.exit(1); }
  };
  const enObj = load("en.json");
  const ref = new Map(leaves(enObj));
  const refPluralBases = new Set([...ref.keys()].filter((k) => plural.test(k)).map((k) => k.replace(plural, "")));
  let errors = 0;

  // 1. Locale parity against en.json
  for (const f of readdirSync(localesDir).filter((f) => f.endsWith(".json") && f !== "en.json").sort()) {
    const code = f.slice(0, -5);
    if (!fullLanguages.has(code)) {
      const sources = join(sourcesDir, f);
      const recorded = existsSync(sources) ? JSON.parse(readFileSync(sources, "utf8")) : undefined;
      for (const line of communityReport(code, load(f), enObj, recorded, detail.includes(code))) console.log(line);
      continue;
    }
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
    for (const k of missing) { console.log(`  ✗ missing: ${k}`); errors++; }
    for (const k of extra) { console.log(`  ✗ extra: ${k}`); errors++; }
    for (const k of badVars) {
      const rv = ref.get(k) ?? ref.get(`${k.replace(plural, "")}_other`);
      console.log(`  ✗ different variables: ${k} (English: ${vars(rv) || "none"})`);
      errors++;
    }
  }

  // 2. Rust error.rs MESSAGES <-> en.json errors.* bijection + fail("...") coverage
  const errorRsPath = join(root, "src-tauri", "src", "error.rs");
  const errorEntries = parseErrorMessages(readFileSync(errorRsPath, "utf8"));
  const seenCodes = new Set();
  for (const [code, text] of errorEntries) {
    if (seenCodes.has(code)) {
      console.log(`  ✗ duplicate error code in error.rs MESSAGES: ${code}`);
      errors++;
      continue;
    }
    seenCodes.add(code);
    const fullKey = `errors.${code}`;
    const want = text.replace(/\{/g, "{{").replace(/\}/g, "}}");
    if (!ref.has(fullKey)) {
      console.log(`  ✗ error.rs code absent from en.json: ${fullKey}`);
      errors++;
    } else if (ref.get(fullKey) !== want) {
      console.log(`  ✗ error.rs text differs from en.json for ${fullKey}`);
      errors++;
    }
  }
  for (const k of ref.keys()) {
    if (!k.startsWith("errors.")) continue;
    const code = k.slice("errors.".length);
    if (!seenCodes.has(code)) {
      console.log(`  ✗ en.json key absent from error.rs MESSAGES: ${k}`);
      errors++;
    }
  }
  const rustFiles = walkFiles(join(root, "src-tauri", "src"), [".rs"]);
  const rustSources = [];
  let failCalls = 0;
  for (const file of rustFiles) {
    const src = readFileSync(file, "utf8");
    rustSources.push(src);
    for (const { code, line } of extractRustFailCodes(src)) {
      failCalls++;
      if (!seenCodes.has(code)) {
        console.log(`  ✗ ${relative(root, file)}:${line}: fail("${code}") not declared in error.rs MESSAGES`);
        errors++;
      }
    }
  }

  // 3. Static t("...") / i18n.t("...") calls in src/**/*.{ts,tsx} -> en.json
  const tsFiles = walkFiles(join(root, "src"), [".ts", ".tsx"]);
  const tsSources = [];
  let checkedTKeys = 0;
  for (const file of tsFiles) {
    const src = readFileSync(file, "utf8");
    tsSources.push(src);
    for (const { key, line } of extractStaticTKeys(src)) {
      checkedTKeys++;
      if (!ref.has(key) && !refPluralBases.has(key)) {
        console.log(`  ✗ ${relative(root, file)}:${line}: unknown translation key "${key}"`);
        errors++;
      }
    }
  }

  console.log(`error.rs   ${seenCodes.size} codes synced with en.json (${failCalls} Rust fail() calls checked)`);
  console.log(`src/       ${checkedTKeys} static t(...) keys resolved in en.json`);

  // 4. Optional orphan key report (--orphans / --strict-orphans, I18N-33)
  if (orphans || strictOrphans) {
    const unused = findOrphanKeys({ enKeys: ref.keys(), tsSources, rustSources });
    console.log(`orphans    ${unused.length} potentially unused key(s) in en.json`);
    for (const k of unused) {
      console.log(`  ${strictOrphans ? "✗" : "⚠"} potentially unused: ${k}`);
      if (strictOrphans) errors++;
    }
  }

  if (errors) { console.error(`\n${errors} error(s).`); process.exit(1); }
  console.log("\nTranslations are valid.");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = new Set(process.argv.slice(2));
  runCheck({ orphans: args.has("--orphans"), strictOrphans: args.has("--strict-orphans"), detail: [...args].filter((a) => !a.startsWith("--")) });
}
