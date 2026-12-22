import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Bar, Empty, Region, Sk } from "../components/ui";
import { Icon, LineIcon } from "../icons/Icon";
import type { Achievement, Game, Save } from "../data/types";
import { gameName } from "../data/source";
import { cartridgeLanguages, saveName } from "../lib/format";
import { usePageKeys } from "../lib/nav";
import "../styles/comfort.css";

type Filter = "all" | "unlocked" | "inProgress" | "locked";
const state = (a: Achievement) => (a.progress >= 1 ? "unlocked" : a.progress > 0 ? "progress" : "locked");

const DS_POINTS: Record<string, number> = {
  first_save: 5,
  chapter_02: 5, chapter_03: 5, chapter_04: 5, chapter_05: 5,
  chapter_06: 10, chapter_07: 10, chapter_08: 10, chapter_09: 10,
  chapter_10: 25, story_finished: 50,
  level_10: 5, level_25: 10, level_50: 10, level_75: 25, level_99: 50,
  members_16: 5, members_30: 10, members_50: 25, members_100: 50,
  play_10h: 5, play_50h: 25, play_100h: 50,
};

const IE3_POINTS: Record<string, number> = {
  first_launch: 10, kickoff_story: 15, first_save: 15, first_4v4_win: 15, first_11v11_win: 20,
  chapter_02: 15, chapter_03: 15, chapter_04: 15, chapter_05: 20,
  chapter_06: 20, chapter_07: 20, chapter_08: 20, chapter_09: 25, chapter_10: 25,
  story_finished: 25,
  widescreen_match: 15, second_window_pro: 15, speed_runner: 10, photographer: 10, benchmarker: 10,
};

/** Canonical achievement point weight matching the DS and 3DS Recomp Achievements catalogs. */
export function achievementPoints(id: string, game?: string): number {
  if (game === "ie3") return IE3_POINTS[id] ?? 10;
  if (game === "ie1" && id === "chapter_10") return 50;
  return DS_POINTS[id] ?? 5;
}

export interface AchievementSummary {
  unlocked: number;
  inProgress: number;
  locked: number;
  total: number;
  pct: number;
  earnedPoints: number;
  totalPoints: number;
  unlockedShare: number;
  activeShare: number;
}

/** Summarizes unlocked/in-progress/locked counts and earned vs total achievement points. */
export function summarizeAchievements(list: Achievement[], game?: string): AchievementSummary {
  let unlocked = 0, inProgress = 0, locked = 0, earnedPoints = 0, totalPoints = 0, progressSum = 0;
  for (const a of list) {
    const pts = achievementPoints(a.id, game);
    totalPoints += pts;
    const clamped = Math.min(1, Math.max(0, a.progress));
    progressSum += clamped;
    if (a.progress >= 1) { unlocked++; earnedPoints += pts; }
    else if (a.progress > 0) inProgress++;
    else locked++;
  }
  const total = list.length;
  return {
    unlocked,
    inProgress,
    locked,
    total,
    pct: total ? Math.round((100 * unlocked) / total) : 0,
    earnedPoints,
    totalPoints,
    unlockedShare: total ? unlocked / total : 0,
    activeShare: total ? Math.min(1, progressSum / total) : 0,
  };
}

/** An achievement's name and description from its identifier (chapter_03 → "Chapter 3"). */
function useLabel(game?: string) {
  const { t } = useTranslation();
  return (id: string) => {
    const m = id.match(/^(chapter|level|members|play)_(\d+)h?$/);
    if (game === "ie3") {
      if (m) {
        return { name: t(`achievements.list.${m[1]}.name`, { n: Number(m[2]) }), desc: t(`achievements.list.${m[1]}.desc`, { n: Number(m[2]) }) };
      }
      return { name: t(`achievements.ie3.${id}.name`), desc: t(`achievements.ie3.${id}.desc`) };
    }
    const key = m ? m[1] : id;
    const n = m ? Number(m[2]) : undefined;
    return { name: t(`achievements.list.${key}.name`, { n }), desc: t(`achievements.list.${key}.desc`, { n }) };
  };
}

const filters: Filter[] = ["all", "unlocked", "inProgress", "locked"];

/** `onSave` opens the list of saves (DS games have several saves; 3DS editions keep one folder). */
export function Achievements({ game, list, save, menuOpen, onSave }: { game?: Game; list: Achievement[]; save?: Save; menuOpen: boolean; onSave?: () => void }) {
  const { t } = useTranslation();
  const label = useLabel(game?.game);
  const [filter, setFilter] = useState<Filter>("all");
  const summary = useMemo(() => summarizeAchievements(list, game?.game), [list, game?.game]);
  const counts: Record<Filter, number> = {
    all: summary.total,
    unlocked: summary.unlocked,
    inProgress: summary.inProgress,
    locked: summary.locked,
  };
  const grid = useRef<HTMLDivElement>(null);
  const filtersRef = useRef<HTMLDivElement>(null);
  const scroll = (d: number) => grid.current?.scrollBy({ top: d * 84, behavior: "smooth" });
  useEffect(() => { if (grid.current) grid.current.scrollTop = 0; }, [filter, game?.id]);
  usePageKeys({ x: () => setFilter((cur) => filters[(filters.indexOf(cur) + 1) % filters.length]), up: () => scroll(-1), down: () => scroll(1) });
  const shown = useMemo(
    () => list.filter((a) => filter === "all" || (filter === "unlocked" && a.progress >= 1)
      || (filter === "inProgress" && a.progress > 0 && a.progress < 1) || (filter === "locked" && a.progress === 0)),
    [list, filter],
  );
  const onFiltersKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    e.stopPropagation();
    const cur = filters.indexOf(filter);
    const nextIdx = e.key === "Home" ? 0
      : e.key === "End" ? filters.length - 1
      : (cur + (e.key === "ArrowRight" ? 1 : -1) + filters.length) % filters.length;
    setFilter(filters[nextIdx]);
    filtersRef.current?.querySelectorAll<HTMLButtonElement>("button")[nextIdx]?.focus();
  };
  const onGridKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!grid.current) return;
    if (e.key === "PageDown") { e.preventDefault(); grid.current.scrollBy({ top: Math.max(160, grid.current.clientHeight * 0.8), behavior: "smooth" }); }
    else if (e.key === "PageUp") { e.preventDefault(); grid.current.scrollBy({ top: -Math.max(160, grid.current.clientHeight * 0.8), behavior: "smooth" }); }
    else if (e.key === "Home") { e.preventDefault(); grid.current.scrollTo({ top: 0, behavior: "smooth" }); }
    else if (e.key === "End") { e.preventDefault(); grid.current.scrollTo({ top: grid.current.scrollHeight, behavior: "smooth" }); }
  };
  return (
    <>
      <div className="ttl"><h1>{t("achievements.title")}</h1><span>{game && <>{gameName(t, game)} <Region code={game.region} title={t(`regions.${game.region}`, { defaultValue: game.region })} lang={cartridgeLanguages(game.languages)} />{save && onSave ? " · " : ""}</>}{save && onSave && t("achievements.save", { name: saveName(t, save) })}</span></div>
      {save && onSave && <div className="tools"><Sk size="sm" icon="save" on={menuOpen} onClick={onSave}>{saveName(t, save)} <LineIcon name="down" /></Sk></div>}
      <div className="vp summary ach-summary">
        <div className="ach-totals">
          <div className="big">{summary.unlocked}<small>/ {summary.total}</small></div>
          <div className="ach-pts"><Icon name="trophy" /><b>{summary.earnedPoints}</b><small>/ {summary.totalPoints} pts</small></div>
        </div>
        <div className="pb">
          <div className="row2">
            <span>{t("achievements.progress")}</span>
            <span className="ach-breakdown">
              <em className="ok"><Icon name="check" /> {summary.unlocked}</em>
              {summary.inProgress > 0 && <em className="prog"><Icon name="bolt" /> {summary.inProgress}</em>}
              <em className="lk"><Icon name="lock" /> {summary.locked}</em>
            </span>
            <b>{summary.pct} %</b>
          </div>
          <div className="bar ach-bar" role="progressbar" aria-label={t("achievements.progress")} aria-valuenow={summary.pct} aria-valuemin={0} aria-valuemax={100}>
            {summary.activeShare > summary.unlockedShare && (
              <span className="ach-bar-partial" style={{ width: `${Math.round(summary.activeShare * 100)}%` }} />
            )}
            <i style={{ width: `${Math.round(summary.unlockedShare * 100)}%` }} />
          </div>
        </div>
        <div ref={filtersRef} className="filters" role="tablist" aria-label={t("hints.filter")} onKeyDown={onFiltersKeyDown}>
          {filters.map((f) => (
            <Sk key={f} role="tab" size="sm" on={filter === f} onClick={() => setFilter(f)}>
              {t(`achievements.${f}`)} <em>{counts[f]}</em>
            </Sk>
          ))}
        </div>
      </div>
      <div className={`agrid${shown.length === 0 ? " is-empty" : ""}`} ref={grid} tabIndex={0} aria-label={t("achievements.title")} onKeyDown={onGridKeyDown}>
        {shown.length === 0 ? (
          <Empty icon="trophy" title={t(`achievements.${filter}`)} text={t("editor.none")}
            action={filter !== "all" ? <Sk size="sm" onClick={() => setFilter("all")}>{t("achievements.all")}</Sk> : undefined} />
        ) : shown.map((a) => {
          const { name, desc } = label(a.id);
          const st = state(a);
          const pts = achievementPoints(a.id, game?.game);
          return (
            <div key={a.id} className={`ach ${st}`}>
              <div className="emblem"><Icon name={a.icon} /></div>
              <div className="tx"><b>{name}</b><small>{desc}</small></div>
              <div className="r">
                <span className="ach-pt">{pts} pts</span>
                {st === "unlocked" && <i className="okb"><Icon name="check" /></i>}
                {st === "progress" && <div className="ach-prog-col"><Bar value={a.progress} /><em>{Math.round(a.progress * 100)} %</em></div>}
                {st === "locked" && <Icon name="lock" />}
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}
