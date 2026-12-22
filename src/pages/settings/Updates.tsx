// The versions installed and published, in Settings › Launcher.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "../../components/ui";
import { launcherSettings, newer, openLink, type UpdateStatus } from "../../data/source";
import { errorText } from "../../lib/errors";
import { getUpdateStatus, getUpdateStatusForSettings, peekUpdateStatus } from "../../lib/updates";

/** The kit comes from IE_RECOMP_DEV_KIT (a kit built by hand, docs/development.md). */
export function DevKitBadge({ version }: { version?: string | null }) {
  const { t } = useTranslation();
  return <Tag tone="solid" title={t("settings.updates.devKitHint")}>{t("settings.updates.devKit", { version: version ?? "—" })}</Tag>;
}

export function UpdatesSection({ onNews }: { onNews: () => void }) {
  const { t } = useTranslation();
  const [st, setSt] = useState<UpdateStatus | null>(() => peekUpdateStatus());
  const [checking, setChecking] = useState(false);
  const [checkedAt, setCheckedAt] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; clearTimeout(timer.current); };
  }, []);
  useEffect(() => {
    let alive = true;
    const cached = peekUpdateStatus();
    if (cached) {
      setSt(cached);
      return () => { alive = false; };
    }
    launcherSettings()
      .catch(() => null)
      .then((conf) => getUpdateStatusForSettings(conf))
      .then((s) => { if (alive) setSt(s); })
      .catch(() => {});
    return () => { alive = false; };
  }, []);
  // The check gives visible feedback: a busy label, then the time of the last check.
  const check = () => {
    setChecking(true);
    const start = Date.now();
    getUpdateStatus({ force: true }).then((s) => { if (mounted.current) setSt(s); }).catch(() => {}).finally(() => {
      if (!mounted.current) return;
      clearTimeout(timer.current);
      timer.current = setTimeout(() => {
        if (!mounted.current) return;
        setChecking(false);
        setCheckedAt(new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
      }, Math.max(0, 600 - (Date.now() - start)));
    });
  };
  if (!st) return null;
  // Installed by a game catalog: it brings the updates, the launcher checks nothing.
  if (st.managed != null) return (
    <>
      <div className="opt"><div className="tx"><b>{st.managed ? t("settings.updates.managedBy", { name: st.managed }) : t("settings.updates.managed")}</b>
        <small>{t("settings.updates.managedHint")}</small></div></div>
      {(["launcher", "kit"] as const).map((k) => (
        <div className="opt" key={k}><div className="tx"><b>{t(`update.target.${k}`)}{st[k].dev && <DevKitBadge version={st[k].current} />}</b>
          <small>{t("settings.updates.installed", { version: st[k].current ?? "—" })}</small></div></div>
      ))}
    </>
  );
  // A portable copy: it never updates itself; new versions come from the releases page.
  if (st.portable) return (
    <>
      <div className="opt"><div className="tx"><b>{t("settings.updates.portable")}</b>
        <small>{t("settings.updates.portableHint")}</small></div>
        <Sk size="sm" icon="globe" onClick={() => openLink("releases").catch(() => {})}>{t("settings.updates.releases")}</Sk></div>
      {(["launcher", "kit"] as const).map((k) => (
        <div className="opt" key={k}><div className="tx"><b>{t(`update.target.${k}`)}{st[k].dev && <DevKitBadge version={st[k].current} />}</b>
          <small>{t("settings.updates.installed", { version: st[k].current ?? "—" })}</small></div></div>
      ))}
    </>
  );
  const line = (k: "launcher" | "kit") => {
    const v = st[k];
    return (
      <div className="opt"><div className="tx"><b>{t(`update.target.${k}`)}{v.dev && <DevKitBadge version={v.current} />}</b>
        <small>{t("settings.updates.installed", { version: v.current ?? "—" })}{v.latest ? " · " + t(newer(v) ? "settings.updates.ready" : "settings.updates.latest", { version: v.latest }) : ""}</small></div>
        {newer(v) && <Sk size="sm" icon="refresh" on onClick={onNews}>{t("news.update")}</Sk>}
      </div>
    );
  };
  return (
    <>
      {line("launcher")}
      {line("kit")}
      {st.error && <p className="msg-err">{errorText(st.error, t)}</p>}
      <div className="opt"><div className="tx"><b>{t("settings.updates.check")}</b><small>{checkedAt ? t("settings.updates.checked", { time: checkedAt }) : t("settings.updates.source")}</small></div>
        <Sk size="sm" icon="refresh" disabled={checking} onClick={check}>{checking ? t("settings.updates.checking") : t("update.check")}</Sk></div>
    </>
  );
}
