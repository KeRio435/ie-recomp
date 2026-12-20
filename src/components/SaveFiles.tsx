// The files kept aside or beside the lists: the deleted saves (saves/deleted/) and the
// uninstalled mods (mods/.deleted/) to put back, and the quick saves (savestates/) of the
// version played, by set of mods, to delete.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import { Confirm } from "./Dialogs";
import { Art } from "../lib/art";
import { ago, cssUrl, playTime, saveName, size } from "../lib/format";
import { useModalClose } from "../lib/nav";
import type { QuickSave } from "../data/source";
import type { Mod, Save } from "../data/types";
import { Icon } from "../icons/Icon";

/** The deleted saves: each one can be put back in the list. */
export function DeletedSaves({ list, onRestore, onClose, folder3ds }: {
  list: Save[] | null; onRestore: (s: Save) => void; onClose: () => void;
  /** A 3DS edition (Inazuma Eleven 3): its folder of saves set aside (`saves/<stem>/save-backups/`). */
  folder3ds?: string;
}) {
  const { t, i18n } = useTranslation();
  useModalClose(onClose);
  return (
    <div className="vp modal confirm backups" role="dialog" aria-modal="true">
      <div className="hd"><h2>{t("saves.deletedTitle")}</h2></div>
      <div className="bd">
        {list === null ? null : list.length === 0 ? <p>{t("saves.deletedNone")}</p> : (
          <div className="blist">
            {list.map((s) => (
              <div key={s.id} className="brow">
                <Art id={s.art} className="bthumb" />
                <div className="tx"><b>{saveName(t, s)}</b>
                  <small>{t("saves.deletedInfo", { level: s.level, time: playTime(t, s.playMinutes), when: ago(t, s.lastPlayed, i18n.language) })}</small></div>
                <Sk size="sm" icon="refresh" onClick={() => onRestore(s)}>{t("saves.restore")}</Sk>
              </div>
            ))}
          </div>
        )}
        <p className="hint">{folder3ds ? t("saves.deletedHint3ds", { folder: folder3ds }) : t("saves.deletedHint")}</p>
      </div>
      <div className="ft"><Sk size="lg" onClick={onClose}>{t("app.close")}</Sk></div>
    </div>
  );
}

/** The quick saves, by set of mods; deleting asks first (it cannot be undone). */
export function QuickSaves({ list, onDelete, onClose, ctr = false }: {
  list: QuickSave[] | null; onDelete: (ids: string[]) => void; onClose: () => void;
  /** A 3DS game (Inazuma Eleven 3): its engine keeps one set of slots, whatever the mods. */
  ctr?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [asking, setAsking] = useState<{ ids: string[]; text: string } | null>(null);
  useModalClose(onClose, !asking);
  const sets = [...new Set((list ?? []).map((s) => s.mods))];
  const when = (ms: number) => {
    const d = new Date(ms);
    return `${ago(t, d.toISOString(), i18n.language)} · ${new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }).format(d)}`;
  };
  // A set of mods by the names the game wrote down for it, else by its fingerprint.
  const setName = (mods: string | null) => {
    if (!mods) return t(ctr ? "saves.states.thisEdition" : "saves.states.noMods");
    const names = (list ?? []).find((s) => s.mods === mods && s.modNames?.length)?.modNames;
    return names ? t("saves.states.withNamedMods", { names: names.join(", ") }) : t("saves.states.withMods", { set: mods.slice(0, 8) });
  };
  if (asking) return (
    <Confirm danger title={t("saves.states.deleteTitle")} text={asking.text} ok={t("saves.delete")}
      onOk={() => { onDelete(asking.ids); setAsking(null); }} onCancel={() => setAsking(null)} />
  );
  return (
    <div className="vp modal confirm backups states" role="dialog" aria-modal="true">
      <div className="hd"><h2>{t("saves.states.title")}</h2></div>
      <div className="bd">
        {list === null ? null : list.length === 0 ? <p>{t("saves.states.none")}</p> : (
          <div className="blist">
            {sets.map((mods) => {
              const group = list.filter((s) => s.mods === mods);
              return (
                <div key={mods ?? ""} className="bgroup">
                  <div className="bgroup-hd"><h3>{setName(mods)}</h3>
                    {group.length > 1 && <Sk size="sm" red icon="trash" onClick={() => setAsking({ ids: group.map((s) => s.id), text: t("saves.states.deleteAllText", { count: group.length, set: setName(mods) }) })}>{t("saves.states.deleteAll")}</Sk>}
                  </div>
                  {group.map((s) => (
                    <div key={s.id} className="brow">
                      {s.src ? <i className="bthumb real" style={{ backgroundImage: cssUrl(s.src) }} /> : <Art id={s.art ?? ""} className="bthumb" />}
                      <div className="tx"><b>{t("saves.states.slot", { n: s.slot })}{s.damaged && <i className="badge">{t("saves.states.damaged").toUpperCase()}</i>}</b>
                        <small>{[when(s.saved), s.place, size(t, s.size, i18n.language)].filter(Boolean).join(" · ")}</small></div>
                      <Sk size="sm" red icon="trash" className="icon-only" title={t("saves.delete")}
                        onClick={() => setAsking({ ids: [s.id], text: t("saves.states.deleteText", { n: s.slot, set: setName(mods) }) })} />
                    </div>
                  ))}
                </div>
              );
            })}
          </div>
        )}
        <p className="hint">{t(ctr ? "saves.states.hint3ds" : "saves.states.hint")}</p>
      </div>
      <div className="ft"><Sk size="lg" onClick={onClose}>{t("app.close")}</Sk></div>
    </div>
  );
}

/** The uninstalled mods (mods/.deleted/): each one can be put back, turned off. */
export function DeletedMods({ list, onRestore, onClose }: { list: Mod[] | null; onRestore: (m: Mod) => void; onClose: () => void }) {
  const { t } = useTranslation();
  useModalClose(onClose);
  return (
    <div className="vp modal confirm backups" role="dialog" aria-modal="true">
      <div className="hd"><h2>{t("mods.deletedTitle")}</h2></div>
      <div className="bd">
        {list === null ? null : list.length === 0 ? <p>{t("mods.deletedNone")}</p> : (
          <div className="blist">
            {list.map((m) => (
              <div key={m.id} className="brow">
                <Icon name="mods" />
                <div className="tx"><b>{m.name}</b><small>{[m.version && `v${m.version}`, m.author, m.id].filter(Boolean).join(" · ")}</small></div>
                <Sk size="sm" icon="refresh" onClick={() => onRestore(m)}>{t("saves.restore")}</Sk>
              </div>
            ))}
          </div>
        )}
        <p className="hint">{t("mods.deletedHint")}</p>
      </div>
      <div className="ft"><Sk size="lg" onClick={onClose}>{t("app.close")}</Sk></div>
    </div>
  );
}
