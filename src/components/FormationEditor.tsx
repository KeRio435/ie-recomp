import { useRef, useState } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "./ui";
import { usePageKeys } from "../lib/nav";
import type { Formation } from "../data/types";
import { ROLE_COLORS, STEP, VIEW, clampPoint, movePoints } from "../lib/editorRules";

// The formation editor (roadmap 4.3.b): the 14 points of each place of a formation of fmt.pkb on the whole
// field, moved with the mouse (drag), the keyboard (Enter takes a point, the arrows move it, Shift for big steps,
// Enter or Esc puts it down) or a controller (A takes it, the D-pad moves it, A or B puts it down).
// x goes across the field, y toward the team's own goal (at the bottom), 0 to 4 095.

const ROLE_KEYS = ["", "GK", "DF", "MF", "FW"];

const pct = (v: number) => `${((v - VIEW.min) / VIEW.size) * 100}%`;

export function FormationEditor({ formation, original, name, usedBy, onChange, onReset }: {
  formation: Formation;
  /** The game's own points, for "back to the game's" of one place. */
  original: Formation;
  name: string;
  usedBy: string[];
  onChange: (places: [number, number][][]) => void;
  onReset: () => void;
}) {
  const { t } = useTranslation();
  const [place, setPlace] = useState(0);
  const [point, setPoint] = useState(0);
  const [whole, setWhole] = useState(false);
  const [held, setHeld] = useState(false);
  const field = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const places = formation.places;
  const p = Math.min(place, places.length - 1);
  const pts = places[p] ?? [];
  const role = (i: number) => t(`editor.positions.${ROLE_KEYS[formation.roles[i]] || "FW"}`);
  const move = (dx: number, dy: number, j = point) => onChange(movePoints(places, p, j, dx, dy, whole));
  const setXY = (j: number, x: number, y: number) => move(clampPoint(x) - pts[j][0], clampPoint(y) - pts[j][1], j);

  // A controller moves the point it took with the D-pad; B (or A on the point) puts it down.
  usePageKeys(held ? {
    side: (step) => { move(step * STEP * 2, 0); return true; },
    up: () => move(0, -STEP * 2),
    down: () => move(0, STEP * 2),
    back: () => { setHeld(false); return true; },
  } : {});

  const at = (e: PointerEvent) => {
    const r = field.current!.getBoundingClientRect();
    return { x: VIEW.min + ((e.clientX - r.left) / r.width) * VIEW.size, y: VIEW.min + ((e.clientY - r.top) / r.height) * VIEW.size };
  };
  const down = (e: PointerEvent<HTMLButtonElement>, j: number) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setPoint(j);
    setHeld(false);
    const c = at(e);
    drag.current = { x: c.x, y: c.y, moved: false };
  };
  const drift = (e: PointerEvent<HTMLButtonElement>, j: number) => {
    const d = drag.current;
    if (!d) return;
    const c = at(e);
    const dx = Math.round(c.x - d.x), dy = Math.round(c.y - d.y);
    if (!d.moved && Math.abs(dx) + Math.abs(dy) < 24) return;
    drag.current = { x: d.x + dx, y: d.y + dy, moved: true };
    move(dx, dy, j);
  };
  const up = () => { setTimeout(() => { drag.current = null; }, 0); };
  const key = (e: KeyboardEvent<HTMLButtonElement>, j: number) => {
    const step = e.shiftKey ? STEP * 4 : STEP;
    const d: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (held && d[e.key]) {
      e.preventDefault(); e.stopPropagation();
      move(d[e.key][0], d[e.key][1], j);
    } else if (held && e.key === "Escape") {
      e.preventDefault(); e.stopPropagation();
      setHeld(false);
    }
  };
  // A click from the keyboard or a controller (detail 0) takes or puts down the point; the mouse drags it.
  const press = (detail: number, j: number) => {
    if (drag.current?.moved) return;
    setPoint(j);
    if (detail === 0) setHeld((h) => !(h && j === point));
  };
  const cur = pts[point] ?? [0, 0];
  const changedPlace = JSON.stringify(pts) !== JSON.stringify(original.places[p]);

  return (
    <div className="fm">
      <div className="fm-places" role="group" aria-label={t("editor.fmPlaces")}>
        {places.map((_, i) => (
          <Sk key={i} size="sm" on={i === p} onClick={() => { setPlace(i); setPoint(0); setHeld(false); }}>
            <i className="fm-dot" style={{ background: ROLE_COLORS[formation.roles[i]] ?? ROLE_COLORS[0] }} />{t("editor.fmPlace", { n: i + 1, role: role(i) })}
          </Sk>
        ))}
      </div>
      <div className="fm-body">
        <div className="fm-field" ref={field} aria-label={t("editor.fmField", { name })}>
          <svg viewBox={`${VIEW.min} ${VIEW.min} ${VIEW.size} ${VIEW.size}`} aria-hidden="true">
            <rect x="0" y="0" width="4096" height="4096" className="ed-pitch-line" />
            <line x1="0" y1="2048" x2="4096" y2="2048" className="ed-pitch-line" />
            <circle cx="2048" cy="2048" r="380" className="ed-pitch-line" />
            <rect x="1100" y="0" width="1896" height="596" className="ed-pitch-line" />
            <rect x="1100" y="3500" width="1896" height="596" className="ed-pitch-line" />
            <rect x="1700" y="-120" width="696" height="120" className="ed-pitch-line" />
            <rect x="1700" y="4096" width="696" height="120" className="ed-pitch-line" />
            {places.map((q, i) => i !== p && q.map(([x, y], j) => <circle key={`${i}-${j}`} cx={x} cy={y} r="34" fill={ROLE_COLORS[formation.roles[i]]} opacity=".35" />))}
            <polyline points={pts.map(([x, y]) => `${x},${y}`).join(" ")} className="fm-path" />
          </svg>
          {places.map((q, i) => i !== p && q[0] && (
            <button key={i} type="button" className="fm-other" style={{ left: pct(q[0][0]), top: pct(q[0][1]), background: ROLE_COLORS[formation.roles[i]] }}
              title={t("editor.fmPlace", { n: i + 1, role: role(i) })} aria-label={t("editor.fmPlace", { n: i + 1, role: role(i) })}
              onClick={() => { setPlace(i); setPoint(0); setHeld(false); }} />
          ))}
          {pts.map(([x, y], j) => (
            <button key={j} type="button" className={`fm-pt${j === point ? " on" : ""}${held && j === point ? " held" : ""}${whole ? " whole" : ""}`}
              style={{ left: pct(x), top: pct(y), borderColor: ROLE_COLORS[formation.roles[p]] }}
              aria-pressed={held && j === point}
              aria-label={t("editor.fmPoint", { n: j + 1, x, y })}
              onPointerDown={(e) => down(e, j)} onPointerMove={(e) => drift(e, j)} onPointerUp={up} onPointerCancel={up}
              onKeyDown={(e) => key(e, j)} onClick={(e) => press(e.detail, j)} onBlur={() => { if (j === point) setHeld(false); }}>
              {j + 1}
            </button>
          ))}
        </div>
        <div className="fm-side">
          <div className="ed-sub">{t("editor.fmPointOf", { n: point + 1, place: t("editor.fmPlace", { n: p + 1, role: role(p) }) })}</div>
          <div className="ed-grid">
            <label>{t("editor.fmX")}<input className="ed-num" type="number" min={VIEW.min} max={VIEW.min + VIEW.size} value={cur[0]} onChange={(e) => setXY(point, Number(e.target.value) || 0, cur[1])} /></label>
            <label>{t("editor.fmY")}<input className="ed-num" type="number" min={VIEW.min} max={VIEW.min + VIEW.size} value={cur[1]} onChange={(e) => setXY(point, cur[0], Number(e.target.value) || 0)} /></label>
          </div>
          <Sk size="sm" on={whole} onClick={() => setWhole((w) => !w)}>{t("editor.fmWhole")}</Sk>
          <Sk size="sm" disabled={!changedPlace} onClick={() => onChange(places.map((q, i) => (i === p ? structuredClone(original.places[i]) : q)))}>{t("editor.fmResetPlace")}</Sk>
          <Sk size="sm" onClick={onReset}>{t("editor.fmResetAll")}</Sk>
          <div className="ed-note">{t("editor.fmKeys")}</div>
          {usedBy.length > 0 && <div className="ed-note">{t("editor.fmUsedBy", { teams: usedBy.slice(0, 6).join(", ") + (usedBy.length > 6 ? "…" : ""), count: usedBy.length })}</div>}
          <div className="ed-note"><Tag tone="warn" size="sm">{t("editor.experimental")}</Tag> {t("editor.fmNote")}</div>
        </div>
      </div>
    </div>
  );
}
