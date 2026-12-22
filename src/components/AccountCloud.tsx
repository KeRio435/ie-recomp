// Account, Cloud Saves (solo, max 3/game), 3-way Conflict Resolution, and IE1 Online UI.
// Renders nothing (and performs zero network requests) unless IE_SERVER_URL is configured.
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Icon } from "../icons/Icon";
import { Act, Sk, Tag, toneOf } from "./ui";
import { ago, playTime, size, versionText } from "../lib/format";
import { CartLabel, LookPicker, useLookName } from "./OnlineLook";
import { AvatarBadge, AvatarEditor } from "./OnlineAvatar";
import type { Game, Save } from "../data/types";
import { launcherSettings, setLauncherSettings } from "../data/source";
import {
  CLOUD_CHANGED,
  GAME_STARTED,
  accountAcceptConsent,
  accountAppealSanction,
  accountCancelDeletion,
  accountConsents,
  accountDelete,
  accountDevices,
  accountLogout,
  accountOpenLegal,
  accountRemoveDevice,
  accountSanctions,
  accountSetAge,
  accountSignIn,
  accountStatus,
  applyAppealToSanctions,
  canAppealSanction,
  cloudDeleteRemote,
  cloudErrorText,
  cloudGroupForGame,
  cloudOverview,
  cloudPull,
  cloudPush,
  cloudResolveConflict,
  cloudSyncAll,
  clubRoleTone,
  eloDeltaTone,
  formatEloDelta,
  formatMatchScore,
  matchOutcome,
  matchStatusTone,
  onlineAcceptFriendRequest,
  onlineCharacterMe,
  onlineCreateCharacter,
  onlineSetLook,
  onlineSetAvatar,
  type OnlineAvatar,
  type OnlineGame,
  type OnlineGameDetails,
  isOtherIe2Edition,
  DEFAULT_LOOK,
  onlineCreateClub,
  onlineFriends,
  onlineJoinClub,
  onlineLeaderboard,
  onlineLeaveClub,
  onlineLiveMatches,
  onlineMyClub,
  onlineMyCoopMilestones,
  onlineMyMatches,
  onlineMyTrades,
  onlinePlay,
  onlineSaveProgress,
  onlinePlayBlocker,
  onlineQueueLeave,
  onlineRemoveFriend,
  onlineSendFriendRequest,
  onlineStatus,
  pendingLegalConsents,
  sanctionLifecycleState,
  sanctionReason,
  sanctionRemaining,
  sortOnlineFriends,
  summarizeTradeOffer,
  validateAppealText,
  type AccountConsents,
  type AccountSanction,
  type AccountStatus,
  type CloudGroup,
  type CloudOverview,
  type ConflictChoice,
  type ConflictSummary,
  type DeviceInfo,
  type LegalDocKind,
  type OnlineCharacter,
  type OnlineClub,
  type OnlineCoopMilestone,
  type OnlineFriends,
  type OnlineLeaderboard,
  type OnlineLiveMatches,
  type OnlineMyMatches,
  type OnlinePlayState,
  type OnlineSaveSynced,
  type OnlineSaveProgress,
  type OnlineServerStatus,
  type OnlineTradeReceipt,
  type SignInProvider,
  type SyncConflict,
  accountTotpSetup,
  accountTotpEnable,
  type TotpSetup,
} from "../lib/cloud";
import { useModalClose } from "../lib/nav";
import { inTauri } from "../lib/backend";
import { listen } from "@tauri-apps/api/event";
import "../styles/cloud.css";

function formatDate(isoOrMs: string | number | null | undefined, lang: string): string {
  if (!isoOrMs) return "—";
  const d = new Date(isoOrMs);
  if (Number.isNaN(d.getTime())) return String(isoOrMs);
  return new Intl.DateTimeFormat(lang, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(d);
}

function formatRelativeDate(iso: string | null | undefined, t: TFunction, lang: string): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return String(iso);
  return ago(t, iso, lang);
}

function Portal({ children, onClose }: { children: React.ReactNode; onClose: () => void }) {
  useModalClose(onClose);
  const host = typeof document !== "undefined" ? (document.querySelector(".app") ?? document.body) : null;
  if (!host) return null;
  return createPortal(
    <>
      <div className="veil" onClick={onClose} />
      {children}
    </>,
    host,
  );
}

// ---------- Shared Account panel (sign-in, legal consents banner, profile, sanctions/appeals, devices, discreet deletion) ----------

export function AccountPanel({
  status,
  game,
  onRefresh,
}: {
  status: AccountStatus;
  game?: Game;
  onRefresh: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [devices, setDevices] = useState<DeviceInfo[] | null>(null);
  const [consents, setConsents] = useState<AccountConsents | null>(null);
  const [sanctions, setSanctions] = useState<AccountSanction[] | null>(null);
  const [sanctionsError, setSanctionsError] = useState<string | null>(null);
  const [appealTarget, setAppealTarget] = useState<string | null>(null);
  const [appealDraft, setAppealDraft] = useState("");
  const [birthYear, setBirthYear] = useState("");
  const [delConfirm, setDelConfirm] = useState(false);
  const [delPassword, setDelPassword] = useState("");
  const [delTotp, setDelTotp] = useState("");
  const [overview, setOverview] = useState<CloudOverview | null>(null);
  const group = game ? cloudGroupForGame(game) : null;

  const loadExtra = useCallback(() => {
    if (!status.signedIn) {
      setDevices(null);
      setConsents(null);
      setSanctions(null);
      setAppealTarget(null);
      setAppealDraft("");
      setOverview(null);
      return () => {};
    }
    let alive = true;
    accountDevices().then((d) => { if (alive) setDevices(d); }).catch(() => {});
    accountConsents().then((c) => { if (alive) setConsents(c); }).catch(() => {});
    setSanctionsError(null);
    accountSanctions()
      .then((s) => { if (alive) setSanctions(s); })
      .catch((e) => { if (alive) setSanctionsError(cloudErrorText(e, t)); });
    if (group) cloudOverview(group).then((o) => { if (alive) setOverview(o); }).catch(() => {});
    return () => { alive = false; };
  }, [status.signedIn, group]);

  useEffect(() => loadExtra(), [loadExtra]);

  const signIn = async (provider: SignInProvider) => {
    setBusy(true);
    setError(null);
    setNotice(t("account.browserWaiting"));
    try {
      await accountSignIn(provider);
      setNotice(t("account.signedInNotice"));
      onRefresh();
    } catch (e) {
      setNotice(null);
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const logout = async () => {
    setBusy(true);
    setError(null);
    try {
      await accountLogout();
      setNotice(t("account.signedOutNotice"));
      onRefresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const [totpSetup, setTotpSetup] = useState<TotpSetup | null>(null);
  const [totpCode, setTotpCode] = useState("");
  const [totpPw, setTotpPw] = useState("");
  const [recovery, setRecovery] = useState<string[] | null>(null);

  const startTotp = async () => {
    setBusy(true);
    setError(null);
    try {
      setTotpSetup(await accountTotpSetup(totpPw));
      setTotpPw("");
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const confirmTotp = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      setRecovery(await accountTotpEnable(totpCode));
      setTotpSetup(null);
      setTotpCode("");
      setNotice(t("account.twoFactor.enabled"));
      onRefresh();
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const submitAge = async (e: React.FormEvent) => {
    e.preventDefault();
    const y = Number.parseInt(birthYear.trim(), 10);
    if (!Number.isFinite(y)) {
      setError(t("account.errors.badBirthYear"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await accountSetAge(y);
      setBirthYear("");
      setNotice(t("account.ageSaved"));
      onRefresh();
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const openLegal = async (kind: LegalDocKind) => {
    setError(null);
    try {
      await accountOpenLegal(kind, i18n.language, status.serverUrl);
    } catch (e) {
      setError(cloudErrorText(e, t));
    }
  };

  const acceptLegal = async (kind: LegalDocKind, version: string) => {
    setBusy(true);
    setError(null);
    try {
      const rec = await accountAcceptConsent(kind, version);
      setConsents((prev) =>
        prev
          ? {
              ...prev,
              consents: [
                rec,
                ...prev.consents.filter((c) => !(c.docKind === rec.docKind && c.docVersion === rec.docVersion)),
              ],
            }
          : prev,
      );
      setNotice(t("account.legal.acceptedNotice", { doc: t(`account.legal.docs.${kind}`), version }));
      onRefresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const submitAppeal = async (e: React.FormEvent, sanctionId: string) => {
    e.preventDefault();
    const checked = validateAppealText(appealDraft);
    if (!checked.ok) {
      setError(t("errors.account.badAppealText"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await accountAppealSanction(sanctionId, checked.text);
      setSanctions((prev) => (prev ? applyAppealToSanctions(prev, res) : prev));
      setAppealTarget(null);
      setAppealDraft("");
      setNotice(t("account.sanctions.appealSent"));
      onRefresh();
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const revokeDevice = async (id: string) => {
    setBusy(true);
    setError(null);
    try {
      await accountRemoveDevice(id);
      setDevices((d) => d?.filter((x) => x.id !== id) ?? null);
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const submitDelete = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!delConfirm) return;
    setBusy(true);
    setError(null);
    try {
      const res = await accountDelete(delPassword, delTotp);
      setDelPassword("");
      setDelTotp("");
      setDelConfirm(false);
      setNotice(t("account.deletionScheduledNotice", { date: formatDate(res.deletionScheduledFor, i18n.language) }));
      onRefresh();
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const cancelDeletion = async () => {
    setBusy(true);
    setError(null);
    try {
      await accountCancelDeletion();
      setNotice(t("account.deletionCancelled"));
      onRefresh();
    } catch (err) {
      setError(cloudErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const pullRemoteFromModal = async (remoteId: string) => {
    if (!group) return;
    setBusy(true);
    setError(null);
    try {
      const res = await cloudPull(remoteId, group);
      if (res.status === "downloaded") {
        setNotice(t("cloud.pulled", { file: res.localId }));
        loadExtra();
      }
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const profile = status.profile;
  const pendingDocs = pendingLegalConsents(consents, status.policy?.legalVersions);

  return (
    <>
      {error && <div className="cloud-bar-err">{error}</div>}
      {notice && <div className="cloud-bar-note">{notice}</div>}

      {!status.signedIn ? (
        <div className="cloud-section">
          <h3>{t("account.signInTitle")}</h3>
          <p>{t("account.signInDesc")}</p>
          <div className="cloud-providers">
            <Sk size="sm" icon="discord" disabled={busy} onClick={() => void signIn("discord")}>
              {t("account.signInDiscord")}
            </Sk>
            <Sk size="sm" icon="globe" disabled={busy} onClick={() => void signIn("google")}>
              {t("account.signInGoogle")}
            </Sk>
            <Sk size="sm" icon="lock" disabled={busy} onClick={() => void signIn("password")}>
              {t("account.signInEmail")}
            </Sk>
          </div>
        </div>
      ) : (
        <>
          {pendingDocs.length > 0 && (
            <div className="cloud-section cloud-legal-banner" role="region" aria-label={t("account.legal.title")}>
              <h3 aria-level={2}>{t("account.legal.title")}</h3>
              <p>{t("account.legal.desc")}</p>
              <div className="cloud-legal-list">
                {pendingDocs.map((doc) => (
                  <div key={doc.kind} className="cloud-legal-row">
                    <div className="cloud-legal-info">
                      <span>{t(`account.legal.docs.${doc.kind}`)}</span>
                      <Tag tone="warn">{doc.requiredVersion}</Tag>
                    </div>
                    <div className="cloud-legal-actions">
                      <Sk size="sm" icon="news" disabled={busy} onClick={() => void openLegal(doc.kind)}>
                        {t("account.legal.readDoc")}
                      </Sk>
                      <Sk size="sm" on icon="check" disabled={busy} onClick={() => void acceptLegal(doc.kind, doc.requiredVersion)}>
                        {t("account.legal.accept")}
                      </Sk>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          <div className="cloud-section">
            <h3>{t("account.profileTitle")}</h3>
            <dl className="cloud-kv">
              <dt>{t("account.emailLabel")}</dt>
              <dd>
                {profile ? (profile.email ?? <span className="cloud-muted">{t("account.noEmail")}</span>) : "—"}
                {profile?.email && (
                  <>
                    {" "}
                    <Tag tone={profile.emailVerified ? "ok" : "warn"}>
                      {t(profile.emailVerified ? "account.verified" : "account.unverified")}
                    </Tag>
                  </>
                )}
              </dd>
              <dt>{t("account.methodsLabel")}</dt>
              <dd>
                {profile?.signInMethods.length
                  ? profile.signInMethods.map((m) => t(`account.methods.${m}`, { defaultValue: m })).join(" · ")
                  : "—"}
              </dd>
              <dt>{t("account.twoFactorLabel")}</dt>
              <dd>
                <Tag tone={profile?.totpEnabled ? "ok" : "neutral"}>
                  {t(profile?.totpEnabled ? "account.twoFactorOn" : "account.twoFactorOff")}
                </Tag>
                {profile && !profile.totpEnabled && !totpSetup && (
                  <div className="cloud-totp">
                    <div className="cloud-muted">{t("account.twoFactorHint")}</div>
                    {profile.signInMethods.includes("password") && (
                      <input type="password" className="field sm" autoComplete="current-password" placeholder={t("account.deletePassword")}
                        value={totpPw} onChange={(e) => setTotpPw(e.target.value)} />
                    )}
                    <Sk size="sm" disabled={busy} onClick={() => void startTotp()}>{t("account.twoFactor.start")}</Sk>
                  </div>
                )}
                {totpSetup && (
                  <form className="cloud-totp" onSubmit={(e) => void confirmTotp(e)}>
                    <div>{t("account.twoFactor.scan")}</div>
                    <div className="cloud-qr" dangerouslySetInnerHTML={{ __html: totpSetup.qrSvg }} />
                    <div className="cloud-muted">{t("account.twoFactor.orKey")} <code className="cloud-code">{totpSetup.secret}</code></div>
                    <input className="field sm" inputMode="numeric" autoComplete="one-time-code" maxLength={8} placeholder={t("account.twoFactor.codePh")}
                      value={totpCode} onChange={(e) => setTotpCode(e.target.value)} />
                    <div style={{ display: "flex", gap: 8 }}>
                      <Sk size="sm" disabled={busy || totpCode.trim().length < 6} type="submit">{t("account.twoFactor.confirm")}</Sk>
                      <Sk size="sm" disabled={busy} onClick={() => { setTotpSetup(null); setTotpCode(""); }}>{t("account.twoFactor.cancel")}</Sk>
                    </div>
                  </form>
                )}
                {recovery && (
                  <div className="cloud-totp">
                    <div>{t("account.twoFactor.recovery")}</div>
                    <code className="cloud-code cloud-recovery">{recovery.join("\n")}</code>
                    <Sk size="sm" onClick={() => void navigator.clipboard?.writeText(recovery.join("\n"))}>{t("account.twoFactor.copy")}</Sk>
                    <Sk size="sm" onClick={() => setRecovery(null)}>{t("account.twoFactor.done")}</Sk>
                  </div>
                )}
              </dd>
            </dl>
            {status.offline && <p style={{ marginTop: 8 }}>{t("account.offlineCached")}</p>}
            {profile?.deletionScheduledFor && (
              <div className="cloud-bar-err" style={{ marginTop: 10 }}>
                <div>{t("account.pendingDeletionBanner", { date: formatDate(profile.deletionScheduledFor, i18n.language) })}</div>
                <div style={{ marginTop: 6 }}>
                  <Sk size="sm" disabled={busy} onClick={() => void cancelDeletion()}>
                    {t("account.cancelDeletion")}
                  </Sk>
                </div>
              </div>
            )}
            {profile && !profile.ageDeclared && (
              <form onSubmit={(e) => void submitAge(e)} style={{ marginTop: 10, display: "flex", gap: 8, alignItems: "flex-end" }}>
                <label className="cloud-field-label" style={{ flex: 1 }}>
                  <span>{t("account.birthYearLabel")}</span>
                  <input
                    className="field sm"
                    inputMode="numeric"
                    maxLength={4}
                    placeholder="2005"
                    value={birthYear}
                    onChange={(e) => setBirthYear(e.target.value)}
                  />
                </label>
                <Sk size="sm" type="submit" disabled={busy}>
                  {t("account.saveBirthYear")}
                </Sk>
              </form>
            )}
            <div style={{ marginTop: 10, display: "flex", gap: 8, flexWrap: "wrap" }}>
              <Sk size="sm" disabled={busy} onClick={() => void logout()}>
                {t("account.signOut")}
              </Sk>
            </div>
          </div>

          {!sanctions && sanctionsError && (
            <div className="cloud-section cloud-sanctions" role="region" aria-label={t("account.sanctions.title")}>
              <h3>{t("account.sanctions.title")}</h3>
              <p className="cloud-muted">{sanctionsError}</p>
            </div>
          )}
          {sanctions && (
            <div className="cloud-section cloud-sanctions" role="region" aria-label={t("account.sanctions.title")}>
              <h3>{t("account.sanctions.title")}</h3>
              {sanctions.length === 0 && <p className="cloud-muted">{t("account.sanctions.none")}</p>}
              <div className="cloud-sanctions-list">
                {sanctions.map((s) => {
                  const state = sanctionLifecycleState(s);
                  const stateCls = state === "active" ? "err" : state === "revoked" ? "ok" : "warn";
                  const appealCls =
                    s.appealStatus === "overturned"
                      ? "ok"
                      : s.appealStatus === "upheld"
                        ? "err"
                        : s.appealStatus === "pending"
                          ? "warn"
                          : "";
                  const appealable = canAppealSanction(s);
                  const reason = sanctionReason(s);
                  const remaining = sanctionRemaining(s, Date.now());
                  return (
                    <div key={s.id} className={`cloud-sanction${state === "active" ? " is-active" : ""}`}>
                      <div className="cloud-sanction-head">
                        <Tag>{t(`account.sanctions.kinds.${s.kind}`, { defaultValue: s.kind })}</Tag>
                        <Tag tone={toneOf(stateCls)}>{t(`account.sanctions.state.${state}`)}</Tag>
                        <Tag tone={toneOf(appealCls)}>
                          {t(`account.sanctions.appealState.${s.appealStatus}`, { defaultValue: s.appealStatus })}
                        </Tag>
                      </div>
                      {reason ? (
                        <div className="cloud-sanction-reason">{t(reason.key, reason.values)}</div>
                      ) : (
                        s.reasonText && <div className="cloud-sanction-reason">{s.reasonText}</div>
                      )}
                      <div className="cloud-sanction-meta">
                        <span>{t("account.sanctions.issuedAt", { date: formatDate(s.issuedAt, i18n.language) })}</span>
                        <span>
                          {s.expiresAt
                            ? t("account.sanctions.expiresAt", { date: formatDate(s.expiresAt, i18n.language) })
                            : t("account.sanctions.permanent")}
                        </span>
                        {remaining && (
                          <span>
                            {remaining.hours > 0
                              ? t("account.sanctions.remainingHours", remaining)
                              : t("account.sanctions.remainingMinutes", remaining)}
                          </span>
                        )}
                        {s.revokedAt && (
                          <span>{t("account.sanctions.revokedAt", { date: formatDate(s.revokedAt, i18n.language) })}</span>
                        )}
                      </div>
                      {s.appealText && (
                        <div className="cloud-sanction-box">
                          <small>
                            {t("account.sanctions.yourAppeal")}
                            {s.appealedAt ? ` · ${formatDate(s.appealedAt, i18n.language)}` : ""}
                          </small>
                          <p>{s.appealText}</p>
                        </div>
                      )}
                      {s.decidedNote && (
                        <div className="cloud-sanction-box">
                          <small>
                            {t("account.sanctions.decisionNote")}
                            {s.decidedAt ? ` · ${formatDate(s.decidedAt, i18n.language)}` : ""}
                          </small>
                          <p>{s.decidedNote}</p>
                        </div>
                      )}
                      {appealable && (
                        appealTarget === s.id ? (
                          <form className="cloud-appeal-form" onSubmit={(e) => void submitAppeal(e, s.id)}>
                            <label className="cloud-field-label">
                              <span>{t("account.sanctions.appealLabel")}</span>
                              <textarea
                                className="field cloud-appeal-input"
                                rows={3}
                                maxLength={2000}
                                placeholder={t("account.sanctions.appealPlaceholder")}
                                value={appealDraft}
                                onChange={(e) => setAppealDraft(e.target.value)}
                              />
                            </label>
                            <div className="cloud-appeal-actions">
                              <Sk size="sm" on type="submit" disabled={busy || !appealDraft.trim()}>
                                {t("account.sanctions.appealSubmit")}
                              </Sk>
                              <Sk
                                size="sm"
                                type="button"
                                disabled={busy}
                                onClick={() => { setAppealTarget(null); setAppealDraft(""); }}
                              >
                                {t("app.cancel")}
                              </Sk>
                            </div>
                          </form>
                        ) : (
                          <div>
                            <Sk
                              size="sm"
                              icon="pen"
                              disabled={busy}
                              onClick={() => { setAppealTarget(s.id); setAppealDraft(""); setError(null); }}
                            >
                              {t("account.sanctions.appealOpen")}
                            </Sk>
                          </div>
                        )
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {overview && overview.saves.some((s) => s.status === "remote_only") && (
            <div className="cloud-section">
              <h3>{t("cloud.availableToDownload")}</h3>
              <div className="cloud-devices">
                {overview.saves
                  .filter((s) => s.status === "remote_only")
                  .map((s) => (
                    <div key={s.id} className="cloud-device">
                      <Icon name="save" />
                      <div className="cloud-device-tx">
                        <b>{s.label || s.summary?.player || s.id.slice(0, 8)}</b>
                        <small>
                          {s.summary ? `${s.summary.team} · Lv.${s.summary.level}` : formatDate(s.headCreatedAt, i18n.language)}
                        </small>
                      </div>
                      <Sk size="sm" icon="import" disabled={busy} onClick={() => void pullRemoteFromModal(s.id)}>
                        {t("cloud.download")}
                      </Sk>
                    </div>
                  ))}
              </div>
            </div>
          )}

          {devices && devices.length > 0 && (
            <div className="cloud-section">
              <h3>{t("account.devicesTitle")}</h3>
              <div className="cloud-devices">
                {devices.map((d) => (
                  <div key={d.id} className="cloud-device">
                    <Icon name="monitor" />
                    <div className="cloud-device-tx">
                      <b>
                        {d.name}{" "}
                        {d.current && <Tag tone="ok">{t("account.currentDevice")}</Tag>}
                      </b>
                      <small>
                        {d.platform} · {formatDate(d.lastSeenAt, i18n.language)}
                      </small>
                    </div>
                    {!d.current && (
                      <Sk size="sm" disabled={busy} onClick={() => void revokeDevice(d.id)}>
                        {t("account.revokeDevice")}
                      </Sk>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Discreet account deletion buried in a collapsible privacy section (decision 0011). */}
          <details className="cloud-section cloud-danger">
            <summary>{t("account.privacySummary")}</summary>
            <form className="cloud-danger-body" onSubmit={(e) => void submitDelete(e)}>
              <p>{t("account.deleteWarning")}</p>
              <div className="cloud-form-row">
                <label className="cloud-field-label">
                  <span>{t("account.deletePassword")}</span>
                  <input
                    className="field sm"
                    type="password"
                    autoComplete="current-password"
                    value={delPassword}
                    onChange={(e) => setDelPassword(e.target.value)}
                  />
                </label>
                <label className="cloud-field-label">
                  <span>{t("account.deleteTotp")}</span>
                  <input
                    className="field sm"
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    value={delTotp}
                    onChange={(e) => setDelTotp(e.target.value)}
                  />
                </label>
              </div>
              <label className="cloud-check">
                <input
                  type="checkbox"
                  checked={delConfirm}
                  onChange={(e) => setDelConfirm(e.target.checked)}
                />
                <span>{t("account.deleteConfirmCheck")}</span>
              </label>
              <div>
                <Sk size="sm" red icon="trash" type="submit" disabled={busy || !delConfirm}>
                  {t("account.deleteButton")}
                </Sk>
              </div>
            </form>
          </details>
        </>
      )}
    </>
  );
}

// ---------- Account modal ----------

function AccountModal({
  status,
  game,
  onClose,
  onRefresh,
}: {
  status: AccountStatus;
  game: Game;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Portal onClose={onClose}>
      <div className="vp modal confirm cloud-modal" role="dialog" aria-modal="true" aria-label={t("account.title")}>
        <div className="hd">
          <h2>{t("account.title")}</h2>
        </div>
        <div className="bd">
          <AccountPanel status={status} game={game} onRefresh={onRefresh} />
        </div>
        <div className="ft">
          <Sk size="lg" onClick={onClose}>
            {t("app.close")}
          </Sk>
        </div>
      </div>
    </Portal>
  );
}

// ---------- Settings > Account section (strictly gated behind IE_SERVER_URL) ----------

export function AccountSettingsSection({
  status,
  game,
  onRefresh,
}: {
  status: AccountStatus | null;
  game?: Game;
  onRefresh: () => void;
}) {
  if (!status?.configured) return null;
  return (
    <div className="cloud-settings-stack">
      <AccountPanel status={status} game={game} onRefresh={onRefresh} />
    </div>
  );
}

// ---------- 3-way Conflict Resolution modal ----------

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

function ConflictModal({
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
  const { t, i18n } = useTranslation();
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
            <div className="conflict-card">
              <h4>{t("cloud.conflictLocal")}</h4>
              <SummaryLines summary={conflict.localSummary} />
              <small>{t("cloud.conflictModifiedAt", { date: formatDate(conflict.localModified, i18n.language) })}</small>
              <div className="conflict-sha">SHA-256: {conflict.localSha256.slice(0, 12)}…</div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {conflict.localMarks.modified && <Tag tone="warn">{t("cloud.markModified")}</Tag>}
                {conflict.localMarks.imported && <Tag tone="warn">{t("cloud.markImported")}</Tag>}
              </div>
            </div>
            <div className="conflict-card">
              <h4>{t("cloud.conflictRemote")}</h4>
              <SummaryLines summary={conflict.remoteSummary} />
              <small>{t("cloud.conflictModifiedAt", { date: formatDate(conflict.remoteModified, i18n.language) })}</small>
              <div className="conflict-sha">
                v{conflict.remoteSeq} · SHA-256: {conflict.remoteSha256.slice(0, 12)}…
              </div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {conflict.remoteMarks.modified && <Tag tone="warn">{t("cloud.markModified")}</Tag>}
                {conflict.remoteMarks.imported && <Tag tone="warn">{t("cloud.markImported")}</Tag>}
              </div>
            </div>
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

// ---------- IE1 Online Multiplayer modal (strictly separate from Solo) ----------


function formatTradeOffer(offer: unknown, t: TFunction): string {
  const s = summarizeTradeOffer(offer);
  if (s.items === 0) return t("online.social.tradeOfferNone");
  return t("online.social.tradeItems", { count: s.items, qty: s.totalQty });
}

type OnlinePlayPhase = "idle" | "checking" | "queued" | "playing";

/** How often the window asks again while the server is full (the place is kept meanwhile). */
const ONLINE_QUEUE_RETRY_MS = 5000;

/** The pages of the Multiplayer side (App.tsx): each one is a part of the same online hub, so the
 *  queue, the game started online and the save sent back keep going from one page to the next. */
export type OnlineSection = "play" | "profile" | "friends" | "club" | "matches";

/** The Multiplayer side's content (IE1 Online): one mounted hub, the page shown by `section`. */
export function OnlineHub({
  game,
  onlineGame = "ie1",
  details,
  status,
  section,
  onAccount,
}: {
  game: Game;
  /** The online game of the side (IE1 or IE2); the account calls are already set to it. */
  onlineGame?: OnlineGame;
  /** What this game offers online (looks, PvP, avatars); IE1's full set when absent. */
  details?: OnlineGameDetails;
  status: AccountStatus;
  section: OnlineSection;
  /** Opens the Account page (age, e-mail). */
  onAccount: () => void;
}) {
  const { t, i18n } = useTranslation();
  const mounted = useRef(true);
  const [server, setServer] = useState<OnlineServerStatus | null>(null);
  const [character, setCharacter] = useState<OnlineCharacter | null | undefined>(undefined);
  // « Play online »: one action that does every step (checks, queue, ticket, game).
  const [playPhase, setPlayPhase] = useState<OnlinePlayPhase>("idle");
  const [playQueue, setPlayQueue] = useState<OnlinePlayState | null>(null);
  const [playError, setPlayError] = useState<string | null>(null);
  const [playNote, setPlayNote] = useState<string | null>(null);
  // The online save during the session: sent each time the game saves (at most every 3 minutes).
  const [saveProgress, setSaveProgress] = useState<OnlineSaveProgress | null>(null);
  const queueTimer = useRef<number | null>(null);
  const [liveMatches, setLiveMatches] = useState<OnlineLiveMatches | null>(null);
  const [leaderboard, setLeaderboard] = useState<OnlineLeaderboard | null>(null);
  const [myMatches, setMyMatches] = useState<OnlineMyMatches | null>(null);
  const [friends, setFriends] = useState<OnlineFriends | null>(null);
  const [club, setClub] = useState<OnlineClub | null>(null);
  const [trades, setTrades] = useState<OnlineTradeReceipt[] | null>(null);
  const [coopMilestones, setCoopMilestones] = useState<OnlineCoopMilestone[] | null>(null);
  const [liveOpen, setLiveOpen] = useState(true);
  const [pvpBusy, setPvpBusy] = useState<"live" | "leaderboard" | "history" | null>(null);
  const [pvpError, setPvpError] = useState<string | null>(null);
  const [socialBusy, setSocialBusy] = useState<"friends" | "club" | null>(null);
  const [socialError, setSocialError] = useState<string | null>(null);
  const [socialNotice, setSocialNotice] = useState<string | null>(null);
  const [friendInput, setFriendInput] = useState("");
  const [clubName, setClubName] = useState("");
  const [clubTag, setClubTag] = useState("");
  const [joinClubId, setJoinClubId] = useState("");
  const [confirmLeaveClub, setConfirmLeaveClub] = useState(false);
  const [charName, setCharName] = useState("");
  const [teamName, setTeamName] = useState("");
  const [newLook, setNewLook] = useState<number>(DEFAULT_LOOK);
  const [lookOpen, setLookOpen] = useState(false);
  const [lookDraft, setLookDraft] = useState<number>(DEFAULT_LOOK);
  const [lookBusy, setLookBusy] = useState(false);
  const [lookNote, setLookNote] = useState<string | null>(null);
  const [avatarOpen, setAvatarOpen] = useState(false);
  const [avatarBusy, setAvatarBusy] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const lookName = useLookName();
  // IE2 has PvP, several looks and avatars only when the server says so (roadmap 5.8).
  const pvp = details?.pvp ?? onlineGame === "ie1";
  const hasAvatar = details?.avatar ?? onlineGame === "ie1";
  const oneLook = (details?.looks.length ?? (onlineGame === "ie1" ? 2 : 1)) <= 1;
  // Feu ↔ Glace: one game, one world; the launcher warns before playing (never blocks), unless
  // the player ticked « Don't show this message again » (Settings › Advanced turns it back on).
  const [editionAsk, setEditionAsk] = useState(false);
  const [editionDontAsk, setEditionDontAsk] = useState(false);
  const editionName = (code: string) => {
    const v = versionText(t, code);
    return [v.game, v.region].filter(Boolean).join(" — ") || code;
  };
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const loadSocialForCharacter = useCallback(async () => {
    const [fr, myClub, myTrades, myCoop] = await Promise.all([
      onlineFriends().catch(() => null),
      onlineMyClub().catch(() => null),
      onlineMyTrades().catch(() => null),
      onlineMyCoopMilestones().catch(() => null),
    ]);
    if (!mounted.current) return;
    setFriends(fr);
    setClub(myClub);
    setTrades(myTrades);
    setCoopMilestones(myCoop);
  }, []);

  const loadAll = useCallback(async () => {
    if (!status.configured) return;
    setError(null);
    setPvpError(null);
    setSocialError(null);
    try {
      const [st, live, lb] = await Promise.all([
        onlineStatus(),
        pvp ? onlineLiveMatches().catch(() => null) : Promise.resolve(null),
        pvp ? onlineLeaderboard().catch(() => null) : Promise.resolve(null),
      ]);
      if (!mounted.current) return;
      setServer(st);
      setLiveMatches(live);
      setLeaderboard(lb);
      if (status.signedIn) {
        const ch = await onlineCharacterMe().catch(() => null);
        if (!mounted.current) return;
        setCharacter(ch);
        if (ch) {
          const [mine] = await Promise.all([
            pvp ? onlineMyMatches().catch(() => null) : Promise.resolve(null),
            loadSocialForCharacter(),
          ]);
          if (mounted.current) setMyMatches(mine);
        } else {
          setMyMatches(null);
          setFriends(null);
          setClub(null);
          setTrades(null);
          setCoopMilestones(null);
        }
      } else {
        setCharacter(null);
        setMyMatches(null);
        setFriends(null);
        setClub(null);
        setTrades(null);
        setCoopMilestones(null);
      }
    } catch (e) {
      if (mounted.current) setError(cloudErrorText(e, t));
    }
  }, [status.configured, status.signedIn, loadSocialForCharacter, pvp, t]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const refreshLive = async () => {
    setPvpBusy("live");
    setPvpError(null);
    try {
      const live = await onlineLiveMatches();
      if (mounted.current) setLiveMatches(live);
    } catch (e) {
      if (mounted.current) setPvpError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setPvpBusy(null);
    }
  };

  const refreshLeaderboard = async () => {
    setPvpBusy("leaderboard");
    setPvpError(null);
    try {
      const lb = await onlineLeaderboard();
      if (mounted.current) setLeaderboard(lb);
    } catch (e) {
      if (mounted.current) setPvpError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setPvpBusy(null);
    }
  };

  const refreshMyMatches = async () => {
    if (!status.signedIn || !character) return;
    setPvpBusy("history");
    setPvpError(null);
    try {
      const mine = await onlineMyMatches();
      if (mounted.current) setMyMatches(mine);
    } catch (e) {
      if (mounted.current) setPvpError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setPvpBusy(null);
    }
  };

  const refreshFriends = async () => {
    if (!status.signedIn || !character) return;
    setSocialBusy("friends");
    setSocialError(null);
    try {
      const fr = await onlineFriends();
      if (mounted.current) setFriends(fr);
    } catch (e) {
      if (mounted.current) setSocialError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const submitFriendRequest = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!status.signedIn || !character) return;
    setSocialBusy("friends");
    setSocialError(null);
    setSocialNotice(null);
    try {
      const receipt = await onlineSendFriendRequest({ targetName: friendInput });
      if (!mounted.current) return;
      setFriendInput("");
      setSocialNotice(t("online.social.requestSentNotice", { name: receipt.targetName }));
      const fr = await onlineFriends().catch(() => friends);
      if (mounted.current) setFriends(fr);
    } catch (err) {
      if (mounted.current) setSocialError(cloudErrorText(err, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const acceptFriend = async (friendshipId: string) => {
    if (!status.signedIn || !character) return;
    setSocialBusy("friends");
    setSocialError(null);
    setSocialNotice(null);
    try {
      await onlineAcceptFriendRequest(friendshipId);
      if (!mounted.current) return;
      setSocialNotice(t("online.social.requestAcceptedNotice"));
      const fr = await onlineFriends().catch(() => friends);
      if (mounted.current) setFriends(fr);
    } catch (e) {
      if (mounted.current) setSocialError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const removeFriend = async (id: string) => {
    if (!status.signedIn || !character) return;
    setSocialBusy("friends");
    setSocialError(null);
    setSocialNotice(null);
    try {
      await onlineRemoveFriend(id);
      if (!mounted.current) return;
      setSocialNotice(t("online.social.friendRemovedNotice"));
      const fr = await onlineFriends().catch(() => friends);
      if (mounted.current) setFriends(fr);
    } catch (e) {
      if (mounted.current) setSocialError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const refreshClub = async () => {
    if (!status.signedIn || !character) return;
    setSocialBusy("club");
    setSocialError(null);
    try {
      const c = await onlineMyClub();
      if (mounted.current) {
        setClub(c);
        setConfirmLeaveClub(false);
      }
    } catch (e) {
      if (mounted.current) setSocialError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const submitCreateClub = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!status.signedIn || !character) return;
    setSocialBusy("club");
    setSocialError(null);
    setSocialNotice(null);
    try {
      const created = await onlineCreateClub(clubName, clubTag);
      if (!mounted.current) return;
      setClub(created);
      setClubName("");
      setClubTag("");
      setConfirmLeaveClub(false);
      setSocialNotice(t("online.social.clubCreatedNotice", { name: created.name, tag: created.tag }));
      onlineMyClub()
        .then((full) => {
          if (mounted.current && full) setClub(full);
        })
        .catch(() => {});
    } catch (err) {
      if (mounted.current) setSocialError(cloudErrorText(err, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const submitJoinClub = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!status.signedIn || !character) return;
    setSocialBusy("club");
    setSocialError(null);
    setSocialNotice(null);
    try {
      const joined = await onlineJoinClub(joinClubId);
      if (!mounted.current) return;
      setJoinClubId("");
      setConfirmLeaveClub(false);
      setSocialNotice(t("online.social.clubJoinedNotice", { name: joined.name, tag: joined.tag }));
      const full = await onlineMyClub().catch(() => null);
      if (mounted.current) setClub(full);
    } catch (err) {
      if (mounted.current) setSocialError(cloudErrorText(err, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const runLeaveClub = async () => {
    if (!status.signedIn || !character) return;
    setSocialBusy("club");
    setSocialError(null);
    setSocialNotice(null);
    try {
      const res = await onlineLeaveClub();
      if (!mounted.current) return;
      setClub(null);
      setConfirmLeaveClub(false);
      setSocialNotice(
        t(res.status === "disbanded" ? "online.social.clubDisbandedNotice" : "online.social.clubLeftNotice"),
      );
    } catch (e) {
      if (mounted.current) setSocialError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setSocialBusy(null);
    }
  };

  const copyClubId = async (clubId: string) => {
    try {
      await navigator.clipboard?.writeText(clubId);
      if (mounted.current) setSocialNotice(t("online.social.clubIdCopied"));
    } catch {
      /* clipboard may be unavailable in restricted contexts */
    }
  };

  const createChar = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const created = await onlineCreateCharacter(game.id, charName, teamName, oneLook ? DEFAULT_LOOK : newLook);
      if (!mounted.current) return;
      setCharacter(created);
      setCharName("");
      setTeamName("");
      if (pvp) onlineMyMatches()
        .then((mine) => {
          if (mounted.current) setMyMatches(mine);
        })
        .catch(() => {});
      void loadSocialForCharacter();
    } catch (err) {
      if (mounted.current) setError(cloudErrorText(err, t));
    } finally {
      if (mounted.current) setBusy(false);
    }
  };

  // The made-to-measure character (null removes it: the look is drawn again).
  const saveAvatar = async (a: OnlineAvatar | null) => {
    if (!character) return;
    setAvatarBusy(true);
    setLookNote(null);
    setError(null);
    try {
      const avatar = await onlineSetAvatar(a);
      if (!mounted.current) return;
      setCharacter({ ...character, avatar });
      setAvatarOpen(false);
      setLookNote(t(avatar ? "online.avatar.saved" : "online.avatar.removed"));
    } catch (e) {
      if (mounted.current) setError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setAvatarBusy(false);
    }
  };

  const saveLook = async () => {
    if (!character) return;
    setLookBusy(true);
    setLookNote(null);
    setError(null);
    try {
      const look = await onlineSetLook(lookDraft);
      if (!mounted.current) return;
      setCharacter({ ...character, look });
      setLookOpen(false);
      setLookNote(t("online.look.saved"));
    } catch (e) {
      if (mounted.current) setError(cloudErrorText(e, t));
    } finally {
      if (mounted.current) setLookBusy(false);
    }
  };

  // The server line on Home stays current while the page is shown (every 30 s).
  useEffect(() => {
    if (section !== "play" || !status.configured) return;
    const id = window.setInterval(() => {
      onlineStatus().then((st) => { if (mounted.current) setServer(st); }).catch(() => { if (mounted.current) setServer(null); });
    }, 30_000);
    return () => window.clearInterval(id);
  }, [section, status.configured]);

  const stopQueueTimer = () => {
    if (queueTimer.current !== null) {
      window.clearTimeout(queueTimer.current);
      queueTimer.current = null;
    }
  };

  // Each attempt asks the launcher to do everything; while the server is full it answers with
  // the place in the queue and the window simply asks again a few seconds later.
  const attemptPlay = async (first: boolean) => {
    stopQueueTimer();
    if (first) {
      setPlayError(null);
      setPlayNote(null);
      setPlayPhase("checking");
    }
    try {
      const res = await onlinePlay();
      if (!mounted.current) return;
      if (res.status === "queued") {
        setPlayQueue(res);
        setPlayPhase("queued");
        queueTimer.current = window.setTimeout(() => void attemptPlay(false), ONLINE_QUEUE_RETRY_MS);
      } else {
        setPlayQueue(null);
        setPlayPhase("playing");
        window.dispatchEvent(new Event(GAME_STARTED));
      }
    } catch (e) {
      if (!mounted.current) return;
      setPlayQueue(null);
      setPlayPhase("idle");
      setPlayError(cloudErrorText(e, t));
    }
  };

  // « Play online »: the other IE2 edition than the character's asks first (Feu ↔ Glace).
  const startPlay = async () => {
    if (character && isOtherIe2Edition(game.id, character.cartridge)) {
      const warn = await launcherSettings().then((c) => c.warnOtherVersion !== false).catch(() => true);
      if (!mounted.current) return;
      if (warn) {
        setEditionDontAsk(false);
        setEditionAsk(true);
        return;
      }
    }
    void attemptPlay(true);
  };

  const playOtherEdition = () => {
    setEditionAsk(false);
    if (editionDontAsk) {
      launcherSettings().then((c) => setLauncherSettings({ ...c, warnOtherVersion: false })).catch(() => {});
    }
    void attemptPlay(true);
  };

  const cancelQueue = async () => {
    stopQueueTimer();
    setPlayPhase("idle");
    setPlayQueue(null);
    setPlayNote(t("online.play.leftQueue"));
    await onlineQueueLeave().catch(() => {});
  };

  // Leaving the window while waiting gives the place back.
  useEffect(() => () => {
    if (queueTimer.current !== null) {
      window.clearTimeout(queueTimer.current);
      queueTimer.current = null;
      void onlineQueueLeave().catch(() => {});
    }
  }, []);

  // After an online session the launcher sends the save back and says how it went.
  useEffect(() => {
    if (!inTauri) return;
    let off: (() => void) | null = null;
    let alive = true;
    void listen<OnlineSaveSynced>("online-save-synced", (ev) => {
      if (!mounted.current) return;
      setPlayPhase("idle");
      const r = ev.payload;
      if (!r.ok && r.retryInSecs) {
        setPlayError(t("online.play.saveRetry", { seconds: r.retryInSecs }));
        return;
      }
      if (r.ok && !r.unchanged) setPlayNote(t("online.play.saved"));
      else if (!r.ok) setPlayError(t("online.play.saveFailed", { error: cloudErrorText(r.error ?? "", t) }));
      void onlineCharacterMe().then((ch) => { if (mounted.current) setCharacter(ch); }).catch(() => {});
    })
      .then((f) => { if (alive) off = f; else f(); })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, [t]);


  // The online save sent while the game runs (signal written by the game at each save).
  useEffect(() => {
    if (!inTauri) return;
    let off: (() => void) | null = null;
    let alive = true;
    void onlineSaveProgress().then((p) => { if (alive && mounted.current) setSaveProgress(p); }).catch(() => {});
    void listen<OnlineSaveProgress>("online-save-progress", (ev) => {
      if (!mounted.current) return;
      setSaveProgress(ev.payload);
      if (ev.payload.state === "uploaded") {
        void onlineCharacterMe().then((ch) => { if (mounted.current) setCharacter(ch); }).catch(() => {});
      }
    })
      .then((f) => { if (alive) off = f; else f(); })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  if (!status.configured) return null;

  const hasCharacter = Boolean(status.signedIn && character);
  const sortedFriends = friends ? sortOnlineFriends(friends.friends) : [];
  const onlineFriendsCount = sortedFriends.filter((f) => f.online).length;
  const incomingCount = friends?.incomingRequests.length ?? 0;

  // No character yet: every page that needs one shows how to make it (or waits for the answer).
  const gate = !status.signedIn ? null : character === undefined ? (
    <div className="cloud-section"><p className="cloud-muted">{t("multi.loading")}</p></div>
  ) : character === null ? (
    <form className="cloud-section mp-create" onSubmit={(e) => void createChar(e)}>
      <h3>{t("online.createCharacterTitle")}</h3>
      <p>{t("online.createCharacterDesc")}</p>
      <div className="cloud-form-row">
        <label className="cloud-field-label">
          <span>{t("online.characterName")}</span>
          <input className="field sm" required maxLength={24} value={charName} onChange={(e) => setCharName(e.target.value)} />
        </label>
        <label className="cloud-field-label">
          <span>{t("online.teamName")}</span>
          <input className="field sm" required maxLength={24} value={teamName} onChange={(e) => setTeamName(e.target.value)} />
        </label>
      </div>
      {oneLook ? (
        <p className="cloud-muted">{t("online.ie2.oneLook")}</p>
      ) : (
        <div className="mp-look">
          <span className="cloud-field-label"><span>{t("online.look.title")}</span></span>
          <LookPicker value={newLook} looks={details?.looks} disabled={busy} onPick={setNewLook} />
          <p className="cloud-muted">{t("online.look.hint")}</p>
        </div>
      )}
      <div>
        <Sk size="lg" on icon="jersey" type="submit" disabled={busy || !charName.trim() || !teamName.trim()}>
          {t("online.createCharacterButton")}
        </Sk>
      </div>
    </form>
  ) : null;

  const summary = (character?.save?.summary ?? {}) as Record<string, unknown>;
  const num = (k: string) => (typeof summary[k] === "number" ? (summary[k] as number) : null);
  const frames = num("play_frames");
  const blocker = character ? onlinePlayBlocker(status.profile, game.id, character.cartridge) : null;
  const waitMinutes = playQueue?.estimatedWaitSecs ? Math.max(1, Math.round(playQueue.estimatedWaitSecs / 60)) : null;
  const saveFailing = !!saveProgress && (saveProgress.stopped || saveProgress.state === "error");
  const played = myMatches ? myMatches.rating.wins + myMatches.rating.draws + myMatches.rating.losses : 0;

  return (
    <div className="mp-hub">
      {error && <div className="cloud-bar-err">{error}</div>}

      {section === "play" && (gate ?? (character && (
        <>
          <div className="cloud-section mp-hero">
            <div className="mp-hero-who">
              <b className="mp-hero-name">{character.name}</b>
              <div className="mp-hero-meta">
                <span>{character.teamName}</span>
                {!oneLook && <Tag tone="info" title={t("online.look.title")}>{lookName(character.look)}</Tag>}
                <CartLabel code={character.cartridge} />
              </div>
              {friends && (onlineFriendsCount > 0 || incomingCount > 0) && (
                <div className="mp-hero-social">
                  {onlineFriendsCount > 0 && <Tag tone="ok">{t("multi.play.friendsOnline", { count: onlineFriendsCount })}</Tag>}
                  {incomingCount > 0 && <Tag tone="warn">{t("multi.play.requests", { count: incomingCount })}</Tag>}
                </div>
              )}
            </div>
            <div className="mp-hero-play">
              {playPhase === "queued" ? (
                <Sk size="lg" onClick={() => void cancelQueue()}>{t("online.play.cancel")}</Sk>
              ) : (
                <Act
                  icon="bolt"
                  label={playPhase === "checking" ? t("multi.home.connecting") : playPhase === "playing" ? t("multi.home.playing") : playError ? t("online.play.retry") : t("online.play.button")}
                  busy={playPhase === "checking"}
                  disabled={blocker !== null || playPhase !== "idle" || server?.enabled === false}
                  onClick={() => void startPlay()}
                />
              )}
            </div>
          </div>
          <div className="mp-line" role="status">
            {server ? (
              <span className={`mp-dot${server.enabled ? " ok" : " off"}`}>
                {server.enabled
                  ? <>{t("multi.home.players", { count: server.onlinePlayers })}{server.queueLen > 0 && <> · {t("multi.home.waiting", { count: server.queueLen })}</>}</>
                  : t("multi.home.closed")}
              </span>
            ) : (
              <span className="mp-dot off">{t("multi.home.unreachable")}</span>
            )}
          </div>
          {blocker === "age" && <div className="cloud-bar-err">{t("online.play.needAge")} <Sk size="sm" icon="lock" onClick={onAccount}>{t("account.openAccount")}</Sk></div>}
          {blocker === "email" && <div className="cloud-bar-err">{t("online.play.needEmail")} <Sk size="sm" icon="lock" onClick={onAccount}>{t("account.openAccount")}</Sk></div>}
          {editionAsk && (
            <div className="cloud-bar-note mp-edition" role="alertdialog" aria-label={t("online.ie2.editionTitle")}>
              <b>{t("online.ie2.editionTitle")}</b>
              <p>{t("online.ie2.editionText", { character: editionName(character.cartridge), game: editionName(game.id) })}</p>
              <label className="dont-ask">
                <input type="checkbox" checked={editionDontAsk} onChange={(e) => setEditionDontAsk(e.target.checked)} />
                <span>{t("saves.dontAskAgain")}</span>
              </label>
              <div className="mp-look-actions">
                <Sk size="sm" on icon="bolt" onClick={playOtherEdition}>{t("saves.playAnyway")}</Sk>
                <Sk size="sm" onClick={() => setEditionAsk(false)}>{t("app.cancel")}</Sk>
              </div>
            </div>
          )}
          {blocker === "cartridge" && <div className="cloud-bar-err">{t("online.play.wrongGame", { character: versionText(t, character.cartridge).region, current: versionText(t, game.id).region })}</div>}
          {playPhase === "queued" && playQueue && (
            <div className="cloud-bar-note">
              {t("multi.home.queued", { position: playQueue.position ?? 1, total: playQueue.queueLen ?? playQueue.position ?? 1 })}
              {waitMinutes !== null && <> {t("online.play.queuedWait", { minutes: waitMinutes })}</>}
            </div>
          )}
          {playError && <div className="cloud-bar-err">{playError}</div>}
          {saveFailing && saveProgress?.error && <div className="cloud-bar-err">{cloudErrorText(saveProgress.error, t)}</div>}
          {playNote && playPhase === "idle" && <div className="cloud-bar-note">{playNote}</div>}
        </>
      )))}

      {section === "profile" && (gate ?? (character && (
        <>
          <div className="cloud-section mp-character">
            <div className="mp-character-head">
              <div>
                <b className="mp-hero-name">{character.name}</b>
                <div className="mp-hero-meta">
                  <span>{character.teamName}</span>
                  <CartLabel code={character.cartridge} />
                </div>
              </div>
              {character.createdAt && <small className="cloud-muted">{t("multi.profile.since")} {formatDate(character.createdAt, i18n.language)}</small>}
            </div>
            {oneLook ? (
              <p className="cloud-muted">{t("online.ie2.oneLook")}</p>
            ) : (
              <>
            <div className="mp-look">
              <div className="mp-look-head">
                <span>{t("online.look.title")}</span>
                <Tag tone="info" size="lg">{lookName(lookOpen ? lookDraft : character.look)}</Tag>
                {!lookOpen && (
                  <Sk size="sm" icon="jersey" onClick={() => { setLookDraft(character.look); setLookNote(null); setLookOpen(true); }}>
                    {t("online.look.change")}
                  </Sk>
                )}
              </div>
              {lookOpen && (
                <>
                  <LookPicker value={lookDraft} looks={character.looks} disabled={lookBusy} onPick={setLookDraft} />
                  <div className="mp-look-actions">
                    <Sk size="sm" on icon="check" disabled={lookBusy || lookDraft === character.look} onClick={() => void saveLook()}>{t("online.look.save")}</Sk>
                    <Sk size="sm" disabled={lookBusy} onClick={() => setLookOpen(false)}>{t("online.look.cancel")}</Sk>
                  </div>
                  <p className="cloud-muted">{t("online.look.hint")}</p>
                </>
              )}
              {lookNote && <div className="cloud-bar-note">{lookNote}</div>}
            </div>
              </>
            )}
            {hasAvatar && (
              <>
            <div className="mp-look mp-avatar">
              <div className="mp-look-head">
                <span>{t("online.avatar.title")}</span>
                {character.avatar && <Tag tone="ok" size="lg">{t("online.avatar.on")}</Tag>}
                {!avatarOpen && (
                  <Sk size="sm" icon="pen" onClick={() => { setLookNote(null); setAvatarOpen(true); }}>
                    {t(character.avatar ? "online.avatar.editAgain" : "online.avatar.edit")}
                  </Sk>
                )}
              </div>
              {avatarOpen ? (
                <AvatarEditor cartridge={character.cartridge} look={character.look} value={character.avatar} busy={avatarBusy}
                  onSave={(a) => void saveAvatar(a)} onRemove={() => void saveAvatar(null)} onCancel={() => setAvatarOpen(false)} />
              ) : (
                <div className="mp-avatar-summary">
                  {character.avatar && <AvatarBadge cartridge={character.cartridge} avatar={character.avatar} />}
                  <p className="cloud-muted">{t("online.avatar.intro")}</p>
                </div>
              )}
            </div>
              </>
            )}
          </div>

          <div className="cloud-section mp-save">
            <div className="pvp-head">
              <div className="pvp-head-title">
                <h3>{t("multi.save.title")}</h3>
                {saveProgress?.running && !saveFailing && <Tag tone="ok">{t("multi.save.live")}</Tag>}
                {saveFailing && <Tag tone="warn">{t("multi.save.session.stopped")}</Tag>}
              </div>
            </div>
            {character.save ? (
              <dl className="cloud-kv">
                <dt>{t("multi.save.lastUpload")}</dt>
                <dd title={formatDate(character.save.savedAt, i18n.language)}>{formatRelativeDate(character.save.savedAt, t, i18n.language)}</dd>
                {frames !== null && <><dt>{t("multi.save.playTime")}</dt><dd>{playTime(t, Math.floor(frames / 3600))}</dd></>}
                {num("chapter") !== null && <><dt>{t("multi.save.chapter")}</dt><dd>{num("chapter")}</dd></>}
                {num("level") !== null && <><dt>{t("multi.save.level")}</dt><dd>{num("level")}</dd></>}
                {num("members") !== null && <><dt>{t("multi.save.members")}</dt><dd>{num("members")}</dd></>}
              </dl>
            ) : (
              <p>{t("multi.save.noneDesc")}</p>
            )}
            {saveFailing && saveProgress?.error && <div className="cloud-bar-err">{cloudErrorText(saveProgress.error, t)}</div>}
            <p className="opt-note">{t("multi.save.rules")}</p>
          </div>

          {pvp && myMatches && played > 0 && (
            <div className="cloud-section pvp-rating" role="region" aria-label={t("online.pvp.ratingTitle")}>
              <div className="pvp-head">
                <h3>{t("online.pvp.ratingTitle")}</h3>
                <Tag>{t("online.pvp.seasonBadge", { season: myMatches.rating.season })}</Tag>
              </div>
              <dl className="cloud-kv">
                <dt>{t("online.pvp.elo")}</dt><dd>{myMatches.rating.elo}</dd>
                <dt>{t("online.pvp.record")}</dt>
                <dd>{t("online.pvp.wdlRecord", { wins: myMatches.rating.wins, draws: myMatches.rating.draws, losses: myMatches.rating.losses })}</dd>
              </dl>
            </div>
          )}

          {trades && trades.length > 0 && (
            <div className="cloud-section social-card" role="region" aria-label={t("online.social.tradesTitle")}>
              <div className="pvp-head"><div className="pvp-head-title"><h3>{t("online.social.tradesTitle")}</h3><Tag count>{trades.length}</Tag></div></div>
              <div className="pvp-history-list">
                {trades.map((tr) => (
                  <div key={tr.id} className="pvp-history-row">
                    <div className="pvp-history-top">
                      <div className="pvp-history-main">
                        <b className="pvp-opp-name">{t("online.social.tradeWith", { name: tr.partnerName })}</b>
                        {tr.partnerCartridge && <CartLabel code={tr.partnerCartridge} />}
                      </div>
                      <small title={formatDate(tr.completedAt, i18n.language)}>{formatRelativeDate(tr.completedAt, t, i18n.language)}</small>
                    </div>
                    <div className="pvp-history-meta">
                      <span>{t("online.social.tradeSummary", { given: formatTradeOffer(tr.given, t), received: formatTradeOffer(tr.received, t) })}</span>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {coopMilestones && coopMilestones.length > 0 && (
            <div className="cloud-section social-card" role="region" aria-label={t("online.social.coopTitle")}>
              <div className="pvp-head"><div className="pvp-head-title"><h3>{t("online.social.coopTitle")}</h3><Tag count>{coopMilestones.length}</Tag></div></div>
              <div className="pvp-history-list">
                {coopMilestones.map((ms) => (
                  <div key={ms.id} className="pvp-history-row">
                    <div className="pvp-history-top">
                      <div className="pvp-history-main">
                        <Tag tone="ok">{t("online.social.coopChapter", { chapter: ms.chapter })}</Tag>
                        {ms.leaderCharacterId === character.id && <Tag tone="warn">{t("online.social.coopLeaderBadge")}</Tag>}
                        <Tag>{t("online.social.coopParticipants", { count: ms.participantCount })}</Tag>
                      </div>
                      <small title={formatDate(ms.recordedAt, i18n.language)}>{formatRelativeDate(ms.recordedAt, t, i18n.language)}</small>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </>
      )))}

      {section === "friends" && (gate ?? (character && (
        <>
          {socialError && <div className="cloud-bar-err">{socialError}</div>}
          {socialNotice && <div className="cloud-bar-note">{socialNotice}</div>}
      <div className="cloud-section social-card" role="region" aria-label={t("online.social.friendsTitle")}>
        <div className="pvp-head">
          <div className="pvp-head-title">
            <h3>{t("online.social.friendsTitle")}</h3>
            {friends && (
              <Tag tone={onlineFriendsCount > 0 ? "ok" : "neutral"}>
                {t("online.social.friendsCount", {
                  online: onlineFriendsCount,
                  total: sortedFriends.length,
                })}
              </Tag>
            )}
          </div>
          <div className="pvp-head-actions">
            <Sk size="sm" icon="refresh" disabled={socialBusy !== null} onClick={() => void refreshFriends()}>
              {t("online.pvp.refresh")}
            </Sk>
          </div>
        </div>

        <form className="social-inline-form" onSubmit={(e) => void submitFriendRequest(e)}>
          <label className="cloud-field-label social-grow">
            <span>{t("online.social.addFriendLabel")}</span>
            <input
              className="field sm"
              maxLength={24}
              placeholder={t("online.social.addFriendPlaceholder")}
              value={friendInput}
              onChange={(e) => setFriendInput(e.target.value)}
            />
          </label>
          <Sk size="sm" on type="submit" disabled={socialBusy !== null || !friendInput.trim()}>
            {t("online.social.addFriendButton")}
          </Sk>
        </form>

        {friends && friends.incomingRequests.length > 0 && (
          <div className="social-group">
            <h4>{t("online.social.incomingTitle", { count: friends.incomingRequests.length })}</h4>
            <div className="social-list">
              {friends.incomingRequests.map((req) => (
                <div key={req.id} className="social-row">
                  <div className="social-row-main">
                    <b>{req.name}</b>
                    {req.cartridge && <CartLabel code={req.cartridge} />}
                    <small title={formatDate(req.createdAt, i18n.language)}>
                      {formatRelativeDate(req.createdAt, t, i18n.language)}
                    </small>
                  </div>
                  <div className="social-row-actions">
                    <Sk size="sm" on icon="check" disabled={socialBusy !== null} onClick={() => void acceptFriend(req.id)}>
                      {t("online.social.accept")}
                    </Sk>
                    <Sk size="sm" disabled={socialBusy !== null} onClick={() => void removeFriend(req.id)}>
                      {t("online.social.decline")}
                    </Sk>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {sortedFriends.length > 0 && (
          <div className="social-group">
            <h4>{t("online.social.acceptedTitle", { count: sortedFriends.length })}</h4>
            <div className="social-list">
              {sortedFriends.map((f) => (
                <div key={f.id} className={`social-row${f.online ? " is-online" : ""}`}>
                  <div className="social-row-main">
                    <Tag tone={f.online ? "ok" : "neutral"}>
                      {t(f.online ? "online.social.statusOnline" : "online.social.statusOffline")}
                    </Tag>
                    <b>{f.name}</b>
                    {f.cartridge && <CartLabel code={f.cartridge} />}
                  </div>
                  <div className="social-row-actions">
                    {confirmRemove === f.id ? (
                      <>
                        <Sk size="sm" red disabled={socialBusy !== null} onClick={() => { setConfirmRemove(null); void removeFriend(f.id); }}>
                          {t("online.social.removeConfirm")}
                        </Sk>
                        <Sk size="sm" disabled={socialBusy !== null} onClick={() => setConfirmRemove(null)}>{t("online.look.cancel")}</Sk>
                      </>
                    ) : (
                      <Sk size="sm" disabled={socialBusy !== null} onClick={() => setConfirmRemove(f.id)}>
                        {t("online.social.removeFriend")}
                      </Sk>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {friends && friends.outgoingRequests.length > 0 && (
          <div className="social-group">
            <h4>{t("online.social.outgoingTitle", { count: friends.outgoingRequests.length })}</h4>
            <div className="social-list">
              {friends.outgoingRequests.map((req) => (
                <div key={req.id} className="social-row">
                  <div className="social-row-main">
                    <b>{req.name}</b>
                    {req.cartridge && <CartLabel code={req.cartridge} />}
                    <small title={formatDate(req.createdAt, i18n.language)}>
                      {formatRelativeDate(req.createdAt, t, i18n.language)}
                    </small>
                  </div>
                  <div className="social-row-actions">
                    <Sk size="sm" disabled={socialBusy !== null} onClick={() => void removeFriend(req.id)}>
                      {t("online.social.cancelRequest")}
                    </Sk>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {(!friends || (sortedFriends.length === 0 && friends.incomingRequests.length === 0 && friends.outgoingRequests.length === 0)) && (
          <p className="pvp-empty">{t("online.social.friendsEmpty")}</p>
        )}
      </div>
        </>
      )))}

      {section === "club" && (gate ?? (character && (
        <>
          {socialError && <div className="cloud-bar-err">{socialError}</div>}
          {socialNotice && <div className="cloud-bar-note">{socialNotice}</div>}
      <div className="cloud-section social-card" role="region" aria-label={t("online.social.clubTitle")}>
        <div className="pvp-head">
          <div className="pvp-head-title">
            <h3>{t("online.social.clubTitle")}</h3>
            {club && <Tag tone="warn">[{club.tag}]</Tag>}
            {club && (
              <Tag tone={toneOf(clubRoleTone(club.myRole))}>
                {t(`online.social.roles.${club.myRole}`, { defaultValue: club.myRole })}
              </Tag>
            )}
          </div>
          <div className="pvp-head-actions">
            <Sk size="sm" icon="refresh" disabled={socialBusy !== null} onClick={() => void refreshClub()}>
              {t("online.pvp.refresh")}
            </Sk>
          </div>
        </div>

        {club ? (
          <>
            <div className="social-club-header">
              <div className="social-club-title">
                <b>{club.name}</b>
                <small>{t("online.social.clubMembersCount", { count: club.members.length })}</small>
              </div>
              <div className="social-row-actions">
                <Sk size="sm" icon="copy" disabled={socialBusy !== null} onClick={() => void copyClubId(club.id)}>
                  {t("online.social.clubCopyId")}
                </Sk>
                {confirmLeaveClub ? (
                  <>
                    <Sk size="sm" red disabled={socialBusy !== null} onClick={() => void runLeaveClub()}>
                      {t("online.social.clubLeaveConfirm")}
                    </Sk>
                    <Sk size="sm" disabled={socialBusy !== null} onClick={() => setConfirmLeaveClub(false)}>
                      {t("app.cancel")}
                    </Sk>
                  </>
                ) : (
                  <Sk size="sm" red disabled={socialBusy !== null} onClick={() => setConfirmLeaveClub(true)}>
                    {t("online.social.clubLeave")}
                  </Sk>
                )}
              </div>
            </div>
            <div className="social-group">
              <h4>{t("online.social.clubMembersTitle")}</h4>
              <div className="social-list">
                {club.members.map((m) => {
                  const roleCls = clubRoleTone(m.role);
                  const isSelf = m.characterId === character.id;
                  return (
                    <div key={m.characterId} className={`social-row${m.online ? " is-online" : ""}`}>
                      <div className="social-row-main">
                        <Tag tone={m.online ? "ok" : "neutral"}>
                          {t(m.online ? "online.social.statusOnline" : "online.social.statusOffline")}
                        </Tag>
                        <b>{m.name}</b>
                        {m.cartridge && <Tag>{m.cartridge}</Tag>}
                        <Tag tone={toneOf(roleCls)}>
                          {t(`online.social.roles.${m.role}`, { defaultValue: m.role })}
                        </Tag>
                        {isSelf && <Tag tone="ok">{t("online.pvp.youBadge")}</Tag>}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </>
        ) : (
          <>
            <p className="pvp-empty">{t("online.social.clubEmptyHint")}</p>
            <div className="social-club-forms">
              <form className="social-subform" onSubmit={(e) => void submitCreateClub(e)}>
                <h4>{t("online.social.clubCreateTitle")}</h4>
                <div className="cloud-form-row">
                  <label className="cloud-field-label">
                    <span>{t("online.social.clubNameLabel")}</span>
                    <input
                      className="field sm"
                      required
                      minLength={3}
                      maxLength={20}
                      value={clubName}
                      onChange={(e) => setClubName(e.target.value)}
                    />
                  </label>
                  <label className="cloud-field-label">
                    <span>{t("online.social.clubTagLabel")}</span>
                    <input
                      className="field sm"
                      required
                      minLength={2}
                      maxLength={5}
                      placeholder="RMN"
                      value={clubTag}
                      onChange={(e) => setClubTag(e.target.value.toUpperCase())}
                    />
                  </label>
                </div>
                <div>
                  <Sk size="sm" on type="submit" disabled={socialBusy !== null || !clubName.trim() || !clubTag.trim()}>
                    {t("online.social.clubCreateButton")}
                  </Sk>
                </div>
              </form>

              <form className="social-subform" onSubmit={(e) => void submitJoinClub(e)}>
                <h4>{t("online.social.clubJoinTitle")}</h4>
                <div className="social-inline-form">
                  <label className="cloud-field-label social-grow">
                    <span>{t("online.social.clubIdLabel")}</span>
                    <input
                      className="field sm"
                      required
                      maxLength={64}
                      placeholder={t("online.social.clubIdPlaceholder")}
                      value={joinClubId}
                      onChange={(e) => setJoinClubId(e.target.value)}
                    />
                  </label>
                  <Sk size="sm" type="submit" disabled={socialBusy !== null || !joinClubId.trim()}>
                    {t("online.social.clubJoinButton")}
                  </Sk>
                </div>
              </form>
            </div>
          </>
        )}
      </div>
        </>
      )))}

      {section === "matches" && pvp && (
        <>
          {pvpError && <div className="cloud-bar-err">{pvpError}</div>}
      {hasCharacter && myMatches && (
        <div className="cloud-section pvp-rating" role="region" aria-label={t("online.pvp.ratingTitle")}>
          <div className="pvp-head">
            <h3>{t("online.pvp.ratingTitle")}</h3>
            <Tag>{t("online.pvp.seasonBadge", { season: myMatches.rating.season })}</Tag>
          </div>
          <div className="online-stats">
            <div className="online-stat">
              <small>{t("online.pvp.elo")}</small>
              <b>{myMatches.rating.elo}</b>
            </div>
            <div className="online-stat">
              <small>{t("online.pvp.record")}</small>
              <b>
                {t("online.pvp.wdlRecord", {
                  wins: myMatches.rating.wins,
                  draws: myMatches.rating.draws,
                  losses: myMatches.rating.losses,
                })}
              </b>
            </div>
            <div className="online-stat">
              <small>{t("online.pvp.season")}</small>
              <b>#{myMatches.rating.season}</b>
            </div>
          </div>
        </div>
      )}
      <div className="cloud-section pvp-live" role="region" aria-label={t("online.pvp.liveTitle")}>
        <div className="pvp-head">
          <div className="pvp-head-title">
            <h3>{t("online.pvp.liveTitle")}</h3>
            {liveMatches && (
              <Tag tone={liveMatches.activeCount > 0 ? "ok" : "neutral"}>
                {t("online.pvp.liveSummary", {
                  active: liveMatches.activeCount,
                  spectators: liveMatches.totalSpectators,
                })}
              </Tag>
            )}
          </div>
          <div className="pvp-head-actions">
            <Sk size="sm" disabled={pvpBusy !== null} onClick={() => setLiveOpen((v) => !v)}>
              {t(liveOpen ? "online.pvp.liveToggleHide" : "online.pvp.liveToggleShow")}
            </Sk>
            <Sk size="sm" icon="refresh" disabled={pvpBusy !== null} onClick={() => void refreshLive()}>
              {t("online.pvp.refresh")}
            </Sk>
          </div>
        </div>
        {liveOpen && (
          !liveMatches || liveMatches.matches.length === 0 ? (
            <p className="pvp-empty">{t("online.pvp.liveEmpty")}</p>
          ) : (
            <div className="pvp-live-list">
              {liveMatches.matches.map((m) => (
                <div key={m.matchId} className="pvp-live-row">
                  <div className="pvp-live-top">
                    <div className="pvp-live-matchup">
                      <span className="pvp-player">
                        <b>{m.home.name}</b>
                        <Tag>{m.home.cartridge}</Tag>
                      </span>
                      <span className="pvp-vs">{t("online.pvp.vs")}</span>
                      <span className="pvp-player">
                        <b>{m.away.name}</b>
                        <Tag>{m.away.cartridge}</Tag>
                      </span>
                    </div>
                    <span className="pvp-score">{formatMatchScore(m.scoreHome, m.scoreAway)}</span>
                  </div>
                  <div className="pvp-live-meta">
                    <Tag tone={m.rated ? "warn" : "neutral"}>
                      {t(`online.pvp.modes.${m.mode}`, { defaultValue: m.mode })}
                    </Tag>
                    <Tag tone="ok">
                      {t(`online.pvp.phases.${m.phase}`, { defaultValue: m.phase })}
                    </Tag>
                    <small>
                      {t("online.pvp.liveSpectators", {
                        count: m.spectatorCount,
                        max: m.maxSpectators,
                      })}
                    </small>
                  </div>
                </div>
              ))}
            </div>
          )
        )}
      </div>
      <div className="cloud-section pvp-leaderboard" role="region" aria-label={t("online.pvp.leaderboardTitle")}>
        <div className="pvp-head">
          <div className="pvp-head-title">
            <h3>{t("online.pvp.leaderboardTitle")}</h3>
            {leaderboard && (
              <Tag>
                {t("online.pvp.seasonBadge", { season: leaderboard.season })}
              </Tag>
            )}
          </div>
          <div className="pvp-head-actions">
            <Sk size="sm" icon="refresh" disabled={pvpBusy !== null} onClick={() => void refreshLeaderboard()}>
              {t("online.pvp.refresh")}
            </Sk>
          </div>
        </div>
        {!leaderboard || leaderboard.entries.length === 0 ? (
          <p className="pvp-empty">{t("online.pvp.leaderboardEmpty")}</p>
        ) : (
          <div className="pvp-table-wrap">
            <table className="pvp-table">
              <thead>
                <tr>
                  <th className="pvp-col-rank">{t("online.pvp.colRank")}</th>
                  <th>{t("online.pvp.colPlayer")}</th>
                  <th className="pvp-col-num">{t("online.pvp.colElo")}</th>
                  <th className="pvp-col-num">{t("online.pvp.colRecord")}</th>
                </tr>
              </thead>
              <tbody>
                {leaderboard.entries.map((entry) => {
                  const isSelf = Boolean(character && entry.characterId === character.id);
                  return (
                    <tr key={entry.characterId} className={isSelf ? "is-self" : undefined}>
                      <td className="pvp-col-rank">#{entry.rank}</td>
                      <td>
                        <span className="pvp-player">
                          <b>{entry.name}</b>
                          <Tag>{entry.cartridge}</Tag>
                          {isSelf && <Tag tone="ok">{t("online.pvp.youBadge")}</Tag>}
                        </span>
                      </td>
                      <td className="pvp-col-num pvp-elo">{entry.elo}</td>
                      <td className="pvp-col-num">
                        {t("online.pvp.wdlRecord", {
                          wins: entry.wins,
                          draws: entry.draws,
                          losses: entry.losses,
                        })}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
      {hasCharacter && (
        <div className="cloud-section pvp-history" role="region" aria-label={t("online.pvp.recentTitle")}>
          <div className="pvp-head">
            <h3>{t("online.pvp.recentTitle")}</h3>
            <div className="pvp-head-actions">
              <Sk size="sm" icon="refresh" disabled={pvpBusy !== null} onClick={() => void refreshMyMatches()}>
                {t("online.pvp.refresh")}
              </Sk>
            </div>
          </div>
          {!myMatches || myMatches.matches.length === 0 ? (
            <p className="pvp-empty">{t("online.pvp.recentEmpty")}</p>
          ) : (
            <div className="pvp-history-list">
              {myMatches.matches.map((m) => {
                const outcome = matchOutcome(m);
                const statusCls = matchStatusTone(m.status);
                const deltaCls = eloDeltaTone(m.eloDelta);
                const ts = m.finishedAt ?? m.createdAt;
                const showDelta = m.mode === "ranked" || m.eloDelta !== 0;
                return (
                  <div key={m.id} className={`pvp-history-row is-${outcome}`}>
                    <div className="pvp-history-top">
                      <div className="pvp-history-main">
                        <span className="pvp-vs">{t("online.pvp.vs")}</span>
                        <b className="pvp-opp-name">{m.opponentName}</b>
                        <Tag>{m.opponentCartridge}</Tag>
                      </div>
                      <span className="pvp-score">{formatMatchScore(m.myScore, m.opponentScore)}</span>
                    </div>
                    <div className="pvp-history-meta">
                      <Tag tone={m.mode === "ranked" ? "warn" : "neutral"}>
                        {t(`online.pvp.modes.${m.mode}`, { defaultValue: m.mode })}
                      </Tag>
                      <Tag tone={toneOf(statusCls)}>
                        {t(`online.pvp.statuses.${m.status}`, { defaultValue: m.status })}
                      </Tag>
                      {showDelta && (
                        <Tag tone={toneOf(deltaCls)}>
                          {formatEloDelta(m.eloDelta)}
                        </Tag>
                      )}
                      <small title={formatDate(ts, i18n.language)}>
                        {formatRelativeDate(ts, t, i18n.language)}
                      </small>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
        </>
      )}
    </div>
  );
}

// ---------- TitleBar Account Badge (renders null when server is unconfigured) ----------

export function AccountBadge({ game }: { game: Game }) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<AccountStatus | null>(null);
  const [openAccount, setOpenAccount] = useState(false);

  const refresh = useCallback(() => {
    accountStatus().then(setStatus).catch(() => setStatus(null));
  }, []);

  useEffect(() => {
    refresh();
    window.addEventListener(CLOUD_CHANGED, refresh);
    return () => window.removeEventListener(CLOUD_CHANGED, refresh);
  }, [refresh]);

  if (!status?.configured) return null;

  return (
    <>
      <button
        className={`sk tbar-account${status.signedIn ? " signed" : ""}`}
        title={t("account.title")}
        onClick={() => setOpenAccount(true)}
      >
        <Icon name="lock" />
        {status.signedIn ? (status.profile?.email?.split("@")[0] || t("account.signedInShort")) : t("account.signInShort")}
      </button>
      {openAccount && (
        <AccountModal status={status} game={game} onClose={() => setOpenAccount(false)} onRefresh={refresh} />
      )}
    </>
  );
}

// ---------- Saves page Cloud Sync & IE1 Online Bar (renders null when server is unconfigured) ----------

export function AccountCloud({
  game,
  selected,
  running,
}: {
  game: Game;
  saves?: Save[];
  selected?: Save;
  running: boolean;
}) {
  const { t, i18n } = useTranslation();
  const group: CloudGroup | null = cloudGroupForGame(game);
  const [status, setStatus] = useState<AccountStatus | null>(null);
  const [overview, setOverview] = useState<CloudOverview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [conflict, setConflict] = useState<SyncConflict | null>(null);
  const [openAccount, setOpenAccount] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);

  const refresh = useCallback(() => {
    accountStatus()
      .then((st) => {
        setStatus(st);
        if (st.configured && st.signedIn && group) {
          cloudOverview(group).then(setOverview).catch((e) => setError(cloudErrorText(e, t)));
        } else {
          setOverview(null);
        }
      })
      .catch(() => setStatus(null));
  }, [group, t]);

  useEffect(() => {
    refresh();
    window.addEventListener(CLOUD_CHANGED, refresh);
    return () => window.removeEventListener(CLOUD_CHANGED, refresh);
  }, [refresh]);

  // Completely invisible when IE_SERVER_URL is not configured (zero clutter for offline users).
  if (!status?.configured) return null;

  const selectedLinked = selected ? overview?.saves.find((s) => s.localId === selected.id) : undefined;
  const slotsFull = (overview?.saves.length ?? 0) >= (overview?.maxSaves ?? 3);

  const runSyncAll = async () => {
    if (!group) return;
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      const res = await cloudSyncAll(group);
      setOverview(res.overview);
      if (res.conflicts.length > 0) {
        setConflict(res.conflicts[0]);
      } else {
        setNote(t("cloud.syncDone", { pushed: res.pushed, pulled: res.pulled }));
      }
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const runPush = async (localId: string) => {
    if (!group) return;
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      const res = await cloudPush(localId, group);
      if (res.status === "conflict" && res.conflict) {
        setConflict(res.conflict);
      } else if (res.status === "up_to_date") {
        setNote(t("cloud.alreadyUpToDate"));
      } else {
        setNote(t("cloud.pushed"));
      }
      refresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const runPull = async (remoteId: string) => {
    if (!group) return;
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      const res = await cloudPull(remoteId, group);
      if (res.status === "conflict" && res.conflict) {
        setConflict(res.conflict);
      } else if (res.status === "up_to_date") {
        setNote(t("cloud.alreadyUpToDate"));
      } else {
        setNote(t("cloud.pulled", { file: res.localId }));
      }
      refresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const runResolve = async (choice: ConflictChoice) => {
    if (!conflict) return;
    setBusy(true);
    setError(null);
    try {
      const res = await cloudResolveConflict(conflict, choice);
      setConflict(null);
      if (res.keptCopyId) {
        setNote(t("cloud.resolvedBoth", { copy: res.keptCopyId }));
      } else {
        setNote(t("cloud.resolved"));
      }
      refresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const runDeleteRemote = async (remoteId: string) => {
    setConfirmRemove(null);
    setBusy(true);
    setError(null);
    try {
      await cloudDeleteRemote(remoteId);
      setNote(t("cloud.removedRemote"));
      refresh();
    } catch (e) {
      setError(cloudErrorText(e, t));
    } finally {
      setBusy(false);
    }
  };

  const statusPill = (s: CloudOverview["saves"][number]["status"]) => {
    const cls = s === "synced" ? "ok" : s === "conflict" ? "err" : "warn";
    return <Tag tone={toneOf(cls)}>{t(`cloud.status.${s}`)}</Tag>;
  };

  return (
    <>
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
                  <Sk size="sm" icon="refresh" disabled={busy || running || overview?.paused} onClick={() => void runSyncAll()}>
                    {t("cloud.syncNow")}
                  </Sk>
                  {selected && (
                    <Sk
                      size="sm"
                      icon="save"
                      disabled={busy || running || overview?.paused || (!selectedLinked && slotsFull)}
                      title={!selectedLinked && slotsFull ? t("cloud.errors.saveLimit") : undefined}
                      onClick={() => void runPush(selected.id)}
                    >
                      {t(selectedLinked ? "cloud.uploadUpdate" : "cloud.uploadSelected")}
                    </Sk>
                  )}
                </>
              )}
              <Sk size="sm" icon="lock" onClick={() => setOpenAccount(true)}>
                {t("account.openAccount")}
              </Sk>
            </>
          )}
        </div>

        {error && <div className="cloud-bar-err">{error}</div>}
        {note && <div className="cloud-bar-note">{note}</div>}

        {status.signedIn && overview && overview.saves.length > 0 && (
          <div className="cloud-slots">
            {overview.saves.map((slot) => (
              <div key={slot.id} className={`cloud-slot${slot.status === "conflict" ? " is-conflict" : ""}`}>
                <div className="cloud-slot-info">
                  <div className="cloud-slot-title">
                    <span>{slot.label || slot.summary?.player || slot.localId || slot.id.slice(0, 8)}</span>
                    {statusPill(slot.status)}
                    {slot.modified && <Tag tone="warn">{t("cloud.markModified")}</Tag>}
                    {slot.imported && <Tag tone="warn">{t("cloud.markImported")}</Tag>}
                  </div>
                  <div className="cloud-slot-sub">
                    {slot.localId && <span>{slot.localId}</span>}
                    {slot.summary && <span>{slot.summary.team} · Lv.{slot.summary.level}</span>}
                    {slot.headCreatedAt && <span>{formatDate(slot.headCreatedAt, i18n.language)}</span>}
                    {slot.playingSession && (
                      <span>{t("cloud.playingElsewhere", { device: slot.playingSession.deviceName })}</span>
                    )}
                  </div>
                </div>
                <div className="cloud-slot-btns">
                  {slot.status === "conflict" && slot.conflict && (
                    <Sk size="sm" on disabled={busy || running} onClick={() => setConflict(slot.conflict)}>
                      {t("cloud.resolveConflict")}
                    </Sk>
                  )}
                  {slot.status === "local_ahead" && slot.localId && (
                    <Sk size="sm" icon="save" disabled={busy || running} onClick={() => void runPush(slot.localId!)}>
                      {t("cloud.upload")}
                    </Sk>
                  )}
                  {(slot.status === "remote_ahead" || slot.status === "remote_only") && (
                    <Sk size="sm" icon="import" disabled={busy || running} onClick={() => void runPull(slot.id)}>
                      {t("cloud.download")}
                    </Sk>
                  )}
                  <Sk
                    size="sm"
                    red
                    icon="trash"
                    title={t("cloud.removeSlot")}
                    disabled={busy}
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
          busy={busy}
          error={error}
          onChoose={(c) => void runResolve(c)}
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
              <Sk size="lg" red icon="trash" onClick={() => void runDeleteRemote(confirmRemove)}>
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
