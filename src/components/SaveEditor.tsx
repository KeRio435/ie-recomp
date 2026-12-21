// The save editor (roadmap 2.3.d, 3.1, 4.1, 7.1): confirmed fields of IE2 (`docs/modding/IE2-SAVE.md`),
// European IE1 (`docs/modding/IE1-SAVE.md`: points, items, player levels, 6 learnt special
// techniques, plus IE1 in-game system settings) and European IE3 on 3DS (`docs/IE3-SAVE.md` of the
// 3DS engine: points, names, owned items, levels, techniques and their use counters, training
// bonuses). Opened from the
// Saves page; a safety copy is made
// before each change, the save is permanently marked as modified (decision 0011), and the previous
// copy can be restored from here.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Sk } from "./ui";
import { useDialogFocus } from "./Dialogs";
import { VirtualList } from "./VirtualList";
import { Icon, LineIcon } from "../icons/Icon";
import { errorText } from "../lib/errors";
import { playTime } from "../lib/format";
import { useModalClose } from "../lib/nav";
import { foldQuery } from "../lib/virtualList";
import { restoreBackup } from "../data/source";
import {
  IE3_EVOLUTION_MAX,
  IE3_PLAYER_NAME_MAX,
  IE3_STAT_KEYS,
  IE3_TEAM_NAME_MAX,
  ITEM_MAX,
  LEVEL_MAX,
  MONEY_MAX,
  TECHNIQUE_KINDS,
  TECHNIQUE_SLOTS,
  buildSaveEdit,
  countLearnedTechniques,
  filterTechniques,
  inRange,
  ie3StatMax,
  initialEvolutionDraft,
  initialStatsDraft,
  initialTechniqueDraft,
  nameOk,
  normalizeTechniqueSlots,
  normalizeEvolutionUses,
  readSave,
  setEvolutionUse,
  setTechniqueSlot,
  techniqueSlotsEqual,
  writeSave,
  type Ie3StatKey,
  type SaveView,
  type TechniqueEntry,
  type TechniqueKind,
  type TechniqueSlots,
} from "../data/saveEdit";
import type { Save } from "../data/types";
import "../styles/save-edit.css";

/** Tells App.tsx to read the saves again (the summary or marks may have changed). */
export const SAVES_CHANGED = "ie-saves-changed";

type Tab = "money" | "items" | "team" | "system";
type TechFilter = "all" | TechniqueKind;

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

export function SaveEditor({ save, running, focusUid, onClose }: {
  save: Save; running: boolean;
  /** Opens on the Team tab with this player's techniques shown (from the game editor). */
  focusUid?: number;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const [view, setView] = useState<SaveView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("money");
  // Shared confirmed fields (IE1 and IE2), as text (checked before saving).
  const [money, setMoney] = useState(""), [friendship, setFriendship] = useState("");
  const [items, setItems] = useState<Record<number, string>>({});
  const [levels, setLevels] = useState<Record<number, string>>({});
  const [techniques, setTechniques] = useState<Record<number, TechniqueSlots>>({});
  const [expandedUid, setExpandedUid] = useState<number | null>(null);
  const [activeSlot, setActiveSlot] = useState(0);
  const [techQuery, setTechQuery] = useState("");
  const [techKind, setTechKind] = useState<TechFilter>("all");
  const [adding, setAdding] = useState("");
  // IE1 verified system settings (0x9CA sound output, 0x9CB B button; 0 or 1).
  const [sound, setSound] = useState<number | null>(null);
  const [bButton, setBButton] = useState<number | null>(null);
  // IE3 (3DS): names and trained bonuses, as text.
  const [playerName, setPlayerName] = useState(""), [teamName, setTeamName] = useState("");
  const [stats, setStats] = useState<Record<number, Record<Ie3StatKey, string>>>({});
  // IE3 (3DS): the use counter of each technique slot, as text.
  const [evolution, setEvolution] = useState<Record<number, string[]>>({});
  const [busy, setBusy] = useState(false);
  const [copy, setCopy] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  // Focus in the dialog: Tab stays inside, Esc / B collapses the technique panel first, then closes the dialog.
  const box = useRef<HTMLDivElement>(null);
  const tabsRef = useRef<HTMLDivElement>(null);
  const focused = useRef(false);
  useDialogFocus(box, true);
  useModalClose(onClose);
  useModalClose(() => setExpandedUid(null), expandedUid !== null);

  const load = () => readSave(save.id, i18n.language).then((v) => {
    setView(v); setError(null);
    setMoney(String(v.money)); setFriendship(String(v.friendship));
    setItems(Object.fromEntries(v.items.map((i) => [i.id, String(i.count)])));
    setLevels(Object.fromEntries(v.players.map((p) => [p.uid, String(p.level)])));
    setTechniques(initialTechniqueDraft(v.players));
    // The first time, the player asked from the game editor (when this save has him).
    const focus = focused.current ? undefined : focusUid;
    focused.current = true;
    const known = focus !== undefined && v.players.some((p) => p.uid === focus);
    if (known) setTab("team");
    setExpandedUid((prev) => (known ? focus! : prev !== null && v.players.some((p) => p.uid === prev) ? prev : null));
    setSound(v.ie1Settings ? v.ie1Settings.sound : null);
    setBButton(v.ie1Settings ? v.ie1Settings.bButton : null);
    setPlayerName(v.summary?.player ?? ""); setTeamName(v.summary?.team ?? "");
    setStats(initialStatsDraft(v.players));
    setEvolution(initialEvolutionDraft(v.players));
  }).catch((e) => setError(errorText(e, t)));
  useEffect(() => { void load(); }, [save.id]); // eslint-disable-line react-hooks/exhaustive-deps

  const names = useMemo(() => new Map((view?.catalog ?? []).map(([id, name]) => [id, name])), [view]);
  const viewItemsById = useMemo(() => new Map((view?.items ?? []).map((i) => [i.id, i])), [view]);
  const viewPlayersByUid = useMemo(() => new Map((view?.players ?? []).map((p) => [p.uid, p])), [view]);
  const techCatalog = useMemo(() => view?.techniques ?? [], [view]);
  const techById = useMemo(
    () => new Map(techCatalog.map(([id, name, kind]) => [id, { name, kind }])),
    [techCatalog],
  );
  const sortedItemIds = useMemo(() => Object.keys(items).map(Number).sort((a, b) => a - b), [items]);
  const sortedPlayers = useMemo(() => [...(view?.players ?? [])].sort((a, b) => (a.place || 999) - (b.place || 999)), [view]);
  const itemName = (id: number) => viewItemsById.get(id)?.name || names.get(id) || t("saveEdit.itemN", { id });

  // The changes, validation state, and dirty flag across money, items, levels, techniques, and IE1 settings.
  const ie3 = view?.game === "ie3";
  const { edit, valid, hasChanges: changed } = useMemo(
    () => buildSaveEdit(view, {
      money, friendship, items, levels, techniques, sound, bButton,
      ...(view?.game === "ie3" ? { playerName, teamName, stats, evolution } : {}),
    }),
    [view, money, friendship, items, levels, techniques, sound, bButton, playerName, teamName, stats, evolution],
  );

  const apply = () => {
    setBusy(true);
    setError(null);
    writeSave(save.id, edit, i18n.language)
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
  const canEditTechs = !locked && !!view?.named && techCatalog.length > 0;
  const field = (v: string, set: (s: string) => void, max: number, min = 0, label?: string) => {
    const ok = inRange(v, max, min);
    return (
      <input className={`field num${ok ? "" : " bad"}`} inputMode="numeric" value={v} disabled={locked} aria-label={label} aria-invalid={!ok}
        onChange={(e) => { setDone(null); set(e.target.value.trim()); }} />
    );
  };
  const textField = (v: string, set: (s: string) => void, max: number, label: string) => {
    const ok = nameOk(v, max);
    return (
      <input className={`field${ok ? "" : " bad"}`} value={v} maxLength={max} disabled={locked} aria-label={label} aria-invalid={!ok}
        onChange={(e) => { setDone(null); set(e.target.value); }} />
    );
  };
  const setStat = (uid: number, k: Ie3StatKey, v: string) => setStats((prev) => (prev[uid] ? { ...prev, [uid]: { ...prev[uid], [k]: v } } : prev));
  const tabs: Tab[] = view?.game === "ie1" ? ["money", "items", "team", "system"] : ["money", "items", "team"];
  const activeTab: Tab = tabs.includes(tab) ? tab : "money";
  const selectTab = (next: Tab) => {
    setTab(next);
    if (next !== "team") setExpandedUid(null);
  };
  const expandedPlayer = activeTab === "team" && expandedUid !== null ? viewPlayersByUid.get(expandedUid) ?? null : null;
  const expandedOrigSlots = useMemo(
    () => normalizeTechniqueSlots(expandedPlayer?.techniques),
    [expandedPlayer],
  );
  const expandedSlots = useMemo(
    () => (expandedPlayer ? normalizeTechniqueSlots(techniques[expandedPlayer.uid] ?? expandedPlayer.techniques) : normalizeTechniqueSlots()),
    [expandedPlayer, techniques],
  );
  const expandedOrigUses = useMemo(() => normalizeEvolutionUses(expandedPlayer?.moveEvolutionUses), [expandedPlayer]);
  const expandedUses = expandedPlayer?.moveEvolutionUses ? evolution[expandedPlayer.uid] : undefined;
  const expandedUsesDirty = !!expandedUses && expandedUses.some((v, i) => v !== String(expandedOrigUses[i]));
  const expandedTechDirty = expandedPlayer !== null && (!techniqueSlotsEqual(expandedOrigSlots, expandedSlots) || expandedUsesDirty);

  const togglePlayerTechs = (uid: number) => {
    setExpandedUid((prev) => {
      if (prev === uid) return null;
      setActiveSlot(0);
      setTechQuery("");
      setTechKind("all");
      return uid;
    });
  };
  const updatePlayerSlot = (uid: number, slotIndex: number, techniqueId: number) => {
    setDone(null);
    const orig = viewPlayersByUid.get(uid);
    setTechniques((prev) => ({
      ...prev,
      [uid]: setTechniqueSlot(prev[uid] ?? orig?.techniques, slotIndex, techniqueId),
    }));
    // IE3: a technique put in a slot starts with no uses; its own technique back gets its count back.
    if (orig?.moveEvolutionUses) {
      const back = normalizeTechniqueSlots(orig.techniques)[slotIndex] === techniqueId;
      const count = back ? String(normalizeEvolutionUses(orig.moveEvolutionUses)[slotIndex]) : "0";
      setEvolution((prev) => ({ ...prev, [uid]: setEvolutionUse(prev[uid], slotIndex, count) }));
    }
  };
  const setUse = (uid: number, slotIndex: number, v: string) => {
    setDone(null);
    setEvolution((prev) => ({ ...prev, [uid]: setEvolutionUse(prev[uid], slotIndex, v) }));
  };
  const resetExpandedTechs = () => {
    if (!expandedPlayer) return;
    setDone(null);
    setTechniques((prev) => ({
      ...prev,
      [expandedPlayer.uid]: normalizeTechniqueSlots(expandedPlayer.techniques),
    }));
    if (expandedPlayer.moveEvolutionUses) {
      setEvolution((prev) => ({ ...prev, [expandedPlayer.uid]: normalizeEvolutionUses(expandedPlayer.moveEvolutionUses).map(String) }));
    }
  };

  const noneLabel = t("saveEdit.techNone");
  const pickerEntries = useMemo<TechniqueEntry[]>(() => {
    const filtered = filterTechniques(techCatalog, techQuery, techKind);
    const trimmed = foldQuery(techQuery.trim()).replace(/^#/, "");
    const showNone = techKind === "all" && (!trimmed || trimmed === "0" || foldQuery(noneLabel).includes(trimmed));
    return showNone ? [[0, noneLabel, ""], ...filtered] : filtered;
  }, [techCatalog, techQuery, techKind, noneLabel]);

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
    selectTab(tabs[nextIdx]);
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
      {view.summary.location && <div className="se-wide"><small>{t("saveEdit.ie3.location")}</small><b>{view.summary.location}</b></div>}
    </div>
  );

  return (
    <div ref={box} tabIndex={-1} className={`vp modal confirm save-edit${expandedPlayer ? " has-tech" : ""}`} role="dialog" aria-modal="true" aria-labelledby={titleId} onKeyDown={onDialogKeyDown}>
      <div className="hd"><h2 id={titleId}>{t("saveEdit.title")}</h2><span>{save.name || save.player} · {t("saves.chapterOf", { chapter: save.chapter })}</span></div>
      <div className="bd">
        {running && <p className="se-note warn"><Icon name="info" /> {t("saveEdit.closeGame")}</p>}
        {view?.checked === false && <p className="se-note"><Icon name="lock" /> {t("saveEdit.region")}</p>}
        {view?.marks?.modified && <p className="se-note"><Icon name="info" /> {t("saveEdit.markedModified")}</p>}
        {view && view.checked !== false && !view.named && <p className="se-note"><Icon name="info" /> {t(ie3 ? "saveEdit.ie3.noCartridge" : "saveEdit.noCartridge")}</p>}
        {error && <p className="se-note warn"><Icon name="info" /> {error}</p>}
        {view?.game === "ie1" && view.checked === false && summaryCard}
        {view && (view.game === "ie2" || view.checked !== false) && <>
          <div ref={tabsRef} className="se-tabs" role="tablist" onKeyDown={onTabsKeyDown}>
            {tabs.map((k) => <Sk key={k} size="sm" on={activeTab === k} onClick={() => selectTab(k)}>{t(`saveEdit.tabs.${k}`)}</Sk>)}
          </div>
          {activeTab === "money" && ie3 && summaryCard}
          {activeTab === "money" && <div className="se-money">
            {ie3 && <>
              <label><b>{t("saveEdit.ie3.playerName")}</b><small>{t("saveEdit.ie3.playerNameHint", { max: IE3_PLAYER_NAME_MAX })}</small>{textField(playerName, setPlayerName, IE3_PLAYER_NAME_MAX, t("saveEdit.ie3.playerName"))}</label>
              <label><b>{t("saveEdit.ie3.teamName")}</b><small>{t("saveEdit.ie3.teamNameHint", { max: IE3_TEAM_NAME_MAX })}</small>{textField(teamName, setTeamName, IE3_TEAM_NAME_MAX, t("saveEdit.ie3.teamName"))}</label>
            </>}
            <label><b>{t("saveEdit.money")}</b><small>{t(ie3 ? "saveEdit.ie3.moneyHint" : "saveEdit.moneyHint")}</small>{field(money, setMoney, MONEY_MAX, 0, t("saveEdit.money"))}</label>
            <label><b>{t("saveEdit.friendship")}</b><small>{t(ie3 ? "saveEdit.ie3.friendshipHint" : "saveEdit.friendshipHint")}</small>{field(friendship, setFriendship, MONEY_MAX, 0, t("saveEdit.friendship"))}</label>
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
                      : view.named || ie3 ? field(items[id], (v) => setItems((prev) => ({ ...prev, [id]: v })), ITEM_MAX, ie3 ? 1 : 0, itemName(id))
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
            <p className="hint">{t(ie3 ? "saveEdit.ie3.itemsHint" : "saveEdit.itemsHint", { max: ITEM_MAX })}</p>
          </div>}
          {activeTab === "team" && <div className={`se-team${expandedPlayer ? " expanded" : ""}`}>
            <div className="se-team-split">
              <VirtualList
                items={sortedPlayers}
                itemHeight={50}
                gap={5}
                overscan={8}
                fallbackHeight={300}
                className="se-list se-team-list"
                innerClassName="se-list-inner"
                resetKey={`${save.id}:team`}
                getKey={(p, i) => `${p.uid}-${p.place}-${i}`}
                renderItem={(p) => {
                  const pSlots = normalizeTechniqueSlots(techniques[p.uid] ?? p.techniques);
                  const learned = countLearnedTechniques(pSlots);
                  const isExpanded = expandedUid === p.uid;
                  const isTechDirty = !techniqueSlotsEqual(p.techniques, pSlots);
                  const playerLabel = p.name || t("saveEdit.playerN", { uid: p.uid });
                  const techLabel = t("saveEdit.editTechniques", { count: learned, max: TECHNIQUE_SLOTS });
                  return (
                    <div className={`brow${p.place ? "" : " off"}${isExpanded ? " se-row-active" : ""}`}>
                      <span className="se-place">{p.place || "–"}</span>
                      <div className="tx"><b>{playerLabel}</b><small>{t("saveEdit.xp", { xp: p.xp.toLocaleString(i18n.language) })}{p.place ? "" : ` · ${t("saveEdit.notInTeam")}`}</small></div>
                      <button
                        type="button"
                        className={`se-tech-btn${isExpanded ? " on" : ""}${isTechDirty ? " dirty" : ""}`}
                        aria-expanded={isExpanded}
                        aria-label={`${playerLabel} · ${techLabel}`}
                        title={techLabel}
                        onClick={() => togglePlayerTechs(p.uid)}
                      >
                        <Icon name="bolt" />
                        <span>{learned}/{TECHNIQUE_SLOTS}</span>
                      </button>
                      <small className="se-lv">{t("saveEdit.level")}</small>
                      {p.editable && view.named ? field(levels[p.uid], (v) => setLevels((prev) => ({ ...prev, [p.uid]: v })), LEVEL_MAX, 1, playerLabel)
                        : <span className="se-count">{p.level}</span>}
                    </div>
                  );
                }}
              />
              {expandedPlayer && (
                <div className="se-tech-panel" aria-label={t("saveEdit.techniquesTitle")}>
                  <div className="se-tech-hd">
                    <div className="se-tech-title">
                      <b>{expandedPlayer.name || t("saveEdit.playerN", { uid: expandedPlayer.uid })}</b>
                      <small>{t("saveEdit.techniquesTitle")} · {countLearnedTechniques(expandedSlots)}/{TECHNIQUE_SLOTS}</small>
                    </div>
                    <div className="se-tech-hd-acts">
                      {expandedTechDirty && canEditTechs && (
                        <Sk size="sm" onClick={resetExpandedTechs}>{t("saveEdit.techReset")}</Sk>
                      )}
                      <button
                        type="button"
                        className="se-tech-close"
                        title={t("app.close")}
                        aria-label={t("app.close")}
                        onClick={() => setExpandedUid(null)}
                      >
                        <LineIcon name="x" />
                      </button>
                    </div>
                  </div>
                  {expandedPlayer.ie3Stats && stats[expandedPlayer.uid] && (
                    <div className="se-stats" role="group" aria-label={t("saveEdit.ie3.statsTitle")}>
                      <b className="se-stats-title">{t("saveEdit.ie3.statsTitle")}</b>
                      <div className="se-stats-grid">
                        {IE3_STAT_KEYS.map((k) => (
                          <label key={k} className={`se-stat${String(expandedPlayer.ie3Stats![k]) !== stats[expandedPlayer.uid][k] ? " dirty" : ""}`}>
                            <small>{t(`saveEdit.ie3.stats.${k}`)}</small>
                            {field(stats[expandedPlayer.uid][k], (v) => setStat(expandedPlayer.uid, k, v), ie3StatMax(k), 0, t(`saveEdit.ie3.stats.${k}`))}
                          </label>
                        ))}
                      </div>
                      <p className="hint">{t("saveEdit.ie3.statsHint")}</p>
                    </div>
                  )}
                  <div className="se-tech-slots">
                    {expandedSlots.map((tid, i) => {
                      const info = tid > 0 ? techById.get(tid) : undefined;
                      const useText = expandedUses?.[i];
                      const slotDirty = tid !== expandedOrigSlots[i] || (useText !== undefined && useText !== String(expandedOrigUses[i]));
                      const slotTitle = tid === 0
                        ? t("saveEdit.techEmpty")
                        : (info?.name || t("saveEdit.techUnknown", { id: tid }));
                      return (
                        <div
                          key={i}
                          className={`se-slot${activeSlot === i ? " active" : ""}${tid === 0 ? " empty" : ""}${slotDirty ? " dirty" : ""}`}
                        >
                          <button
                            type="button"
                            className="se-slot-btn"
                            aria-pressed={activeSlot === i}
                            aria-label={`${t("saveEdit.techSlot", { n: i + 1 })}: ${slotTitle}`}
                            onClick={() => setActiveSlot(i)}
                          >
                            <span className="se-slot-n">{i + 1}</span>
                            <span className="se-slot-tx">
                              <span className="se-slot-name">{slotTitle}</span>
                              {info?.kind && (
                                <span className={`se-kind kind-${info.kind}`}>
                                  {t(`editor.kinds.${info.kind}`, { defaultValue: info.kind })}
                                </span>
                              )}
                            </span>
                          </button>
                          {useText !== undefined && tid !== 0 && (
                            <label className="se-slot-uses" title={t("saveEdit.ie3.usesHint", { max: IE3_EVOLUTION_MAX })}>
                              <small aria-hidden="true">×</small>
                              {field(useText, (v) => setUse(expandedPlayer.uid, i, v), IE3_EVOLUTION_MAX, 0, `${t("saveEdit.ie3.uses")} · ${slotTitle}`)}
                            </label>
                          )}
                          {canEditTechs && tid !== 0 && (
                            <button
                              type="button"
                              className="se-slot-clear"
                              title={t("saveEdit.techClear", { n: i + 1 })}
                              aria-label={t("saveEdit.techClear", { n: i + 1 })}
                              onClick={() => updatePlayerSlot(expandedPlayer.uid, i, 0)}
                            >
                              <LineIcon name="x" />
                            </button>
                          )}
                        </div>
                      );
                    })}
                  </div>
                  {canEditTechs && (
                    <div className="se-tech-picker">
                      <div className="se-picker-bar">
                        <span className="se-picker-slot">{t("saveEdit.techPicking", { n: activeSlot + 1 })}</span>
                        <label className="se-tech-search">
                          <LineIcon name="search" />
                          <input
                            type="text"
                            value={techQuery}
                            placeholder={t("saveEdit.techSearch")}
                            aria-label={t("saveEdit.techSearch")}
                            onChange={(e) => setTechQuery(e.target.value)}
                          />
                          {techQuery && (
                            <button
                              type="button"
                              className="se-search-clear"
                              aria-label={t("app.close")}
                              onClick={() => setTechQuery("")}
                            >
                              <LineIcon name="x" />
                            </button>
                          )}
                        </label>
                      </div>
                      <div className="se-kind-filters" role="group" aria-label={t("saveEdit.techniquesTitle")}>
                        <button
                          type="button"
                          className={`se-kf${techKind === "all" ? " on" : ""}`}
                          aria-pressed={techKind === "all"}
                          onClick={() => setTechKind("all")}
                        >
                          {t("saveEdit.techAllKinds")}
                        </button>
                        {TECHNIQUE_KINDS.map((k) => (
                          <button
                            key={k}
                            type="button"
                            className={`se-kf kind-${k}${techKind === k ? " on" : ""}`}
                            aria-pressed={techKind === k}
                            onClick={() => setTechKind(k)}
                          >
                            {t(`editor.kinds.${k}`)}
                          </button>
                        ))}
                      </div>
                      <VirtualList
                        items={pickerEntries}
                        itemHeight={34}
                        gap={4}
                        overscan={8}
                        fallbackHeight={180}
                        className="se-tech-list"
                        innerClassName="se-tech-list-inner"
                        resetKey={`${expandedPlayer.uid}:${techKind}:${techQuery}`}
                        getKey={([id]) => id}
                        empty={<div className="se-tech-empty">{t("saveEdit.techNoMatch")}</div>}
                        renderItem={([id, name, kind]) => {
                          const currentId = expandedSlots[activeSlot] ?? 0;
                          const isSelected = id === currentId;
                          const otherSlot = id > 0 ? expandedSlots.findIndex((s, idx) => idx !== activeSlot && s === id) : -1;
                          return (
                            <button
                              type="button"
                              className={`se-tech-opt${isSelected ? " selected" : ""}${id === 0 ? " is-none" : ""}`}
                              aria-pressed={isSelected}
                              onClick={() => updatePlayerSlot(expandedPlayer.uid, activeSlot, id)}
                            >
                              <span className="se-tech-opt-name">{name}</span>
                              {kind && (
                                <span className={`se-kind kind-${kind}`}>
                                  {t(`editor.kinds.${kind}`, { defaultValue: kind })}
                                </span>
                              )}
                              {otherSlot >= 0 && (
                                <span className="se-tech-dup">{t("saveEdit.techSlot", { n: otherSlot + 1 })}</span>
                              )}
                              {isSelected && <LineIcon name="check" />}
                            </button>
                          );
                        }}
                      />
                    </div>
                  )}
                  <p className="hint se-tech-hint">{t("saveEdit.techHint")}</p>
                  {expandedUses && <p className="hint se-tech-hint">× {t("saveEdit.ie3.usesHint", { max: IE3_EVOLUTION_MAX })}</p>}
                </div>
              )}
            </div>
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
        <p className="hint se-scope"><Icon name="save" /> {t("saveEdit.scope")}</p>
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
