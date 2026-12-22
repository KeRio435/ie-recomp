// The sanctions on the account, and the appeal against one.
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag, toneOf } from "../ui";
import { openLink } from "../../data/source";
import { formatDate } from "../../lib/format";
import { accountAppealSanction, applyAppealToSanctions, canAppealSanction, sanctionLifecycleState, sanctionReason, sanctionRemaining, validateAppealText, type AccountSanction } from "../../lib/cloud";
import { Card } from "./parts";
import type { Request } from "./useRequest";

function Sanction({ s, req, onAppealed }: { s: AccountSanction; req: Request; onAppealed: (r: Awaited<ReturnType<typeof accountAppealSanction>>) => void }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState("");
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const checked = validateAppealText(draft);
    if (!checked.ok) { req.setError(t("errors.account.badAppealText")); return; }
    await req.run(async () => {
      onAppealed(await accountAppealSanction(s.id, checked.text));
      setOpen(false);
      setDraft("");
      return t("account.sanctions.appealSent");
    });
  };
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
        open ? (
          <form className="cloud-appeal-form" onSubmit={(e) => void submit(e)}>
            <label className="cloud-field-label">
              <span>{t("account.sanctions.appealLabel")}</span>
              <textarea
                className="field cloud-appeal-input"
                rows={3}
                maxLength={2000}
                placeholder={t("account.sanctions.appealPlaceholder")}
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
              />
            </label>
            <div className="cloud-appeal-actions">
              <Sk size="sm" on type="submit" disabled={req.busy || !draft.trim()}>
                {t("account.sanctions.appealSubmit")}
              </Sk>
              <Sk
                size="sm"
                type="button"
                disabled={req.busy}
                onClick={() => { setOpen(false); setDraft(""); }}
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
              disabled={req.busy}
              onClick={() => { setOpen(true); setDraft(""); req.setError(null); }}
            >
              {t("account.sanctions.appealOpen")}
            </Sk>
          </div>
        )
      )}
    </div>
  );
}

/** The sanctions on the account: their reason, how long, and the appeal. */
export function Sanctions({ list, error, req, onChange }: { list: AccountSanction[] | null; error: string | null; req: Request; onChange: (list: AccountSanction[]) => void }) {
  const { t } = useTranslation();
  if (!list && !error) return null;
  return (
    <Card title={t("account.sanctions.title")}>
      {!list && <p className="cloud-muted">{error}</p>}
      {list?.length === 0 && <p className="cloud-muted">{t("account.sanctions.none")}</p>}
      {!!list?.length && <div className="cloud-sanctions-list">
        {list.map((s) => <Sanction key={s.id} s={s} req={req} onAppealed={(r) => onChange(applyAppealToSanctions(list, r))} />)}
      </div>}
      {list?.some((s) => s.active) && (
        <div className="cloud-appeal-actions">
          <span className="cloud-muted">{t("account.sanctions.discord")}</span>
          <Sk size="sm" icon="discord" disabled={req.busy} onClick={() => void req.run(() => openLink("discord"))}>Discord</Sk>
        </div>
      )}
    </Card>
  );
}
