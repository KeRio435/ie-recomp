import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Act, Chapters, Region, Sk } from "../components/ui";
import { Icon, LineIcon } from "../icons/Icon";
import { Art } from "../lib/art";
import { ago, cartridgeLanguages, playTime, saveName } from "../lib/format";
import type { Game, Save } from "../data/types";
import { gameName } from "../data/source";
import { errorText } from "../lib/errors";
import { usePageKeys } from "../lib/nav";
import { RegionSwitch } from "../components/Cartridges";
import type { RegionOf } from "../lib/cartridges";

/** What the game played is, in a few lines: Inazuma Eleven 1 or 2, and for 2 what differs
 *  between Fire Storm and Blizzard (the names of the region played). The story's differences
 *  stay hidden until the player asks for them. */
export function GameInfo({ game, onClose }: { game: Game; onClose: () => void }) {
  const { t } = useTranslation();
  const [spoilers, setSpoilers] = useState(false);
  const ie2 = (game.game ?? "ie2") === "ie2";
  const eu = game.nameKey.endsWith("Eu");
  const names = { fire: t(eu ? "games.fireEu" : "games.fire"), ice: t(eu ? "games.iceEu" : "games.ice") };
  return (
    <>
      <div className="veil clear" onClick={onClose} />
      <div className="game-info" role="dialog" aria-label={t("games.about.title")}>
        <div className="vt">{t(`games.family.${ie2 ? "ie2" : "ie1"}`)}</div>
        <p>{t(ie2 ? "games.about.ie2" : "games.about.ie1")}</p>
        <p className="other">{t(ie2 ? "games.about.ie2Short" : "games.about.ie1Short")}</p>
        {ie2 && <>
          <b>{t("games.about.versions", names)}</b>
          <ul>
            <li>{t("games.about.players", names)}</li>
            <li>{t("games.about.moves", names)}</li>
            <li>{t("games.about.rivals", names)}</li>
            <li>{t("games.about.trade")}</li>
          </ul>
          <div className="spoil-h">
            <b>{t("games.about.spoilers")}</b>
            <button className="spoil-b" aria-expanded={spoilers} aria-controls="game-info-spoilers" onClick={() => setSpoilers((v) => !v)}>
              {t(spoilers ? "games.about.spoilHide" : "games.about.spoilShow")}
            </button>
          </div>
          {spoilers && <ul id="game-info-spoilers">
            <li>{t("games.about.spoilStory", names)}</li>
            <li>{t("games.about.spoilJoin", names)}</li>
            <li>{t("games.about.spoilGuest", names)}</li>
          </ul>}
        </>}
      </div>
    </>
  );
}

/** Home: the large illustration, Continue, and only the chosen save. */
export function Home({ game, regions = [], onRegion, save, count, running, error, menuOpen, onChange, onPlay, onNew, onImport }: {
  /** The version played: its name and region above the logo. */
  game: Game;
  /** The regions of its game whose cartridge was given: with several, a small switch in place of the badge. */
  regions?: RegionOf[]; onRegion?: (region: string) => void;
  save: Save; count: number; running: boolean; error: unknown; menuOpen: boolean; onChange: () => void; onPlay: () => void;
  /** A new game in a new save file (the others are kept). */
  onNew: () => void; onImport: () => void;
}) {
  const { t, i18n } = useTranslation();
  const when = ago(t, save.lastPlayed, i18n.language);
  const [info, setInfo] = useState(false);
  usePageKeys({ a: onPlay, back: () => { if (!info) return false; setInfo(false); return true; } });
  return (
    <>
      <div className={`hero${info ? " raised" : ""}`}>
        <div className="gname">{gameName(t, game)} {regions.length > 1 && onRegion ? <RegionSwitch regions={regions} current={game.region} onPick={onRegion} />
          : <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />}
          <button className="info-b" title={t("games.about.title")} aria-expanded={info} onClick={() => setInfo((v) => !v)}><Icon name="info" /></button></div>
        {info && <GameInfo game={game} onClose={() => setInfo(false)} />}
        <div className="label">{t("home.lastPlayed", { when: when })}</div>
        <div className="logo">IE <span>RECOMP</span></div>
        <p>{t("home.summary", { player: save.player, team: save.team, chapter: save.chapter })}</p>
        <Act label={t(running ? "home.playing" : "home.continue")} busy={running} onClick={onPlay} />
        {error != null && <div className="play-error">{t("home.error", { reason: errorText(error, t) })}</div>}
      </div>
      <div className="strip">
        <div className="hsave">
          <Art id={save.art} className="hthumb" />
          <div className="in">
            <div className="lab">{t("home.selected")}</div>
            <b>{saveName(t, save)}</b>
            <small>{t("home.cardInfo", { team: save.team, members: save.members, time: playTime(t, save.playMinutes), when: when })}</small>
            <Chapters done={save.chapter} />
          </div>
          <div className="lv">{t("home.level")}<em>{save.level}</em></div>
        </div>
        <div className="side2">
          {count > 1 && <Sk icon="save" on={menuOpen} onClick={onChange}>{t("home.change", { count })} <LineIcon name="down" /></Sk>}
          <Sk icon="import" onClick={onImport}>{t("home.import")}</Sk>
          <Sk icon="ball" disabled={running} onClick={onNew}>{t("home.newFile")}</Sk>
        </div>
      </div>
    </>
  );
}
