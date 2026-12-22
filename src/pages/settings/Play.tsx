// Settings › In game (Solo only).
import { useTranslation } from "react-i18next";
import { Toggle } from "../../components/ui";
import type { GameSettings } from "../../data/source";
import type { Game } from "../../data/types";
import { is3ds } from "../../lib/cartridges";
import { Opt, Pick } from "./rows";

/** Whether the game has any of the In game page's features (the 3DS engine gets them one by one). */
export function hasPlayFeatures(g: GameSettings | null): boolean {
  return !!g && ["speedrun", "match_stats", "match_difficulty"].some((f) => g[`has.${f}`] === "true");
}

/** What is chosen before a game rather than during it: the match difficulty (IE2), the match
 *  statistics and the speedrun timer. The photo mode, the goal replays and the timer's corner are
 *  set where they are used, in the pause menu. Per game (every version); nothing applies online. */
export function PlaySection({ g, save, game }: { g: GameSettings; save: (c: GameSettings) => void; game?: Game }) {
  const { t } = useTranslation();
  const toggle = (id: string) => <Toggle on={g[id] === "true"} onChange={(v) => save({ [id]: String(v) })} />;
  const has = (f: string) => g[`has.${f}`] === "true";
  // The rivals' orders need the match addresses of IE2 (the engine's match_ai.cpp).
  const difficulty = has("match_difficulty") && !is3ds(game) && (game?.game ?? "ie2") === "ie2";
  const levels = ["normal", "hard", "expert"];
  return (
    <>
      {difficulty && <Opt k="play.difficulty"><Pick values={levels} labels={levels.map((l) => t(`settings.play.difficulty.choices.${l}`))}
        value={g["game.match_difficulty"]} onChange={(v) => save({ "game.match_difficulty": v })} /></Opt>}
      {has("match_stats") && <Opt k="play.matchStats">{toggle("ui.match_stats")}</Opt>}
      {has("speedrun") && <Opt k="play.speedrunTimer">{toggle("ui.speedrun_timer")}</Opt>}
      {has("speedrun") && g["ui.speedrun_timer"] === "true" && <p className="opt-note">{t("settings.play.speedrunNote")}</p>}
      <p className="opt-note">{t("settings.play.pauseNote")}</p>
    </>
  );
}
