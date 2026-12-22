import { useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import type { FilledName } from "../icons/Icon";
import type { LauncherMode } from "../data/source";

/** The Solo side's pages. */
export type SoloPageId = "home" | "saves" | "mods" | "achievements" | "gallery" | "editor" | "settings";
/** The Multiplayer side's pages (IE1 online); Settings is shared, with only what applies online. */
export type MultiPageId = "online" | "character" | "friends" | "account" | "settings";
export type PageId = SoloPageId | MultiPageId;

export const pages: [SoloPageId, FilledName][] = [
  ["home", "home"], ["saves", "save"], ["mods", "mods"], ["achievements", "trophy"], ["gallery", "image"], ["editor", "pen"], ["settings", "sliders"],
];
export const multiPages: [MultiPageId, FilledName][] = [
  ["online", "home"], ["character", "jersey"], ["friends", "ball"], ["account", "lock"], ["settings", "sliders"],
];

export function pagesOf(mode: LauncherMode): [PageId, FilledName][] {
  return mode === "multi" ? multiPages : pages;
}

/** A page's name in the tabs: the Multiplayer side has its own names (multi.tabs). */
export function pageLabel(id: PageId, mode: LauncherMode): string {
  return mode === "multi" && id !== "settings" ? `multi.tabs.${id}` : `tabs.${id}`;
}

export function Nav({ page, mode, onPage }: { page: PageId; mode: LauncherMode; onPage: (p: PageId) => void }) {
  const { t } = useTranslation();
  return (
    <nav className="nav">
      {pagesOf(mode).map(([id, icon]) => <Sk key={id} icon={icon} on={page === id} onClick={() => onPage(id)}>{t(pageLabel(id, mode))}</Sk>)}
    </nav>
  );
}

/** The switch between the two sides, in the title bar: two slanted buttons, reachable with Tab and
 *  the arrows, M on the keyboard and View (Select) on a controller. The chosen side is marked by
 *  one slanted pill that slides from one button to the other. */
export function ModeSwitch({ mode, onMode }: { mode: LauncherMode; onMode: (m: LauncherMode) => void }) {
  const { t, i18n } = useTranslation();
  const refs = useRef<Record<LauncherMode, HTMLButtonElement | null>>({ solo: null, multi: null });
  const [pill, setPill] = useState<{ left: number; width: number } | null>(null);
  useLayoutEffect(() => {
    const place = () => {
      const b = refs.current[mode];
      if (b) setPill({ left: b.offsetLeft, width: b.offsetWidth });
    };
    place();
    // The labels change width with the language and once the fonts are loaded.
    void document.fonts?.ready.then(place);
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [mode, i18n.language]);
  return (
    <div className={`mode-switch is-${mode}`} role="radiogroup" aria-label={t("multi.switch.label")} title={t("multi.switch.hint")}>
      {pill && <i className="mode-pill" aria-hidden="true" style={{ transform: `translateX(${pill.left}px)`, width: pill.width }} />}
      {(["solo", "multi"] as const).map((m) => (
        <button key={m} ref={(el) => { refs.current[m] = el; }} type="button" role="radio" aria-checked={mode === m}
          className={`sk mode-${m}${mode === m ? " on" : ""}`} onClick={() => onMode(m)}>
          {t(`multi.switch.${m}`)}
        </button>
      ))}
    </div>
  );
}
