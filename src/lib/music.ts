import { useEffect, useSyncExternalStore } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "./backend";

// The launcher's music: the games' own tracks, decoded one at a time from the player's cartridges
// (src-tauri/src/music.rs: IE2's, then IE1's and IE3's when their cartridges were given) and played
// through the asset protocol. The player picks the tracks of
// the queue (all by default), the loop (the queue, one track, or none), shuffle and the volume;
// all of it is remembered. Silent while the game runs. In the browser (development), a sample
// list shows and nothing plays.
//
// On Linux the launcher plays the track itself (src-tauri/src/player.rs, `music_native`): the
// web view never plays audio there. WebKitGTK plays it with GStreamer, and a system without
// GStreamer's audio plugins made the web view's process abort (a grey window). This file keeps
// the queue, the loop and the volume either way.

/** A track: `id` is the file's name for IE2 (`TITLE`) and `<game>:<name>` for IE1/IE3 (`ie1:TITLE`,
 *  `ie3:TITLE`); `game` is `ie2`, `ie1`, or `ie3`, `name` the track's logical name (older lists
 *  have neither: IE2). */
export type Track = { id: string; seconds: number; game?: string; name?: string };
export type Loop = "all" | "one" | "none";

export type MusicState = {
  tracks: Track[] | null;   // null until read
  off: string[];            // tracks left out of the queue
  current: string | null;
  playing: boolean;         // the player's choice (paused while the game runs)
  volume: number;           // 0 to 1
  loop: Loop;
  shuffle: boolean;
  time: number;             // seconds into the current track
};

const KEY = "music.v1";
const PERSIST_DEBOUNCE_MS = 250;

function readStorage(key: string): string | null {
  try { return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null; } catch { return null; }
}
function writeStorage(key: string, value: string) {
  try { if (typeof localStorage !== "undefined") localStorage.setItem(key, value); } catch { /* private mode / quota */ }
}

const saved = (() => {
  try { return JSON.parse(readStorage(KEY) ?? "{}"); } catch { return {}; }
})();

let state: MusicState = {
  tracks: null,
  off: Array.isArray(saved.off) ? saved.off : [],
  current: typeof saved.current === "string" ? saved.current : null,
  playing: saved.playing ?? readStorage("music") !== "off",
  volume: typeof saved.volume === "number" ? saved.volume : 0.35,
  loop: saved.loop === "one" || saved.loop === "none" ? saved.loop : "all",
  shuffle: !!saved.shuffle,
  time: 0,
};
let suspended = false;
const listeners = new Set<() => void>();

const persistedKeys: (keyof MusicState)[] = ["off", "current", "playing", "volume", "loop", "shuffle"];
let persistTimer: ReturnType<typeof setTimeout> | undefined;
let persistDirty = false;

/** Writes any pending music preferences to localStorage immediately. */
export function flushMusicPersistence() {
  if (persistTimer !== undefined) {
    clearTimeout(persistTimer);
    persistTimer = undefined;
  }
  if (!persistDirty) return;
  persistDirty = false;
  const { off, current, playing, volume, loop, shuffle } = state;
  writeStorage(KEY, JSON.stringify({ off, current, playing, volume, loop, shuffle }));
}

function schedulePersistence(immediate: boolean) {
  persistDirty = true;
  if (immediate) {
    flushMusicPersistence();
    return;
  }
  if (persistTimer !== undefined) clearTimeout(persistTimer);
  persistTimer = setTimeout(flushMusicPersistence, PERSIST_DEBOUNCE_MS);
}

function set(patch: Partial<MusicState>) {
  state = { ...state, ...patch };
  if (persistedKeys.some((k) => k in patch)) {
    // Coalesce rapid updates (e.g. volume slider drags); flush right away when pausing.
    schedulePersistence(patch.playing === false);
  }
  listeners.forEach((f) => f());
}

/** Linux: the launcher plays the music (null until asked). */
let native: boolean | null = null;
async function isNative(): Promise<boolean> {
  if (native === null) native = inTauri ? await invoke<boolean>("music_native").catch(() => false) : false;
  return native;
}
let poll: ReturnType<typeof setInterval> | undefined;

let audio: HTMLAudioElement | null = null;
let loaded: string | null = null;   // the track whose file is in the audio element
let loading = false;

function element(): HTMLAudioElement {
  if (!audio) {
    audio = new Audio();
    audio.volume = state.volume;
    audio.onended = () => { void advance(true); };
    audio.ontimeupdate = () => { if (audio && Math.abs(audio.currentTime - state.time) >= 0.5) set({ time: audio.currentTime }); };
  }
  return audio;
}

/** The tracks to play, in order. */
function queue(): Track[] {
  return (state.tracks ?? []).filter((t) => !state.off.includes(t.id));
}

/** Linux: where the launcher's player is, twice a second while it plays; the next track at the end. */
function watch(on: boolean) {
  if (!on) { clearInterval(poll); poll = undefined; return; }
  if (poll) return;
  poll = setInterval(() => {
    void invoke<{ time: number; ended: boolean }>("player_status").then((st) => {
      if (st.ended) { watch(false); loaded = null; void advance(true); return; }
      if (Math.abs(st.time - state.time) >= 0.5) set({ time: st.time });
    }).catch(() => watch(false));
  }, 500);
}

let waitingClick = false;
let syncGen = 0;

function clearWaitingClick() {
  if (waitingClick) {
    waitingClick = false;
    window.removeEventListener("pointerdown", onFirstClick);
  }
}

const onFirstClick = () => {
  clearWaitingClick();
  void sync();
};

const onPageExit = () => {
  clearWaitingClick();
  flushMusicPersistence();
};

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", onPageExit);
  window.addEventListener("beforeunload", flushMusicPersistence);
}

/** Linux: `sync` with the launcher's player. */
async function syncNative(gen: number) {
  const want = state.playing && !suspended && state.current;
  if (!want) { watch(false); await invoke("player_set", { playing: false, volume: state.volume }).catch(() => {}); return; }
  if (loaded !== state.current) {
    if (loading) return;
    loading = true;
    const id = state.current!;
    let ok = false;
    try {
      ok = await invoke<boolean>("player_load", { id, volume: state.volume });
    } catch {
      return; // no audio output or unreadable cartridge: silent (said in the startup log)
    } finally {
      loading = false;
      if (gen !== syncGen && state.playing && !suspended && state.current) {
        void sync();
      }
    }
    if (gen !== syncGen || state.current !== id || !ok) return;
    loaded = id;
    set({ time: 0 });
  }
  if (gen !== syncGen || !state.playing || suspended) { watch(false); await invoke("player_set", { playing: false, volume: state.volume }).catch(() => {}); return; }
  await invoke("player_set", { playing: true, volume: state.volume }).catch(() => {});
  if (gen !== syncGen || !state.playing || suspended) { watch(false); await invoke("player_set", { playing: false, volume: state.volume }).catch(() => {}); return; }
  watch(true);
}

/** Plays (or keeps paused) according to the state; loads `state.current` if needed. */
async function sync() {
  const gen = ++syncGen;
  if (await isNative()) {
    if (gen !== syncGen) return;
    return syncNative(gen);
  }
  if (gen !== syncGen) return;
  if (typeof Audio === "undefined") return;
  const a = element();
  a.volume = state.volume;
  const want = state.playing && !suspended && state.current;
  if (!want) {
    clearWaitingClick();
    a.pause();
    return;
  }
  if (loaded !== state.current) {
    if (loading || !inTauri) return;
    loading = true;
    const id = state.current!;
    let path: string | null = null;
    try {
      path = await invoke<string | null>("music_track", { id });
    } catch {
      return; // unreadable cartridge: silent
    } finally {
      loading = false;
      if (gen !== syncGen && state.playing && !suspended && state.current) {
        void sync();
      }
    }
    if (gen !== syncGen || state.current !== id || !path) return;
    loaded = id;
    a.src = convertFileSrc(path);
    set({ time: 0 });
  }
  if (gen !== syncGen || !state.playing || suspended) {
    clearWaitingClick();
    a.pause();
    return;
  }
  try {
    await a.play();
    clearWaitingClick();
    if (gen !== syncGen || !state.playing || suspended) a.pause();
  } catch {
    // The web view may want a click first: play on the first one.
    if (gen === syncGen && state.playing && !suspended && !waitingClick) {
      waitingClick = true;
      window.addEventListener("pointerdown", onFirstClick, { once: true });
    }
  }
}

/** Safe modulo wraparound for positive or negative track indices. */
export function wrapIndex(index: number, length: number): number {
  return ((index % length) + length) % length;
}

/** Picks the next (or previous) queued track using safe modulo wraparound. */
export function pickNextTrack(
  all: Track[],
  off: string[],
  current: string | null,
  loop: Loop,
  shuffle: boolean,
  ended: boolean,
  back = false,
  rand: () => number = Math.random,
): Track | undefined {
  const q = all.filter((t) => !off.includes(t.id));
  if (!q.length) return undefined;
  if (shuffle && q.length > 1) {
    const others = q.filter((t) => t.id !== current);
    return others[Math.floor(rand() * others.length)];
  }
  const at = all.findIndex((t) => t.id === current);
  const step = back ? -1 : 1;
  for (let i = 1; i <= all.length; i++) {
    const j = at + step * i;
    if (ended && loop === "none" && (j >= all.length || j < 0)) return undefined;
    const t = all[wrapIndex(j, all.length)];
    if (!off.includes(t.id)) return t;
  }
  return undefined;
}

/** The next (or previous) track of the queue; `ended`: the current one finished. */
async function advance(ended: boolean, back = false) {
  const q = queue();
  if (!q.length) { set({ playing: false }); void sync(); return; }
  if (ended && state.loop === "one" && state.current) {
    if (native) loaded = null; // loaded again from the start
    else if (typeof Audio !== "undefined") element().currentTime = 0;
    void sync();
    return;
  }
  const next = pickNextTrack(state.tracks ?? [], state.off, state.current, state.loop, state.shuffle, ended, back);
  if (!next) { set({ playing: false }); void sync(); return; }
  set({ current: next.id });
  void sync();
}

export const music = {
  subscribe(f: () => void) { listeners.add(f); return () => { listeners.delete(f); }; },
  get: () => state,

  /** Reads the list from the cartridge (again after the game is prepared). */
  async load() {
    let tracks: Track[];
    if (inTauri) {
      tracks = await invoke<Track[]>("music_list").catch(() => []);
    } else {
      const sample = (game: string, list: [string, number][]) =>
        list.map(([name, seconds]) => ({ id: game === "ie2" ? name : `${game}:${name}`, game, name, seconds }));
      tracks = [
        ...sample("ie2", [["TITLE", 49.9], ["op00", 97.1], ["bg_end", 219.4]]),
        ...sample("ie1", [["TITLE", 42.0], ["op00", 88.2], ["bg_end", 191.0]]),
        ...sample("ie3", [["TITLE", 49.9], ["op00", 96.0], ["bg_end", 287.4]]),
      ];
    }
    const current = tracks.some((t) => t.id === state.current) ? state.current : tracks[0]?.id ?? null;
    set({ tracks, current });
    void sync();
  },

  toggle() { set({ playing: !state.playing }); if (state.playing && !queue().some((t) => t.id === state.current)) void advance(false); else void sync(); },
  play(id: string) { set({ current: id, playing: true, off: state.off.filter((x) => x !== id) }); void sync(); },
  next() { void advance(false); },
  previous() {
    if (native && state.time > 3) { music.seek(0); return; }
    if (audio && audio.currentTime > 3) { audio.currentTime = 0; return; }
    void advance(false, true);
  },
  seek(seconds: number) {
    if (loaded !== state.current) return;
    if (native) void invoke("player_seek", { seconds });
    else if (audio) audio.currentTime = seconds;
    else return;
    set({ time: seconds });
  },
  setVolume(v: number) {
    set({ volume: Math.min(1, Math.max(0, v)) });
    if (native) void invoke("player_set", { volume: state.volume });
    else if (typeof Audio !== "undefined") element().volume = state.volume;
  },
  cycleLoop() { set({ loop: state.loop === "all" ? "one" : state.loop === "one" ? "none" : "all" }); },
  setShuffle(on: boolean) { set({ shuffle: on }); },
  check(id: string, on: boolean) { set({ off: on ? state.off.filter((x) => x !== id) : [...state.off, id] }); },
  checkAll(on: boolean) { set({ off: on ? [] : (state.tracks ?? []).map((t) => t.id) }); },

  /** Pauses while the game runs, flushing pending preferences first. */
  suspend(on: boolean) { suspended = on; if (on) flushMusicPersistence(); void sync(); },
  /** Flushes any debounced localStorage persistence immediately. */
  flush: flushMusicPersistence,
};

if (typeof window !== "undefined") {
  void music.load();
  if (inTauri) void listen("prepare-done", () => { void music.load(); });
}

/** The music's state, for the interface. */
export function useMusicState(): MusicState {
  return useSyncExternalStore(music.subscribe, music.get);
}

/** Silent while the game runs. */
export function useMusicPause(running: boolean) {
  useEffect(() => { music.suspend(running); }, [running]);
}
