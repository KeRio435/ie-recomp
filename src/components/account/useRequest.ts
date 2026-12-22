// One request at a time to the account server: busy, then the error or the word to say. Every part of
// the account and of the online side works this way.
import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { cloudErrorText } from "../../lib/cloud";

/** False once the component is gone: an answer that comes later changes nothing. */
export function useMounted(): RefObject<boolean> {
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  return mounted;
}

export interface Request {
  busy: boolean; error: string | null; notice: string | null;
  setError: (e: string | null) => void; setNotice: (n: string | null) => void;
  /** Runs `action`; what it returns is said, what it throws is shown in the player's language. */
  run: (action: () => Promise<string | null | void>) => Promise<void>;
}

export function useRequest(): Request {
  const { t } = useTranslation();
  const mounted = useMounted();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const run = useCallback(async (action: () => Promise<string | null | void>) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const said = await action();
      if (mounted.current) setNotice(said ?? null);
    } catch (e) {
      if (mounted.current) { setNotice(null); setError(cloudErrorText(e, t)); }
    } finally {
      if (mounted.current) setBusy(false);
    }
  }, [mounted, t]);
  return { busy, error, notice, setError, setNotice, run };
}
