// The terms and the privacy page, when the player has not accepted or seen the current version.
// The terms are asked before playing online, and only there; the privacy page is information.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "../ui";
import { accountAcceptConsent, accountConsents, accountOpenLegal, legalNotices, type AccountConsents, type AccountStatus, type LegalDocKind, type LegalNotice } from "../../lib/cloud";
import { Card, Portal, Said } from "./parts";
import { useMounted, useRequest, type Request } from "./useRequest";

/** What the player has not accepted or seen yet, and how to answer. */
function useLegalNotices(status: AccountStatus, onDone?: () => void) {
  const { t } = useTranslation();
  const mounted = useMounted();
  const [consents, setConsents] = useState<AccountConsents | null>(null);
  const load = useCallback(() => { accountConsents().then((c) => { if (mounted.current) setConsents(c); }).catch(() => {}); }, [mounted]);
  useEffect(load, [load]);
  /** Records the answer: accepted (terms) or seen (privacy page). */
  const answer = (req: Request, notice: LegalNotice) => req.run(async () => {
    const rec = await accountAcceptConsent(notice.docKind, notice.docVersion);
    if (mounted.current) setConsents((was) => was && { ...was, consents: [rec, ...was.consents], pending: was.pending?.filter((n) => n.docKind !== notice.docKind) });
    onDone?.();
    if (notice.docKind === "terms") return t("account.legal.acceptedNotice", { doc: t("account.legal.docs.terms"), version: notice.docVersion });
  });
  return { notices: legalNotices(consents, status.policy?.legalVersions), answer };
}

function Summary({ notice }: { notice: LegalNotice }) {
  if (!notice.summary.length) return null;
  return <ul className="legal-summary">{notice.summary.map((line) => <li key={line}>{line}</li>)}</ul>;
}

function ReadLink({ kind, status, req }: { kind: LegalDocKind; status: AccountStatus; req: Request }) {
  const { t, i18n } = useTranslation();
  const read = () => req.run(() => accountOpenLegal(kind, i18n.language, status.serverUrl));
  return <Sk size="sm" icon="news" disabled={req.busy} onClick={() => void read()}>{t(`account.legal.read.${kind}`)}</Sk>;
}

const introKey = (n: LegalNotice) => `account.legal.${n.previousVersion ? "changed" : "first"}.${n.docKind}`;

/** Both documents, on the account page. */
export function LegalDocuments({ status, req, onRefresh }: { status: AccountStatus; req: Request; onRefresh: () => void }) {
  const { t } = useTranslation();
  const { notices, answer } = useLegalNotices(status, onRefresh);
  return (
    <>
      {notices.map((n) => (
        <Card key={n.docKind} title={t(`account.legal.docs.${n.docKind}`)} className="cloud-legal-banner">
          <p>{t(introKey(n))}</p>
          <Summary notice={n} />
          {n.docKind === "terms" && <p className="cloud-muted">{t("account.legal.termsRest")}</p>}
          <div className="card-actions">
            <ReadLink kind={n.docKind} status={status} req={req} />
            <Sk size="sm" icon="check" disabled={req.busy} onClick={() => void answer(req, n)}>{t(n.docKind === "terms" ? "account.legal.accept" : "account.legal.gotIt")}</Sk>
          </div>
        </Card>
      ))}
    </>
  );
}

/** The privacy page changed: what is different, the link, « Got it ». Blocks nothing. */
export function PrivacyNotice({ status }: { status: AccountStatus }) {
  const { t } = useTranslation();
  const req = useRequest();
  const { notices, answer } = useLegalNotices(status);
  const notice = notices.find((n) => n.docKind === "privacy");
  if (!notice) return null;
  return (
    <Card title={t("account.legal.docs.privacy")} className="cloud-legal-banner">
      <Said req={req} />
      <p>{t(introKey(notice))}</p>
      <Summary notice={notice} />
      <div className="card-actions">
        <ReadLink kind="privacy" status={status} req={req} />
        <Sk size="sm" icon="check" disabled={req.busy} onClick={() => void answer(req, notice)}>{t("account.legal.gotIt")}</Sk>
      </div>
    </Card>
  );
}

/** The terms, before playing online. Both answers weigh the same; closing the window is « Not now ». */
export function TermsDialog({ notice, status, onAccepted, onLater }: { notice: LegalNotice; status: AccountStatus; onAccepted: () => void; onLater: () => void }) {
  const { t } = useTranslation();
  const req = useRequest();
  const accept = () => req.run(async () => {
    await accountAcceptConsent("terms", notice.docVersion);
    onAccepted();
  });
  return (
    <Portal onClose={onLater}>
      <div className="vp modal confirm cloud-modal" role="dialog" aria-modal="true" aria-label={t("account.legal.termsTitle")}>
        <div className="hd"><h2>{t("account.legal.termsTitle")}</h2></div>
        <div className="bd">
          <Said req={req} />
          <p>{t(introKey(notice))}</p>
          <Summary notice={notice} />
          <div><ReadLink kind="terms" status={status} req={req} /></div>
          <p>{t("account.legal.termsRest")}</p>
        </div>
        <div className="ft">
          <Sk disabled={req.busy} onClick={onLater}>{t("account.legal.later")}</Sk>
          <Sk disabled={req.busy} onClick={() => void accept()}>{t("account.legal.accept")}</Sk>
        </div>
      </div>
    </Portal>
  );
}
