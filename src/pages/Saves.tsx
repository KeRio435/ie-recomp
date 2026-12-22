import { Fragment, useState } from "react";
import { useTranslation } from "react-i18next";
import { Act, Chapters, Empty, Sk, Tag } from "../components/ui";
import { Icon } from "../icons/Icon";
import { Art } from "../lib/art";
import { ago, cartridgeLanguages, isOtherVersion, playTime, saveName, saveNameParts, saveOrigin } from "../lib/format";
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
  // The version's own saves first; those made by another cartridge after, under « Other versions ».
  const all = [...saves].sort(sorters[sort]);
  const others = all.filter((x) => isOtherVersion(x, game.id));
  const sorted = [...all.filter((x) => !isOtherVersion(x, game.id)), ...others];
  const step = (d: number) => { const i = sorted.findIndex((x) => x.id === s.id); onPick(sorted[Math.min(sorted.length - 1, Math.max(0, i + d))].id); };
  usePageKeys({ a: onPlay, x: () => actions.onDuplicate(s.id), up: () => step(-1), down: () => step(1) });
  const tag = (x: Save) => (
    <>
      {origin(x) && <Tag tone="region" title={t("saves.originTitle", { code: x.code })}>{origin(x)}</Tag>}
      {x.marks?.modified && <Tag tone="warn" title={t("saves.markModifiedTitle")}>{t("saves.markModified")}</Tag>}
      {x.marks?.imported && <Tag tone="warn" title={t("saves.markImportedTitle")}>{t("saves.markImported")}</Tag>}
      {x.randomizer && <Tag tone="info" title={t("saves.randomizerTitle")}>🎲 {t("saves.randomizer", { seed: x.randomizer })}</Tag>}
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
          {isPreview(game) && <Tag tone="preview" title={t("games.previewHint")}>{t("games.preview")}</Tag>}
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
            <Fragment key={x.id}>
            {x === others[0] && <div className="list-sep" title={t("saves.otherVersionsHint")}>{t("saves.otherVersions")}</div>}
            <button className={`row save-row${x.id === s.id ? " picked" : ""}`} onClick={() => onPick(x.id)} onDoubleClick={onPlay}>
              <Art id={x.art} className="thumb-row" />
              <div><b className="nm2" title={name(x)}><span>{saveNameParts(t, x)[0]}</span>{saveNameParts(t, x)[1] && <em>{saveNameParts(t, x)[1]}</em>}</b><div className="sub chips-line">{tag(x)}<span className="tx-cut">{x.team} · {playTime(t, x.playMinutes)} · {when(x)}</span></div></div>
              <Chapters done={x.chapter} />
              <div className="n"><small>{t("home.level")}</small>{x.level}</div>
            </button>
            </Fragment>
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

/** Saves tab for Nintendo 3DS games: the edition's one game save (IE3 keeps a single save per
 *  cartridge), its import, export and safety copies, and the quick saves (savestates) as on DS. */
export function Saves3ds({ game, save, running, onPlay, onImport, onBackups, onExport, states, onStates, onDelete, deleted, onDeleted }: {
  game: Game; save?: Save; running: boolean; onPlay: () => void; onImport: () => void; onBackups: (id: string) => void;
  /** Copies the game save where the player chooses (`ina3?_save.dat`). */
  onExport: (id: string) => void;
  /** How many quick saves the edition has; `onStates` opens their list. */
  states: number; onStates: () => void;
  /** Sets the save aside (`save-backups/`); `deleted` saves set aside, `onDeleted` opens their list. */
  onDelete: (id: string) => void; deleted: number; onDeleted: () => void;
}) {
  const { t, i18n } = useTranslation();
  const hasSave = !!save && !save.empty;
  const hasMetadata = hasSave && save.chapter > 0;
  const when = hasSave ? ago(t, save.lastPlayed, i18n.language) : null;
  const sub = cartridgeSubtitle(t, game);
  const folder = `saves/${game.stem ?? "ie3"}/`;
  // A save another edition made (imported from its `ina3?_save.dat`) is shown as on DS, under
  // « Other versions », and only played after « Play anyway ».
  const other = hasSave && isOtherVersion(save, game.id);
  const originTag = other && <Tag tone="region" title={t("saves.originTitle", { code: save.code })}>{saveOrigin(t, save.code, game.id)}</Tag>;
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
        <Sk size="sm" icon="import" onClick={onImport}>{t("saves.import")}</Sk>
        <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
        {hasSave && <Sk size="sm" icon="clock" onClick={() => onBackups(save.id)}>{t("backups.title")}</Sk>}
      </div>
      {hasMetadata ? (
        <div className="page split">
          <div className="list">
            {other && <div className="list-sep" title={t("saves.otherVersionsHint")}>{t("saves.otherVersions")}</div>}
            <button className="row save-row picked" onClick={onPlay}>
              <Art id={save.art} className="thumb-row" />
              <div>
                <b className="nm2" title={saveName(t, save)}><span>{saveNameParts(t, save)[0]}</span></b>
                <div className="sub">
                  {originTag}
                  {save.marks?.modified && <Tag tone="warn" title={t("saves.markModifiedTitle")}>{t("saves.markModified")}</Tag>}
                  {save.marks?.imported && <Tag tone="warn" title={t("saves.markImportedTitle")}>{t("saves.markImported")}</Tag>}
                  {[save.team, save.location, playTime(t, save.playMinutes), when].filter(Boolean).join(" · ")}
                </div>
              </div>
              <Chapters done={save.chapter} />
              <div className="n"><small>{t("home.level")}</small>{save.level}</div>
            </button>
            <button className="drop" onClick={onImport}><Icon name="import" /> {t("saves.import")}</button>
            <div className="list-tools">
              <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
              <Sk size="sm" icon="bolt" onClick={onStates}>{t("saves.states.button", { count: states })}</Sk>
              {deleted > 0 && <Sk size="sm" icon="refresh" onClick={onDeleted}>{t("saves.deletedButton", { count: deleted })}</Sk>}
            </div>
            <p className="note" style={{ fontSize: 12, color: "#9fb4dc", margin: "4px 6px 0", lineHeight: 1.45 }}>
              {t("saves.ie3FolderNote", { folder })}
            </p>
            <AccountCloud game={game} saves={save ? [save] : []} selected={save} running={running} />
          </div>
          <div className="vp detail">
            <Art id={save.art} className="img">
              <div className="nm">
                <span>{save.location ? `${t("saves.selected")} · ${save.location}` : t("saves.selected")}</span>
                <b>{saveName(t, save)}</b>
                {originTag}
                {save.marks?.modified && <Tag tone="warn" title={t("saves.markModifiedTitle")}>{t("saves.markModified")}</Tag>}
                {save.marks?.imported && <Tag tone="warn" title={t("saves.markImportedTitle")}>{t("saves.markImported")}</Tag>}
              </div>
            </Art>
            <div className="stats">
              <div><small>{t("saves.level")}</small><b>{save.level}</b></div>
              <div><small>{t("saves.members")}</small><b>{save.members}</b></div>
              <div><small>{t("saves.time")}</small><b>{playTime(t, save.playMinutes)}</b></div>
              <div><small>{t("saves.achievements")}</small><b>{unlockedCount(save, game.game)}/{rulesFor(game.game).length}</b></div>
            </div>
            <div className="row2">
              {t("saves.team", { team: save.team, when })}
              <b>{t("saves.chapterOf", { chapter: save.chapter })}{save.finished ? " ★" : ""}</b>
            </div>
            <Chapters done={save.chapter} />
            <div className="actions">
              <Act compact label={t(running ? "home.playing" : "saves.play")} busy={running} onClick={onPlay} />
              <Sk size="lg" icon="import" onClick={onImport}>{t("saves.import")}</Sk>
              {game.game === "ie3" && <SaveEditButton save={save} running={running} />}
              <Sk size="lg" icon="clock" className="icon-only" title={t("backups.title")} onClick={() => onBackups(save.id)} />
              <Sk size="lg" icon="folder" className="icon-only" title={t("saves.export")} onClick={() => onExport(save.id)} />
              <Sk size="lg" red icon="trash" className="icon-only" title={t("saves.delete")} disabled={running} onClick={() => onDelete(save.id)} />
            </div>
          </div>
        </div>
      ) : (
        <div className="page">
          <Empty icon="save" title={hasSave ? t("home.ie3HasSave", { game: gameName(t, game) }) : t("empty.savesTitle")}
            text={when ? `${t("home.lastPlayed", { when })} · ${t("saves.ie3FolderNote", { folder })}` : t("empty.saves3ds")}
            action={<div className="empty-actions">
              <Act compact label={t(running ? "home.playing" : hasSave ? "saves.play" : "home.newGame")} busy={running} onClick={onPlay} />
              <Sk size="sm" icon="import" onClick={onImport}>{t("saves.import")}</Sk>
              {hasSave && <Sk size="sm" icon="clock" onClick={() => onBackups(save.id)}>{t("backups.title")}</Sk>}
              {states > 0 && <Sk size="sm" icon="bolt" onClick={onStates}>{t("saves.states.button", { count: states })}</Sk>}
              {deleted > 0 && <Sk size="sm" icon="refresh" onClick={onDeleted}>{t("saves.deletedButton", { count: deleted })}</Sk>}
              <Sk size="sm" icon="folder" onClick={() => void openFolder("saves")}>{t("saves.openFolder")}</Sk>
            </div>} />
          <AccountCloud game={game} saves={hasSave ? [save] : []} selected={undefined} running={running} />
        </div>
      )}
    </>
  );
}
