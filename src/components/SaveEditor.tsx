// The save editor (roadmap 2.3.d, 3.1, 4.1): confirmed fields of IE2 (`docs/modding/IE2-SAVE.md`)
// and European IE1 (`docs/modding/IE1-SAVE.md`: points, items, player levels, plus IE1 in-game
// system settings). Opened from the Saves page; a safety copy is made before each change, the save
// is permanently marked as modified (decision 0011), and the previous copy can be restored from here.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import { useDialogFocus } from "./Dialogs";
import { VirtualList } from "./VirtualList";
import { Icon } from "../icons/Icon";
import { errorText } from "../lib/errors";
import { playTime } from "../lib/format";
import { useModalClose } from "../lib/nav";
import { restoreBackup } from "../data/source";
import { ITEM_MAX, LEVEL_MAX, MONEY_MAX, readSave, writeSave, type SaveEdit, type SaveView } from "../data/saveEdit";
import type { Save } from "../data/types";
import "../styles/save-edit.css";

/** Tells App.tsx to read the saves again (the summary or marks may have changed). */
export const SAVES_CHANGED = "ie-saves-changed";

type Tab = "money" | "items" | "team" | "system";

/** The button of the Saves page and its window. */
export function SaveEditButton({ save, running, unchecked }: { save: Save; running: boolean; unchecked?: boolean }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Sk size="lg" icon="sliders" className={`icon-only${unchecked ? " se-off" : ""}`} title={t(unchecked ? "saveEdit.region" : "saveEdit.button")} onClick={() => setOpen(true)} />
      {/* Over the whole window, as the other dialogs of App.tsx (the page's panels are positioned). */}
      {open && createPortal(<>
        <div className="veil" onClick={() => setOpen(false)} />
        <SaveEditor save={save} running={running} onClose={() => setOpen(false)} />
      </>, document.querySelector(".app") ?? document.body)}
    </>
  );
}

const inRange = (v: string, max: number, min = 0) => /^\d+$/.test(v) && +v >= min && +v <= max;

export function SaveEditor({ save, running, onClose }: { save: Save; running: boolean; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const [view, setView] = useState<SaveView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("money");
  // Shared confirmed fields (IE1 and IE2), as text (checked before saving).
  const [money, setMoney] = useState(""), [friendship, setFriendship] = useState("");
  const [items, setItems] = useState<Record<number, string>>({});
  const [levels, setLevels] = useState<Record<number, string>>({});
  const [adding, setAdding] = useState("");
  // IE1 verified system settings (0x9CA sound output, 0x9CB B button; 0 or 1).
  const [sound, setSound] = useState<number | null>(null);
  const [bButton, setBButton] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [copy, setCopy] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  // Focus in the dialog: Tab stays inside, Esc / B closes it and returns focus to the opener.
  const box = useRef<HTMLDivElement>(null);
  const tabsRef = useRef<HTMLDivElement>(null);
  useDialogFocus(box, true);
  useModalClose(onClose);

  const load = () => readSave(save.id).then((v) => {
    setView(v); setError(null);
    setMoney(String(v.money)); setFriendship(String(v.friendship));
    setItems(Object.fromEntries(v.items.map((i) => [i.id, String(i.count)])));
    setLevels(Object.fromEntries(v.players.map((p) => [p.uid, String(p.level)])));
    setSound(v.ie1Settings ? v.ie1Settings.sound : null);
    setBButton(v.ie1Settings ? v.ie1Settings.bButton : null);
  }).catch((e) => setError(errorText(e, t)));
  useEffect(() => { void load(); }, [save.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const names = useMemo(() => new Map((view?.catalog ?? []).map(([id, name]) => [id, name])), [view]);
  const viewItemsById = useMemo(() => new Map((view?.items ?? []).map((i) => [i.id, i])), [view]);
  const viewPlayersByUid = useMemo(() => new Map((view?.players ?? []).map((p) => [p.uid, p])), [view]);
  const sortedItemIds = useMemo(() => Object.keys(items).map(Number).sort((a, b) => a - b), [items]);
  const sortedPlayers = useMemo(() => [...(view?.players ?? [])].sort((a, b) => (a.place || 999) - (b.place || 999)), [view]);
  const itemName = (id: number) => viewItemsById.get(id)?.name || names.get(id) || t("saveEdit.itemN", { id });

  // The changes, and whether every editable field is valid.
  const edit: SaveEdit = { items: [], levels: [] };
  let valid = true;
  if (view?.editable) {
    if (!inRange(money, MONEY_MAX) || !inRange(friendship, MONEY_MAX)) valid = false;
    else {
      if (+money !== view.money) edit.money = +money;
      if (+friendship !== view.friendship) edit.friendship = +friendship;
    }
    if (view.named) {
      for (const [id, v] of Object.entries(items)) {
        const existing = viewItemsById.get(+id);
        if (existing?.locked) continue;
        if (!inRange(v, ITEM_MAX)) { valid = false; continue; }
        if (+v !== (existing?.count ?? 0)) edit.items.push([+id, +v]);
      }
      for (const [uid, v] of Object.entries(levels)) {
        const existing = viewPlayersByUid.get(+uid);
        if (!existing?.editable) continue;
        if (!inRange(v, LEVEL_MAX, 1)) { valid = false; continue; }
        if (+v !== existing.level) edit.levels.push([+uid, +v]);
      }
    }
    if (view.game === "ie1" && view.ie1Settings) {
      if (sound !== null && sound !== view.ie1Settings.sound) edit.sound = sound;
      if (bButton !== null && bButton !== view.ie1Settings.bButton) edit.bButton = bButton;
    }
  }
  const changed = edit.money !== undefined || edit.friendship !== undefined || edit.items.length > 0 || edit.levels.length > 0
    || edit.sound !== undefined || edit.bButton !== undefined;

  const apply = () => {
    setBusy(true);
    setError(null);
    writeSave(save.id, edit)
      .then((c) => { setCopy(c); setDone(t("saveEdit.saved")); window.dispatchEvent(new Event(SAVES_CHANGED)); return load(); })
      .catch((e) => setError(errorText(e, t)))
      .finally(() => setBusy(false));
  };
  const restore = () => {
    if (!copy) return;
    setBusy(true);
    setError(null);
    restoreBackup(copy)
      .then(() => { setCopy(null); setDone(t("saveEdit.restored")); window.dispatchEvent(new Event(SAVES_CHANGED)); return load(); })
      .catch((e) => setError(errorText(e, t)))
      .finally(() => setBusy(false));
  };
  const add = () => {
    const id = +adding;
    if (!adding || id in items) return;
    setItems({ ...items, [id]: "1" });
    setAdding("");
  };

  const locked = running || !view?.editable;
  const field = (v: string, set: (s: string) => void, max: number, min = 0, label?: string) => {
    const ok = inRange(v, max, min);
    return (
      <input className={`field num${ok ? "" : " bad"}`} inputMode="numeric" value={v} disabled={locked} aria-label={label} aria-invalid={!ok}
        onChange={(e) => { setDone(null); set(e.target.value.trim()); }} />
    );
  };
  const tabs: Tab[] = view?.game === "ie1" ? ["money", "items", "team", "system"] : ["money", "items", "team"];
  const activeTab: Tab = tabs.includes(tab) ? tab : "money";
  const canApply = view != null && view.checked !== false && view.editable;
  const onDialogKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (canApply && !locked && !busy && valid && changed) apply();
    }
  };
  const onTabsKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    e.stopPropagation();
    const cur = tabs.indexOf(activeTab);
    const nextIdx = e.key === "Home" ? 0
      : e.key === "End" ? tabs.length - 1
      : (cur + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    setTab(tabs[nextIdx]);
    tabsRef.current?.querySelectorAll<HTMLButtonElement>("button")[nextIdx]?.focus();
  };
  const summaryCard = view?.summary && (
    <div className="se-summary">
      <div><small>{t("saveEdit.ie1Summary.player")}</small><b>{view.summary.player || "—"}</b></div>
      <div><small>{t("saveEdit.ie1Summary.team")}</small><b>{view.summary.team || "—"}</b></div>
      <div><small>{t("saveEdit.ie1Summary.chapter")}</small><b>{t("saves.chapterOf", { chapter: view.summary.chapter })}{view.summary.finished ? ` · ${t("saveEdit.ie1Summary.finished")}` : ""}</b></div>
      <div><small>{t("saves.level")}</small><b>{view.teamLevel}</b></div>
      <div><small>{t("saves.members")}</small><b>{view.summary.members}</b></div>
      <div><small>{t("saves.time")}</small><b>{playTime(t, Math.round(view.summary.playFrames / 3600))}</b></div>
    </div>
  );

  return (
    <div ref={box} tabIndex={-1} className="vp modal confirm save-edit" role="dialog" aria-modal="true" aria-labelledby={titleId} onKeyDown={onDialogKeyDown}>
      <div className="hd"><h2 id={titleId}>{t("saveEdit.title")}</h2><span>{save.name || save.player} · {t("saves.chapterOf", { chapter: save.chapter })}</span></div>
      <div className="bd">
        {running && <p className="se-note warn"><Icon name="info" /> {t("saveEdit.closeGame")}</p>}
        {view?.checked === false && <p className="se-note"><Icon name="lock" /> {t("saveEdit.region")}</p>}
        {view?.marks?.modified && <p className="se-note"><Icon name="info" /> {t("saveEdit.markedModified")}</p>}
        {view && view.checked !== false && !view.named && <p className="se-note"><Icon name="info" /> {t("saveEdit.noCartridge")}</p>}
        {error && <p className="se-note warn"><Icon name="info" /> {error}</p>}
        {view?.game === "ie1" && view.checked === false && summaryCard}
        {view && (view.game === "ie2" || view.checked !== false) && <>
          <div ref={tabsRef} className="se-tabs" role="tablist" onKeyDown={onTabsKeyDown}>
            {tabs.map((k) => <Sk key={k} size="sm" on={activeTab === k} onClick={() => setTab(k)}>{t(`saveEdit.tabs.${k}`)}</Sk>)}
          </div>
          {activeTab === "money" && <div className="se-money">
            <label><b>{t("saveEdit.money")}</b><small>{t("saveEdit.moneyHint")}</small>{field(money, setMoney, MONEY_MAX, 0, t("saveEdit.money"))}</label>
            <label><b>{t("saveEdit.friendship")}</b><small>{t("saveEdit.friendshipHint")}</small>{field(friendship, setFriendship, MONEY_MAX, 0, t("saveEdit.friendship"))}</label>
            <p className="hint">{t("saveEdit.moneyMax", { max: MONEY_MAX.toLocaleString(i18n.language) })}</p>
          </div>}
          {activeTab === "items" && <div className="se-items">
            <VirtualList
              items={sortedItemIds}
              itemHeight={50}
              gap={5}
              overscan={8}
              fallbackHeight={300}
              className="se-list"
              innerClassName="se-list-inner"
              resetKey={`${save.id}:items`}
              getKey={(id) => id}
              renderItem={(id) => {
                const it = viewItemsById.get(id);
                return (
                  <div className="brow">
                    <div className="tx"><b>{itemName(id)}</b><small>{it?.kind ? t(`editor.itemKinds.${it.kind}`, { defaultValue: it.kind }) : ""}{it?.locked ? ` · ${t("saveEdit.lockedItem")}` : ""}</small></div>
                    {it?.locked ? <span className="se-count"><Icon name="lock" /> {it.count}</span>
                      : view.named ? field(items[id], (v) => setItems((prev) => ({ ...prev, [id]: v })), ITEM_MAX, 0, itemName(id))
                        : <span className="se-count">{it?.count ?? items[id]}</span>}
                  </div>
                );
              }}
            />
            {view.catalog.length > 0 && <div className="se-add">
              <select className="field" value={adding} disabled={locked} onChange={(e) => setAdding(e.target.value)} aria-label={t("saveEdit.addItem")}>
                <option value="">{t("saveEdit.pickItem")}</option>
                {view.catalog.filter(([id]) => !(id in items)).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
              </select>
              <Sk size="sm" disabled={locked || !adding} onClick={add}>{t("saveEdit.addItem")}</Sk>
            </div>}
            <p className="hint">{t("saveEdit.itemsHint", { max: ITEM_MAX })}</p>
          </div>}
          {activeTab === "team" && <div className="se-team">
            <VirtualList
              items={sortedPlayers}
              itemHeight={50}
              gap={5}
              overscan={8}
              fallbackHeight={300}
              className="se-list"
              innerClassName="se-list-inner"
              resetKey={`${save.id}:team`}
              getKey={(p, i) => `${p.uid}-${p.place}-${i}`}
              renderItem={(p) => (
                <div className={`brow${p.place ? "" : " off"}`}>
                  <span className="se-place">{p.place || "–"}</span>
                  <div className="tx"><b>{p.name || t("saveEdit.playerN", { uid: p.uid })}</b><small>{t("saveEdit.xp", { xp: p.xp.toLocaleString(i18n.language) })}{p.place ? "" : ` · ${t("saveEdit.notInTeam")}`}</small></div>
                  <small className="se-lv">{t("saveEdit.level")}</small>
                  {p.editable && view.named ? field(levels[p.uid], (v) => setLevels((prev) => ({ ...prev, [p.uid]: v })), LEVEL_MAX, 1, p.name)
                    : <span className="se-count">{p.level}</span>}
                </div>
              )}
            />
            <p className="hint">{t("saveEdit.levelsHint", { level: view.teamLevel })}</p>
          </div>}
          {activeTab === "system" && view.game === "ie1" && <>
            {view.ie1Settings ? <div className="se-ie1">
              <div className="se-choice">
                <div className="tx"><b>{t("saveEdit.ie1Sound")}</b><small>{t("saveEdit.ie1SoundHint")}</small></div>
                <div className="se-btns">
                  <Sk size="sm" on={sound === 0} disabled={locked} onClick={() => { setDone(null); setSound(0); }}>{t("saveEdit.ie1SoundSpeakers")}</Sk>
                  <Sk size="sm" on={sound === 1} disabled={locked} onClick={() => { setDone(null); setSound(1); }}>{t("saveEdit.ie1SoundHeadphones")}</Sk>
                </div>
              </div>
              <div className="se-choice">
                <div className="tx"><b>{t("saveEdit.ie1BButton")}</b><small>{t("saveEdit.ie1BButtonHint")}</small></div>
                <div className="se-btns">
                  <Sk size="sm" on={bButton === 0} disabled={locked} onClick={() => { setDone(null); setBButton(0); }}>{t("saveEdit.ie1BButtonRun")}</Sk>
                  <Sk size="sm" on={bButton === 1} disabled={locked} onClick={() => { setDone(null); setBButton(1); }}>{t("saveEdit.ie1BButtonWalk")}</Sk>
                </div>
              </div>
            </div> : <p className="se-note"><Icon name="lock" /> {t("saveEdit.ie1SettingsUnavailable")}</p>}
            {summaryCard}
          </>}
        </>}
        {done && <p className="se-note ok"><Icon name="check" /> {done}</p>}
        <p className="hint">{t("saveEdit.safety")}</p>
      </div>
      <div className="ft">
        {canApply && <Sk size="lg" on icon="save" disabled={locked || busy || !valid || !changed} onClick={apply}>{t("saveEdit.apply")}</Sk>}
        {copy && <Sk size="lg" icon="refresh" disabled={running || busy} onClick={restore}>{t("saveEdit.restore")}</Sk>}
        <Sk size="lg" onClick={onClose}>{t("app.close")}</Sk>
      </div>
    </div>
  );
}
