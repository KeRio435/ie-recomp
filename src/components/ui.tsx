// Basic style building blocks: slanted shapes, orange action, bars, switch.
import type { ReactNode } from "react";
import { Icon, PlayIcon, type FilledName } from "../icons/Icon";

type SkProps = {
  children?: ReactNode; icon?: FilledName; on?: boolean; size?: "sm" | "lg"; red?: boolean;
  className?: string; title?: string; type?: "button" | "submit"; onClick?: () => void; disabled?: boolean;
};
/** Slanted button or tab. `on` = chosen item (inner yellow notch). */
export function Sk({ children, icon, on, size, red, className = "", title, type = "button", onClick, disabled }: SkProps) {
  const cls = ["sk", on && "on", size, red && "red", className].filter(Boolean).join(" ");
  return (
    <button type={type} className={cls} title={title} aria-pressed={on} disabled={disabled} onClick={onClick}>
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

export function Toggle({ on, mini, onChange }: { on: boolean; mini?: boolean; onChange?: (v: boolean) => void }) {
  const cls = `toggle${on ? " on" : ""}${mini ? " mini" : ""}`;
  if (mini && !onChange) {
    return <span aria-hidden="true" className={cls}><i /></span>;
  }
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      disabled={!onChange}
      className={cls}
      onClick={(e) => { e.stopPropagation(); onChange?.(!on); }}
    >
      <i />
    </button>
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

/** A version's region, as a small slanted badge beside its name: FR, EU, IT, JP; with `lang`,
 *  the language of its cartridge after it, in that language ("EU · English"). */
export function Region({ code, title, lang }: { code: string; title?: string; lang?: string }) {
  if (!code) return null;
  const badge = <i className="rg" title={title}>{code}</i>;
  return lang ? <span className="rgl">{badge}<span className="rl">{lang}</span></span> : badge;
}
