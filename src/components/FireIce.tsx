// Inazuma Eleven 2's two versions of one region in the game menu: Fire Storm and Blizzard side by
// side in one card. The version played is lit (fire or ice); choosing the other one plays a short
// transition before the switch: the glow slides across while embers rise and turn into falling
// snowflakes (to Blizzard), or flakes melt into rising embers (to Fire Storm). With
// prefers-reduced-motion, the switch happens at once, without the transition.
import { motionReduced } from "../lib/accessibility";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { GameThumb } from "../lib/art";
import { Region } from "./ui";
import { cartridgeSubtitle, cartridgeTitle } from "../lib/cartridges";
import { cartridgeLanguages, cartridgeLanguagesCompact } from "../lib/format";
import type { Game } from "../data/types";

type Side = "fire" | "ice";
/** How long the transition lasts before the game is switched, in ms. */
export const SWITCH_MS = 650;

const reducedMotion = () => motionReduced();

const FIRE: [number, number, number] = [255, 122, 20];
const EMBER: [number, number, number] = [255, 201, 77];
const ICE: [number, number, number] = [158, 228, 255];
const mix = (a: number[], b: number[], k: number) => a.map((v, i) => Math.round(v + (b[i] - v) * k));
const ease = (k: number) => (k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2);

/** The particles of one transition, drawn on `canvas` for SWITCH_MS; returns a stop function. */
function playParticles(canvas: HTMLCanvasElement, to: Side): () => void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return () => {};
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  ctx.scale(dpr, dpr);
  // Each particle starts on the side left and drifts to the side chosen.
  const from = to === "ice" ? 0 : w / 2;
  const dir = to === "ice" ? 1 : -1;
  const parts = Array.from({ length: 42 }, () => ({
    x: from + Math.random() * (w / 2), y: h * (0.2 + Math.random() * 0.7), size: 1.6 + Math.random() * 2.2,
    drift: (0.25 + Math.random() * 0.55) * (w / 2) * dir, lift: 10 + Math.random() * 18, spin: Math.random() * Math.PI,
    delay: Math.random() * 0.25,
  }));
  const start = performance.now();
  let frame = 0;
  const draw = (now: number) => {
    const k = Math.min(1, (now - start) / SWITCH_MS);
    ctx.clearRect(0, 0, w, h);
    for (const p of parts) {
      const q = Math.max(0, Math.min(1, (k - p.delay) / (1 - p.delay)));
      if (q <= 0) continue;
      // Embers rise, flakes fall: the vertical motion turns over halfway.
      const m = to === "ice" ? ease(q) : 1 - ease(q);
      const x = p.x + p.drift * ease(q);
      const y = p.y - p.lift * Math.sin(q * Math.PI) * (to === "ice" ? 1 - q : q) + (to === "ice" ? 14 * q * q : -14 * q * q);
      const rgb = to === "ice" ? (m < 0.5 ? mix(FIRE, EMBER, m * 2) : mix(EMBER, ICE, m * 2 - 1)) : (m > 0.5 ? mix(EMBER, ICE, m * 2 - 1) : mix(FIRE, EMBER, m * 2));
      const alpha = Math.sin(q * Math.PI) * 0.95;
      ctx.globalAlpha = alpha;
      // style-ok: a particle of fire or ice
      ctx.strokeStyle = ctx.fillStyle = `rgb(${rgb.join(",")})`;
      if (m < 0.55) {
        // An ember: a round spark with a soft glow.
        ctx.shadowColor = ctx.fillStyle;
        ctx.shadowBlur = 6;
        ctx.beginPath();
        ctx.arc(x, y, p.size * (1 - m * 0.4), 0, Math.PI * 2);
        ctx.fill();
      } else {
        // A snowflake: three crossed strokes.
        ctx.shadowBlur = 0;
        ctx.lineWidth = 1;
        const r = p.size * 1.6, a0 = p.spin + q * 2;
        ctx.beginPath();
        for (let i = 0; i < 3; i++) {
          const a = a0 + (i * Math.PI) / 3;
          ctx.moveTo(x - Math.cos(a) * r, y - Math.sin(a) * r);
          ctx.lineTo(x + Math.cos(a) * r, y + Math.sin(a) * r);
        }
        ctx.stroke();
      }
    }
    ctx.globalAlpha = 1;
    if (k < 1) frame = requestAnimationFrame(draw);
    else ctx.clearRect(0, 0, w, h);
  };
  frame = requestAnimationFrame(draw);
  return () => { cancelAnimationFrame(frame); ctx.clearRect(0, 0, w, h); };
}

/** `onPick` also gets a half whose cartridge is not given yet: the menu then offers to add it. */
export function FireIce({ pair, current, status, onPick }: {
  pair: { fire: Game; ice: Game }; current: string; status: (g: Game) => string; onPick: (id: string) => void;
}) {
  const { t } = useTranslation();
  const side: Side | null = pair.fire.id === current ? "fire" : pair.ice.id === current ? "ice" : null;
  const [shown, setShown] = useState<Side | null>(side);
  const [busy, setBusy] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const stop = useRef<() => void>(() => {});
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // The switch waiting for the end of the transition: the half lit is the one played, even when
  // the menu closes before the end (click outside, Esc).
  const pending = useRef<(() => void) | null>(null);
  useEffect(() => { if (!busy) setShown(side); }, [side, busy]);
  useEffect(() => () => { stop.current(); clearTimeout(timer.current); timer.current = undefined; pending.current?.(); pending.current = null; }, []);

  const choose = (to: Side) => {
    if (busy) return;
    const g = pair[to];
    if (!side || side === to || !g.ready || reducedMotion()) { onPick(g.id); return; }
    setBusy(true);
    setShown(to);
    if (canvas.current) stop.current = playParticles(canvas.current, to);
    clearTimeout(timer.current);
    pending.current = () => onPick(g.id);
    timer.current = setTimeout(() => { timer.current = undefined; pending.current = null; setBusy(false); onPick(g.id); }, SWITCH_MS);
  };

  const half = (s: Side) => {
    const g = pair[s];
    const title = cartridgeTitle(g, "short", t);
    const sub = cartridgeSubtitle(t, g);
    const regTip = [t(`regions.${g.region}`, { defaultValue: g.region }), cartridgeLanguages(g.languages)].filter(Boolean).join(" · ");
    return (
      <button className={`fi-half ${s}${shown === s ? " on" : ""}${g.ready ? "" : " dim"}`} aria-pressed={side === s} onClick={() => choose(s)}>
        <GameThumb game={g} className="mthumb" />
        <div className="tx">
          <b>{title}</b>
          {sub && <span className="sub-ed">{sub}</span>}
          <small className="tx-meta">
            <Region code={g.region} title={regTip} lang={cartridgeLanguagesCompact(g.languages)} />
            <span className="st" title={status(g)}>{status(g)}</span>
          </small>
        </div>
        {side === s && <Icon name="check" />}
      </button>
    );
  };
  return (
    <div className={`fi-card${side ? " has-current" : ""}${busy ? " busy" : ""}`}>
      <div className="fi-row">
        <i className={`fi-glow${shown ? ` ${shown}` : " none"}`} aria-hidden><i className="f" /><i className="i" /></i>
        {half("fire")}
        <span className="fi-sep" aria-hidden />
        {half("ice")}
        <canvas ref={canvas} className="fi-fx" aria-hidden />
      </div>
    </div>
  );
}
