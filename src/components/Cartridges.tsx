// The cartridges of each game: the compact region switch of a game whose cartridge the player gave
// in several regions, the list of the cartridges the launcher takes (regions and languages), and
// the dialog that adds one. The launcher recognises the file chosen (SHA-1 and game code, Rust
// cartridge.rs) and files it under its own version, whatever entry it was added from.
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { Region, Sk } from "./ui";
import { cartridgeLanguages } from "../lib/format";
import { useModalClose } from "../lib/nav";
import { families, regionsOf, sideOf, type AddFor, type RegionOf } from "../lib/cartridges";
import { gameName } from "../data/source";
import type { Game } from "../data/types";

/** A region's short badge: its code, and its language(s) when it says something else
 *  (FR, EU·EN, ES, IT, JP·JA, EU·EN/FR/DE, EU·EN/ES/IT). */
export const regionShort = (r: Pick<RegionOf, "region" | "languages">) => {
  if (r.languages.length > 1) return `${r.region}·${r.languages.map((l) => l.toUpperCase()).join("/")}`;
  const lang = r.languages.length === 1 ? r.languages[0].toUpperCase() : "";
  return lang && !r.region.startsWith(lang) ? `${r.region}·${lang}` : r.region;
};

/** A region's full name and language, for a tooltip: "Europe · English". */
const regionTitle = (t: (k: string, o?: Record<string, unknown>) => string, r: Pick<RegionOf, "region" | "languages">) =>
  [t(`regions.${r.region}`, { defaultValue: r.region }), cartridgeLanguages(r.languages)].filter(Boolean).join(" · ");

/** The regions given of one game, as small badges side by side: the one played is lit, another one
 *  plays that region's cartridge. */
export function RegionSwitch({ regions, current, onPick }: { regions: RegionOf[]; current: string | null; onPick: (region: string) => void }) {
  const { t } = useTranslation();
  const activeKey = regions.find((x) => x.key === current)?.key ?? regions.find((x) => x.region === current)?.key ?? null;
  return (
    <span className="rsw" role="radiogroup" aria-label={t("cartridges.switch")}>
      {regions.map((r) => (
        <button key={r.key} role="radio" aria-checked={r.key === activeKey} className={r.key === activeKey ? "on" : ""}
          title={regionTitle(t, r)} onClick={(e) => { e.stopPropagation(); if (r.key !== activeKey) onPick(r.key); }}>{regionShort(r)}</button>
      ))}
    </span>
  );
}

/** The region in use of a game, with the language of its cartridge; the switch when several were given. */
export function RegionBadge({ regions, current, onPick }: { regions: RegionOf[]; current: string | null; onPick?: (region: string) => void }) {
  const { t } = useTranslation();
  const r = regions.find((x) => x.key === current) ?? regions.find((x) => x.region === current);
  if (!r) return null;
  if (regions.length > 1 && onPick) return <RegionSwitch regions={regions} current={r.key} onPick={onPick} />;
  return <Region code={r.region} title={t(`regions.${r.region}`, { defaultValue: r.region })} lang={cartridgeLanguages(r.languages)} />;
}

/** The names of a game's versions in a region: "Tempête de Feu, Tempête de Glace". */
const versionNames = (t: (k: string, o?: Record<string, unknown>) => string, r: RegionOf) =>
  r.versions.length > 1 ? r.versions.map((g) => gameName(t, g)).join(", ") : "";

/** The cartridges the launcher takes, game by game: each region with its language; the ones given
 *  are ticked, the ones not supported yet greyed. */
export function Compatible({ games, only }: { games: Game[]; only?: string }) {
  const { t } = useTranslation();
  const list = families(games).filter((f) => !only || f === only);
  return (
    <div className="compat">
      {list.map((f) => (
        <div key={f} className="compat-game">
          <b>{t(`games.family.${f}`, { defaultValue: f })}</b>
          <ul>
            {regionsOf(games, f).map((r) => (
              <li key={r.key} className={r.supported ? "" : "off"}>
                <span className="where">{t(`regions.${r.region}`, { defaultValue: r.region })}</span>
                <Region code={r.region} lang={cartridgeLanguages(r.languages)} />
                {versionNames(t, r) && <small>{versionNames(t, r)}</small>}
                {!r.supported ? <em>{t("games.notSupported")}</em> : r.owned && <span className="got"><Icon name="check" /> {t("cartridges.given")}</span>}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

/** Adds a cartridge: which ones are taken, then the file. The launcher recognises it and files it
 *  under its own version (a Firestorm cartridge chosen from Blizzard's half stays Firestorm). */
export function AddCartridge({ games, asked, onChoose, onClose }: { games: Game[]; asked: AddFor; onChoose: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  useModalClose(onClose);
  const f = asked.family;
  const half = asked.from ? games.find((g) => g.id === asked.from && sideOf(g)) : undefined;
  return (
    <div className="vp modal confirm addcart" role="dialog" aria-modal="true" aria-label={t("cartridges.title")}>
      <div className="hd"><h2>{f ? t("cartridges.titleFor", { game: t(`games.family.${f}`, { defaultValue: f }) }) : t("cartridges.title")}</h2></div>
      <div className="bd">
        <p>{t(half ? "cartridges.introHalf" : "cartridges.intro", { half: half ? gameName(t, half) : "" })}</p>
        <h3>{t("cartridges.compatible")}</h3>
        <Compatible games={games} only={f} />
        <p className="hint">{t("cartridges.detect")}</p>
      </div>
      <div className="ft">
        <Sk size="lg" on icon="folder" onClick={onChoose}>{t("cartridges.choose")}</Sk>
        <Sk size="lg" onClick={onClose}>{t("app.cancel")}</Sk>
      </div>
    </div>
  );
}
