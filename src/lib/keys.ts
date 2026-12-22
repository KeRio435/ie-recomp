// The game's controls ([keyboard] and [gamepad] of its .ini, game_settings.rs), as the launcher
// shows and captures them.
//
// Keys are bound by their place on the keyboard (keyboard.by_position): the .ini names a key
// with SDL's scancode name, the name of that place on a US keyboard ("W"), and the window shows
// the name the player's layout prints there ("Z" on AZERTY). In the browser a place is a
// KeyboardEvent.code ("KeyW"), and navigator.keyboard.getLayoutMap() (WebView2, Chrome) says
// what the layout prints on it; without it, the US name is shown.
import { useEffect, useState } from "react";

/** The actions of the .ini, in the game's order (runtime/src/host.cpp, kBindNames). */
export const dsButtons = ["UP", "DOWN", "LEFT", "RIGHT", "A", "B", "X", "Y", "L", "R", "START", "SELECT"] as const;
/** Extra Nintendo 3DS buttons and Circle Pad directions (ie_config.cpp). */
export const buttons3ds = ["ZL", "ZR", "CIRCLE_UP", "CIRCLE_DOWN", "CIRCLE_LEFT", "CIRCLE_RIGHT"] as const;
export const shortcuts = [
  "menu", "fast_forward", "fast_forward_toggle", "turbo", "turbo_toggle", "rewind", "save_state", "load_state",
  "state_slot_prev", "state_slot_next", "screenshot", "fullscreen", "pause", "swap_screens", "photo_mode", "goal_replay", "debug_dump",
] as const;
/** Shortcuts supported by the 3DS engine (ie_config.cpp). */
export const shortcuts3ds = ["menu", "fast_forward", "fast_forward_toggle", "fullscreen", "screenshot", "swap_screens"] as const;
/** The stylus at the controller's cursor (the right stick moves it): held down, or a short tap. */
export const stylus = ["touch", "touch_tap"] as const;
export type Action = (typeof dsButtons)[number] | (typeof buttons3ds)[number] | (typeof shortcuts)[number] | (typeof stylus)[number];
export const dsActions: Action[] = [...dsButtons, ...shortcuts, ...stylus];
export const actions3ds: Action[] = [...dsButtons, ...buttons3ds, ...shortcuts3ds];
export const actions: Action[] = [...dsButtons, ...buttons3ds, ...shortcuts, ...stylus];
export type Device = "keyboard" | "gamepad";

/** The game's defaults (runtime/src/config.cpp of the engine, game_settings.rs). */
export const defaults: Record<Device, Record<Action, string>> = {
  keyboard: {
    A: "V", B: "C", X: "X", Y: "Z", L: "Q", R: "E", ZL: "1", ZR: "3", START: "Return", SELECT: "Left Shift, Right Shift, Backspace",
    UP: "W, Up", DOWN: "S, Down", LEFT: "A, Left", RIGHT: "D, Right",
    CIRCLE_UP: "W", CIRCLE_DOWN: "S", CIRCLE_LEFT: "A", CIRCLE_RIGHT: "D",
    menu: "Escape", fast_forward: "Tab", fast_forward_toggle: "F2", turbo: "F", turbo_toggle: "F3", screenshot: "F12", debug_dump: "F8", fullscreen: "F11",
    save_state: "F5", load_state: "F9", state_slot_prev: "F6", state_slot_next: "F7", rewind: "R", pause: "P", swap_screens: "F4",
    photo_mode: "F10", goal_replay: "G", touch: "", touch_tap: "",
  },
  gamepad: {
    A: "east", B: "south", X: "north", Y: "west", L: "leftshoulder", R: "rightshoulder", ZL: "lefttrigger", ZR: "righttrigger", START: "start", SELECT: "back",
    UP: "dpup, lefty-", DOWN: "dpdown, lefty+", LEFT: "dpleft, leftx-", RIGHT: "dpright, leftx+",
    CIRCLE_UP: "", CIRCLE_DOWN: "", CIRCLE_LEFT: "", CIRCLE_RIGHT: "",
    menu: "guide", fast_forward: "righttrigger", fast_forward_toggle: "", turbo: "", turbo_toggle: "", screenshot: "", debug_dump: "",
    fullscreen: "", save_state: "", load_state: "", state_slot_prev: "", state_slot_next: "", rewind: "lefttrigger", pause: "", swap_screens: "",
    photo_mode: "", goal_replay: "", touch: "leftstick", touch_tap: "rightstick",
  },
};

/** Nintendo 3DS defaults that differ from DS (D-pad vs Circle Pad, triggers on ZL/ZR, swap on rightstick). */
export const defaults3ds: Record<Device, Record<Action, string>> = {
  keyboard: { ...defaults.keyboard, UP: "Up", DOWN: "Down", LEFT: "Left", RIGHT: "Right" },
  gamepad: { ...defaults.gamepad, UP: "dpup", DOWN: "dpdown", LEFT: "dpleft", RIGHT: "dpright", swap_screens: "rightstick" },
};

export const items = (value: string | undefined) => (value ?? "").split(",").map((s) => s.trim()).filter(Boolean);
export const join = (list: string[]) => list.join(", ");
export const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

export interface BindResult {
  next: Record<Action, string>;
  changed: Action[];
  conflict?: { action: Action; swappedWith: string | null };
}

/** Applies a captured input to `action` (replacing slot `index`, or appending when `index < 0`),
 *  moving or swapping any conflicting action in `activeActions` without introducing duplicates
 *  when two defaults initially share a trigger (such as 3DS ZR and fast_forward on righttrigger). */
export function applyBinding(
  bindings: Record<Action, string>,
  activeActions: readonly Action[],
  action: Action,
  index: number,
  input: string,
): BindResult {
  const next = { ...bindings };
  const own = items(next[action]);
  let replaced = "";
  if (index >= 0 && index < own.length) { replaced = own[index]; own[index] = input; } else own.push(input);
  if (same(replaced, input)) replaced = "";
  next[action] = join(own.filter((v, i) => own.findIndex((w) => same(v, w)) === i));
  const changed: Action[] = [action];
  let give = replaced && !activeActions.some((b) => b !== action && items(next[b]).some((w) => same(w, replaced))) ? replaced : "";
  let conflict: { action: Action; swappedWith: string | null } | undefined;
  for (const a of activeActions) {
    if (a === action || !items(next[a]).some((v) => same(v, input))) continue;
    const rest: string[] = [];
    let gave = false;
    for (const v of items(next[a])) {
      if (!same(v, input)) rest.push(v);
      else if (give && !rest.some((w) => same(w, give))) { rest.push(give); gave = true; }
    }
    next[a] = join(rest);
    changed.push(a);
    if (!conflict || gave) conflict = { action: a, swappedWith: gave ? give : null };
    if (gave) give = "";
  }
  return { next, changed, conflict };
}

// --- keyboard ---------------------------------------------------------------------------------

/** KeyboardEvent.code → SDL scancode name, for the keys that are not a letter, a digit or F1-F24. */
const named: Record<string, string> = {
  Enter: "Return", Escape: "Escape", Backspace: "Backspace", Tab: "Tab", Space: "Space", Minus: "-", Equal: "=",
  BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`", Comma: ",",
  Period: ".", Slash: "/", CapsLock: "CapsLock", PrintScreen: "PrintScreen", ScrollLock: "ScrollLock", Pause: "Pause",
  Insert: "Insert", Home: "Home", PageUp: "PageUp", Delete: "Delete", End: "End", PageDown: "PageDown",
  ArrowRight: "Right", ArrowLeft: "Left", ArrowDown: "Down", ArrowUp: "Up", NumLock: "Numlock",
  NumpadDivide: "Keypad /", NumpadMultiply: "Keypad *", NumpadSubtract: "Keypad -", NumpadAdd: "Keypad +",
  NumpadEnter: "Keypad Enter", NumpadDecimal: "Keypad .", IntlBackslash: "NonUSBackslash", ContextMenu: "Application",
  ControlLeft: "Left Ctrl", ShiftLeft: "Left Shift", AltLeft: "Left Alt", MetaLeft: "Left GUI",
  ControlRight: "Right Ctrl", ShiftRight: "Right Shift", AltRight: "Right Alt", MetaRight: "Right GUI",
};
const codeOfName = new Map(Object.entries(named).map(([code, name]) => [name.toLowerCase(), code]));

/** The .ini name of a key pressed (its place), or null for a key the game does not know. */
export function sdlName(code: string): string | null {
  let m = /^Key([A-Z])$/.exec(code) ?? /^Digit([0-9])$/.exec(code);
  if (m) return m[1];
  if ((m = /^Numpad([0-9])$/.exec(code))) return `Keypad ${m[1]}`;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return named[code] ?? null;
}

/** The KeyboardEvent.code of a .ini key name, or null. */
export function codeOf(name: string): string | null {
  if (/^[A-Za-z]$/.test(name)) return `Key${name.toUpperCase()}`;
  if (/^[0-9]$/.test(name)) return `Digit${name}`;
  const m = /^Keypad ([0-9])$/i.exec(name);
  if (m) return `Numpad${m[1]}`;
  if (/^F([1-9]|1[0-9]|2[0-4])$/i.test(name)) return name.toUpperCase();
  return codeOfName.get(name.toLowerCase()) ?? null;
}

type LayoutMap = Map<string, string>;
let layout: LayoutMap | null = null;
const layoutListeners = new Set<() => void>();

/** Reads what the layout prints on each key (once, and again when the window gets the focus:
 *  the player may have changed the layout). */
function readLayout() {
  const kb = (navigator as Navigator & { keyboard?: { getLayoutMap?: () => Promise<LayoutMap> } }).keyboard;
  kb?.getLayoutMap?.().then((m) => { layout = new Map(m); layoutListeners.forEach((f) => f()); }).catch(() => {});
}
if (typeof window !== "undefined") { readLayout(); window.addEventListener("focus", readLayout); }

/** Re-renders when the layout is known or changes; returns a key's label function. */
export function useKeyLabel(): (name: string, t: (k: string) => string) => string {
  const [, bump] = useState(0);
  useEffect(() => {
    const f = () => bump((n) => n + 1);
    layoutListeners.add(f);
    return () => { layoutListeners.delete(f); };
  }, []);
  return keyLabel;
}

/** What the layout prints on a key (its .ini name), translated for the keys without a letter. */
export function keyLabel(name: string, t: (k: string) => string): string {
  const special: Record<string, string> = {
    up: "↑", down: "↓", left: "←", right: "→", return: t("keys.enter"), escape: t("keys.escape"), space: t("keys.space"),
    delete: t("keys.delete"), backspace: t("keys.backspace"), tab: t("keys.tab"), "left shift": t("keys.shiftLeft"),
    "right shift": t("keys.shiftRight"), "left ctrl": t("keys.ctrlLeft"), "right ctrl": t("keys.ctrlRight"),
    "left alt": "Alt", "right alt": "Alt Gr", "keypad enter": t("keys.numEnter"), capslock: t("keys.capsLock"),
    insert: t("keys.insert"), home: t("keys.home"), end: t("keys.end"), pageup: t("keys.pageUp"), pagedown: t("keys.pageDown"),
  };
  const s = special[name.toLowerCase()];
  if (s) return s;
  const kp = /^Keypad (.)$/i.exec(name);
  if (kp) return `${t("keys.num")} ${kp[1]}`;
  const code = codeOf(name);
  const printed = code && layout?.get(code);
  if (printed && printed.trim()) return printed.toUpperCase();
  return name.length === 1 ? name.toUpperCase() : name;
}

/** The place of a key an older .ini names as its layout printed it ("A" on AZERTY is KeyQ):
 *  the .ini name of that place (game_settings.rs reads such files with by_position false). */
export function fromPrintedName(name: string): string {
  if (layout && name.length === 1) {
    for (const [code, printed] of layout) if (same(printed, name)) return sdlName(code) ?? name;
  }
  return name;
}

// --- gamepad -----------------------------------------------------------------------------------

/** The standard mapping's buttons (Gamepad API) → SDL's names in the .ini. */
const padButtons = [
  "south", "east", "west", "north", "leftshoulder", "rightshoulder", "lefttrigger", "righttrigger", "back", "start",
  "leftstick", "rightstick", "dpup", "dpdown", "dpleft", "dpright", "guide",
];
const padAxes = ["leftx", "lefty", "rightx", "righty"];

/** The inputs pressed on a gamepad now, by their .ini names (a stick pushed far: "lefty-"). */
export function padInputs(pad: Gamepad): Set<string> {
  const on = new Set<string>();
  pad.buttons.forEach((b, i) => { if (b.pressed && padButtons[i]) on.add(padButtons[i]); });
  pad.axes.forEach((v, i) => { if (padAxes[i] && Math.abs(v) > 0.6) on.add(padAxes[i] + (v > 0 ? "+" : "-")); });
  return on;
}
