// The cloud saves of the Solo side: up to three per game, their state, and what to do with each.
import { PrivacyNotice } from "./LegalNotices";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../icons/Icon";
import { Sk, Tag } from "../ui";
import type { Game, Save } from "../../data/types";
import { formatDate, size } from "../../lib/format";
import { accountStatus, CLOUD_CHANGED, cloudDeleteRemote, cloudErrorText, cloudGroupForGame, cloudOverview, cloudPull, cloudPush, cloudResolveConflict, cloudSyncAll, type AccountStatus, type CloudGroup, type CloudOverview, type ConflictChoice, type SyncConflict } from "../../lib/cloud";
import { AccountModal } from "./AccountWindow";
import { ConflictModal } from "./ConflictWindow";
import { Portal, Said } from "./parts";
import { useRequest } from "./useRequest";

/** The game's cloud saves (three at most), under the list of saves. */
export function CloudSaves({ game, selected, running }: { game: Game; selected?: Save; running: boolean }) {
  const { t, i18n } = useTranslation();
  const group: CloudGroup | null = cloudGroupForGame(game);
  const req = useRequest();
  const { setError } = req;
  const [status, setStatus] = useState<AccountStatus | null>(null);
  const [overview, setOverview] = useState<CloudOverview | null>(null);
  const [conflict, setConflict] = useState<SyncConflict | null>(null);
  const [openAccount, setOpenAccount] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);

  const refresh = useCallback(() => {
    accountStatus()
      .then((st) => {
        setStatus(st);
        if (st.configured && st.signedIn && group) cloudOverview(group).then(setOverview).catch((e) => setError(cloudErrorText(e, t)));
        else setOverview(null);
      })
      .catch(() => setStatus(null));
  }, [group, setError, t]);
  useEffect(() => {
    refresh();
    window.addEventListener(CLOUD_CHANGED, refresh);
    return () => window.removeEventListener(CLOUD_CHANGED, refresh);
  }, [refresh]);

  // Nothing at all without a server: no clutter for who plays offline.
  if (!status?.configured) return null;

  const selectedLinked = selected ? overview?.saves.find((s) => s.localId === selected.id) : undefined;
  const slotsFull = (overview?.saves.length ?? 0) >= (overview?.maxSaves ?? 3);

  const syncAll = () => req.run(async () => {
    if (!group) return;
    const res = await cloudSyncAll(group);
    setOverview(res.overview);
    if (res.conflicts.length) { setConflict(res.conflicts[0]); return; }
    return t("cloud.syncDone", { pushed: res.pushed, pulled: res.pulled });
  });
  const push = (localId: string) => req.run(async () => {
    if (!group) return;
    const res = await cloudPush(localId, group);
    refresh();
    if (res.status === "conflict" && res.conflict) { setConflict(res.conflict); return; }
    return t(res.status === "up_to_date" ? "cloud.alreadyUpToDate" : "cloud.pushed");
  });
  const pull = (remoteId: string) => req.run(async () => {
    if (!group) return;
    const res = await cloudPull(remoteId, group);
    refresh();
    if (res.status === "conflict" && res.conflict) { setConflict(res.conflict); return; }
    return res.status === "up_to_date" ? t("cloud.alreadyUpToDate") : t("cloud.pulled", { file: res.localId });
  });
  const resolve = (choice: ConflictChoice) => req.run(async () => {
    if (!conflict) return;
    const res = await cloudResolveConflict(conflict, choice);
    setConflict(null);
    refresh();
    return res.keptCopyId ? t("cloud.resolvedBoth", { copy: res.keptCopyId }) : t("cloud.resolved");
  });
  const remove = (remoteId: string) => req.run(async () => {
    setConfirmRemove(null);
    await cloudDeleteRemote(remoteId);
    refresh();
    return t("cloud.removedRemote");
  });

  return (
    <>
      {status.signedIn && <PrivacyNotice status={status} />}
      <div className="cloud-bar">
        <div className="cloud-bar-meta">
          <Icon name="globe" />
          <span>{t("cloud.title")}</span>
          {status.signedIn && overview && group && (
            <small>
              {t("cloud.slotsUsage", {
                used: overview.saves.length,
                max: overview.maxSaves,
                size: size(t, overview.usage.bytes, i18n.language),
                quota: size(t, overview.usage.quotaBytes, i18n.language),
              })}
            </small>
          )}
          {status.signedIn && !group && <small>{t("cloud.unsupportedGame")}</small>}
          {!status.signedIn && <small>{t("cloud.signedOutHint")}</small>}
        </div>

        <div className="cloud-bar-actions">
          {!status.signedIn ? (
            <Sk size="sm" icon="lock" onClick={() => setOpenAccount(true)}>
              {t("account.signInShort")}
            </Sk>
          ) : (
            <>
              {group && (
                <>
                  <Sk size="sm" icon="refresh" disabled={req.busy || running || overview?.paused} onClick={() => void syncAll()}>
                    {t("cloud.syncNow")}
                  </Sk>
                  {selected && (
                    <Sk
                      size="sm"
                      icon="save"
                      disabled={req.busy || running || overview?.paused || (!selectedLinked && slotsFull)}
                      title={!selectedLinked && slotsFull ? t("cloud.errors.saveLimit") : undefined}
                      onClick={() => void push(selected.id)}
                    >
                      {t(selectedLinked ? "cloud.uploadUpdate" : "cloud.uploadSelected")}
                    </Sk>
                  )}
                </>
              )}
            </>
          )}
        </div>

        <Said req={req} />

        {status.signedIn && overview && overview.saves.length > 0 && (
          <div className="items cloud-slots">
            {overview.saves.map((slot) => (
              <div key={slot.id} className={`item${slot.status === "conflict" ? " is-warn" : ""}`}>
                <div className="item-tx">
                  <b>
                    <span>{slot.label || slot.summary?.player || slot.localId || slot.id.slice(0, 8)}</span>
                    {<Tag tone={slot.status === "synced" ? "ok" : slot.status === "conflict" ? "danger" : "warn"}>{t(`cloud.status.${slot.status}`)}</Tag>}
                    {slot.modified && <Tag tone="warn">{t("cloud.markModified")}</Tag>}
                    {slot.imported && <Tag tone="warn">{t("cloud.markImported")}</Tag>}
                  </b>
                  <small>
                    {[slot.summary && `${slot.summary.team} · Lv.${slot.summary.level}`, slot.headCreatedAt && formatDate(slot.headCreatedAt, i18n.language),
                      slot.playingSession && t("cloud.playingElsewhere", { device: slot.playingSession.deviceName })].filter(Boolean).join(" · ")}
                  </small>
                </div>
                <div className="actions">
                  {slot.status === "conflict" && slot.conflict && (
                    <Sk size="sm" on disabled={req.busy || running} onClick={() => setConflict(slot.conflict)}>
                      {t("cloud.resolveConflict")}
                    </Sk>
                  )}
                  {slot.status === "local_ahead" && slot.localId && (
                    <Sk size="sm" icon="save" disabled={req.busy || running} onClick={() => void push(slot.localId!)}>
                      {t("cloud.upload")}
                    </Sk>
                  )}
                  {(slot.status === "remote_ahead" || slot.status === "remote_only") && (
                    <Sk size="sm" icon="import" disabled={req.busy || running} onClick={() => void pull(slot.id)}>
                      {t("cloud.download")}
                    </Sk>
                  )}
                  <Sk
                    size="sm"
                    red
                    icon="trash"
                    title={t("cloud.removeSlot")}
                    disabled={req.busy}
                    onClick={() => setConfirmRemove(slot.id)}
                  />
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {conflict && (
        <ConflictModal
          conflict={conflict}
          busy={req.busy}
          error={req.error}
          onChoose={(c) => void resolve(c)}
          onClose={() => setConflict(null)}
        />
      )}

      {confirmRemove && (
        <Portal onClose={() => setConfirmRemove(null)}>
          <div className="vp modal confirm" role="alertdialog" aria-modal="true">
            <div className="hd">
              <h2>{t("cloud.removeSlotTitle")}</h2>
            </div>
            <div className="bd">
              <p>{t("cloud.removeSlotText")}</p>
            </div>
            <div className="ft">
              <Sk size="lg" red icon="trash" onClick={() => void remove(confirmRemove)}>
                {t("cloud.removeSlot")}
              </Sk>
              <Sk size="lg" onClick={() => setConfirmRemove(null)}>
                {t("app.cancel")}
              </Sk>
            </div>
          </div>
        </Portal>
      )}

      {openAccount && (
        <AccountModal status={status} game={game} onClose={() => setOpenAccount(false)} onRefresh={refresh} />
      )}
    </>
  );
}
