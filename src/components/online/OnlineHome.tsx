import { useTranslation } from "react-i18next";
import { Act, Sk, Tag } from "../ui";
import { CartLabel, useLookName } from "./OnlineLook";
import type { Game } from "../../data/types";
import { TermsDialog } from "../account/LegalNotices";
import { versionText } from "../../lib/format";
import { cloudErrorText, onlinePlayBlocker, type AccountStatus, type OnlineCharacter, type OnlineFriends, type OnlineServerStatus } from "../../lib/cloud";
import type { OnlinePlay } from "./useOnlinePlay";

/** The Multiplayer side's home: who plays, « Play online », the server. */
export function OnlineHome({ game, character, friends, server, status, oneLook, play, onAccount }: {
  game: Game; character: OnlineCharacter; friends: OnlineFriends | null; server: OnlineServerStatus | null; status: AccountStatus;
  oneLook: boolean; play: OnlinePlay; onAccount: () => void;
}) {
  const { t } = useTranslation();
  const lookName = useLookName();
  const onlineFriendsCount = friends?.friends.filter((f) => f.online).length ?? 0;
  const incomingCount = friends?.incomingRequests.length ?? 0;
  const blocker = onlinePlayBlocker(status.profile, game.id, character.cartridge);
  const waitMinutes = play.queue?.estimatedWaitSecs ? Math.max(1, Math.round(play.queue.estimatedWaitSecs / 60)) : null;
  const editionName = (code: string) => {
    const v = versionText(t, code);
    return [v.game, v.region].filter(Boolean).join(" — ") || code;
  };
  return (
    <>
      <div className="card mp-hero">
        <div className="mp-hero-who">
          <b className="mp-hero-name">{character.name}</b>
          <div className="mp-hero-meta">
            <span>{character.teamName}</span>
            {!oneLook && <Tag tone="info" title={t("online.look.title")}>{lookName(character.look)}</Tag>}
            <CartLabel code={character.cartridge} />
          </div>
          {(onlineFriendsCount > 0 || incomingCount > 0) && (
            <div className="mp-hero-social">
              {onlineFriendsCount > 0 && <Tag tone="ok">{t("multi.play.friendsOnline", { count: onlineFriendsCount })}</Tag>}
              {incomingCount > 0 && <Tag tone="warn">{t("multi.play.requests", { count: incomingCount })}</Tag>}
            </div>
          )}
        </div>
        <div className="mp-hero-play">
          {play.phase === "queued" ? (
            <Sk size="lg" onClick={() => void play.cancel()}>{t("online.play.cancel")}</Sk>
          ) : (
            <Act
              icon="bolt"
              label={play.phase === "checking" ? t("multi.home.connecting") : play.phase === "playing" ? t("multi.home.playing") : play.error ? t("online.play.retry") : t("online.play.button")}
              busy={play.phase === "checking"}
              disabled={blocker !== null || play.phase !== "idle" || server?.enabled === false}
              onClick={() => void play.start()}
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
      {play.terms.notice && <TermsDialog notice={play.terms.notice} status={status} onAccepted={play.terms.accepted} onLater={play.terms.later} />}
      {play.edition.ask && (
        <div className="cloud-bar-note mp-edition" role="alertdialog" aria-label={t("online.ie2.editionTitle")}>
          <b>{t("online.ie2.editionTitle")}</b>
          <p>{t("online.ie2.editionText", { character: editionName(character.cartridge), game: editionName(game.id) })}</p>
          <label className="dont-ask">
            <input type="checkbox" checked={play.edition.dontAsk} onChange={(e) => play.edition.setDontAsk(e.target.checked)} />
            <span>{t("saves.dontAskAgain")}</span>
          </label>
          <div className="mp-look-actions">
            <Sk size="sm" on icon="bolt" onClick={play.edition.playAnyway}>{t("saves.playAnyway")}</Sk>
            <Sk size="sm" onClick={play.edition.cancel}>{t("app.cancel")}</Sk>
          </div>
        </div>
      )}
      {blocker === "cartridge" && <div className="cloud-bar-err">{t("online.play.wrongGame", { character: versionText(t, character.cartridge).region, current: versionText(t, game.id).region })}</div>}
      {play.phase === "queued" && play.queue && (
        <div className="cloud-bar-note">
          {t("multi.home.queued", { position: play.queue.position ?? 1, total: play.queue.queueLen ?? play.queue.position ?? 1 })}
          {waitMinutes !== null && <> {t("online.play.queuedWait", { minutes: waitMinutes })}</>}
        </div>
      )}
      {play.error && <div className="cloud-bar-err">{play.error}</div>}
      {play.saveFailing && play.save?.error && <div className="cloud-bar-err">{cloudErrorText(play.save.error, t)}</div>}
      {play.note && play.phase === "idle" && <div className="cloud-bar-note">{play.note}</div>}
    </>
  );
}
