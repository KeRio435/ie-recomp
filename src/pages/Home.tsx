import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Act, Chapters, Region, Sk, Tag } from "../components/ui";
import { Icon, LineIcon } from "../icons/Icon";
import { Art } from "../lib/art";
import { ago, cartridgeLanguages, isOtherVersion, playTime, saveName, saveOrigin, withTeam } from "../lib/format";
import type { Game, Save } from "../data/types";
import { gameName, openFolder } from "../data/source";
import { errorText } from "../lib/errors";
import { useModalClose, usePageKeys } from "../lib/nav";
import { RegionSwitch } from "../components/Cartridges";
import {
  cartridgeSubtitle,
  cartridgeTitle,
  editionOf,
  ie2PairNames,
  isPreview,
  regionKey,
  type RegionOf,
} from "../lib/cartridges";

/** What the game played is, in a few lines: Inazuma Eleven 1, 2 or 3, and for 2 what differs
 *  between Firestorm and Blizzard (the names of the region played). The story's differences
 *  stay hidden until the player asks for them. */
export function GameInfo({ game, onClose }: { game: Game; onClose: () => void }) {
  const { t } = useTranslation();
  useModalClose(onClose);
  const [spoilers, setSpoilers] = useState(false);
  const f = game.game ?? "ie2";
  const ie2 = f === "ie2";
  const ie3 = f === "ie3";
  const names = ie2PairNames(game.region);
  return (
    <>
      <div className="veil clear" onClick={onClose} />
      <div className="game-info" role="dialog" aria-label={t("games.about.title")}>
        <div className="vt">{t(`games.family.${f}`, { defaultValue: f })}</div>
        <p>{t(ie3 ? "games.about.ie3" : ie2 ? "games.about.ie2" : "games.about.ie1")}</p>
        <p className="other">{t(ie3 ? "games.about.ie3Short" : ie2 ? "games.about.ie2Short" : "games.about.ie1Short")}</p>
        {ie3 && <>
          <b>{t("games.about.ie3Versions")}</b>
          <ul>
            <li>{t("games.about.ie3Ogre")}</li>
            <li>{t("games.about.ie3BombSpark")}</li>
            <li>{t("games.about.ie3Lang")}</li>
          </ul>
        </>}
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

/** The series a cartridge belongs to, as written on its box ("Inazuma Eleven 2"), when its full
 *  title has more than the edition's name; empty for "Inazuma Eleven" and the Japanese title. */
function seriesOf(full: string, short: string): string {
  if (full === short || !full.endsWith(short)) return "";
  return full.slice(0, full.length - short.length).replace(/[\s:\-–—]+$/, "").trim();
}

/** Shared cartridge heading on Home and Home3ds: the original cartridge title in large (the series
 *  above it, small), the small grey translated edition name under it when different,
 *  the exact Region · Language badge always visible, the Preview pill, and the edition-safe region switcher when several
 *  regions were given. */
function GameHeading({ game, regions, onRegion, info, onToggleInfo }: {
  game: Game; regions: RegionOf[]; onRegion?: (region: string) => void; info: boolean; onToggleInfo: () => void;
}) {
  const { t } = useTranslation();
  const title = cartridgeTitle(game, "short", t);
  const series = seriesOf(cartridgeTitle(game, "full", t), title);
  const sub = cartridgeSubtitle(t, game);
  const fullLangs = cartridgeLanguages(game.languages);
  const regionTip = [t(`regions.${game.region}`, { defaultValue: game.region }), fullLangs].filter(Boolean).join(" · ");
  const hasSwitch = regions.length > 1 && !!onRegion;
  return (
    <div className="gname">
      {series && <span className="gname-series">{series}</span>}
      <h2 className="logo gname-title">{title}</h2>
      {sub && <span className="gname-sub">{sub}</span>}
      <div className="gname-row">
        {hasSwitch
          ? <span className="rgl"><RegionSwitch regions={regions} current={regionKey(game)} edition={editionOf(game)} onPick={onRegion} /><span className="rl">{fullLangs}</span></span>
          : <Region code={game.region} title={regionTip} lang={fullLangs} />}
        {isPreview(game) && <Tag tone="preview" title={t("games.previewHint")}>{t("games.preview")}</Tag>}
        <button className="info-b" title={t("games.about.title")} aria-label={t("games.about.title")} aria-expanded={info} onClick={onToggleInfo}><Icon name="info" /></button>
      </div>
    </div>
  );
}

/** Home for 3DS games (Inazuma Eleven 3): launches directly without requiring a DS .sav file. */
export function Home3ds({ game, regions = [], onRegion, save, running, error, onPlay, onImport, onBackups }: {
  game: Game; regions?: RegionOf[]; onRegion?: (region: string) => void;
  save?: Save; running: boolean; error: unknown; onPlay: () => void; onImport?: () => void; onBackups?: (id: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const hasSave = !!save && !save.empty;
  const hasMetadata = hasSave && save.chapter > 0;
  const when = hasSave ? ago(t, save.lastPlayed, i18n.language) : null;
  const [info, setInfo] = useState(false);
  usePageKeys({ a: onPlay, back: () => { if (!info) return false; setInfo(false); return true; } });
  return (
    <>
      <div className={`hero${info ? " raised" : ""}`}>
        <div className="label">{when ? t("home.lastPlayed", { when }) : t("home.ie3Ready")}</div>
        <GameHeading game={game} regions={regions} onRegion={onRegion} info={info} onToggleInfo={() => setInfo((v) => !v)} />
        {info && <GameInfo game={game} onClose={() => setInfo(false)} />}
        <p>{hasMetadata ? withTeam(t, "home.summary", save.team, { player: save.player, chapter: save.chapter }) : t("home.ie3Subtitle", { game: gameName(t, game) })}</p>
        <Act label={t(running ? "home.playing" : hasSave ? "home.continue" : "saves.play")} busy={running} onClick={onPlay} />
        {error != null && <div className="play-error">{t("home.error", { reason: errorText(error, t) })}</div>}
      </div>
      <div className="strip">
        <div className="hsave">
          <Art id={hasMetadata ? save.art : game.art} className="hthumb" />
          <div className="in">
            <div className="lab">{hasMetadata ? t("home.selected") : t("home.ie3SaveFolder")}</div>
            <b>{hasMetadata ? saveName(t, save) : hasSave ? t("home.ie3HasSave", { game: gameName(t, game) }) : t("home.ie3NoSave")}</b>
            <small>
              {hasSave && isOtherVersion(save, game.id) && <Tag tone="region" title={t("saves.originTitle", { code: save.code })}>{saveOrigin(t, save.code, game.id)}</Tag>}
              {hasMetadata
                ? [save.location, withTeam(t, "home.cardInfo", save.team, { members: save.members, time: playTime(t, save.playMinutes), when: when! })].filter(Boolean).join(" · ")
                : when ? t("home.lastPlayed", { when }) : t("home.ie3SaveHint")}
            </small>
            {hasMetadata && <Chapters done={save.chapter} />}
          </div>
          {hasMetadata && <div className="lv">{t("home.level")}<em>{save.level}</em></div>}
        </div>
        <div className="side2">
          {onImport && <Sk icon="import" onClick={onImport}>{t("home.import")}</Sk>}
          {hasSave && onBackups && <Sk icon="clock" onClick={() => onBackups(save.id)}>{t("backups.title")}</Sk>}
          <Sk icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
        </div>
      </div>
    </>
  );
}

/** Home: the large illustration, Continue, and only the chosen save. */
export function Home({ game, regions = [], onRegion, save, count, running, error, menuOpen, onChange, onPlay, onNew, onImport }: {
  /** The version played: its name and region above the logo. */
  game: Game;
  /** The regions of its game whose cartridge was given: with several, a small switch beside the badge. */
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
        <div className="label">{t("home.lastPlayed", { when: when })}</div>
        <GameHeading game={game} regions={regions} onRegion={onRegion} info={info} onToggleInfo={() => setInfo((v) => !v)} />
        {info && <GameInfo game={game} onClose={() => setInfo(false)} />}
        <p>{withTeam(t, "home.summary", save.team, { player: save.player, chapter: save.chapter })}</p>
        <Act label={t(running ? "home.playing" : "home.continue")} busy={running} onClick={onPlay} />
        {error != null && <div className="play-error">{t("home.error", { reason: errorText(error, t) })}</div>}
      </div>
      <div className="strip">
        <div className="hsave">
          <Art id={save.art} className="hthumb" />
          <div className="in">
            <div className="lab">{t("home.selected")}</div>
            <b>{saveName(t, save)}</b>
            <small>{withTeam(t, "home.cardInfo", save.team, { members: save.members, time: playTime(t, save.playMinutes), when: when })}</small>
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
