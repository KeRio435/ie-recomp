// style-ok-file: the buttons drawn as on each controller, in the controllers' own colours.
// Controller button icons, drawn for the project (no manufacturer's image).
// The buttons are named by their role, as on an Xbox controller: A confirm, B back,
// X and Y the secondary actions; LR the shoulder buttons, UD the D-pad (up / down).
import { useTranslation } from "react-i18next";
import type { ReactNode } from "react";
import type { PadStyle } from "../lib/pad";
import { useKeyLabel } from "../lib/keys";

export type Button = "A" | "B" | "X" | "Y" | "LR" | "UD" | "K";

const round = (fill: string, body: ReactNode, ring = "rgba(255,255,255,.22)") => (
  <svg className="glyph" viewBox="0 0 22 22" aria-hidden>
    <circle cx="11" cy="11" r="10" fill={fill} stroke={ring} strokeWidth="1.2" />
    {body}
  </svg>
);
const letter = (l: string, color: string) => (
  <text x="11" y="15.2" textAnchor="middle" fontFamily="KT" fontSize="12" fill={color}>{l}</text>
);
const pill = (label: string) => <i className="glyph-sh">{label}</i>;
const key = (label: string) => <i className="key">{label}</i>;
const dpad = (
  <svg className="glyph" viewBox="0 0 22 22" aria-hidden>
    <path d="M8 1.5h6v6.5h6.5v6H14v6.5H8V14H1.5V8H8z" fill="#11182e" stroke="rgba(255,255,255,.3)" strokeWidth="1.1" strokeLinejoin="round" />
    <path d="M11 3.6l2.4 3h-4.8zM11 18.4l2.4-3h-4.8z" fill="#fff" />
  </svg>
);

const xbox: Record<"A" | "B" | "X" | "Y", ReactNode> = {
  A: round("#11182e", letter("A", "#5fd35f")), B: round("#11182e", letter("B", "#ff5a5a")),
  X: round("#11182e", letter("X", "#4fa3ff")), Y: round("#11182e", letter("Y", "#ffcc33")),
};
// PlayStation: cross (confirm), circle (back), square, triangle.
const sw = { fill: "none", strokeWidth: 1.9, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
const ps: Record<"A" | "B" | "X" | "Y", ReactNode> = {
  A: round("#11182e", <path d="M7.2 7.2l7.6 7.6M14.8 7.2l-7.6 7.6" stroke="#8fb2ff" {...sw} />),
  B: round("#11182e", <circle cx="11" cy="11" r="4.4" stroke="#ff6b6b" {...sw} />),
  X: round("#11182e", <rect x="7" y="7" width="8" height="8" rx=".6" stroke="#f28fd0" {...sw} />),
  Y: round("#11182e", <path d="M11 6.4l4.8 8.2H6.2z" stroke="#4fd1a5" {...sw} />),
};
// Nintendo: A confirms and B goes back too; the X and Y roles carry the letters Y and X.
const nin: Record<"A" | "B" | "X" | "Y", ReactNode> = {
  A: round("#2a2f3d", letter("A", "#fff")), B: round("#2a2f3d", letter("B", "#fff")),
  X: round("#2a2f3d", letter("Y", "#fff")), Y: round("#2a2f3d", letter("X", "#fff")),
};

/** A face button by its place (0 south, 1 east, 2 west, 3 north), as the controller prints it:
 *  on a Nintendo controller the south button is B. */
export function Face({ place, style }: { place: number; style: PadStyle }): ReactNode {
  const role = (["A", "B", "X", "Y"] as const)[place];
  if (style === "playstation") return ps[role];
  if (style === "nintendo") return round("#2a2f3d", letter(["B", "A", "Y", "X"][place], "#fff"));
  return xbox[role];
}

export function Glyph({ b, style }: { b: Button; style: PadStyle }): ReactNode {
  const { t } = useTranslation();
  const label = useKeyLabel();
  if (b === "K") return key(t("keys.ctrlK"));
  if (style === "keyboard") {
    // Key names are translated (Enter, Esc…); the tab keys are the places of Q and E, named as
    // the layout prints them (A and E on AZERTY).
    const k: Record<Exclude<Button, "K">, ReactNode> = {
      A: key(t("keys.enter")), B: key(t("keys.escape")), X: key(t("keys.space")), Y: key(t("keys.delete")),
      LR: <>{key(label("Q", t))}{key(label("E", t))}</>, UD: <>{key("↑")}{key("↓")}</>,
    };
    return k[b];
  }
  if (b === "UD") return dpad;
  if (b === "LR") {
    const [l, r] = style === "playstation" ? ["L1", "R1"] : style === "nintendo" ? ["L", "R"] : ["LB", "RB"];
    return <>{pill(l)}{pill(r)}</>;
  }
  return (style === "playstation" ? ps : style === "nintendo" ? nin : xbox)[b];
}

/** The D-pad with one arm lit: 0 up, 1 down, 2 left, 3 right. */
export function DpadGlyph({ dir }: { dir: number }): ReactNode {
  const arrows = ["M11 3.6l2.4 3h-4.8z", "M11 18.4l2.4-3h-4.8z", "M3.6 11l3-2.4v4.8z", "M18.4 11l-3-2.4v4.8z"];
  const arms = ["M8 1.5h6V8H8z", "M8 14h6v6.5H8z", "M1.5 8H8v6H1.5z", "M14 8h6.5v6H14z"];
  return (
    <svg className="glyph" viewBox="0 0 22 22" aria-hidden>
      <path d="M8 1.5h6v6.5h6.5v6H14v6.5H8V14H1.5V8H8z" fill="#11182e" stroke="rgba(255,255,255,.3)" strokeWidth="1.1" strokeLinejoin="round" />
      <path d={arms[dir]} fill="#2a6bff" />
      <path d={arrows[dir]} fill="#fff" />
    </svg>
  );
}

/** A stick (L or R) pushed in a direction (0 up, 1 down, 2 left, 3 right), or pressed (-1). */
export function StickGlyph({ side, dir }: { side: "L" | "R"; dir: number }): ReactNode {
  const arrows = ["M11 2.2l2.6 3.2H8.4z", "M11 19.8l2.6-3.2H8.4z", "M2.2 11l3.2-2.6v5.2z", "M19.8 11l-3.2-2.6v5.2z"];
  return (
    <svg className="glyph" viewBox="0 0 22 22" aria-hidden>
      <circle cx="11" cy="11" r="10" fill="#11182e" stroke="rgba(255,255,255,.22)" strokeWidth="1.2" />
      <circle cx="11" cy="11" r="5.6" fill={dir < 0 ? "#2a6bff" : "#1d2640"} stroke="rgba(255,255,255,.35)" strokeWidth="1" />
      <text x="11" y="13.6" textAnchor="middle" fontFamily="KT" fontSize="7.5" fill="#fff">{side}</text>
      {dir >= 0 && <path d={arrows[dir]} fill="#3ad0ff" />}
    </svg>
  );
}

/** Start, Back (Select) and the Guide button, drawn as each controller has them. */
export function SystemGlyph({ which, style }: { which: "start" | "back" | "guide"; style: PadStyle }): ReactNode {
  const ink = { fill: "none", stroke: "#fff", strokeWidth: 1.5, strokeLinecap: "round" as const };
  if (style === "nintendo") {
    const body = which === "start" ? <path d="M11 6.5v9M6.5 11h9" {...ink} strokeWidth={2} />
      : which === "back" ? <path d="M6.5 11h9" {...ink} strokeWidth={2} />
      : <path d="M6.5 11.5L11 7.2l4.5 4.3M8 10.6v4.6h6v-4.6" {...ink} />;
    return round("#2a2f3d", body);
  }
  if (style === "playstation") {
    if (which === "guide") return round("#11182e", <path d="M9.2 6.5v9l2.2.8V9.2c0-.8 1.4-.8 1.4 0v3c1.8.6 2.8-.2 2.8-1.9 0-1.8-1-2.6-3.4-3.3z" fill="#fff" />);
    return pill(which === "start" ? "OPTIONS" : "SHARE");
  }
  if (which === "start") return round("#11182e", <path d="M7 8h8M7 11h8M7 14h8" {...ink} />);
  if (which === "back") return round("#11182e", <><rect x="6.5" y="6.5" width="6" height="6" rx="1" {...ink} /><rect x="9.5" y="9.5" width="6" height="6" rx="1" {...ink} /></>);
  return round("#11182e", <circle cx="11" cy="11" r="4.6" fill="none" stroke="#5fd35f" strokeWidth="1.8" />);
}

/** A shoulder button or a trigger, as a small pill (LB, L1, ZL…). */
export function ShoulderGlyph({ name, style }: { name: "leftshoulder" | "rightshoulder" | "lefttrigger" | "righttrigger"; style: PadStyle }): ReactNode {
  const labels: Record<string, [string, string, string]> = {
    leftshoulder: ["LB", "L1", "L"], rightshoulder: ["RB", "R1", "R"], lefttrigger: ["LT", "L2", "ZL"], righttrigger: ["RT", "R2", "ZR"],
  };
  const [x, p, n] = labels[name];
  return pill(style === "playstation" ? p : style === "nintendo" ? n : x);
}
