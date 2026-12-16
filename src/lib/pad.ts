// The button icon style: chosen in Settings > Controls, or "Auto" (follows the last input device
// used: PlayStation, Nintendo or Xbox when using a controller, keyboard when using keyboard/mouse
// or when no controller is connected).
// The choice is also the game's ([ui] button_icons of its .ini, the pause menu's icons): the
// launcher writes it there and takes the game's when it reads the game's settings.
import { useEffect, useState } from "react";
import { setGameSettings } from "../data/source";

export type PadStyle = "xbox" | "playstation" | "nintendo" | "keyboard";
export type PadChoice = "auto" | PadStyle;
export const padChoices: PadChoice[] = ["auto", "xbox", "playstation", "nintendo", "keyboard"];

const KEY = "button-icons";
const listeners = new Set<() => void>();
let lastDevice: "keyboard" | "gamepad" | null = null;
let lastPadStyle: PadStyle | null = null;
let tracking = false;

function notify() {
  listeners.forEach((f) => f());
}

export function getPadChoice(): PadChoice {
  const v = localStorage.getItem(KEY) as PadChoice | null;
  return v && padChoices.includes(v) ? v : "auto";
}
/** The player's choice; `toGame` also writes it to the game's settings. */
export function setPadChoice(c: PadChoice, toGame = true) {
  if (localStorage.getItem(KEY) !== c) {
    localStorage.setItem(KEY, c);
    notify();
  }
  if (toGame) setGameSettings({ "ui.button_icons": c }).catch(() => {});
}

/** The game's value, read with its settings (the pause menu may have changed it). */
export function takeGameChoice(value: string | undefined) {
  if (value && padChoices.includes(value as PadChoice)) setPadChoice(value as PadChoice, false);
}

/** A controller's style from its name (Sony and Nintendo USB identifiers). */
export function styleOf(id: string): PadStyle {
  const s = id.toLowerCase();
  // Xbox first: an Xbox pad over Bluetooth calls itself "Xbox Wireless Controller".
  if (/045e|xbox|xinput/.test(s)) return "xbox";
  if (/054c|dualsense|dualshock|playstation|wireless controller/.test(s)) return "playstation";
  if (/057e|nintendo|pro controller|joy-con/.test(s)) return "nintendo";
  return "xbox";
}

function connectedPad(): Gamepad | null {
  const pads = navigator.getGamepads?.() ?? [];
  return pads.find((p) => p?.mapping === "standard") ?? pads.find(Boolean) ?? null;
}

/** Records the last input device used so "Auto" icons follow keyboard/mouse vs gamepad live. */
export function noteInputDevice(device: "keyboard" | "gamepad", padId?: string) {
  if (device === "keyboard") {
    if (lastDevice !== "keyboard") {
      lastDevice = "keyboard";
      if (getPadChoice() === "auto") notify();
    }
    return;
  }
  const style = padId ? styleOf(padId) : (() => { const pad = connectedPad(); return pad ? styleOf(pad.id) : "xbox"; })();
  if (lastDevice !== "gamepad" || lastPadStyle !== style) {
    lastDevice = "gamepad";
    lastPadStyle = style;
    if (getPadChoice() === "auto") notify();
  }
}

function detected(): PadStyle {
  const pad = connectedPad();
  if (!pad) return "keyboard";
  if (lastDevice === "keyboard") return "keyboard";
  return lastPadStyle ?? styleOf(pad.id);
}

const onKeyOrMouse = () => noteInputDevice("keyboard");
const onPadConnected = (e: Event) => noteInputDevice("gamepad", (e as GamepadEvent).gamepad?.id);
const onPadDisconnected = () => {
  const pad = connectedPad();
  if (!pad) {
    lastPadStyle = null;
    if (lastDevice === "gamepad") lastDevice = null;
  } else {
    lastPadStyle = styleOf(pad.id);
  }
  notify();
};

function startTracking() {
  if (tracking || typeof window === "undefined") return;
  tracking = true;
  window.addEventListener("keydown", onKeyOrMouse, { capture: true, passive: true });
  window.addEventListener("pointerdown", onKeyOrMouse, { capture: true, passive: true });
  window.addEventListener("gamepadconnected", onPadConnected);
  window.addEventListener("gamepaddisconnected", onPadDisconnected);
}

function stopTracking() {
  if (!tracking || typeof window === "undefined") return;
  tracking = false;
  window.removeEventListener("keydown", onKeyOrMouse, true);
  window.removeEventListener("pointerdown", onKeyOrMouse, true);
  window.removeEventListener("gamepadconnected", onPadConnected);
  window.removeEventListener("gamepaddisconnected", onPadDisconnected);
}

/** Current resolved icon style (explicit choice, or live auto-detected device style). */
export function getEffectivePadStyle(): PadStyle {
  const c = getPadChoice();
  return c === "auto" ? detected() : c;
}

/** The style to show, updated when the setting changes or input switches between keyboard and controller. */
export function usePadStyle(): PadStyle {
  const [style, setStyle] = useState<PadStyle>(getEffectivePadStyle);
  useEffect(() => {
    const update = () => setStyle(getEffectivePadStyle());
    listeners.add(update);
    startTracking();
    update();
    return () => {
      listeners.delete(update);
      if (listeners.size === 0) stopTracking();
    };
  }, []);
  return style;
}
