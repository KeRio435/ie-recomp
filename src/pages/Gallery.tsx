import { useEffect, useState, type HTMLAttributes, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Empty, Region, Sk } from "../components/ui";
import { Confirm, type Note } from "../components/Dialogs";
import { LineIcon } from "../icons/Icon";
import { Art } from "../lib/art";
import { ago, cartridgeLanguages, cartridgeLanguagesCompact, cssUrl } from "../lib/format";
import { errorText } from "../lib/errors";
import { useModalClose, usePageKeys } from "../lib/nav";
import { codeLabel, copyShot, deleteShot, gameName, gameOfCode, knownCodes, loadDeletedShots, openFolder, restoreShot, shotVersion } from "../data/source";
import type { Shot } from "../data/types";

/** A screenshot as a picture: the real file, or an illustration in the browser's examples. */
function Picture({ shot, className, children, ...rest }: { shot: Shot; className: string; children?: ReactNode } & HTMLAttributes<HTMLElement>) {
  return shot.src
    ? <i className={`${className} real`} style={{ backgroundImage: cssUrl(shot.src) }} {...rest}>{children}</i>
    : <Art id={shot.art ?? ""} className={className} {...rest}>{children}</Art>;
}


/** The screenshots taken in game (F12), most recent first. They are not tied to any save; their
 *  name gives the version, which filters them. A double click (or A) shows one large, where left
 *  and right (LB / RB) go to the previous and next; Space (X) copies it to the clipboard, Delete
 *  (Y) sets it aside after a confirmation. The deleted ones can be put back. */
export function Gallery({ shots, onChanged, onNote }: { shots: Shot[]; onChanged: () => void; onNote: (n: Note) => void }) {
  const { t, i18n } = useTranslation();
  const [filter, setFilter] = useState("all");
  const versionOf = (s: Shot) => shotVersion(s.id) ?? "other";
  // The versions in the order of the game menu; "other": a picture whose name says no version.
  const versions = [...knownCodes(), "other"].filter((v) => shots.some((s) => versionOf(s) === v));
  const shown = filter === "all" ? shots : shots.filter((s) => versionOf(s) === filter);
  const [sel, setSel] = useState(shown[0]?.id);
  const [large, setLarge] = useState(false);
  const [asking, setAsking] = useState(false);
  const [deleted, setDeleted] = useState<Shot[] | null>(null);
  const [binOpen, setBinOpen] = useState(false);
  const readBin = () => loadDeletedShots().then(setDeleted).catch(() => setDeleted([]));
  useEffect(() => { void readBin(); }, []);
  const shot = shown.find((s) => s.id === sel) ?? shown[0];
  const at = shot ? shown.indexOf(shot) : -1;
  const time = (iso: string) => `${ago(t, iso, i18n.language)} · ${new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }).format(new Date(iso))}`;
  const versionName = (v: string) => (v === "other" ? t("gallery.other") : codeLabel(t, v));
  // A filter's name: the version's, with its region and language badge.
  const versionChip = (v: string) => {
    const g = gameOfCode(v);
    if (!g) return versionName(v);
    const title = [t(`regions.${g.region}`, { defaultValue: g.region }), cartridgeLanguages(g.languages)].filter(Boolean).join(" · ");
    return <>{gameName(t, g)} <Region code={g.region} title={title} lang={cartridgeLanguagesCompact(g.languages)} /></>;
  };
  const go = (step: 1 | -1) => setSel((cur) => {
    const i = Math.max(0, shown.findIndex((s) => s.id === cur));
    return shown.length ? shown[(i + step + shown.length) % shown.length].id : cur;
  });
  const fail = (e: unknown) => onNote({ text: errorText(e, t), error: true });
  const copy = () => { if (shot) copyShot(shot.id).then(() => onNote({ text: t("gallery.copied") })).catch(fail); };
  useModalClose(() => setLarge(false), large && !asking);
  useModalClose(() => setBinOpen(false), binOpen);
  usePageKeys(binOpen ? { back: () => { setBinOpen(false); return true; } } : shot ? {
    a: () => setLarge(true),
    x: copy,
    y: () => setAsking(true),
    back: () => { if (!large && !asking) return false; if (asking) setAsking(false); else setLarge(false); return true; },
    side: (step) => { if (!large || asking) return false; go(step); return true; },
  } : {});
  const remove = () => {
    setAsking(false);
    if (!shot) return;
    // The large view stays open on the next picture, if there is one.
    const next = shown[at + 1] ?? shown[at - 1];
    if (!next) setLarge(false);
    deleteShot(shot.id).then(() => { setSel(next?.id); onNote({ text: t("gallery.deleted") }); onChanged(); void readBin(); }).catch(fail);
  };
  const restore = (s: Shot) => restoreShot(s.id).then((id) => { setSel(id); onNote({ text: t("gallery.restored") }); onChanged(); void readBin(); }).catch(fail);
  return (
    <>
      <div className="ttl"><h1>{t("gallery.title")}</h1><span>{t("gallery.count", { count: shots.length })}</span></div>
      <div className="tools">
        {shot && <Sk size="sm" icon="copy" onClick={copy}>{t("gallery.copy")}</Sk>}
        {shot && <Sk size="sm" icon="trash" onClick={() => setAsking(true)}>{t("gallery.delete")}</Sk>}
        {!!deleted?.length && <Sk size="sm" icon="refresh" onClick={() => setBinOpen(true)}>{t("gallery.deletedButton", { count: deleted.length })}</Sk>}
        <Sk size="sm" icon="folder" onClick={() => openFolder("shots")}>{t("gallery.folder")}</Sk>
      </div>
      {shots.length === 0 ? (
        <div className="page"><Empty icon="image" title={t("empty.shotsTitle")} text={t("empty.shots")} /></div>
      ) : (<>
        {versions.length > 1 && (
          <div className="gallery-filters">
            <Sk size="sm" on={filter === "all"} onClick={() => setFilter("all")}>{t("gallery.all")}</Sk>
            {versions.map((v) => <Sk key={v} size="sm" on={filter === v} onClick={() => setFilter(v)}>{versionChip(v)} <em>{shots.filter((s) => versionOf(s) === v).length}</em></Sk>)}
          </div>
        )}
        <div className={`page gallery${versions.length > 1 ? " filtered" : ""}`}>
          {shown.map((s) => (
            <Picture key={s.id} shot={s} className={`shot${s.id === shot?.id ? " on" : ""}`} role="button" tabIndex={0}
              onClick={() => setSel(s.id)} onFocus={() => setSel(s.id)} onDoubleClick={() => { setSel(s.id); setLarge(true); }}>
              <span>{time(s.taken)}</span>
            </Picture>
          ))}
        </div>
      </>)}
      {large && shot && <>
        <div className="veil" onClick={() => setLarge(false)} />
        <div className="vp modal shot-view" role="dialog" aria-modal="true">
          <div className="hd"><h2>{t("gallery.title")}</h2><span>{versions.length > 1 && `${versionName(versionOf(shot))} · `}{time(shot.taken)} · {at + 1} / {shown.length}</span>
            <button className="sk icb" title={t("app.close")} onClick={() => setLarge(false)}><LineIcon name="x" /></button></div>
          <div className="shot-stage">
            <Picture shot={shot} className="shot-big" />
            {shown.length > 1 && <>
              <button className="sk icb shot-prev" title={t("gallery.previous")} onClick={() => go(-1)}><LineIcon name="chev" /></button>
              <button className="sk icb shot-next" title={t("gallery.next")} onClick={() => go(1)}><LineIcon name="chev" /></button>
            </>}
          </div>
          <div className="ft">
            <Sk size="lg" icon="copy" onClick={copy}>{t("gallery.copy")}</Sk>
            <Sk size="lg" red icon="trash" onClick={() => setAsking(true)}>{t("gallery.delete")}</Sk>
            <span className="push shot-keys">{t("gallery.keys")}</span>
          </div>
        </div>
      </>}
      {asking && shot && <>
        <div className="veil" onClick={() => setAsking(false)} />
        <Confirm danger title={t("gallery.deleteTitle")} text={t("gallery.deleteText")} ok={t("gallery.delete")} onOk={remove} onCancel={() => setAsking(false)} />
      </>}
      {binOpen && <>
        <div className="veil" onClick={() => setBinOpen(false)} />
        <div className="vp modal confirm backups" role="dialog" aria-modal="true">
          <div className="hd"><h2>{t("gallery.deletedTitle")}</h2></div>
          <div className="bd">
            {!deleted?.length ? <p>{t("gallery.deletedNone")}</p> : (
              <div className="blist">
                {deleted.map((s) => (
                  <div key={s.id} className="brow">
                    <Picture shot={s} className="bthumb" />
                    <div className="tx"><b>{shotVersion(s.id) ? versionName(versionOf(s)) : s.id}</b><small>{time(s.taken)}</small></div>
                    <Sk size="sm" icon="refresh" onClick={() => restore(s)}>{t("saves.restore")}</Sk>
                  </div>
                ))}
              </div>
            )}
            <p className="hint">{t("gallery.deletedHint")}</p>
          </div>
          <div className="ft"><Sk size="lg" onClick={() => setBinOpen(false)}>{t("app.close")}</Sk></div>
        </div>
      </>}
    </>
  );
}
