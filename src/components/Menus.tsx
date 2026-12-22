// Drop-down menus: change save, language, game.
import { Fragment, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { Art, GameThumb } from "../lib/art";
import { ago, cartridgeLanguages, cartridgeLanguagesCompact, isOtherVersion, saveName, saveOrigin, withTeam } from "../lib/format";
import type { Game, Language, Save } from "../data/types";
import { FireIce } from "./FireIce";
import { RegionBadge } from "./Cartridges";
import { Region, Tag } from "./ui";
import {
  cartridgeSubtitle,
  cartridgeTitle,
  family,
  families,
  isComingSoon,
  isPreview,
  ownedRegions,
  regionInUse,
  regionKey,
  regionOfGame,
  regionsOf,
  sideOf,
  versionIn,
  type AddFor,
} from "../lib/cartridges";

/** Under Home's "Change", or (`at`) under another button that opens it. */
export function SaveMenu({ saves, current, game, at, onPick, onManage, onImport }: { saves: Save[]; current: string; game: string; at?: CSSProperties; onPick: (id: string) => void; onManage: () => void; onImport: () => void }) {
  const { t, i18n } = useTranslation();
  // The version's own saves first; those of another cartridge after, under « Other versions ».
  const others = saves.filter((s) => isOtherVersion(s, game));
  const list = [...saves.filter((s) => !isOtherVersion(s, game)), ...others];
  return (
    <div className="menu" role="region" aria-label={t("home.changeTitle")} style={{ ...(at ?? { left: 620, bottom: 150 }), width: 400 }}>
      <div className="vt">{t("home.changeTitle")}<span>{t("home.count", { count: saves.length })}</span></div>
      {list.map((s) => (
        <Fragment key={s.id}>
        {s === others[0] && <div className="vt vt-sub" title={t("saves.otherVersionsHint")}>{t("saves.otherVersions")}</div>}
        <button className={`mi${s.id === current ? " on mi-save" : ""}`} onClick={() => onPick(s.id)}>
          <Art id={s.art} className="mthumb" />
          <div className="tx"><b>{saveName(t, s)}</b>
            <small className="chips-line">{others.includes(s) && <Tag tone="region" title={t("saves.originTitle", { code: s.code })}>{saveOrigin(t, s.code, game)}</Tag>}
              <span className="tx-cut">{withTeam(t, "home.menuInfo", s.team, { level: s.level, when: ago(t, s.lastPlayed, i18n.language) })}</span></small></div>
          {s.id === current && <Icon name="check" />}
        </button>
        </Fragment>
      ))}
      <div className="mfoot"><button onClick={onManage}><Icon name="save" /> {t("home.manage")}</button><button onClick={onImport}><Icon name="import" /> {t("home.import")}</button></div>
    </div>
  );
}

/** Only the names; a community language has a small (i) that opens its credits (Settings › About). */
export function LangMenu({ langs, current, onPick, onCredits }: { langs: Language[]; current: string; onPick: (c: string) => void; onCredits?: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="menu langs" role="region" aria-label={t("languages.title")} style={{ right: 96, top: 50, width: 330 }}>
      <div className="vt">{t("languages.title")}</div>
      {langs.map((l) => (
        <div key={l.code} className="mi-row">
          <button className={`mi${l.code === current ? " on" : ""}`} onClick={() => onPick(l.code)}>
            <div className="tx"><b lang={l.code}>{l.name}</b></div>
            {l.code === current && <Icon name="check" />}
          </button>
          {l.community && onCredits && <button className="info-b" title={t("settings.credits.translations")}
            aria-label={`${l.name} : ${t("settings.credits.translations")}`} onClick={onCredits}><Icon name="info" /></button>}
        </div>
      ))}
      <p className="note">{t("languages.note")}</p>
    </div>
  );
}

/** A version's state under its name: ready, to add, waiting for its kit, not supported. */
function status(t: (k: string) => string, g: Game) {
  return g.supported === false ? t("games.notSupported") : !g.ready ? t("games.toAdd")
    : isComingSoon(g) ? t("games.comingSoonReady") : g.playable === false ? t("games.waitsKit") : t("games.ready");
}

/** The games, one entry each: Inazuma Eleven, Inazuma Eleven 2 (Firestorm and Blizzard side by
 *  side), then Inazuma Eleven 3 (Team Ogre Attacks!, Bomb Blast, Lightning Bolt). Each card keeps
 *  its own browsed region tab so switching region tabs lets the player inspect cartridges without
 *  hijacking the active game or flipping Fire ↔ Ice. */
export function GameMenu({ games, current, onPick, onAdd }: { games: Game[]; current: string; onPick: (id: string) => void; onAdd: (asked: AddFor) => void }) {
  const { t } = useTranslation();
  const [browsed, setBrowsed] = useState<Record<string, string>>({});

  const renderEntry = (g: Game, pick: (v: Game) => void) => {
    const title = cartridgeTitle(g, "short", t);
    const sub = cartridgeSubtitle(t, g);
    const regTip = [t(`regions.${g.region}`, { defaultValue: g.region }), cartridgeLanguages(g.languages)].filter(Boolean).join(" · ");
    return (
      <button key={g.id} className={`mi${g.id === current ? " on" : ""}${g.ready ? "" : " dim"}`} onClick={() => pick(g)}>
        <GameThumb game={g} className="mthumb" />
        <div className="tx">
          <div className="tx-title">
            <b>{title}</b>
            {isPreview(g) && <Tag tone="preview" title={t("games.previewHint")}>{t("games.preview")}</Tag>}
            {isComingSoon(g) && <Tag tone="soon" title={t("games.comingSoonHint")}>{t("games.comingSoon")}</Tag>}
          </div>
          {sub && <span className="sub-ed">{sub}</span>}
          <small className="tx-meta">
            <Region code={g.region} title={regTip} lang={cartridgeLanguagesCompact(g.languages)} />
            <span className="st" title={status(t, g)}>{status(t, g)}</span>
          </small>
        </div>
        {g.id === current && <Icon name="check" />}
      </button>
    );
  };

  return (
    <div className="menu gmenu" role="region" aria-label={t("games.choose")} style={{ left: 150, top: 50, width: 560 }}>
      <div className="vt">{t("games.choose")}</div>
      {families(games).map((f) => {
        const regions = ownedRegions(games, f);
        const region = regionInUse(games, f);
        const activeReg = current ? regionOfGame(games, f, current) : null;
        const allRegions = regionsOf(games, f);
        // Local browsed tab (defaults to active cartridge's region, else region in use, else first supported).
        const preferred = browsed[f] && regions.some((r) => r.key === browsed[f]) ? browsed[f] : null;
        const shown = preferred ?? activeReg ?? region ?? allRegions.find((r) => r.supported)?.key ?? regionKey(games.find((g) => family(g) === f)!);
        const shownRegion = allRegions.find((r) => r.key === shown);
        const pick = (g: Game) => (g.ready && g.supported !== false ? onPick(g.id) : onAdd({ family: f, side: sideOf(g), from: g.id }));
        const browseRegion = (r: string) => setBrowsed((prev) => ({ ...prev, [f]: r }));
        const fire = versionIn(games, f, shown, "fire"), ice = versionIn(games, f, shown, "ice");
        const editions = f === "ie3" ? games.filter((g) => family(g) === f && regionKey(g) === shown && g.supported !== false) : [];
        const one = versionIn(games, f, shown);
        return (
          <div key={f} className={`gm-card${region ? "" : " empty"}`}>
            <div className="gm-head">
              <span className="gm-name">{t(`games.family.${f}`, { defaultValue: f })}</span>
              {region ? (
                <RegionBadge regions={regions} current={shown} activeRegion={activeReg} browse showCounts onPick={browseRegion} />
              ) : (
                <>
                  {f === "ie3" && shownRegion && <Region code={shownRegion.region} title={t(`regions.${shownRegion.region}`, { defaultValue: shownRegion.region })} lang={cartridgeLanguages(shownRegion.languages)} />}
                  <span className="gm-none">{t("cartridges.none")}</span>
                </>
              )}
            </div>
            {f === "ie2" && fire && ice
              ? <FireIce pair={{ fire, ice }} current={current} status={(g) => status(t, g)} onPick={(id) => pick(games.find((g) => g.id === id)!)} />
              : f === "ie3" && editions.length > 0
                ? <div className="gm-editions">{editions.map((ed) => renderEntry(ed, pick))}</div>
                : one && renderEntry(one, pick)}
          </div>
        );
      })}
      {/* The one "Add a cartridge" of the menu (a version without its cartridge opens the same
          dialog, for that game): every way leads to the same preparation, on the home page. */}
      <div className="mfoot"><button className="gm-addone" onClick={() => onAdd({})}><Icon name="import" /> {t("cartridges.add")}</button></div>
      <p className="note">{t("games.later")}</p>
    </div>
  );
}
