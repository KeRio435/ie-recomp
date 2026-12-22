import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { inTauri } from "../lib/backend";
import { useTranslation } from "react-i18next";
import { Region, Sk, Tag, Toggle } from "../components/ui";
import { Icon } from "../icons/Icon";
import { gameName, gameOfCode, openFolder } from "../data/source";
import { cartridgeLanguages, cartridgeLanguagesCompact } from "../lib/format";
import type { Mod } from "../data/types";
import { nativeBlocked, unmetDependencies } from "../lib/nativeMods";
import { modalOpen, usePageKeys } from "../lib/nav";
import { Randomizer } from "../components/Randomizer";
import type { RandomizerResult } from "../data/source";
import "../styles/comfort.css";

/** Checks whether an enabled mod can move earlier (-1) or later (+1) in load order. */
export function canMoveModInOrder(mods: Mod[], id: string, step: 1 | -1): boolean {
  const order = mods.filter((x) => x.enabled);
  const idx = order.findIndex((x) => x.id === id);
  if (idx < 0 || order.length < 2) return false;
  const target = idx + step;
  return target >= 0 && target < order.length;
}

/** Counts how many installed mods currently report at least one file conflict. */
export function countConflictingMods(mods: Mod[]): number {
  return mods.filter((x) => !!x.conflicts?.length).length;
}

/** Sums conflicting file counts across all conflicts reported for a mod. */
export function totalConflictFiles(mod: Mod): number {
  return (mod.conflicts ?? []).reduce((sum, c) => sum + c.count, 0);
}

type Props = {
  mods: Mod[]; onToggle: (id: string, on: boolean) => void;
  /** Installs the dropped mod (path) or asks for one. */
  onInstall: (path?: string) => void; onUninstall: (m: Mod) => void;
  /** Moves an enabled mod in the load order. */
  onMove: (id: string, step: 1 | -1) => void;
  /** How many mods are uninstalled (kept aside), and opens their list. */
  deleted: number; onDeleted: () => void;
  /** Mods › Randomizer is offered (Solo, an IE1 or IE2 cartridge the editor knows). */
  randomizer?: boolean;
  /** The version played is Inazuma Eleven 3 (its own randomizer options). */
  ie3?: boolean;
  /** A randomizer mod was made and enabled; an error to show. */
  onRandomized?: (r: RandomizerResult) => void; onError?: (e: unknown) => void;
};

export function Mods({ mods, onToggle, onInstall, onUninstall, onMove, deleted, onDeleted, randomizer, ie3, onRandomized, onError }: Props) {
  const { t } = useTranslation();
  const [view, setView] = useState<"mods" | "randomizer">("mods");
  const rando = !!randomizer && view === "randomizer";
  const [sel, setSel] = useState(mods[0]?.id);
  // A mod (folder or .zip) dragged onto the window gets installed.
  const [over, setOver] = useState(false);
  const rowElsRef = useRef<Map<string, HTMLElement>>(new Map());
  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    let off: (() => void) | undefined;
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) => {
        if (!alive) return undefined;
        return getCurrentWebview().onDragDropEvent((e) => {
          if (!alive) return;
          if (document.querySelector(".modal.report:not([hidden])")) return; // the bug report takes the pictures
          const p = e.payload;
          if (p.type === "over" || p.type === "enter") setOver(true);
          else if (p.type === "leave") setOver(false);
          else if (p.type === "drop") { setOver(false); p.paths.forEach((path) => onInstall(path)); }
        });
      })
      .then((f) => {
        if (!f) return;
        if (alive) off = f;
        else f();
      })
      .catch(() => {});
    return () => { alive = false; off?.(); };
  }, [onInstall]);

  const m = mods.find((x) => x.id === sel) ?? mods[0];
  const order = useMemo(() => mods.filter((x) => x.enabled), [mods]);
  const place = m ? order.findIndex((x) => x.id === m.id) : -1;
  const canMoveUp = m ? canMoveModInOrder(mods, m.id, -1) : false;
  const canMoveDown = m ? canMoveModInOrder(mods, m.id, 1) : false;
  const conflictCount = useMemo(() => countConflictingMods(mods), [mods]);

  const selectAndReveal = useCallback((id: string, focusRow = false) => {
    setSel(id);
    const el = rowElsRef.current.get(id);
    if (el) {
      if (typeof el.scrollIntoView === "function") el.scrollIntoView({ block: "nearest" });
      if (focusRow) el.focus({ preventScroll: true });
    }
  }, []);

  const step = useCallback((d: number) => {
    const i = mods.findIndex((x) => x.id === m?.id);
    if (!m || i < 0) return;
    const next = mods[Math.min(mods.length - 1, Math.max(0, i + d))];
    if (next) selectAndReveal(next.id);
  }, [mods, m, selectAndReveal]);

  // A native mod that cannot run here is only turned off, never on.
  const toggle = useCallback((x: Mod) => { if (x.enabled || !nativeBlocked(x)) onToggle(x.id, !x.enabled); }, [onToggle]);
  usePageKeys(m ? { a: () => toggle(m), up: () => step(-1), down: () => step(1) } : {});

  // Keyboard load-order shortcuts: Alt+ArrowUp / Alt+ArrowDown (or [ / ]) reorder the selected enabled mod.
  useEffect(() => {
    if (!m) return;
    const onKey = (e: KeyboardEvent) => {
      if (modalOpen()) return;
      const target = e.target;
      if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return;
      if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
        const dir: 1 | -1 = e.key === "ArrowUp" ? -1 : 1;
        if (!canMoveModInOrder(mods, m.id, dir)) return;
        e.preventDefault();
        e.stopPropagation();
        onMove(m.id, dir);
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "[" || e.key === "]")) {
        const dir: 1 | -1 = e.key === "[" ? -1 : 1;
        if (!canMoveModInOrder(mods, m.id, dir)) return;
        e.preventDefault();
        onMove(m.id, dir);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [m, mods, onMove]);

  // An example carries translation keys; a real mod, the text of its mod.ini.
  const txt = (x: Mod, v: string) => (x.example ? t(v) : v);
  const nameOf = (id: string, fallback: string) => { const x = mods.find((o) => o.id === id); return x ? txt(x, x.name) : fallback; };
  const base = m?.example ? m.name.replace(/\.name$/, "") : "";
  const warn = base ? t(`${base}.warning`) : "";
  const long = m && (base ? t(`${base}.long`) : m.description);

  const onDropZoneDragOver = (e: DragEvent<HTMLButtonElement>) => { e.preventDefault(); setOver(true); };
  const onDropZoneDragLeave = () => setOver(false);
  const onDropZoneDrop = (e: DragEvent<HTMLButtonElement>) => { e.preventDefault(); setOver(false); if (!inTauri) onInstall(); };

  const registerRowEl = (id: string, el: HTMLElement | null) => {
    if (el) rowElsRef.current.set(id, el);
    else rowElsRef.current.delete(id);
  };

  return (
    <>
      <div className="ttl">
        <h1>{t("mods.title")}{rando && <span className="crumb"> › {t("randomizer.title")}</span>}</h1>
        {!rando && <span>{t("mods.installed", { count: mods.length })} · {t("mods.active", { count: order.length })}</span>}
        {!rando && conflictCount > 0 && (
          <Tag tone="conflict" className="mod-conflict-pill" title={t("mods.conflictTitle")}>{t("mods.conflict")} · {conflictCount}</Tag>
        )}
      </div>
      <div className="tools">
        {randomizer && (
          <div className="seg mods-views" role="tablist">
            <Sk role="tab" size="sm" icon="mods" on={!rando} onClick={() => setView("mods")}>{t("randomizer.tabMods")}</Sk>
            <Sk role="tab" size="sm" on={rando} onClick={() => setView("randomizer")}><span aria-hidden="true">🎲</span> {t("randomizer.tab")}</Sk>
          </div>
        )}
        {!rando && <>
          {deleted > 0 && <Sk size="sm" icon="refresh" onClick={onDeleted}>{t("mods.deletedButton", { count: deleted })}</Sk>}
          <Sk size="sm" icon="folder" onClick={() => openFolder("mods")}>{t("mods.folder")}</Sk>
          <Sk size="sm" icon="import" onClick={() => onInstall()}>{t("mods.install")}</Sk>
        </>}
      </div>
      {rando ? (
        <Randomizer mods={mods} ie3={ie3} onGenerated={(r) => onRandomized?.(r)} onError={(e) => onError?.(e)} />
      ) : !m ? (
        <div className="page mods-empty">
          <button type="button" className={`empty-card drop-empty${over ? " over" : ""}`} onClick={() => onInstall()}
            onDragOver={onDropZoneDragOver} onDragLeave={onDropZoneDragLeave} onDrop={onDropZoneDrop}>
            <Icon name="mods" />
            <span className="tx"><b>{t("empty.modsTitle")}</b><p>{t("empty.mods")}</p></span>
          </button>
        </div>
      ) : (
      <div className="page split mods-page">
        <div className="list">
          <div className="list-options" role="listbox" aria-label={t("mods.title")}>
          {mods.map((x) => {
            const filesInConflict = totalConflictFiles(x);
            const hasConflicts = filesInConflict > 0;
            const selected = x.id === m.id;
            return (
              <div key={x.id} ref={(el) => registerRowEl(x.id, el)} role="option" aria-selected={selected} tabIndex={0}
                className={`row mod-row${selected ? " selected" : ""}${x.enabled ? "" : " off"}${hasConflicts ? " has-conflict" : ""}`}
                onClick={() => setSel(x.id)}
                onFocus={() => setSel(x.id)}
                onKeyDown={(e) => {
                  if (e.target !== e.currentTarget) return;
                  if (e.key === " ") {
                    e.preventDefault();
                    e.stopPropagation();
                    toggle(x);
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    e.stopPropagation();
                    if (selected) toggle(x);
                    else setSel(x.id);
                  } else if (e.key === "Home" && mods.length) {
                    e.preventDefault();
                    e.stopPropagation();
                    selectAndReveal(mods[0].id, true);
                  } else if (e.key === "End" && mods.length) {
                    e.preventDefault();
                    e.stopPropagation();
                    selectAndReveal(mods[mods.length - 1].id, true);
                  }
                }}>
                <i className="mod-ic">{x.enabled && order.length > 1 ? <em className="mod-order" title={t("mods.orderTitle")}>{order.indexOf(x) + 1}</em> : <Icon name="mods" />}</i>
                <div className="mod-row-tx">
                  <b>
                    {txt(x, x.name)}
                    {x.hasUpdate && <Tag tone="solid">{t("mods.update")}</Tag>}
                    {x.builtin && <Tag tone="solid">{t("mods.builtin")}</Tag>}
                    {x.native && <Tag tone="code" title={t("mods.native.badgeTitle")}>{"</>"} {t("mods.native.badge")}</Tag>}
                    {x.native?.problem && <Tag tone="danger" title={t(`mods.native.problem.${x.native.problem}`)}>{t("mods.native.cannotRun")}</Tag>}
                    {x.native && !x.native.problem && unmetDependencies(x).length > 0 && <Tag tone="warn" title={t("mods.native.depsTitle")}>{t("mods.native.depsTag", { count: unmetDependencies(x).length })}</Tag>}
                    {x.randomizer && <Tag tone="info" title={t("randomizer.title")}>🎲 {t("randomizer.seedTag", { seed: x.randomizer })}</Tag>}
                    {hasConflicts && <Tag tone="conflict" title={t("mods.conflictTitle")}>{t("mods.conflict")} · {filesInConflict}</Tag>}
                  </b>
                  <small>{txt(x, x.description)}</small>
                </div>
                <span className="ver">{x.version && `v${x.version}`}</span>
                <Toggle inert on={x.enabled} onChange={(v) => { if (!v || !nativeBlocked(x)) onToggle(x.id, v); }} />
              </div>
            );
          })}
          </div>
          <button type="button" className={`drop${over ? " over" : ""}`} onClick={() => onInstall()}
            onDragOver={onDropZoneDragOver} onDragLeave={onDropZoneDragLeave} onDrop={onDropZoneDrop}>
            <Icon name="import" /> {t("mods.drop")}
          </button>
          <div className="tip"><Icon name="lock" /> {t("mods.cartridge")}</div>
          <div className="tip"><Icon name="sliders" /> {t("mods.optionsInGame")}</div>
        </div>
        <div className="vp mod-detail">
          <div className="by">{m.enabled ? t("mods.stateOn") : t("mods.stateOff")}</div>
          <h2>{txt(m, m.name)}</h2>
          {long && <p>{long}</p>}
          <div className="kv">
            {m.author && <><span>{t("mods.author")}</span><b>{m.author}</b></>}
            {m.version && <><span>{t("mods.version")}</span><b>{m.version}</b></>}
            <span>{t("mods.compatible")}</span><b className="mod-games">{m.games?.length
              ? m.games.map((c, i) => {
                const g = gameOfCode(c);
                const title = g ? [t(`regions.${g.region}`, { defaultValue: g.region }), cartridgeLanguages(g.languages)].filter(Boolean).join(" · ") : undefined;
                return <span key={c}>{i > 0 && ", "}{g ? <>{gameName(t, g)} <Region code={g.region} title={title} lang={cartridgeLanguagesCompact(g.languages)} /></> : c}</span>;
              })
              : t("mods.everyIe2")}</b>
            {place >= 0 && order.length > 1 && <><span>{t("mods.order")}</span>
              <b className="order-line">{t("mods.orderValue", { n: place + 1, count: order.length })}
                <Sk size="sm" disabled={!canMoveUp} onClick={() => onMove(m.id, -1)}>{t("mods.moveUp")} <i className="key">Alt ↑</i></Sk>
                <Sk size="sm" disabled={!canMoveDown} onClick={() => onMove(m.id, 1)}>{t("mods.moveDown")} <i className="key">Alt ↓</i></Sk></b></>}
          </div>
          {warn && <div className="warn"><Icon name="bolt" /> {warn}</div>}
          {m.native && <NativeDetails mod={m} mods={mods} onJump={(id) => selectAndReveal(id, true)} />}
          {m.conflicts?.map((c) => {
            const otherExists = mods.some((o) => o.id === c.id);
            const otherName = nameOf(c.id, c.name);
            return (
              <div key={c.id} className={`warn conflict ${c.wins ? "wins" : "loses"}`}>
                <Icon name="bolt" />
                <div className="conflict-body">
                  <b>{t(c.wins ? "mods.conflictWins" : "mods.conflictLoses", { name: otherName, count: c.count })}</b>
                  <ul className="conflict-files">
                    {c.files.map((f) => <li key={f}>{f}</li>)}
                    {c.count > c.files.length && <li>{t("mods.conflictMore", { count: c.count - c.files.length })}</li>}
                  </ul>
                  <div className="conflict-actions">
                    {otherExists && (
                      <button type="button" className="conflict-jump" onClick={() => selectAndReveal(c.id, true)}>
                        <Icon name="mods" /> {otherName}
                      </button>
                    )}
                    {!c.wins && canMoveDown && (
                      <Sk size="sm" onClick={() => onMove(m.id, 1)}>{t("mods.moveDown")}</Sk>
                    )}
                    {c.wins && canMoveUp && (
                      <Sk size="sm" onClick={() => onMove(m.id, -1)}>{t("mods.moveUp")}</Sk>
                    )}
                  </div>
                </div>
              </div>
            );
          })}
          <div className="actions">
            <Sk size="lg" on={m.enabled} disabled={!m.enabled && nativeBlocked(m)} onClick={() => toggle(m)}><Toggle mini on={m.enabled} /> {m.enabled ? t("mods.enabled") : t("mods.disabled")}</Sk>
            {!m.example && !m.builtin && <Sk size="lg" red icon="trash" onClick={() => onUninstall(m)}>{t("mods.uninstall")}</Sk>}
          </div>
        </div>
      </div>
      )}
    </>
  );
}

/** What a native mod (code) touches and needs: its library for this OS, the mod API, the
 *  functions it declares it hooks, and its dependencies. */
function NativeDetails({ mod, mods, onJump }: { mod: Mod; mods: Mod[]; onJump: (id: string) => void }) {
  const { t } = useTranslation();
  const n = mod.native;
  if (!n) return null;
  const unmet = unmetDependencies(mod);
  const hookCount = n.hooks.reduce((sum, h) => sum + h.targets.length, 0);
  return (
    <div className="native-mod">
      <div className="warn native-trust"><Icon name="lock" /> {t("mods.native.trustShort")}</div>
      {n.problem && (
        <div className="warn native-problem"><Icon name="bolt" />
          <div><b>{t("mods.native.cannotRunTitle")}</b> {t(`mods.native.problem.${n.problem}`)}
            {n.problem === "apiNewer" && <> {t("mods.native.apiVersions", { mod: n.apiVersion, kit: n.kitApiVersion ?? "?" })}</>}
            {n.problem === "noLibrary" && n.platforms.length > 0 && <> {t("mods.native.platformsOnly", { list: n.platforms.map((p) => t(`mods.native.os.${p}`, { defaultValue: p })).join(", ") })}</>}
          </div>
        </div>
      )}
      {unmet.length > 0 && (
        <div className="warn native-deps-warn"><Icon name="bolt" /> {t("mods.native.depsWarn", { count: unmet.length })}</div>
      )}
      <div className="kv">
        <span>{t("mods.native.type")}</span><b>{t("mods.native.typeValue")}</b>
        <span>{t("mods.native.library")}</span><b className="mono">{n.library ?? "—"}</b>
        <span>{t("mods.native.api")}</span><b>{n.kitApiVersion !== undefined ? t("mods.native.apiValue", { mod: n.apiVersion, kit: n.kitApiVersion }) : n.apiVersion}</b>
      </div>
      <h3>{t("mods.native.hooks", { count: hookCount })}</h3>
      {hookCount === 0 ? <p className="native-none">{t("mods.native.noHooks")}</p> : (
        <ul className="native-hooks">
          {n.hooks.map((h) => (
            <li key={h.game}><small>{h.game === "*" ? t("mods.native.everyVersion") : h.game}</small>
              <span>{h.targets.map((f) => <code key={f}>{f}</code>)}</span></li>
          ))}
        </ul>
      )}
      <h3>{t("mods.native.dependencies", { count: n.dependencies.length })}</h3>
      {n.dependencies.length === 0 ? <p className="native-none">{t("mods.native.noDependencies")}</p> : (
        <ul className="native-deps">
          {n.dependencies.map((d) => {
            const other = mods.find((o) => o.native?.id === d.id);
            return (
              <li key={d.id} className={`dep-${d.state}`}>
                {other ? <button type="button" className="conflict-jump" onClick={() => onJump(other.id)}><Icon name="mods" /> {other.name}</button> : <code>{d.id}</code>}
                {d.version && <small>≥ {d.version}</small>}
                <Tag tone={d.state === "ok" ? "ok" : d.state === "missing" ? "danger" : "warn"}>{t(`mods.native.dep.${d.state}`)}</Tag>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
