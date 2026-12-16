// Updates (roadmap 2.3.c): the What's new window (ready versions, their notes, Update) and the
// bar of an update in progress.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon, LineIcon } from "../icons/Icon";
import { Act, Bar, Sk } from "./ui";
import { newer, openLink, type PastVersion, type UpdateStatus, type Versions } from "../data/source";
import { canSelfUpdate, notesOf, type Running } from "../lib/updates";
import { errorText } from "../lib/errors";
import { useModalClose } from "../lib/nav";

/** An update in progress: its step and its bar. */
export function UpdateProgress({ running }: { running: Running }) {
  const { t } = useTranslation();
  const s = running.step;
  const raw = s?.step === "download" ? (Number.isFinite(s.progress) ? s.progress : 0) : s?.step === "install" || s?.step === "open" ? 1 : 0;
  const value = Math.min(1, Math.max(0, raw));
  return (
    <div className="upd-run">
      <div className="prep-total"><Bar value={value} /><em>{Math.round(value * 100)} %</em></div>
      <small>{t(`update.target.${running.target}`)} · {t(`update.step.${s?.step ?? "check"}`)}</small>
    </div>
  );
}

/** The notes of a version: the coming one (current → latest), or, when up to date, the one installed. */
function Notes({ title, v }: { title: string; v: Versions }) {
  const upToDate = v.current && v.current === v.latest;
  return (
    <section className="upd-part">
      <h3>{title} <em>{upToDate ? v.current : <>{v.current ?? "—"} <LineIcon name="chev" /> {v.latest}</>}</em></h3>
      <NoteList md={v.notes} />
    </section>
  );
}

/** A version's notes, in the player's language. */
function NoteList({ md }: { md?: string | null }) {
  const { t, i18n } = useTranslation();
  const sections = notesOf(md, i18n.language);
  return sections.length ? <>{sections.map((s, i) => (
    <div key={i}>{s.title && <h4>{s.title}</h4>}<ul>{s.items.map((it, j) => <li key={j}>{it.title && <b>{it.title}</b>}{it.title && it.text ? t("update.noteSep") : ""}{it.text}</li>)}</ul></div>
  ))}</> : <p>{t("update.noNotes")}</p>;
}

/** Earlier versions: the game or the launcher, any published version, and its notes. */
function History({ status }: { status: UpdateStatus }) {
  const { t, i18n } = useTranslation();
  const [target, setTarget] = useState<"kit" | "launcher">(() => (status.kit.history?.length ? "kit" : "launcher"));
  const [picked, setPicked] = useState<Record<string, string>>({});
  const list: PastVersion[] = status[target].history ?? [];
  if (!status.kit.history?.length && !status.launcher.history?.length) return null;
  const version = picked[target] ?? list[0]?.version;
  const past = list.find((p) => p.version === version);
  const date = (d?: string | null) => {
    if (!d) return "";
    const dt = new Date(d);
    return Number.isNaN(dt.getTime()) ? "" : dt.toLocaleDateString(i18n.language);
  };
  return (
    <section className="upd-part upd-history">
      <h3>{t("update.history")}</h3>
      <div className="upd-history-bar">
        {(["kit", "launcher"] as const).map((k) => <Sk key={k} on={target === k} onClick={() => setTarget(k)}>{t(`update.target.${k}`)}</Sk>)}
        <select aria-label={t("update.historyVersion")} value={version ?? ""} onChange={(e) => setPicked({ ...picked, [target]: e.target.value })}>
          {list.map((p) => <option key={p.version} value={p.version}>{p.version}{p.date ? ` · ${date(p.date)}` : ""}</option>)}
        </select>
      </div>
      {past ? <NoteList md={past.notes} /> : <p>{t("update.noNotes")}</p>}
    </section>
  );
}

type Props = {
  status: UpdateStatus | null; checking: boolean; running: Running | null; error: string | null;
  onUpdate: () => void; onCheck: () => void; onClose: () => void;
};

/** The What's new window: what is ready, and Update. */
export function News({ status, checking, running, error, onUpdate, onCheck, onClose }: Props) {
  const { t } = useTranslation();
  useModalClose(onClose);
  const managed = status?.managed != null;
  const portable = !managed && !!status?.portable;
  const selfUpdate = canSelfUpdate(status);
  const kit = selfUpdate && status != null && newer(status.kit);
  const launcher = selfUpdate && status != null && newer(status.launcher);
  const version = launcher ? status!.launcher.latest : kit ? status!.kit.latest : null;
  return (
    <div className="vp modal news-modal" role="dialog" aria-modal="true">
      <div className="hd"><h2>{t("news.title")}</h2>{version && <span>{t("news.ready", { version })}</span>}
        <button className="sk icb" title={t("app.close")} onClick={onClose}><LineIcon name="x" /></button></div>
      <div className="bd">
        {!status ? <p>{t("update.checkingLong")}</p>
          : <>
            {status.error && !managed && <p className="msg-err">{errorText(status.error, t)}</p>}
            {kit && <Notes title={t("update.target.kit")} v={status.kit} />}
            {launcher && <Notes title={t("update.target.launcher")} v={status.launcher} />}
            {/* Installed by a game catalog: it brings the updates, the launcher checks nothing. */}
            {managed && (
              <div className="upd-ok"><Icon name="info" /><div>
                <b>{status.managed ? t("settings.updates.managedBy", { name: status.managed }) : t("settings.updates.managed")}</b>
                <p>{t("settings.updates.managedHint")}</p>
                <p>{t("update.versions", { launcher: status.launcher.current ?? "—", kit: status.kit.current ?? "—" })}</p>
              </div></div>
            )}
            {/* A portable copy never looks: no "up to date", only where new versions are. */}
            {portable && (
              <div className="upd-ok"><Icon name="info" /><div><b>{t("settings.updates.portable")}</b>
                <p>{t("update.versions", { launcher: status.launcher.current ?? "—", kit: status.kit.current ?? "—" })}</p></div></div>
            )}
            {selfUpdate && !kit && !launcher && !status.error && (
              <>
                <div className="upd-ok"><Icon name="check" /><div><b>{t("update.upToDate")}</b>
                  <p>{t("update.versions", { launcher: status.launcher.current ?? "—", kit: status.kit.current ?? "—" })}</p></div></div>
                {/* What the installed versions brought: still readable after updating. */}
                {status.launcher.latest && <Notes title={t("update.inThisVersion", { what: t("update.target.launcher") })} v={status.launcher} />}
                {status.kit.latest && <Notes title={t("update.inThisVersion", { what: t("update.target.kit") })} v={status.kit} />}
              </>
            )}
            <History status={status} />
            {running && <UpdateProgress running={running} />}
            {error && <p className="msg-err">{errorText(error, t)}</p>}
          </>}
      </div>
      <div className="ft">
        {managed ? null
          : portable
          ? <Sk size="lg" icon="globe" onClick={() => openLink("releases").catch(() => {})}>{t("settings.updates.releases")}</Sk>
          : kit || launcher
          ? <Act compact icon="refresh" busy={!!running} label={t(running ? "update.running" : "news.update")} onClick={onUpdate} />
          : <Sk size="lg" icon="refresh" disabled={checking} onClick={onCheck}>{t(checking ? "update.checking" : "update.check")}</Sk>}
        <Sk size="lg" onClick={onClose}>{t(kit || launcher ? "news.later" : "app.close")}</Sk>
      </div>
    </div>
  );
}
