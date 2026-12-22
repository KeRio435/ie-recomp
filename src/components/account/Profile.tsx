// The account's profile card.
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "../ui";
import { formatDate } from "../../lib/format";
import { accountCancelDeletion, accountLogout, accountSetAge, accountTotpEnable, accountTotpSetup, type AccountStatus, type TotpSetup } from "../../lib/cloud";
import { Card } from "./parts";
import type { Request } from "./useRequest";

/** The two-factor code: turned on with an app, then the recovery codes to keep. */
function TwoFactor({ on, password, req, onRefresh }: { on: boolean; password: boolean; req: Request; onRefresh: () => void }) {
  const { t } = useTranslation();
  const [setup, setSetup] = useState<TotpSetup | null>(null);
  const [code, setCode] = useState("");
  const [pw, setPw] = useState("");
  const [recovery, setRecovery] = useState<string[] | null>(null);
  const start = () => req.run(async () => { setSetup(await accountTotpSetup(pw)); setPw(""); });
  const confirm = (e: FormEvent) => {
    e.preventDefault();
    return req.run(async () => {
      setRecovery(await accountTotpEnable(code));
      setSetup(null);
      setCode("");
      onRefresh();
      return t("account.twoFactor.enabled");
    });
  };
  return (
    <>
      {!on && !setup && (
        <div className="cloud-totp">
          <div className="cloud-muted">{t("account.twoFactorHint")}</div>
          {password && (
            <input type="password" className="field sm" autoComplete="current-password" placeholder={t("account.deletePassword")}
              value={pw} onChange={(e) => setPw(e.target.value)} />
          )}
          <Sk size="sm" disabled={req.busy} onClick={() => void start()}>{t("account.twoFactor.start")}</Sk>
        </div>
      )}
      {setup && (
        <form className="cloud-totp" onSubmit={(e) => void confirm(e)}>
          <div>{t("account.twoFactor.scan")}</div>
          <div className="cloud-qr" dangerouslySetInnerHTML={{ __html: setup.qrSvg }} />
          <div className="cloud-muted">{t("account.twoFactor.orKey")} <code className="cloud-code">{setup.secret}</code></div>
          <input className="field sm" inputMode="numeric" autoComplete="one-time-code" maxLength={8} placeholder={t("account.twoFactor.codePh")}
            value={code} onChange={(e) => setCode(e.target.value)} />
          <div className="card-actions">
            <Sk size="sm" disabled={req.busy || code.trim().length < 6} type="submit">{t("account.twoFactor.confirm")}</Sk>
            <Sk size="sm" disabled={req.busy} onClick={() => { setSetup(null); setCode(""); }}>{t("account.twoFactor.cancel")}</Sk>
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
    </>
  );
}

/** The year of birth, asked once (the chat of the youngest players is limited). */
function BirthYear({ req, onRefresh }: { req: Request; onRefresh: () => void }) {
  const { t } = useTranslation();
  const [year, setYear] = useState("");
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const y = Number.parseInt(year.trim(), 10);
    if (!Number.isFinite(y)) { req.setError(t("account.errors.badBirthYear")); return; }
    await req.run(async () => { await accountSetAge(y); setYear(""); onRefresh(); return t("account.ageSaved"); });
  };
  return (
    <form onSubmit={(e) => void submit(e)} className="social-inline-form">
      <label className="cloud-field-label social-grow">
        <span>{t("account.birthYearLabel")}</span>
        <input
          className="field sm"
          inputMode="numeric"
          maxLength={4}
          placeholder="2005"
          value={year}
          onChange={(e) => setYear(e.target.value)}
        />
      </label>
      <Sk size="sm" type="submit" disabled={req.busy}>
        {t("account.saveBirthYear")}
      </Sk>
    </form>
  );
}

/** Who is signed in: e-mail, ways to sign in, two-factor, and the way out. */
export function Profile({ status, req, onRefresh }: { status: AccountStatus; req: Request; onRefresh: () => void }) {
  const { t, i18n } = useTranslation();
  const profile = status.profile;
  return (
    <Card title={t("account.profileTitle")}>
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
          {profile && <TwoFactor on={profile.totpEnabled} password={profile.signInMethods.includes("password")} req={req} onRefresh={onRefresh} />}
        </dd>
      </dl>
      {status.offline && <p>{t("account.offlineCached")}</p>}
      {profile?.deletionScheduledFor && (
        <div className="cloud-bar-err">
          <div>{t("account.pendingDeletionBanner", { date: formatDate(profile.deletionScheduledFor, i18n.language) })}</div>
          <div className="card-actions">
            <Sk size="sm" disabled={req.busy} onClick={() => void req.run(async () => { await accountCancelDeletion(); onRefresh(); return t("account.deletionCancelled"); })}>
              {t("account.cancelDeletion")}
            </Sk>
          </div>
        </div>
      )}
      {profile && !profile.ageDeclared && <BirthYear req={req} onRefresh={onRefresh} />}
      <div className="card-actions">
        <Sk size="sm" disabled={req.busy} onClick={() => void req.run(async () => { await accountLogout(); onRefresh(); return t("account.signedOutNotice"); })}>
          {t("account.signOut")}
        </Sk>
      </div>
    </Card>
  );
}
