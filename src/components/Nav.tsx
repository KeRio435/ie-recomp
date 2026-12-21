import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import type { FilledName } from "../icons/Icon";
import type { LauncherMode } from "../data/source";

/** The Solo side's pages. */
export type SoloPageId = "home" | "saves" | "mods" | "achievements" | "gallery" | "editor" | "settings";
/** The Multiplayer side's pages (IE1 online); Settings is shared, with only what applies online. */
export type MultiPageId = "online" | "onlineSave" | "character" | "friends" | "club" | "matches" | "account" | "settings";
export type PageId = SoloPageId | MultiPageId;

export const pages: [SoloPageId, FilledName][] = [
  ["home", "home"], ["saves", "save"], ["mods", "mods"], ["achievements", "trophy"], ["gallery", "image"], ["editor", "pen"], ["settings", "sliders"],
];
export const multiPages: [MultiPageId, FilledName][] = [
  ["online", "home"], ["onlineSave", "save"], ["character", "jersey"], ["friends", "ball"], ["club", "flag"], ["matches", "trophy"], ["account", "lock"], ["settings", "sliders"],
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
 *  the arrows, M on the keyboard and View (Select) on a controller. */
export function ModeSwitch({ mode, onMode }: { mode: LauncherMode; onMode: (m: LauncherMode) => void }) {
  const { t } = useTranslation();
  return (
    <div className="mode-switch" role="radiogroup" aria-label={t("multi.switch.label")} title={t("multi.switch.hint")}>
      {(["solo", "multi"] as const).map((m) => (
        <button key={m} type="button" role="radio" aria-checked={mode === m} className={`sk mode-${m}${mode === m ? " on" : ""}`} onClick={() => onMode(m)}>
          {t(`multi.switch.${m}`)}
        </button>
      ))}
    </div>
  );
}
