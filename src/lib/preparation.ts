// The preparation of the game as the whole interface sees it: one state for every way a cartridge
// is given (the home page's drop zone, the « Add a cartridge » dialog of the game menu and the
// search, a kit update's rebuild), so each shows the same progress and the same Cancel. The Rust
// side (lib.rs `prepare_game`, `prepare_status`, `cancel_prepare`) is the reference: the state is
// read from it when the window opens, and a start refused because one already runs follows it
// instead of showing an error.
import { useCallback, useEffect, useRef, useState } from "react";
import { inTauri } from "./backend";
import { errorCode } from "./errors";
import type { AddFor } from "./cartridges";
import { cancelPrepare, mockDetected, mockPrepError, mockPrepStep, prepareGame, prepareStatus, type PrepDone, type PrepStep } from "../data/source";

export interface Prep {
  /** A preparation runs (until `prepare-done`). */
  busy: boolean;
  /** Cancel was asked: the Rust side is undoing the work. */
  cancelling: boolean;
  step: PrepStep | null;
  /** The game code the cartridge given was recognised as. */
  detected: string | null;
  /** The last failure (a Rust error, lib/errors.ts), shown by the preparation page. */
  error: string | null;
  /** What the cartridge being added was chosen for (the game menu's entry or half), or null
   *  when it was not added from the « Add a cartridge » dialog. */
  asked: AddFor | null;
  /** A cartridge file was given (not a rebuild of the one already kept). */
  adding: boolean;
}

export interface PrepActions {
  /** Starts the preparation: from `cartridge` (a file the player chose), else the copy kept.
   *  `any`: any version is welcome (added from the dialog), otherwise only the version shown. */
  start: (cartridge?: string, opts?: { any?: boolean; asked?: AddFor | null }) => void;
  cancel: () => void;
  clearError: () => void;
}

export interface PrepEvents {
  ready: (p: Prep) => void;
  failed: (error: string, p: Prep) => void;
  cancelled: (p: Prep) => void;
}

/** In the browser, "?asked=BEBF" says what a cartridge was added for (screenshots). */
function mockAsked(): AddFor | null {
  const a = typeof location !== "undefined" ? new URLSearchParams(location.search).get("asked") : null;
  return a ? { family: a[0] === "Y" ? "ie1" : "ie2", side: a[0] === "Y" ? null : a[2] === "B" ? "ice" : "fire", from: a } : null;
}

const idle: Prep = { busy: false, cancelling: false, step: null, detected: null, error: null, asked: null, adding: false };

export function usePreparation(events: PrepEvents): Prep & PrepActions {
  const [state, setState] = useState<Prep>(() => ({
    ...idle, busy: !!mockPrepStep, step: mockPrepStep, detected: mockDetected, error: mockPrepError, asked: mockAsked(), adding: !!mockAsked(),
  }));
  // The latest state and handlers, for the listeners registered once.
  const now = useRef(state);
  now.current = state;
  const on = useRef(events);
  on.current = events;
  const patch = useCallback((p: Partial<Prep>) => setState((s) => { const n = { ...s, ...p }; now.current = n; return n; }), []);

  // What the Rust side is doing: when the window opens, and when asked again.
  const sync = useCallback(() => prepareStatus().then((s) => {
    if (s.running) patch({ busy: true, cancelling: s.cancelling, step: s.step ?? now.current.step, detected: s.detected ?? now.current.detected });
    return s.running;
  }).catch(() => false), [patch]);

  // The steps and the end. Registered once; a listener whose registration ends after the
  // component is gone (React mounts twice in development) is removed at once.
  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    const offs: (() => void)[] = [];
    const keep = (off: () => void) => { if (live) offs.push(off); else off(); };
    void import("@tauri-apps/api/event").then(({ listen }) => {
      if (!live) return;
      void listen<PrepStep>("prepare-step", (e) => {
        if (!live) return;
        if (e.payload.step === "detected") patch({ busy: true, detected: e.payload.detail });
        else patch({ busy: true, step: e.payload });
      }).then(keep).catch(() => {});
      void listen<PrepDone>("prepare-done", (e) => {
        if (!live) return;
        const ended = now.current;
        patch({ busy: false, cancelling: false });
        if (e.payload.ok) { patch({ ...idle }); on.current.ready(ended); }
        else if (e.payload.cancelled) { patch({ ...idle }); on.current.cancelled(ended); }
        else { const error = e.payload.error ?? "?"; patch({ error }); on.current.failed(error, ended); }
      }).then(keep).catch(() => {});
    }).catch(() => {});
    void sync();
    return () => { live = false; offs.forEach((f) => f()); };
  }, [patch, sync]);

  const start = useCallback((cartridge?: string, opts: { any?: boolean; asked?: AddFor | null } = {}) => {
    // One at a time: while one runs, the page already shows it.
    if (now.current.busy) return;
    patch({ busy: true, cancelling: false, step: null, detected: null, error: null, asked: opts.asked ?? null, adding: !!cartridge });
    prepareGame(cartridge, opts.any ?? false).catch((e) => {
      // Already running (started from elsewhere, or a second click): follow that one.
      if (errorCode(e) === "prepare.alreadyRunning") { void sync().then((running) => { if (!running) patch({ busy: false }); }); return; }
      patch({ busy: false, error: String(e) });
      on.current.failed(String(e), now.current);
    });
  }, [patch, sync]);

  const cancel = useCallback(() => {
    if (!now.current.busy || now.current.cancelling) return;
    patch({ cancelling: true });
    // Nothing running on the Rust side (it ended meanwhile): the state is set right.
    cancelPrepare().then((asked) => { if (!asked) void sync().then((running) => { if (!running) patch({ ...idle }); }); })
      .catch(() => patch({ cancelling: false }));
  }, [patch, sync]);

  const clearError = useCallback(() => patch({ error: null }), [patch]);
  return { ...state, start, cancel, clearError };
}
