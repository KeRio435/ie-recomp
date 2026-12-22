import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Game } from "../../data/types";
import { cloudErrorText, onlineCharacterMe, onlineFriends, onlineMyCoopMilestones, onlineMyMatches, onlineMyTrades, onlineStatus, type AccountStatus, type OnlineCharacter, type OnlineCoopMilestone, type OnlineFriends, type OnlineGame, type OnlineGameDetails, type OnlineMyMatches, type OnlineServerStatus, type OnlineTradeReceipt } from "../../lib/cloud";
import { PrivacyNotice } from "../account/LegalNotices";
import { Card } from "../account/parts";
import { useMounted } from "../account/useRequest";
import { CreateCharacter } from "./CreateCharacter";
import { OnlineFriendsPage } from "./OnlineFriendsPage";
import { OnlineHome } from "./OnlineHome";
import { OnlineProfile } from "./OnlineProfile";
import { useOnlinePlay } from "./useOnlinePlay";

/** The pages of the Multiplayer side (App.tsx): each one is a part of the same online hub, so the
 *  queue, the game started online and the save sent back keep going from one page to the next. */
export type OnlineSection = "play" | "profile" | "friends";

/** The Multiplayer side's content: one mounted hub, the page shown by `section`. */
export function OnlineHub({ game, onlineGame = "ie1", details, status, section, onAccount }: {
  game: Game;
  /** The online game of the side (IE1 or IE2); the account calls are already set to it. */
  onlineGame?: OnlineGame;
  /** What this game offers online (looks, PvP, avatars); IE1's full set when absent. */
  details?: OnlineGameDetails;
  status: AccountStatus; section: OnlineSection;
  /** Opens the Account page (age, e-mail). */
  onAccount: () => void;
}) {
  const { t } = useTranslation();
  const mounted = useMounted();
  const [server, setServer] = useState<OnlineServerStatus | null>(null);
  const [character, setCharacter] = useState<OnlineCharacter | null | undefined>(undefined);
  const [myMatches, setMyMatches] = useState<OnlineMyMatches | null>(null);
  const [friends, setFriends] = useState<OnlineFriends | null>(null);
  const [trades, setTrades] = useState<OnlineTradeReceipt[] | null>(null);
  const [coopMilestones, setCoopMilestones] = useState<OnlineCoopMilestone[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // IE2 has PvP, several looks and avatars only when the server says so (roadmap 5.8).
  const pvp = details?.pvp ?? onlineGame === "ie1";
  const hasAvatar = details?.avatar ?? onlineGame === "ie1";
  const oneLook = (details?.looks.length ?? (onlineGame === "ie1" ? 2 : 1)) <= 1;

  /** What goes with a character: its friends, its matches, its trades, its chapters together. */
  const loadAround = useCallback(async () => {
    const [fr, mine, myTrades, coop] = await Promise.all([
      onlineFriends().catch(() => null),
      pvp ? onlineMyMatches().catch(() => null) : null,
      onlineMyTrades().catch(() => null),
      onlineMyCoopMilestones().catch(() => null),
    ]);
    if (!mounted.current) return;
    setFriends(fr);
    setMyMatches(mine);
    setTrades(myTrades);
    setCoopMilestones(coop);
  }, [mounted, pvp]);

  useEffect(() => {
    if (!status.configured) return;
    setError(null);
    onlineStatus().then((st) => { if (mounted.current) setServer(st); }).catch((e) => { if (mounted.current) setError(cloudErrorText(e, t)); });
    if (!status.signedIn) { setCharacter(null); return; }
    onlineCharacterMe().catch(() => null).then((ch) => {
      if (!mounted.current) return;
      setCharacter(ch);
      if (ch) void loadAround();
    });
  }, [status.configured, status.signedIn, loadAround, mounted, t]);

  // The server line on Home stays current while the page is shown (every 30 s).
  useEffect(() => {
    if (section !== "play" || !status.configured) return;
    const id = window.setInterval(() => {
      onlineStatus().then((st) => { if (mounted.current) setServer(st); }).catch(() => { if (mounted.current) setServer(null); });
    }, 30_000);
    return () => window.clearInterval(id);
  }, [section, status.configured, mounted]);

  const onSaved = useCallback(() => {
    void onlineCharacterMe().then((ch) => { if (mounted.current) setCharacter(ch); }).catch(() => {});
  }, [mounted]);
  const play = useOnlinePlay({ game, character, onSaved });

  if (!status.configured || !status.signedIn) return null;
  return (
    <div className="mp-hub">
      {error && <div className="cloud-bar-err" role="alert">{error}</div>}
      <PrivacyNotice status={status} />
      {/* No character yet: every page shows how to make it (or waits for the answer). */}
      {character === undefined ? <Card><p className="cloud-muted">{t("multi.loading")}</p></Card>
        : character === null ? <CreateCharacter game={game} looks={details?.looks} oneLook={oneLook} onCreated={(c) => { setCharacter(c); void loadAround(); }} />
          : section === "play" ? <OnlineHome game={game} character={character} friends={friends} server={server} status={status} oneLook={oneLook} play={play} onAccount={onAccount} />
            : section === "friends" ? <OnlineFriendsPage friends={friends} onFriends={setFriends} />
              : <OnlineProfile character={character} oneLook={oneLook} hasAvatar={hasAvatar} myMatches={myMatches} trades={trades} coopMilestones={coopMilestones} play={play} onCharacter={setCharacter} />}
    </div>
  );
}
