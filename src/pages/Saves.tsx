import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Act, Chapters, Empty, Sk } from "../components/ui";
import { Icon } from "../icons/Icon";
import { Art } from "../lib/art";
import { ago, cartridgeLanguages, playTime, saveName, saveNameParts, saveOrigin } from "../lib/format";
import { rulesFor, unlockedCount } from "../data/achievements";
import type { Game, Save } from "../data/types";
import { usePageKeys } from "../lib/nav";
import { gameName, openFolder } from "../data/source";
import { Region } from "../components/ui";
import { SaveEditButton } from "../components/SaveEditor";
import { AccountCloud } from "../components/AccountCloud";
import { cartridgeSubtitle, isPreview } from "../lib/cartridges";

type Sort = "recent" | "chapter" | "level";
const sorters: Record<Sort, (a: Save, b: Save) => number> = {
  recent: (a, b) => b.lastPlayed.localeCompare(a.lastPlayed),
  chapter: (a, b) => b.chapter - a.chapter,
  level: (a, b) => b.level - a.level,
};

export interface SaveActions { onImport: () => void; onDuplicate: (id: string) => void; onRename: (id: string) => void; onBackups: (id: string) => void; onExport: (id: string) => void; onDelete: (id: string) => void }

export function Saves({ game, saves, current, running, onPick, onPlay, onNew, actions, deleted, states, onFiles }: {
  game: Game; saves: Save[]; current: string; running: boolean; onPick: (id: string) => void; onPlay: () => void; onNew: () => void; actions: SaveActions;
  /** How many deleted saves and quick saves there are; `onFiles` opens their list. */
  deleted: number; states: number; onFiles: (which: "deleted" | "states") => void;
}) {
  const { t, i18n } = useTranslation();
  const [sort, setSort] = useState<Sort>("recent");
  const s = saves.find((x) => x.id === current) ?? saves[0];
  const when = (x: Save) => ago(t, x.lastPlayed, i18n.language);
  const name = (x: Save) => saveName(t, x);
  const origin = (x: Save) => saveOrigin(t, x.code, game.id);
  const sub = cartridgeSubtitle(t, game);
  const sorted = [...saves].sort(sorters[sort]);
  const step = (d: number) => { const i = sorted.findIndex((x) => x.id === s.id); onPick(sorted[Math.min(sorted.length - 1, Math.max(0, i + d))].id); };
  usePageKeys({ a: onPlay, x: () => actions.onDuplicate(s.id), up: () => step(-1), down: () => step(1) });
  const tag = (x: Save) => (
    <>
      {origin(x) && <span className="origin" title={t("saves.originTitle", { code: x.code })}>{origin(x)}</span>}
      {x.marks?.modified && <span className="origin mark" title={t("saves.markModifiedTitle")}>{t("saves.markModified")}</span>}
      {x.marks?.imported && <span className="origin mark" title={t("saves.markImportedTitle")}>{t("saves.markImported")}</span>}
    </>
  );
  return (
    <>
      <div className="ttl">
        <h1>{t("saves.title")}</h1>
        <span className="ttl-game">
          {t("saves.count", { count: saves.length, game: gameName(t, game) })}
          {sub && <span className="sub-ed-inline">({sub})</span>}
          <Region code={game.region} title={[t(`regions.${game.region}`, { defaultValue: game.region }), cartridgeLanguages(game.languages)].filter(Boolean).join(" · ")} lang={cartridgeLanguages(game.languages)} />
          {isPreview(game) && <span className="preview-tag" title={t("games.previewHint")}>{t("games.preview")}</span>}
        </span>
      </div>
      <div className="tools">
        {(["recent", "chapter", "level"] as Sort[]).map((k) => (
          <Sk key={k} size="sm" icon={k === "recent" ? "clock" : undefined} on={sort === k} onClick={() => setSort(k)}>{t(`saves.${k}`)}</Sk>
        ))}
        <Sk size="sm" icon="import" onClick={actions.onImport}>{t("saves.import")}</Sk>
        <Sk size="sm" icon="ball" disabled={running} onClick={onNew}>{t("home.newFile")}</Sk>
      </div>
      <div className="page split">
        <div className="list">
          {sorted.map((x) => (
            <button key={x.id} className={`row save-row${x.id === s.id ? " picked" : ""}`} onClick={() => onPick(x.id)} onDoubleClick={onPlay}>
              <Art id={x.art} className="thumb-row" />
              <div><b className="nm2" title={name(x)}><span>{saveNameParts(t, x)[0]}</span>{saveNameParts(t, x)[1] && <em>{saveNameParts(t, x)[1]}</em>}</b><div className="sub">{tag(x)}{x.team} · {playTime(t, x.playMinutes)} · {when(x)}</div></div>
              <Chapters done={x.chapter} />
              <div className="n"><small>{t("home.level")}</small>{x.level}</div>
            </button>
          ))}
          <button className="drop" onClick={actions.onImport}><Icon name="import" /> {t("saves.importSav")}</button>
          <div className="list-tools">
            <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
            <Sk size="sm" icon="bolt" onClick={() => onFiles("states")}>{t("saves.states.button", { count: states })}</Sk>
            {deleted > 0 && <Sk size="sm" icon="refresh" onClick={() => onFiles("deleted")}>{t("saves.deletedButton", { count: deleted })}</Sk>}
          </div>
          <AccountCloud game={game} saves={saves} selected={s} running={running} />
        </div>
        <div className="vp detail">
          <Art id={s.art} className="img">
            <div className="nm"><span>{t("saves.selected")}</span><b>{name(s)}</b>{tag(s)}</div>
          </Art>
          <div className="stats">
            <div><small>{t("saves.level")}</small><b>{s.level}</b></div>
            <div><small>{t("saves.members")}</small><b>{s.members}</b></div>
            <div><small>{t("saves.time")}</small><b>{playTime(t, s.playMinutes)}</b></div>
            <div><small>{t("saves.achievements")}</small><b>{unlockedCount(s, game.game)}/{rulesFor(game.game).length}</b></div>
          </div>
          <div className="row2">{t("saves.team", { team: s.team, when: when(s) })}<b>{t("saves.chapterOf", { chapter: s.chapter })}</b></div>
          <Chapters done={s.chapter} />
          <div className="actions">
            <Act compact label={t(running ? "home.playing" : "saves.play")} busy={running} onClick={onPlay} />
            <Sk size="lg" icon="copy" onClick={() => actions.onDuplicate(s.id)}>{t("saves.duplicate")}</Sk>
            <Sk size="lg" icon="pen" className="icon-only" title={t("saves.rename")} onClick={() => actions.onRename(s.id)} />
            <SaveEditButton save={s} running={running} unchecked={game.editor === false} />
            <Sk size="lg" icon="clock" className="icon-only" title={t("backups.title")} onClick={() => actions.onBackups(s.id)} />
            <Sk size="lg" icon="folder" className="icon-only" title={t("saves.export")} onClick={() => actions.onExport(s.id)} />
            <Sk size="lg" red icon="trash" className="icon-only" title={t("saves.delete")} onClick={() => actions.onDelete(s.id)} />
          </div>
        </div>
      </div>
    </>
  );
}

/** Saves tab for Nintendo 3DS games: manages the per-edition save folder and safety backups. */
export function Saves3ds({ game, save, running, onPlay, onBackups }: {
  game: Game; save?: Save; running: boolean; onPlay: () => void; onBackups: (id: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const when = save ? ago(t, save.lastPlayed, i18n.language) : null;
  const sub = cartridgeSubtitle(t, game);
  usePageKeys({ a: onPlay });
  return (
    <>
      <div className="ttl">
        <h1>{t("saves.title")}</h1>
        <span className="ttl-game">
          {gameName(t, game)}
          {sub && <span className="sub-ed-inline">({sub})</span>}
          <Region code={game.region} title={[t(`regions.${game.region}`, { defaultValue: game.region }), cartridgeLanguages(game.languages)].filter(Boolean).join(" · ")} lang={cartridgeLanguages(game.languages)} />
        </span>
      </div>
      <div className="tools">
        <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
        {save && <Sk size="sm" icon="clock" onClick={() => onBackups(save.id)}>{t("backups.title")}</Sk>}
      </div>
      <div className="page">
        <Empty icon="save" title={save ? t("home.ie3HasSave", { game: gameName(t, game) }) : t("empty.savesTitle")}
          text={when ? `${t("home.lastPlayed", { when })} · ${t("saves.ie3FolderNote", { folder: `saves/${game.stem ?? "ie3"}/` })}` : t("empty.saves3ds")}
          action={<div className="empty-actions">
            <Act compact label={t(running ? "home.playing" : save ? "saves.play" : "home.newGame")} busy={running} onClick={onPlay} />
            {save && <Sk size="sm" icon="clock" onClick={() => onBackups(save.id)}>{t("backups.title")}</Sk>}
            <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
          </div>} />
      </div>
    </>
  );
}
