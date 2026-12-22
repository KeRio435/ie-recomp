// The mods of the version played: the list, turning them on, installing, uninstalling, and the
// questions asked on the way. The dialogs come with them (App.tsx draws `dialogs`).
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Confirm, type Note } from "../components/Dialogs";
import { DeletedMods } from "../components/SaveFiles";
import { DontAsk } from "./DontAsk";
import { installMod, loadDeletedMods, loadMods, moveMod, restoreMod, setModEnabled, uninstallMod } from "../data/source";
import type { Mod } from "../data/types";
import { errorText } from "../lib/errors";
import { needsTrustPrompt, trustNative } from "../lib/nativeMods";

/** `shown`: the Mods page is open (the mods are read again: one may have been dropped into the
 *  folder); `gameId`: the version played. */
export function useMods({ shown, gameId, setNote }: { shown: boolean; gameId: string; setNote: (n: Note) => void }) {
  const { t } = useTranslation();
  const fail = (e: unknown) => setNote({ text: errorText(e, t), error: true });
  const [mods, setMods] = useState<Mod[]>([]);
  useEffect(() => { if (shown) loadMods().then(setMods).catch((e) => console.error("Could not read the mods", e)); }, [shown]);
  // A native mod (code) asks first, the first time each build of it is turned on (lib/nativeMods.ts).
  const [trustAsk, setTrustAsk] = useState<Mod | null>(null);
  const [trustDont, setTrustDont] = useState(false);
  const toggleMod = (id: string, on: boolean) => {
    const target = mods.find((m) => m.id === id);
    if (needsTrustPrompt(target, on)) { setTrustDont(false); setTrustAsk(target ?? null); return; }
    applyModToggle(id, on);
  };
  const applyModToggle = (id: string, on: boolean) => {
    setMods((list) => list.map((m) => (m.id === id ? { ...m, enabled: on } : m)));
    // Read again: an enabled mod goes last in the load order, and the conflicts change.
    setModEnabled(id, on).catch(fail).finally(() => { loadMods().then(setMods).catch(() => {}); });
  };
  const [uninstalling, setUninstalling] = useState<Mod | null>(null);
  const reloadMods = useCallback(() => loadMods().then(setMods), []);
  // The uninstalled mods (mods/.deleted/), read when the Mods page opens and after each change.
  const [deletedMods, setDeletedMods] = useState<Mod[] | null>(null);
  const [modBin, setModBin] = useState(false);
  const reloadDeletedMods = () => loadDeletedMods().then(setDeletedMods).catch(() => setDeletedMods([]));
  useEffect(() => { if (shown) void reloadDeletedMods(); }, [shown, gameId]);
  const onMoveMod = (id: string, step: 1 | -1) => moveMod(id, step).then(reloadMods).catch(fail);
  const onRestoreMod = (m: Mod) => restoreMod(m.id).then(reloadMods).then(() => { setNote({ text: t("mods.restored", { name: m.name }) }); return reloadDeletedMods(); }).catch(fail);
  const onInstallMod = useCallback((path?: string) => {
    installMod(path).then((r) => {
      if (!r) return;
      return loadMods().then(setMods).then(() => setNote({ text: t(r.replaced ? "mods.replacedDone" : "mods.installDone", { name: r.name }) }));
    }).catch((e) => setNote({ text: errorText(e, t), error: true }));
  }, [setNote, t]);
  const doUninstall = (m: Mod) => {
    setUninstalling(null);
    uninstallMod(m.id).then(reloadMods).then(() => { setNote({ text: t("mods.uninstalled", { name: m.name }) }); return reloadDeletedMods(); }).catch(fail);
  };

  const open = !!(trustAsk || uninstalling || modBin);
  const close = () => { setTrustAsk(null); setUninstalling(null); setModBin(false); };
  const dialogs = (
    <>
      {modBin && <>
        <div className="veil" onClick={() => setModBin(false)} />
        <DeletedMods list={deletedMods} onRestore={onRestoreMod} onClose={() => setModBin(false)} />
      </>}
      {trustAsk?.native && <>
        <div className="veil" onClick={() => setTrustAsk(null)} />
        <Confirm safe title={t("mods.native.trustTitle", { name: trustAsk.name })} ok={t("mods.native.trustOk")}
          onOk={() => { const m = trustAsk; setTrustAsk(null); if (trustDont && m.native) trustNative(m.native.hash); applyModToggle(m.id, true); }}
          onCancel={() => setTrustAsk(null)} text={t("mods.native.trustText")}>
          <p className="native-trust-hooks">{t("mods.native.trustHooks", { count: trustAsk.native.hooks.reduce((n, h) => n + h.targets.length, 0) })}</p>
          <DontAsk on={trustDont} onChange={setTrustDont} />
        </Confirm>
      </>}
      {uninstalling && <>
        <div className="veil" onClick={() => setUninstalling(null)} />
        <Confirm danger title={t("mods.uninstallTitle")} ok={t("mods.uninstall")} onOk={() => doUninstall(uninstalling)} onCancel={() => setUninstalling(null)}
          text={t("mods.uninstallText", { name: uninstalling.name })} />
      </>}
    </>
  );
  return {
    mods, reload: reloadMods, toggle: toggleMod, install: onInstallMod, uninstall: setUninstalling, move: onMoveMod,
    deleted: deletedMods?.length ?? 0, openDeleted: () => setModBin(true), open, close, dialogs,
  };
}
