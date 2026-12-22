// Automated unit tests for Launcher Comfort, Keyboard/Gamepad Polish, Accessibility & Performance
// (Gallery, Achievements, Mods, Settings, Dialogs, SaveEditor, MusicMenu).
// Uses Node 22 built-in `node:test` + `typescript` transpiler hook so real functions exported from
// `src/**/*.tsx` execute directly without extra test-runner dependencies.
import test, { describe } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { registerHooks } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const srcDir = import.meta.dirname;

/** The text of source files, or of every file of a folder: a page split in several files is one page. */
function sources(...paths) {
  return paths.flatMap((p) => {
    const full = join(srcDir, p);
    return statSync(full).isDirectory() ? readdirSync(full).sort().map((f) => readFileSync(join(full, f), "utf8")) : [readFileSync(full, "utf8")];
  }).join("\n");
}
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
    export const createContext = (value) => ({ Provider: ({ children }) => children, _value: value });
    export const useContext = (ctx) => ctx._value;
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
const settingsPage = await import("./pages/settings/sections.ts");
const scaleLib = await import("./lib/scale.ts");
const saveEditData = await import("./data/saveEdit.ts");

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
  test("achievementPoints totals match canonical Recomp Achievements catalogs (IE1=385, IE2=410, IE3=335)", () => {
    const ie1List = achievementsData.achievementsFor(undefined, "ie1");
    const ie2List = achievementsData.achievementsFor(undefined, "ie2");
    const ie3List = achievementsData.achievementsFor(undefined, "ie3");
    assert.equal(ie3List.length, 20);
    assert.equal(achievementsPage.summarizeAchievements(ie1List, "ie1").totalPoints, 385);
    assert.equal(achievementsPage.summarizeAchievements(ie2List, "ie2").totalPoints, 410);
    assert.equal(achievementsPage.summarizeAchievements(ie3List, "ie3").totalPoints, 335);
    assert.equal(achievementsPage.achievementPoints("chapter_10", "ie1"), 50);
    assert.equal(achievementsPage.achievementPoints("chapter_10", "ie2"), 25);
    assert.equal(achievementsPage.achievementPoints("story_finished", "ie2"), 50);
    assert.equal(achievementsPage.achievementPoints("first_4v4_win", "ie3"), 15);
    assert.equal(achievementsPage.achievementPoints("first_11v11_win", "ie3"), 20);
    assert.equal(achievementsPage.achievementPoints("chapter_02", "ie3"), 15);
    assert.equal(achievementsPage.achievementPoints("chapter_05", "ie3"), 20);
    assert.equal(achievementsPage.achievementPoints("chapter_09", "ie3"), 25);
    assert.equal(achievementsPage.achievementPoints("story_finished", "ie3"), 25);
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
  const ids = ["display", "controls", "saves", "launcher", "accessibility", "advanced", "credits"];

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
    const src = sources("pages/Settings.tsx", "pages/settings");
    assert.ok(src.includes("optsRef.current.scrollTop = 0"), "switching section must reset options scroll position");
    assert.ok(src.includes("if (!open) return;"), "Search section jump must move focus cleanly");
    assert.ok(src.includes('role="tablist" aria-orientation="vertical"'), "Settings sidebar must expose vertical tablist semantics");
    assert.ok(src.includes('e.key === "PageDown"') && src.includes('e.key === "PageUp"'), "Settings must support PageUp/PageDown scrolling");
    assert.ok(src.includes("<Binder settings={g} onChange={save} is3ds={ctr} online={multi} />"), "Settings must render both DS and 3DS controls diagrams");
  });

  test("rendererApis excludes d3d12 on 3DS Windows, keeps d3d12 for DS and metal on macOS, and falls back legacy 3DS d3d12 to auto", () => {
    const winUa = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
    const macUa = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
    const linuxUa = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36";
    assert.deepEqual(scaleLib.rendererApis(winUa, false), ["auto", "d3d11", "d3d12", "vulkan", "opengl"]);
    assert.deepEqual(scaleLib.rendererApis(winUa, true), ["auto", "d3d11", "vulkan", "opengl"]);
    assert.deepEqual(scaleLib.rendererApis(macUa, true), ["auto", "metal", "vulkan", "opengl"]);
    assert.deepEqual(scaleLib.rendererApis(linuxUa, true), ["auto", "vulkan", "opengl"]);
    assert.equal(scaleLib.effectiveRendererApi("d3d12", true), "auto");
    assert.equal(scaleLib.effectiveRendererApi("d3d12", false), "d3d12");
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
    const comfortCss = ["compact", "base"].map((f) => readFileSync(join(srcDir, "styles", `${f}.css`), "utf8")).join("\n");
    const saveEditCss = readFileSync(join(srcDir, "styles", "save-edit.css"), "utf8");

    assert.ok(dialogsSrc.includes("export function useDialogFocus"), "Dialogs.tsx must export useDialogFocus");
    assert.ok(dialogsSrc.includes('aria-live={note.error ? "assertive" : "polite"}'), "Toast must set aria-live");
    assert.ok(dialogsSrc.includes("(danger || safe) && btns.length > 1 ? btns[1] : btns[0]"), "Danger Confirm must focus Cancel safely");
    assert.ok(dialogsSrc.includes('e.key === "Enter" || e.key === " "'), "BugReport screenshot dropzone must activate via keyboard");

    assert.ok(musicSrc.includes("useDialogFocus(menuRef"), "MusicMenu must trap focus and restore on close");
    assert.ok(musicSrc.includes("aria-valuetext"), "MusicMenu range sliders must expose aria-valuetext");
    assert.ok(musicSrc.includes("onQueueKeyDown"), "MusicMenu queue must support ArrowUp/ArrowDown navigation");

    assert.ok(saveEditSrc.includes("useDialogFocus(box, true)"), "SaveEditor must trap focus and restore on close");
    assert.ok(saveEditSrc.includes("aria-invalid={!ok}"), "SaveEditor numeric inputs must set aria-invalid");
    assert.ok(saveEditSrc.includes('e.key.toLowerCase() === "s"'), "SaveEditor must support Ctrl+S / Cmd+S");

    assert.ok(comfortCss.includes("@media (max-height: 660px)"), "compact.css must cap modal height on compact viewports");
    assert.ok(comfortCss.includes("@media (prefers-reduced-motion: reduce)"), "base.css must honor reduced motion");
    assert.ok(saveEditCss.includes("@media (max-height: 660px)"), "save-edit.css must keep SaveEditor above footer at 640px height");
  });
});

// ---------- 6. SaveEditor 6-technique state, diff, filtering, serialization & UI guards ----------

describe("SaveEditor 6-technique state, diff, filtering, and serialization", () => {
  const sampleCatalog = [
    [143, "Tornade de Feu", "shoot"],
    [146, "Main Céleste", "catch"],
    [162, "Main Magique", "catch"],
    [180, "Dribble Rafale", "dribble"],
    [215, "Muraille Géante", "block"],
    [265, "Blizzard Éternel", "shoot"],
    [310, "Économies", "skill"],
    [400, "ゴッドハンド", "catch"],
  ];

  const makeView = (game = "ie2") => ({
    game,
    editable: true,
    checked: true,
    money: 5000,
    friendship: 600,
    teamLevel: 24,
    named: true,
    items: [{ id: 1, count: 5, name: "Eau minérale", kind: "drink", locked: false }],
    catalog: [[1, "Eau minérale", "drink"]],
    techniques: sampleCatalog,
    players: [
      { uid: 1, name: "Mark Evans", level: 24, xp: 2520, place: 1, editable: true, techniques: [146, 162, 0, 0, 0, 0] },
      { uid: 10, name: "Axel Blaze", level: 23, xp: 2300, place: 2, editable: true, techniques: [143, 0, 0, 0, 0, 0] },
    ],
    ie1Settings: game === "ie1" ? { sound: 0, bButton: 0 } : undefined,
  });

  const makeDraft = (view) => ({
    money: String(view.money),
    friendship: String(view.friendship),
    items: Object.fromEntries(view.items.map((i) => [i.id, String(i.count)])),
    levels: Object.fromEntries(view.players.map((p) => [p.uid, String(p.level)])),
    techniques: saveEditData.initialTechniqueDraft(view.players),
    sound: view.ie1Settings ? view.ie1Settings.sound : null,
    bButton: view.ie1Settings ? view.ie1Settings.bButton : null,
  });

  test("normalizeTechniqueSlots, setTechniqueSlot, techniqueSlotsEqual, and countLearnedTechniques handle boundaries cleanly", () => {
    assert.deepEqual(saveEditData.normalizeTechniqueSlots(undefined), [0, 0, 0, 0, 0, 0]);
    assert.deepEqual(saveEditData.normalizeTechniqueSlots([146, -1, 70000, 162]), [146, 0, 0, 162, 0, 0]);
    assert.deepEqual(saveEditData.normalizeTechniqueSlots([1, 2, 3, 4, 5, 6, 7]), [1, 2, 3, 4, 5, 6]);

    const updated = saveEditData.setTechniqueSlot([146, 162, 0, 0, 0, 0], 2, 265);
    assert.deepEqual(updated, [146, 162, 265, 0, 0, 0]);
    assert.equal(saveEditData.countLearnedTechniques(updated), 3);

    const cleared = saveEditData.setTechniqueSlot(updated, 1, 0);
    assert.deepEqual(cleared, [146, 0, 265, 0, 0, 0]);
    assert.equal(saveEditData.countLearnedTechniques(cleared), 2);
    assert.equal(saveEditData.techniqueSlotsEqual(updated, cleared), false);
    assert.deepEqual(saveEditData.setTechniqueSlot(cleared, 9, 143), cleared);
  });

  test("diffPlayerTechniques and buildSaveEdit track dirty state and serialize minimal IE2 and IE1 payloads", () => {
    for (const game of ["ie2", "ie1"]) {
      const view = makeView(game);
      const draft = makeDraft(view);

      // No edits yet -> clean state.
      const initial = saveEditData.buildSaveEdit(view, draft);
      assert.equal(initial.valid, true);
      assert.equal(initial.hasChanges, false);
      assert.deepEqual(initial.edit.techniques, []);

      // Edit Mark's slot 3 to Blizzard Éternel (265) and clear slot 2 -> dirty + exact 6-slot tuple.
      draft.techniques[1] = saveEditData.setTechniqueSlot(
        saveEditData.setTechniqueSlot(draft.techniques[1], 2, 265),
        1,
        0,
      );
      const changed = saveEditData.buildSaveEdit(view, draft);
      assert.equal(changed.valid, true);
      assert.equal(changed.hasChanges, true);
      assert.deepEqual(changed.edit.techniques, [[1, [146, 0, 265, 0, 0, 0]]]);
      assert.deepEqual(changed.edit.levels, []);

      // Reverting Mark back to original slots clears dirty state.
      draft.techniques[1] = [146, 162, 0, 0, 0, 0];
      const reverted = saveEditData.buildSaveEdit(view, draft);
      assert.equal(reverted.valid, true);
      assert.equal(reverted.hasChanges, false);
      assert.deepEqual(reverted.edit.techniques, []);
    }
  });

  test("buildSaveEdit serializes IE3 names, training bonuses and owned items (1..99) without a cartridge", () => {
    const stats = { fpBonus: 10, tpBonus: 12, kick: 1, body: 2, guard: 3, control: 4, speed: 5, guts: 6, stamina: 7 };
    const view = {
      ...makeView("ie2"),
      game: "ie3",
      named: false,
      techniques: [],
      catalog: [],
      items: [{ id: 3, count: 4, name: "", kind: "", locked: false }],
      summary: { code: "AXGP", player: "Mark", team: "Raimon", chapter: 3, finished: false, members: 3, playFrames: 0, location: "Gate" },
      players: [{ uid: 1, name: "", level: 3, xp: 45, place: 1, editable: false, techniques: [422, 0, 0, 0, 0, 0], ie3Stats: stats }],
    };
    const draft = {
      ...makeDraft(view),
      playerName: "Mark",
      teamName: "Raimon",
      stats: saveEditData.initialStatsDraft(view.players),
    };
    assert.deepEqual(draft.stats[1], { fpBonus: "10", tpBonus: "12", kick: "1", body: "2", guard: "3", control: "4", speed: "5", guts: "6", stamina: "7" });
    assert.equal(saveEditData.buildSaveEdit(view, draft).hasChanges, false);

    draft.playerName = "  Groß Éric ";
    draft.teamName = "Raimon Test";
    draft.items = { 3: "42" };
    draft.stats = { 1: { ...draft.stats[1], fpBonus: "999", stamina: "255" } };
    draft.levels = { 1: "10" };
    const changed = saveEditData.buildSaveEdit(view, draft);
    assert.equal(changed.valid, true);
    assert.equal(changed.edit.playerName, "Groß Éric");
    assert.equal(changed.edit.teamName, "Raimon Test");
    assert.deepEqual(changed.edit.items, [[3, 42]]);
    assert.deepEqual(changed.edit.ie3Stats, [[1, { ...stats, fpBonus: 999, stamina: 255 }]]);
    assert.deepEqual(changed.edit.levels, [], "levels need the cartridge");

    for (const bad of [
      { items: { 3: "0" } },
      { items: { 3: "100" } },
      { playerName: "   " },
      { playerName: "A".repeat(24) },
      { teamName: "B".repeat(23) },
      { stats: { 1: { ...draft.stats[1], fpBonus: "1000" } } },
      { stats: { 1: { ...draft.stats[1], kick: "256" } } },
    ]) {
      assert.equal(saveEditData.buildSaveEdit(view, { ...draft, ...bad }).valid, false, JSON.stringify(bad));
    }
    // Items not owned are never added on IE3.
    assert.deepEqual(saveEditData.buildSaveEdit(view, { ...draft, items: { 3: "4", 9: "5" } }).edit.items, []);
  });

  test("buildSaveEdit serializes IE3 technique use counters (0..255) and only the players that changed", () => {
    const view = {
      ...makeView("ie2"),
      game: "ie3",
      named: false,
      techniques: [],
      catalog: [],
      items: [],
      summary: { code: "AXGP", player: "Mark", team: "Raimon", chapter: 3, finished: false, members: 2, playFrames: 0 },
      players: [
        { uid: 1, name: "", level: 3, xp: 45, place: 1, editable: false, techniques: [422, 17, 0, 0, 0, 0], moveEvolutionUses: [40, 3, 0, 0, 0, 0] },
        { uid: 2, name: "", level: 5, xp: 90, place: 2, editable: false, techniques: [9, 0, 0, 0, 0, 0], moveEvolutionUses: [7, 0, 0, 0, 0, 0] },
      ],
    };
    const draft = { ...makeDraft(view), playerName: "Mark", teamName: "Raimon", evolution: saveEditData.initialEvolutionDraft(view.players) };
    assert.deepEqual(draft.evolution[1], ["40", "3", "0", "0", "0", "0"]);
    assert.equal(saveEditData.buildSaveEdit(view, draft).hasChanges, false);

    draft.evolution = { ...draft.evolution, 1: saveEditData.setEvolutionUse(draft.evolution[1], 1, "255") };
    const changed = saveEditData.buildSaveEdit(view, draft);
    assert.equal(changed.valid, true);
    assert.equal(changed.hasChanges, true);
    assert.deepEqual(changed.edit.moveEvolutionUses, [[1, [40, 255, 0, 0, 0, 0]]]);

    for (const bad of ["256", "-1", "x", ""]) {
      const d = { ...draft, evolution: { ...draft.evolution, 2: saveEditData.setEvolutionUse(draft.evolution[2], 0, bad) } };
      assert.equal(saveEditData.buildSaveEdit(view, d).valid, false, bad);
    }
    // DS saves never send counters.
    const ds = makeView("ie2");
    assert.equal(saveEditData.buildSaveEdit(ds, { ...makeDraft(ds), evolution: { 1: ["9", "0", "0", "0", "0", "0"] } }).edit.moveEvolutionUses, undefined);
    assert.deepEqual(saveEditData.normalizeEvolutionUses([300, -1, 2.5, 4]), [0, 0, 0, 4, 0, 0]);
  });

  test("buildSaveEdit rejects unknown technique IDs and ignores technique edits without cartridge or when read-only", () => {
    const view = makeView("ie2");
    const draft = makeDraft(view);
    draft.techniques[1] = [146, 9999, 0, 0, 0, 0];
    const invalid = saveEditData.buildSaveEdit(view, draft);
    assert.equal(invalid.valid, false);
    assert.equal(invalid.hasChanges, true);

    const unnamedView = { ...view, named: false, techniques: [] };
    const unnamed = saveEditData.buildSaveEdit(unnamedView, draft);
    assert.equal(unnamed.valid, true);
    assert.equal(unnamed.hasChanges, false);
    assert.deepEqual(unnamed.edit.techniques, []);

    const readOnlyView = { ...view, editable: false };
    const readOnly = saveEditData.buildSaveEdit(readOnlyView, draft);
    assert.equal(readOnly.hasChanges, false);
  });

  test("filterTechniques supports kind filters, accent/case folding, numeric IDs, and Japanese names", () => {
    assert.equal(saveEditData.filterTechniques(sampleCatalog, "", "all").length, sampleCatalog.length);
    assert.deepEqual(
      saveEditData.filterTechniques(sampleCatalog, "", "catch").map(([id]) => id),
      [146, 162, 400],
    );
    assert.deepEqual(
      saveEditData.filterTechniques(sampleCatalog, "main celeste", "all").map(([id]) => id),
      [146],
    );
    assert.deepEqual(
      saveEditData.filterTechniques(sampleCatalog, "economies", "skill").map(([id]) => id),
      [310],
    );
    assert.deepEqual(
      saveEditData.filterTechniques(sampleCatalog, "#265", "all").map(([id]) => id),
      [265],
    );
    assert.deepEqual(
      saveEditData.filterTechniques(sampleCatalog, "ゴッド", "all").map(([id]) => id),
      [400],
    );
    assert.deepEqual(saveEditData.filterTechniques(sampleCatalog, "Tornade", "catch"), []);
  });

  test("SaveEditor.tsx and save-edit.css wire technique panel, nested Escape close, picker search, and compact guards", () => {
    const src = readFileSync(join(srcDir, "components", "SaveEditor.tsx"), "utf8");
    const css = readFileSync(join(srcDir, "styles", "save-edit.css"), "utf8");
    assert.ok(src.includes("useModalClose(() => setExpandedUid(null), expandedUid !== null)"), "Esc must collapse technique panel before closing dialog");
    assert.ok(src.includes("buildSaveEdit("), "SaveEditor must use buildSaveEdit for unified dirty/validation tracking");
    assert.ok(src.includes("se-tech-panel") && src.includes("se-tech-slots") && src.includes("se-tech-picker"), "SaveEditor must render 6 slots and searchable picker");
    assert.ok(css.includes(".modal.confirm.save-edit.has-tech"), "save-edit.css must widen dialog cleanly when editing techniques");
    assert.ok(css.includes("@media (max-width: 860px)") && css.includes("@media (max-height: 660px)"), "save-edit.css must guard narrow and compact viewports");
  });
});


describe("Settings › Accessibility (roadmap 2.3.e)", () => {
  test("sizes, zoom and the switches' classes", async () => {
    const a11y = await import(pathToFileURL(join(srcDir, "lib", "accessibility.ts")).href);
    assert.deepEqual(a11y.uiScales, [90, 100, 110, 125, 150]);
    assert.equal(a11y.zoomOf(undefined), 1);
    assert.equal(a11y.zoomOf(125), 1.25);
    assert.equal(a11y.zoomOf(400), 1, "a size not offered gives 100 %");
    // The window gives the first size: 100 % up to 1280 × 720, 125 % at 1080p, never over 150 %.
    assert.equal(a11y.windowZoom(1100, 680), 1);
    assert.equal(a11y.windowZoom(1280, 720), 1);
    assert.equal(a11y.windowZoom(1920, 1080), 1.25);
    assert.equal(a11y.windowZoom(3440, 720), 1, "a wide but low window keeps its size");
    assert.equal(a11y.windowZoom(3840, 2160), 1.5);
    assert.equal(a11y.launcherZoom(90, 1920, 1080), 1.13);
    assert.equal(a11y.launcherZoom(150, 1920, 1080), 1.75);
    assert.equal(a11y.motionReduced({ reduceMotion: true }), true);
    const rust = readFileSync(join(root, "src-tauri", "src", "settings.rs"), "utf8");
    assert.ok(rust.includes("pub const UI_SCALES: [u16; 5] = [90, 100, 110, 125, 150];"), "the Rust list must match lib/accessibility.ts");
  });

  test("styles, settings page, capability and landmarks", () => {
    const css = ["base", "tokens"].map((f) => readFileSync(join(srcDir, "styles", `${f}.css`), "utf8")).join("\n");
    assert.ok(css.includes("html.reduce-motion *") && css.includes("html.high-contrast {"), "the styles must cover both switches");
    assert.ok(css.includes(".sr-only {"), "base.css must hide screen-reader-only text");
    const settings = sources("pages/Settings.tsx", "pages/settings");
    assert.ok(settings.includes('["accessibility", "eye"]') && settings.includes("<AccessibilitySection"), "Settings must show the Accessibility section");
    assert.ok(settings.includes("<ToggleLabel.Provider value={name}>"), "a row's switch must be named after the row");
    const caps = readFileSync(join(root, "src-tauri", "capabilities", "default.json"), "utf8");
    assert.ok(caps.includes("core:webview:allow-set-webview-zoom"), "the interface size needs the webview zoom permission");
    const app = readFileSync(join(srcDir, "App.tsx"), "utf8");
    assert.ok(app.includes('<main className="main"') && app.includes("useEffect(followAccessibility, [])"), "App must have a main landmark and follow the settings");
  });
});
