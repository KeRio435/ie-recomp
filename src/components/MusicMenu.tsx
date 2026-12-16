// The music menu, under the Music button: what plays, the controls, the volume, and the queue
// (tick the tracks to play), grouped by game when several games' cartridges were given.
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useEffect, useRef } from "react";
import { LineIcon } from "../icons/Icon";
import { Bar, Region } from "./ui";
import { musicSource } from "../data/source";
import { music, useMusicState, type Track } from "../lib/music";

/** A track's name (the same for every game: the main theme, the opening, the ending credits). */
export function trackName(t: TFunction, track: Track): string {
  const name = track.name ?? track.id;
  return t(`music.names.${name}`, { defaultValue: name });
}

/** A track's game: `ie2` for the lists without one. */
const gameOf = (x: Track) => x.game ?? "ie2";

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

export function MusicMenu() {
  const { t } = useTranslation();
  const m = useMusicState();
  const tracks = m.tracks ?? [];
  const current: Track | undefined = tracks.find((x) => x.id === m.current);
  const queued = tracks.filter((x) => !m.off.includes(x.id)).length;
  const loopIcon = m.loop === "one" ? "repeat1" : "repeat";
  // The box over the queue: ticked when every track is, half when some are.
  const all = useRef<HTMLInputElement>(null);
  useEffect(() => { if (all.current) all.current.indeterminate = queued > 0 && queued < tracks.length; }, [queued, tracks.length]);
  // The games, in the list's order (IE2 first); a heading each only when there are several.
  const games = [...new Set(tracks.map(gameOf))];
  return (
    <div className="menu music" style={{ right: 300, top: 50, width: 420 }}>
      <div className="vt">{t("music.title")}<span>{t("music.sub")}{games.length === 1 && musicSource(games[0]) && <Region code={musicSource(games[0])!.region} title={t("music.from", { region: musicSource(games[0])!.region })} />}</span></div>
      {!tracks.length ? <p className="note">{t("music.empty")}</p> : <>
        <div className="now">
          <div className="tx"><b>{current ? trackName(t, current) : "—"}</b>
            {current && games.length > 1 && <span className="game">{t(`games.family.${gameOf(current)}`, { defaultValue: gameOf(current) })}</span>}
            <small>{clock(m.time)} / {current ? clock(current.seconds) : "0:00"}</small></div>
          <div className="seek"><Bar value={current ? Math.min(1, m.time / current.seconds) : 0} />
            {current && <input type="range" min={0} max={current.seconds} step={0.5} value={m.time} aria-label={t("music.title")}
              onChange={(e) => music.seek(+e.target.value)} />}</div>
        </div>
        <div className="transport">
          <button className={`sk icb${m.shuffle ? " on" : ""}`} title={t("music.shuffle")} aria-pressed={m.shuffle} onClick={() => music.setShuffle(!m.shuffle)}><LineIcon name="shuffle" /></button>
          <button className="sk icb" title={t("music.previous")} onClick={() => music.previous()}><LineIcon name="prev" /></button>
          <button className="sk icb big" title={t(m.playing ? "music.pause" : "music.play")} onClick={() => music.toggle()}><LineIcon name={m.playing ? "pause" : "play"} /></button>
          <button className="sk icb" title={t("music.next")} onClick={() => music.next()}><LineIcon name="next" /></button>
          <button className={`sk icb${m.loop !== "none" ? " on" : ""}`} title={t(`music.loop.${m.loop}`)} onClick={() => music.cycleLoop()}><LineIcon name={loopIcon} /></button>
          <div className="slider vol" title={t("music.volume")}>
            <LineIcon name="volume" />
            <div className="range"><Bar value={m.volume} /><b className="knob" style={{ left: `${100 * m.volume}%` }} />
              <input type="range" min={0} max={100} value={Math.round(m.volume * 100)} aria-label={t("music.volume")} onChange={(e) => music.setVolume(+e.target.value / 100)} /></div>
            <em>{Math.round(m.volume * 100)} %</em>
          </div>
        </div>
        <label className="qhead qi" title={queued === tracks.length ? t("music.none") : t("music.all")}>
          <span className="box"><input ref={all} type="checkbox" checked={queued === tracks.length} aria-label={t("music.all")}
            onChange={() => music.checkAll(queued !== tracks.length)} /><i><LineIcon name="check" /></i></span>
          <span>{t("music.queued", { count: queued, total: tracks.length })}</span>
        </label>
        <div className="queue">
          {games.map((g) => (
            <div key={g} className="qgroup">
              {games.length > 1 && <div className="qgame">{t(`games.family.${g}`, { defaultValue: g })}{musicSource(g) && <Region code={musicSource(g)!.region} title={t("music.from", { region: musicSource(g)!.region })} />}</div>}
              {tracks.filter((x) => gameOf(x) === g).map((x) => {
                const on = !m.off.includes(x.id);
                return (
                  <div key={x.id} className={`qi${x.id === m.current ? " cur" : ""}${on ? "" : " off"}`}>
                    <label className="box"><input type="checkbox" checked={on} onChange={(e) => music.check(x.id, e.target.checked)} /><i><LineIcon name="check" /></i></label>
                    <button className="name" onClick={() => music.play(x.id)}>
                      {x.id === m.current && m.playing ? <span className="eq"><i /><i /><i /></span> : <LineIcon name="play" />}
                      {trackName(t, x)}
                    </button>
                    <small>{clock(x.seconds)}</small>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
        <p className="note">{t("music.later")}</p>
      </>}
    </div>
  );
}
