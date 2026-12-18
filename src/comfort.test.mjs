// Automated unit tests for Launcher Comfort, Keyboard/Gamepad Polish, Accessibility & Performance
// (Gallery, Achievements, Mods, Settings, Dialogs, SaveEditor, MusicMenu).
// Uses Node 22 built-in `node:test` + `typescript` transpiler hook so real functions exported from
// `src/**/*.tsx` execute directly without extra test-runner dependencies.
import test, { describe } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { registerHooks } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const srcDir = import.meta.dirname;
const root = join(srcDir, "..");

// Minimal browser/Tauri globals required when importing TSX modules in Node.
globalThis.window ??= {
  addEventListener() {},
  removeEventListener() {},
  dispatchEvent() { return true; },
  setInterval: globalThis.setInterval.bind(globalThis),
  clearInterval: globalThis.clearInterval.bind(globalThis),
  open() {},
  screen: { width: 1920, height: 1080 },
};
globalThis.location ??= { search: "", hash: "" };
if (typeof globalThis.navigator === "undefined") {
  Object.defineProperty(globalThis, "navigator", {
    configurable: true,
    value: { getGamepads: () => [], userAgent: "Mozilla/5.0 (X11; Linux x86_64)", languages: ["en-US"], language: "en-US" },
  });
}

const STUBS = {
  "comfort-stub:react": `
    export const useState = (init) => [typeof init === "function" ? init() : init, () => {}];
    export const useEffect = () => {};
    export const useCallback = (fn) => fn;
    export const useRef = (v) => ({ current: v });
    export const useMemo = (fn) => fn();
    export const useId = () => ":r0:";
    export const useSyncExternalStore = (_sub, get) => get();
  `,
  "comfort-stub:react-jsx": `
    export const Fragment = Symbol("Fragment");
    export const jsx = (type, props) => ({ type, props });
    export const jsxs = (type, props) => ({ type, props });
  `,
  "comfort-stub:react-dom": `export const createPortal = (node) => node;`,
  "comfort-stub:react-i18next": `export const useTranslation = () => ({ t: (k) => k, i18n: { language: "en" } });`,
  "comfort-stub:i18next": `export default { t: (k) => k };`,
  "comfort-stub:i18n": `export const languages = () => []; export const setLanguage = () => {}; export default { t: (k) => k };`,
  "comfort-stub:tauri-core": `export const invoke = async () => null; export const convertFileSrc = (p) => "asset://" + p;`,
  "comfort-stub:tauri-event": `export const listen = async () => () => {};`,
  "comfort-stub:tauri-window": `export const getCurrentWindow = () => ({ minimize() {}, toggleMaximize() {}, close() {}, startDragging() {} });`,
  "comfort-stub:tauri-dialog": `export const open = async () => null; export const save = async () => null;`,
  "comfort-stub:asset": `export default "stub-asset";`,
};

const EXACT_STUBS = new Map([
  ["react", "comfort-stub:react"],
  ["react/jsx-runtime", "comfort-stub:react-jsx"],
  ["react-dom", "comfort-stub:react-dom"],
  ["react-i18next", "comfort-stub:react-i18next"],
  ["i18next", "comfort-stub:i18next"],
  ["@tauri-apps/api/core", "comfort-stub:tauri-core"],
  ["@tauri-apps/api/event", "comfort-stub:tauri-event"],
  ["@tauri-apps/api/window", "comfort-stub:tauri-window"],
  ["@tauri-apps/plugin-dialog", "comfort-stub:tauri-dialog"],
]);

const i18nEntry = join(srcDir, "i18n", "index.ts");

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (EXACT_STUBS.has(specifier)) {
      return { url: EXACT_STUBS.get(specifier), shortCircuit: true };
    }
    if (/\.(webp|png|jpg|svg|css|json)$/.test(specifier)) {
      return { url: "comfort-stub:asset", shortCircuit: true };
    }
    if (specifier.startsWith(".") && context.parentURL?.startsWith("file:")) {
      const baseDir = dirname(fileURLToPath(context.parentURL));
      const basePath = resolve(baseDir, specifier);
      const candidates = [basePath, `${basePath}.ts`, `${basePath}.tsx`, join(basePath, "index.ts"), join(basePath, "index.tsx")];
      for (const candidate of candidates) {
        if (existsSync(candidate) && statSync(candidate).isFile()) {
          if (candidate === i18nEntry) return { url: "comfort-stub:i18n", shortCircuit: true };
          return { url: pathToFileURL(candidate).href, shortCircuit: true };
        }
      }
    }
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url in STUBS) {
      return { format: "module", shortCircuit: true, source: STUBS[url] };
    }
    if (url.startsWith("file:") && (url.endsWith(".ts") || url.endsWith(".tsx"))) {
      const raw = readFileSync(fileURLToPath(url), "utf8");
      const out = ts.transpileModule(raw, {
        fileName: fileURLToPath(url),
        compilerOptions: {
          module: ts.ModuleKind.ESNext,
          target: ts.ScriptTarget.ES2022,
          jsx: ts.JsxEmit.ReactJSX,
        },
      });
      return { format: "module", shortCircuit: true, source: out.outputText };
    }
    return nextLoad(url, context);
  },
});

const dialogs = await import("./components/Dialogs.tsx");
const gallery = await import("./pages/Gallery.tsx");
const achievementsPage = await import("./pages/Achievements.tsx");
const achievementsData = await import("./data/achievements.ts");
const modsPage = await import("./pages/Mods.tsx");
const settingsPage = await import("./pages/Settings.tsx");

// ---------- 1. Gallery lightbox navigation, zoom, pan & focus return ----------

describe("Gallery comfort helpers and lightbox UX", () => {
  test("nextShotIndex wraps cleanly in both directions and handles invalid/empty inputs", () => {
    assert.equal(gallery.nextShotIndex(0, 1, 5), 1);
    assert.equal(gallery.nextShotIndex(4, 1, 5), 0);
    assert.equal(gallery.nextShotIndex(0, -1, 5), 4);
    assert.equal(gallery.nextShotIndex(2, -1, 5), 1);
    assert.equal(gallery.nextShotIndex(-1, 1, 3), 1);
    assert.equal(gallery.nextShotIndex(0, 1, 1), 0);
    assert.equal(gallery.nextShotIndex(0, 1, 0), -1);
  });

  test("toggleZoomLevel switches between fit (1x) and zoomed (2x) and clampPercent bounds pan coordinates", () => {
    assert.equal(gallery.toggleZoomLevel(1), 2);
    assert.equal(gallery.toggleZoomLevel(2), 1);
    assert.equal(gallery.toggleZoomLevel(1.5), 1);
    assert.equal(gallery.clampPercent(-12), 0);
    assert.equal(gallery.clampPercent(145), 100);
    assert.equal(gallery.clampPercent(42.5), 42.5);
    assert.equal(gallery.clampPercent(Number.NaN), 50);
  });

  test("Gallery.tsx wires lightbox ArrowLeft/ArrowRight/Home/End, zoom toggle, info footer, and focus return", () => {
    const src = readFileSync(join(srcDir, "pages", "Gallery.tsx"), "utf8");
    assert.ok(src.includes("useDialogFocus(lightboxRef"), "lightbox must trap Tab focus");
    assert.ok(src.includes("useDialogFocus(binRef, binOpen)"), "deleted screenshots modal must trap Tab focus");
    assert.ok(src.includes("wasLargeRef.current && !large"), "closing lightbox must return focus to active thumbnail");
    assert.ok(src.includes('e.key === "ArrowLeft" || e.key === "ArrowRight"'), "lightbox must handle Left/Right keyboard nav");
    assert.ok(src.includes('e.key === "Home"') && src.includes('e.key === "End"'), "lightbox must handle Home/End jump");
    assert.ok(src.includes("shot-viewport") && src.includes("shot-zoom"), "lightbox must expose smooth zoom UI");
    assert.ok(src.includes("shot-file") && src.includes("shot-pos"), "lightbox must show info footer and counter pill");
  });
});

// ---------- 2. Achievements points, dual-layer summary & filter polish ----------

describe("Achievements points summary, visual hierarchy, and keyboard filters", () => {
  test("achievementPoints totals match canonical Recomp Achievements catalogs (IE1=385, IE2=410, IE3=100)", () => {
    const ie1List = achievementsData.achievementsFor(undefined, "ie1");
    const ie2List = achievementsData.achievementsFor(undefined, "ie2");
    const ie3List = achievementsData.achievementsFor(undefined, "ie3");
    assert.equal(achievementsPage.summarizeAchievements(ie1List, "ie1").totalPoints, 385);
    assert.equal(achievementsPage.summarizeAchievements(ie2List, "ie2").totalPoints, 410);
    assert.equal(achievementsPage.summarizeAchievements(ie3List, "ie3").totalPoints, 100);
    assert.equal(achievementsPage.achievementPoints("chapter_10", "ie1"), 50);
    assert.equal(achievementsPage.achievementPoints("chapter_10", "ie2"), 25);
    assert.equal(achievementsPage.achievementPoints("story_finished", "ie2"), 50);
  });

  test("summarizeAchievements accurately counts unlocked, in-progress, locked, earned points, and partial progress share", () => {
    const sample = [
      { id: "first_save", icon: "save", progress: 1 },     // 5 pts unlocked
      { id: "chapter_02", icon: "flag", progress: 1 },     // 5 pts unlocked
      { id: "level_25", icon: "bolt", progress: 0.5 },     // 10 pts in progress
      { id: "story_finished", icon: "trophy", progress: 0 }, // 50 pts locked
    ];
    const sum = achievementsPage.summarizeAchievements(sample, "ie2");
    assert.equal(sum.total, 4);
    assert.equal(sum.unlocked, 2);
    assert.equal(sum.inProgress, 1);
    assert.equal(sum.locked, 1);
    assert.equal(sum.pct, 50);
    assert.equal(sum.earnedPoints, 10);
    assert.equal(sum.totalPoints, 70);
    assert.equal(sum.unlockedShare, 0.5);
    assert.ok(sum.activeShare > sum.unlockedShare && sum.activeShare <= 1);

    const empty = achievementsPage.summarizeAchievements([], "ie3");
    assert.equal(empty.total, 0);
    assert.equal(empty.pct, 0);
    assert.equal(empty.earnedPoints, 0);
    assert.equal(empty.totalPoints, 0);
  });

  test("Achievements.tsx wires tablist arrow navigation, filter counts, points readout, and empty filter fallback", () => {
    const src = readFileSync(join(srcDir, "pages", "Achievements.tsx"), "utf8");
    assert.ok(src.includes('role="tablist"'), "filter bar must expose tablist semantics");
    assert.ok(src.includes('role="progressbar"'), "progress bar must expose progressbar semantics");
    assert.ok(src.includes("ach-pts") && src.includes("ach-pt"), "summary and cards must display canonical points");
    assert.ok(src.includes("<Empty"), "empty filtered views must render a clean Empty fallback");
    assert.ok(src.includes("onFiltersKeyDown") && src.includes("onGridKeyDown"), "keyboard filter and grid scrolling must be wired");
  });
});

// ---------- 3. Mods reorder shortcuts & conflict clarity ----------

describe("Mods reorder shortcuts and conflict visibility", () => {
  const sampleMods = [
    {
      id: "wide", name: "Widescreen", description: "Wide", version: "1.0", enabled: true, author: "A",
      conflicts: [{ id: "fast", name: "Fast", files: ["a.bin", "b.bin"], count: 2, wins: false }],
    },
    {
      id: "fast", name: "Fast", description: "Fast", version: "1.0", enabled: true, author: "B",
      conflicts: [{ id: "wide", name: "Widescreen", files: ["a.bin", "b.bin"], count: 2, wins: true }],
    },
    { id: "hdfont", name: "HD Font", description: "Font", version: "0.4", enabled: false, author: "C" },
  ];

  test("canMoveModInOrder checks enabled load-order boundaries accurately", () => {
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "wide", -1), false);
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "wide", 1), true);
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "fast", -1), true);
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "fast", 1), false);
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "hdfont", -1), false);
    assert.equal(modsPage.canMoveModInOrder(sampleMods, "hdfont", 1), false);
    assert.equal(modsPage.canMoveModInOrder([sampleMods[0]], "wide", 1), false);
  });

  test("countConflictingMods and totalConflictFiles aggregate conflict counts", () => {
    assert.equal(modsPage.countConflictingMods(sampleMods), 2);
    assert.equal(modsPage.totalConflictFiles(sampleMods[0]), 2);
    assert.equal(modsPage.totalConflictFiles(sampleMods[2]), 0);
  });

  test("Mods.tsx wires Alt+ArrowUp/Down reorder, conflict wins/loses hierarchy, and quick jump actions", () => {
    const src = readFileSync(join(srcDir, "pages", "Mods.tsx"), "utf8");
    assert.ok(src.includes('e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")'), "Alt+Up/Down keyboard reorder must be wired");
    assert.ok(src.includes('e.key === "[" || e.key === "]"'), "[ / ] keyboard reorder must be wired");
    assert.ok(src.includes("mod-conflict-pill"), "header must summarize conflicting mods");
    assert.ok(src.includes('c.wins ? "wins" : "loses"'), "conflict cards must distinguish winning vs overridden mods");
    assert.ok(src.includes("conflict-jump"), "conflict cards must let players jump directly to conflicting mod");
  });
});

// ---------- 4. Settings section navigation & DS/3DS controls ----------

describe("Settings section jump focus, sidebar navigation, and compact diagrams", () => {
  const ids = ["display", "controls", "saves", "language", "launcher", "updates", "folders", "advanced", "about", "credits"];

  test("nextSettingsSection handles ArrowDown, ArrowUp, wrap-around, Home, End, and empty lists", () => {
    assert.equal(settingsPage.nextSettingsSection(ids, "display", "ArrowDown"), "controls");
    assert.equal(settingsPage.nextSettingsSection(ids, "display", "ArrowUp"), "credits");
    assert.equal(settingsPage.nextSettingsSection(ids, "credits", "ArrowDown"), "display");
    assert.equal(settingsPage.nextSettingsSection(ids, "saves", "Home"), "display");
    assert.equal(settingsPage.nextSettingsSection(ids, "saves", "End"), "credits");
    assert.equal(settingsPage.nextSettingsSection(ids, "saves", "Enter"), null);
    assert.equal(settingsPage.nextSettingsSection([], "display", "ArrowDown"), null);
  });

  test("Settings.tsx resets scroll on section switch, focuses options on Search jump, and wires PageUp/PageDown", () => {
    const src = readFileSync(join(srcDir, "pages", "Settings.tsx"), "utf8");
    assert.ok(src.includes("optsRef.current.scrollTop = 0"), "switching section must reset options scroll position");
    assert.ok(src.includes("if (!open) return;"), "Search section jump must move focus cleanly");
    assert.ok(src.includes('role="tablist" aria-orientation="vertical"'), "Settings sidebar must expose vertical tablist semantics");
    assert.ok(src.includes('e.key === "PageDown"') && src.includes('e.key === "PageUp"'), "Settings must support PageUp/PageDown scrolling");
    assert.ok(src.includes("<Binder settings={g} onChange={save} is3ds={ctr} />"), "Settings must render both DS and 3DS controls diagrams");
  });
});

// ---------- 5. Dialogs, SaveEditor & MusicMenu focus trap & compact CSS ----------

describe("Dialogs, SaveEditor, and MusicMenu focus trap and compact layout guards", () => {
  test("nextTabTarget wraps forward and backward across focusable elements", () => {
    class FakeEl {
      constructor(id) { this.id = id; }
    }
    globalThis.HTMLElement ??= FakeEl;
    const a = new globalThis.HTMLElement();
    const b = new globalThis.HTMLElement();
    const c = new globalThis.HTMLElement();
    const list = [a, b, c];
    assert.equal(dialogs.nextTabTarget(list, a, false), b);
    assert.equal(dialogs.nextTabTarget(list, c, false), a);
    assert.equal(dialogs.nextTabTarget(list, a, true), c);
    assert.equal(dialogs.nextTabTarget(list, b, true), a);
    assert.equal(dialogs.nextTabTarget(list, null, false), a);
    assert.equal(dialogs.nextTabTarget(list, null, true), c);
    assert.equal(dialogs.nextTabTarget([], a, false), null);
  });

  test("Dialogs, MusicMenu, SaveEditor, and stylesheets wire focus trapping, ARIA, and compact 640px safety", () => {
    const dialogsSrc = readFileSync(join(srcDir, "components", "Dialogs.tsx"), "utf8");
    const musicSrc = readFileSync(join(srcDir, "components", "MusicMenu.tsx"), "utf8");
    const saveEditSrc = readFileSync(join(srcDir, "components", "SaveEditor.tsx"), "utf8");
    const comfortCss = readFileSync(join(srcDir, "styles", "comfort.css"), "utf8");
    const saveEditCss = readFileSync(join(srcDir, "styles", "save-edit.css"), "utf8");

    assert.ok(dialogsSrc.includes("export function useDialogFocus"), "Dialogs.tsx must export useDialogFocus");
    assert.ok(dialogsSrc.includes('aria-live={note.error ? "assertive" : "polite"}'), "Toast must set aria-live");
    assert.ok(dialogsSrc.includes("danger && btns.length > 1 ? btns[1] : btns[0]"), "Danger Confirm must focus Cancel safely");
    assert.ok(dialogsSrc.includes('e.key === "Enter" || e.key === " "'), "BugReport screenshot dropzone must activate via keyboard");

    assert.ok(musicSrc.includes("useDialogFocus(menuRef"), "MusicMenu must trap focus and restore on close");
    assert.ok(musicSrc.includes("aria-valuetext"), "MusicMenu range sliders must expose aria-valuetext");
    assert.ok(musicSrc.includes("onQueueKeyDown"), "MusicMenu queue must support ArrowUp/ArrowDown navigation");

    assert.ok(saveEditSrc.includes("useDialogFocus(box, true)"), "SaveEditor must trap focus and restore on close");
    assert.ok(saveEditSrc.includes("aria-invalid={!ok}"), "SaveEditor numeric inputs must set aria-invalid");
    assert.ok(saveEditSrc.includes('e.key.toLowerCase() === "s"'), "SaveEditor must support Ctrl+S / Cmd+S");

    assert.ok(comfortCss.includes("@media (max-height: 660px)"), "comfort.css must cap modal height on compact viewports");
    assert.ok(comfortCss.includes("@media (prefers-reduced-motion: reduce)"), "comfort.css must honor reduced motion");
    assert.ok(saveEditCss.includes("@media (max-height: 660px)"), "save-edit.css must keep SaveEditor above footer at 640px height");
    assert.ok(!existsSync(join(root, "src", "styles", "comfort.css.bak")));
  });
});
