// Keyboard and controller navigation: what the hints at the bottom of the screen promise.
//
// The arrows (the D-pad or the left stick) move the focus to the nearest control in that
// direction, or call the page's own up / down (a list whose selection moves). Enter (A) presses
// the focused control, or does the page's main action when nothing is focused; Esc (B) goes
// back; Space (X) and Delete (Y) are the page's secondary actions; the keys at the places of
// Q / E on a US keyboard (A / E on AZERTY; LB / RB) change tab (App.tsx).
// While the controls binder waits for a key or a button (pauseNavigation), nothing here acts.
// Controllers are read with the Gamepad API (standard mapping: buttons by position, A south).
import { useEffect, useRef } from "react";
import { noteInputDevice } from "./pad";

/** A page's actions, for the keys and buttons of its hints. */
export interface PageKeys {
  a?: () => void; x?: () => void; y?: () => void; up?: () => void; down?: () => void;
  /** Esc (B) inside the page (a picture shown large): true when it handled it. */
  back?: () => boolean;
  /** Left / right, LB / RB and the tab keys inside the page (the previous or next picture
   *  shown large): true when it handled them, else they move the focus or change tab. */
  side?: (step: 1 | -1) => boolean;
}

let page: PageKeys = {};
let paused = false;

type ModalCloser = { id: number; close: () => void };
let nextCloserId = 1;
const modalClosers: ModalCloser[] = [];

const focusable = "button:not([disabled]), [role=button][tabindex='0'], [role=switch][tabindex='0'], input:not([type=hidden]):not([disabled]), textarea:not([disabled]), select, summary, a[href]";

const layerSelector = ".modal:not([hidden]), [role='dialog']:not([hidden]), [role='alertdialog']:not([hidden]), .menu:not([hidden]), .game-info:not([hidden])";
const dialogSelector = ".modal:not([hidden]), [role='dialog']:not([hidden]), [role='alertdialog']:not([hidden]), .game-info:not([hidden])";

/** The topmost open overlay (modal, dialog, alertdialog, menu, or game info), if any. */
export function topLayer(): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const layers = document.querySelectorAll<HTMLElement>(layerSelector);
  return layers.length ? layers[layers.length - 1] : null;
}

/** A dialog or menu is currently open over the page. */
export const modalOpen = () => !!topLayer();

/** A blocking dialog (excluding simple dropdown menus and search) is currently open. */
export function blockingDialogOpen(): boolean {
  if (typeof document === "undefined") return false;
  const dialogs = document.querySelectorAll<HTMLElement>(dialogSelector);
  for (const el of dialogs) {
    if (!el.classList.contains("search-box")) return true;
  }
  return false;
}

/** Whether page-level left/right (or LB/RB, Q/E) navigation may fire: allowed when no overlay is
 *  open, or when the Gallery screenshot lightbox itself is the topmost layer. */
export function canPageSide(): boolean {
  const top = topLayer();
  return !top || top.classList.contains("shot-view");
}

/** The page takes LB / RB (or the tab keys) for itself: true when it did. */
export const pageSide = (step: 1 | -1) => canPageSide() && !!page.side?.(step);

/** The controls binder takes every key and button while it waits for one. */
export function pauseNavigation(on: boolean) { paused = on; }
export const navigationPaused = () => paused;

/** Replaces the active page's key handlers (used by `usePageKeys` and unit tests). */
export function setPageKeys(keys: PageKeys) { page = keys; }

/** Gives the page's actions while it is shown (the latest render's). */
export function usePageKeys(keys: PageKeys) {
  useEffect(() => {
    page = keys;
    return () => { if (page === keys) page = {}; };
  });
}

/** Registers a close callback on the LIFO modal stack (closed on Esc / gamepad B). */
export function pushModalClose(close: () => void): () => void {
  const id = nextCloserId++;
  modalClosers.push({ id, close });
  return () => {
    const i = modalClosers.findIndex((c) => c.id === id);
    if (i >= 0) modalClosers.splice(i, 1);
  };
}

/** Handles Esc / gamepad B: closes the topmost registered modal first, then page.back(), else fallback. */
export function dispatchBack(fallback?: () => void): boolean {
  const top = modalClosers[modalClosers.length - 1];
  if (top) {
    top.close();
    return true;
  }
  if (page.back?.()) return true;
  if (fallback) {
    fallback();
    return true;
  }
  return false;
}

/** Registers an open modal so Esc and gamepad B close it uniformly (topmost modal first). */
export function useModalClose(onClose: () => void, active = true) {
  const ref = useRef(onClose);
  ref.current = onClose;
  useEffect(() => {
    if (!active) return;
    return pushModalClose(() => ref.current());
  }, [active]);
}

type Dir = "up" | "down" | "left" | "right";

/** Where the focus may go: the open dialog or menu, else the whole window. */
function scope(): ParentNode {
  return topLayer() ?? document;
}

function visible(el: Element): boolean {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < window.innerHeight;
}

/** Shows the focus ring until the mouse is used again. */
function focus(el: HTMLElement) {
  document.documentElement.classList.add("key-nav");
  el.focus();
  el.scrollIntoView({ block: "nearest" });
}

/** Moves the focus to the closest control in that direction. */
function move(dir: Dir) {
  const all = [...scope().querySelectorAll<HTMLElement>(focusable)].filter(visible);
  const from = document.activeElement instanceof HTMLElement && all.includes(document.activeElement) ? document.activeElement : null;
  if (!from) {
    // Nothing focused yet: the chosen item of the page, else its first control under the tabs.
    const picked = all.find((el) => el.matches(".picked, .selected, .on:not(.nav .sk):not(.tbar *)")) ?? all.find((el) => !el.closest(".tbar, .nav"));
    if (picked) focus(picked);
    return;
  }
  const a = from.getBoundingClientRect();
  const ax = a.left + a.width / 2, ay = a.top + a.height / 2;
  let best: HTMLElement | null = null, score = Infinity;
  for (const el of all) {
    if (el === from) continue;
    const b = el.getBoundingClientRect();
    const bx = b.left + b.width / 2, by = b.top + b.height / 2;
    // Along the direction (must be ahead) and across it (counts more: stay in the column or row).
    const along = dir === "up" ? a.top - b.bottom : dir === "down" ? b.top - a.bottom : dir === "left" ? a.left - b.right : b.left - a.right;
    const ahead = dir === "up" ? by < ay - 1 : dir === "down" ? by > ay + 1 : dir === "left" ? bx < ax - 1 : bx > ax + 1;
    if (!ahead) continue;
    const across = dir === "up" || dir === "down" ? Math.abs(bx - ax) : Math.abs(by - ay);
    const s = Math.max(0, along) + 2 * across;
    if (s < score) { score = s; best = el; }
  }
  if (best) focus(best);
}

const typing = (t: EventTarget | null) =>
  t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || (t instanceof HTMLInputElement && t.type !== "checkbox");
const activeInScope = (): HTMLElement | null => {
  const el = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  if (!el || el === document.body) return null;
  const s = scope();
  return s === document || s.contains(el) ? el : null;
};
/** A list item (a save, a mod, a screenshot): pressing it does the page's main action on it. */
const onItem = () => document.activeElement instanceof HTMLElement && document.activeElement.matches(".row, .shot");

function arrow(dir: Dir) {
  if ((dir === "left" || dir === "right") && pageSide(dir === "left" ? -1 : 1)) return;
  if ((dir === "up" || dir === "down") && page[dir] && !modalOpen()) page[dir]!();
  else move(dir);
}

/** The keys and the controller for the whole window. `onBack` is Esc (B), `onTab` LB / RB,
 *  `onMode` the controller's View (Select) button: Solo or Multiplayer. */
export function useNavigation(onBack: () => void, onTab: (step: 1 | -1) => void, onMode?: () => void) {
  useEffect(() => {
    const goBack = () => dispatchBack(onBack);
    const onKey = (e: KeyboardEvent) => {
      if (paused) return;
      if (e.key === "Escape") {
        if (goBack()) e.preventDefault();
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
      const dirs: Record<string, Dir> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };
      const onSwitch = e.target instanceof HTMLElement && e.target.getAttribute("role") === "switch";
      // Prevent Enter/Space from activating a background element that kept focus behind an open modal.
      if (modalOpen() && (e.key === "Enter" || e.key === " ") && !activeInScope()) {
        e.preventDefault();
        move("down");
        return;
      }
      // A range (volume, music position) keeps its own left / right.
      if (dirs[e.key] && !(e.target instanceof HTMLInputElement && (e.key === "ArrowLeft" || e.key === "ArrowRight"))) {
        e.preventDefault();
        arrow(dirs[e.key]);
      } else if (!modalOpen() && e.key === "Enter" && (!activeInScope() || onItem()) && page.a) {
        e.preventDefault();
        page.a();
      } else if (!modalOpen() && e.key === " " && page.x && !(e.target instanceof HTMLInputElement) && !onSwitch) {
        e.preventDefault();
        page.x();
      } else if (!modalOpen() && e.key === "Delete" && page.y) {
        e.preventDefault();
        page.y();
      }
    };
    const onMouse = () => document.documentElement.classList.remove("key-nav");
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onMouse);

    // Controllers: read on each frame only while a gamepad is connected and the window is visible.
    const held = new Map<string, number>();
    let frame = 0;
    const activePad = () => {
      const pads = navigator.getGamepads?.() ?? [];
      return pads.find((p) => p?.mapping === "standard") ?? pads.find(Boolean) ?? null;
    };
    const stopLoop = () => {
      if (frame) { cancelAnimationFrame(frame); frame = 0; }
      held.clear();
    };
    const poll = () => {
      frame = 0;
      if (document.hidden) { held.clear(); return; }
      const pad = activePad();
      if (!pad) { held.clear(); return; }
      frame = requestAnimationFrame(poll);
      if (paused) { held.clear(); return; }
      const anyActive = pad.buttons.some((btn) => btn.pressed || btn.value > 0.5) || pad.axes.some((a) => Math.abs(a) > 0.6);
      if (anyActive) noteInputDevice("gamepad", pad.id);
      const b = (i: number) => !!pad.buttons[i]?.pressed;
      const ax = pad.axes[0] ?? 0, ay = pad.axes[1] ?? 0;
      const state: Record<string, boolean> = {
        a: b(0), b: b(1), x: b(2), y: b(3), lb: b(4), rb: b(5), view: b(8),
        up: b(12) || ay < -0.6, down: b(13) || ay > 0.6, left: b(14) || ax < -0.6, right: b(15) || ax > 0.6,
      };
      const now = performance.now();
      for (const [name, on] of Object.entries(state)) {
        if (!on) { held.delete(name); continue; }
        const since = held.get(name);
        const repeats = name === "up" || name === "down" || name === "left" || name === "right";
        if (since !== undefined && !(repeats && now - since > 380)) continue;
        held.set(name, since === undefined ? now : now - 380 + 110); // first repeat after 380 ms, then every 110 ms
        if (repeats) arrow(name as Dir);
        else if (name === "a") {
          const active = activeInScope();
          if (!modalOpen() && (!active || onItem()) && page.a) page.a();
          else if (active) active.click();
          else move("down");
        } else if (name === "b") goBack();
        else if (name === "x") { if (!modalOpen()) page.x?.(); }
        else if (name === "y") { if (!modalOpen()) page.y?.(); }
        else if (name === "lb") { if (!pageSide(-1) && !modalOpen()) onTab(-1); }
        else if (name === "rb") { if (!pageSide(1) && !modalOpen()) onTab(1); }
        else if (name === "view") { if (!modalOpen()) onMode?.(); }
      }
    };
    const syncLoop = () => {
      if (document.hidden || !activePad()) stopLoop();
      else if (!frame) frame = requestAnimationFrame(poll);
    };
    window.addEventListener("gamepadconnected", syncLoop);
    window.addEventListener("gamepaddisconnected", syncLoop);
    document.addEventListener("visibilitychange", syncLoop);
    syncLoop();
    return () => {
      stopLoop();
      window.removeEventListener("gamepadconnected", syncLoop);
      window.removeEventListener("gamepaddisconnected", syncLoop);
      document.removeEventListener("visibilitychange", syncLoop);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onMouse);
    };
  }, [onBack, onTab, onMode]);
}
