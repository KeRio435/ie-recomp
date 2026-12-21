// The cartridges of each game: the compact region switch (edition-safe on Home, browse tabs in the
// game menu), the per-edition list of compatible cartridges, and the dialog that adds one. The
// launcher recognises the file chosen (SHA-1 and game code, Rust cartridge.rs) and files it under
// its own version, whatever entry it was added from.
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { Region, Sk, Tag } from "./ui";
import { cartridgeLanguages } from "../lib/format";
import { useModalClose } from "../lib/nav";
import {
  cartridgeSubtitle,
  cartridgeTitle,
  editionOf,
  families,
  hasEditionInRegion,
  isComingSoon,
  isPreview,
  regionStatus,
  regionsOf,
  sideOf,
  type AddFor,
  type Edition,
  type RegionOf,
} from "../lib/cartridges";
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
export const regionTitle = (t: (k: string, o?: Record<string, unknown>) => string, r: Pick<RegionOf, "region" | "languages">) =>
  [t(`regions.${r.region}`, { defaultValue: r.region }), cartridgeLanguages(r.languages)].filter(Boolean).join(" · ");

/** The regions given of one game, as small badges side by side.
 *  - With `edition` (Home page): strictly preserves that edition (Fire/Ice or 3DS edition); regions
 *    that only hold another half/edition stay visibly disabled with an explanatory tooltip so
 *    clicking a region badge can NEVER silently flip Fire ↔ Ice.
 *  - With `browse` (GameMenu): browses that card's region tabs in place without switching the active
 *    game, marking the tab holding `activeRegion` with a dot. */
export function RegionSwitch({
  regions,
  current,
  onPick,
  edition,
  activeRegion,
  browse = false,
  showCounts = false,
}: {
  regions: RegionOf[];
  current: string | null;
  onPick: (region: string) => void;
  edition?: Edition | null;
  activeRegion?: string | null;
  browse?: boolean;
  showCounts?: boolean;
}) {
  const { t } = useTranslation();
  const activeKey = regions.find((x) => x.key === current)?.key ?? regions.find((x) => x.region === current)?.key ?? null;
  return (
    <span className={`rsw${browse ? " browse" : ""}`} role={browse ? "tablist" : "radiogroup"} aria-label={t(browse ? "cartridges.browse" : "cartridges.switch")}>
      {regions.map((r) => {
        const isCurrent = r.key === activeKey;
        const available = browse || !edition || hasEditionInRegion(r, edition);
        const st = regionStatus(r);
        const hasActive = browse && activeRegion === r.key;
        const hasPreview = r.versions.some((v) => isPreview(v));
        const target = edition ? r.versions.find((v) => editionOf(v) === edition) : r.versions[0];
        const fullRegion = regionTitle(t, r);
        const tip = !available
          ? t("cartridges.editionMissing", { edition: target ? cartridgeTitle(target, "short", t) : "", region: fullRegion })
          : !browse && !isCurrent && target
            ? t("cartridges.switchTo", { game: cartridgeTitle(target, "short", t), region: fullRegion })
            : hasPreview
              ? `${fullRegion} · ${t("games.preview")}`
              : fullRegion;
        return (
          <button
            key={r.key}
            type="button"
            role={browse ? "tab" : "radio"}
            aria-selected={browse ? isCurrent : undefined}
            aria-checked={browse ? undefined : isCurrent}
            aria-disabled={!available || undefined}
            disabled={!available}
            className={[isCurrent && "on", !available && "unavail", hasActive && "has-active", hasPreview && "has-preview"].filter(Boolean).join(" ")}
            title={tip}
            onClick={(e) => {
              e.stopPropagation();
              if (available && !isCurrent) onPick(r.key);
            }}
          >
            {hasActive && <i className="rsw-dot" aria-hidden />}
            <span>{regionShort(r)}</span>
            {showCounts && st.totalCount > 1 && <span className="rsw-cnt">{st.ownedCount}/{st.totalCount}</span>}
          </button>
        );
      })}
    </span>
  );
}

/** The region in use of a game, with the language of its cartridge; the switch when several were given. */
export function RegionBadge({
  regions,
  current,
  onPick,
  activeRegion,
  browse = false,
  showCounts = false,
}: {
  regions: RegionOf[];
  current: string | null;
  onPick?: (region: string) => void;
  activeRegion?: string | null;
  browse?: boolean;
  showCounts?: boolean;
}) {
  const { t } = useTranslation();
  const r = regions.find((x) => x.key === current) ?? regions.find((x) => x.region === current);
  if (!r) return null;
  if (regions.length > 1 && onPick) {
    return <RegionSwitch regions={regions} current={r.key} onPick={onPick} activeRegion={activeRegion} browse={browse} showCounts={showCounts} />;
  }
  return <Region code={r.region} title={regionTitle(t, r)} lang={cartridgeLanguages(r.languages)} />;
}

/** The cartridges the launcher takes, game by game and edition by edition: each region displays its
 *  exact region · language badge, its added count (e.g. 1/2, 2/2, 2/3) and an individual status pill
 *  for every edition so a partial region never shows a blanket "Added". */
export function Compatible({ games, only }: { games: Game[]; only?: string }) {
  const { t } = useTranslation();
  const list = families(games).filter((f) => !only || f === only);
  return (
    <div className="compat">
      {list.map((f) => {
        const regs = regionsOf(games, f);
        const supportedTotal = regs.reduce((n, r) => n + r.versions.filter((v) => v.supported !== false).length, 0);
        const ownedTotal = regs.reduce((n, r) => n + r.versions.filter((v) => v.ready && v.supported !== false).length, 0);
        const totalClass = supportedTotal > 0 && ownedTotal === supportedTotal ? "full" : ownedTotal > 0 ? "part" : "none";
        return (
          <div key={f} className="compat-game">
            <div className="compat-head">
              <b>{t(`games.family.${f}`, { defaultValue: f })}</b>
              <Tag tone={totalClass === "full" ? "ok" : totalClass === "part" ? "neutral" : "muted"}>{t("cartridges.addedProgress", { have: ownedTotal, total: supportedTotal })}</Tag>
            </div>
            <ul>
              {regs.map((r) => {
                const st = regionStatus(r);
                const fullRegion = regionTitle(t, r);
                const single = r.versions.length === 1;
                const renderPill = (v: Game) => {
                  const added = v.ready && v.supported !== false;
                  const sub = cartridgeSubtitle(t, v);
                  const prev = isPreview(v);
                  const pillTip = [
                    cartridgeTitle(v, "full", t),
                    sub,
                    fullRegion,
                    prev ? t("games.preview") : "",
                    v.supported === false ? t("games.notSupported") : added ? t("cartridges.given") : t("cartridges.notGiven"),
                  ].filter(Boolean).join(" · ");
                  return (
                    <span key={v.id} className={`compat-ed ${v.supported === false ? "off" : added ? "got" : "todo"}`} title={pillTip}>
                      {added ? <Icon name="check" /> : <span className="ed-plus" aria-hidden>+</span>}
                      <span className="ed-tx">
                        <span className="ed-top">
                          <span className="ed-main">{cartridgeTitle(v, "short", t)}</span>
                          {prev && <Tag tone="preview" title={t("games.previewHint")}>{t("games.preview")}</Tag>}
                          {isComingSoon(v) && <Tag tone="soon" title={t("games.comingSoonHint")}>{t("games.comingSoon")}</Tag>}
                        </span>
                        {sub && <span className="ed-sub">{sub}</span>}
                      </span>
                    </span>
                  );
                };
                return (
                  <li key={r.key} className={`compat-row ${st.state}${single ? " single" : ""}${r.supported ? "" : " off"}`}>
                    <div className="compat-rhead">
                      <span className="where">{t(`regions.${r.region}`, { defaultValue: r.region })}</span>
                      <Region code={r.region} title={fullRegion} lang={cartridgeLanguages(r.languages)} />
                      {single ? (
                        <div className="compat-eds inline">
                          {st.state === "unsupported" ? <em>{t("games.notSupported")}</em> : renderPill(r.versions[0])}
                        </div>
                      ) : st.state === "unsupported" ? (
                        <em>{t("games.notSupported")}</em>
                      ) : (
                        <Tag className="compat-ratio" tone={st.state === "full" ? "ok" : st.state === "partial" ? "warn" : "muted"} title={t("cartridges.addedProgress", { have: st.ownedCount, total: st.totalCount })}>
                          {st.ownedCount}/{st.totalCount}
                        </Tag>
                      )}
                    </div>
                    {!single && (
                      <div className="compat-eds">
                        {r.versions.map(renderPill)}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
          </div>
        );
      })}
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
