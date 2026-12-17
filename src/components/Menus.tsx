// Drop-down menus: change save, language, game.
import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { Art, GameThumb } from "../lib/art";
import { ago, saveName } from "../lib/format";
import type { Game, Language, Save } from "../data/types";
import { gameName } from "../data/source";
import { FireIce } from "./FireIce";
import { RegionBadge } from "./Cartridges";
import { Region } from "./ui";
import { cartridgeLanguages } from "../lib/format";
import { family, families, ownedRegions, regionInUse, regionKey, regionsOf, sideOf, switchTo, versionIn, type AddFor } from "../lib/cartridges";

/** Under Home's "Change", or (`at`) under another button that opens it. */
export function SaveMenu({ saves, current, at, onPick, onManage, onImport }: { saves: Save[]; current: string; at?: CSSProperties; onPick: (id: string) => void; onManage: () => void; onImport: () => void }) {
  const { t, i18n } = useTranslation();
  return (
    <div className="menu" style={{ ...(at ?? { left: 620, bottom: 150 }), width: 400 }}>
      <div className="vt">{t("home.changeTitle")}<span>{t("home.count", { count: saves.length })}</span></div>
      {saves.map((s) => (
        <button key={s.id} className={`mi${s.id === current ? " on" : ""}`} onClick={() => onPick(s.id)}>
          <Art id={s.art} className="mthumb" />
          <div className="tx"><b>{saveName(t, s)}</b>
            <small>{t("home.menuInfo", { team: s.team, level: s.level, when: ago(t, s.lastPlayed, i18n.language) })}</small></div>
          {s.id === current && <Icon name="check" />}
        </button>
      ))}
      <div className="mfoot"><button onClick={onManage}><Icon name="save" /> {t("home.manage")}</button><button onClick={onImport}><Icon name="import" /> {t("home.import")}</button></div>
    </div>
  );
}

export function LangMenu({ langs, current, onPick }: { langs: Language[]; current: string; onPick: (c: string) => void }) {
  const { t } = useTranslation();
  return (
    <div className="menu" style={{ right: 96, top: 50, width: 330 }}>
      <div className="vt">{t("languages.title")}</div>
      {langs.map((l) => (
        <button key={l.code} className={`mi${l.code === current ? " on" : ""}`} onClick={() => onPick(l.code)}>
          <div className="tx"><b>{l.name}</b><small>{l.done >= 100 ? t("languages.complete") : t("languages.community", { pct: l.done })}</small></div>
          {l.code === current ? <Icon name="check" /> : l.done < 100 && <i className="pct"><i style={{ width: `${l.done}%` }} /></i>}
        </button>
      ))}
      <p className="note">{t("languages.note")}</p>
    </div>
  );
}

/** A version's state under its name: ready, to add, waiting for its kit, not supported. */
function status(t: (k: string) => string, g: Game) {
  return g.supported === false ? t("games.notSupported") : !g.ready ? t("games.toAdd") : g.playable === false ? t("games.waitsKit") : t("games.ready");
}

/** The games, one entry each: Inazuma Eleven, Inazuma Eleven 2 (Fire Storm and Blizzard side by
 *  side), then Inazuma Eleven 3 (Team Ogre Attacks!, Bomb Blast, Lightning Bolt). Each entry shows
 *  the region and language of the cartridge; a game given in several regions has a small switch of
 *  its regions instead. One button adds a cartridge (and a version without its cartridge, chosen,
 *  does the same). */
export function GameMenu({ games, current, onPick, onAdd }: { games: Game[]; current: string; onPick: (id: string) => void; onAdd: (asked: AddFor) => void }) {
  const { t } = useTranslation();
  return (
    <div className="menu gmenu" style={{ left: 150, top: 50, width: 540 }}>
      <div className="vt">{t("games.choose")}</div>
      {families(games).map((f) => {
        const regions = ownedRegions(games, f);
        const region = regionInUse(games, f);
        // The versions shown: the region in use's, else (nothing given yet) the first region taken.
        const allRegions = regionsOf(games, f);
        const shown = region ?? allRegions.find((r) => r.supported)?.key ?? regionKey(games.find((g) => family(g) === f)!);
        const shownRegion = allRegions.find((r) => r.key === shown);
        const pick = (g: Game) => (g.ready && g.supported !== false ? onPick(g.id) : onAdd({ family: f, side: sideOf(g), from: g.id }));
        const switchRegion = (r: string) => { const g = switchTo(games, f, r); if (g) onPick(g.id); };
        const fire = versionIn(games, f, shown, "fire"), ice = versionIn(games, f, shown, "ice");
        const editions = f === "ie3" ? games.filter((g) => family(g) === f && regionKey(g) === shown && g.supported !== false) : [];
        const one = versionIn(games, f, shown);
        return (
          <div key={f} className={`gm-card${region ? "" : " empty"}`}>
            <div className="gm-head">
              <span className="gm-name">{t(`games.family.${f}`, { defaultValue: f })}</span>
              {region ? <RegionBadge regions={regions} current={region} onPick={switchRegion} /> : (
                <>
                  {f === "ie3" && shownRegion && <Region code={shownRegion.region} title={t(`regions.${shownRegion.region}`, { defaultValue: shownRegion.region })} lang={cartridgeLanguages(shownRegion.languages)} />}
                  <span className="gm-none">{t("cartridges.none")}</span>
                </>
              )}
            </div>
            {f === "ie2" && fire && ice
              ? <FireIce pair={{ fire, ice }} current={current} status={(g) => status(t, g)} onPick={(id) => pick(games.find((g) => g.id === id)!)} />
              : f === "ie3" && editions.length > 0
                ? (
                  <div className="gm-editions">
                    {editions.map((ed) => (
                      <button key={ed.id} className={`mi${ed.id === current ? " on" : ""}${ed.ready ? "" : " dim"}`} onClick={() => pick(ed)}>
                        <GameThumb game={ed} className="mthumb" />
                        <div className="tx"><b>{gameName(t, ed)}</b><small>{status(t, ed)}</small></div>
                        {ed.id === current && <Icon name="check" />}
                      </button>
                    ))}
                  </div>
                )
                : one && (
                  <button className={`mi${one.id === current ? " on" : ""}${one.ready ? "" : " dim"}`} onClick={() => pick(one)}>
                    <GameThumb game={one} className="mthumb" />
                    <div className="tx"><b>{gameName(t, one)}</b><small>{status(t, one)}</small></div>
                    {one.id === current && <Icon name="check" />}
                  </button>
                )}
          </div>
        );
      })}
      {/* The one « Add a cartridge » of the menu (a version without its cartridge opens the same
          dialog, for that game): every way leads to the same preparation, on the home page. */}
      <div className="mfoot"><button className="gm-addone" onClick={() => onAdd({})}><Icon name="import" /> {t("cartridges.add")}</button></div>
      <p className="note">{t("games.later")}</p>
    </div>
  );
}
