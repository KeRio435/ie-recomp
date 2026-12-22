// « More »: the rarer actions of a row of buttons, each with its name, in a menu above the button.
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon, type FilledName } from "../icons/Icon";
import { useModalClose } from "../lib/nav";
import { Sk } from "./ui";

export interface MoreAction { icon: FilledName; label: string; red?: boolean; disabled?: boolean; onClick: () => void }

export function MoreActions({ items }: { items: MoreAction[] }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const close = useCallback((back = true) => {
    setOpen(false);
    if (back) box.current?.querySelector<HTMLElement>("button")?.focus();
  }, []);
  useModalClose(close, open);
  useEffect(() => {
    if (!open) return;
    box.current?.querySelector<HTMLElement>(".mi:not(:disabled)")?.focus();
    const out = (e: PointerEvent) => { if (!box.current?.contains(e.target as Node)) close(false); };
    document.addEventListener("pointerdown", out);
    return () => document.removeEventListener("pointerdown", out);
  }, [open, close]);
  return (
    <div className="more-actions" ref={box}>
      <Sk size="lg" icon="sliders" on={open || undefined} onClick={() => setOpen((v) => !v)}>{t("saves.more")}</Sk>
      {open && <div className="menu" role="group" aria-label={t("saves.more")}>
        {items.map((a) => (
          <button key={a.label} type="button" className={`mi${a.red ? " danger" : ""}`} disabled={a.disabled} onClick={() => { close(); a.onClick(); }}>
            <Icon name={a.icon} /> {a.label}
          </button>
        ))}
      </div>}
    </div>
  );
}
