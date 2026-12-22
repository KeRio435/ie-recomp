// Settings › Controls: the button icons, the binder, and the stylus moved with a controller.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Binder } from "../../components/Binder";
import { Toggle } from "../../components/ui";
import type { GameSettings } from "../../data/source";
import { getPadChoice, padChoices, setPadChoice } from "../../lib/pad";
import { Group, Opt, Pick, Seg } from "./rows";

/** The controller's stylus cursor (the pause menu's Controls page, "Touch screen"): the stick
 *  that moves it over the bottom screen, its speed and its acceleration. */
export function StylusSection({ g, save }: { g: GameSettings; save: (c: GameSettings) => void }) {
  const { t } = useTranslation();
  const sticks = ["right", "left", "off"];
  const off = g["gamepad.cursor_stick"] === "off";
  return (
    <>
      <Group>{t("settings.stylus.title")}</Group>
      <Opt k="stylus.stick"><Pick values={sticks} labels={sticks.map((s) => t(`settings.stylus.stick.choices.${s}`))} value={g["gamepad.cursor_stick"]} onChange={(v) => save({ "gamepad.cursor_stick": v })} /></Opt>
      <Opt k="stylus.speed" dim={off}><Pick values={["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]} labels={["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]} disabled={off}
        value={g["gamepad.cursor_speed"]} onChange={(v) => save({ "gamepad.cursor_speed": v })} /></Opt>
      <Opt k="stylus.acceleration" dim={off}><Toggle on={g["gamepad.cursor_acceleration"] === "true" && !off} onChange={off ? undefined : (v) => save({ "gamepad.cursor_acceleration": String(v) })} /></Opt>
    </>
  );
}

export function ControlsSection({ g, save, ctr, multi }: { g: GameSettings | null; save: (c: GameSettings) => void; ctr: boolean; multi: boolean }) {
  const { t } = useTranslation();
  const [pad, setPad] = useState(getPadChoice);
  return (
    <>
      <Opt k="buttonIcons"><Seg items={padChoices.map((c) => t(`settings.buttonIcons.choices.${c}`))} value={padChoices.indexOf(pad)}
        onChange={(i) => { setPad(padChoices[i]); setPadChoice(padChoices[i]); }} /></Opt>
      {g && <Binder settings={g} onChange={save} is3ds={ctr} online={multi} />}
      {!ctr && g && <StylusSection g={g} save={save} />}
      <p className="opt-note">{t("settings.inGameNote")}</p>
      {!multi && g?.["has.speedrun"] === "true" && <p className="opt-note">{t("settings.play.speedrunCombo")}</p>}
    </>
  );
}
