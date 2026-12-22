// Settings › Launcher: the language, what happens when the game starts, the updates.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Note } from "../../components/Dialogs";
import { Toggle } from "../../components/ui";
import { currentGame, launcherSettings, loadMods, setLauncherSettings, setTranslation, type GameSettings, type LauncherSettings, type OnPlay } from "../../data/source";
import type { Mod } from "../../data/types";
import { languages, setLanguage } from "../../i18n";
import { errorText } from "../../lib/errors";
import { languageName } from "../../lib/format";
import { Group, Opt, Pick, Seg } from "./rows";
import { UpdatesSection } from "./Updates";

const onPlayChoices: OnPlay[] = ["stay", "minimize", "close"];
const ctrLanguages = ["auto", "en", "fr", "de", "it", "es"];

/** The game's text (4.2.b): the cartridge's, or a translation mod's. Shown once one is installed. */
function GameText({ gameId, fail }: { gameId?: string; fail: (e: unknown) => void }) {
  const { t } = useTranslation();
  const [mods, setMods] = useState<Mod[]>([]);
  useEffect(() => {
    let alive = true;
    loadMods().then((list) => { if (alive) setMods(list); }).catch((e) => { if (alive) fail(e); });
    return () => { alive = false; };
  }, [fail, gameId]);
  const translations = mods.filter((m) => m.language);
  if (!translations.length) return null;
  const pick = (i: number) => {
    const id = i ? translations[i - 1].id : null;
    setMods((all) => all.map((m) => (m.language ? { ...m, enabled: m.id === id } : m)));
    setTranslation(id).catch((e) => { fail(e); loadMods().then(setMods).catch(() => {}); });
  };
  return (
    <Opt k="gameText" desc={t("settings.gameText.note")}><Seg items={[t("settings.gameText.cartridge", { region: currentGame()?.region ?? "FR" }), ...translations.map((m) => `${m.name} (${m.language})`)]}
      value={translations.findIndex((m) => m.enabled) + 1} onChange={pick} /></Opt>
  );
}

export function LauncherSection({ g, save, ctr, gameId, onNote, onNews }: {
  g: GameSettings | null; save: (c: GameSettings) => void; ctr: boolean; gameId?: string; onNote: (n: Note) => void; onNews: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  const change = (c: LauncherSettings) => { setConf(c); setLauncherSettings(c).catch(fail); };
  const langs = languages();
  return (
    <>
      <Opt k="language" wide desc={t("settings.language.note")}><Seg items={langs.map((l) => (l.community ? `${l.name} · ${l.done} %` : l.name))}
        value={langs.findIndex((l) => l.code === i18n.language)} onChange={(i) => setLanguage(langs[i].code)} /></Opt>
      {ctr ? g && <Opt k="gameLanguage" desc={t("settings.gameLanguage.note")}>
        <Pick values={ctrLanguages} labels={ctrLanguages.map((l) => (l === "auto" ? t("settings.gameLanguage.auto") : languageName(l)))}
          value={g["game.language"] ?? "auto"} onChange={(v) => save({ "game.language": v })} />
      </Opt> : <GameText gameId={gameId} fail={fail} />}
      <Opt k="onPlay"><Seg items={onPlayChoices.map((c) => t(`settings.onPlay.choices.${c}`))} value={onPlayChoices.indexOf(conf.onPlay)}
        onChange={(i) => change({ ...conf, onPlay: onPlayChoices[i] })} /></Opt>
      <Group>{t("settings.updates.group")}</Group>
      <Opt k="checkUpdates"><Toggle on={conf.checkUpdates} onChange={(v) => change({ ...conf, checkUpdates: v })} /></Opt>
      <UpdatesSection onNews={onNews} />
    </>
  );
}
