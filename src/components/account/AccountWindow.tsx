// The account's window (Solo side) and its button in the title bar. Neither shows without a server.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../icons/Icon";
import { Sk } from "../ui";
import type { Game } from "../../data/types";
import { accountStatus, CLOUD_CHANGED, type AccountStatus } from "../../lib/cloud";
import { AccountPanel } from "./AccountPanel";
import { Portal } from "./parts";

export function AccountModal({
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
