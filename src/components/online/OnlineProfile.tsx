import { Fragment, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "../ui";
import { AvatarBadge, AvatarEditor } from "./OnlineAvatar";
import { CartLabel, LookPicker, useLookName } from "./OnlineLook";
import { formatDate, formatRelativeDate, playTime } from "../../lib/format";
import { cloudErrorText, DEFAULT_LOOK, onlineSetAvatar, onlineSetLook, summarizeTradeOffer, type OnlineAvatar, type OnlineCharacter, type OnlineCoopMilestone, type OnlineMyMatches, type OnlineTradeReceipt } from "../../lib/cloud";
import { Card, Said } from "../account/parts";
import { useRequest } from "../account/useRequest";
import type { OnlinePlay } from "./useOnlinePlay";

type Setter = (c: OnlineCharacter) => void;

function tradeOffer(offer: unknown, t: TFunction): string {
  const s = summarizeTradeOffer(offer);
  return s.items === 0 ? t("online.social.tradeOfferNone") : t("online.social.tradeItems", { count: s.items, qty: s.totalQty });
}

/** The character: its look, its online save, its season, its trades and its chapters played together. */
export function OnlineProfile({ character, oneLook, hasAvatar, myMatches, trades, coopMilestones, play, onCharacter }: {
  character: OnlineCharacter; oneLook: boolean; hasAvatar: boolean; myMatches: OnlineMyMatches | null;
  trades: OnlineTradeReceipt[] | null; coopMilestones: OnlineCoopMilestone[] | null; play: OnlinePlay; onCharacter: Setter;
}) {
  const { t, i18n } = useTranslation();
  const lookName = useLookName();
  const req = useRequest();
  const [picking, setPicking] = useState(false);
  const [draft, setDraft] = useState<number>(DEFAULT_LOOK);
  const [building, setBuilding] = useState(false);
  const { save, saveFailing } = play;
  const saveLook = () => req.run(async () => {
    const look = await onlineSetLook(draft);
    onCharacter({ ...character, look });
    setPicking(false);
    return t("online.look.saved");
  });
  // The made-to-measure character (null removes it: the look is drawn again).
  const saveAvatar = (a: OnlineAvatar | null) => req.run(async () => {
    const avatar = await onlineSetAvatar(a);
    onCharacter({ ...character, avatar });
    setBuilding(false);
    return t(avatar ? "online.avatar.saved" : "online.avatar.removed");
  });
  const summary = (character.save?.summary ?? {}) as Record<string, unknown>;
  const num = (k: string) => (typeof summary[k] === "number" ? (summary[k] as number) : null);
  const frames = num("play_frames");
  const played = myMatches ? myMatches.rating.wins + myMatches.rating.draws + myMatches.rating.losses : 0;
  return (
    <>
      <div className="card mp-character">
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
            <Tag tone="info" size="lg">{lookName(picking ? draft : character.look)}</Tag>
            {!picking && (
              <Sk size="sm" icon="jersey" onClick={() => { setDraft(character.look); req.setNotice(null); setPicking(true); }}>
                {t("online.look.change")}
              </Sk>
            )}
          </div>
          {picking && (
            <>
              <LookPicker value={draft} looks={character.looks} disabled={req.busy} onPick={setDraft} />
              <div className="mp-look-actions">
                <Sk size="sm" on icon="check" disabled={req.busy || draft === character.look} onClick={() => void saveLook()}>{t("online.look.save")}</Sk>
                <Sk size="sm" disabled={req.busy} onClick={() => setPicking(false)}>{t("online.look.cancel")}</Sk>
              </div>
              <p className="cloud-muted">{t("online.look.hint")}</p>
            </>
          )}
          <Said req={req} />
        </div>
          </>
        )}
        {hasAvatar && (
          <>
        <div className="mp-look mp-avatar">
          <div className="mp-look-head">
            <span>{t("online.avatar.title")}</span>
            {character.avatar && <Tag tone="ok" size="lg">{t("online.avatar.on")}</Tag>}
            {!building && (
              <Sk size="sm" icon="pen" onClick={() => { req.setNotice(null); setBuilding(true); }}>
                {t(character.avatar ? "online.avatar.editAgain" : "online.avatar.edit")}
              </Sk>
            )}
          </div>
          {building ? (
            <AvatarEditor cartridge={character.cartridge} look={character.look} value={character.avatar} busy={req.busy}
              onSave={(a) => void saveAvatar(a)} onRemove={() => void saveAvatar(null)} onCancel={() => setBuilding(false)} />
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

      <Card title={t("multi.save.title")} side={saveFailing ? <Tag tone="warn">{t("multi.save.session.stopped")}</Tag> : save?.running && <Tag tone="ok">{t("multi.save.live")}</Tag>}>
        {character.save ? (
          <dl className="cloud-kv">
            <dt>{t("multi.save.lastUpload")}</dt>
            <dd title={formatDate(character.save.savedAt, i18n.language)}>{formatRelativeDate(character.save.savedAt, t, i18n.language)}</dd>
            {frames !== null && <><dt>{t("multi.save.playTime")}</dt><dd>{playTime(t, Math.floor(frames / 3600))}</dd></>}
            {(["chapter", "level", "members"] as const).map((k) => num(k) !== null && <Fragment key={k}><dt>{t(`multi.save.${k}`)}</dt><dd>{num(k)}</dd></Fragment>)}
          </dl>
        ) : <p>{t("multi.save.noneDesc")}</p>}
        {saveFailing && save?.error && <div className="cloud-bar-err">{cloudErrorText(save.error, t)}</div>}
        <p className="opt-note">{t("multi.save.rules")}</p>
      </Card>

      {myMatches && played > 0 && (
        <Card title={t("online.pvp.ratingTitle")} side={<Tag>{t("online.pvp.seasonBadge", { season: myMatches.rating.season })}</Tag>}>
          <dl className="cloud-kv">
            <dt>{t("online.pvp.elo")}</dt><dd>{myMatches.rating.elo}</dd>
            <dt>{t("online.pvp.record")}</dt>
            <dd>{t("online.pvp.wdlRecord", { wins: myMatches.rating.wins, draws: myMatches.rating.draws, losses: myMatches.rating.losses })}</dd>
          </dl>
        </Card>
      )}

      {!!trades?.length && (
        <Card title={t("online.social.tradesTitle")} side={<Tag count>{trades.length}</Tag>}>
          <div className="items">
            {trades.map((tr) => (
              <div key={tr.id} className="item">
                <div className="item-tx">
                  <b>{t("online.social.tradeWith", { name: tr.partnerName })} {tr.partnerCartridge && <CartLabel code={tr.partnerCartridge} />}</b>
                  <small>{t("online.social.tradeSummary", { given: tradeOffer(tr.given, t), received: tradeOffer(tr.received, t) })}</small>
                </div>
                <small title={formatDate(tr.completedAt, i18n.language)}>{formatRelativeDate(tr.completedAt, t, i18n.language)}</small>
              </div>
            ))}
          </div>
        </Card>
      )}

      {!!coopMilestones?.length && (
        <Card title={t("online.social.coopTitle")} side={<Tag count>{coopMilestones.length}</Tag>}>
          <div className="items">
            {coopMilestones.map((ms) => (
              <div key={ms.id} className="item">
                <div className="item-tx item-line">
                  <Tag tone="ok">{t("online.social.coopChapter", { chapter: ms.chapter })}</Tag>
                  {ms.leaderCharacterId === character.id && <Tag tone="warn">{t("online.social.coopLeaderBadge")}</Tag>}
                  <Tag>{t("online.social.coopParticipants", { count: ms.participantCount })}</Tag>
                </div>
                <small title={formatDate(ms.recordedAt, i18n.language)}>{formatRelativeDate(ms.recordedAt, t, i18n.language)}</small>
              </div>
            ))}
          </div>
        </Card>
      )}
    </>
  );
}
