import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bar, Region, Sk } from "../components/ui";
import { Icon, LineIcon } from "../icons/Icon";
import type { Achievement, Game, Save } from "../data/types";
import { gameName } from "../data/source";
import { cartridgeLanguages, saveName } from "../lib/format";
import { usePageKeys } from "../lib/nav";

type Filter = "all" | "unlocked" | "inProgress" | "locked";
const state = (a: Achievement) => (a.progress >= 1 ? "unlocked" : a.progress > 0 ? "progress" : "locked");

/** An achievement's name and description from its identifier (chapter_03 → "Chapter 3"). */
function useLabel() {
  const { t } = useTranslation();
  return (id: string) => {
    const m = id.match(/^(chapter|level|members|play)_(\d+)h?$/);
    const key = m ? m[1] : id;
    const n = m ? Number(m[2]) : undefined;
    return { name: t(`achievements.list.${key}.name`, { n }), desc: t(`achievements.list.${key}.desc`, { n }) };
  };
}

/** `onSave` opens the list of saves (the achievements are those of the chosen save). */
export function Achievements({ game, list, save, menuOpen, onSave }: { game?: Game; list: Achievement[]; save: Save; menuOpen: boolean; onSave: () => void }) {
  const { t } = useTranslation();
  const label = useLabel();
  const [filter, setFilter] = useState<Filter>("all");
  const got = list.filter((a) => a.progress >= 1).length;
  const filters: Filter[] = ["all", "unlocked", "inProgress", "locked"];
  const grid = useRef<HTMLDivElement>(null);
  const scroll = (d: number) => grid.current?.scrollBy({ top: d * 72, behavior: "smooth" });
  usePageKeys({ x: () => setFilter(filters[(filters.indexOf(filter) + 1) % filters.length]), up: () => scroll(-1), down: () => scroll(1) });
  const shown = list.filter((a) => filter === "all" || (filter === "unlocked" && a.progress >= 1)
    || (filter === "inProgress" && a.progress > 0 && a.progress < 1) || (filter === "locked" && a.progress === 0));
  return (
    <>
      <div className="ttl"><h1>{t("achievements.title")}</h1><span>{game && <>{gameName(t, game)} <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} /> · </>}{t("achievements.save", { name: saveName(t, save) })}</span></div>
      <div className="tools"><Sk size="sm" icon="save" on={menuOpen} onClick={onSave}>{saveName(t, save)} <LineIcon name="down" /></Sk></div>
      <div className="vp summary">
        <div className="big">{got}<small>/ {list.length}</small></div>
        <div className="pb"><div className="row2">{t("achievements.progress")}<b>{Math.round((100 * got) / list.length)} %</b></div><Bar value={got / list.length} /></div>
        <div className="filters">
          {filters.map((f) => <Sk key={f} size="sm" on={filter === f} onClick={() => setFilter(f)}>{t(`achievements.${f}`)}</Sk>)}
        </div>
      </div>
      <div className="agrid" ref={grid}>
        {shown.map((a) => {
          const { name, desc } = label(a.id);
          const st = state(a);
          return (
            <div key={a.id} className={`ach ${st}`}>
              <div className="emblem"><Icon name={a.icon} /></div>
              <div className="tx"><b>{name}</b><small>{desc}</small></div>
              <div className="r">
                {st === "unlocked" && <i className="okb"><Icon name="check" /></i>}
                {st === "progress" && <><Bar value={a.progress} /><em>{Math.round(a.progress * 100)} %</em></>}
                {st === "locked" && <Icon name="lock" />}
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}
