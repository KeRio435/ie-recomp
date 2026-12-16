// Android game modules (.iemod, decision 0010; Settings › Android; src-tauri/src/android.rs):
// built on this PC from the game the player prepared, then imported into the single IE Recomp
// Android host app. The NDK's licence is shown in full and only the player can accept it;
// nothing of the NDK is downloaded before that.
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bar, Sk } from "./ui";
import { errorText } from "../lib/errors";
import { size } from "../lib/format";
import { useModalClose } from "../lib/nav";
import { androidAcceptLicence, androidBuild, androidCancel, androidLicence, androidStatus, onAndroidEvents, openFolder,
  type AndroidStatus, type AndroidStep } from "../data/source";
import type { Note } from "./Dialogs";

export function AndroidSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t, i18n } = useTranslation();
  const [st, setSt] = useState<AndroidStatus | null>(null);
  const [step, setStep] = useState<AndroidStep | null>(null);
  const [licence, setLicence] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  useModalClose(() => setAsking(false), asking);
  const [made, setMade] = useState<string | null>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  const refresh = useCallback(() => androidStatus().then(setSt).catch(fail), [fail]);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    void refresh();
    const stop = onAndroidEvents(
      (s) => mounted.current && setStep(s),
      (d) => {
        if (!mounted.current) return;
        setStep(null);
        if (d.ok && d.module) setMade(d.module);
        else if (!d.cancelled && d.error) fail(d.error);
        void refresh();
      });
    return () => { mounted.current = false; stop(); };
  }, [refresh, fail]);

  if (!st) return null;
  const running = st.running || step !== null;
  const start = () => { setMade(null); androidBuild().then(() => setSt({ ...st, running: true })).catch(fail); };
  // The licence first, if not accepted yet: its text comes with the kit's Android add-on.
  const make = () => {
    if (st.accepted) { start(); return; }
    setAsking(true);
    androidLicence().then((l) => { setLicence(l); void refresh(); }).catch((e) => { setAsking(false); fail(e); });
  };
  const accept = () => { setAsking(false); androidAcceptLicence().then(start).catch(fail); };
  const modulePath = made ?? st.module;

  return (
    <>
      <div className="opt">
        <div className="tx"><b>{t("settings.android.name")}<i className="badge">{t("settings.android.preview").toUpperCase()}</i></b>
          <small>{st.gameReady ? t("settings.android.desc") : t("settings.android.notReady")}</small></div>
        {running
          ? <Sk size="sm" onClick={() => { void androidCancel(); }}>{t("settings.android.cancel")}</Sk>
          : <Sk size="sm" icon="refresh" disabled={!st.gameReady} onClick={make}>{modulePath ? t("settings.android.remake") : t("settings.android.make")}</Sk>}
      </div>
      {running && step && (
        <div className="opt usage">
          <div className="tx"><b>{t(`settings.android.steps.${step.step}`, { defaultValue: step.step })}</b>
            {step.detail && <small>{step.detail.replace("|", " · ")}</small>}</div>
          <div className="usage-bar"><Bar value={step.progress < 0 ? 0 : step.progress} /></div>
        </div>
      )}
      {st.ndkInstalled && <p className="opt-note">{t("settings.android.ndkInstalled")}</p>}
      {modulePath && !running && (
        <div className="opt">
          <div className="tx"><b>{t("settings.android.done", { path: modulePath })}</b><small>{t("settings.android.howTo")}</small></div>
          <Sk size="sm" icon="folder" onClick={() => { openFolder("android").catch(fail); }}>{t("settings.android.openFolder")}</Sk>
        </div>
      )}
      {asking && (
        <>
          <div className="veil" />
          <div className="vp modal confirm licence" role="alertdialog" aria-modal="true">
            <div className="hd"><h2>{t("settings.android.licenceTitle")}</h2></div>
            <div className="bd">
              <p>{t("settings.android.licenceIntro", { size: size(t, st.ndkSize || 830e6, i18n.language) })}</p>
              <pre className="licence-text">{licence ?? "…"}</pre>
            </div>
            <div className="ft">
              <Sk size="lg" disabled={!licence} onClick={accept}>{t("settings.android.accept")}</Sk>
              <Sk size="lg" onClick={() => setAsking(false)}>{t("settings.android.decline")}</Sk>
            </div>
          </div>
        </>
      )}
    </>
  );
}
