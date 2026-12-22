import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { launcherSettings, setLauncherSettings } from "../../data/source";
import type { Game } from "../../data/types";
import { inTauri } from "../../lib/backend";
import { accountConsents, cloudErrorText, GAME_STARTED, isOtherIe2Edition, isTermsNotAccepted, legalNotices, type LegalNotice, onlinePlay, onlineQueueLeave, onlineSaveProgress, type OnlineCharacter, type OnlinePlayState, type OnlineSaveProgress, type OnlineSaveSynced } from "../../lib/cloud";
import { useMounted } from "../account/useRequest";

type Phase = "idle" | "checking" | "queued" | "playing";

/** How often the window asks again while the server is full (the place is kept meanwhile). */
const ONLINE_QUEUE_RETRY_MS = 5000;

/** « Play online »: one action that does every step (checks, queue, ticket, game), then the save
 *  sent back. `onSaved`: the server has a newer save of the character. */
export function useOnlinePlay({ game, character, onSaved }: { game: Game; character: OnlineCharacter | null | undefined; onSaved: () => void }) {
  const { t } = useTranslation();
  const mounted = useMounted();
  const [playPhase, setPlayPhase] = useState<Phase>("idle");
  const [playQueue, setPlayQueue] = useState<OnlinePlayState | null>(null);
  const [playError, setPlayError] = useState<string | null>(null);
  const [playNote, setPlayNote] = useState<string | null>(null);
  // The online save during the session: sent each time the game saves (at most every 3 minutes).
  const [saveProgress, setSaveProgress] = useState<OnlineSaveProgress | null>(null);
  const queueTimer = useRef<number | null>(null);
  // Feu ↔ Glace: one game, one world; the launcher warns before playing (never blocks), unless
  // the player ticked « Don't show this message again » (Settings › Advanced turns it back on).
  const [editionAsk, setEditionAsk] = useState(false);
  const [editionDontAsk, setEditionDontAsk] = useState(false);

  // The current terms, when they are not accepted yet: asked before going online, nowhere else.
  const [terms, setTerms] = useState<LegalNotice | null>(null);
  const termsToAccept = () => accountConsents()
    .then((c) => legalNotices(c).find((n) => n.docKind === "terms") ?? null)
    // No answer: the server has the last word when it opens the game.
    .catch(() => null);

  const stopQueueTimer = () => {
    if (queueTimer.current !== null) {
      window.clearTimeout(queueTimer.current);
      queueTimer.current = null;
    }
  };

  // Each attempt asks the launcher to do everything; while the server is full it answers with
  // the place in the queue and the window simply asks again a few seconds later.
  const attemptPlay = async (first: boolean) => {
    stopQueueTimer();
    if (first) {
      setPlayError(null);
      setPlayNote(null);
      setPlayPhase("checking");
    }
    try {
      const res = await onlinePlay();
      if (!mounted.current) return;
      if (res.status === "queued") {
        setPlayQueue(res);
        setPlayPhase("queued");
        queueTimer.current = window.setTimeout(() => void attemptPlay(false), ONLINE_QUEUE_RETRY_MS);
      } else {
        setPlayQueue(null);
        setPlayPhase("playing");
        window.dispatchEvent(new Event(GAME_STARTED));
      }
    } catch (e) {
      if (!mounted.current) return;
      setPlayQueue(null);
      setPlayPhase("idle");
      if (isTermsNotAccepted(e)) {
        const notice = await termsToAccept();
        if (!mounted.current) return;
        if (notice) { setTerms(notice); return; }
      }
      setPlayError(cloudErrorText(e, t));
    }
  };

  // « Play online »: the terms first, then the other IE2 edition than the character's asks first (Feu ↔ Glace).
  const startPlay = async () => {
    setPlayError(null);
    setPlayNote(null);
    setPlayPhase("checking");
    const notice = await termsToAccept();
    if (!mounted.current) return;
    if (notice) {
      setPlayPhase("idle");
      setTerms(notice);
      return;
    }
    await startAccepted();
  };

  const startAccepted = async () => {
    if (character && isOtherIe2Edition(game.id, character.cartridge)) {
      const warn = await launcherSettings().then((c) => c.warnOtherVersion !== false).catch(() => true);
      if (!mounted.current) return;
      if (warn) {
        setPlayPhase("idle");
        setEditionDontAsk(false);
        setEditionAsk(true);
        return;
      }
    }
    void attemptPlay(true);
  };

  const playOtherEdition = () => {
    setEditionAsk(false);
    if (editionDontAsk) {
      launcherSettings().then((c) => setLauncherSettings({ ...c, warnOtherVersion: false })).catch(() => {});
    }
    void attemptPlay(true);
  };

  const acceptedTerms = () => {
    setTerms(null);
    void startAccepted();
  };

  const laterTerms = () => {
    setTerms(null);
    setPlayNote(t("account.legal.declined"));
  };

  const cancelQueue = async () => {
    stopQueueTimer();
    setPlayPhase("idle");
    setPlayQueue(null);
    setPlayNote(t("online.play.leftQueue"));
    await onlineQueueLeave().catch(() => {});
  };

  // Leaving the window while waiting gives the place back.
  useEffect(() => () => {
    if (queueTimer.current !== null) {
      window.clearTimeout(queueTimer.current);
      queueTimer.current = null;
      void onlineQueueLeave().catch(() => {});
    }
  }, []);

  // After an online session the launcher sends the save back and says how it went.
  useEffect(() => {
    if (!inTauri) return;
    let off: (() => void) | null = null;
    let alive = true;
    void listen<OnlineSaveSynced>("online-save-synced", (ev) => {
      if (!mounted.current) return;
      setPlayPhase("idle");
      const r = ev.payload;
      if (!r.ok && r.retryInSecs) {
        setPlayError(t("online.play.saveRetry", { seconds: r.retryInSecs }));
        return;
      }
      if (r.ok && !r.unchanged) setPlayNote(t("online.play.saved"));
      else if (!r.ok) setPlayError(t("online.play.saveFailed", { error: cloudErrorText(r.error ?? "", t) }));
      onSaved();
    })
      .then((f) => { if (alive) off = f; else f(); })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, [t, onSaved, mounted]);


  // The online save sent while the game runs (signal written by the game at each save).
  useEffect(() => {
    if (!inTauri) return;
    let off: (() => void) | null = null;
    let alive = true;
    void onlineSaveProgress().then((p) => { if (alive && mounted.current) setSaveProgress(p); }).catch(() => {});
    void listen<OnlineSaveProgress>("online-save-progress", (ev) => {
      if (!mounted.current) return;
      setSaveProgress(ev.payload);
      if (ev.payload.state === "uploaded") {
        onSaved();
      }
    })
      .then((f) => { if (alive) off = f; else f(); })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, [onSaved, mounted]);

  const saveFailing = !!saveProgress && (saveProgress.stopped || saveProgress.state === "error");
  return {
    phase: playPhase, queue: playQueue, error: playError, note: playNote, save: saveProgress, saveFailing,
    start: startPlay, cancel: cancelQueue,
    terms: { notice: terms, accepted: acceptedTerms, later: laterTerms },
    edition: { ask: editionAsk, dontAsk: editionDontAsk, setDontAsk: setEditionDontAsk, playAnyway: playOtherEdition, cancel: () => setEditionAsk(false) },
  };
}
export type OnlinePlay = ReturnType<typeof useOnlinePlay>;
