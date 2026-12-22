import { useState, type FormEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag } from "../ui";
import { CartLabel } from "./OnlineLook";
import { formatDate, formatRelativeDate } from "../../lib/format";
import { onlineAcceptFriendRequest, onlineFriends, onlineRemoveFriend, onlineSendFriendRequest, sortOnlineFriends, type OnlineFriends } from "../../lib/cloud";
import { Card, Said } from "../account/parts";
import { useRequest } from "../account/useRequest";

/** A player in one of the lists: the name, the cartridge, and what can be done. */
function Player({ name, cartridge, online, since, children }: { name: string; cartridge?: string | null; online?: boolean; since?: string; children: ReactNode }) {
  const { t, i18n } = useTranslation();
  return (
    <div className={`item${online ? " is-ok" : ""}`}>
      <div className="item-tx item-line">
        {online !== undefined && <Tag tone={online ? "ok" : "neutral"}>{t(online ? "online.social.statusOnline" : "online.social.statusOffline")}</Tag>}
        <b>{name}</b>
        {cartridge && <CartLabel code={cartridge} />}
        {since && <small title={formatDate(since, i18n.language)}>{formatRelativeDate(since, t, i18n.language)}</small>}
      </div>
      <div className="actions">{children}</div>
    </div>
  );
}

/** Friends: add one by name, answer the requests, remove one. */
export function OnlineFriendsPage({ friends, onFriends }: { friends: OnlineFriends | null; onFriends: (f: OnlineFriends | null) => void }) {
  const { t } = useTranslation();
  const req = useRequest();
  const [input, setInput] = useState("");
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const reload = async () => onFriends(await onlineFriends().catch(() => friends));
  const add = (e: FormEvent) => {
    e.preventDefault();
    return req.run(async () => {
      const receipt = await onlineSendFriendRequest({ targetName: input });
      setInput("");
      await reload();
      return t("online.social.requestSentNotice", { name: receipt.targetName });
    });
  };
  const accept = (id: string) => req.run(async () => { await onlineAcceptFriendRequest(id); await reload(); return t("online.social.requestAcceptedNotice"); });
  const remove = (id: string) => req.run(async () => { setConfirmRemove(null); await onlineRemoveFriend(id); await reload(); return t("online.social.friendRemovedNotice"); });
  const list = friends ? sortOnlineFriends(friends.friends) : [];
  const incoming = friends?.incomingRequests ?? [], outgoing = friends?.outgoingRequests ?? [];
  return (
    <>
      <Said req={req} />
      <Card title={t("online.social.friendsTitle")}
        side={<>{friends && <Tag tone={list.some((f) => f.online) ? "ok" : "neutral"}>{t("online.social.friendsCount", { online: list.filter((f) => f.online).length, total: list.length })}</Tag>}
          <Sk size="sm" icon="refresh" disabled={req.busy} onClick={() => void req.run(async () => onFriends(await onlineFriends()))}>{t("online.pvp.refresh")}</Sk></>}>
        <form className="social-inline-form" onSubmit={(e) => void add(e)}>
          <label className="cloud-field-label social-grow">
            <span>{t("online.social.addFriendLabel")}</span>
            <input className="field sm" maxLength={24} placeholder={t("online.social.addFriendPlaceholder")} value={input} onChange={(e) => setInput(e.target.value)} />
          </label>
          <Sk size="sm" on type="submit" disabled={req.busy || !input.trim()}>{t("online.social.addFriendButton")}</Sk>
        </form>
        {incoming.length > 0 && <h4>{t("online.social.incomingTitle", { count: incoming.length })}</h4>}
        {incoming.length > 0 && <div className="items">{incoming.map((r) => (
          <Player key={r.id} name={r.name} cartridge={r.cartridge} since={r.createdAt}>
            <Sk size="sm" on icon="check" disabled={req.busy} onClick={() => void accept(r.id)}>{t("online.social.accept")}</Sk>
            <Sk size="sm" disabled={req.busy} onClick={() => void remove(r.id)}>{t("online.social.decline")}</Sk>
          </Player>
        ))}</div>}
        {list.length > 0 && <h4>{t("online.social.acceptedTitle", { count: list.length })}</h4>}
        {list.length > 0 && <div className="items">{list.map((f) => (
          <Player key={f.id} name={f.name} cartridge={f.cartridge} online={f.online}>
            {confirmRemove === f.id ? <>
              <Sk size="sm" red disabled={req.busy} onClick={() => void remove(f.id)}>{t("online.social.removeConfirm")}</Sk>
              <Sk size="sm" disabled={req.busy} onClick={() => setConfirmRemove(null)}>{t("online.look.cancel")}</Sk>
            </> : <Sk size="sm" disabled={req.busy} onClick={() => setConfirmRemove(f.id)}>{t("online.social.removeFriend")}</Sk>}
          </Player>
        ))}</div>}
        {outgoing.length > 0 && <h4>{t("online.social.outgoingTitle", { count: outgoing.length })}</h4>}
        {outgoing.length > 0 && <div className="items">{outgoing.map((r) => (
          <Player key={r.id} name={r.name} cartridge={r.cartridge} since={r.createdAt}>
            <Sk size="sm" disabled={req.busy} onClick={() => void remove(r.id)}>{t("online.social.cancelRequest")}</Sk>
          </Player>
        ))}</div>}
        {!list.length && !incoming.length && !outgoing.length && <p className="cloud-muted">{t("online.social.friendsEmpty")}</p>}
      </Card>
    </>
  );
}
