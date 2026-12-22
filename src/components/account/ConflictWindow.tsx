// The same save changed here and elsewhere: the player chooses which one stays, or keeps both.
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "../ui";
import { formatDate, playTime } from "../../lib/format";
import type { ConflictChoice, ConflictSummary, SyncConflict } from "../../lib/cloud";
import { Portal } from "./parts";

function SummaryLines({ summary }: { summary: ConflictSummary | null }) {
  const { t } = useTranslation();
  if (!summary) return <small>{t("cloud.conflictNoSummary")}</small>;
  return (
    <small>
      {summary.player} · {summary.team} · {t("cloud.conflictProgress", {
        chapter: summary.chapter,
        level: summary.level,
        time: playTime(t, Math.round(summary.playFrames / 3600)),
      })}
    </small>
  );
}

/** One of the two saves: whose, how far, when, and its marks. */
function Side({ title, summary, at, marks }: { title: string; summary: ConflictSummary | null; at: string | number | null; marks: SyncConflict["localMarks"] }) {
  const { t, i18n } = useTranslation();
  return (
    <div className="conflict-card">
      <h4>{title}</h4>
      <SummaryLines summary={summary} />
      <small>{t("cloud.conflictModifiedAt", { date: formatDate(at, i18n.language) })}</small>
      <div>{marks.modified && <Tag tone="warn">{t("cloud.markModified")}</Tag>}{marks.imported && <Tag tone="warn">{t("cloud.markImported")}</Tag>}</div>
    </div>
  );
}

export function ConflictModal({
  conflict,
  busy,
  error,
  onChoose,
  onClose,
}: {
  conflict: SyncConflict;
  busy: boolean;
  error: string | null;
  onChoose: (choice: ConflictChoice) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Portal onClose={onClose}>
      <div className="vp modal confirm cloud-modal" role="alertdialog" aria-modal="true" aria-label={t("cloud.conflictTitle")}>
        <div className="hd">
          <h2>{t("cloud.conflictTitle")}</h2>
        </div>
        <div className="bd">
          {error && <div className="cloud-bar-err">{error}</div>}
          <p>{t("cloud.conflictDesc", { file: conflict.localId })}</p>
          <div className="conflict-grid">
            <Side title={t("cloud.conflictLocal")} summary={conflict.localSummary} at={conflict.localModified} marks={conflict.localMarks} />
            <Side title={t("cloud.conflictRemote")} summary={conflict.remoteSummary} at={conflict.remoteModified} marks={conflict.remoteMarks} />
          </div>
          <p className="hint">{t("cloud.conflictBackupNote")}</p>
          <div className="conflict-choices">
            <Sk size="lg" on disabled={busy} onClick={() => onChoose("keep_both")}>
              {t("cloud.keepBoth")}
            </Sk>
            <Sk size="lg" disabled={busy} onClick={() => onChoose("keep_local")}>
              {t("cloud.keepLocal")}
            </Sk>
            <Sk size="lg" disabled={busy} onClick={() => onChoose("keep_remote")}>
              {t("cloud.keepRemote")}
            </Sk>
          </div>
        </div>
        <div className="ft">
          <Sk size="lg" disabled={busy} onClick={onClose}>
            {t("app.cancel")}
          </Sk>
        </div>
      </div>
    </Portal>
  );
}
