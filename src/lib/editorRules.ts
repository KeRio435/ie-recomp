// The editor's match rules and formations (roadmap 4.3.b): the pure parts of Editor.tsx and FormationEditor.tsx,
// tested in scripts/test-frontend.mjs. Rust: editor.rs (Rule, Objective, Formation).
import type { Objective } from "../data/types";

/** The kinds of objectives of gamerule.dat (Rust OBJECTIVE_KINDS): their names, and the count each one has
 *  (null: chosen, lead by N goals or take the ball N times). */
export const OBJECTIVES: Record<number, { key: string; count: number | null }> = {
  1: { key: "goals", count: 1 }, 6: { key: "lead", count: null }, 7: { key: "hold", count: 0 }, 8: { key: "steal", count: null },
};
/** Whether a kind's count is chosen; the known kinds with a fixed count do not show it (an unknown kind does). */
export const countMatters = (kind: number) => !(kind in OBJECTIVES) || OBJECTIVES[kind].count === null;
/** A side's objective with another kind: a fixed count, or the one it had (1 at least). */
export function withKind(o: Objective, kind: number): Objective {
  const fixed = OBJECTIVES[kind]?.count;
  return { kind, count: fixed ?? Math.max(1, Math.min(99, o.count)) };
}
/** "15:00" for 900 seconds. */
export const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
/** The first half the game accepts: 60 to 65 535 seconds. */
export const firstHalf = (s: number) => Math.max(60, Math.min(65535, Math.round(s)));

/** The colours of the roles of a formation's places: 1 GK, 2 DF, 3 MF, 4 FW. */
export const ROLE_COLORS = ["#fff", "#ffd34d", "#2a8bff", "#3ddc84", "#ff4d5a"];

/** The part of the field drawn: the field (0 to 4 095) and a margin, where the game has a few points too. */
export const VIEW = { min: -300, size: 4696 };
/** A point stays where tools/ie2_data.py accepts it (-1 024 to 5 119) and where it can be seen. */
export const clampPoint = (v: number) => Math.max(VIEW.min, Math.min(VIEW.min + VIEW.size, Math.round(v)));
/** The step of an arrow (Shift: 4 times). */
export const STEP = 32;

/** The places with `place`'s point `point` (or all its points, with `whole`) moved by (dx, dy), kept in the field drawn. */
export function movePoints(places: [number, number][][], place: number, point: number, dx: number, dy: number, whole: boolean): [number, number][][] {
  return places.map((pts, i) => (i !== place ? pts : pts.map(([x, y], j) => (whole || j === point ? [clampPoint(x + dx), clampPoint(y + dy)] : [x, y]) as [number, number])));
}

/** The players' spots of a formation for the small pitch of a team: [role, x, y] of each place's first point, on the field. */
export function spotsOfPlaces(roles: number[], places: [number, number][][]): [number, number, number][] {
  const on = (v: number) => Math.max(0, Math.min(4095, v));
  return roles.map((r, i) => [r, on(places[i]?.[0]?.[0] ?? 0), on(places[i]?.[0]?.[1] ?? 0)]);
}
