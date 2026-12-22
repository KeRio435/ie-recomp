// The rows of the Settings pages: a setting with its help sentence, a choice, a group title and
// the « more settings » block.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Sk, ToggleLabel } from "../../components/ui";

/** A setting: its name, one plain sentence (`desc` replaces settings.<k>.desc), then its control
 *  beside them, or under them when `wide` (a row of many choices, as the 3D resolution's sizes). */
export function Opt({ k, desc, dim, wide, children }: { k: string; desc?: string; dim?: boolean; wide?: boolean; children: ReactNode }) {
  const { t } = useTranslation();
  const name = t(`settings.${k}.name`);
  return (
    <div className={`opt${dim ? " dim" : ""}${wide ? " wide" : ""}`} role="group" aria-label={name}>
      <div className="tx"><b>{name}</b><small>{desc ?? t(`settings.${k}.desc`)}</small></div>
      <ToggleLabel.Provider value={name}>{children}</ToggleLabel.Provider>
    </div>
  );
}

/** The title of a group of settings. */
export function Group({ children }: { children: ReactNode }) {
  return <h2 className="vt opt-group">{children}</h2>;
}

export function Seg({ items, value, onChange, disabled }: { items: ReactNode[]; value: number; onChange: (i: number) => void; disabled?: boolean }) {
  return <div className="seg">{items.map((label, i) => <Sk key={i} size="sm" on={i === value} disabled={disabled} onClick={() => onChange(i)}>{label}</Sk>)}</div>;
}
/** A choice among values of the game's settings, shown with these labels. */
export function Pick({ values, labels, value, onChange, disabled }: { values: string[]; labels: ReactNode[]; value: string | undefined; onChange: (v: string) => void; disabled?: boolean }) {
  return <Seg items={labels} value={disabled ? -1 : values.indexOf(value ?? "")} disabled={disabled} onChange={(i) => onChange(values[i])} />;
}
