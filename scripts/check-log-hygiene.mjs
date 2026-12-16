// Log hygiene check (roadmap 2.3.e, LCH-I-07; AGENTS.md §6 RecompLauncher Troubleshoot rule):
// Normal status/info log lines must not contain words like "missing", "not found", "error", or
// "failed", because RecompLauncher's Troubleshoot page scans logs for those words and flags them
// as a fault. Reserve those words for real error paths only.
// Zero external dependencies (Node built-ins only). Exit code 1 on violations.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";

const root = join(import.meta.dirname, "..");

/** Trigger vocabulary scanned by RecompLauncher Troubleshoot. */
export const TRIGGER_RE = /\b(missing|not found|error|failed)\b/i;

function walkFiles(dir, exts, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) walkFiles(full, exts, out);
    else if (exts.some((ext) => name.endsWith(ext))) out.push(full);
  }
  return out.sort();
}

/** Strips #[cfg(test)] items from Rust source (preserving line numbers) so test fixtures do not trigger. */
function maskCfgTest(src) {
  const lines = src.split("\n");
  const out = [...lines];
  let i = 0;
  while (i < lines.length) {
    if (/^\s*#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]/.test(lines[i])) {
      out[i] = "";
      let depth = 0;
      let sawBrace = false;
      i++;
      while (i < lines.length) {
        const line = lines[i];
        out[i] = "";
        for (let k = 0; k < line.length; k++) {
          const ch = line[k];
          if (ch === "/" && line[k + 1] === "/") break;
          if (ch === '"') {
            k++;
            while (k < line.length && line[k] !== '"') {
              if (line[k] === "\\") k++;
              k++;
            }
            continue;
          }
          if (ch === "{") { depth++; sawBrace = true; }
          else if (ch === "}") depth--;
        }
        i++;
        if (sawBrace && depth <= 0) break;
        if (!sawBrace && /;\s*$/.test(line)) break;
      }
      continue;
    }
    i++;
  }
  return out.join("\n");
}

/** Extracts string literal text from a call expression, removing `{...}` format placeholders. */
function extractFormatText(snippet) {
  const chunks = [];
  let i = 0;
  while (i < snippet.length) {
    const ch = snippet[i];
    if (ch === "/" && snippet[i + 1] === "/") {
      while (i < snippet.length && snippet[i] !== "\n") i++;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === "`") {
      const quote = ch;
      let lit = "";
      i++;
      while (i < snippet.length) {
        if (snippet[i] === "\\") { lit += snippet[i + 1] ?? ""; i += 2; continue; }
        if (snippet[i] === quote) { i++; break; }
        lit += snippet[i++];
      }
      // Strip Rust `{var}` / `{var:?}` and JS `${expr}` placeholders so variable names don't trigger.
      chunks.push(lit.replace(/\$\{[^}]*\}/g, " ").replace(/\{[^}]*\}/g, " "));
      continue;
    }
    i++;
  }
  return chunks.join(" ");
}

/** Reads a balanced `(...)` slice starting at the opening paren index. */
function sliceBalancedParens(src, openIdx) {
  let depth = 0;
  let i = openIdx;
  while (i < src.length) {
    const ch = src[i];
    if (ch === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === "`") {
      const quote = ch;
      i++;
      while (i < src.length) {
        if (src[i] === "\\") { i += 2; continue; }
        if (src[i] === quote) { i++; break; }
        i++;
      }
      continue;
    }
    if (ch === "(") depth++;
    else if (ch === ")") {
      depth--;
      if (depth === 0) return { text: src.slice(openIdx, i + 1), end: i + 1 };
    }
    i++;
  }
  return { text: src.slice(openIdx), end: src.length };
}

/** Checks whether a Rust log call sits in an explicit error or crash path. */
function isRustErrorPath(lines, lineIdx, endLineIdx) {
  const line = lines[lineIdx] ?? "";
  if (/\/\/\s*log-hygiene:\s*ok\b/i.test(line)) return true;
  const prev = lines.slice(Math.max(0, lineIdx - 6), lineIdx + 1).join("\n");
  const next = lines.slice(endLineIdx, Math.min(lines.length, endLineIdx + 3)).join("\n");
  if (/\breturn\s+(?:Err\s*\(|EXIT_[A-Z_]+)/.test(next)) return true;
  if (/\bstd::process::exit\s*\(\s*[1-9]/.test(next)) return true;
  if (/\.is_err\(\)|\bErr\s*\([^)]*\)\s*=>|\bif\s+let\s+Err\s*\(|\bmap_err\s*\(/.test(prev)) return true;
  if (/\bconnect_web_process_terminated\b/.test(prev)) return true;
  return false;
}

/** Scans a Rust source file for normal log statements containing Troubleshoot trigger words. */
export function scanRustSource(src, file = "<memory>") {
  const masked = maskCfgTest(src);
  const lines = masked.split("\n");
  const findings = [];
  const callRe = /\b(?:eprintln!|println!|startup_log|prepare::log|log)\s*\(/g;
  let m;
  while ((m = callRe.exec(masked)) !== null) {
    const startIdx = m.index;
    const lineIdx = masked.slice(0, startIdx).split("\n").length - 1;
    // Skip lines where the match occurs inside a line comment.
    const lineStart = masked.lastIndexOf("\n", startIdx) + 1;
    if (masked.slice(lineStart, startIdx).includes("//")) continue;
    // For bare `log(`, ignore function definitions (`fn log(`) and unrelated methods (`.log(`).
    if (m[0].startsWith("log")) {
      const before = masked.slice(Math.max(0, startIdx - 12), startIdx);
      if (/\bfn\s+$/.test(before) || /[.:]$/.test(before)) continue;
    }
    const openIdx = startIdx + m[0].length - 1;
    const { text, end } = sliceBalancedParens(masked, openIdx);
    const endLineIdx = masked.slice(0, end).split("\n").length - 1;
    const literalText = extractFormatText(text);
    const hit = literalText.match(TRIGGER_RE);
    if (!hit) continue;
    if (isRustErrorPath(lines, lineIdx, endLineIdx)) continue;
    findings.push({
      file,
      line: lineIdx + 1,
      word: hit[1],
      snippet: lines[lineIdx].trim(),
    });
  }
  return findings;
}

/** Scans a TS/TSX source file for normal console.log/info/debug lines containing trigger words. */
export function scanTsSource(src, file = "<memory>") {
  const lines = src.split("\n");
  const findings = [];
  const callRe = /\bconsole\.(?:log|info|debug)\s*\(/g;
  let m;
  while ((m = callRe.exec(src)) !== null) {
    const startIdx = m.index;
    const lineIdx = src.slice(0, startIdx).split("\n").length - 1;
    const lineStart = src.lastIndexOf("\n", startIdx) + 1;
    if (src.slice(lineStart, startIdx).includes("//")) continue;
    if (/\/\/\s*log-hygiene:\s*ok\b/i.test(lines[lineIdx] ?? "")) continue;
    const openIdx = startIdx + m[0].length - 1;
    const { text } = sliceBalancedParens(src, openIdx);
    const literalText = extractFormatText(text);
    const hit = literalText.match(TRIGGER_RE);
    if (!hit) continue;
    findings.push({
      file,
      line: lineIdx + 1,
      word: hit[1],
      snippet: lines[lineIdx].trim(),
    });
  }
  return findings;
}

export function runCheck() {
  const rustFiles = walkFiles(join(root, "src-tauri", "src"), [".rs"]);
  const tsFiles = walkFiles(join(root, "src"), [".ts", ".tsx"]);
  const findings = [];
  for (const f of rustFiles) {
    findings.push(...scanRustSource(readFileSync(f, "utf8"), relative(root, f)));
  }
  for (const f of tsFiles) {
    findings.push(...scanTsSource(readFileSync(f, "utf8"), relative(root, f)));
  }
  if (findings.length) {
    for (const f of findings) {
      console.error(`✗ ${f.file}:${f.line}: normal log contains Troubleshoot keyword "${f.word}": ${f.snippet}`);
    }
    console.error(`\n${findings.length} log hygiene issue(s).`);
    process.exit(1);
  }
  console.log(`Log hygiene: clean (${rustFiles.length} Rust files, ${tsFiles.length} TS/TSX files).`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  runCheck();
}
