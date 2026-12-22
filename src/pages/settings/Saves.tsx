// Settings › Saves and files (Solo only): the backups, the launcher's folders and an old installation.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bar, Sk } from "../../components/ui";
import type { Note } from "../../components/Dialogs";
import { backupSettings, folders, importInstall, openFolder, setBackupSettings, type BackupSettings, type BackupUsage, type Folders } from "../../data/source";
import { errorText } from "../../lib/errors";
import { size } from "../../lib/format";
import { Group, Opt, Seg } from "./rows";

/** The possible spaces for backups, in MB; 0 = unlimited (decision 0005). -1: no backups. */
const spaces = [-1, 100, 250, 1024, 0];

/** The choices shown: the usual ones, and the player's own when it is another size (50 MB and
 *  500 MB were offered before 0.1.34). */
export function backupChoices(conf: BackupSettings): number[] {
  const other = conf.enabled && !spaces.includes(conf.maxMb) ? [conf.maxMb] : [];
  return [...spaces.filter((s) => s !== 0), ...other].sort((a, b) => a - b).concat(0);
}

export function SavesSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t, i18n } = useTranslation();
  const [conf, setConf] = useState<BackupSettings | null>(null);
  const [usage, setUsage] = useState<BackupUsage | null>(null);
  const [paths, setPaths] = useState<Folders | null>(null);
  useEffect(() => {
    let alive = true;
    backupSettings().then(([c, u]) => { if (alive) { setConf(c); setUsage(u); } }).catch((e) => { if (alive) onNote({ text: errorText(e, t), error: true }); });
    folders().then((x) => { if (alive) setPaths(x); }).catch(() => {});
    return () => { alive = false; };
  }, [onNote, t]);
  if (!conf || !usage) return null;
  const fail = (e: unknown) => onNote({ text: errorText(e, t), error: true });
  const change = (c: BackupSettings) => { setConf(c); setBackupSettings(c).then(setUsage).catch(fail); };
  const label = (mb: number) => (mb === -1 ? t("settings.off") : mb === 0 ? t("settings.backups.unlimited") : size(t, mb * 1024 * 1024, i18n.language));
  const max = usage.maxMb * 1024 * 1024;
  const choices = backupChoices(conf);
  const importOld = () => importInstall().then((r) => {
    if (r) onNote({ text: t("settings.importInstall.done", { saves: r.saves, mods: r.mods, shots: r.shots }) });
  }).catch(fail);
  const places: ["data" | "shots" | "game" | "backups" | "logs", string | undefined][] = [
    ["data", paths?.data], ["shots", paths?.shots], ["game", paths?.game], ["backups", undefined], ["logs", undefined],
  ];
  return (
    <>
      <Group>{t("settings.backups.group")}</Group>
      <Opt k="backups"><Seg items={choices.map(label)} value={choices.indexOf(conf.enabled ? conf.maxMb : -1)}
        onChange={(i) => change(choices[i] === -1 ? { ...conf, enabled: false } : { enabled: true, maxMb: choices[i] })} /></Opt>
      <div className="opt usage">
        <div className="tx"><b>{t("settings.used.name")}</b><small>{t("settings.used.backups", { count: usage.copies })}</small></div>
        <div className="usage-bar">
          <Bar value={max ? Math.min(1, usage.bytes / max) : 0} />
          <em>{max ? t("settings.used.ofMax", { used: size(t, usage.bytes, i18n.language), max: label(usage.maxMb) }) : t("settings.used.total", { used: size(t, usage.bytes, i18n.language) })}</em>
        </div>
      </div>
      <Group>{t("settings.folders.group")}</Group>
      <Opt k="folders" wide>
        <div className="seg">
          {places.map(([id, path]) => <Sk key={id} size="sm" icon="folder" title={path} onClick={() => void openFolder(id).catch(fail)}>{t(`settings.folders.${id}`)}</Sk>)}
        </div>
      </Opt>
      <Opt k="importInstall"><Sk size="sm" icon="import" onClick={importOld}>{t("settings.importInstall.button")}</Sk></Opt>
    </>
  );
}
