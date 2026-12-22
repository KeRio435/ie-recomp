// Settings › About: the versions, who made what the launcher and the game are built on, and the open-source
// components inside the launcher with their licences (src/data/licenses.json, written by
// scripts/licenses.mjs from Cargo.lock and node_modules). Nothing of the game is claimed: it
// comes from the player's own cartridge.
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import { languages } from "../i18n";
import licenses from "../data/licenses.json";

type Entry = [name: string, version: string, licence: string];

/** The game's components (the engine's kit ships their full licences in licenses/). */
const engine: [string, string | null][] = [
  ["SDL 3", "zlib"], ["Dear ImGui", "MIT"], ["ds-decomp (dsd)", null], ["AMD FidelityFX FSR 1", "MIT"], ["SMAA", "MIT"],
];
/** The launcher's fonts (src/assets/fonts/). */
const fonts: [string, string][] = [["Kanit", "SIL OFL 1.1"], ["Barlow Semi Condensed", "SIL OFL 1.1"]];

export function Credits({ version, kit, badge }: { version?: string | null; kit?: string | null; badge?: ReactNode }) {
  const { t } = useTranslation();
  const [all, setAll] = useState(false);
  const rust = licenses.rust as Entry[], js = licenses.js as Entry[];
  const direct = (list: Entry[], names: string[]) => list.filter(([n]) => names.includes(n));
  const used = [...direct(js, licenses.direct.js), ...direct(rust, licenses.direct.rust)];
  const count = rust.length + js.length;
  const translated = languages().filter((l) => l.community && l.authors.length);
  const line = ([n, v, l]: Entry) => <li key={`${n}@${v}`}><b>{n}</b> <span>{v}</span> <em>{l}</em></li>;
  return (
    <div className="credits">
      <div className="opt first"><div className="tx"><b>{t("settings.credits.project")}{badge}</b><small>{t("settings.about.versionsValue", { launcher: version ?? "—", kit: kit ?? "—" })}</small><small>{t("settings.credits.projectText")}</small>
        <small className="path">github.com/NassCT/ie-recomp</small></div></div>
      <div className="opt"><div className="tx"><b>{t("settings.credits.base")}</b><small>{t("settings.credits.baseText")}</small>
        <small className="path">github.com/matheus2x/ie3ogre-nds-recomp</small></div></div>
      {translated.length > 0 && <div className="opt"><div className="tx"><b>{t("settings.credits.translations")}</b>
        <ul className="lic">{translated.map((l) => <li key={l.code}><b>{l.authors.join(", ")}</b> <span lang={l.code}>{l.name}</span> <em>{l.done} %</em></li>)}</ul>
        <small>{t("settings.credits.translationsText")}</small></div></div>}
      <div className="opt"><div className="tx"><b>{t("settings.credits.game")}</b>
        <ul className="lic">{engine.map(([n, l]) => <li key={n}><b>{n}</b>{l && <em>{l}</em>}</li>)}</ul>
        <small>{t("settings.credits.gameText")}</small></div></div>
      <div className="opt"><div className="tx"><b>{t("settings.credits.launcher")}</b>
        <ul className="lic">{fonts.map(([n, l]) => <li key={n}><b>{n}</b> <span>{t("settings.credits.font")}</span> <em>{l}</em></li>)}{used.map(line)}</ul>
        <small>{t("settings.credits.launcherText", { count })}</small></div>
        <Sk size="sm" on={all} onClick={() => setAll((v) => !v)}>{t(all ? "settings.credits.hideAll" : "settings.credits.showAll", { count })}</Sk></div>
      {all && <ul className="lic all">{[...js, ...rust].map(line)}</ul>}
      <p className="opt-note">{t("settings.about.legal")}</p>
    </div>
  );
}
