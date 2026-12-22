import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Note } from "../../components/Dialogs";
import { Tag, Toggle } from "../../components/ui";
import { CHAT_CHANNEL_CHOICES, FRIEND_REQUEST_CHOICES, onlinePreferences, onlineSetPreferences, type OnlinePreferences, type OnlinePreferencesPatch } from "../../lib/cloud";
import { errorText } from "../../lib/errors";
import { Group, Opt, Pick } from "./rows";

/** Settings › Online (Multiplayer side only): the player's preferences, saved on the account by
 *  the server. Appear offline and friend requests are applied by the server at once; the names,
 *  the chat and the friend notices go to the game at its next launch. The chat filter is shown,
 *  never settable (a strict filter that cannot be turned off). */
export function OnlinePrefsSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t } = useTranslation();
  const [p, setP] = useState<OnlinePreferences | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    onlinePreferences().then((v) => { if (alive) setP(v); }).catch(() => { if (alive) setFailed(true); });
    return () => { alive = false; };
  }, []);
  const change = (patch: OnlinePreferencesPatch) => {
    if (!p) return;
    const before = p;
    setP({ ...p, ...patch });
    onlineSetPreferences(patch).then(setP).catch((e) => { setP(before); onNote({ text: errorText(e, t), error: true }); });
  };
  if (failed) return <p className="opt-note">{t("settings.online.unavailable")}</p>;
  if (!p) return null;
  const channels = CHAT_CHANNEL_CHOICES.filter((c) => c !== "global" || !p.chatRestrictedByAge);
  return (
    <>
      <Group>{t("settings.online.privacy")}</Group>
      <Opt k="online.appearOffline"><Toggle on={p.appearOffline} onChange={(v) => change({ appearOffline: v })} /></Opt>
      <Opt k="online.friendRequests"><Pick values={[...FRIEND_REQUEST_CHOICES]} labels={FRIEND_REQUEST_CHOICES.map((c) => t(`settings.online.friendRequests.choices.${c}`))}
        value={p.friendRequests} onChange={(v) => change({ friendRequests: v as OnlinePreferences["friendRequests"] })} /></Opt>
      <Opt k="online.friendOnlineNotify"><Toggle on={p.friendOnlineNotify} onChange={(v) => change({ friendOnlineNotify: v })} /></Opt>
      <Group>{t("settings.online.inGame")}</Group>
      <Opt k="online.showNames"><Toggle on={p.showNames} onChange={(v) => change({ showNames: v })} /></Opt>
      <Opt k="online.chatBubbles"><Toggle on={p.chatBubbles} onChange={(v) => change({ chatBubbles: v })} /></Opt>
      <Opt k="online.chatChannel" desc={p.chatRestrictedByAge ? t("settings.online.chatChannel.descYoung") : undefined}>
        <Pick values={[...channels]} labels={channels.map((c) => t(`settings.online.chatChannel.choices.${c}`))}
          value={p.defaultChatChannel === "global" && p.chatRestrictedByAge ? "local" : p.defaultChatChannel}
          onChange={(v) => change({ defaultChatChannel: v as OnlinePreferences["defaultChatChannel"] })} /></Opt>
      <Opt k="online.chatFilter"><Tag>{t("settings.online.chatFilter.always")}</Tag></Opt>
      <p className="opt-note">{t("settings.online.note")}</p>
    </>
  );
}
