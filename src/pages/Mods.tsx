import { useEffect, useState } from "react";
import { inTauri } from "../lib/backend";
import { useTranslation } from "react-i18next";
import { Empty, Region, Sk, Toggle } from "../components/ui";
import { Icon } from "../icons/Icon";
import { gameName, gameOfCode, openFolder } from "../data/source";
import { cartridgeLanguages, cartridgeLanguagesCompact } from "../lib/format";
import type { Mod } from "../data/types";
import { usePageKeys } from "../lib/nav";

type Props = {
  mods: Mod[]; onToggle: (id: string, on: boolean) => void;
  /** Installs the dropped mod (path) or asks for one. */
  onInstall: (path?: string) => void; onUninstall: (m: Mod) => void;
  /** Moves an enabled mod in the load order. */
  onMove: (id: string, step: 1 | -1) => void;
  /** How many mods are uninstalled (kept aside), and opens their list. */
  deleted: number; onDeleted: () => void;
};

export function Mods({ mods, onToggle, onInstall, onUninstall, onMove, deleted, onDeleted }: Props) {
  const { t } = useTranslation();
  const [sel, setSel] = useState(mods[0]?.id);
  // A mod (folder or .zip) dragged onto the window gets installed.
  const [over, setOver] = useState(false);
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
  const step = (d: number) => { const i = mods.findIndex((x) => x.id === m?.id); if (m) setSel(mods[Math.min(mods.length - 1, Math.max(0, i + d))].id); };
  usePageKeys(m ? { a: () => onToggle(m.id, !m.enabled), up: () => step(-1), down: () => step(1) } : {});
  // An example carries translation keys; a real mod, the text of its mod.ini.
  const txt = (x: Mod, v: string) => (x.example ? t(v) : v);
  const nameOf = (id: string, fallback: string) => { const x = mods.find((o) => o.id === id); return x ? txt(x, x.name) : fallback; };
  const base = m?.example ? m.name.replace(/\.name$/, "") : "";
  const warn = base ? t(`${base}.warning`) : "";
  const long = m && (base ? t(`${base}.long`) : m.description);
  // The load order: the enabled mods, in the list's order (the Rust side lists them first, in order).
  const order = mods.filter((x) => x.enabled);
  const place = m ? order.findIndex((x) => x.id === m.id) : -1;
  return (
    <>
      <div className="ttl"><h1>{t("mods.title")}</h1><span>{t("mods.installed", { count: mods.length })} · {t("mods.active", { count: order.length })}</span></div>
      <div className="tools">
        {deleted > 0 && <Sk size="sm" icon="refresh" onClick={onDeleted}>{t("mods.deletedButton", { count: deleted })}</Sk>}
        <Sk size="sm" icon="folder" onClick={() => openFolder("mods")}>{t("mods.folder")}</Sk>
        <Sk size="sm" icon="import" onClick={() => onInstall()}>{t("mods.install")}</Sk>
      </div>
      {!m ? (
        <div className="page">
          <Empty icon="mods" title={t("empty.modsTitle")} text={t("empty.mods")} />
          <button className={`drop${over ? " over" : ""}`} onClick={() => onInstall()}><Icon name="import" /> {t("mods.drop")}</button>
        </div>
      ) : (
      <div className="page split">
        <div className="list">
          {mods.map((x) => (
            <div key={x.id} role="button" tabIndex={0} className={`row mod-row${x.id === m.id ? " selected" : ""}`}
              onClick={() => setSel(x.id)}
              onKeyDown={(e) => { if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); setSel(x.id); } }}>
              <i className="mod-ic">{x.enabled && order.length > 1 ? <em className="mod-order" title={t("mods.orderTitle")}>{order.indexOf(x) + 1}</em> : <Icon name="mods" />}</i>
              <div><b>{txt(x, x.name)}{x.hasUpdate && <i className="badge">{t("mods.update").toUpperCase()}</i>}{x.builtin && <i className="badge">{t("mods.builtin").toUpperCase()}</i>}
                {!!x.conflicts?.length && <i className="badge conflict" title={t("mods.conflictTitle")}>{t("mods.conflict").toUpperCase()}</i>}</b><small>{txt(x, x.description)}</small></div>
              <span className="ver">{x.version && `v${x.version}`}</span>
              <Toggle on={x.enabled} onChange={(v) => onToggle(x.id, v)} />
            </div>
          ))}
          <button className={`drop${over ? " over" : ""}`} onClick={() => onInstall()}><Icon name="import" /> {t("mods.drop")}</button>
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
                <Sk size="sm" disabled={place === 0} onClick={() => onMove(m.id, -1)}>{t("mods.moveUp")}</Sk>
                <Sk size="sm" disabled={place === order.length - 1} onClick={() => onMove(m.id, 1)}>{t("mods.moveDown")}</Sk></b></>}
          </div>
          {warn && <div className="warn"><Icon name="bolt" /> {warn}</div>}
          {m.conflicts?.map((c) => (
            <div key={c.id} className="warn conflict">
              <Icon name="bolt" />
              <div><b>{t(c.wins ? "mods.conflictWins" : "mods.conflictLoses", { name: nameOf(c.id, c.name), count: c.count })}</b>
                <ul className="conflict-files">{c.files.map((f) => <li key={f}>{f}</li>)}{c.count > c.files.length && <li>{t("mods.conflictMore", { count: c.count - c.files.length })}</li>}</ul></div>
            </div>
          ))}
          <div className="actions">
            <Sk size="lg" on={m.enabled} onClick={() => onToggle(m.id, !m.enabled)}><Toggle mini on={m.enabled} /> {m.enabled ? t("mods.enabled") : t("mods.disabled")}</Sk>
            {!m.example && !m.builtin && <Sk size="lg" red icon="trash" onClick={() => onUninstall(m)}>{t("mods.uninstall")}</Sk>}
          </div>
        </div>
      </div>
      )}
    </>
  );
}
