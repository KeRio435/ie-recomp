// Basic style building blocks: slanted shapes, orange action, bars, switch.
import type { ReactNode } from "react";
import { createContext, useContext } from "react";
import { Icon, LineIcon, PlayIcon, type FilledName } from "../icons/Icon";

type SkProps = {
  children?: ReactNode; icon?: FilledName; on?: boolean; size?: "sm" | "lg"; red?: boolean;
  className?: string; title?: string; type?: "button" | "submit"; onClick?: () => void; disabled?: boolean;
  /** "tab" inside a role="tablist": the chosen one is aria-selected instead of aria-pressed. */
  role?: "tab";
};
/** Slanted button or tab. `on` = chosen item (inner yellow notch). */
export function Sk({ children, icon, on, size, red, className = "", title, type = "button", onClick, disabled, role }: SkProps) {
  const cls = ["sk", on && "on", size, red && "red", className].filter(Boolean).join(" ");
  const state = role === "tab" ? { role, "aria-selected": !!on } : { "aria-pressed": on };
  return (
    <button type={type} className={cls} title={title} {...state} disabled={disabled} onClick={onClick}>
      {icon && <Icon name={icon} />}{children}
    </button>
  );
}

/** The main action, in orange: Continue, Play, Update. */
export function Act({ label, icon, compact, busy, disabled, onClick }: { label: string; icon?: FilledName; compact?: boolean; busy?: boolean; disabled?: boolean; onClick?: () => void }) {
  return (
    <button className={`act${compact ? " compact" : ""}${busy ? " busy" : ""}${disabled ? " off" : ""}`} disabled={busy || disabled} onClick={onClick}>
      <i className="box">{icon ? <Icon name={icon} /> : <PlayIcon />}</i><b>{label}</b>
    </button>
  );
}

/** The story's 10 chapters, as slanted segments. */
export function Chapters({ done, total = 10 }: { done: number; total?: number }) {
  return (
    <div className="chapters" role="img" aria-label={`${done} / ${total}`}>
      {Array.from({ length: total }, (_, i) => <i key={i} className={i < done ? "done" : ""} />)}
    </div>
  );
}

export function Bar({ value }: { value: number }) {
  return <div className="bar"><i style={{ width: `${Math.round(value * 100)}%` }} /></div>;
}

/** A value to slide, drawn like the bars; what it says is written after it. */
export function Slider({ value, min = 0, max, text, label, disabled, onChange }: {
  value: number; min?: number; max: number; text: string; label?: string; disabled?: boolean; onChange: (v: number) => void;
}) {
  const rowLabel = useContext(ToggleLabel);
  const at = (value - min) / (max - min);
  return (
    <>
      <div className="range"><Bar value={at} /><b className="knob" style={{ left: `${100 * at}%` }} />
        <input type="range" min={min} max={max} value={value} disabled={disabled} aria-label={label ?? rowLabel} aria-valuetext={text} onChange={(e) => onChange(+e.target.value)} /></div>
      <em>{text}</em>
    </>
  );
}

/** The name of the setting a row's switch changes (Settings' Opt), for screen readers. */
export const ToggleLabel = createContext<string | undefined>(undefined);

export function Toggle({ on, mini, onChange, label, inert }: {
  on: boolean; mini?: boolean; onChange?: (v: boolean) => void;
  /** Its name for screen readers (else the row's, ToggleLabel). */
  label?: string;
  /** Inside a row that already toggles with Space (a list option): a plain shape clicked with the
   *  mouse only, not a second control inside the row (WCAG 4.1.2, nested interactive). */
  inert?: boolean;
}) {
  const rowLabel = useContext(ToggleLabel);
  const cls = `toggle${on ? " on" : ""}${mini ? " mini" : ""}`;
  if (mini && !onChange) {
    return <span aria-hidden="true" className={cls}><i /></span>;
  }
  if (inert) {
    return <span aria-hidden="true" className={cls} onClick={(e) => { e.stopPropagation(); onChange?.(!on); }}><i /></span>;
  }
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label ?? rowLabel}
      disabled={!onChange}
      className={cls}
      onClick={(e) => { e.stopPropagation(); onChange?.(!on); }}
    >
      <i />
    </button>
  );
}

/** A page's title, and after it what the page is about in a few words. The cartridge is in the title
 *  bar on every page: it is not repeated here. */
export function PageTitle({ title, className, children }: { title: ReactNode; className?: string; children?: ReactNode }) {
  return <div className={`ttl${className ? ` ${className}` : ""}`}><h1>{title}</h1>{children && <span>{children}</span>}</div>;
}

/** What most players never need, folded under one line. `open`: unfolded at first (something in it
 *  was changed). */
export function More({ label, open = false, tone, children }: { label: ReactNode; open?: boolean; tone?: "warn"; children: ReactNode }) {
  return (
    <details className={`more${tone ? ` more-${tone}` : ""}`} open={open}>
      <summary><LineIcon name="chev" />{label}</summary>
      <div className="more-body">{children}</div>
    </details>
  );
}

/** Nothing to show (no save, screenshot, mod…): a dotted frame, like the area where a file is dropped. */
export function Empty({ icon, title, text, action }: { icon: FilledName; title: string; text: string; action?: ReactNode }) {
  return (
    <div className="empty-card">
      <Icon name={icon} />
      <div className="tx"><b>{title}</b><p>{text}</p></div>
      {action}
    </div>
  );
}

/** What a tag says, by its colour: neutral (cyan), ok (green), warn (amber), danger (red), muted
 *  (grey), info (blue); region (a version's region or edition, its text as written); preview and
 *  soon (a version's state); solid and conflict (filled, on a list row: edited, built in…). */
export type TagTone = "neutral" | "ok" | "warn" | "danger" | "muted" | "info" | "region" | "preview" | "soon" | "solid" | "conflict" | "code";

/** The tone of a status class from the cloud helpers ("ok", "warn", "err" or ""). */
export function toneOf(cls: string | null | undefined): TagTone {
  return cls === "err" ? "danger" : cls === "ok" || cls === "warn" ? cls : "neutral";
}

/** A small slanted label (status, mark, region, count). Every tag of the launcher is one: same
 *  shape, height and font, always whole (never wraps, shrinks or gets cut); `count` for a number. */
export function Tag({ tone = "neutral", count, size, title, className, children }: {
  tone?: TagTone; count?: boolean; size?: "sm" | "lg"; title?: string; className?: string; children: ReactNode;
}) {
  const cls = ["tag", `tag-${tone}`, count && "tag-count", size && `tag-${size}`, className].filter(Boolean).join(" ");
  return <span className={cls} title={title}>{children}</span>;
}

/** A version's region, as a small slanted badge beside its name: FR, EU, IT, JP; with `lang`,
 *  the language of its cartridge after it, in that language ("EU · English"). */
export function Region({ code, title, lang }: { code: string; title?: string; lang?: string }) {
  if (!code) return null;
  const badge = <Tag tone="region" title={title}>{code}</Tag>;
  return lang ? <span className="rgl">{badge}<span className="rl">{lang}</span></span> : badge;
}
