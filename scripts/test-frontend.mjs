// Zero-dependency automated frontend unit test suite (roadmap 2.3.e, T.1 / LCH-T-01).
// Uses Node 22 built-in `node:test`, `node:assert/strict`, and `node:module` (`registerHooks` +
// `stripTypeScriptTypes`) to import and exercise real TypeScript modules directly from `src/`
// without external test frameworks or temporary build artifacts.
import test, { describe, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { registerHooks, stripTypeScriptTypes } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(import.meta.dirname, "..");
const srcDir = join(root, "src");

/** The text of source files, or of every file of a folder: a page split in several files is one page. */
function sources(...paths) {
  return paths.flatMap((p) => {
    const full = join(srcDir, p);
    return statSync(full).isDirectory() ? readdirSync(full).sort().map((f) => readFileSync(join(full, f), "utf8")) : [readFileSync(full, "utf8")];
  }).join("\n");
}

// ---------- Controllable browser + Tauri test harness ----------

const windowListeners = new Map();
const storageMap = new Map();
const harness = {
  invokeCalls: [],
  invokeHandler: async (cmd) => {
    if (cmd === "music_native") return false;
    if (cmd === "music_list") return [];
    return null;
  },
  listenHandlers: new Map(),
  setItemCalls: [],
  gamepads: [],
  audioInstances: [],
  playShouldReject: false,
  dispatchWindowEvent(type, ev = {}) {
    const list = [...(windowListeners.get(type) ?? [])];
    for (const entry of list) {
      if (entry.once) windowListeners.get(type)?.delete(entry);
      entry.fn(ev);
    }
  },
  resetStorage() {
    storageMap.clear();
    this.setItemCalls.length = 0;
  },
  resetInvoke(handler) {
    this.invokeCalls.length = 0;
    this.invokeHandler = handler ?? (async (cmd) => {
      if (cmd === "music_native") return false;
      if (cmd === "music_list") return [];
      return null;
    });
  },
};
globalThis.__TEST_HARNESS__ = harness;

globalThis.localStorage = {
  getItem: (k) => (storageMap.has(k) ? storageMap.get(k) : null),
  setItem: (k, v) => {
    harness.setItemCalls.push([k, String(v)]);
    storageMap.set(k, String(v));
  },
  removeItem: (k) => { storageMap.delete(k); },
  clear: () => { storageMap.clear(); },
};

globalThis.window = {
  __TAURI_INTERNALS__: {},
  addEventListener(type, fn, opts) {
    const once = typeof opts === "object" && opts !== null ? !!opts.once : false;
    if (!windowListeners.has(type)) windowListeners.set(type, new Set());
    windowListeners.get(type).add({ fn, once });
  },
  removeEventListener(type, fn) {
    const set = windowListeners.get(type);
    if (!set) return;
    for (const entry of set) if (entry.fn === fn) set.delete(entry);
  },
  dispatchEvent(ev) {
    harness.dispatchWindowEvent(ev?.type ?? String(ev), ev);
    return true;
  },
  setInterval: globalThis.setInterval.bind(globalThis),
  clearInterval: globalThis.clearInterval.bind(globalThis),
  open() {},
};

globalThis.location = { search: "", hash: "" };

Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: {
    getGamepads: () => harness.gamepads,
    languages: ["en-US"],
    language: "en-US",
  },
});

class MockAudio {
  constructor() {
    this.src = "";
    this.volume = 1;
    this.currentTime = 0;
    this.paused = true;
    this.playCalls = 0;
    this.pauseCalls = 0;
    this.onended = null;
    this.ontimeupdate = null;
    harness.audioInstances.push(this);
  }
  play() {
    this.playCalls++;
    if (harness.playShouldReject) return Promise.reject(new Error("autoplay blocked"));
    this.paused = false;
    return Promise.resolve();
  }
  pause() {
    this.pauseCalls++;
    this.paused = true;
  }
}
globalThis.Audio = MockAudio;

// ---------- Node 22 built-in TypeScript + stub loader ----------

const STUBS = {
  "test-stub:tauri-core": `
    export const invoke = async (cmd, args) => {
      const h = globalThis.__TEST_HARNESS__;
      h.invokeCalls.push({ cmd, args });
      return h.invokeHandler(cmd, args);
    };
    export const convertFileSrc = (p) => "asset://" + p;
  `,
  "test-stub:tauri-event": `
    export const listen = async (name, fn) => {
      const h = globalThis.__TEST_HARNESS__;
      if (!h.listenHandlers.has(name)) h.listenHandlers.set(name, new Set());
      h.listenHandlers.get(name).add(fn);
      return () => h.listenHandlers.get(name)?.delete(fn);
    };
  `,
  "test-stub:tauri-window": `
    export const getCurrentWindow = () => ({
      minimize() {}, toggleMaximize() {}, close() {}, startDragging() {},
    });
  `,
  "test-stub:tauri-dialog": `export const open = async () => null; export const save = async () => null;`,
  "test-stub:react": `
    export const useState = (init) => [typeof init === "function" ? init() : init, () => {}];
    export const useEffect = () => {};
    export const useCallback = (fn) => fn;
    export const useRef = (v) => ({ current: v });
    export const useMemo = (fn) => fn();
    export const useSyncExternalStore = (_sub, get) => get();
  `,
  "test-stub:i18next": `export default { t: (k) => k };`,
  "test-stub:react-i18next": `export const useTranslation = () => ({ t: (k) => k, i18n: { language: "en" } });`,
  "test-stub:i18n": `
    export const fullLanguages = ["en", "fr", "it", "ja", "es", "de"];
    export default { t: (k) => k };
  `,
  "test-stub:asset": `export default "stub-asset";`,
};

const EXACT_STUBS = new Map([
  ["@tauri-apps/api/core", "test-stub:tauri-core"],
  ["@tauri-apps/api/event", "test-stub:tauri-event"],
  ["@tauri-apps/api/window", "test-stub:tauri-window"],
  ["@tauri-apps/plugin-dialog", "test-stub:tauri-dialog"],
  ["react", "test-stub:react"],
  ["i18next", "test-stub:i18next"],
  ["react-i18next", "test-stub:react-i18next"],
]);

const i18nEntry = join(srcDir, "i18n", "index.ts");

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (EXACT_STUBS.has(specifier)) {
      return { url: EXACT_STUBS.get(specifier), shortCircuit: true };
    }
    if (/\.(webp|png|jpg|svg|css)$/.test(specifier)) {
      return { url: "test-stub:asset", shortCircuit: true };
    }
    if (specifier.startsWith(".") && context.parentURL?.startsWith("file:")) {
      const baseDir = dirname(fileURLToPath(context.parentURL));
      const basePath = resolve(baseDir, specifier);
      const candidates = [basePath, `${basePath}.ts`, `${basePath}.tsx`, join(basePath, "index.ts"), join(basePath, "index.tsx")];
      for (const candidate of candidates) {
        if (existsSync(candidate) && statSync(candidate).isFile()) {
          if (candidate === i18nEntry) {
            return { url: "test-stub:i18n", shortCircuit: true };
          }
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
      const source = stripTypeScriptTypes(raw, { mode: "strip" });
      return { format: "module", shortCircuit: true, source };
    }
    return nextLoad(url, context);
  },
});

// Load real en.json catalog so our fake `t` renders authentic launcher translations.
const enCatalog = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "en.json"), "utf8"));
function lookupEn(key, params = {}) {
  const resolveKey = (k) => {
    let cur = enCatalog;
    for (const part of k.split(".")) {
      if (cur && typeof cur === "object" && part in cur) cur = cur[part];
      else return undefined;
    }
    return typeof cur === "string" ? cur : undefined;
  };
  let val = resolveKey(key);
  if (val === undefined && typeof params.count === "number") {
    val = resolveKey(`${key}_${params.count === 1 ? "one" : "other"}`);
  }
  if (val === undefined) return params.defaultValue !== undefined ? String(params.defaultValue) : key;
  return val.replace(/\{\{\s*(\w+)\s*\}\}/g, (_, k) => (k in params ? String(params[k]) : `{{${k}}}`));
}
const t = (key, params) => lookupEn(key, params);

// Import real TypeScript modules under test!
const format = await import("../src/lib/format.ts");
const errors = await import("../src/lib/errors.ts");
const scale = await import("../src/lib/scale.ts");
const pad = await import("../src/lib/pad.ts");
const nav = await import("../src/lib/nav.ts");
const musicMod = await import("../src/lib/music.ts");
const updates = await import("../src/lib/updates.ts");
const source = await import("../src/data/source.ts");
const achievements = await import("../src/data/achievements.ts");
const virtualList = await import("../src/lib/virtualList.ts");
const cartridges = await import("../src/lib/cartridges.ts");
const search = await import("../src/lib/search.ts");
const keys = await import("../src/lib/keys.ts");
const editorRules = await import("../src/lib/editorRules.ts");
const randomizerLib = await import("../src/lib/randomizer.ts");
const editor3dsLib = await import("../src/lib/editor3ds.ts");
const nativeModsLib = await import("../src/lib/nativeMods.ts");
const logHygiene = await import("./check-log-hygiene.mjs");
const i18nCheck = await import("./check-i18n.mjs");
const i18nCatalog = await import("../src/i18n/catalog.ts");
const notesCheck = await import("./check-version-notes.mjs");

// ---------- 1. src/lib/format.ts ----------

describe("src/lib/format.ts", () => {
  test("ago formats just now, hours, yesterday, and older dates", () => {
    const agoIso = (hours) => new Date(Date.now() - hours * 3600_000).toISOString();
    assert.equal(format.ago(t, agoIso(0.2), "en"), lookupEn("time.now"));
    assert.equal(format.ago(t, agoIso(5.4), "en"), lookupEn("time.hours", { count: 5 }));
    assert.equal(format.ago(t, agoIso(30), "en"), lookupEn("time.yesterday"));
    const old = format.ago(t, "2026-03-05T12:00:00Z", "en-GB");
    assert.match(old, /05\/03/);
  });

  test("playTime pads minutes to two digits", () => {
    assert.equal(format.playTime(t, 0), lookupEn("time.play", { h: 0, m: "00" }));
    assert.equal(format.playTime(t, 65), lookupEn("time.play", { h: 1, m: "05" }));
    assert.equal(format.playTime(t, 760), lookupEn("time.play", { h: 12, m: "40" }));
  });

  test("saveName and saveNameParts handle custom names, new games, chapters, and copies", () => {
    const baseSave = {
      id: "1", player: "Mark", team: "Raimon", chapter: 3, finished: false,
      level: 18, members: 16, playMinutes: 120, lastPlayed: new Date().toISOString(), art: "a18",
    };
    assert.deepEqual(format.saveNameParts(t, baseSave), ["Mark · Chapter 3", null]);
    assert.equal(format.saveName(t, { ...baseSave, name: "Main Run" }), "Main Run");
    assert.equal(format.saveName(t, { ...baseSave, chapter: 1, level: 1 }), lookupEn("saves.newGame"));
    assert.equal(format.saveName(t, { ...baseSave, chapter: 0 }), "Mark");
    assert.deepEqual(format.saveNameParts(t, { ...baseSave, copy: 1 }), ["Mark · Chapter 3", `(${lookupEn("saves.copy")})`]);
    assert.deepEqual(format.saveNameParts(t, { ...baseSave, copy: 3 }), ["Mark · Chapter 3", `(${lookupEn("saves.copyN", { n: 3 })})`]);
  });

  test("size formats KB, decimal/integer MB, and GB", () => {
    assert.equal(format.size(t, 64 * 1024, "en"), "64 KB");
    assert.equal(format.size(t, Math.round(2.5 * 1024 * 1024), "en"), "2.5 MB");
    assert.equal(format.size(t, 25 * 1024 * 1024, "en"), "25 MB");
    assert.equal(format.size(t, 2 * 1024 ** 3, "en"), "2 GB");
  });

  test("saveOrigin identifies foreign cartridge saves and returns null for current cartridge", () => {
    assert.equal(format.saveOrigin(t, "BEEF", "BEEF"), null);
    assert.equal(format.saveOrigin(t, undefined, "BEEF"), null);
    assert.equal(format.saveOrigin(t, "SHORT", "BEEF"), null);
    assert.equal(format.saveOrigin(t, "BEEP", "BEEF"), "Firestorm · EU");
    assert.equal(format.saveOrigin(t, "BEBS", "BEEF"), "Ventisca Eterna · ES");
    assert.equal(format.saveOrigin(t, "BEBD", "BEEF"), "Blizzard · DE");
    assert.equal(format.saveOrigin(t, "YEEI", "YEEF"), "Inazuma Eleven · IT");
    assert.equal(format.saveOrigin(t, "ZZZZ", "BEEF"), "ZZZZ");
  });

  test("cartridgeLanguages and cartridgeLanguagesCompact format single and multi-language labels", () => {
    assert.equal(format.languageName("fr"), "Français");
    assert.equal(format.languageName("xx"), "xx");
    assert.equal(format.cartridgeLanguages(["fr"]), "Français");
    assert.equal(format.cartridgeLanguages(["en", "fr", "de"]), "English, Français, Deutsch");
    assert.equal(format.cartridgeLanguagesCompact(["fr"]), "Français");
    assert.equal(format.cartridgeLanguagesCompact(["en", "fr", "de"]), "EN/FR/DE");
    assert.equal(format.cartridgeLanguagesCompact([]), "");
    assert.equal(format.cartridgeLanguagesCompact(undefined), "");
  });
});

// ---------- 2. src/lib/errors.ts ----------

describe("src/lib/errors.ts", () => {
  test("errorCode extracts Rust Fail codes from strings, Error instances, and ignores plain text", () => {
    const raw = JSON.stringify({ code: "prepare.alreadyRunning", params: {}, message: "The preparation is already running" });
    assert.equal(errors.errorCode(raw), "prepare.alreadyRunning");
    assert.equal(errors.errorCode(new Error(raw)), "prepare.alreadyRunning");
    assert.equal(errors.errorCode(`Error: ${raw}`), "prepare.alreadyRunning");
    assert.equal(errors.errorCode("plain network timeout"), null);
    assert.equal(errors.errorCode("{not valid json"), null);
    assert.equal(errors.errorCode(JSON.stringify({ message: "no code field" })), null);
  });

  test("errorText translates Rust error codes, maps given/wanted version ids, and falls back cleanly", () => {
    const otherVersion = JSON.stringify({
      code: "cartridge.otherVersion",
      params: { given: "fireEu", wanted: "fire" },
      message: "fallback",
    });
    const rendered = errors.errorText(otherVersion, t);
    assert.match(rendered, /Firestorm · EU/);
    assert.match(rendered, /Tempête de Feu · FR/);

    // A save of another version names it exactly: original title, region · language, code.
    const otherSave = JSON.stringify({
      code: "saves.otherGame",
      params: { game: "Inazuma Eleven", region: "ES", code: "YEES", version: "YEES" },
      message: "fallback",
    });
    const save = errors.errorText(otherSave, t);
    assert.match(save, /Inazuma Eleven — Spain · Español \(YEES\)/);

    const unknownWithFallback = JSON.stringify({
      code: "future.untranslated",
      params: {},
      message: "English fallback from Rust",
    });
    assert.equal(errors.errorText(unknownWithFallback, t), "English fallback from Rust");

    const unknownCodeOnly = JSON.stringify({ code: "future.onlyCode" });
    assert.equal(errors.errorText(unknownCodeOnly, t), "future.onlyCode");

    assert.equal(errors.errorText(new Error("Raw browser error"), t), "Raw browser error");
  });
});

// ---------- 3. src/lib/scale.ts ----------

describe("src/lib/scale.ts", () => {
  test("DS scales start with Auto, keep native DS key for 1x, and compute exact 256x192 multiples", () => {
    assert.equal(scale.scales[0].value, "auto");
    assert.equal(scale.scales[0].key, true);
    assert.equal(scale.scales[1].value, "1");
    assert.equal(scale.scales[1].name, "settings.resolution3d.ds");
    assert.deepEqual(
      scale.scales.slice(2).map((s) => [s.n, s.name]),
      [
        [2, "512 × 384"],
        [3, "768 × 576"],
        [4, "1024 × 768"],
        [6, "1536 × 1152"],
        [8, "2048 × 1536"],
        [10, "2560 × 1920"],
      ],
    );
  });

  test("3DS scales start with Auto, keep native 3DS key for 1x, and compute exact 400x240 multiples", () => {
    assert.equal(scale.scales3ds[0].value, "auto");
    assert.equal(scale.scales3ds[1].value, "1");
    assert.equal(scale.scales3ds[1].name, "settings.resolution3d.ctr");
    assert.deepEqual(
      scale.scales3ds.slice(2).map((s) => [s.n, s.name]),
      [
        [2, "800 × 480"],
        [3, "1200 × 720"],
        [4, "1600 × 960"],
      ],
    );
  });
});

// ---------- 4. src/lib/pad.ts ----------

describe("src/lib/pad.ts", () => {
  beforeEach(() => {
    harness.resetStorage();
    harness.resetInvoke();
    harness.gamepads = [];
    pad.setPadChoice("auto", false);
  });

  test("styleOf identifies Xbox, PlayStation, Nintendo, and defaults to Xbox", () => {
    assert.equal(pad.styleOf("Xbox Wireless Controller (Vendor: 045e)"), "xbox");
    assert.equal(pad.styleOf("DualSense Wireless Controller (054c)"), "playstation");
    assert.equal(pad.styleOf("Nintendo Switch Pro Controller (057e)"), "nintendo");
    assert.equal(pad.styleOf("Joy-Con (L/R)"), "nintendo");
    assert.equal(pad.styleOf("Generic USB Gamepad"), "xbox");
  });

  test("getPadChoice / setPadChoice / takeGameChoice persist valid choices and ignore invalid ones", () => {
    assert.equal(pad.getPadChoice(), "auto");
    pad.setPadChoice("playstation", false);
    assert.equal(pad.getPadChoice(), "playstation");
    assert.equal(harness.invokeCalls.length, 0);

    pad.takeGameChoice("not-a-valid-style");
    assert.equal(pad.getPadChoice(), "playstation");

    pad.takeGameChoice("nintendo");
    assert.equal(pad.getPadChoice(), "nintendo");
  });

  test("Auto icon mode switches live between keyboard and controller styles via noteInputDevice", () => {
    // No gamepad connected -> always keyboard in auto mode.
    assert.equal(pad.getEffectivePadStyle(), "keyboard");

    // Connect a DualSense controller -> switches to PlayStation.
    harness.gamepads = [{ id: "Sony DualSense Wireless Controller (054c)", mapping: "standard" }];
    pad.noteInputDevice("gamepad", harness.gamepads[0].id);
    assert.equal(pad.getEffectivePadStyle(), "playstation");

    // Pressing keyboard or mouse switches icons live to keyboard even while controller stays plugged in.
    pad.noteInputDevice("keyboard");
    assert.equal(pad.getEffectivePadStyle(), "keyboard");

    // Gamepad input switches back to the active controller's icon style.
    pad.noteInputDevice("gamepad");
    assert.equal(pad.getEffectivePadStyle(), "playstation");

    // Switching to a Nintendo controller updates live.
    harness.gamepads = [{ id: "Nintendo Switch Pro Controller (057e)", mapping: "standard" }];
    pad.noteInputDevice("gamepad", harness.gamepads[0].id);
    assert.equal(pad.getEffectivePadStyle(), "nintendo");

    // Explicit fixed choice overrides auto detection.
    pad.setPadChoice("xbox", false);
    assert.equal(pad.getEffectivePadStyle(), "xbox");
    pad.noteInputDevice("keyboard");
    assert.equal(pad.getEffectivePadStyle(), "xbox");
  });
});

// ---------- 5. src/lib/music.ts ----------

describe("src/lib/music.ts", () => {
  const sampleTracks = [
    { id: "TITLE", seconds: 50, game: "ie2", name: "TITLE" },
    { id: "op00", seconds: 97, game: "ie2", name: "op00" },
    { id: "bg_end", seconds: 219, game: "ie2", name: "bg_end" },
  ];

  beforeEach(() => {
    harness.resetStorage();
    harness.resetInvoke();
    harness.playShouldReject = false;
  });

  test("wrapIndex always returns a safe index in [0, length - 1] for negative offsets", () => {
    assert.equal(musicMod.wrapIndex(0, 3), 0);
    assert.equal(musicMod.wrapIndex(3, 3), 0);
    assert.equal(musicMod.wrapIndex(-1, 3), 2);
    assert.equal(musicMod.wrapIndex(-2, 3), 1);
    assert.equal(musicMod.wrapIndex(-7, 3), 2);
  });

  test("pickNextTrack handles negative wraparound, missing current track, off tracks, and loop=none", () => {
    // Stepping backwards from track 0 wraps to last track (never all[-1]).
    assert.equal(musicMod.pickNextTrack(sampleTracks, [], "TITLE", "all", false, false, true)?.id, "bg_end");
    // Stepping backwards when current is missing (findIndex === -1 -> j === -2) still wraps safely.
    assert.equal(musicMod.pickNextTrack(sampleTracks, [], "UNKNOWN", "all", false, false, true)?.id, "op00");
    // Skips unchecked tracks.
    assert.equal(musicMod.pickNextTrack(sampleTracks, ["op00"], "TITLE", "all", false, false, false)?.id, "bg_end");
    // Loop none stops at the end of the queue when a track finishes naturally.
    assert.equal(musicMod.pickNextTrack(sampleTracks, [], "bg_end", "none", false, true, false), undefined);
    // Shuffle avoids repeating current when multiple tracks are queued.
    assert.equal(musicMod.pickNextTrack(sampleTracks, [], "TITLE", "all", true, false, false, () => 0)?.id, "op00");
  });

  test("localStorage writes are debounced on rapid updates and flushed immediately on pause / beforeunload", () => {
    const { music } = musicMod;
    music.flush();
    harness.setItemCalls.length = 0;

    // Rapid volume slider drags should NOT hit localStorage synchronously on every tick.
    music.setVolume(0.2);
    music.setVolume(0.4);
    music.setVolume(0.6);
    assert.equal(harness.setItemCalls.length, 0);

    // Firing beforeunload flushes exactly once with the latest volume.
    harness.dispatchWindowEvent("beforeunload");
    assert.equal(harness.setItemCalls.length, 1);
    assert.equal(JSON.parse(harness.setItemCalls[0][1]).volume, 0.6);

    // Second flush with no dirty changes does not write redundantly.
    harness.dispatchWindowEvent("beforeunload");
    assert.equal(harness.setItemCalls.length, 1);

    // Firing pagehide also flushes debounced writes cleanly.
    music.setVolume(0.45);
    assert.equal(harness.setItemCalls.length, 1);
    harness.dispatchWindowEvent("pagehide");
    assert.equal(harness.setItemCalls.length, 2);
    assert.equal(JSON.parse(harness.setItemCalls[1][1]).volume, 0.45);

    // Suspending (pausing for game launch) flushes pending preference changes immediately.
    music.setVolume(0.35);
    assert.equal(harness.setItemCalls.length, 2);
    music.suspend(true);
    assert.equal(harness.setItemCalls.length, 3);
    assert.equal(JSON.parse(harness.setItemCalls[2][1]).volume, 0.35);
    music.suspend(false);
  });

  test("debounced localStorage write fires once after quiet period and ignores playback time updates", async () => {
    const { music } = musicMod;
    music.flush();
    harness.setItemCalls.length = 0;

    music.setVolume(0.25);
    music.setVolume(0.5);
    // Simulate playback progress updates while volume write is pending: must not force extra writes.
    const audio = harness.audioInstances.at(-1);
    if (audio?.ontimeupdate) {
      audio.currentTime = 12;
      audio.ontimeupdate();
      audio.currentTime = 13;
      audio.ontimeupdate();
    }
    assert.equal(harness.setItemCalls.length, 0);

    await new Promise((r) => setTimeout(r, 300));
    assert.equal(harness.setItemCalls.length, 1);
    assert.equal(JSON.parse(harness.setItemCalls[0][1]).volume, 0.5);

    // Pure playback time tick after flush must never touch localStorage at all.
    if (audio?.ontimeupdate) {
      audio.currentTime = 20;
      audio.ontimeupdate();
    }
    await new Promise((r) => setTimeout(r, 300));
    assert.equal(harness.setItemCalls.length, 1);
  });

  test("generation guard ignores stale async music_track resolution after track switch or suspend", async () => {
    const { music } = musicMod;
    let resolveSlowTrack;
    harness.resetInvoke((cmd, args) => {
      if (cmd === "music_native") return Promise.resolve(false);
      if (cmd === "music_list") return Promise.resolve(sampleTracks);
      if (cmd === "music_track" && args?.id === "TITLE") {
        return new Promise((resolve) => { resolveSlowTrack = resolve; });
      }
      if (cmd === "music_track" && args?.id === "op00") {
        return Promise.resolve("/tmp/op00.ogg");
      }
      return Promise.resolve(null);
    });

    await music.load();
    music.suspend(false);
    music.play("TITLE");
    // Wait for `await isNative()` to settle and enter `invoke("music_track", { id: "TITLE" })`.
    await new Promise((r) => setTimeout(r, 10));
    assert.ok(resolveSlowTrack, "expected TITLE track request to be in flight");

    // Before TITLE resolves, switch to op00 and suspend (pause).
    music.play("op00");
    music.suspend(true);
    const audio = harness.audioInstances.at(-1);
    const playsBefore = audio?.playCalls ?? 0;

    // Now the stale TITLE load resolves: generation guard must drop it without playing TITLE.
    resolveSlowTrack("/tmp/TITLE.ogg");
    await new Promise((r) => setTimeout(r, 10));

    assert.equal(music.get().current, "op00");
    assert.notEqual(audio?.src, "asset:///tmp/TITLE.ogg");
    assert.equal(audio?.playCalls ?? 0, playsBefore);
    music.suspend(false);
    music.flush();
  });

  test("IE3 3DS tracks integrate cleanly alongside IE2 and IE1 with preserved bare IE2 IDs", async () => {
    const { music } = musicMod;
    const allGamesTracks = [
      ...sampleTracks,
      { id: "ie1:TITLE", seconds: 42.0, game: "ie1", name: "TITLE" },
      { id: "ie1:op00", seconds: 88.2, game: "ie1", name: "op00" },
      { id: "ie1:bg_end", seconds: 191.0, game: "ie1", name: "bg_end" },
      { id: "ie3:TITLE", seconds: 49.9, game: "ie3", name: "TITLE" },
      { id: "ie3:op00", seconds: 96.0, game: "ie3", name: "op00" },
      { id: "ie3:bg_end", seconds: 287.4, game: "ie3", name: "bg_end" },
    ];
    const requested = [];
    harness.resetInvoke((cmd, args) => {
      if (cmd === "music_native") return Promise.resolve(false);
      if (cmd === "music_list") return Promise.resolve(allGamesTracks);
      if (cmd === "music_track") {
        requested.push(args?.id);
        return Promise.resolve(`/tmp/${String(args?.id).replace(":", "-")}-axgp-en.wav`);
      }
      return Promise.resolve(null);
    });

    await music.load();
    assert.equal(music.get().tracks?.length, 9);
    // Stepping backwards from bare IE2 TITLE wraps around to IE3 ending credits.
    assert.equal(musicMod.pickNextTrack(allGamesTracks, [], "TITLE", "all", false, false, true)?.id, "ie3:bg_end");
    // Stepping forward from IE1 ending credits moves into IE3 title theme.
    assert.equal(musicMod.pickNextTrack(allGamesTracks, [], "ie1:bg_end", "all", false, false, false)?.id, "ie3:TITLE");
    // Playing an IE3 track requests music_track with its exact prefixed ID.
    music.suspend(false);
    music.play("ie3:op00");
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(music.get().current, "ie3:op00");
    assert.ok(requested.includes("ie3:op00"), `expected ie3:op00 request, got ${JSON.stringify(requested)}`);
    music.suspend(true);
    music.flush();
  });
});

// ---------- 6. src/lib/updates.ts & src/data/source.ts ----------

describe("src/lib/updates.ts", () => {
  beforeEach(() => {
    updates.clearUpdateStatusCache();
    harness.resetInvoke();
  });

  test("the save import dialog offers .dsv emulator saves for DS cartridges (owner's IE1 .dsv, 1.7.c)", () => {
    assert.deepEqual(source.saveImportExtensions(undefined), ["sav", "dsv"]);
    assert.deepEqual(source.saveImportExtensions("ds"), ["sav", "dsv"]);
    assert.deepEqual(source.saveImportExtensions("3ds"), ["dat", "sav"]);
  });

  test("newer compares semantic versions and strips leading v", () => {
    assert.equal(source.newer({ current: "0.1.9", latest: "0.1.10" }), true);
    assert.equal(source.newer({ current: "0.1.10", latest: "0.1.9" }), false);
    assert.equal(source.newer({ current: "0.1.32", latest: "v0.1.32" }), false);
    assert.equal(source.newer({ current: null, latest: "0.1.0" }), true);
    assert.equal(source.newer({ current: "0.1.32", latest: null }), false);
  });

  test("canSelfUpdate and availableUpdate block updates for managed and portable installs (LCH-F-07)", () => {
    const withUpdates = {
      launcher: { current: "0.1.31", latest: "0.1.32" },
      kit: { current: "0.1.60", latest: "0.1.61" },
    };
    assert.equal(updates.canSelfUpdate(withUpdates), true);
    assert.equal(updates.availableUpdate(withUpdates), "0.1.32");
    assert.equal(
      updates.availableUpdate({ launcher: { current: "0.1.32", latest: "0.1.32" }, kit: { current: "0.1.60", latest: "0.1.61" } }),
      "0.1.61",
    );

    // Managed by RecompLauncher or unnamed catalog (empty string) must never advertise self-updates.
    assert.equal(updates.canSelfUpdate({ ...withUpdates, managed: "RecompLauncher" }), false);
    assert.equal(updates.availableUpdate({ ...withUpdates, managed: "RecompLauncher" }), null);
    assert.equal(updates.canSelfUpdate({ ...withUpdates, managed: "" }), false);
    assert.equal(updates.availableUpdate({ ...withUpdates, managed: "" }), null);

    // Portable copies never self-update either.
    assert.equal(updates.canSelfUpdate({ ...withUpdates, portable: true }), false);
    assert.equal(updates.availableUpdate({ ...withUpdates, portable: true }), null);
    assert.equal(updates.canSelfUpdate(null), false);
    assert.equal(updates.availableUpdate(null), null);
  });

  test("getUpdateStatus caches online status, deduplicates inflight calls, and respects checkUpdates=false", async () => {
    let resolveOnline;
    harness.resetInvoke((cmd, args) => {
      assert.equal(cmd, "update_status");
      if (args?.localOnly) {
        return Promise.resolve({ launcher: { current: "0.1.32" }, kit: { current: "0.1.63" } });
      }
      return new Promise((resolve) => { resolveOnline = resolve; });
    });

    // When checkUpdates is false, must use localOnly and NOT populate the online session cache.
    const local = await updates.getUpdateStatusForSettings({ checkUpdates: false });
    assert.equal(local.launcher.current, "0.1.32");
    assert.equal(updates.peekUpdateStatus(), null);
    assert.deepEqual(harness.invokeCalls, [{ cmd: "update_status", args: { localOnly: true } }]);

    // Second local-only call hits localCache with zero extra IPC.
    await updates.getUpdateStatusForSettings({ checkUpdates: false });
    assert.equal(harness.invokeCalls.length, 1);

    // Concurrent online checks share a single inflight request.
    const p1 = updates.getUpdateStatus();
    const p2 = updates.getUpdateStatus();
    assert.equal(harness.invokeCalls.length, 2);
    assert.deepEqual(harness.invokeCalls[1], { cmd: "update_status", args: { localOnly: false } });
    resolveOnline({ launcher: { current: "0.1.32", latest: "0.1.33" }, kit: { current: "0.1.63", latest: "0.1.63" } });
    const [r1, r2] = await Promise.all([p1, p2]);
    assert.equal(r1, r2);
    assert.equal(updates.peekUpdateStatus()?.launcher.latest, "0.1.33");

    // Subsequent non-forced call uses session cache (no extra GitHub request).
    const cached = await updates.getUpdateStatus();
    assert.equal(cached, r1);
    assert.equal(harness.invokeCalls.length, 2);

    // force: true bypasses the session cache.
    harness.resetInvoke(async () => ({ launcher: { current: "0.1.32", latest: "0.1.34" }, kit: { current: "0.1.63", latest: "0.1.63" } }));
    const fresh = await updates.getUpdateStatus({ force: true });
    assert.equal(fresh.launcher.latest, "0.1.34");
    assert.equal(harness.invokeCalls.length, 1);
  });

  test("notesIn and notesOf extract localized sections and strip markdown links and mentions", () => {
    const md = [
      "<!-- lang:en -->",
      "## Added",
      "- **Fast boot**: starts [faster](https://example.com) by @dev in https://github.com/x/y/pull/1",
      "**Full Changelog**: https://github.com/x/y/compare/a...b",
      "<!-- lang:fr -->",
      "## Ajouts",
      "- **Démarrage rapide** : démarre plus vite",
    ].join("\n");

    const en = updates.notesOf(md, "en");
    assert.equal(en.length, 1);
    assert.equal(en[0].title, "Added");
    assert.deepEqual(en[0].items, [{ title: "Fast boot", text: "starts faster" }]);

    const fr = updates.notesOf(md, "fr-FR");
    assert.equal(fr.length, 1);
    assert.equal(fr[0].title, "Ajouts");
    assert.deepEqual(fr[0].items, [{ title: "Démarrage rapide", text: "démarre plus vite" }]);

    // Unknown language falls back to English.
    const fallback = updates.notesOf(md, "es");
    assert.equal(fallback[0].title, "Added");
  });

  test("notesIn and notesOf handle empty blocks, underscore/regional locales, preambles, and non-English game releases (I18N-28)", () => {
    // Empty or comment-only requested language block must fall back to English (not render empty).
    const emptyJa = [
      "\uFEFF<!-- LANG:EN-US -->",
      "### Fixed",
      "- **Audio**: smoother pacing",
      "<!-- lang:ja -->",
      "<!-- pending translation -->",
      "   ",
    ].join("\n");
    const jaFallback = updates.notesOf(emptyJa, "ja_JP");
    assert.equal(jaFallback.length, 1);
    assert.equal(jaFallback[0].title, "Fixed");
    assert.deepEqual(jaFallback[0].items, [{ title: "Audio", text: "smoother pacing" }]);

    // Underscore locale (fr_FR) and duplicate markers concatenate cleanly instead of overwriting.
    const dupFr = [
      "<!-- lang:fr -->",
      "- **Premier** : un",
      "<!-- lang:fr -->",
      "- **Second** : deux",
    ].join("\n");
    const fr = updates.notesOf(dupFr, "fr_FR");
    assert.deepEqual(fr[0].items, [
      { title: "Premier", text: "un" },
      { title: "Second", text: "deux" },
    ]);

    // Multilingual release lacking an English block must pick the first non-empty block (never dump every language).
    const noEn = [
      "<!-- lang:fr -->",
      "- **Correction** : affichage 3D",
      "<!-- lang:it -->",
      "- **Correzione**: grafica 3D",
    ].join("\n");
    const jaFromNoEn = updates.notesOf(noEn, "ja");
    assert.equal(jaFromNoEn.length, 1);
    assert.deepEqual(jaFromNoEn[0].items, [{ title: "Correction", text: "affichage 3D" }]);

    // Untagged English preamble before language markers is used as fallback when requested language is absent.
    const withPreamble = [
      "### Highlights",
      "- **Kit update**: faster startup",
      "<!-- lang:fr -->",
      "### Points forts",
      "- **Mise à jour** : démarrage plus rapide",
    ].join("\n");
    assert.equal(updates.notesOf(withPreamble, "it")[0].title, "Highlights");
    assert.equal(updates.notesOf(withPreamble, "fr")[0].title, "Points forts");

    // Plain untagged GitHub release body stays intact, and Japanese fullwidth colons inside bold titles strip cleanly.
    const jaPlain = "- **コントローラー：**ポーズメニュー対応";
    assert.deepEqual(updates.notesOf(jaPlain, "ja")[0].items, [{ title: "コントローラー", text: "ポーズメニュー対応" }]);
  });
});

// ---------- 7. Hygiene script self-tests (LCH-I-02, LCH-I-07) ----------

describe("hygiene scripts", () => {
  test("check-log-hygiene flags Troubleshoot trigger words in normal logs while allowing real error paths and tests", () => {
    const badRust = `
      fn tick() {
        eprintln!("[audio] buffer underrun (0 ms missing)");
        prepare::log(paths, "cache not found, rebuilding");
      }
    `;
    const badHits = logHygiene.scanRustSource(badRust, "sample.rs");
    assert.equal(badHits.length, 2);
    assert.equal(badHits[0].word.toLowerCase(), "missing");
    assert.equal(badHits[1].word.toLowerCase(), "not found");

    const okRust = `
      fn build() -> Result<(), String> {
        if check().is_err() {
          prepare::log(paths, "[compile] compiler check failed");
          return Err("nope".into());
        }
        eprintln!("[audio] buffer ok (0 ms of silence)");
        Ok(())
      }
      #[cfg(test)]
      mod tests {
        fn t() { eprintln!("test missing error failed not found"); }
      }
    `;
    assert.deepEqual(logHygiene.scanRustSource(okRust, "ok.rs"), []);

    assert.equal(logHygiene.scanTsSource('console.info("asset missing");', "a.ts").length, 1);
    assert.equal(logHygiene.scanTsSource('console.error("Update check failed", e);', "a.ts").length, 0);
  });

  test("check-i18n extracts static t() keys from literals, i18n.t(), ternaries, and template interpolations", () => {
    const sample = `
      // t("comment.ignored")
      const a = t("app.close");
      const b = i18n.t('news.title');
      const c = t(ok ? "news.later" : "app.close");
      const d = \`prefix \${t("saves.copy")} suffix\`;
      const dyn = t(\`regions.\${code}\`, { defaultValue: code });
      const skipped = t("fallback.key", { defaultValue: "ok" });
    `;
    const keys = i18nCheck.extractStaticTKeys(sample).map((x) => x.key);
    assert.deepEqual(keys, ["app.close", "news.title", "news.later", "app.close", "saves.copy"]);
  });

  test("check-i18n parses multiline error.rs MESSAGES tuples and extracts Rust fail() codes", () => {
    const sampleRs = `
      // fail("commented.out")
      pub const MESSAGES: &[(&str, &str)] = &[
        ("fs.readFailed", "Could not read {path}: {detail}"),
        (
          "settings.badValue",
          "The setting {id} does not accept \\"{value}\\"",
        ),
      ];
      fn demo() {
        let _ = fail("fs.readFailed");
        let _ = fail("settings.badValue");
      }
    `;
    assert.deepEqual(i18nCheck.parseErrorMessages(sampleRs), [
      ["fs.readFailed", "Could not read {path}: {detail}"],
      ["settings.badValue", 'The setting {id} does not accept "{value}"'],
    ]);
    assert.deepEqual(
      i18nCheck.extractRustFailCodes(sampleRs).map((x) => x.code),
      ["fs.readFailed", "settings.badValue"],
    );
  });

  test("check-i18n findOrphanKeys flags truly unused keys while respecting dynamic namespaces, templates, and Rust lifetimes (I18N-33)", () => {
    const enKeys = [
      "app.close",
      "saves.count_one",
      "saves.count_other",
      "settings.mode.name",
      "settings.stylus.stick.name",
      "errors.fs.readFailed",
      "achievements.list.first_save.name",
      "keys.escape",
      "cloud.errors.conflict",
      "unused.deadKey",
    ];
    const tsSources = [
      `
        const x = t("app.close");
        const c = t("saves.count", { count: 2 });
        const s = t(\`settings.\${k}.name\`);
        // t("unused.deadKey")
      `,
    ];
    const rustSources = [
      `
        fn helper<'a>(s: &'a str) -> Result<(), &'static str> {
          let _ = api_err("cloud.errors.conflict", s);
          Ok(())
        }
      `,
    ];
    assert.deepEqual(
      i18nCheck.findOrphanKeys({ enKeys, tsSources, rustSources }),
      ["unused.deadKey"],
    );
  });

  test("check-version-notes verifies bullet and subsection parity across languages (I18N-32)", () => {
    const dir = mkdtempSync(join(tmpdir(), "ie-notes-test-"));
    try {
      const enOk = [
        "## 1.0.0",
        "### Added",
        "- **One**: a",
        "* **Two**: b",
        "### Fixed",
        "- **Three**: c",
      ].join("\n");
      const frOk = [
        "## 1.0.0",
        "### Ajouté",
        "- **Un** : a",
        "- **Deux** : b",
        "### Corrigé",
        "- **Trois** : c",
      ].join("\n");
      writeFileSync(join(dir, "en.md"), enOk);
      writeFileSync(join(dir, "fr.md"), frOk);
      assert.deepEqual(notesCheck.checkVersionNotes(dir, "1.0.0").problems, []);

      // Mismatched bullet count in translation must be flagged.
      writeFileSync(join(dir, "it.md"), "## 1.0.0\n### Aggiunte\n- **Uno**: a\n### Correzioni\n- **Due**: b\n");
      const mismatch = notesCheck.checkVersionNotes(dir, "1.0.0").problems;
      assert.ok(mismatch.some((p) => p.includes("it.md") && p.includes("2 bullet(s), en.md has 3")));

      // Same total bullets but different per-subsection distribution must also be flagged.
      writeFileSync(join(dir, "it.md"), "## 1.0.0\n### Aggiunte\n- **Uno**: a\n### Correzioni\n- **Due**: b\n- **Tre**: c\n");
      const subMismatch = notesCheck.checkVersionNotes(dir, "1.0.0").problems;
      assert.ok(subMismatch.some((p) => p.includes("it.md") && p.includes("subsection bullets [1,2]")));

      // Duplicate version heading and unknown version must be flagged.
      writeFileSync(join(dir, "it.md"), `${frOk}\n\n## 1.0.0\n- dup\n\n## 0.9.9\n- ghost\n`);
      const dupAndGhost = notesCheck.checkVersionNotes(dir, "1.0.0").problems;
      assert.ok(dupAndGhost.some((p) => p.includes("duplicate section ## 1.0.0")));
      assert.ok(dupAndGhost.some((p) => p.includes("section ## 0.9.9 is absent from en.md")));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

// ---------- 8. Modal isolation, CSS escaping, and i18n regressions (LCH-F-02, LCH-F-06, LCH-F-09..10, I18N-18/25) ----------

describe("modal isolation, CSS escaping, and i18n regressions", () => {
  test("cssUrl escapes quotes, backslashes, and strips line breaks", () => {
    assert.equal(format.cssUrl("asset://C:\\Users\\a\"b\\shot.png"), 'url("asset://C:\\\\Users\\\\a\\"b\\\\shot.png")');
    assert.equal(format.cssUrl("http://x/a\nb\rc.png"), 'url("http://x/abc.png")');
  });

  test("nav.ts detects role=dialog/alertdialog layers, enforces LIFO Esc/B closing, and blocks background pageSide", () => {
    const prevDoc = globalThis.document;
    const makeEl = (...classes) => ({ classList: { contains: (c) => classes.includes(c) } });
    let activeLayers = [];
    let activeDialogs = [];
    globalThis.document = {
      querySelectorAll(sel) {
        if (sel.includes(".menu")) return activeLayers;
        return activeDialogs;
      },
    };
    try {
      // No modal open: modalOpen/blockingDialogOpen false, pageSide allowed.
      assert.equal(nav.modalOpen(), false);
      assert.equal(nav.blockingDialogOpen(), false);
      assert.equal(nav.canPageSide(), true);
      let sideCalls = 0;
      nav.setPageKeys({ side: () => { sideCalls++; return true; } });
      assert.equal(nav.pageSide(1), true);
      assert.equal(sideCalls, 1);

      // Search box opens: modalOpen true, blockingDialogOpen false (Ctrl K can still toggle search), pageSide blocked.
      const searchBox = makeEl("menu", "search-box");
      activeLayers = [searchBox];
      activeDialogs = [searchBox];
      assert.equal(nav.modalOpen(), true);
      assert.equal(nav.blockingDialogOpen(), false);
      assert.equal(nav.canPageSide(), false);
      assert.equal(nav.pageSide(1), false);
      assert.equal(sideCalls, 1);

      // Gallery lightbox (.shot-view) as topmost layer allows pageSide (previous/next photo).
      const shotView = makeEl("vp", "modal", "shot-view");
      activeLayers = [shotView];
      activeDialogs = [shotView];
      assert.equal(nav.modalOpen(), true);
      assert.equal(nav.blockingDialogOpen(), true);
      assert.equal(nav.canPageSide(), true);
      assert.equal(nav.pageSide(-1), true);
      assert.equal(sideCalls, 2);

      // Confirm dialog stacked above .shot-view blocks pageSide again.
      const confirm = makeEl("vp", "modal", "confirm");
      activeLayers = [shotView, confirm];
      activeDialogs = [shotView, confirm];
      assert.equal(nav.canPageSide(), false);
      assert.equal(nav.pageSide(1), false);
      assert.equal(sideCalls, 2);

      // LIFO modal closer stack: topmost closes first, then lower, then page.back(), then fallback.
      const order = [];
      nav.setPageKeys({ back: () => { order.push("page"); return true; } });
      const offA = nav.pushModalClose(() => { order.push("modal-a"); offA(); });
      const offB = nav.pushModalClose(() => { order.push("modal-b"); offB(); });
      assert.equal(nav.dispatchBack(() => order.push("fallback")), true);
      assert.equal(nav.dispatchBack(() => order.push("fallback")), true);
      assert.equal(nav.dispatchBack(() => order.push("fallback")), true);
      nav.setPageKeys({});
      assert.equal(nav.dispatchBack(() => order.push("fallback")), true);
      assert.deepEqual(order, ["modal-b", "modal-a", "page", "fallback"]);
    } finally {
      nav.setPageKeys({});
      globalThis.document = prevDoc;
    }
  });

  test("searchableSettings indexes widescreen, vsync, fpsCap, and secondWindow across all 6 locales (I18N-25)", () => {
    const settingsSrc = sources("pages/Settings.tsx", "pages/settings");
    const blockMatch = settingsSrc.match(/export const searchableSettings[\s\S]*?\];/);
    assert.ok(blockMatch, "searchableSettings declaration must exist in Settings.tsx");
    const block = blockMatch[0];
    for (const key of ["widescreen", "vsync", "fpsCap", "secondWindow"]) {
      assert.ok(block.includes(`"${key}"`), `searchableSettings must index ${key}`);
    }
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const key of ["widescreen", "vsync", "fpsCap", "secondWindow"]) {
        assert.equal(typeof cat.settings?.[key]?.name, "string", `${loc}.json missing settings.${key}.name`);
      }
    }
  });

  test("autoWide uses 1.68 threshold and Settings.tsx exposes 16:10 widescreen and fpsCap for 3DS", () => {
    // Matches DS widescreen.h (1.68 / 1.50 / 2.05) and 3DS ie_config.cpp.
    assert.equal(scale.autoWide(2560, 1080), "21:9");
    assert.equal(scale.autoWide(2050, 1000), "21:9");
    assert.equal(scale.autoWide(1920, 1080), "16:9");
    assert.equal(scale.autoWide(1680, 1000), "16:9");
    assert.equal(scale.autoWide(1679, 1000), "16:10");
    assert.equal(scale.autoWide(1920, 1200), "16:10");
    assert.equal(scale.autoWide(1280, 800), "16:10");
    assert.equal(scale.autoWide(1500, 1000), "16:10");
    assert.equal(scale.autoWide(1499, 1000), "off");
    assert.equal(scale.autoWide(1024, 768), "off");
    assert.equal(scale.autoWide(0, 1080), "off");
    assert.equal(scale.autoWide(1920, 0), "off");

    assert.deepEqual(scale.wides3ds, ["auto", "16:9", "16:10", "21:9", "off"]);
    assert.deepEqual(scale.wides, scale.wides3ds);

    const settingsSrc = sources("pages/Settings.tsx", "pages/settings");
    assert.ok(!settingsSrc.includes('rawPicked === "16:10"'), "Settings.tsx must not remap 3DS auto 16:10 to 16:9");
    assert.ok(!settingsSrc.includes('widescreen === "16:10"'), "Settings.tsx must not remap 3DS 16:10 to 16:9");
    assert.ok(settingsSrc.includes('<Opt k="fpsCap">'), "Settings.tsx must render fpsCap");
    assert.ok(!settingsSrc.includes('{!ctr && <Opt k="fpsCap">'), "Settings.tsx must expose fpsCap for 3DS");
    assert.ok(settingsSrc.includes('const cap30 = g["video.fps_cap"] === "30";'), "30 fps cap must also dim 3D interpolation on 3DS");
  });

  test("Esc and Ctrl K shortcuts are localized in all 6 locales with no hardcoded keycaps (I18N-18)", () => {
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(typeof cat.keys?.escape, "string", `${loc}.json missing keys.escape`);
      assert.equal(typeof cat.keys?.ctrlK, "string", `${loc}.json missing keys.ctrlK`);
    }
    const searchSrc = readFileSync(join(srcDir, "components", "Search.tsx"), "utf8");
    const titleBarSrc = readFileSync(join(srcDir, "components", "TitleBar.tsx"), "utf8");
    const glyphSrc = readFileSync(join(srcDir, "icons", "Glyph.tsx"), "utf8");
    assert.ok(searchSrc.includes('t("keys.escape")'));
    assert.ok(!searchSrc.includes(">Esc<"));
    assert.ok(titleBarSrc.includes('t("keys.ctrlK")'));
    assert.ok(!titleBarSrc.includes(">Ctrl K<"));
    assert.ok(glyphSrc.includes('t("keys.ctrlK")'));
    assert.ok(!glyphSrc.includes('key("Ctrl K")'));
  });

  test("FireIce clears its transition timeout on unmount (LCH-F-06)", () => {
    const src = readFileSync(join(srcDir, "components", "FireIce.tsx"), "utf8");
    assert.match(src, /useEffect\(\(\)\s*=>\s*\(\)\s*=>\s*\{[^}]*clearTimeout\(timer\.current\)/);
  });

  test("locales and release notes follow glossary conventions (I18N-22, I18N-23, I18N-26, I18N-27, I18N-30)", () => {
    const enJson = readFileSync(join(srcDir, "i18n", "locales", "en.json"), "utf8");
    const enNotes = readFileSync(join(srcDir, "i18n", "notes", "en.md"), "utf8");
    assert.doesNotMatch(enJson, /[«»]/, "en.json must not contain French guillemets");
    assert.doesNotMatch(enNotes, /[«»]/, "notes/en.md must not contain French guillemets");
    assert.doesNotMatch(enJson, /\bFull screen\b/i, "en.json must unify Fullscreen");
    assert.doesNotMatch(enNotes, /\bfull screen\b/i, "notes/en.md must unify fullscreen");

    const itJson = readFileSync(join(srcDir, "i18n", "locales", "it.json"), "utf8");
    const itNotes = readFileSync(join(srcDir, "i18n", "notes", "it.md"), "utf8");
    assert.doesNotMatch(itJson, /\b(Cubica|Ibrida)\b/, "it.json must use masculine Cubico/Ibrido");
    assert.doesNotMatch(itJson, /\b(la|della|alla)\s+3D\b/i, "it.json must use masculine il 3D");
    assert.doesNotMatch(itNotes, /\b(la|della|alla)\s+3D\b/i, "notes/it.md must use masculine il 3D");

    const jaJson = readFileSync(join(srcDir, "i18n", "locales", "ja.json"), "utf8");
    const jaNotes = readFileSync(join(srcDir, "i18n", "notes", "ja.md"), "utf8");
    for (const bad of ["まだ未対応", "ゲームパッド", "ワイド画面", "オートA"]) {
      assert.ok(!jaJson.includes(bad), `ja.json must not contain ${bad}`);
      assert.ok(!jaNotes.includes(bad), `notes/ja.md must not contain ${bad}`);
    }
    const jaCat = JSON.parse(jaJson);
    assert.equal(jaCat.settings.renderer.choices.auto, "自動");

    const esJson = readFileSync(join(srcDir, "i18n", "locales", "es.json"), "utf8");
    const esNotes = readFileSync(join(srcDir, "i18n", "notes", "es.md"), "utf8");
    assert.doesNotMatch(esJson, /\bAtaque del Ogro\b/i, "es.json must use ¡La amenaza del Ogro!");
    assert.doesNotMatch(esNotes, /\bAtaque del Ogro\b/i, "notes/es.md must use ¡La amenaza del Ogro!");
    assert.doesNotMatch(esJson, /\bFire Storm\b/, "es.json must not contain spaced Fire Storm");
    const esCat = JSON.parse(esJson);
    assert.equal(esCat.games.ogre, "¡La amenaza del Ogro!");
    assert.equal(esCat.games.full.fireEs, "Inazuma Eleven 2: Tormenta de Fuego");
    assert.equal(esCat.games.full.iceEs, "Inazuma Eleven 2: Ventisca Eterna");
    assert.equal(esCat.settings.mode.fullscreen, "Pantalla completa");
    assert.equal(esCat.settings.widescreen.name, "Pantalla panorámica");
    assert.equal(esCat.settings.vsync.name, "Sincronización vertical");
    assert.equal(esCat.settings.binder.devices.gamepad, "Mando");
    assert.equal(esCat.settings.binder.pressKey, "Pulsa una tecla…");

    const deJson = readFileSync(join(srcDir, "i18n", "locales", "de.json"), "utf8");
    const deNotes = readFileSync(join(srcDir, "i18n", "notes", "de.md"), "utf8");
    assert.doesNotMatch(deJson, /[«»]/, "de.json must not contain French guillemets");
    assert.doesNotMatch(deNotes, /[«»]/, "notes/de.md must not contain French guillemets");
    assert.doesNotMatch(deJson, /\bFire Storm\b/, "de.json must not contain spaced Fire Storm");
    const deCat = JSON.parse(deJson);
    assert.equal(deCat.games.full.fire, "Inazuma Eleven 2: Feuersturm");
    assert.equal(deCat.games.full.ice, "Inazuma Eleven 2: Eissturm");
    assert.equal(deCat.games.full.ogre, "Inazuma Eleven 3: Team Oger greift an!");
    assert.equal(deCat.games.full.bomb, "Inazuma Eleven 3: Explosion");
    assert.equal(deCat.games.full.spark, "Inazuma Eleven 3: Kettenblitz");
    assert.equal(deCat.settings.mode.fullscreen, "Vollbild");
    assert.equal(deCat.settings.widescreen.name, "Breitbild");
    assert.equal(deCat.settings.resolution3d.name, "3D-Auflösung");
    assert.equal(deCat.settings.binder.pressKey, "Taste drücken…");
    assert.equal(deCat.app.close, "Schließen");

    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const text = readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8");
      assert.doesNotMatch(text, /\b\d+×/, `${loc}.json must write ×N instead of N×`);
      assert.doesNotMatch(text, /\s>\s/, `${loc}.json must use › instead of > for breadcrumbs`);
    }
  });
});

// ---------- 9. Editor virtualized list: rendering window, filtering, selection, and localStorage hygiene (LCH-I-03, LCH-P-04) ----------

describe("src/lib/virtualList.ts & Editor/SaveEditor virtualization", () => {
  const players = Array.from({ length: 1500 }, (_, i) => ({
    id: i + 1,
    name: i === 1249 ? "Éclair Fulgurant" : i === 412 ? "Mark Evans" : `Player ${i + 1}`,
    short: i === 1249 ? "Éclair" : i === 412 ? "Mark" : `P${i + 1}`,
  }));
  const items = Array.from({ length: 1024 }, (_, i) => ({
    id: i + 1,
    name: i === 888 ? "Crampons Élite" : `Item ${i + 1}`,
    price: (i + 1) * 10,
  }));

  test("computeVirtualWindow mounts only visible slice + overscan and preserves exact total height across scroll positions", () => {
    const itemHeight = 48;
    const gap = 5;
    const stride = itemHeight + gap;
    const viewportHeight = 480;
    const overscan = 6;
    const expectedTotal = players.length * stride - gap;

    for (const scrollTop of [0, stride * 120, stride * 1249, expectedTotal]) {
      const win = virtualList.computeVirtualWindow({
        totalCount: players.length,
        scrollTop,
        viewportHeight,
        itemHeight,
        gap,
        overscan,
      });
      const renderedCount = win.end - win.start;
      assert.ok(renderedCount > 0 && renderedCount <= 26, `expected compact slice, got ${renderedCount}`);
      const renderedHeight = renderedCount * itemHeight + (renderedCount - 1) * gap;
      assert.equal(win.totalHeight, expectedTotal);
      assert.equal(win.paddingTop + renderedHeight + win.paddingBottom, expectedTotal);
    }

    // Deep scroll to player #1250 (index 1249) makes it directly renderable without any 300-row cap.
    const deepWin = virtualList.computeVirtualWindow({
      totalCount: players.length,
      scrollTop: 1249 * stride,
      viewportHeight,
      itemHeight,
      gap,
      overscan,
    });
    const deepSlice = players.slice(deepWin.start, deepWin.end);
    assert.ok(deepSlice.some((p) => p.id === 1250 && p.name === "Éclair Fulgurant"));

    // Empty and small lists behave cleanly without negative padding.
    assert.deepEqual(
      virtualList.computeVirtualWindow({ totalCount: 0, scrollTop: 500, viewportHeight, itemHeight, gap }),
      { start: 0, end: 0, paddingTop: 0, paddingBottom: 0, totalHeight: 0 },
    );
    const tiny = virtualList.computeVirtualWindow({ totalCount: 3, scrollTop: 5000, viewportHeight, itemHeight, gap });
    assert.equal(tiny.start, 0);
    assert.equal(tiny.end, 3);
    assert.equal(tiny.paddingTop, 0);
    assert.equal(tiny.paddingBottom, 0);

    // Zero viewportHeight before first layout measurement still paints a sane initial window.
    const preMeasure = virtualList.computeVirtualWindow({ totalCount: items.length, scrollTop: 0, viewportHeight: 0, itemHeight: 50, gap: 5 });
    assert.ok(preMeasure.end >= 12 && preMeasure.end < 40);
  });

  test("scrollOffsetForIndex keeps target rows visible without unnecessary movement", () => {
    const opts = { scrollTop: 530, viewportHeight: 480, itemHeight: 48, gap: 5 };
    assert.equal(virtualList.scrollOffsetForIndex(12, opts), 530); // already in view
    assert.equal(virtualList.scrollOffsetForIndex(2, opts), 2 * 53); // above viewport
    assert.equal(virtualList.scrollOffsetForIndex(30, opts), 30 * 53 + 48 - 480); // below viewport
  });

  test("filterByQuery supports accent- and case-insensitive search across large player and item lists", () => {
    // Blank query returns the original list reference with zero extra allocation.
    assert.equal(virtualList.filterByQuery(players, "   ", () => false), players);

    const playerHits = virtualList.filterByQuery(
      players,
      "  ECLAIR ",
      (p, q) => virtualList.foldQuery(p.name).includes(q) || virtualList.foldQuery(p.short).includes(q),
    );
    assert.deepEqual(playerHits.map((p) => p.id), [1250]);

    const itemHits = virtualList.filterByQuery(
      items,
      "crampons elite",
      (it, q) => virtualList.foldQuery(it.name).includes(q),
    );
    assert.deepEqual(itemHits.map((it) => it.id), [889]);

    const none = virtualList.filterByQuery(items, "nonexistent-item", (it, q) => virtualList.foldQuery(it.name).includes(q));
    assert.equal(none.length, 0);
  });

  test("resolveSelectedItem defaults to first filtered hit, selects deep rows, and preserves active edits under search", () => {
    // Default selection picks first filtered item.
    assert.equal(virtualList.resolveSelectedItem(players, players, null)?.id, 1);

    // Selecting row #1250 directly works on the full 1500-player dataset.
    assert.equal(virtualList.resolveSelectedItem(players, players, 1250)?.name, "Éclair Fulgurant");

    // Searching with cleared selection immediately highlights the first search match.
    const markHits = virtualList.filterByQuery(players, "mark", (p, q) => virtualList.foldQuery(p.name).includes(q));
    assert.equal(virtualList.resolveSelectedItem(players, markHits, null)?.id, 413);

    // Renaming the explicitly selected player while search is still active keeps that player open in detail view.
    const renamed = players.map((p) => (p.id === 413 ? { ...p, name: "Mamoru Endou", short: "Endou" } : p));
    const filteredAfterRename = virtualList.filterByQuery(renamed, "mark", (p, q) => virtualList.foldQuery(p.name).includes(q));
    assert.equal(filteredAfterRename.length, 0);
    assert.equal(virtualList.resolveSelectedItem(renamed, filteredAfterRename, 413)?.name, "Mamoru Endou");

    // Empty results with no selection returns undefined.
    assert.equal(virtualList.resolveSelectedItem(players, [], null), undefined);
  });

  test("Editor.tsx and SaveEditor.tsx wire VirtualList without the old 300-row cutoff", () => {
    const editorSrc = readFileSync(join(srcDir, "pages", "Editor.tsx"), "utf8");
    const saveEditorSrc = readFileSync(join(srcDir, "components", "SaveEditor.tsx"), "utf8");
    const vlistSrc = readFileSync(join(srcDir, "components", "VirtualList.tsx"), "utf8");
    assert.ok(editorSrc.includes("<VirtualList"), "Editor.tsx must render lists through VirtualList");
    assert.ok(!editorSrc.includes("const LIMIT = 300"), "Editor.tsx must not hard-cap lists at 300 rows");
    assert.ok(saveEditorSrc.includes("<VirtualList"), "SaveEditor.tsx must render long item/team lists through VirtualList");
    assert.ok(vlistSrc.includes("computeVirtualWindow"), "VirtualList.tsx must compute windowed slices");
  });

  test("rememberRegion avoids redundant localStorage.setItem writes when unchanged (LCH-P-04)", () => {
    harness.resetStorage();
    const fire = { id: "BEEF", game: "ie2", region: "FR", title: "Fire", stem: "ie2firestorm", ready: true, current: true };
    cartridges.rememberRegion(fire);
    cartridges.rememberRegion(fire);
    assert.equal(harness.setItemCalls.length, 1);
    cartridges.rememberRegion({ ...fire, id: "BEEP", region: "EU" });
    assert.equal(harness.setItemCalls.length, 2);
  });

  test("launcher defaults strictly to English, ships no non-MIT backgrounds, shows public bug notice, and pins third-party CI actions", () => {
    // Default launcher language is strictly "en" without system-language sniffing.
    const i18nSrc = readFileSync(join(srcDir, "i18n", "index.ts"), "utf8");
    assert.ok(!i18nSrc.includes("systemLanguage"), "src/i18n/index.ts must not use systemLanguage");
    assert.ok(!i18nSrc.includes("navigator.language"), "src/i18n/index.ts must not sniff navigator.language(s)");
    assert.match(i18nSrc, /const\s+start\s*=\s*saved\s*&&\s*resources\[saved\]\s*\?\s*saved\s*:\s*"en"/);

    // No bundled fire.webp / ice.webp official backgrounds remain.
    assert.equal(existsSync(join(srcDir, "assets", "backgrounds", "fire.webp")), false);
    assert.equal(existsSync(join(srcDir, "assets", "backgrounds", "ice.webp")), false);
    const artSrc = readFileSync(join(srcDir, "lib", "art.tsx"), "utf8");
    const mockSrc = readFileSync(join(srcDir, "data", "mock.ts"), "utf8");
    assert.ok(!artSrc.includes("fire.webp") && !artSrc.includes("ice.webp") && !artSrc.includes("versionBackgrounds"));
    assert.ok(!mockSrc.includes("fire.webp") && !mockSrc.includes("ice.webp"));

    // BugReport form renders the public #bugs visibility notice across all 6 locales.
    const dialogsSrc = readFileSync(join(srcDir, "components", "Dialogs.tsx"), "utf8");
    assert.ok(dialogsSrc.includes('t("report.publicNotice")'));
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(typeof cat.report?.publicNotice, "string", `${loc}.json missing report.publicNotice`);
      assert.ok(cat.report.publicNotice.includes("#bugs"), `${loc}.json report.publicNotice must mention #bugs`);
    }

    // Third-party GitHub Actions in ci.yml and version.yml are pinned by 40-char commit SHA.
    for (const wf of ["ci.yml", "version.yml"]) {
      const yml = readFileSync(join(root, ".github", "workflows", wf), "utf8");
      assert.ok(!yml.includes("dtolnay/rust-toolchain@stable"), `${wf} must pin dtolnay/rust-toolchain by SHA`);
      assert.ok(!yml.includes("Swatinem/rust-cache@v2"), `${wf} must pin Swatinem/rust-cache by SHA`);
      assert.ok(yml.includes("dtolnay/rust-toolchain@e3de266d830a87de7ef0d2a8fd0427848d6e58f1"));
      assert.ok(yml.includes("Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"));
    }
  });
});

// ---------- 10. Nintendo 3DS controls binder diagram (roadmap 7.1) ----------

describe("Nintendo 3DS console diagram & Binder.tsx spots3ds", () => {
  test("src/assets/console/3ds.svg exists, is well-formed 600x660 SVG, and contains zero external URLs or scripts", () => {
    const svgPath = join(srcDir, "assets", "console", "3ds.svg");
    assert.equal(existsSync(svgPath), true, "src/assets/console/3ds.svg must exist");
    const svg = readFileSync(svgPath, "utf8");
    const trimmed = svg.trim();

    assert.ok(trimmed.startsWith('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 660">'), "3ds.svg must declare SVG namespace and 600x660 viewBox");
    assert.ok(trimmed.endsWith("</svg>"), "3ds.svg must close with </svg>");

    // Zero scripts, foreignObject, javascript:/data: URIs, inline event handlers, or external URLs.
    const withoutXmlns = svg.replaceAll('xmlns="http://www.w3.org/2000/svg"', "");
    assert.doesNotMatch(withoutXmlns, /https?:\/\//i, "3ds.svg must not reference external http(s) URLs");
    assert.doesNotMatch(withoutXmlns, /\b(?:xlink:)?href\s*=/i, "3ds.svg must not contain href/xlink:href attributes");
    assert.doesNotMatch(withoutXmlns, /\burl\(\s*['"]?(?!#)/i, "3ds.svg url() references must be internal fragment IDs only");
    assert.doesNotMatch(withoutXmlns, /<script\b/i, "3ds.svg must not contain <script> tags");
    assert.doesNotMatch(withoutXmlns, /<foreignObject\b/i, "3ds.svg must not contain <foreignObject> tags");
    assert.doesNotMatch(withoutXmlns, /\bjavascript:|data:/i, "3ds.svg must not contain javascript: or data: URIs");
    assert.doesNotMatch(withoutXmlns, /\son[a-z]+\s*=/i, "3ds.svg must not contain inline event handlers");

    // Verify balanced XML tags (ignoring comments).
    const noComments = trimmed.replace(/<!--[\s\S]*?-->/g, "");
    const stack = [];
    const tagRe = /<\/?([a-zA-Z][\w:-]*)(?:\s[^<>]*?)?(\/?)>/g;
    let m;
    while ((m = tagRe.exec(noComments)) !== null) {
      const [full, tag, selfClose] = m;
      if (full.startsWith("</")) {
        assert.equal(stack.pop(), tag, `mismatched closing tag </${tag}> in 3ds.svg`);
      } else if (!selfClose) {
        stack.push(tag);
      }
    }
    assert.deepEqual(stack, [], "all tags in 3ds.svg must be cleanly closed");

    // Verify key 3DS hardware features: 5:3 top screen, 4:3 bottom screen, shoulders, Circle Pad, ABXY, SELECT/START.
    assert.ok(svg.includes('width="330" height="198"'), "3ds.svg must draw a 5:3 top screen (330x198)");
    assert.ok(svg.includes('width="240" height="180"'), "3ds.svg must draw a 4:3 bottom touchscreen (240x180)");
    for (const label of [">L<", ">ZL<", ">ZR<", ">R<", ">X<", ">A<", ">B<", ">Y<", ">SELECT<", ">START<"]) {
      assert.ok(svg.includes(label), `3ds.svg must render ${label} control marking`);
    }
  });

  test("Binder.tsx maps every 3DS button (including all buttons3ds) in spots3ds with valid hotspots and non-crossing leader lines", () => {
    const binderSrc = readFileSync(join(srcDir, "components", "Binder.tsx"), "utf8");
    assert.ok(binderSrc.includes('import dsArt from "../assets/console/ds.svg";'), "Binder.tsx must keep ds.svg import");
    assert.ok(binderSrc.includes('import ctrArt from "../assets/console/3ds.svg";'), "Binder.tsx must import 3ds.svg");
    assert.ok(binderSrc.includes("src={is3ds ? ctrArt : dsArt}"), "Binder.tsx must switch console SVG on is3ds");

    const spots3dsMatch = binderSrc.match(/const spots3ds:[\s\S]*?=\s*\{([\s\S]*?)\n\};/);
    assert.ok(spots3dsMatch, "spots3ds table must exist in Binder.tsx");
    const block = spots3dsMatch[1];

    const DX = 200;
    const evalCoord = (expr) => {
      const trimmed = expr.trim();
      const plus = /^DX\s*\+\s*(\d+)$/.exec(trimmed);
      if (plus) return DX + Number(plus[1]);
      if (/^\d+$/.test(trimmed)) return Number(trimmed);
      throw new Error(`unexpected coordinate expression: ${expr}`);
    };
    const expandLine = (raw) => raw.replace(/\$\{DX\s*\+\s*(\d+)\}/g, (_, n) => String(DX + Number(n)));

    const parsed = new Map();
    const rowRe = /^\s*([A-Z0-9_]+):\s*\{\s*x:\s*([^,]+),\s*y:\s*([^,]+),\s*w:\s*(\d+),\s*h:\s*(\d+),\s*r:\s*(\d+),\s*side:\s*"([lr])",\s*row:\s*(\d+),\s*line:\s*`([^`]+)`\s*\},?\s*$/gm;
    let m;
    while ((m = rowRe.exec(block)) !== null) {
      const [, id, xExpr, yExpr, wStr, hStr, rStr, side, rowStr, lineTpl] = m;
      parsed.set(id, {
        x: evalCoord(xExpr),
        y: evalCoord(yExpr),
        w: Number(wStr),
        h: Number(hStr),
        r: Number(rStr),
        side,
        row: Number(rowStr),
        line: expandLine(lineTpl),
      });
    }

    const expectedAll = [...keys.dsButtons, ...keys.buttons3ds];
    for (const btn of keys.buttons3ds) {
      assert.ok(parsed.has(btn), `spots3ds missing 3DS button ${btn}`);
    }
    for (const btn of expectedAll) {
      assert.ok(parsed.has(btn), `spots3ds missing button ${btn}`);
    }
    assert.equal(parsed.size, expectedAll.length, "spots3ds must cover exactly all DS + 3DS console buttons");

    const segmentsByButton = [];
    for (const [id, spot] of parsed) {
      assert.ok(spot.w > 0 && spot.h > 0 && spot.r >= 0, `${id} must have positive hotspot dimensions`);
      assert.ok(spot.x - spot.w / 2 >= 200 && spot.x + spot.w / 2 <= 800, `${id} hotspot x must stay within 600px console width`);
      assert.ok(spot.y - spot.h / 2 >= 0 && spot.y + spot.h / 2 <= 660, `${id} hotspot y must stay within 660px stage height`);
      assert.ok(spot.row > 0 && spot.row < 660, `${id} label row must stay within stage height`);

      // Parse orthogonal SVG path M x y (H x | V y)+ and verify anchor start & hotspot boundary end.
      const tokens = [...spot.line.matchAll(/([MHV])(\d+(?:\s+\d+)?)/g)];
      assert.ok(tokens.length >= 2 && tokens[0][1] === "M", `${id} leader line must be a valid orthogonal SVG path`);
      const [startX, startY] = tokens[0][2].split(/\s+/).map(Number);
      assert.equal(startX, spot.side === "l" ? 184 : 816, `${id} leader line must start at its column edge`);
      assert.equal(startY, spot.row, `${id} leader line must start at its label row`);

      let cx = startX;
      let cy = startY;
      const segs = [];
      for (const [, cmd, val] of tokens.slice(1)) {
        const n = Number(val);
        const nx = cmd === "H" ? n : cx;
        const ny = cmd === "V" ? n : cy;
        segs.push({ x1: cx, y1: cy, x2: nx, y2: ny });
        cx = nx;
        cy = ny;
      }
      const left = spot.x - spot.w / 2;
      const right = spot.x + spot.w / 2;
      const top = spot.y - spot.h / 2;
      const bottom = spot.y + spot.h / 2;
      const onEdge =
        ((cx === left || cx === right) && cy >= top && cy <= bottom) ||
        ((cy === top || cy === bottom) && cx >= left && cx <= right);
      assert.ok(onEdge, `${id} leader line endpoint (${cx},${cy}) must land on hotspot edge [${left}..${right}, ${top}..${bottom}]`);
      segmentsByButton.push([id, segs]);
    }

    // Verify no two 3DS leader lines cross each other.
    const segsIntersect = (a, b) => {
      const aHoriz = a.y1 === a.y2;
      const bHoriz = b.y1 === b.y2;
      const axMin = Math.min(a.x1, a.x2), axMax = Math.max(a.x1, a.x2);
      const ayMin = Math.min(a.y1, a.y2), ayMax = Math.max(a.y1, a.y2);
      const bxMin = Math.min(b.x1, b.x2), bxMax = Math.max(b.x1, b.x2);
      const byMin = Math.min(b.y1, b.y2), byMax = Math.max(b.y1, b.y2);
      if (aHoriz && bHoriz) return a.y1 === b.y1 && axMin <= bxMax && bxMin <= axMax;
      if (!aHoriz && !bHoriz) return a.x1 === b.x1 && ayMin <= byMax && byMin <= ayMax;
      const h = aHoriz ? { xMin: axMin, xMax: axMax, y: a.y1 } : { xMin: bxMin, xMax: bxMax, y: b.y1 };
      const v = aHoriz ? { x: b.x1, yMin: byMin, yMax: byMax } : { x: a.x1, yMin: ayMin, yMax: ayMax };
      return v.x >= h.xMin && v.x <= h.xMax && h.y >= v.yMin && h.y <= v.yMax;
    };
    for (let i = 0; i < segmentsByButton.length; i++) {
      for (let j = i + 1; j < segmentsByButton.length; j++) {
        const [idA, segsA] = segmentsByButton[i];
        const [idB, segsB] = segmentsByButton[j];
        for (const sa of segsA) {
          for (const sb of segsB) {
            assert.equal(segsIntersect(sa, sb), false, `leader lines for ${idA} and ${idB} must not cross`);
          }
        }
      }
    }

    // Localized 3DS binder strings exist across all six locales.
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(typeof cat.settings?.binder?.howTo3ds, "string", `${loc}.json missing settings.binder.howTo3ds`);
      assert.equal(typeof cat.settings?.binder?.chosenNote3ds, "string", `${loc}.json missing settings.binder.chosenNote3ds`);
    }
  });
});

// ---------- 11. All 19 retail cartridges & dual EU 3DS language packs ----------

describe("all 19 retail cartridges & region grouping", () => {
  test("mock catalog lists all 19 supported retail cartridges with distinct EU 3DS language packs", async () => {
    const mock = await import("../src/data/mock.ts");
    assert.equal(mock.games.length, 19);
    assert.equal(mock.games.every((g) => g.supported !== false), true);
    assert.deepEqual(
      mock.games.map((g) => g.id),
      [
        "BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI",
        "YEEF", "YEEP", "YEEI", "YEES", "YEEJ",
        "AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ",
      ],
    );

    // Every game's short and full title resolves cleanly in en.json.
    for (const g of mock.games) {
      assert.notEqual(lookupEn(g.nameKey), g.nameKey, `missing i18n key ${g.nameKey}`);
      const fullKey = g.nameKey.replace("games.", "games.full.");
      assert.notEqual(lookupEn(fullKey), fullKey, `missing i18n key ${fullKey}`);
    }

    // Region code mapping covers Spain (S), Italy (I), Japan (J), and EU-2 (Z).
    assert.equal(source.regionOfCode("BEES"), "ES");
    assert.equal(source.regionOfCode("BEEI"), "IT");
    assert.equal(source.regionOfCode("YEES"), "ES");
    assert.equal(source.regionOfCode("YEEJ"), "JP");
    assert.equal(source.regionOfCode("AXGP"), "EU");
    assert.equal(source.regionOfCode("AXGZ"), "EU");

    // IE1 has 5 regions (FR, EU, IT, ES, JP), IE2 has 4 (FR, EU, ES, IT), IE3 splits EU into 2 language packs.
    assert.deepEqual(cartridges.regionsOf(mock.games, "ie1").map((r) => r.key), ["FR", "EU", "IT", "ES", "JP"]);
    assert.deepEqual(cartridges.regionsOf(mock.games, "ie2").map((r) => r.key), ["FR", "EU", "ES", "IT"]);
    const ie3Regions = cartridges.regionsOf(mock.games, "ie3");
    assert.deepEqual(ie3Regions.map((r) => r.key), ["EU:en,fr,de", "EU:en,es,it"]);
    assert.deepEqual(ie3Regions[0].versions.map((v) => v.id), ["AXGP", "AXBP", "AXSP"]);
    assert.deepEqual(ie3Regions[1].versions.map((v) => v.id), ["AXGZ", "AXBZ", "AXSZ"]);
  });

  test("regionInUse, rememberRegion, and switchTo preserve 3DS edition across EU language packs and support legacy EU storage", async () => {
    const mock = await import("../src/data/mock.ts");
    harness.resetStorage();
    const allReady = mock.games.map((g) => ({ ...g, ready: true, current: g.id === "AXBP" }));

    assert.equal(cartridges.regionKey(allReady.find((g) => g.id === "AXBP")), "EU:en,fr,de");
    assert.equal(cartridges.regionKey(allReady.find((g) => g.id === "AXBZ")), "EU:en,es,it");
    assert.equal(cartridges.regionKey(allReady.find((g) => g.id === "BEES")), "ES");
    assert.equal(cartridges.regionInUse(allReady, "ie3"), "EU:en,fr,de");

    // Switching from Bomb Blast (En,Fr,De) to the En,Es,It pack lands on Bomb Blast (AXBZ), not Team Ogre.
    assert.equal(cartridges.switchTo(allReady, "ie3", "EU:en,es,it")?.id, "AXBZ");
    // Switching from Ogre (En,Es,It) to En,Fr,De lands on AXGP.
    const onOgreEsIt = allReady.map((g) => ({ ...g, current: g.id === "AXGZ" }));
    assert.equal(cartridges.switchTo(onOgreEsIt, "ie3", "EU:en,fr,de")?.id, "AXGP");

    // Remembered 3DS pack persists across games; legacy "EU" storage falls back to first owned EU pack.
    cartridges.rememberRegion(onOgreEsIt.find((g) => g.id === "AXGZ"));
    const onIe2 = allReady.map((g) => ({ ...g, current: g.id === "BEEF" }));
    assert.equal(cartridges.regionInUse(onIe2, "ie3"), "EU:en,es,it");

    localStorage.setItem("ie.region.ie3", "EU");
    assert.equal(cartridges.regionInUse(onIe2, "ie3"), "EU:en,fr,de");
  });
});

// ---------- 12. Spanish (es) & German (de) first-class language parity ----------

describe("Spanish (es) and German (de) full language parity", () => {
  test("src/i18n/index.ts registers es and de in fullLanguages while keeping first-launch default strictly en", () => {
    const i18nSrc = readFileSync(join(srcDir, "i18n", "index.ts"), "utf8");
    const parseArray = (name) =>
      (i18nSrc.match(new RegExp(`export\\s+const\\s+${name}\\s*=\\s*\\[([^\\]]*)\\]`))?.[1] ?? "")
        .match(/["']([\w-]+)["']/g)?.map((s) => s.slice(1, -1)) ?? [];
    assert.deepEqual(parseArray("fullLanguages"), ["en", "fr", "it", "ja", "es", "de"]);
    // The pause menu gets the launcher's language as it is; the game has English for the others.
    assert.match(i18nSrc, /gameLanguageOf = \(code: string\) => code\.toLowerCase\(\)/);
    assert.match(i18nSrc, /const\s+start\s*=\s*saved\s*&&\s*resources\[saved\]\s*\?\s*saved\s*:\s*"en"/);

    // DisplayNames for es and de capitalize cleanly to Español and Deutsch.
    const display = (code) => {
      const n = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
      return n.charAt(0).toUpperCase() + n.slice(1);
    };
    assert.equal(display("es"), "Español");
    assert.equal(display("de"), "Deutsch");
  });

  test("es.json and de.json load cleanly with full key parity, and es.md / de.md release notes resolve via notesOf", async () => {
    const leaves = (o, p = "") =>
      typeof o !== "object" || o === null ? [[p, o]] : Object.entries(o).flatMap(([k, v]) => leaves(v, p ? `${p}.${k}` : k));
    const enLeaves = new Map(leaves(enCatalog));

    for (const code of ["es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${code}.json`), "utf8"));
      const got = new Map(leaves(cat));
      assert.equal(got.size, enLeaves.size, `${code}.json leaf key count must match en.json`);
      for (const [k, v] of got) {
        assert.ok(enLeaves.has(k), `${code}.json has unknown key ${k}`);
        assert.equal(typeof v, "string", `${code}.json key ${k} must be a string`);
      }
    }

    const { releaseText } = await import("./notes-lib.mjs");
    const ver = readFileSync(join(root, "src-tauri", "Cargo.toml"), "utf8").match(/^version = "([^"]+)"/m)[1];
    const combined = releaseText(ver);
    assert.ok(combined.includes("<!-- lang:es -->"), "combined release text must include es block");
    assert.ok(combined.includes("<!-- lang:de -->"), "combined release text must include de block");

    const esSections = updates.notesOf(combined, "es-ES");
    assert.equal(esSections[0].title, "Añadido");
    assert.ok(esSections[0].items.length > 0);

    const deSections = updates.notesOf(combined, "de-DE");
    assert.equal(deSections[0].title, "Hinzugefügt");
    assert.ok(deSections[0].items.length > 0);
  });

  test("Spanish and German docs exist, include accurate iOS FAQ, and contain zero direct .exe links", () => {
    const docPaths = [
      join(root, "docs", "faq.es.md"),
      join(root, "docs", "faq.de.md"),
      join(root, "docs", "player-guide.es.md"),
      join(root, "docs", "player-guide.de.md"),
      join(root, "docs", "lang", "README.es.md"),
      join(root, "docs", "lang", "README.de.md"),
    ];
    for (const p of docPaths) {
      assert.equal(existsSync(p), true, `missing documentation file ${p}`);
      const md = readFileSync(p, "utf8");
      assert.doesNotMatch(md, /href=["'][^"']*\.exe["']/i, `${p} must not link directly to an .exe`);
      assert.doesNotMatch(md, /\]\([^)]*\.exe\)/i, `${p} must not link directly to an .exe`);
    }
    for (const faq of [join(root, "docs", "faq.es.md"), join(root, "docs", "faq.de.md")]) {
      const md = readFileSync(faq, "utf8");
      assert.match(md, /iOS/i, `${faq} must include iOS FAQ`);
      assert.match(md, /App Store/i, `${faq} must mention App Store`);
      assert.match(md, /sideloading/i, `${faq} must mention sideloading`);
    }
  });
});

// ---------- 13. Decision 0014 Jalon B/C: legal consents, DSA sanctions/appeals, Accept-Language & reports ----------

describe("Decision 0014 Jalon B/C account legal & moderation client", () => {
  test("normalizeServerLang and legalDocUrl enforce 6 server languages and safe URLs", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    assert.equal(cloud.normalizeServerLang(undefined), "en");
    assert.equal(cloud.normalizeServerLang(""), "en");
    assert.equal(cloud.normalizeServerLang("pt-BR"), "en");
    assert.equal(cloud.normalizeServerLang("fr-FR"), "fr");
    assert.equal(cloud.normalizeServerLang("IT"), "it");
    assert.equal(cloud.normalizeServerLang("ja_JP"), "ja");
    assert.equal(cloud.normalizeServerLang("es-ES"), "es");
    assert.equal(cloud.normalizeServerLang("de-AT"), "de");

    assert.equal(
      cloud.legalDocUrl("https://api.ierecomp.com/", "terms", "fr-FR"),
      "https://api.ierecomp.com/terms?lang=fr",
    );
    assert.equal(
      cloud.legalDocUrl("http://127.0.0.1:8080/", "privacy", "de-DE"),
      "http://127.0.0.1:8080/privacy?lang=de",
    );
    assert.equal(
      cloud.legalDocUrl("http://localhost:3000", "terms", "unknown"),
      "http://localhost:3000/terms?lang=en",
    );
    // Reject non-loopback HTTP, query/fragment injection, empty URLs, and unknown doc kinds.
    assert.equal(cloud.legalDocUrl("http://api.ierecomp.com", "terms", "en"), null);
    assert.equal(cloud.legalDocUrl("http://localhost.evil.example", "terms", "en"), null);
    assert.equal(cloud.legalDocUrl("https://api.ierecomp.com?x=1", "terms", "en"), null);
    assert.equal(cloud.legalDocUrl(null, "terms", "en"), null);
    assert.equal(cloud.legalDocUrl("https://api.ierecomp.com", "cookies", "en"), null);
  });

  test("pendingLegalConsents detects missing and outdated versions without false positives before load", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    assert.deepEqual(cloud.pendingLegalConsents(null, { terms: "2026-12-16", privacy: "2026-12-16" }), []);

    const noneAccepted = cloud.pendingLegalConsents({
      currentVersions: { terms: "2026-12-16", privacy: "2026-12-17" },
      consents: [],
    });
    assert.deepEqual(noneAccepted, [
      { kind: "terms", requiredVersion: "2026-12-16", acceptedVersion: null },
      { kind: "privacy", requiredVersion: "2026-12-17", acceptedVersion: null },
    ]);

    const partial = cloud.pendingLegalConsents({
      currentVersions: { terms: "2026-12-16", privacy: "2026-12-17" },
      consents: [
        { id: "c1", docKind: "terms", docVersion: "2026-12-16", acceptedAt: "2026-12-16T10:00:00Z", ipTruncated: "192.0.2.0/24" },
        { id: "c2", docKind: "privacy", docVersion: "2026-10-01", acceptedAt: "2026-10-01T10:00:00Z", ipTruncated: "192.0.2.0/24" },
      ],
    });
    assert.deepEqual(partial, [
      { kind: "privacy", requiredVersion: "2026-12-17", acceptedVersion: "2026-10-01" },
    ]);

    // Falls back to policy.legalVersions when currentVersions fields are empty.
    const fromPolicy = cloud.pendingLegalConsents(
      { currentVersions: { terms: "", privacy: "" }, consents: [] },
      { terms: "2026-12-16", privacy: "" },
    );
    assert.deepEqual(fromPolicy, [
      { kind: "terms", requiredVersion: "2026-12-16", acceptedVersion: null },
    ]);
  });

  test("legalNotices uses the server's notices, or the documents by name from an older server", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    const versions = { terms: "2026-12-22", privacy: "2026-12-22.2" };
    const notice = { docKind: "terms", docVersion: "2026-12-22", previousVersion: "2026-12-16", summary: ["What changed"] };
    assert.deepEqual(cloud.legalNotices({ currentVersions: versions, consents: [], pending: [notice] }), [notice]);
    // The server says that nothing is left: nothing is asked, whatever the versions say.
    assert.deepEqual(cloud.legalNotices({ currentVersions: versions, consents: [], pending: [] }), []);
    assert.deepEqual(cloud.legalNotices({ currentVersions: versions, consents: [], pending: null }), [
      { docKind: "terms", docVersion: "2026-12-22", previousVersion: null, summary: [] },
      { docKind: "privacy", docVersion: "2026-12-22.2", previousVersion: null, summary: [] },
    ]);
    assert.deepEqual(cloud.legalNotices(null), []);
    assert.equal(cloud.isTermsNotAccepted('{"code":"online.errors.termsNotAccepted","params":{},"message":""}'), true);
    assert.equal(cloud.isTermsNotAccepted(new Error("online.errors.banned")), false);
  });

  test("sanctionLifecycleState, canAppealSanction, validateAppealText, and applyAppealToSanctions match DSA Art. 17 rules", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    const activeMute = {
      id: "s-1", kind: "mute", scope: "online", reasonCode: "chat_abuse", reasonText: "Spam",
      issuedAt: "2026-12-15T10:00:00Z", expiresAt: "2026-12-22T10:00:00Z", revokedAt: null,
      active: true, appealStatus: "none", appealText: null, appealedAt: null, decidedAt: null, decidedNote: null,
    };
    const revokedWarn = { ...activeMute, id: "s-2", active: false, revokedAt: "2026-12-16T08:00:00Z", appealStatus: "overturned" };
    const expiredMute = { ...activeMute, id: "s-3", active: false, revokedAt: null, appealStatus: "none" };
    const pendingAppeal = { ...activeMute, id: "s-4", appealStatus: "pending" };

    assert.equal(cloud.sanctionLifecycleState(activeMute), "active");
    assert.equal(cloud.sanctionLifecycleState(revokedWarn), "revoked");
    assert.equal(cloud.sanctionLifecycleState(expiredMute), "expired");

    assert.equal(cloud.canAppealSanction(activeMute), true);
    assert.equal(cloud.canAppealSanction(expiredMute), true);
    assert.equal(cloud.canAppealSanction(revokedWarn), false);
    assert.equal(cloud.canAppealSanction(pendingAppeal), false);

    assert.deepEqual(cloud.validateAppealText("   "), { ok: false, code: "account.badAppealText" });
    assert.deepEqual(cloud.validateAppealText("a".repeat(2001)), { ok: false, code: "account.badAppealText" });
    assert.deepEqual(cloud.validateAppealText("bell\x07char"), { ok: false, code: "account.badAppealText" });
    assert.deepEqual(cloud.validateAppealText("  Line 1\nLine 2\t😊  "), { ok: true, text: "Line 1\nLine 2\t😊" });
    assert.equal(cloud.validateAppealText("😀".repeat(2000)).ok, true);

    const updated = cloud.applyAppealToSanctions([activeMute, revokedWarn], {
      id: "s-1",
      appealStatus: "pending",
      appealText: "Please review",
      appealedAt: "2026-12-16T19:00:00Z",
    });
    assert.equal(activeMute.appealStatus, "none", "must not mutate original sanction");
    assert.equal(updated[0].appealStatus, "pending");
    assert.equal(updated[0].appealText, "Please review");
    assert.equal(updated[1].appealStatus, "overturned");
  });

  test("sanctionReason and sanctionRemaining explain the automatic chat mute in the player's language", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    const autoMute = {
      id: "s-9", kind: "mute", scope: "online", reasonCode: "chat_filter_repeated",
      reasonText: "Automatic mute for 60 minutes: 5 messages blocked by the chat filter within 10 minutes.",
      issuedAt: "2026-12-21T10:00:00Z", expiresAt: "2026-12-21T11:00:00Z", revokedAt: null,
      active: true, appealStatus: "none", appealText: null, appealedAt: null, decidedAt: null, decidedNote: null,
    };
    assert.deepEqual(cloud.sanctionReason(autoMute), {
      key: "account.sanctions.reasons.chat_filter_repeated",
      values: { minutes: 60 },
    });
    assert.deepEqual(cloud.sanctionReason({ ...autoMute, expiresAt: null }), {
      key: "account.sanctions.reasons.chat_filter_repeated_open",
      values: {},
    });
    assert.equal(cloud.sanctionReason({ ...autoMute, reasonCode: "chat_abuse" }), null, "moderator reasons keep the server text");

    const at = (iso) => Date.parse(iso);
    assert.deepEqual(cloud.sanctionRemaining(autoMute, at("2026-12-21T10:15:30Z")), { hours: 0, minutes: 45 });
    assert.deepEqual(
      cloud.sanctionRemaining({ ...autoMute, expiresAt: "2026-12-22T10:00:00Z" }, at("2026-12-21T10:00:00Z")),
      { hours: 24, minutes: 0 },
    );
    assert.equal(cloud.sanctionRemaining(autoMute, at("2026-12-21T11:00:00Z")), null, "over");
    assert.equal(cloud.sanctionRemaining({ ...autoMute, active: false }, at("2026-12-21T10:00:00Z")), null);
    assert.equal(cloud.sanctionRemaining({ ...autoMute, revokedAt: "2026-12-21T10:05:00Z" }, at("2026-12-21T10:10:00Z")), null);
    assert.equal(cloud.sanctionRemaining({ ...autoMute, expiresAt: null }, at("2026-12-21T10:10:00Z")), null);

    const en = JSON.parse(readFileSync(join(srcDir, "i18n/locales/en.json"), "utf8"));
    assert.ok(en.account.sanctions.reasons.chat_filter_repeated.includes("{{minutes}}"));
    assert.ok(en.online.errors.muted && en.online.errors.profanityBlocked && en.online.errors.linksNotAllowed);
  });

  test("cloudErrorText translates both account.errors.* and error.rs errors.account.* codes", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    const apiErr = JSON.stringify({ code: "account.errors.sessionExpired", params: {}, message: "fallback" });
    assert.equal(cloud.cloudErrorText(apiErr, t), lookupEn("account.errors.sessionExpired"));

    const failErr = JSON.stringify({ code: "account.appealAlreadySubmitted", params: {}, message: "English fallback" });
    const frCatalog = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "fr.json"), "utf8"));
    const tFr = (key) => key.split(".").reduce((acc, k) => (acc && typeof acc === "object" ? acc[k] : undefined), frCatalog) ?? "";
    assert.equal(cloud.cloudErrorText(failErr, tFr), frCatalog.errors.account.appealAlreadySubmitted);
  });

  test("Tauri IPC commands pass exact camelCase payloads and Account UI stays strictly gated behind configured", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    harness.resetInvoke(async (cmd, args) => {
      if (cmd === "account_consents") {
        return { currentVersions: { terms: "2026-12-16", privacy: "2026-12-16" }, consents: [] };
      }
      if (cmd === "account_accept_consent") {
        return { id: "c-1", docKind: args.docKind, docVersion: args.docVersion, acceptedAt: "2026-12-16T20:00:00Z", ipTruncated: "192.0.2.0/24" };
      }
      if (cmd === "account_sanctions") return [];
      if (cmd === "account_appeal_sanction") {
        return { id: args.sanctionId, appealStatus: "pending", appealText: args.reason, appealedAt: "2026-12-16T20:05:00Z" };
      }
      if (cmd === "account_open_legal") return null;
      if (cmd === "online_submit_report") {
        return { id: "rep-1", targetAccountId: args.targetId, category: args.category, status: "open", createdAt: "2026-12-16T20:10:00Z" };
      }
      if (cmd === "online_live_matches") {
        return {
          activeCount: 1,
          totalSpectators: 2,
          matches: [
            {
              matchId: "m-1",
              mode: "friendly",
              rated: false,
              phase: "first_half",
              home: { characterId: "c-fr", name: "Mark", cartridge: "YEEF" },
              away: { characterId: "c-es", name: "Axel", cartridge: "YEES" },
              scoreHome: 1,
              scoreAway: 0,
              tick: 120,
              spectatorCount: 2,
              maxSpectators: 20,
              spectatable: true,
              startedAtMs: 1765929600000,
            },
          ],
        };
      }
      return null;
    });

    const consents = await cloud.accountConsents();
    assert.equal(consents.currentVersions.terms, "2026-12-16");
    await cloud.accountAcceptConsent("terms", "2026-12-16");
    await cloud.accountSanctions();
    await assert.rejects(() => cloud.accountAppealSanction("s-1", "   "), /account\.badAppealText/);
    await cloud.accountAppealSanction("s-1", "  My appeal explanation  ");
    await cloud.accountOpenLegal("privacy", "es-ES");
    await cloud.onlineSubmitReport("chat", "acc-target", "Abusive message", { channel: "room" });
    const live = await cloud.onlineLiveMatches();
    assert.equal(live.activeCount, 1);
    assert.equal(live.totalSpectators, 2);
    assert.equal(live.matches[0].away.cartridge, "YEES");

    assert.deepEqual(
      harness.invokeCalls.map((c) => [c.cmd, c.args]),
      [
        ["account_consents", undefined],
        ["account_accept_consent", { docKind: "terms", docVersion: "2026-12-16" }],
        ["account_sanctions", undefined],
        ["account_appeal_sanction", { sanctionId: "s-1", reason: "My appeal explanation" }],
        ["account_open_legal", { docKind: "privacy", lang: "es" }],
        ["online_submit_report", { category: "chat", targetId: "acc-target", reason: "Abusive message", context: { channel: "room" } }],
        ["online_live_matches", undefined],
      ],
    );

    // Strict offline-by-default UI gating: AccountBadge and CloudSaves show nothing
    // without a configured server.
    const accountCloudSrc = sources("components/account", "components/online");
    const settingsSrc = sources("pages/Settings.tsx", "pages/settings");
    assert.equal(accountCloudSrc.match(/if \(!status\?\.configured\) return null;/g)?.length, 2, "the account button and the cloud saves show nothing without a server");
    assert.ok(!settingsSrc.includes("AccountPanel"), "the account has its window and its page, not a third place in Settings");
  });

  test("onlinePlayBlocker names the first thing to fix before « Play online », and the old ticket buttons are gone", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    const ok = { ageDeclared: true, emailVerified: true };
    assert.equal(cloud.onlinePlayBlocker(ok, "YEEF", "YEEF"), null);
    assert.equal(cloud.onlinePlayBlocker(ok, "yeef", "YEEF"), null);
    assert.equal(cloud.onlinePlayBlocker({ ageDeclared: false, emailVerified: false }, "YEEF", "YEEP"), "age");
    assert.equal(cloud.onlinePlayBlocker({ ageDeclared: true, emailVerified: false }, "YEEF", "YEEF"), "email");
    assert.equal(cloud.onlinePlayBlocker(ok, "YEEF", "YEEP"), "cartridge");
    assert.equal(cloud.onlinePlayBlocker(null, "YEES", "YEES"), null);
    const src = sources("components/account", "components/online");
    assert.doesNotMatch(src, /online\.(requestTicket|joinQueue|ticketAdmitted)/, "no raw ticket or manual queue in the window");
    assert.match(src, /onlinePlay\(\)/);
  });

  test("isOnlineIe1Game includes YEES and cloudGroupForGame covers all 13 DS and 6 EU 3DS codes", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    const mk = (id, game, platform = "nds", region = "EU") => ({ id, game, platform, nameKey: "games.ie1", region, art: "a12", ready: true });

    for (const id of ["YEEF", "YEEP", "YEEI", "YEES"]) {
      assert.equal(cloud.isOnlineIe1Game(mk(id, "ie1")), true, `online IE1 must allow ${id}`);
      assert.equal(cloud.cloudGroupForGame(mk(id, "ie1")), "ie1-eu", `cloud group for ${id}`);
    }
    assert.equal(cloud.isOnlineIe1Game(mk("YEEJ", "ie1", "nds", "JP")), false, "YEEJ must stay excluded from EU online");
    assert.equal(cloud.cloudGroupForGame(mk("YEEJ", "ie1", "nds", "JP")), null, "YEEJ must stay excluded from EU cloud");

    for (const id of ["BEEF", "BEBF", "BEEP", "BEBP", "BEES", "BEBS", "BEEI", "BEBI"]) {
      assert.equal(cloud.isOnlineIe1Game(mk(id, "ie2")), false, `IE2 ${id} is not IE1 online`);
      assert.equal(cloud.cloudGroupForGame(mk(id, "ie2")), "ie2-eu", `cloud group for ${id}`);
    }
    assert.equal(cloud.cloudGroupForGame(mk("BEEJ", "ie2", "nds", "JP")), null);

    for (const id of ["AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"]) {
      assert.equal(cloud.isOnlineIe1Game(mk(id, "ie3", "3ds")), false);
      assert.equal(cloud.cloudGroupForGame(mk(id, "ie3", "3ds")), "ie3-eu", `EU 3DS ${id} maps to ie3-eu cloud`);
    }
    assert.equal(cloud.cloudGroupForGame(mk("AXGJ", "ie3", "3ds", "JP")), null, "JP 3DS excluded from EU cloud");
    assert.equal(cloud.cloudGroupForGame(mk("BOEJ", "ie3", "nds", "JP")), null, "JP DS IE3 excluded from EU cloud");

    // Saves3ds wires CloudSaves (strictly gated behind status?.configured) in both active and empty states.
    const savesSrc = readFileSync(join(srcDir, "pages", "Saves.tsx"), "utf8");
    const saves3dsSrc = savesSrc.slice(savesSrc.indexOf("export function Saves3ds"));
    assert.equal((saves3dsSrc.match(/<CloudSaves\b/g) ?? []).length, 2, "Saves3ds should render CloudSaves in active and empty views");
  });
});

// ---------- 14. IE3 3DS comfort parity (second window, fast-forward) & native Metal GPU API ----------

describe("IE3 3DS comfort parity & native Metal GPU API", () => {
  test("rendererApis exposes Metal on macOS, excludes Direct3D 12 on 3DS Windows while keeping it on DS, and effectiveRendererApi maps legacy 3DS d3d12 to auto", () => {
    const winUa = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
    const macUa = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
    const linuxUa = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36";
    const iosUa = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15";

    // DS (!ctr): unchanged on all platforms (Direct3D 12 kept on Windows).
    assert.deepEqual(scale.rendererApis(winUa), ["auto", "d3d11", "d3d12", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(winUa, false), ["auto", "d3d11", "d3d12", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(macUa), ["auto", "metal", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(linuxUa), ["auto", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(iosUa), ["auto", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(""), ["auto", "vulkan", "opengl"]);

    // 3DS (ctr === true): excludes d3d12 on Windows (matching 3DS pause_menu.cpp) while keeping Metal on macOS.
    assert.deepEqual(scale.rendererApis(winUa, true), ["auto", "d3d11", "vulkan", "opengl"]);
    assert.equal(scale.rendererApis(winUa, true).includes("d3d12"), false);
    assert.deepEqual(scale.rendererApis(macUa, true), ["auto", "metal", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(linuxUa, true), ["auto", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis(iosUa, true), ["auto", "vulkan", "opengl"]);
    assert.deepEqual(scale.rendererApis("", true), ["auto", "vulkan", "opengl"]);

    // Legacy 3DS video.api = d3d12 maps to auto without altering DS configs.
    assert.equal(scale.effectiveRendererApi("d3d12", true), "auto");
    assert.equal(scale.effectiveRendererApi("D3D12", true), "auto");
    assert.equal(scale.effectiveRendererApi("d3d12", false), "d3d12");
    assert.equal(scale.effectiveRendererApi("d3d12"), "d3d12");
    assert.equal(scale.effectiveRendererApi("d3d11", true), "d3d11");
    assert.equal(scale.effectiveRendererApi("vulkan", true), "vulkan");
    assert.equal(scale.effectiveRendererApi("metal", true), "metal");
    assert.equal(scale.effectiveRendererApi("opengl", true), "opengl");
    assert.equal(scale.effectiveRendererApi(undefined, true), "auto");
    assert.equal(scale.effectiveRendererApi("", false), "auto");

    for (const api of ["auto", "d3d12", "vulkan", "metal"]) {
      assert.equal(scale.hasGpuShaders(api), true, `GPU shaders must be enabled for ${api}`);
    }
    for (const api of ["d3d11", "opengl", "", undefined]) {
      assert.equal(scale.hasGpuShaders(api), false, `GPU shaders must be disabled for ${String(api)}`);
    }
  });

  test("displayScreenControls and Settings.tsx follow the pause menus: second window and widescreen override the layout", () => {
    // DS: layout shown only when widescreen is off AND second window is off; PiP never shown.
    const dsPlain = scale.displayScreenControls(false, false, false);
    assert.equal(dsPlain.showLayout, true);
    assert.equal(dsPlain.showPip("single"), false);
    assert.equal(dsPlain.effectiveLayout("stacked"), "stacked");

    const dsWide = scale.displayScreenControls(false, true, false);
    assert.equal(dsWide.showLayout, false);
    assert.equal(dsWide.showPip("single"), false);
    assert.equal(dsWide.effectiveLayout("stacked"), "");

    const dsSecond = scale.displayScreenControls(false, false, true);
    assert.equal(dsSecond.showLayout, false);
    assert.equal(dsSecond.showPip("single"), false);
    assert.equal(dsSecond.effectiveLayout("hybrid"), "");

    // 3DS: the same, and the small screen's switch in the Single screen layout only (its pause menu).
    for (const [wide, second] of [[true, false], [true, true], [false, true]]) {
      const c = scale.displayScreenControls(true, wide, second);
      assert.equal(c.showLayout, false);
      assert.equal(c.showPip("single"), false);
      assert.equal(c.effectiveLayout("side-by-side"), "");
    }
    const ctrPlain = scale.displayScreenControls(true, false, false);
    assert.equal(ctrPlain.showLayout, true);
    assert.equal(ctrPlain.showPip("single"), true);
    assert.equal(ctrPlain.showPip("hybrid"), false);
    assert.equal(ctrPlain.effectiveLayout("side-by-side"), "side-by-side");

    const settingsSrc = sources("pages/Settings.tsx", "pages/settings");
    assert.ok(settingsSrc.includes('<Opt k="secondWindow">{toggle("video.second_window")}</Opt>'), "secondWindow must be rendered for both DS and 3DS");
    assert.ok(!settingsSrc.includes('{!ctr && <Opt k="secondWindow">'), "secondWindow must not be hidden on 3DS");
    assert.ok(settingsSrc.includes('const secondWin = on("video.second_window");'), "secondWin must apply to 3DS too");
    assert.ok(settingsSrc.includes("displayScreenControls(ctr, wide, secondWin)"), "Settings.tsx must apply shared DS/3DS visibility rules");
    assert.ok(settingsSrc.includes("rendererApis(userAgent, ctr)"), "Settings.tsx must pass ctr to rendererApis so 3DS hides Direct3D 12");
    assert.ok(settingsSrc.includes('effectiveRendererApi(g["video.api"], ctr)'), "Settings.tsx must map legacy 3DS d3d12 to auto cleanly");
    assert.ok(settingsSrc.includes('t("settings.renderer.desc3ds")'), "Settings.tsx must show the 3DS renderer hint without Direct3D 12");
    assert.ok(settingsSrc.includes('hasGpuShaders(g["video.api"])'), "Settings.tsx must enable GPU shader passes on Metal");
  });

  test("all 6 locales declare Metal renderer choice, 3DS renderer hint without Direct3D 12, and mention Metal in renderer & anti-aliasing descriptions", () => {
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(cat.settings?.renderer?.choices?.metal, "Metal", `${loc}.json missing settings.renderer.choices.metal`);
      assert.ok(cat.settings?.renderer?.desc?.includes("Metal"), `${loc}.json settings.renderer.desc must mention Metal`);
      assert.ok(cat.settings?.renderer?.desc3ds?.includes("Vulkan"), `${loc}.json settings.renderer.desc3ds must mention Vulkan`);
      assert.ok(cat.settings?.renderer?.desc3ds?.includes("Metal"), `${loc}.json settings.renderer.desc3ds must mention Metal`);
      assert.equal(cat.settings?.renderer?.desc3ds?.includes("Direct3D 12"), false, `${loc}.json settings.renderer.desc3ds must not mention Direct3D 12`);
      assert.ok(cat.settings?.antialiasing?.needs?.includes("Metal"), `${loc}.json settings.antialiasing.needs must mention Metal`);
    }
  });

  test("IE3 3DS shortcuts are the DS games' and applyBinding handles shared righttrigger defaults cleanly", () => {
    // Every shortcut of the DS games, and the stylus (ie_config.cpp, kDefaultBindings).
    assert.deepEqual([...keys.actions3ds].sort(), [...keys.actions].sort());
    for (const a of ["rewind", "save_state", "turbo", "pause", "photo_mode", "goal_replay", "touch", "touch_tap"]) assert.ok(keys.actions3ds.includes(a), a);

    assert.equal(keys.defaults3ds.keyboard.fast_forward, "Tab");
    assert.equal(keys.defaults3ds.keyboard.fast_forward_toggle, "F2");
    assert.equal(keys.defaults3ds.gamepad.fast_forward, "righttrigger");
    assert.equal(keys.defaults3ds.gamepad.fast_forward_toggle, "");
    assert.equal(keys.defaults3ds.gamepad.ZR, "", "IE3 never reads ZL and ZR: the triggers rewind and fast forward");
    assert.equal(keys.defaults3ds.gamepad.rewind, "lefttrigger");
    assert.equal(keys.defaults3ds.gamepad.swap_screens, "");

    // All 6 locales provide action names and help sentences for fast_forward and fast_forward_toggle.
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const act of ["fast_forward", "fast_forward_toggle"]) {
        assert.equal(typeof cat.settings?.binder?.actions?.[act], "string", `${loc}.json missing binder action ${act}`);
        assert.equal(typeof cat.settings?.binder?.help?.[act], "string", `${loc}.json missing binder help ${act}`);
      }
    }

    // A player who put ZR on the same trigger: rebinding fast_forward leaves ZR intact.
    const pad3ds = { ...keys.defaults3ds.gamepad, ZR: "righttrigger", swap_screens: "rightstick", touch: "", touch_tap: "" };
    const r1 = keys.applyBinding(pad3ds, keys.actions3ds, "fast_forward", 0, "leftstick");
    assert.equal(r1.next.fast_forward, "leftstick");
    assert.equal(r1.next.ZR, "righttrigger");
    assert.deepEqual(r1.changed, ["fast_forward"]);
    assert.equal(r1.conflict, undefined);

    // Rebinding ZR on 3DS gamepad defaults leaves fast_forward intact.
    const r2 = keys.applyBinding(pad3ds, keys.actions3ds, "ZR", 0, "leftstick");
    assert.equal(r2.next.ZR, "leftstick");
    assert.equal(r2.next.fast_forward, "righttrigger");
    assert.deepEqual(r2.changed, ["ZR"]);
    assert.equal(r2.conflict, undefined);

    // Rebinding A (east) to righttrigger (shared by ZR & fast_forward) swaps east into ZR once
    // and clears fast_forward without duplicating east onto both actions.
    const r3 = keys.applyBinding(pad3ds, keys.actions3ds, "A", 0, "righttrigger");
    assert.equal(r3.next.A, "righttrigger");
    assert.equal(r3.next.ZR, "east");
    assert.equal(r3.next.fast_forward, "");
    assert.deepEqual(r3.conflict, { action: "ZR", swappedWith: "east" });

    // Rebinding fast_forward (righttrigger) onto rightstick (swap_screens) moves rightstick
    // without copying righttrigger (still bound to ZR) onto swap_screens.
    const r4 = keys.applyBinding(pad3ds, keys.actions3ds, "fast_forward", 0, "rightstick");
    assert.equal(r4.next.fast_forward, "rightstick");
    assert.equal(r4.next.swap_screens, "");
    assert.equal(r4.next.ZR, "righttrigger");
    assert.deepEqual(r4.conflict, { action: "swap_screens", swappedWith: null });

    // Normal swap between non-shared actions (A <-> B) still swaps cleanly.
    const r5 = keys.applyBinding(pad3ds, keys.actions3ds, "A", 0, "south");
    assert.equal(r5.next.A, "south");
    assert.equal(r5.next.B, "east");
    assert.deepEqual(r5.conflict, { action: "B", swappedWith: "east" });
  });

  test("GameThumb preserves DS pixelated icons and enables smooth 48x48 scaling for 3DS SMDH icons", () => {
    const artSrc = readFileSync(join(srcDir, "lib", "art.tsx"), "utf8");
    const cssSrc = readFileSync(join(srcDir, "styles", "menus.css"), "utf8");
    assert.match(artSrc, /game\.platform === "3ds"\s*\?\s*"dsicon icon3ds"\s*:\s*"dsicon"/);
    assert.match(cssSrc, /\.dsicon img\s*\{[^}]*object-fit:\s*cover;[^}]*image-rendering:\s*pixelated;/);
    assert.match(cssSrc, /\.dsicon\.icon3ds img\s*\{[^}]*image-rendering:\s*auto;/);
  });
});

// ---------- 15. Roadmap 5.3 Online PvP Hub (Live Matches, Seasonal Leaderboard & Personal History) ----------

describe("Online PvP Hub (5.3 leaderboard, live matches, personal history)", () => {
  test("formatEloDelta, eloDeltaTone, formatMatchScore, matchOutcome, and matchStatusTone handle all edge cases", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    assert.equal(cloud.formatEloDelta(16), "+16");
    assert.equal(cloud.formatEloDelta(-16), "-16");
    assert.equal(cloud.formatEloDelta(0), "0");
    assert.equal(cloud.formatEloDelta(-0), "0");
    assert.equal(cloud.formatEloDelta(14.9), "+14");
    assert.equal(cloud.formatEloDelta(Number.NaN), "0");
    assert.equal(cloud.formatEloDelta(Number.POSITIVE_INFINITY), "0");

    assert.equal(cloud.eloDeltaTone(16), "ok");
    assert.equal(cloud.eloDeltaTone(-16), "err");
    assert.equal(cloud.eloDeltaTone(0), "");
    assert.equal(cloud.eloDeltaTone(Number.NaN), "");

    assert.equal(cloud.formatMatchScore(3, 1), "3 – 1");
    assert.equal(cloud.formatMatchScore(0, 0), "0 – 0");
    assert.equal(cloud.formatMatchScore(null, 1), "—");
    assert.equal(cloud.formatMatchScore(2, undefined), "—");
    assert.equal(cloud.formatMatchScore(Number.NaN, 0), "—");

    assert.equal(cloud.matchOutcome({ status: "completed", myScore: 3, opponentScore: 1 }), "win");
    assert.equal(cloud.matchOutcome({ status: "completed", myScore: 1, opponentScore: 2 }), "loss");
    assert.equal(cloud.matchOutcome({ status: "completed", myScore: 2, opponentScore: 2 }), "draw");
    assert.equal(cloud.matchOutcome({ status: "active", myScore: 1, opponentScore: 0 }), "pending");
    assert.equal(cloud.matchOutcome({ status: "disputed", myScore: 2, opponentScore: 2 }), "pending");
    assert.equal(cloud.matchOutcome({ status: "cancelled", myScore: null, opponentScore: null }), "pending");
    assert.equal(cloud.matchOutcome({ status: "completed", myScore: null, opponentScore: 1 }), "pending");

    assert.equal(cloud.matchStatusTone("active"), "ok");
    assert.equal(cloud.matchStatusTone("disputed"), "warn");
    assert.equal(cloud.matchStatusTone("cancelled"), "err");
    assert.equal(cloud.matchStatusTone("completed"), "");
    assert.equal(cloud.matchStatusTone("unknown"), "");

    // Re-exports in source.ts stay in sync with lib/cloud.ts.
    assert.equal(source.formatEloDelta, cloud.formatEloDelta);
    assert.equal(source.eloDeltaTone, cloud.eloDeltaTone);
    assert.equal(source.formatMatchScore, cloud.formatMatchScore);
    assert.equal(source.matchOutcome, cloud.matchOutcome);
    assert.equal(source.matchStatusTone, cloud.matchStatusTone);
    assert.equal(source.onlineLeaderboard, cloud.onlineLeaderboard);
    assert.equal(source.onlineMyMatches, cloud.onlineMyMatches);
    assert.equal(source.onlineLiveMatches, cloud.onlineLiveMatches);
  });

  test("onlineLeaderboard and onlineMyMatches pass exact IPC payloads and parse server DTOs", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    harness.resetInvoke(async (cmd, args) => {
      if (cmd === "online_leaderboard") {
        return {
          season: args?.season ?? 1,
          entries: [
            {
              rank: 1,
              characterId: "char-fr",
              name: "Mark",
              cartridge: "YEEF",
              elo: 1248,
              wins: 14,
              losses: 3,
              draws: 2,
              updatedAt: "2026-12-17T08:00:00Z",
            },
          ],
        };
      }
      if (cmd === "online_my_matches") {
        return {
          rating: { season: 1, elo: 1032, wins: 4, losses: 2, draws: 1 },
          matches: [
            {
              id: "m-1",
              mode: "ranked",
              status: "completed",
              opponentCharacterId: "char-es",
              opponentName: "Axel",
              opponentCartridge: "YEES",
              myScore: 3,
              opponentScore: 1,
              eloDelta: 16,
              createdAt: "2026-12-17T07:50:00Z",
              finishedAt: "2026-12-17T07:58:00Z",
            },
          ],
        };
      }
      return null;
    });

    const lbDefault = await cloud.onlineLeaderboard();
    assert.equal(lbDefault.season, 1);
    assert.equal(lbDefault.entries[0].name, "Mark");
    const lbSeason3 = await cloud.onlineLeaderboard(3);
    assert.equal(lbSeason3.season, 3);
    const lbClamped = await cloud.onlineLeaderboard(0);
    assert.equal(lbClamped.season, 1);

    const mine = await cloud.onlineMyMatches();
    assert.equal(mine.rating.elo, 1032);
    assert.equal(mine.matches[0].opponentCartridge, "YEES");
    assert.equal(cloud.formatEloDelta(mine.matches[0].eloDelta), "+16");

    assert.deepEqual(
      harness.invokeCalls.map((c) => [c.cmd, c.args]),
      [
        ["online_leaderboard", { season: null }],
        ["online_leaderboard", { season: 3 }],
        ["online_leaderboard", { season: 1 }],
        ["online_my_matches", undefined],
      ],
    );
  });

  test("AccountCloud OnlineHub wires PvP Overview strictly gated behind status.configured with full 6-locale coverage", () => {
    const modalSrc = sources("components/online");

    assert.match(modalSrc, /if\s*\(!status\.configured\)\s*return;/);
    assert.match(modalSrc, /if\s*\(!status\.configured \|\| !status\.signedIn\)\s*return null;/);
    // The live matches, the leaderboard and the club have no page yet: nothing is fetched for them.
    for (const fn of ["onlineLiveMatches(", "onlineLeaderboard(", "onlineMyClub("]) assert.ok(!modalSrc.includes(fn), `${fn} is fetched for no page`);
    assert.ok(modalSrc.includes("onlineMyMatches()"), "OnlineHub must fetch personal matches");
    assert.ok(!modalSrc.includes("profile?.email"), "OnlineHub must never render player emails");
    assert.ok(!modalSrc.includes("profile?.id"), "OnlineHub must never render account IDs");

    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      const pvp = cat.online?.pvp;
      assert.ok(pvp, `${loc}.json missing online.pvp`);
      for (const mode of ["ranked", "friendly"]) {
        assert.equal(typeof pvp.modes?.[mode], "string", `${loc}.json missing online.pvp.modes.${mode}`);
      }
      for (const phase of ["warmup", "first_half", "half_time", "second_half", "extra_time", "penalties", "finished"]) {
        assert.equal(typeof pvp.phases?.[phase], "string", `${loc}.json missing online.pvp.phases.${phase}`);
      }
      for (const st of ["active", "completed", "disputed", "cancelled"]) {
        assert.equal(typeof pvp.statuses?.[st], "string", `${loc}.json missing online.pvp.statuses.${st}`);
      }
    }
  });
});

// ---------- 16. Roadmap 5.2 / 5.4 Online Social & Co-op Hub (Friends, Clubs, Trades, Co-op Milestones) ----------

describe("Online Social & Co-op Hub (5.2 friends, clubs, trades; 5.4 co-op milestones)", () => {
  test("isValidOnlineId, sortOnlineFriends, validateClubName, validateClubTag, clubRoleTone, and summarizeTradeOffer handle edge cases", async () => {
    const cloud = await import("../src/lib/cloud.ts");

    // Path-ID validation mirrors Rust valid_path_id.
    assert.equal(cloud.isValidOnlineId("550e8400-e29b-41d4-a716-446655440000"), true);
    assert.equal(cloud.isValidOnlineId("  club_42  "), true);
    for (const bad of ["", "   ", "../evil", "a/b", "id?x=1", "a..b", "id#frag", "has space", "x".repeat(65)]) {
      assert.equal(cloud.isValidOnlineId(bad), false, `expected invalid ID: ${JSON.stringify(bad)}`);
    }

    // Online friends sort online-first, then case-insensitive alphabetically without mutating input.
    const rawFriends = [
      { id: "1", characterId: "c-3", name: "jude", cartridge: "YEEI", online: false, mapId: null, channelId: null, since: "" },
      { id: "2", characterId: "c-2", name: "Shawn", cartridge: "YEEP", online: true, mapId: 5, channelId: 1, since: "" },
      { id: "3", characterId: "c-1", name: "axel", cartridge: "YEES", online: true, mapId: 2, channelId: 1, since: "" },
      { id: "4", characterId: "c-4", name: "Byron", cartridge: "YEEF", online: false, mapId: null, channelId: null, since: "" },
    ];
    const sorted = cloud.sortOnlineFriends(rawFriends);
    assert.deepEqual(sorted.map((f) => f.name), ["axel", "Shawn", "Byron", "jude"]);
    assert.equal(rawFriends[0].name, "jude", "sortOnlineFriends must not mutate input");

    // Club name and tag validation.
    assert.deepEqual(cloud.validateClubName("  Raimon Eleven  "), { ok: true, name: "Raimon Eleven" });
    assert.deepEqual(cloud.validateClubName("ab"), { ok: false, code: "online.errors.badClubName" });
    assert.deepEqual(cloud.validateClubName("x".repeat(21)), { ok: false, code: "online.errors.badClubName" });
    assert.deepEqual(cloud.validateClubName("Bad\u0007Name"), { ok: false, code: "online.errors.badClubName" });

    assert.deepEqual(cloud.validateClubTag(" rmn "), { ok: true, tag: "RMN" });
    assert.deepEqual(cloud.validateClubTag("ie11"), { ok: true, tag: "IE11" });
    assert.deepEqual(cloud.validateClubTag("A"), { ok: false, code: "online.errors.badClubTag" });
    assert.deepEqual(cloud.validateClubTag("ABCDEF"), { ok: false, code: "online.errors.badClubTag" });
    assert.deepEqual(cloud.validateClubTag("RM!"), { ok: false, code: "online.errors.badClubTag" });

    assert.equal(cloud.clubRoleTone("leader"), "warn");
    assert.equal(cloud.clubRoleTone("officer"), "ok");
    assert.equal(cloud.clubRoleTone("member"), "");
    assert.equal(cloud.clubRoleTone("other"), "");

    assert.deepEqual(cloud.summarizeTradeOffer([]), { items: 0, totalQty: 0 });
    assert.deepEqual(cloud.summarizeTradeOffer(null), { items: 0, totalQty: 0 });
    assert.deepEqual(cloud.summarizeTradeOffer("invalid"), { items: 0, totalQty: 0 });
    assert.deepEqual(
      cloud.summarizeTradeOffer([
        { kind: 1, item_id: 42, qty: 2 },
        { kind: 2, item_id: 7, qty: 3 },
        { kind: 1, item_id: 9 },
      ]),
      { items: 3, totalQty: 6 },
    );

    // Re-exports in source.ts stay in sync with lib/cloud.ts.
    for (const sym of [
      "isValidOnlineId",
      "sortOnlineFriends",
      "validateClubName",
      "validateClubTag",
      "clubRoleTone",
      "summarizeTradeOffer",
      "onlineFriends",
      "onlineSendFriendRequest",
      "onlineAcceptFriendRequest",
      "onlineRemoveFriend",
      "onlineMyClub",
      "onlineCreateClub",
      "onlineJoinClub",
      "onlineLeaveClub",
      "onlineMyTrades",
      "onlineMyCoopMilestones",
    ]) {
      assert.equal(source[sym], cloud[sym], `source.ts must re-export ${sym}`);
    }
  });

  test("social & co-op IPC helpers validate inputs client-side, send exact payloads, and map errors", async () => {
    const cloud = await import("../src/lib/cloud.ts");
    harness.resetInvoke(async (cmd, args) => {
      if (cmd === "online_friends") {
        return {
          friends: [{ id: "fr-1", characterId: "char-es", name: "Axel", cartridge: "YEES", online: true, mapId: 12, channelId: 2, since: "2026-12-17T08:00:00Z" }],
          incomingRequests: [{ id: "fr-in-1", characterId: "char-en", name: "Nathan", cartridge: "YEEP", createdAt: "2026-12-17T08:01:00Z" }],
          outgoingRequests: [],
        };
      }
      if (cmd === "online_send_friend_request") {
        return { id: "fr-new", status: "pending", targetCharacterId: args?.targetCharacterId ?? "char-byron", targetName: args?.targetName ?? "Byron" };
      }
      if (cmd === "online_accept_friend_request") {
        return { id: args?.friendshipId, status: "accepted", friendCharacterId: "char-en" };
      }
      if (cmd === "online_remove_friend") return null;
      if (cmd === "online_my_club") {
        return {
          id: "club-1",
          name: "Raimon Eleven",
          tag: "RMN",
          leaderCharacterId: "char-fr",
          myRole: "leader",
          createdAt: "2026-12-16T12:00:00Z",
          members: [{ characterId: "char-fr", name: "Mark", cartridge: "YEEF", role: "leader", online: true, joinedAt: "2026-12-16T12:00:00Z" }],
        };
      }
      if (cmd === "online_create_club") {
        return { id: "club-1", name: args?.name, tag: args?.tag, leaderCharacterId: "char-fr", myRole: "leader", createdAt: null, members: [] };
      }
      if (cmd === "online_join_club") {
        return { clubId: args?.clubId, name: "Royal Academy", tag: "RYL", role: "member" };
      }
      if (cmd === "online_leave_club") {
        return { status: "disbanded", clubId: "club-1", newLeaderCharacterId: null };
      }
      if (cmd === "online_my_trades") {
        return [{ id: "tr-1", partnerCharacterId: "char-es", partnerName: "Axel", partnerCartridge: "YEES", given: [{ kind: 1, item_id: 42, qty: 2 }], received: [{ kind: 2, item_id: 7, qty: 1 }], completedAt: "2026-12-17T08:10:00Z" }];
      }
      if (cmd === "online_my_coop_milestones") {
        return [{ id: "ms-1", partyId: "party-1", chapter: 3, milestoneId: 102, leaderCharacterId: "char-fr", participantCount: 3, recordedAt: "2026-12-17T08:15:00Z" }];
      }
      return null;
    });

    // Client-side validation rejects invalid inputs BEFORE invoke().
    await assert.rejects(() => cloud.onlineSendFriendRequest({ targetName: "   " }), /online\.errors\.missingTarget/);
    await assert.rejects(() => cloud.onlineSendFriendRequest({ targetCharacterId: "../bad" }), /online\.errors\.badId/);
    await assert.rejects(() => cloud.onlineAcceptFriendRequest("../evil"), /online\.errors\.badId/);
    await assert.rejects(() => cloud.onlineRemoveFriend("a/b"), /online\.errors\.badId/);
    await assert.rejects(() => cloud.onlineCreateClub("ab", "RMN"), /online\.errors\.badClubName/);
    await assert.rejects(() => cloud.onlineCreateClub("Raimon", "A!"), /online\.errors\.badClubTag/);
    await assert.rejects(() => cloud.onlineJoinClub("club?x=1"), /online\.errors\.badId/);
    assert.equal(harness.invokeCalls.length, 0, "invalid inputs must never call invoke()");

    // Verify cloudErrorText translates new online.errors.* codes cleanly.
    const translated = cloud.cloudErrorText(
      new Error(JSON.stringify({ code: "online.errors.clubTagTaken", params: {}, message: "fallback" })),
      t,
    );
    assert.equal(translated, lookupEn("online.errors.clubTagTaken"));

    const fr = await cloud.onlineFriends();
    assert.equal(fr.friends[0].name, "Axel");
    const reqSent = await cloud.onlineSendFriendRequest({ targetName: "  Byron  " });
    assert.equal(reqSent.targetName, "Byron");
    const acc = await cloud.onlineAcceptFriendRequest(" fr-in-1 ");
    assert.equal(acc.status, "accepted");
    await cloud.onlineRemoveFriend(" fr-1 ");

    const club = await cloud.onlineMyClub();
    assert.equal(club?.tag, "RMN");
    const created = await cloud.onlineCreateClub("  Raimon Eleven  ", " rmn ");
    assert.equal(created.tag, "RMN");
    const joined = await cloud.onlineJoinClub(" club-42 ");
    assert.equal(joined.clubId, "club-42");
    const left = await cloud.onlineLeaveClub();
    assert.equal(left.status, "disbanded");

    const trades = await cloud.onlineMyTrades();
    assert.equal(trades.length, 1);
    assert.deepEqual(cloud.summarizeTradeOffer(trades[0].given), { items: 1, totalQty: 2 });

    const coop = await cloud.onlineMyCoopMilestones();
    assert.equal(coop.length, 1);
    assert.equal(coop[0].chapter, 3);
    assert.equal(coop[0].participantCount, 3);

    assert.deepEqual(
      harness.invokeCalls.map((c) => [c.cmd, c.args]),
      [
        ["online_friends", undefined],
        ["online_send_friend_request", { targetName: "Byron", targetCharacterId: null }],
        ["online_accept_friend_request", { friendshipId: "fr-in-1" }],
        ["online_remove_friend", { id: "fr-1" }],
        ["online_my_club", undefined],
        ["online_create_club", { name: "Raimon Eleven", tag: "RMN" }],
        ["online_join_club", { clubId: "club-42" }],
        ["online_leave_club", undefined],
        ["online_my_trades", undefined],
        ["online_my_coop_milestones", undefined],
      ],
    );
  });

  test("OnlineHub gates Social & Co-op hub behind status.configured & character, leaks zero private fields, and covers all 6 locales", () => {
    const modalSrc = sources("components/online");

    assert.match(modalSrc, /if\s*\(!status\.configured\)\s*return;/);
    assert.match(modalSrc, /if\s*\(!status\.configured \|\| !status\.signedIn\)\s*return null;/);
    // Friends is a page of the Multiplayer side: shown only once a character exists.
    assert.match(modalSrc, /character === null \? <CreateCharacter[\s\S]*section === "friends" \? <OnlineFriendsPage/);
    for (const fn of [
      "onlineFriends()",
      "onlineSendFriendRequest(",
      "onlineAcceptFriendRequest(",
      "onlineRemoveFriend(",
      "onlineMyTrades()",
      "onlineMyCoopMilestones()",
    ]) {
      assert.ok(modalSrc.includes(fn), `OnlineHub must wire ${fn}`);
    }
    assert.ok(!modalSrc.includes("profile?.email"), "OnlineHub must never render player emails");
    assert.ok(!modalSrc.includes("profile?.id"), "OnlineHub must never render account IDs");
    assert.ok(!modalSrc.includes("accountId"), "OnlineHub must never render account IDs");

    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const tab of ["online", "character", "friends", "account"]) {
        assert.equal(typeof cat.multi?.tabs?.[tab], "string", `${loc}.json missing multi.tabs.${tab}`);
      }
      for (const role of ["leader", "officer", "member"]) {
        assert.equal(typeof cat.online?.social?.roles?.[role], "string", `${loc}.json missing online.social.roles.${role}`);
      }
      for (const errCode of [
        "badId",
        "missingTarget",
        "playerNotFound",
        "cannotFriendSelf",
        "blocked",
        "friendLimit",
        "friendshipExists",
        "friendNotFound",
        "badClubName",
        "badClubTag",
        "alreadyInClub",
        "clubNameTaken",
        "clubTagTaken",
        "clubFull",
        "clubNotFound",
        "notInClub",
      ]) {
        assert.equal(typeof cat.online?.errors?.[errCode], "string", `${loc}.json missing online.errors.${errCode}`);
      }
    }
  });
});

describe("IE3 3DS achievements (src/data/achievements.ts & locales)", () => {
  const ie3Ids = [
    "first_launch",
    "kickoff_story",
    "first_save",
    "first_4v4_win",
    "first_11v11_win",
    "chapter_02",
    "chapter_03",
    "chapter_04",
    "chapter_05",
    "chapter_06",
    "chapter_07",
    "chapter_08",
    "chapter_09",
    "chapter_10",
    "story_finished",
    "widescreen_match",
    "second_window_pro",
    "speed_runner",
    "photographer",
    "benchmarker",
  ];

  test("rulesFor and achievementsFor handle IE3 3DS 20-achievement catalog alongside IE1 and IE2", () => {
    assert.equal(achievements.rulesFor("ie2").length, 23);
    assert.equal(achievements.rulesFor("ie1").length, 22);
    assert.deepEqual(achievements.rulesFor("ie3").map((r) => r.id), ie3Ids);

    // Before first launch (no save entry yet): all 20 IE3 achievements exist and are locked (0).
    const beforeLaunch = achievements.achievementsFor(undefined, "ie3");
    assert.equal(beforeLaunch.length, 20);
    assert.equal(achievements.unlockedCount(undefined, "ie3"), 0);
    assert.ok(beforeLaunch.every((a) => a.progress === 0));

    // Empty pre-allocated 3DS folder with achievements.json still unlocks runtime achievements only.
    const emptyFolder = source.toSave({
      id: "ie3ogre",
      modified: Date.UTC(2026, 11, 17, 12, 0, 0),
      playFrames: 0,
      chapter: 0,
      finished: false,
      level: 0,
      members: 0,
      player: "",
      team: "",
      code: "AXGP",
      empty: true,
      unlockedAchievements: ["first_launch", "photographer"],
    });
    assert.equal(emptyFolder.empty, true);
    assert.deepEqual(emptyFolder.unlockedAchievements, ["first_launch", "photographer"]);
    const afterLaunch = achievements.achievementsFor(emptyFolder, "ie3");
    assert.equal(achievements.unlockedCount(emptyFolder, "ie3"), 2);
    assert.equal(afterLaunch.find((a) => a.id === "first_launch")?.progress, 1);
    assert.equal(afterLaunch.find((a) => a.id === "photographer")?.progress, 1);
    assert.equal(afterLaunch.find((a) => a.id === "chapter_02")?.progress, 0);
    assert.equal(afterLaunch.find((a) => a.id === "benchmarker")?.progress, 0);

    // Active IE3 save forwards location and unlocks chapter/story rules from both save fields and unlockedAchievements.
    const active = source.toSave({
      id: "ie3ogre",
      modified: Date.UTC(2026, 11, 18, 11, 0, 0),
      playFrames: 2_682_000,
      chapter: 4,
      finished: false,
      level: 28,
      members: 22,
      player: "Mark",
      team: "Inazuma Japan",
      location: "Mark’s Street",
      code: "AXGP",
      unlockedAchievements: ["first_launch", "kickoff_story", "first_save", "first_4v4_win", "first_11v11_win"],
    });
    assert.equal(active.location, "Mark’s Street");
    assert.equal(active.playMinutes, 745);
    const activeAch = achievements.achievementsFor(active, "ie3");
    assert.equal(achievements.unlockedCount(active, "ie3"), 8); // 5 unlocked + chapters 2..4
    assert.equal(activeAch.find((a) => a.id === "chapter_04")?.progress, 1);
    assert.equal(activeAch.find((a) => a.id === "chapter_05")?.progress, 0);
    assert.equal(activeAch.find((a) => a.id === "story_finished")?.progress, 0);

    // Finished story unlocks chapters 2..10 and story_finished even without unlockedAchievements listing them.
    const finished = source.toSave({
      id: "ie3ogre",
      modified: Date.UTC(2026, 11, 18, 12, 0, 0),
      playFrames: 3_600_000,
      chapter: 10,
      finished: true,
      level: 60,
      members: 40,
      player: "Mark",
      team: "Inazuma Japan",
      code: "AXGP",
      unlockedAchievements: ["first_save"],
    });
    assert.equal(achievements.unlockedCount(finished, "ie3"), 11); // first_save + ch 2..10 + story_finished
    assert.equal(achievements.achievementsFor(finished, "ie3").find((a) => a.id === "story_finished")?.progress, 1);
  });

  test("all 20 IE3 3DS achievements have localized name and desc in all 6 full locales", () => {
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(cat.achievements?.ie3Note, undefined, `${loc}.json should remove obsolete achievements.ie3Note`);
      assert.ok(cat.achievements?.list?.chapter?.name && cat.achievements?.list?.chapter?.desc, `${loc}.json missing shared chapter template`);
      for (const id of ie3Ids) {
        if (/^chapter_\d+$/.test(id)) continue; // resolved via achievements.list.chapter.{name,desc}
        const entry = cat.achievements?.ie3?.[id];
        assert.ok(entry && typeof entry.name === "string" && entry.name.trim().length > 0, `${loc}.json missing achievements.ie3.${id}.name`);
        assert.ok(entry && typeof entry.desc === "string" && entry.desc.trim().length > 0, `${loc}.json missing achievements.ie3.${id}.desc`);
      }
    }
  });
});

// ---------- 18. Cartridge UX, original + translated titles, strict Fire/Ice switching, YEEJ preview & dual-name search ----------

describe("cartridge UX, title rule, strict Fire/Ice switching, YEEJ preview & Ctrl K dual-name search", () => {
  const makeT = (loc) => {
    const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
    return (key, params = {}) => {
      let cur = cat;
      for (const p of key.split(".")) {
        if (!cur || typeof cur !== "object") { cur = undefined; break; }
        cur = cur[p];
      }
      if (typeof cur !== "string") return params.defaultValue !== undefined ? String(params.defaultValue) : key;
      return cur.replace(/\{\{\s*(\w+)\s*\}\}/g, (_, k) => (k in params ? String(params[k]) : `{{${k}}}`));
    };
  };

  test("switchTo strictly preserves Fire/Ice and 3DS editions and never silently flips halves across regions", async () => {
    const mock = await import("../src/data/mock.ts");
    // Player owns Fire FR (BEEF), Ice FR (BEBF), and ONLY Fire EU (BEEP) — Ice EU (BEBP) is NOT added.
    const partial = mock.games.map((g) => ({
      ...g,
      ready: ["BEEF", "BEBF", "BEEP", "BEES", "AXGP", "AXBZ"].includes(g.id),
      current: g.id === "BEBF", // currently on Ice FR (Tempête de Glace)
    }));

    // On Ice FR: clicking EU (which only has Fire EU ready) MUST return undefined — NEVER flip to Fire EU!
    assert.equal(cartridges.switchTo(partial, "ie2", "EU"), undefined);
    // Same for ES (which only has Fire ES ready): MUST return undefined!
    assert.equal(cartridges.switchTo(partial, "ie2", "ES"), undefined);
    // Explicit non-strict fallback remains opt-in.
    assert.equal(cartridges.switchTo(partial, "ie2", "EU", { strictEdition: false })?.id, "BEEP");

    // On Fire FR: EU and ES BOTH have Fire ready, so switching lands strictly on Fire EU / Fire ES.
    const onFireFr = partial.map((g) => ({ ...g, current: g.id === "BEEF" }));
    assert.equal(cartridges.switchTo(onFireFr, "ie2", "EU")?.id, "BEEP");
    assert.equal(cartridges.switchTo(onFireFr, "ie2", "ES")?.id, "BEES");

    // Vice versa: when EU only owns Ice EU (BEBP), switching from Fire FR to EU MUST return undefined!
    const onlyIceEu = mock.games.map((g) => ({
      ...g,
      ready: ["BEEF", "BEBF", "BEBP"].includes(g.id),
      current: g.id === "BEEF",
    }));
    assert.equal(cartridges.switchTo(onlyIceEu, "ie2", "EU"), undefined);
    const onIceFr = onlyIceEu.map((g) => ({ ...g, current: g.id === "BEBF" }));
    assert.equal(cartridges.switchTo(onIceFr, "ie2", "EU")?.id, "BEBP");

    // When all 4 (Fire FR, Ice FR, Fire EU, Ice EU) are ready, Fire stays Fire and Ice stays Ice.
    const allFour = mock.games.map((g) => ({
      ...g,
      ready: ["BEEF", "BEBF", "BEEP", "BEBP"].includes(g.id),
      current: g.id === "BEEP",
    }));
    assert.equal(cartridges.switchTo(allFour, "ie2", "FR")?.id, "BEEF");
    const onIceEu = allFour.map((g) => ({ ...g, current: g.id === "BEBP" }));
    assert.equal(cartridges.switchTo(onIceEu, "ie2", "FR")?.id, "BEBF");

    // 3DS: on Team Ogre Attacks! (AXGP), EU:en,es,it only has Bomb Blast (AXBZ) ready -> MUST NOT flip to Bomb!
    const onOgre = partial.map((g) => ({ ...g, current: g.id === "AXGP" }));
    assert.equal(cartridges.switchTo(onOgre, "ie3", "EU:en,es,it"), undefined);

    // hasEditionInRegion matches strict switching exactly for Home disabled buttons.
    const ie2Regs = cartridges.regionsOf(partial, "ie2");
    const euReg = ie2Regs.find((r) => r.key === "EU");
    assert.equal(cartridges.hasEditionInRegion(euReg, "fire"), true);
    assert.equal(cartridges.hasEditionInRegion(euReg, "ice"), false);
    assert.equal(cartridges.regionOfGame(partial, "ie2", "BEBF"), "FR");
    assert.equal(cartridges.regionOfGame(partial, "ie1", "BEBF"), null);
  });

  test("cartridgeTitle keeps original cartridge title in all 6 UI languages and cartridgeSubtitle hides duplicates", async () => {
    const mock = await import("../src/data/mock.ts");
    const byId = (id) => mock.games.find((g) => g.id === id);
    const translators = Object.fromEntries(["en", "fr", "it", "ja", "es", "de"].map((l) => [l, makeT(l)]));

    // Original cartridge titles are invariant across all 6 UI languages.
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const tr = translators[loc];
      assert.equal(cartridges.cartridgeTitle(byId("BEEF"), "short", tr), "Tempête de Feu");
      assert.equal(cartridges.cartridgeTitle(byId("BEEF"), "full", tr), "Inazuma Eleven 2 - Tempête de Feu");
      assert.equal(cartridges.cartridgeTitle(byId("BEEP"), "short", tr), "Firestorm");
      assert.equal(cartridges.cartridgeTitle(byId("BEEP"), "full", tr), "Inazuma Eleven 2: Firestorm");
      assert.equal(cartridges.cartridgeTitle(byId("BEEI"), "short", tr), "Tempesta di Fuoco");
      assert.equal(cartridges.cartridgeTitle(byId("BEES"), "short", tr), "Tormenta de Fuego");
      assert.equal(cartridges.cartridgeTitle(byId("BEBS"), "short", tr), "Ventisca Eterna");
      assert.equal(cartridges.cartridgeTitle(byId("BEBI"), "short", tr), "Bufera di Neve");
      assert.equal(cartridges.cartridgeTitle(byId("YEEJ"), "short", tr), "イナズマイレブン");
      assert.equal(cartridges.cartridgeTitle(byId("AXGP"), "short", tr), "Team Ogre Attacks!");
      assert.equal(cartridges.cartridgeTitle(byId("AXGP"), "full", tr), "Inazuma Eleven 3: Team Ogre Attacks!");
      assert.equal(source.gameName(tr, byId("BEEF")), "Tempête de Feu");
      assert.equal(source.gameName(tr, byId("BEEP")), "Firestorm");
    }

    // French UI subtitles: shown when different, hidden (null) when identical.
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("BEEP")), "Tempête de Feu");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("BEBP")), "Tempête de Glace");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("BEEF")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("BEBF")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("YEEF")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("YEEP")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("YEEJ")), "Inazuma Eleven");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("AXGP")), "Les Ogres attaquent !");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("AXBP")), "Feu Explosif");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, byId("AXSP")), "Foudre Céleste");

    // English UI subtitles.
    assert.equal(cartridges.cartridgeSubtitle(translators.en, byId("BEEF")), "Firestorm");
    assert.equal(cartridges.cartridgeSubtitle(translators.en, byId("BEEP")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.en, byId("AXGP")), null);

    // Japanese, Italian, Spanish, and German UI subtitles.
    assert.equal(cartridges.cartridgeSubtitle(translators.ja, byId("BEEF")), "ファイア");
    assert.equal(cartridges.cartridgeSubtitle(translators.ja, byId("BEBF")), "ブリザード");
    assert.equal(cartridges.cartridgeSubtitle(translators.ja, byId("YEEJ")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.ja, byId("YEEF")), "イナズマイレブン");
    assert.equal(cartridges.cartridgeSubtitle(translators.ja, byId("AXGP")), "ジ・オーガ");
    assert.equal(cartridges.cartridgeSubtitle(translators.it, byId("BEEI")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.it, byId("BEEP")), "Tempesta di Fuoco");
    assert.equal(cartridges.cartridgeSubtitle(translators.es, byId("BEES")), null);
    assert.equal(cartridges.cartridgeSubtitle(translators.es, byId("BEBF")), "Ventisca Eterna");
    assert.equal(cartridges.cartridgeSubtitle(translators.de, byId("BEEF")), "Feuersturm");
    assert.equal(cartridges.cartridgeSubtitle(translators.de, byId("AXBP")), "Explosion");

    // Future kit cartridge fallback uses cartridge title cleanly.
    const futureDe = { id: "BEED", nameKey: "games.fireDe", game: "ie2", region: "DE", title: "Inazuma Eleven 2: Feuersturm" };
    assert.equal(cartridges.cartridgeTitle(futureDe, "short", translators.fr), "Feuersturm");
    assert.equal(cartridges.cartridgeTitle(futureDe, "full", translators.fr), "Inazuma Eleven 2: Feuersturm");
    assert.equal(cartridges.cartridgeSubtitle(translators.fr, futureDe), "Tempête de Feu");
    assert.equal(cartridges.cartridgeSubtitle(translators.de, futureDe), null);
  });

  test("Ctrl K search matches BOTH original cartridge title and UI-translated edition name", async () => {
    const mock = await import("../src/data/mock.ts");
    const buildItems = (loc) => {
      const tr = makeT(loc);
      return mock.games.map((v) => ({
        id: `game:${v.id}`,
        group: tr("search.groups.games"),
        label: [cartridges.cartridgeTitle(v, "short", tr), v.region, format.cartridgeLanguages(v.languages)].filter(Boolean).join(" · "),
        hint: [cartridges.cartridgeSubtitle(tr, v), cartridges.cartridgeTitle(v, "full", tr), tr(`regions.${v.region}`), v.id].filter(Boolean).join(" · "),
        keywords: cartridges.cartridgeSearchText(tr, v, format.cartridgeLanguages(v.languages)),
      }));
    };

    // French UI: searching "Tempête de Feu" finds BOTH BEEF (original) AND BEEP (translated edition name)!
    const frItems = buildItems("fr");
    const byFrTranslated = search.filterItems(frItems, "Tempête de Feu").map((i) => i.id);
    assert.ok(byFrTranslated.includes("game:BEEF"));
    assert.ok(byFrTranslated.includes("game:BEEP"));
    assert.ok(byFrTranslated.includes("game:BEES"));
    assert.ok(byFrTranslated.includes("game:BEEI"));
    assert.ok(!byFrTranslated.includes("game:BEBP"));

    // French UI: searching "Firestorm" finds BEEP by its original cartridge title.
    const byOriginalEn = search.filterItems(frItems, "Firestorm").map((i) => i.id);
    assert.ok(byOriginalEn.includes("game:BEEP"));

    // French UI: searching "Les Ogres" finds AXGP/AXGZ even though their original title is "Team Ogre Attacks!".
    const byFrOgre = search.filterItems(frItems, "Les Ogres").map((i) => i.id);
    assert.ok(byFrOgre.includes("game:AXGP"));
    assert.ok(byFrOgre.includes("game:AXGZ"));
    const byOrigOgre = search.filterItems(frItems, "Team Ogre").map((i) => i.id);
    assert.ok(byOrigOgre.includes("game:AXGP"));

    // Japanese UI: searching "ファイア" finds French BEEF; searching "Tempete" (accent-folded) also finds BEEF.
    const jaItems = buildItems("ja");
    assert.ok(search.filterItems(jaItems, "ファイア").some((i) => i.id === "game:BEEF"));
    assert.ok(search.filterItems(jaItems, "Tempete").some((i) => i.id === "game:BEEF"));
    // French UI: searching "Inazuma Eleven" AND "イナズマイレブン" both find YEEJ.
    assert.ok(search.filterItems(frItems, "Inazuma Eleven").some((i) => i.id === "game:YEEJ"));
    assert.ok(search.filterItems(frItems, "イナズマイレブン").some((i) => i.id === "game:YEEJ"));
  });

  test("Decision Q2=B: YEEJ and the IE3 3DS editions are marked Preview while European IE1 and IE2 cartridges are not", async () => {
    const mock = await import("../src/data/mock.ts");
    for (const id of ["YEEJ", "AXGP", "AXGZ", "AXBP", "AXBZ", "AXSP", "AXSZ"]) {
      assert.equal(cartridges.isPreview(mock.games.find((g) => g.id === id)), true, `${id} must be marked Preview`);
    }
    for (const id of ["YEEF", "YEEP", "YEEI", "YEES", "BEEF", "BEBF", "BEEP", "BEBP"]) {
      assert.equal(cartridges.isPreview(mock.games.find((g) => g.id === id)), false, `${id} must not be marked Preview`);
    }
    const expectedPreview = { en: "Preview", fr: "Aperçu", it: "Anteprima", ja: "プレビュー", es: "Vista previa", de: "Vorschau" };
    for (const [loc, label] of Object.entries(expectedPreview)) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      assert.equal(cat.games.preview, label, `${loc}.json games.preview mismatch`);
      assert.equal(typeof cat.games.previewHint, "string");
      assert.ok(cat.games.previewHint.length > 0);
    }
  });

  test("Decision of 2026-12-19: IE3 without a 3DS kit is Coming soon, with Play shown but disabled", async () => {
    const mock = await import("../src/data/mock.ts");
    const ogre = mock.games.find((g) => g.id === "AXGP");
    // A kit is there (developers: IE_3DS_KIT_DIR or <local>/kit-3ds): as before.
    assert.equal(cartridges.isComingSoon({ ...ogre, playable: true }), false);
    assert.equal(cartridges.isComingSoon({ ...ogre, playable: undefined }), false);
    // No 3DS kit (launcher 0.1.33): every European edition is coming soon.
    for (const g of mock.games.filter((v) => v.platform === "3ds")) {
      assert.equal(cartridges.isComingSoon({ ...g, playable: false }), true, `${g.id} must be Coming soon without a kit`);
    }
    // A DS cartridge waiting for its kit keeps the generic state.
    assert.equal(cartridges.isComingSoon({ ...mock.games.find((g) => g.id === "YEEJ"), playable: false }), false);

    const prepSrc = readFileSync(join(srcDir, "components", "Preparation.tsx"), "utf8");
    const menusSrc = readFileSync(join(srcDir, "components", "Menus.tsx"), "utf8");
    const uiSrc = readFileSync(join(srcDir, "components", "ui.tsx"), "utf8");
    assert.ok(prepSrc.includes("isComingSoon(game)") && prepSrc.includes("prep.comingSoonText") && /<Act [^>]*disabled/.test(prepSrc),
      "Preparation must show the Coming soon screen with a disabled (not hidden) Play button");
    assert.ok(menusSrc.includes("games.comingSoonReady") && menusSrc.includes('<Tag tone="soon"'), "GameMenu must tag IE3 Coming soon");
    assert.ok(uiSrc.includes("disabled={busy || disabled}"), "Act must accept disabled");

    const expected = {
      en: "Inazuma Eleven 3 arrives in its own release soon. Your cartridge is recognised.",
      fr: "Inazuma Eleven 3 arrive bientôt dans sa propre version. Ta cartouche est reconnue.",
    };
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const v of [cat.games.comingSoon, cat.games.comingSoonHint, cat.games.comingSoonReady, cat.prep.comingSoonText]) {
        assert.equal(typeof v, "string", `${loc}.json coming soon key missing`);
        assert.ok(v.length > 0);
      }
      if (expected[loc]) assert.equal(cat.prep.comingSoonText, expected[loc]);
    }
  });

  test("regionStatus computes exact per-edition completion states so partial regions never appear fully Added", async () => {
    const mock = await import("../src/data/mock.ts");
    const sample = mock.games.map((g) => ({
      ...g,
      ready: ["BEEF", "BEBF", "BEEP", "AXGP", "AXBP", "YEEF"].includes(g.id),
    }));
    const ie2 = Object.fromEntries(cartridges.regionsOf(sample, "ie2").map((r) => [r.key, cartridges.regionStatus(r)]));
    assert.equal(ie2.FR.state, "full");
    assert.equal(ie2.FR.ownedCount, 2);
    assert.equal(ie2.FR.totalCount, 2);
    assert.equal(ie2.EU.state, "partial");
    assert.equal(ie2.EU.ownedCount, 1);
    assert.equal(ie2.EU.totalCount, 2);
    assert.equal(ie2.ES.state, "none");
    assert.equal(ie2.ES.ownedCount, 0);

    const ie3 = Object.fromEntries(cartridges.regionsOf(sample, "ie3").map((r) => [r.key, cartridges.regionStatus(r)]));
    assert.equal(ie3["EU:en,fr,de"].state, "partial");
    assert.equal(ie3["EU:en,fr,de"].ownedCount, 2);
    assert.equal(ie3["EU:en,fr,de"].totalCount, 3);
    assert.equal(ie3["EU:en,es,it"].state, "none");

    const unsupported = cartridges.regionStatus({
      key: "KR", region: "KR", languages: ["ko"], supported: false, owned: false,
      versions: [{ id: "YEEK", nameKey: "games.ie1Kr", game: "ie1", region: "KR", art: "a12", ready: false, supported: false }],
    });
    assert.equal(unsupported.state, "unsupported");
  });

  test("UI components wire local browse tabs, original/subtitle titles, YEEJ preview, and per-edition Compatible", () => {
    const menusSrc = readFileSync(join(srcDir, "components", "Menus.tsx"), "utf8");
    const fireIceSrc = readFileSync(join(srcDir, "components", "FireIce.tsx"), "utf8");
    const titleBarSrc = readFileSync(join(srcDir, "components", "TitleBar.tsx"), "utf8");
    const homeSrc = readFileSync(join(srcDir, "pages", "Home.tsx"), "utf8");
    const savesSrc = readFileSync(join(srcDir, "pages", "Saves.tsx"), "utf8");
    const cartSrc = readFileSync(join(srcDir, "components", "Cartridges.tsx"), "utf8");

    assert.ok(menusSrc.includes("setBrowsed"), "GameMenu must browse region tabs locally");
    assert.ok(!menusSrc.includes("switchTo("), "GameMenu region tabs must not hijack active game via switchTo");
    assert.ok(menusSrc.includes("isPreview("), "GameMenu must render YEEJ Preview pill");
    assert.ok(fireIceSrc.includes("cartridgeSubtitle("), "FireIce must render translated subtitle when different");
    assert.ok(titleBarSrc.includes("cartridgeSubtitle(") && titleBarSrc.includes("isPreview("), "TitleBar must apply title rule and Preview pill");
    assert.ok(homeSrc.includes("edition={editionOf(game)}") && homeSrc.includes("isPreview("), "Home must keep RegionSwitch edition-safe and show Preview pill");
    assert.ok(!savesSrc.includes("isPreview("), "the title bar names the cartridge on every page: Saves does not repeat it");
    assert.ok(cartSrc.includes("regionStatus(") && cartSrc.includes("compat-ed"), "Compatible must render per-edition pills and exact ratios");
  });
});


// ---------- 19. Choosing a cartridge: the version chosen is always the one shown and played ----------

describe("cartridge switching: Feu FR → Glace → Feu FR always lands on the version chosen", () => {
  // The owner's set (bug report of 2026-12-18): Tempête de Feu FR, Tempête de Glace FR and
  // Ventisca Eterna ES (Blizzard Spain) — no Spanish Fire cartridge.
  const ownerSet = async (current = "BEEF", owned = ["BEEF", "BEBF", "BEBS"]) => {
    const mock = await import("../src/data/mock.ts");
    return mock.games.map((g) => ({ ...g, ready: owned.includes(g.id), current: g.id === current }));
  };

  /** A Rust side like the real one: `set_version` answers at once, `versions` reads the version
   *  played when it runs and answers only when the test releases it (a slow disk). */
  const backend = (games) => {
    const io = { rust: games.find((g) => g.current)?.id, shown: games, reads: [], sets: [] };
    io.picker = cartridges.versionPicker({
      load: () => {
        const snapshot = cartridges.markCurrent(games, io.rust);
        return new Promise((resolve) => io.reads.push(() => resolve(snapshot)));
      },
      set: (id) => { io.sets.push(id); io.rust = id; return Promise.resolve(); },
      show: (update) => { io.shown = update(io.shown); },
    });
    io.current = () => io.shown.find((g) => g.current);
    /** What App.pickGame does: choose, then (versionChanged) read the versions again. */
    io.pick = async (id) => {
      const chosen = io.picker.choose(id);
      if (!chosen) return null;
      const latest = await chosen;
      void io.picker.reload();
      return latest;
    };
    io.release = async (i) => { io.reads[i](); await new Promise((r) => setTimeout(r, 0)); };
    return io;
  };

  /** The label a version shows: original title, region and cartridge language. */
  const label = (g) => [cartridges.cartridgeTitle(g, "short"), g.region, (g.languages ?? []).join("/")].join(" · ");

  test("(a) Feu FR → Glace FR → Feu FR with slow version reads, in any answer order", async () => {
    for (const order of [[0, 1, 2], [2, 1, 0], [1, 2, 0], [0, 2, 1]]) {
      const io = backend(await ownerSet());
      // First read at startup (no choice yet): BEEF.
      const boot = io.picker.reload();
      await io.release(0); await boot;
      io.reads.length = 0;
      assert.equal(label(io.current()), "Tempête de Feu · FR · fr");

      assert.equal(await io.pick("BEBF"), true);
      assert.equal(label(io.current()), "Tempête de Glace · FR · fr", "Glace shows at once, before the slow read");
      // The menu opened again before the read answered: Feu must still be choosable (was a no-op).
      assert.equal(await io.pick("BEEF"), true);
      assert.equal(label(io.current()), "Tempête de Feu · FR · fr");
      // A third, idle read (art-ready event) while the others are pending.
      void io.picker.reload();
      for (const i of order) await io.release(i);
      assert.equal(io.rust, "BEEF", `Rust side plays Feu (order ${order})`);
      assert.equal(io.current().id, "BEEF", `Feu is shown after every read answered (order ${order})`);
      assert.deepEqual(io.sets, ["BEBF", "BEEF"]);
    }
  });

  test("(a') a stale read started before a choice never puts the previous version back", async () => {
    const io = backend(await ownerSet());
    void io.picker.reload();            // read #0 starts while Feu is played
    await io.pick("BEBF");              // read #1 (Glace)
    await io.pick("BEEF");              // read #2 (Feu)
    await io.release(1);                // Glace answers after Feu was chosen
    assert.equal(io.current().id, "BEEF");
    await io.release(0);
    assert.equal(io.current().id, "BEEF");
    await io.release(2);
    assert.equal(io.current().id, "BEEF");
    // Choosing the version shown again does nothing (no Rust call).
    assert.equal(io.picker.choose("BEEF"), null);
    assert.deepEqual(io.sets, ["BEBF", "BEEF"]);
  });

  test("(b) Feu FR → Glace ES → Feu FR: Spain has no Fire, nothing ever falls back to Glace", async () => {
    const io = backend(await ownerSet());
    await io.pick("BEBS");
    assert.equal(label(io.current()), "Ventisca Eterna · ES · es");
    // The game menu opens on the region of the version played (ES), marked with the dot.
    assert.equal(cartridges.regionInUse(io.shown, "ie2"), "ES");
    assert.equal(cartridges.regionOfGame(io.shown, "ie2", io.current().id), "ES");
    // Its FR tab shows Feu FR and Glace FR; Feu FR is the one picked.
    const fireFr = cartridges.versionIn(io.shown, "ie2", "FR", "fire");
    assert.equal(fireFr.id, "BEEF");
    assert.equal(cartridges.versionIn(io.shown, "ie2", "FR", "ice").id, "BEBF");
    await io.pick(fireFr.id);
    for (let i = 0; i < io.reads.length; i++) await io.release(i);
    assert.equal(label(io.current()), "Tempête de Feu · FR · fr");
    assert.equal(io.rust, "BEEF");
    // The ES tab of the menu shows Tormenta de Fuego as "to add" (not owned), never Glace.
    const fireEs = cartridges.versionIn(io.shown, "ie2", "ES", "fire");
    assert.equal(fireEs.id, "BEES");
    assert.equal(fireEs.ready, false);
  });

  test("(c) region switches keep the edition: Feu FR → ES is refused, never Glace ES", async () => {
    const games = await ownerSet("BEEF");
    // Home's region switch (strict edition): Spain has no Fire.
    assert.equal(cartridges.switchTo(games, "ie2", "ES"), undefined);
    const esRegion = cartridges.ownedRegions(games, "ie2").find((r) => r.key === "ES");
    assert.equal(cartridges.hasEditionInRegion(esRegion, "fire"), false, "ES button disabled on Feu");
    assert.equal(cartridges.hasEditionInRegion(esRegion, "ice"), true);
    // From Glace FR, ES lands on Ventisca Eterna; from Glace ES, FR lands on Glace FR (the edition kept).
    assert.equal(cartridges.switchTo(cartridges.markCurrent(games, "BEBF"), "ie2", "ES")?.id, "BEBS");
    assert.equal(cartridges.switchTo(cartridges.markCurrent(games, "BEBS"), "ie2", "FR")?.id, "BEBF");
    // The game menu's region tabs only browse (they never choose a version).
    const menusSrc = readFileSync(join(srcDir, "components", "Menus.tsx"), "utf8");
    assert.match(menusSrc, /RegionBadge regions=\{regions\} current=\{shown\} activeRegion=\{activeReg\} browse showCounts onPick=\{browseRegion\}/);
  });

  test("(d) Ctrl K, the game menu, Home's region switch and keyboard/gamepad all go through the same picker", () => {
    const appSrc = sources("App.tsx", "app");
    assert.ok(appSrc.includes("versionPicker({ load: loadGames, set: setGame, show: setGames })"));
    assert.ok(appSrc.includes("picker.choose(id)"), "pickGame chooses through the picker");
    assert.ok(!/if \(id === game\.id\) return/.test(appSrc), "no comparison with a possibly stale render");
    assert.ok(appSrc.includes("run: () => (v.ready ? c.pickGame(v.id)"), "Ctrl K picks the exact version");
    assert.ok(appSrc.includes("onPick={pickGame}"), "game menu picks the exact version");
    assert.ok(/const pickRegion = [^\n]*switchTo\(games, f, region\); if \(v\) pickGame\(v\.id\)/.test(appSrc));
    assert.equal((appSrc.match(/\bsetGame\(/g) ?? []).length, 0, "setGame is only called by the picker");
  });

  test("(d') FireIce: a half lit during the transition is played even if the menu closes before the end", () => {
    const src = readFileSync(join(srcDir, "components", "FireIce.tsx"), "utf8");
    assert.match(src, /pending\.current = \(\) => onPick\(g\.id\)/);
    assert.match(src, /useEffect\(\(\)\s*=>\s*\(\)\s*=>\s*\{[^}]*clearTimeout\(timer\.current\);[^}]*pending\.current\?\.\(\)/);
    assert.match(src, /setTimeout\(\(\) => \{ timer\.current = undefined; pending\.current = null;/);
  });

  test("(e) after a restart, the version restored is shown with its own region, whatever the region remembered", async () => {
    harness.resetStorage();
    const io = backend(await ownerSet());
    await io.pick("BEBS");
    cartridges.rememberRegion(io.current());
    await io.pick("BEEF");
    cartridges.rememberRegion(io.current());
    // Restart: the Rust side restores the version played last (launcher.json), the menu follows.
    const restarted = backend(cartridges.markCurrent(await ownerSet(), io.rust));
    const boot = restarted.picker.reload();
    await restarted.release(0); await boot;
    assert.equal(label(restarted.current()), "Tempête de Feu · FR · fr");
    assert.equal(cartridges.regionInUse(restarted.shown, "ie2"), "FR");
    // A region remembered from another session never overrides the version played.
    localStorage.setItem("ie.region.ie2", "ES");
    assert.equal(cartridges.regionInUse(restarted.shown, "ie2"), "FR");
  });

  test("(f) IE1 regions and IE3 editions go through the same picker", async () => {
    const ie1 = backend(await ownerSet("YEEF", ["YEEF", "YEEP", "YEEJ"]));
    await ie1.pick("YEEP");
    await ie1.pick("YEEF");
    await ie1.pick("YEEJ");
    await ie1.pick("YEEF");
    for (const i of [3, 0, 2, 1]) await ie1.release(i);
    assert.equal(ie1.current().id, "YEEF");
    assert.equal(ie1.rust, "YEEF");
    assert.equal(cartridges.regionInUse(ie1.shown, "ie1"), "FR");

    const ie3 = backend(await ownerSet("AXGP", ["AXGP", "AXBP", "AXSP", "AXGZ"]));
    await ie3.pick("AXBP");
    await ie3.pick("AXGP");
    await ie3.pick("AXSP");
    await ie3.pick("AXGZ");
    await ie3.pick("AXGP");
    for (const i of [4, 2, 0, 3, 1]) await ie3.release(i);
    assert.equal(label(ie3.current()), "Team Ogre Attacks! · EU · en/fr/de");
    assert.equal(ie3.rust, "AXGP");
    assert.equal(cartridges.regionInUse(ie3.shown, "ie3"), "EU:en,fr,de");
    // Bomb Blast (En,Fr,De) to the En,Es,It pack: no Bomb Blast there, never Team Ogre.
    assert.equal(cartridges.switchTo(cartridges.markCurrent(ie3.shown, "AXBP"), "ie3", "EU:en,es,it"), undefined);
  });

  test("a refused choice (game running) shows the Rust side's version again", async () => {
    const games = await ownerSet();
    let rust = "BEEF";
    let shown = games;
    const picker = cartridges.versionPicker({
      load: async () => cartridges.markCurrent(games, rust),
      set: async () => { throw new Error("game.alreadyRunning"); },
      show: (update) => { shown = update(shown); },
    });
    await picker.reload();
    await assert.rejects(picker.choose("BEBF"), /alreadyRunning/);
    assert.equal(shown.find((g) => g.current).id, "BEEF");
    assert.equal(picker.shown(), "BEEF");
  });
});

// ---------- Tags: one component, one style (roadmap 2.3.e) ----------
describe("Tag component", () => {
  test("every small label uses <Tag>, the old per-page tag classes are gone, and a tag can never be cut", () => {
    const { readdirSync } = process.getBuiltinModule("node:fs");
    const files = [];
    const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (/\.(tsx|css)$/.test(e.name)) files.push(p); } };
    walk(srcDir);
    const old = /\bcloud-pill\b|\bpreview-tag\b|\bsoon-tag\b|className="(?:rg|origin|origin mark|badge|badge conflict)"|\.compat-total\b/;
    for (const f of files) assert.doesNotMatch(readFileSync(f, "utf8"), old, `${f} still uses an old tag class`);
    const ui = readFileSync(join(srcDir, "components", "ui.tsx"), "utf8");
    assert.match(ui, /export function Tag\(/);
    const css = readFileSync(join(srcDir, "styles", "controls.css"), "utf8");
    const base = css.match(/\n\.tag \{([^}]*)\}/)?.[1] ?? "";
    for (const rule of ["flex: none", "white-space: nowrap", "overflow: visible", "max-width: none", "transform: skewX(var(--skew-icon))"]) {
      assert.ok(base.includes(rule), `.tag must keep "${rule}"`);
    }
  });
});

// ---------- Online character look (roadmap 5.2) ----------
describe("Online player preferences", () => {
  test("Multiplayer › Settings › Online: every setting has a name and a help sentence in the 6 languages, saved through the API", () => {
    const settings = sources("pages/Settings.tsx", "pages/settings");
    const cloud = readFileSync(join(srcDir, "lib", "cloud.ts"), "utf8");
    assert.match(cloud, /invoke<OnlinePreferences>\("online_preferences"\)/);
    assert.match(cloud, /invoke<OnlinePreferences>\("online_set_preferences", \{ patch \}\)/);
    assert.match(settings, /export const multiOnlySettings = \["online"\]/);
    assert.match(settings, /online: \(\) => <OnlinePrefsSection/);
    // The chat filter is shown but has no control: never settable.
    const section = settings.slice(settings.indexOf("export function OnlinePrefsSection"), settings.indexOf("// Settings › In game"));
    assert.match(section, /<Opt k="online.chatFilter"><Tag>/);
    assert.ok(!/chatFilter:/.test(section), "the chat filter must not be changeable");
    const keys = ["appearOffline", "friendRequests", "friendOnlineNotify", "showNames", "chatBubbles", "chatChannel", "chatFilter"];
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      const o = cat.settings?.online;
      assert.equal(typeof cat.settings?.sections?.online, "string", `${loc}: settings.sections.online`);
      for (const k of keys) {
        assert.equal(typeof o?.[k]?.name, "string", `${loc}: settings.online.${k}.name`);
        assert.equal(typeof o?.[k]?.desc, "string", `${loc}: settings.online.${k}.desc`);
      }
      for (const c of ["everyone", "friends_of_friends", "nobody"]) assert.equal(typeof o.friendRequests.choices[c], "string", `${loc}: friendRequests.${c}`);
      for (const c of ["local", "lang", "global"]) assert.equal(typeof o.chatChannel.choices[c], "string", `${loc}: chatChannel.${c}`);
      for (const k of ["privacy", "inGame", "note", "unavailable"]) assert.equal(typeof o[k], "string", `${loc}: settings.online.${k}`);
      for (const k of ["friendRequestsClosed", "friendRequestsFriendsOfFriends", "globalChatAge", "badPreference"]) assert.equal(typeof cat.online?.errors?.[k], "string", `${loc}: online.errors.${k}`);
    }
    // French « tu »: no « vous » in the new texts.
    const fr = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "fr.json"), "utf8")).settings.online;
    assert.ok(!/\bvous\b|\bvotre\b|\bvos\b/i.test(JSON.stringify(fr)));
  });

  test("the game gets the preferences at launch", () => {
    const lib = sources("../src-tauri/src/lib.rs", "../src-tauri/src/commands");
    assert.match(lib, /account::online_preferences\(&root, &base\)\.unwrap_or_default\(\)\.engine_env\(\)/);
    assert.match(lib, /for \(name, value\) in &prefs_env/);
  });
});

describe("Online character look", () => {
  test("the looks match the server list, have a name in all 6 locales, and are chosen at creation and on Character", () => {
    const cloud = readFileSync(join(srcDir, "lib", "cloud.ts"), "utf8");
    const list = cloud.match(/ONLINE_LOOKS = \[([^\]]+)\]/)?.[1].split(",").map((x) => Number(x.trim())) ?? [];
    assert.deepEqual(list, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 30]);
    assert.match(cloud, /invoke<number>\("online_set_look", \{ look \}\)/);
    assert.match(cloud, /invoke<OnlineCharacter>\("online_create_character", \{ cartridge, name, teamName, look \}\)/);
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const id of list) assert.equal(typeof cat.online?.looks?.[id], "string", `${loc}.json missing online.looks.${id}`);
      for (const k of ["title", "change", "save", "cancel", "saved", "hint"]) assert.equal(typeof cat.online?.look?.[k], "string", `${loc}.json missing online.look.${k}`);
      assert.equal(typeof cat.online?.errors?.badLook, "string");
    }
    const hub = sources("components/account", "components/online");
    assert.match(hub, /onlineCreateCharacter\(game\.id, name, team, oneLook \? DEFAULT_LOOK : look\)/);
    assert.match(hub, /onlineSetLook\(draft\)/);
    // Names only: no picture of a character in the launcher.
    const look = readFileSync(join(srcDir, "components", "online", "OnlineLook.tsx"), "utf8");
    assert.ok(!/<img|background-image|\.png/.test(look));
  });

  test("the Multiplayer pages name cartridges by region and language, never by their raw code", () => {
    const hub = sources("components/account", "components/online");
    const body = hub;
    assert.ok(!/<Tag>\{[a-z.]*[cC]artridge\}<\/Tag>/.test(body), "a raw cartridge code is shown");
    assert.ok(!body.includes("server.cartridges.join"), "the server's raw cartridge list is shown");
    assert.ok(!body.includes("online.play.ended"), "a developer message is shown");
  });
});

// ---------- Solo / Multiplayer: two sides of the launcher (owner's decision of 2026-12-21) ----------
describe("Solo and Multiplayer sides", () => {
  test("the Multiplayer side has no solo page, hides the offline shortcuts and solo settings, and is remembered", () => {
    const nav = readFileSync(join(srcDir, "components", "Nav.tsx"), "utf8");
    const multi = nav.match(/export const multiPages[^=]*=\s*\[([\s\S]*?)\];/)?.[1] ?? "";
    for (const id of ["online", "character", "friends", "account", "settings"]) assert.ok(multi.includes(`"${id}"`), `multiPages must list ${id}`);
    // No solo page, and no page for what is not playable online yet (Club, Matches) nor a
    // separate Online save page (it is on Character).
    for (const id of ["saves", "mods", "gallery", "editor", "achievements", "onlineSave", "club", "matches"]) assert.ok(!multi.includes(`"${id}"`), `multiPages must not list ${id}`);
    const binder = readFileSync(join(srcDir, "components", "Binder.tsx"), "utf8");
    for (const a of ["fast_forward", "rewind", "save_state", "load_state", "turbo"]) assert.ok(binder.includes(`"${a}"`), `offlineShortcuts must hide ${a}`);
    const settings = sources("pages/Settings.tsx", "pages/settings");
    assert.match(settings, /soloOnlySettings = \["saves", "android", "play", "about"\]/);
    const app = sources("App.tsx", "app");
    assert.match(app, /setLauncherSettings\(\{ \.\.\.c, mode: m \}\)/);
    assert.match(app, /onMode=\{online \? setMode : undefined\}/);
    // The old « Online mode » button and modal are gone: the Multiplayer pages replace them.
    const cloud = sources("components/account", "components/online");
    assert.ok(!cloud.includes("online.openButton") && !cloud.includes("OnlineIe1Modal"));
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const k of ["solo", "multi", "label", "hint"]) assert.equal(typeof cat.multi?.switch?.[k], "string", `${loc}.json missing multi.switch.${k}`);
    }
  });
});

// ---------- Settings: the game's new options (accessibility, photo mode, speedrun, match difficulty) ----------
describe("Settings: the game's accessibility, In game page and new shortcuts (roadmap 2.3.e)", () => {
  const settings = sources("pages/Settings.tsx", "pages/settings");
  test("every new setting writes the engine's own key", () => {
    for (const k of ["accessibility.color_filter", "accessibility.color_strength", "accessibility.ui_scale", "accessibility.high_contrast", "accessibility.reduce_flashes",
      "accessibility.hold_toggles", "ui.match_stats", "ui.speedrun_timer", "game.match_difficulty"]) assert.ok(settings.includes(`"${k}"`), `Settings.tsx must set ${k}`);
  });
  test("press instead of hold and the In game page stay off the Multiplayer side; IE3 follows has.*", () => {
    assert.match(settings, /!multi && <Opt k="gameA11y\.holdToggles">/);
    assert.match(settings, /g\["has\.accessibility"\] !== "true"\) return null/);
    assert.match(settings, /id !== "play" \|\| hasPlayFeatures\(g\)/);
    assert.match(settings, /has\("match_difficulty"\) && game\?\.id !== "YEEJ"/, "IE1 has the match difficulty too");
    const binder = readFileSync(join(srcDir, "components", "Binder.tsx"), "utf8");
    assert.match(binder, /offlineShortcuts[^\n]*"photo_mode", "goal_replay"/);
    const keys = readFileSync(join(srcDir, "lib", "keys.ts"), "utf8");
    assert.match(keys, /photo_mode: "F10", goal_replay: "G"/);
  });
  test("the 6 catalogs have the new names and help texts", () => {
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const s = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8")).settings;
      assert.equal(typeof s.sections.play, "string", loc);
      for (const k of ["colorFilter", "colorStrength", "menuSize", "highContrast", "reduceFlashes", "holdToggles"]) assert.equal(typeof s.gameA11y[k].desc, "string", `${loc} gameA11y.${k}`);
      for (const k of ["difficulty", "matchStats", "speedrunTimer"]) assert.equal(typeof s.play[k].desc, "string", `${loc} play.${k}`);
      for (const a of ["photo_mode", "goal_replay"]) assert.equal(typeof s.binder.help[a], "string", `${loc} binder.help.${a}`);
    }
  });
});

// ---------- Editor: match rules and the formation editor (roadmap 4.3.b) ----------
describe("src/lib/editorRules.ts: match objectives and formation points", () => {
  test("objectives: friendly kinds, fixed or chosen counts, unknown kinds kept", () => {
    const { OBJECTIVES, countMatters, withKind } = editorRules;
    assert.deepEqual(Object.keys(OBJECTIVES).map(Number), [1, 6, 7, 8]);
    assert.equal(countMatters(1), false); // the most goals: count 1
    assert.equal(countMatters(7), false); // hold: count 0
    assert.equal(countMatters(6), true);
    assert.equal(countMatters(8), true);
    assert.equal(countMatters(3), true, "an unknown kind shows its count");
    assert.deepEqual(withKind({ kind: 8, count: 3 }, 7), { kind: 7, count: 0 });
    assert.deepEqual(withKind({ kind: 7, count: 0 }, 8), { kind: 8, count: 1 });
    assert.deepEqual(withKind({ kind: 8, count: 3 }, 6), { kind: 6, count: 3 });
    assert.deepEqual(withKind({ kind: 6, count: 2 }, 1), { kind: 1, count: 1 });
    assert.deepEqual(withKind({ kind: 6, count: -128 }, 8), { kind: 8, count: 1 });
  });

  test("first half: clock text and the game's range", () => {
    assert.equal(editorRules.clock(900), "15:00");
    assert.equal(editorRules.clock(1800), "30:00");
    assert.equal(editorRules.clock(65), "1:05");
    assert.equal(editorRules.firstHalf(10), 60);
    assert.equal(editorRules.firstHalf(70000), 65535);
    assert.equal(editorRules.firstHalf(600.4), 600);
  });

  test("formation points: one point or the whole place, kept in the field drawn", () => {
    const { movePoints, clampPoint, VIEW, spotsOfPlaces } = editorRules;
    const place = (x, y) => Array.from({ length: 14 }, (_, j) => [x + j, y + j]);
    const places = [place(2048, 3985), place(400, 3000)];
    const one = movePoints(places, 1, 2, 100, -50, false);
    assert.deepEqual(one[0], places[0], "the other places stay");
    assert.deepEqual(one[1][2], [502, 2952]);
    assert.deepEqual(one[1][3], places[1][3], "the other points of the place stay");
    const all = movePoints(places, 1, 0, -10, 10, true);
    assert.ok(all[1].every(([x, y], j) => x === places[1][j][0] - 10 && y === places[1][j][1] + 10));
    const far = movePoints(places, 0, 0, 99999, -99999, false);
    assert.deepEqual(far[0][0], [VIEW.min + VIEW.size, VIEW.min]);
    assert.ok(VIEW.min >= -1024 && VIEW.min + VIEW.size <= 5119, "inside what the game's tools accept");
    assert.equal(clampPoint(12.6), 13);
    assert.deepEqual(spotsOfPlaces([1, 2], [[[-40, 5000]], [[300, 2000]]]), [[1, 0, 4095], [2, 300, 2000]]);
  });

  test("Editor.tsx: rules, formations and the experimental opponent filter are wired", () => {
    const src = readFileSync(join(srcDir, "pages", "Editor.tsx"), "utf8");
    assert.ok(src.includes("<FormationEditor"), "the formations tab uses the formation editor");
    assert.ok(src.includes("editorSave(ps, ts, tms, ms, is, ss, rs, fs)"), "rules and formations are saved");
    assert.ok(/keepRecruited[\s\S]{0,200}editor\.experimental/.test(src), "the opponent filter is marked experimental");
    const fe = readFileSync(join(srcDir, "components", "FormationEditor.tsx"), "utf8");
    assert.ok(fe.includes("usePageKeys") && fe.includes("onKeyDown"), "points move with the keyboard and a controller");
    for (const loc of ["en", "fr", "it", "es", "de", "ja"]) {
      const ed = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8")).editor;
      for (const k of ["goals", "lead", "hold", "steal", "other"]) assert.equal(typeof ed.objectives?.[k], "string", `${loc}: editor.objectives.${k}`);
      for (const k of ["formations", "fmKeys", "fmNote", "experimental", "ruleShared", "firstHalfNote"]) assert.equal(typeof ed[k], "string", `${loc}: editor.${k}`);
    }
  });
});

describe("IE2 online (roadmap 5.8)", () => {
  test("the Multiplayer side offers IE1 / IE2 from the server, scopes account calls and launches IE2 online", () => {
    const cloud = readFileSync(join(srcDir, "lib", "cloud.ts"), "utf8");
    assert.match(cloud, /ie2: \["BEEF", "BEBF"\]/);
    assert.match(cloud, /invoke\("online_set_game", \{ game \}\)/);
    assert.match(cloud, /export function isOtherIe2Edition/);
    const multi = readFileSync(join(srcDir, "pages", "Multiplayer.tsx"), "utf8");
    // The choice only when the server opens more than one game; the hub waits for the game to be set.
    assert.match(multi, /openGames\.length > 1 && .*<GamePick/);
    assert.match(multi, /gameSet === onlineGame/);
    const hub = sources("components/account", "components/online");
    // No PvP, look picker or avatar editor where the server does not offer them.
    assert.match(hub, /pvp \? onlineMyMatches\(\)/);
    assert.match(hub, /\{hasAvatar && \(/);
    assert.match(hub, /oneLook \? \(/);
    // Feu ↔ Glace warns with « Don't show this message again », never blocks.
    assert.match(hub, /isOtherIe2Edition\(game\.id, character\.cartridge\)/);
    assert.match(hub, /warnOtherVersion: false/);
    const lib = sources("../src-tauri/src/lib.rs", "../src-tauri/src/commands");
    assert.match(lib, /cmd\.env\("NTR_ONLINE_IE2", "1"\)/);
    assert.match(lib, /online_request_ticket_in\(&root, &base, online_game, Some\(&cartridge_code\)\)/);
    for (const loc of ["en", "fr", "it", "ja", "es", "de"]) {
      const cat = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const k of ["gameNotEnabled", "unsupportedGame", "wrongGame", "pvpUnavailable", "ie2OnlineOnly", "ie1OnlineOnly", "cartridgeMismatch", "avatarUnsupported"]) {
        assert.equal(typeof cat.online?.errors?.[k], "string", `${loc}: online.errors.${k}`);
      }
      for (const k of ["editionTitle", "editionText", "oneLook"]) assert.equal(typeof cat.online?.ie2?.[k], "string", `${loc}: online.ie2.${k}`);
      for (const k of ["label", "ie1", "ie2"]) assert.equal(typeof cat.multi?.games?.[k], "string", `${loc}: multi.games.${k}`);
    }
  });
});

describe("src/lib/randomizer.ts and Mods › Randomizer (roadmap 4.3)", () => {
  test("options: the tool's order and defaults, chaos folded, dependent options", () => {
    const { OPTIONS, defaultOptions, isChaos, needs, changedOptions } = randomizerLib;
    assert.equal(OPTIONS.length, 15);
    const d = defaultOptions();
    assert.deepEqual(OPTIONS.filter((o) => d[o]), ["techniques", "raimon_techniques", "opponents", "keep_captains", "formations", "kits", "shops", "recruits", "recruit_costs"]);
    assert.deepEqual(OPTIONS.filter(isChaos), ["chaos_techniques", "chaos_opponents", "chaos_elements", "chaos_levels", "chaos_kits"]);
    assert.equal(needs("same_element"), "techniques");
    assert.equal(needs("keep_captains"), "opponents");
    assert.equal(needs("shops"), null);
    assert.deepEqual(changedOptions({ ...d, shops: false, chaos_levels: true }), ["shops", "chaos_levels"]);
  });

  test("seeds: 8 hexadecimal digits from the dice, 1 to 32 characters on one line", () => {
    const { randomSeed, seedOk, SEED_MAX } = randomizerLib;
    assert.equal(randomSeed(() => new Uint8Array([0, 15, 160, 255])), "000fa0ff");
    assert.match(randomSeed(), /^[0-9a-f]{8}$/);
    assert.ok(seedOk("hello") && seedOk("  Raimon 42 ") && seedOk("雷門") && seedOk("x".repeat(SEED_MAX)));
    assert.ok(!seedOk("") && !seedOk("   ") && !seedOk("a\nb") && !seedOk("x".repeat(SEED_MAX + 1)));
  });

  test("IE1 and IE2 cartridges the editor knows, and IE3, get the randomizer", () => {
    const { randomizerFor, isIe3 } = randomizerLib;
    assert.equal(randomizerFor({ id: "BEEF", game: "ie2", platform: "nds", editor: true }), true);
    assert.equal(randomizerFor({ id: "YEEF", game: "ie1", platform: "nds", editor: true }), true);
    assert.equal(randomizerFor({ id: "YEEJ", game: "ie1", platform: "nds", editor: false }), false);
    assert.equal(randomizerFor({ id: "AXGP", game: "ie3", platform: "3ds", editor: true }), true);
    assert.equal(randomizerFor({ id: "AXGZ", game: "ie3", platform: "3ds" }), true);
    assert.equal(randomizerFor(undefined), false);
    assert.ok(isIe3({ id: "AXGP", platform: "3ds" }) && !isIe3({ id: "BEEF", platform: "nds" }));
  });

  test("IE3: the tool's four options, all on, sent as they are (Rust randomizer_3ds.rs)", async () => {
    const { OPTIONS_3DS, defaultOptions3ds } = randomizerLib;
    assert.deepEqual([...OPTIONS_3DS], ["elements", "techniques", "stats", "power"]);
    assert.deepEqual(defaultOptions3ds(), { elements: true, techniques: true, stats: true, power: true });
    harness.resetInvoke(async (cmd, args) => (cmd === "randomizer_generate" ? { id: "randomizer-ie3ogre-42", name: `Randomizer ${args.seed}`, seed: args.seed, changed: { players: 2, techniques: 1 } } : null));
    const opts = { ...defaultOptions3ds(), stats: false };
    const r = await source.randomizerGenerate("42", opts);
    assert.deepEqual(r.changed, { players: 2, techniques: 1 });
    assert.deepEqual(harness.invokeCalls.at(-1), { cmd: "randomizer_generate", args: { seed: "42", options: opts } });
    harness.resetInvoke();
    const rando = readFileSync(join(srcDir, "components", "Randomizer.tsx"), "utf8");
    assert.ok(rando.includes("ie3 ? opt3 : opt") && rando.includes("randomizer.changed3ds"));
    for (const loc of ["en", "fr", "it", "es", "de", "ja"]) {
      const l = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const o of OPTIONS_3DS) assert.equal(typeof l.randomizer.opt3ds[o]?.help, "string", `${loc}: randomizer.opt3ds.${o}.help`);
      assert.ok(l.randomizer.changed3ds.includes("{{techniques}}") && typeof l.randomizer.intro3ds === "string", loc);
    }
  });

  test("generating and the spoiler go to the Rust commands with the seed and the options", async () => {
    harness.resetInvoke(async (cmd, args) => {
      if (cmd === "randomizer_generate") return { id: "randomizer-ie2fr-hello", name: `Randomizer ${args.seed}`, seed: args.seed, changed: { players: 3 } };
      if (cmd === "randomizer_spoiler") return `IE randomizer v1, BEEF, seed ${args.id}`;
      return null;
    });
    const opts = { ...randomizerLib.defaultOptions(), chaos_levels: true };
    const r = await source.randomizerGenerate("hello", opts);
    assert.equal(r.name, "Randomizer hello");
    assert.deepEqual(harness.invokeCalls.at(-1), { cmd: "randomizer_generate", args: { seed: "hello", options: opts } });
    assert.match(await source.randomizerSpoiler(r.id), /^IE randomizer v1/);
    assert.deepEqual(harness.invokeCalls.at(-1), { cmd: "randomizer_spoiler", args: { id: "randomizer-ie2fr-hello" } });
    harness.resetInvoke();
  });

  test("wiring: Solo only, the seed badge on mods and saves, the spoiler only on demand, 6 languages", () => {
    const app = sources("App.tsx", "app");
    assert.ok(app.includes("randomizer={solo && randomizerFor(game)}"), "Mods › Randomizer is a Solo page");
    const mods = readFileSync(join(srcDir, "pages", "Mods.tsx"), "utf8");
    assert.ok(mods.includes("<Randomizer ") && mods.includes("x.randomizer &&"), "the page and the seed tag in the list");
    const saves = readFileSync(join(srcDir, "pages", "Saves.tsx"), "utf8");
    assert.ok(saves.includes("x.randomizer &&"), "the badge on a save played with a randomizer");
    const rando = readFileSync(join(srcDir, "components", "Randomizer.tsx"), "utf8");
    assert.ok(rando.includes('<More tone="warn"'), "chaos is folded");
    assert.ok(/spoiler !== null && <pre/.test(rando), "the spoiler is shown only once asked");
    for (const loc of ["en", "fr", "it", "es", "de", "ja"]) {
      const l = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8"));
      for (const o of randomizerLib.OPTIONS) {
        assert.equal(typeof l.randomizer.opt[o]?.name, "string", `${loc}: randomizer.opt.${o}.name`);
        assert.equal(typeof l.randomizer.opt[o]?.help, "string", `${loc}: randomizer.opt.${o}.help`);
      }
      assert.equal(typeof l.saves.randomizer, "string", `${loc}: saves.randomizer`);
    }
    const fr = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "fr.json"), "utf8")).randomizer;
    assert.ok(/Partage la graine/.test(fr.intro) && /Lance une nouvelle partie/.test(fr.done), "French says « tu »");
  });
});

describe("src/pages/Editor3ds.tsx: IE3 stats, special techniques and teams (roadmap 7.6)", () => {
  test("a record is changed when it differs from the game's, deep", () => {
    const { sameValue } = editor3dsLib;
    const p = { id: 1, stats: { values: [[1, 2]], techniques: [{ id: 3, level: 1 }] }, name: "A" };
    assert.ok(sameValue(p, structuredClone(p)));
    assert.ok(sameValue({ a: 1, b: undefined }, { a: 1 }));
    assert.ok(!sameValue(p, { ...p, stats: { ...p.stats, values: [[1, 3]] } }));
    assert.ok(!sameValue(p, { ...p, stats: { ...p.stats, techniques: [{ id: 3, level: 2 }] } }));
    assert.ok(!sameValue([1, 2], [1, 2, 3]) && !sameValue(null, {}) && !sameValue({ a: 1 }, { b: 1 }));
  });

  test("saving sends players, techniques, teams and the names' languages to editor_3ds_save", async () => {
    const mock = await import("../src/data/mock.ts");
    harness.resetInvoke(async (cmd, args) => (cmd === "editor_3ds_data" ? { ...structuredClone(mock.editor3ds), lang: args.lang, text_lang: args.lang } : null));
    const d = await source.editor3dsData("fr");
    assert.deepEqual(harness.invokeCalls.at(-1), { cmd: "editor_3ds_data", args: { lang: "fr" } });
    assert.equal(d.text_lang, "fr");
    assert.ok(d.stats && d.techniques_editable && d.teams_editable && d.teams.length > 0);
    assert.equal(d.players[0].stats.values.length, 9);
    assert.equal(d.teams[0].places.length, 36);
    harness.resetInvoke(async (cmd) => (cmd === "editor_3ds_save" ? 3 : null));
    const n = await source.editor3dsSave("fr", [d.players[0]], [d.techniques[0]], [d.teams[0]], "fr");
    assert.equal(n, 3);
    assert.deepEqual(harness.invokeCalls.at(-1), { cmd: "editor_3ds_save", args: { lang: "fr", players: [d.players[0]], techniques: [d.techniques[0]], teams: [d.teams[0]], textLang: "fr" } });
    harness.resetInvoke();
    const page = readFileSync(join(srcDir, "pages", "Editor3ds.tsx"), "utf8");
    for (const s of ["\"teams\"", "m.stats!.values[s][i] = n", "m.stats!.techniques[i].level = n", "editor.ie3FormationNote", "editor.ie3TextNote", "data.text_lang"]) assert.ok(page.includes(s), s);
    for (const loc of ["en", "fr", "it", "es", "de", "ja"]) {
      const e = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${loc}.json`), "utf8")).editor;
      for (const k of ["ie3TextNote", "ie3FormationNote", "formationNo", "ie3StatsNote"]) assert.equal(typeof e[k], "string", `${loc}: editor.${k}`);
    }
    const fr = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "fr.json"), "utf8")).editor;
    assert.ok(/choisis-la/.test(fr.ie3LangNote), "French says « tu »");
  });
});

describe("src/lib/nativeMods.ts", () => {
  beforeEach(() => harness.resetStorage());
  const native = (extra = {}) => ({ id: "x", version: "1", apiVersion: 1, platforms: ["windows"], hooks: [], dependencies: [], hash: "abc", ...extra });

  test("the trust warning shows once per build of a mod, and never for a blocked one", () => {
    const m = { id: "x", name: "X", description: "", version: "1", author: "", enabled: false, native: native() };
    assert.ok(nativeModsLib.needsTrustPrompt(m, true));
    assert.ok(!nativeModsLib.needsTrustPrompt(m, false));
    assert.ok(!nativeModsLib.needsTrustPrompt({ ...m, native: undefined }, true));
    nativeModsLib.trustNative("abc");
    assert.ok(nativeModsLib.nativeTrusted("abc"));
    assert.ok(!nativeModsLib.needsTrustPrompt(m, true));
    // A new build (another hash) asks again.
    assert.ok(nativeModsLib.needsTrustPrompt({ ...m, native: native({ hash: "def" }) }, true));
    const blocked = { ...m, native: native({ hash: "zzz", problem: "apiNewer" }) };
    assert.ok(nativeModsLib.nativeBlocked(blocked) && !nativeModsLib.needsTrustPrompt(blocked, true));
  });

  test("unmet dependencies, the mock's refusal and the error text", async () => {
    const m = { id: "x", name: "X", description: "", version: "1", author: "", enabled: false,
      native: native({ dependencies: [{ id: "a", version: "", state: "ok" }, { id: "b", version: "1.2", state: "missing" }] }) };
    assert.deepEqual(nativeModsLib.unmetDependencies(m).map((d) => d.id), ["b"]);
    const t = (k, o) => (k === "errors.mods.nativeBlocked" ? `blocked ${o.id}: ${o.problem}` : k === "mods.native.problem.apiNewer" ? "newer" : o?.defaultValue ?? k);
    assert.equal(errors.errorText(new Error(JSON.stringify({ code: "mods.nativeBlocked", params: { id: "x", problem: "apiNewer" } })), t), "blocked x: newer");
    const page = readFileSync(join(srcDir, "pages", "Mods.tsx"), "utf8");
    for (const s of ["mods.native.badge", "NativeDetails", "nativeBlocked(", "mods.native.depsWarn"]) assert.ok(page.includes(s), s);
    const fr = JSON.parse(readFileSync(join(srcDir, "i18n", "locales", "fr.json"), "utf8")).mods.native;
    assert.ok(/n’installe que des mods de sources de confiance/.test(fr.trustText), "French says « tu »");
  });
});

// ---------- Community languages (src/i18n/catalog.ts) ----------

describe("community languages", () => {
  const { readLanguage, textsOf, authorsOf, nested, outdated, record } = i18nCatalog;
  const english = textsOf({ home: { play: "Play", by: "By {{name}}", old: "Old" }, saves: { count_one: "{{count}} save", count_other: "{{count}} saves" } });

  test("a text that is missing, empty or has other variables is left to English, and counted so", () => {
    const pl = textsOf({ _meta: { authors: ["someone"] }, home: { play: "Graj", by: "Autor {{imie}}", old: " " }, gone: "x", toString: "x" });
    const r = readLanguage("pl", pl, english);
    assert.deepEqual(r.usable, { "home.play": "Graj" });
    assert.deepEqual(r.badVariables, ["home.by"]);
    assert.deepEqual(r.unknown, ["gone", "toString"]);
    assert.deepEqual(r.missing, ["home.by", "home.old", "saves.count_one", "saves.count_other"]);
    assert.equal(r.done, 25, "one of four texts, plural forms counted as one");
    assert.deepEqual(nested(r.usable), { home: { play: "Graj" } });
  });

  test("a plural form left out takes the language's own general form", () => {
    const r = readLanguage("pl", { "saves.count_one": "{{count}} zapis", "saves.count_few": "{{count}} zapisy", "saves.count_other": "{{count}} zapisów" }, english);
    assert.equal(r.usable["saves.count_few"], "{{count}} zapisy");
    assert.equal(r.usable["saves.count_many"], "{{count}} zapisów");
    assert.deepEqual(r.unknown, []);
  });

  test("a changed English text is noticed until the translation changes too, or is read again", () => {
    const pl = { "home.play": "Graj", "home.old": "Stary" };
    const sources = record("pl", pl, english, {});
    assert.deepEqual(outdated("pl", pl, english, sources), []);
    const later = { ...english, "home.play": "Play now" };
    assert.deepEqual(outdated("pl", pl, later, sources), ["home.play"]);
    assert.deepEqual(outdated("pl", pl, later, record("pl", pl, later, sources)), ["home.play"], "recording alone does not hide it");
    assert.deepEqual(outdated("pl", pl, later, record("pl", pl, later, sources, ["home.play"])), []);
    const redone = { ...pl, "home.play": "Graj teraz" };
    assert.deepEqual(outdated("pl", redone, later, record("pl", redone, later, sources)), []);
  });

  test("the check reports a language made of one bare file, without an error", () => {
    const lines = i18nCheck.communityReport("nl", { home: { play: "Spelen" } }, { home: { play: "Play", stop: "Stop" } }, undefined, true).join("\n");
    assert.match(lines, /nl\.json\s+50 %\s+community, by \?: 1 in English/);
    assert.match(lines, /To translate \(1\)\n  home\.stop\n    English: Stop/);
  });

  test("every community file has a language code as its name, and its translators GitHub names", () => {
    const project = ["en", "fr", "it", "ja", "es", "de"];
    const community = readdirSync(join(srcDir, "i18n", "locales")).map((f) => f.replace(".json", "")).filter((c) => !project.includes(c));
    for (const code of community) {
      assert.doesNotThrow(() => new Intl.DisplayNames([code], { type: "language" }).of(code), code);
      authorsOf(JSON.parse(readFileSync(join(srcDir, "i18n", "locales", `${code}.json`), "utf8"))).forEach((a) => assert.match(a, /^[\w-]+$/));
    }
  });
});
