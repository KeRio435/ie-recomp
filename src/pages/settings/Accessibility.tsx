// Settings › Accessibility: the launcher's, then the game's.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Note } from "../../components/Dialogs";
import { Toggle } from "../../components/ui";
import { launcherSettings, setLauncherSettings, type GameSettings, type LauncherSettings } from "../../data/source";
import { uiScales } from "../../lib/accessibility";
import { errorText } from "../../lib/errors";
import { Group, Opt, Pick, Seg } from "./rows";

/** Accessibility (roadmap 2.3.e): the interface's size, less motion, high contrast. Applied at
 *  once to the whole launcher (lib/accessibility.ts); the game has its own in its pause menu. */
export function AccessibilitySection({ onNote, g, save, multi }: { onNote: (n: Note) => void; g: GameSettings | null; save: (c: GameSettings) => void; multi: boolean }) {
  const { t } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  const change = (c: LauncherSettings) => { setConf(c); setLauncherSettings(c).catch(fail); };
  const scale = conf.uiScale ?? 100;
  return (
    <>
      {g?.["has.accessibility"] === "true" && <Group>{t("settings.sections.launcher")}</Group>}
      <Opt k="uiScale"><Seg items={uiScales.map((s) => `${s} %`)} value={uiScales.indexOf(scale)}
        onChange={(i) => change({ ...conf, uiScale: uiScales[i] })} /></Opt>
      <Opt k="reduceMotion"><Toggle on={!!conf.reduceMotion} onChange={(v) => change({ ...conf, reduceMotion: v })} /></Opt>
      <Opt k="highContrast"><Toggle on={!!conf.highContrast} onChange={(v) => change({ ...conf, highContrast: v })} /></Opt>
      {g && <GameAccessibility g={g} save={save} multi={multi} />}
      <p className="opt-note">{t(g?.["has.accessibility"] === "true" ? "settings.gameA11y.note" : "settings.accessibilityNote")}</p>
    </>
  );
}

/** The game's accessibility (the pause menu's General page, [accessibility] of every game's
 *  settings file: a player's preference, common to every game). Shown on both sides; « Press
 *  instead of hold » only in Solo, as in the pause menu (fast forward and Auto-A are off online).
 *  On IE3, only once its engine writes the section (`has.accessibility`). */
export function GameAccessibility({ g, save, multi = false }: { g: GameSettings; save: (c: GameSettings) => void; multi?: boolean }) {
  const { t } = useTranslation();
  if (g["has.accessibility"] !== "true") return null;
  const set = (id: string) => (v: string) => save({ [id]: v });
  const toggle = (id: string) => <Toggle on={g[id] === "true"} onChange={(v) => save({ [id]: String(v) })} />;
  const filters = ["off", "protanopia", "deuteranopia", "tritanopia"];
  const strengths = ["25", "50", "75", "100"];
  const sizes = ["75", "100", "125", "150", "175", "200"];
  return (
    <>
      <Group>{t("settings.gameA11y.title")}</Group>
      <Opt k="gameA11y.colorFilter"><Pick values={filters} labels={filters.map((f) => (f === "off" ? t("settings.off") : t(`settings.gameA11y.colorFilter.choices.${f}`)))}
        value={g["accessibility.color_filter"]} onChange={set("accessibility.color_filter")} /></Opt>
      {g["accessibility.color_filter"] !== "off" && <Opt k="gameA11y.colorStrength"><Pick values={strengths} labels={strengths.map((v) => `${v} %`)}
        value={g["accessibility.color_strength"]} onChange={set("accessibility.color_strength")} /></Opt>}
      <Opt k="gameA11y.menuSize"><Pick values={sizes} labels={sizes.map((v) => `${v} %`)} value={g["accessibility.ui_scale"]} onChange={set("accessibility.ui_scale")} /></Opt>
      <Opt k="gameA11y.highContrast">{toggle("accessibility.high_contrast")}</Opt>
      <Opt k="gameA11y.reduceFlashes">{toggle("accessibility.reduce_flashes")}</Opt>
      {!multi && <Opt k="gameA11y.holdToggles">{toggle("accessibility.hold_toggles")}</Opt>}
    </>
  );
}
