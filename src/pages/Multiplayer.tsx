// The Multiplayer side of the launcher (owner's decision of 2026-12-21): only what matters online,
// for the European IE1 cartridges and, when the server opens it, the French IE2 ones (roadmap 5.8:
// a choice IE1 / IE2 at the top; each game has its own online character). Its pages are parts of one online hub (AccountCloud.tsx,
// OnlineHub), kept mounted while the side is shown so the queue and the game started online keep
// going from one page to the next.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AccountPanel, OnlineHub, type OnlineSection } from "../components/AccountCloud";
import { Empty, Sk } from "../components/ui";
import { CartLabel } from "../components/OnlineLook";
import {
  ONLINE_GAME_CARTRIDGES, onlineGameDetails, onlineGameOf, onlineGamesOf, onlineSetGame, onlineStatus,
  type AccountStatus, type OnlineGame, type OnlineServerStatus,
} from "../lib/cloud";
import { cartridgeTitle, type AddFor } from "../lib/cartridges";
import { cartridgeLanguages } from "../lib/format";
import type { Game } from "../data/types";
import type { MultiPageId } from "../components/Nav";
import "../styles/cloud.css";

/** The cartridges the online server accepts (regions mixed). */
export const ONLINE_CARTRIDGES = ONLINE_GAME_CARTRIDGES.ie1;

const sections: Partial<Record<MultiPageId, OnlineSection>> = {
  online: "play", character: "profile", friends: "friends",
};

/** Not the right cartridge: which ones play online, and a way to switch to one (or add one). */
function Eligible({ online, games, onPick, onAdd }: { online: OnlineGame; games: Game[]; onPick: (id: string) => void; onAdd: (what: AddFor) => void }) {
  const { t } = useTranslation();
  const owned = games.filter((g) => g.ready && isOnlineGame(g, online));
  return (
    <div className="cloud-section mp-eligible">
      <h3 aria-level={2}>{t("multi.eligible.title")}</h3>
      <p>{t(online === "ie2" ? "multi.eligible.descIe2" : "multi.eligible.desc")}</p>
      <div className="mp-carts">
        {ONLINE_GAME_CARTRIDGES[online].map((code) => <CartLabel key={code} code={code} />)}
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
            <Sk size="sm" on icon="import" onClick={() => onAdd({ family: online })}>{t("multi.eligible.add")}</Sk>
          </div>
        </>
      )}
    </div>
  );
}

/** Whether a launcher game plays `online` (DS cartridge of that game's online list). */
function isOnlineGame(g: Game, online: OnlineGame): boolean {
  return (g.game ?? "ie2") === online && onlineGameOf(g.id) === online;
}

/** IE1 / IE2: which game's online character the side is about (only when the server opens both). */
function GamePick({ games, value, onChange }: { games: OnlineGame[]; value: OnlineGame; onChange: (g: OnlineGame) => void }) {
  const { t } = useTranslation();
  return (
    <div className="mp-games seg" role="group" aria-label={t("multi.games.label")}>
      <small>{t("multi.games.label")}</small>
      {games.map((g) => (
        <Sk key={g} size="sm" on={g === value} icon="cart" onClick={() => onChange(g)}>{t(`multi.games.${g}`)}</Sk>
      ))}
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
  // The games the server opens online: the choice IE1 / IE2 shows only when there are two.
  const [server, setServer] = useState<OnlineServerStatus | null>(null);
  useEffect(() => {
    if (!status?.configured) return;
    let alive = true;
    onlineStatus().then((st) => { if (alive) setServer(st); }).catch(() => {});
    return () => { alive = false; };
  }, [status?.configured]);
  const openGames = onlineGamesOf(server);
  // The player's choice, else the launched cartridge's game, else IE1.
  const [chosen, setChosen] = useState<OnlineGame | null>(null);
  const ownGame = onlineGameOf(game.id);
  const onlineGame: OnlineGame = chosen && openGames.includes(chosen) ? chosen
    : ownGame && openGames.includes(ownGame) ? ownGame : "ie1";
  // The launcher's account calls follow the chosen game; the hub is shown once it is set.
  const [gameSet, setGameSet] = useState<OnlineGame | null>(null);
  useEffect(() => {
    let alive = true;
    onlineSetGame(onlineGame).then(() => { if (alive) setGameSet(onlineGame); }).catch(() => { if (alive) setGameSet(onlineGame); });
    return () => { alive = false; };
  }, [onlineGame]);
  const eligible = isOnlineGame(game, onlineGame);
  const ready = !!status?.configured && status.signedIn && eligible && gameSet === onlineGame;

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
  else if (!eligible) body = <Eligible online={onlineGame} games={games} onPick={onPick} onAdd={onAdd} />;

  return (
    <>
      {shown && (
        <div className="ttl mp-ttl">
          <h1>{t(`multi.titles.${page}`)}</h1>
          <span>{t(page === "online" && onlineGame === "ie2" ? "multi.subtitles.onlineIe2" : `multi.subtitles.${page}`)}</span>
        </div>
      )}
      {shown && (
        <div className="tools">
          {openGames.length > 1 && !!status?.signedIn && <GamePick games={openGames} value={onlineGame} onChange={setChosen} />}
        </div>
      )}
      {shown && body && <div className="page mp-page">{body}</div>}
      {/* The hub stays mounted on every page of the side (Account and Settings included). */}
      {ready && (
        <div className="page mp-page" hidden={!shown || !section}>
          <OnlineHub key={onlineGame} game={game} onlineGame={onlineGame} details={onlineGameDetails(server, onlineGame)}
            status={status!} section={section ?? "play"} onAccount={() => onPage("account")} />
        </div>
      )}
    </>
  );
}
