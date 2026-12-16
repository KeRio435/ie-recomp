// The controls binder (Settings > Controls): a Nintendo DS drawn for the project, its buttons
// showing the key or controller button of each, then the port's shortcuts. Choosing a button
// waits for a key (or a controller button); Esc cancels. The rules are the pause menu's
// (runtime/ui/ui.cpp, finish_binding): an input belongs to one action only, so taking one from
// another action gives that action the input replaced (a swap), or removes it there when the
// input was added. Saved at once in the game's settings (game_settings.rs).
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import { DpadGlyph, Face, ShoulderGlyph, StickGlyph, SystemGlyph } from "../icons/Glyph";
import dsArt from "../assets/console/ds.svg";
import { noteInputDevice, usePadStyle, type PadStyle } from "../lib/pad";
import { pauseNavigation } from "../lib/nav";
import {
  actions3ds, buttons3ds, defaults, defaults3ds, dsActions, dsButtons, fromPrintedName, items, join, padInputs, same,
  sdlName, shortcuts, shortcuts3ds, stylus, useKeyLabel,
  type Action, type Device,
} from "../lib/keys";
import type { GameSettings } from "../data/source";

/** Waiting for an input: for this action, in place of its input `index` (-1: one more). */
interface Pending { action: Action; index: number }

type Bindings = Record<Action, string>;

/** The bindings of a device from the game's settings. An older file's keys (by_position
 *  false) are the names its layout printed: placed here with the layout in use. */
function bindingsOf(g: GameSettings, device: Device, is3ds: boolean): Bindings {
  const out = {} as Bindings;
  const old = device === "keyboard" && g["keyboard.by_position"] === "false";
  const defs = is3ds ? defaults3ds[device] : defaults[device];
  const list = is3ds ? actions3ds : dsActions;
  for (const a of list) {
    const v = g[`${device}.${a}`] ?? defs[a];
    out[a] = old ? join(items(v).map(fromPrintedName)) : v;
  }
  return out;
}

/** A controller input as the chosen icons show it: the controller's own buttons, never text. */
function PadLabel({ input, style }: { input: string; style: PadStyle }) {
  const s = style === "keyboard" ? "xbox" : style;
  const name = input.toLowerCase();
  const face = ["south", "east", "west", "north"].indexOf(name);
  if (face >= 0) return <Face place={face} style={s} />;
  const dpad = ["dpup", "dpdown", "dpleft", "dpright"].indexOf(name);
  if (dpad >= 0) return <DpadGlyph dir={dpad} />;
  const stick = /^(left|right)(?:([xy])([+-])|stick)$/.exec(name);
  if (stick) {
    const dir = !stick[2] ? -1 : stick[2] === "y" ? (stick[3] === "-" ? 0 : 1) : stick[3] === "-" ? 2 : 3;
    return <StickGlyph side={stick[1] === "left" ? "L" : "R"} dir={dir} />;
  }
  if (name === "start" || name === "back" || name === "guide") return <SystemGlyph which={name} style={s} />;
  if (name === "leftshoulder" || name === "rightshoulder" || name === "lefttrigger" || name === "righttrigger") return <ShoulderGlyph name={name} style={s} />;
  return <i className="glyph-sh">{input}</i>;
}

/** A controller input in words, for the messages (the button's letter or symbol). */
function padText(input: string, style: PadStyle, t: (k: string) => string): string {
  const s = style === "keyboard" ? "xbox" : style;
  const pick = (x: string, p: string, n: string) => (s === "playstation" ? p : s === "nintendo" ? n : x);
  const name = input.toLowerCase();
  const face = ["south", "east", "west", "north"].indexOf(name);
  if (face >= 0) return pick(["A", "B", "X", "Y"][face], ["×", "○", "□", "△"][face], ["B", "A", "Y", "X"][face]);
  const dpad = ["dpup", "dpdown", "dpleft", "dpright"].indexOf(name);
  if (dpad >= 0) return `${t("settings.binder.dpad")} ${"↑↓←→"[dpad]}`;
  const named: Record<string, string> = {
    leftshoulder: pick("LB", "L1", "L"), rightshoulder: pick("RB", "R1", "R"), lefttrigger: pick("LT", "L2", "ZL"),
    righttrigger: pick("RT", "R2", "ZR"), start: pick("Menu", "Options", "+"), back: pick("View", "Share", "−"), guide: pick("Xbox", "PS", "Home"),
  };
  return named[name] ?? input;
}

/** One input, drawn as a key cap or a controller button. */
function Input({ input, device, style }: { input: string; device: Device; style: PadStyle }) {
  const { t } = useTranslation();
  const label = useKeyLabel();
  if (device === "gamepad") return <PadLabel input={input} style={style} />;
  return <i className="key">{label(input, t)}</i>;
}

// The stage: the console (src/assets/console/ds.svg, 600 × 660, its coordinates in its comment)
// in the middle of a 1000 × 660 area; the labels in a column on each side, each joined to its
// button by a thin line.
const W = 1000, H = 660, DX = 200;
interface Spot { x: number; y: number; w: number; h: number; r: number; side: "l" | "r"; row: number; line: string }
const spots: Record<(typeof dsButtons)[number], Spot> = {
  L: { x: DX + 95, y: 324, w: 116, h: 22, r: 9, side: "l", row: 286, line: `M184 286H${DX + 95}V313` },
  UP: { x: DX + 96, y: 403, w: 30, h: 29, r: 5, side: "l", row: 356, line: `M184 356H${DX + 96}V388` },
  LEFT: { x: DX + 69, y: 430, w: 29, h: 30, r: 5, side: "l", row: 430, line: `M184 430H${DX + 54}` },
  DOWN: { x: DX + 96, y: 457, w: 30, h: 29, r: 5, side: "l", row: 500, line: `M184 500H${DX + 96}V472` },
  RIGHT: { x: DX + 123, y: 430, w: 29, h: 30, r: 5, side: "l", row: 570, line: `M184 570H${DX + 123}V446` },
  R: { x: DX + 505, y: 324, w: 116, h: 22, r: 9, side: "r", row: 286, line: `M816 286H${DX + 505}V313` },
  X: { x: DX + 504, y: 396, w: 36, h: 36, r: 18, side: "r", row: 344, line: `M816 344H${DX + 504}V378` },
  A: { x: DX + 538, y: 430, w: 36, h: 36, r: 18, side: "r", row: 400, line: `M816 400H${DX + 576}V430H${DX + 556}` },
  B: { x: DX + 504, y: 464, w: 36, h: 36, r: 18, side: "r", row: 452, line: `M816 452H${DX + 562}V464H${DX + 522}` },
  Y: { x: DX + 470, y: 430, w: 36, h: 36, r: 18, side: "r", row: 504, line: `M816 504H${DX + 470}V448` },
  START: { x: DX + 500, y: 520, w: 34, h: 18, r: 9, side: "r", row: 560, line: `M816 560H${DX + 572}V520H${DX + 517}` },
  SELECT: { x: DX + 500, y: 552, w: 34, h: 18, r: 9, side: "r", row: 614, line: `M816 614H${DX + 550}V552H${DX + 517}` },
};
// Tab order of the labels: the left column, then the right one, each from top to bottom.
const labelOrder = [...dsButtons].sort((a, b) => (spots[a].side === spots[b].side ? spots[a].row - spots[b].row : spots[a].side === "l" ? -1 : 1));
const pct = (v: number, of: number) => `${(v / of) * 100}%`;

export function Binder({ settings, onChange, is3ds = false }: { settings: GameSettings; onChange: (changes: GameSettings) => void; is3ds?: boolean }) {
  const { t } = useTranslation();
  const style = usePadStyle();
  const [device, setDevice] = useState<Device>(() => ((navigator.getGamepads?.() ?? []).some(Boolean) ? "gamepad" : "keyboard"));
  const [pending, setPending] = useState<Pending | null>(null);
  const [chosen, setChosen] = useState<Action>("A");
  const [notice, setNotice] = useState<string | null>(null);
  const [hover, setHover] = useState<Action | null>(null);
  const activeActions = is3ds ? actions3ds : dsActions;
  const activeDefaults = is3ds ? defaults3ds : defaults;
  const bindings = bindingsOf(settings, device, is3ds);
  const label = useKeyLabel();
  const legacy = device === "keyboard" && settings["keyboard.by_position"] === "false";

  const name = useCallback((a: Action) => t(`settings.binder.actions.${a}`), [t]);
  const inputText = useCallback((input: string) => (device === "keyboard" ? label(input, t) : padText(input, style, t)), [device, label, t, style]);

  /** Writes these actions' new bindings (an older file: the whole keyboard, by place). */
  const write = useCallback((next: Bindings, changed: Action[]) => {
    const list = legacy ? activeActions : changed;
    onChange(Object.fromEntries(list.map((a) => [`${device}.${a}`, next[a]])));
  }, [device, legacy, activeActions, onChange]);

  /** The input captured goes to the action waiting (the pause menu's rules, above). */
  const bind = useCallback((input: string) => {
    if (!pending) return;
    const next = { ...bindings };
    const own = items(next[pending.action]);
    let replaced = "";
    if (pending.index >= 0 && pending.index < own.length) { replaced = own[pending.index]; own[pending.index] = input; } else own.push(input);
    if (same(replaced, input)) replaced = "";
    next[pending.action] = join(own.filter((v, i) => own.findIndex((w) => same(v, w)) === i));
    const changed: Action[] = [pending.action];
    let note: string | null = null;
    for (const a of activeActions) {
      if (a === pending.action || !items(next[a]).some((v) => same(v, input))) continue;
      const rest: string[] = [];
      for (const v of items(next[a])) {
        if (!same(v, input)) rest.push(v);
        else if (replaced && !rest.some((w) => same(w, replaced))) rest.push(replaced);
      }
      next[a] = join(rest);
      changed.push(a);
      note = replaced
        ? t("settings.binder.swapped", { input: inputText(input), action: name(a), other: inputText(replaced) })
        : t("settings.binder.moved", { input: inputText(input), action: name(a) });
    }
    setNotice(note);
    setPending(null);
    write(next, changed);
  }, [pending, bindings, activeActions, write, t, name, inputText]);

  const remove = (a: Action, index: number) => {
    const next = { ...bindings, [a]: join(items(bindings[a]).filter((_, i) => i !== index)) };
    setNotice(null);
    write(next, [a]);
  };
  const reset = () => {
    setPending(null);
    setNotice(null);
    onChange(Object.fromEntries(activeActions.map((a) => [`${device}.${a}`, activeDefaults[device][a]])));
  };
  const start = (action: Action, index: number) => { setChosen(action); setNotice(null); setPending({ action, index }); };

  // While waiting, every key or button is for the binder: nothing else in the window acts.
  const pendingRef = useRef(pending);
  pendingRef.current = pending;
  const resumeTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => {
    if (!pending) return;
    clearTimeout(resumeTimer.current);
    pauseNavigation(true);
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.repeat) return;
      if (e.code === "Escape") { setPending(null); return; }
      if (device !== "keyboard") return;
      const n = sdlName(e.code);
      if (n) bind(n);
    };
    const swallow = (e: KeyboardEvent) => { e.preventDefault(); e.stopImmediatePropagation(); };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", swallow, true);
    // A controller: the first input pressed after those already held when the wait started
    // (the button that chose the action). Polled only while a gamepad is connected and visible.
    let frame = 0;
    let held: Set<string> | null = null;
    const activePad = () => {
      const pads = navigator.getGamepads?.() ?? [];
      return pads.find((p) => p?.mapping === "standard") ?? pads.find(Boolean) ?? null;
    };
    const stopLoop = () => {
      if (frame) { cancelAnimationFrame(frame); frame = 0; }
      held = null;
    };
    const poll = () => {
      frame = 0;
      if (document.hidden) { held = null; return; }
      const pad = activePad();
      if (!pad) { held = null; return; }
      frame = requestAnimationFrame(poll);
      const now = padInputs(pad);
      if (!held) { held = now; return; }
      for (const h of [...held]) if (!now.has(h)) held.delete(h);
      const fresh = [...now].find((i) => !held!.has(i));
      if (fresh) {
        noteInputDevice("gamepad", pad.id);
        bind(fresh.endsWith("trigger+") ? fresh.slice(0, -1) : fresh);
      }
    };
    const syncLoop = () => {
      if (device !== "gamepad" || document.hidden || !activePad()) stopLoop();
      else if (!frame) frame = requestAnimationFrame(poll);
    };
    if (device === "gamepad") {
      window.addEventListener("gamepadconnected", syncLoop);
      window.addEventListener("gamepaddisconnected", syncLoop);
      document.addEventListener("visibilitychange", syncLoop);
      syncLoop();
    }
    return () => {
      stopLoop();
      if (device === "gamepad") {
        window.removeEventListener("gamepadconnected", syncLoop);
        window.removeEventListener("gamepaddisconnected", syncLoop);
        document.removeEventListener("visibilitychange", syncLoop);
      }
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", swallow, true);
      // The navigation comes back once the input that was bound is released.
      clearTimeout(resumeTimer.current);
      resumeTimer.current = setTimeout(() => { if (!pendingRef.current) pauseNavigation(false); }, 250);
    };
  }, [pending, device, bind]);
  useEffect(() => () => { clearTimeout(resumeTimer.current); pauseNavigation(false); }, []);

  const waitText = device === "keyboard" ? t("settings.binder.pressKey") : t("settings.binder.pressButton");
  const first = (a: Action) => items(bindings[a])[0];

  /** The chips of an action: its inputs (choose: replace; right click or Delete: remove), then +. */
  const chips = (a: Action) => (
    <div className="bind-chips">
      {items(bindings[a]).map((input, i) => {
        const waiting = pending?.action === a && pending.index === i;
        return (
          <button key={input + i} className={`bind-chip${waiting ? " waiting" : ""}`} title={t("settings.binder.chipHint")}
            onClick={() => start(a, i)} onContextMenu={(e) => { e.preventDefault(); remove(a, i); }}
            onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); remove(a, i); } }}>
            {waiting ? <em>{waitText}</em> : <Input input={input} device={device} style={style} />}
          </button>
        );
      })}
      <button className={`bind-chip add${pending?.action === a && pending.index < 0 ? " waiting" : ""}`} title={t("settings.binder.add")}
        onClick={() => start(a, -1)}>
        {pending?.action === a && pending.index < 0 ? <em>{waitText}</em> : "+"}
      </button>
    </div>
  );

  return (
    <div className="binder">
      <div className="binder-tools">
        <div className="seg">
          {(["keyboard", "gamepad"] as Device[]).map((d) => (
            <Sk key={d} size="sm" on={device === d}
              onClick={() => { setDevice(d); setPending(null); setNotice(null); }}>{t(`settings.binder.devices.${d}`)}</Sk>
          ))}
        </div>
        <Sk size="sm" icon="refresh" onClick={reset}>{t("settings.binder.reset")}</Sk>
      </div>
      <div className="ds-stage">
        <img className="ds-art" src={dsArt} alt="" draggable={false} />
        <svg className="ds-lines" viewBox={`0 0 ${W} ${H}`} aria-hidden>
          {dsButtons.map((a) => (
            <path key={a} d={spots[a].line} className={pending?.action === a ? "waiting" : chosen === a ? "chosen" : ""} />
          ))}
        </svg>
        <div className="ds-screen top" style={{ left: pct(DX + 174, W), top: pct(62, H), width: pct(252, W), height: pct(189, H) }}>
          <b>{t(`settings.binder.devices.${device}`)}</b>
          <small>{device === "keyboard" ? t("settings.binder.layoutNote") : t("settings.binder.padNote")}</small>
        </div>
        <div className={`ds-screen bottom${pending ? " waiting" : ""}`} style={{ left: pct(DX + 174, W), top: pct(384, H), width: pct(252, W), height: pct(189, H) }}>
          {pending ? (
            <><b>{name(pending.action)}</b><small>{waitText}</small><Sk size="sm" onClick={() => setPending(null)}>{t("settings.binder.cancel")}</Sk></>
          ) : notice ? <small className="notice">{notice}</small> : <small>{t("settings.binder.howTo")}</small>}
        </div>
        {dsButtons.map((a) => {
          const p = spots[a];
          const cls = `${pending?.action === a ? " waiting" : ""}${chosen === a ? " chosen" : ""}${hover === a ? " hover" : ""}`;
          return (
            <div key={a} className={`ds-hot${cls}`} aria-hidden
              style={{ left: pct(p.x - p.w / 2, W), top: pct(p.y - p.h / 2, H), width: pct(p.w, W), height: pct(p.h, H), borderRadius: p.r }}
              onMouseEnter={() => setHover(a)} onMouseLeave={() => setHover(null)} onClick={() => start(a, items(bindings[a]).length ? 0 : -1)} />
          );
        })}
        {labelOrder.map((a) => {
          const p = spots[a];
          const input = first(a);
          const waiting = pending?.action === a;
          return (
            <button key={a} className={`ds-label ${p.side}${waiting ? " waiting" : ""}${chosen === a ? " chosen" : ""}${hover === a ? " hover" : ""}`}
              style={p.side === "l" ? { right: pct(W - 184, W), top: pct(p.row, H) } : { left: pct(816, W), top: pct(p.row, H) }}
              aria-label={name(a)} onClick={() => start(a, items(bindings[a]).length ? 0 : -1)} onFocus={() => setChosen(a)}
              onMouseEnter={() => setHover(a)} onMouseLeave={() => setHover(null)}>
              <span className="ds-name">{name(a)}</span>
              <span className="ds-input">{waiting ? <em>…</em> : input ? <Input input={input} device={device} style={style} /> : <i className="none">—</i>}</span>
            </button>
          );
        })}
      </div>
      <div className="opt bind-row chosen-row">
        <div className="tx"><b>{name(chosen)}</b><small>{t("settings.binder.chosenNote")}</small></div>
        {chips(chosen)}
      </div>
      {is3ds && (
        <>
          <div className="vt binder-vt">{t("settings.binder.controls3ds")}</div>
          {buttons3ds.map((a) => (
            <div key={a} className="opt bind-row">
              <div className="tx"><b>{name(a)}</b>{t(`settings.binder.help.${a}`, { defaultValue: "" }) && <small>{t(`settings.binder.help.${a}`)}</small>}</div>
              {chips(a)}
            </div>
          ))}
        </>
      )}
      <div className="vt binder-vt">{t("settings.binder.shortcuts")}</div>
      {(is3ds ? [...shortcuts3ds] : [...shortcuts, ...stylus]).map((a) => (
        <div key={a} className="opt bind-row">
          {/* The port's own features say in a sentence what they do (as in the pause menu). */}
          <div className="tx"><b>{name(a)}</b>{t(`settings.binder.help.${a}`, { defaultValue: "" }) && <small>{t(`settings.binder.help.${a}`)}</small>}</div>
          {chips(a)}
        </div>
      ))}
      <p className="opt-note">{t("settings.binder.note")}</p>
    </div>
  );
}
