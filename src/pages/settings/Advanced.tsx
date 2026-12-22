// Settings › Advanced: when something goes wrong (decision 0008), and the question asked before
// using another version's save.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Confirm, type Note } from "../../components/Dialogs";
import { Sk, Toggle } from "../../components/ui";
import { launcherSettings, setLauncherSettings, type LauncherSettings } from "../../data/source";
import { errorText } from "../../lib/errors";
import { usePageKeys } from "../../lib/nav";
import { Opt } from "./rows";

export function AdvancedSection({ onNote, onRebuild, onLogs, multi = false }: {
  onNote: (n: Note) => void; onRebuild: () => Promise<void>; onLogs: () => void; multi?: boolean;
}) {
  const { t } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const [asking, setAsking] = useState(false);
  usePageKeys({ back: () => { if (!asking) return false; setAsking(false); return true; } });
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  const change = (c: LauncherSettings) => { setConf(c); setLauncherSettings(c).catch(fail); };
  return (
    <>
      <Opt k="rebuild"><Sk size="sm" icon="refresh" onClick={() => setAsking(true)}>{t("settings.rebuild.button")}</Sk></Opt>
      <Opt k="gameLogs"><Sk size="sm" icon="news" onClick={onLogs}>{t("settings.gameLogs.button")}</Sk></Opt>
      <Opt k="diagnostic"><Toggle on={conf.diagnostic} onChange={(v) => change({ ...conf, diagnostic: v })} /></Opt>
      {!multi && <Opt k="warnOtherVersion"><Toggle on={conf.warnOtherVersion !== false} onChange={(v) => change({ ...conf, warnOtherVersion: v })} /></Opt>}
      <p className="opt-note">{t("settings.advancedNote")}</p>
      {asking && <>
        <div className="veil" onClick={() => setAsking(false)} />
        <Confirm title={t("settings.rebuild.title")} text={t("settings.rebuild.text")} ok={t("settings.rebuild.ok")} onCancel={() => setAsking(false)}
          onOk={() => { setAsking(false); onRebuild().catch(fail); }} />
      </>}
    </>
  );
}
