// The Multiplayer side of the launcher (owner's decision of 2026-12-21): only what matters online,
// for the European IE1 cartridges. Its pages are parts of one online hub (AccountCloud.tsx,
// OnlineHub), kept mounted while the side is shown so the queue and the game started online keep
// going from one page to the next.
import { useTranslation } from "react-i18next";
import { AccountPanel, OnlineHub, type OnlineSection } from "../components/AccountCloud";
import { Empty, Sk, Tag } from "../components/ui";
import { isOnlineIe1Game, type AccountStatus } from "../lib/cloud";
import { cartridgeTitle, type AddFor } from "../lib/cartridges";
import { cartridgeLanguages } from "../lib/format";
import type { Game } from "../data/types";
import type { MultiPageId } from "../components/Nav";
import "../styles/cloud.css";

/** The cartridges the online server accepts (regions mixed). */
export const ONLINE_CARTRIDGES = ["YEEF", "YEEP", "YEEI", "YEES"] as const;

const sections: Partial<Record<MultiPageId, OnlineSection>> = {
  online: "play", onlineSave: "save", character: "profile", friends: "friends", club: "club", matches: "matches",
};

/** Not the right cartridge: which ones play online, and a way to switch to one (or add one). */
function Eligible({ games, onPick, onAdd }: { games: Game[]; onPick: (id: string) => void; onAdd: (what: AddFor) => void }) {
  const { t } = useTranslation();
  const owned = games.filter((g) => g.ready && isOnlineIe1Game(g));
  return (
    <div className="cloud-section mp-eligible">
      <h3>{t("multi.eligible.title")}</h3>
      <p>{t("multi.eligible.desc")}</p>
      <div className="mp-carts">
        {ONLINE_CARTRIDGES.map((code) => <Tag key={code} tone="region">{code}</Tag>)}
      </div>
      {owned.length > 0 ? (
        <>
          <p>{t("multi.eligible.switch")}</p>
          <div className="cloud-providers">
            {owned.map((g) => (
              <Sk key={g.id} size="sm" on icon="cart" onClick={() => onPick(g.id)}>
                {[cartridgeTitle(g, "short", t), g.region, cartridgeLanguages(g.languages)].filter(Boolean).join(" · ")}
              </Sk>
            ))}
          </div>
        </>
      ) : (
        <>
          <p>{t("multi.eligible.none")}</p>
          <div className="cloud-providers">
            <Sk size="sm" on icon="import" onClick={() => onAdd({ family: "ie1" })}>{t("multi.eligible.add")}</Sk>
          </div>
        </>
      )}
    </div>
  );
}

export function Multiplayer({ page, game, games, status, onPage, onPick, onAdd, onRefresh }: {
  page: MultiPageId; game: Game; games: Game[];
  /** The account (null: not read yet). */
  status: AccountStatus | null;
  onPage: (p: MultiPageId) => void; onPick: (id: string) => void; onAdd: (what: AddFor) => void; onRefresh: () => void;
}) {
  const { t } = useTranslation();
  const section = sections[page];
  const shown = page !== "settings";
  const eligible = isOnlineIe1Game(game);
  const ready = !!status?.configured && status.signedIn && eligible;

  let body: React.ReactNode = null;
  if (!status) body = <div className="cloud-section"><p className="cloud-muted">{t("multi.loading")}</p></div>;
  else if (!status.configured) body = <Empty icon="lock" title={t("multi.unavailableTitle")} text={t("multi.unavailable")} />;
  else if (page === "account") body = <AccountPanel status={status} onRefresh={onRefresh} />;
  else if (!status.signedIn) body = (
    <div className="mp-signin">
      <div className="cloud-section mp-signin-intro">
        <h3>{t("multi.signIn.title")}</h3>
        <p>{t("multi.signIn.desc")}</p>
      </div>
      <AccountPanel status={status} onRefresh={onRefresh} />
    </div>
  );
  else if (!eligible) body = <Eligible games={games} onPick={onPick} onAdd={onAdd} />;

  return (
    <>
      {shown && (
        <div className="ttl mp-ttl">
          <h1>{t(`multi.titles.${page}`)}</h1>
          <span>{t(`multi.subtitles.${page}`)}</span>
          <Tag tone="ok" size="lg">{t("multi.badge")}</Tag>
        </div>
      )}
      {shown && <div className="tools" />}
      {shown && body && <div className="page mp-page">{body}</div>}
      {/* The hub stays mounted on every page of the side (Account and Settings included). */}
      {ready && (
        <div className="page mp-page" hidden={!shown || !section}>
          <OnlineHub game={game} status={status!} section={section ?? "play"} onAccount={() => onPage("account")} />
        </div>
      )}
    </>
  );
}
