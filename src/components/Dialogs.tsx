// Confirmation window and small message at the bottom of the screen (roadmap 2.3.e-5).
import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { Sk, Toggle } from "./ui";
import { Icon } from "../icons/Icon";
import { copyLog, exportLog, gameName, listLogs, loadPicture, maxShotBytes, maxShots, openFolder, openLink, pickPictures, readLog, reportInfo, saveReport, sendReport, shotTypes,
  type Backup, type LogFile, type LogText, type Report, type ReportInfo, type ReportShot } from "../data/source";
import type { Game } from "../data/types";
import { inTauri } from "../lib/backend";
import { errorText } from "../lib/errors";
import { ago, size } from "../lib/format";
import { topLayer, useModalClose } from "../lib/nav";
import { getUpdateStatus } from "../lib/updates";
import "../styles/comfort.css";

/** Focusable interactive controls inside a modal dialog or menu overlay. */
export const MODAL_FOCUSABLE_SELECTOR = [
  "button:not([disabled])",
  "[role='button'][tabindex='0']",
  "[role='switch'][tabindex='0']",
  "input:not([type='hidden']):not([disabled])",
  "textarea:not([disabled])",
  "select:not([disabled])",
  "a[href]",
  "[tabindex]:not([tabindex='-1'])",
].join(", ");

/** Returns visible, enabled focusable descendants of `container` in DOM order. */
export function getFocusableElements(container: HTMLElement | null): HTMLElement[] {
  if (!container) return [];
  return [...container.querySelectorAll<HTMLElement>(MODAL_FOCUSABLE_SELECTOR)].filter((el) => {
    if (el.hasAttribute("hidden") || el.closest("[hidden]")) return false;
    if (typeof el.getBoundingClientRect === "function") {
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) return false;
    }
    return true;
  });
}

/** Computes the next element to focus when pressing Tab / Shift+Tab inside a focus trap. */
export function nextTabTarget(elements: HTMLElement[], current: Element | null, shiftKey: boolean): HTMLElement | null {
  if (elements.length === 0) return null;
  const idx = current instanceof HTMLElement ? elements.indexOf(current) : -1;
  if (idx < 0) return shiftKey ? elements[elements.length - 1] : elements[0];
  return elements[(idx + (shiftKey ? -1 : 1) + elements.length) % elements.length];
}

export interface DialogFocusOptions {
  initialFocus?: RefObject<HTMLElement | null>;
  /** Custom element or callback to receive focus when the dialog closes (set `false` to skip automatic restore). */
  returnFocus?: false | (() => HTMLElement | null | void);
}

/** Traps Tab / Shift+Tab inside an open dialog or menu and restores focus cleanly when it closes. */
export function useDialogFocus(ref: RefObject<HTMLElement | null>, active = true, options?: DialogFocusOptions) {
  const optRef = useRef(options);
  optRef.current = options;
  useEffect(() => {
    if (!active) return;
    const node = ref.current;
    if (!node) return;
    const prev = document.activeElement instanceof HTMLElement && !node.contains(document.activeElement)
      ? document.activeElement
      : null;

    const preferred = optRef.current?.initialFocus?.current;
    const target = preferred && node.contains(preferred) && !preferred.hasAttribute("disabled")
      ? preferred
      : getFocusableElements(node)[0] ?? node;
    if (target && document.activeElement !== target) {
      target.focus({ preventScroll: true });
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Tab") return;
      const top = topLayer();
      if (top && top !== node && !top.contains(node)) return;
      const focusables = getFocusableElements(node);
      if (focusables.length === 0) {
        e.preventDefault();
        node.focus({ preventScroll: true });
        return;
      }
      const next = nextTabTarget(focusables, document.activeElement, e.shiftKey);
      if (next) {
        e.preventDefault();
        next.focus({ preventScroll: true });
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      const rf = optRef.current?.returnFocus;
      if (rf === false) return;
      if (typeof rf === "function") {
        const el = rf();
        if (el && el.isConnected) el.focus({ preventScroll: true });
        return;
      }
      if (prev && prev.isConnected && !prev.hasAttribute("disabled")) {
        prev.focus({ preventScroll: true });
      }
    };
  }, [ref, active]);
}

/** Asks for confirmation before an action that cannot be undone in one click (delete…). */
export function Confirm({ title, text, ok, danger, safe, onOk, onCancel, children }: {
  title: string; text: string; ok: string; danger?: boolean; onOk: () => void; onCancel: () => void;
  /** Focus Cancel first without the red style (a warning, not a deletion). */
  safe?: boolean;
  /** Shown under the text (a « Don't show this message again » box). */
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const box = useRef<HTMLDivElement>(null);
  const safeFocus = useRef<HTMLDivElement>(null);
  const initialFocus = useRef<HTMLElement | null>(null);
  useModalClose(onCancel);
  // Default focus on Cancel for destructive confirmations to prevent accidental double-Enter deletion.
  useEffect(() => {
    const btns = safeFocus.current?.querySelectorAll<HTMLButtonElement>("button:not([disabled])");
    if (!btns?.length) return;
    initialFocus.current = (danger || safe) && btns.length > 1 ? btns[1] : btns[0];
  }, [danger, safe]);
  useDialogFocus(box, true, { initialFocus });
  return (
    <div ref={box} tabIndex={-1} className="vp modal confirm" role="alertdialog" aria-modal="true" aria-labelledby={titleId}>
      <div className="hd"><h2 id={titleId}>{title}</h2></div>
      <div className="bd"><p>{text}</p>{children}</div>
      <div className="ft" ref={safeFocus}>
        <Sk size="lg" red={danger} icon={danger ? "trash" : undefined} onClick={onOk}>{ok}</Sk>
        <Sk size="lg" onClick={onCancel}>{t("app.cancel")}</Sk>
      </div>
    </div>
  );
}

/** Asks for a text (rename…); Enter confirms, Esc cancels. */
export function Prompt({ title, text, value, placeholder, onOk, onCancel }: {
  title: string; text: string; value: string; placeholder: string; onOk: (v: string) => void; onCancel: () => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const [v, setV] = useState(value);
  const form = useRef<HTMLFormElement>(null);
  const input = useRef<HTMLInputElement>(null);
  useDialogFocus(form, true, { initialFocus: input });
  useEffect(() => { input.current?.select(); }, []);
  useModalClose(onCancel);
  return (
    <form ref={form} tabIndex={-1} className="vp modal confirm" role="dialog" aria-modal="true" aria-labelledby={titleId} onSubmit={(e) => { e.preventDefault(); onOk(v); }}>
      <div className="hd"><h2 id={titleId}>{title}</h2></div>
      <div className="bd">
        <input ref={input} className="field" value={v} maxLength={40} placeholder={placeholder} onChange={(e) => setV(e.target.value)} />
        <p>{text}</p>
      </div>
      <div className="ft">
        <Sk size="lg" on type="submit">{t("app.ok")}</Sk>
        <Sk size="lg" onClick={onCancel}>{t("app.cancel")}</Sk>
      </div>
    </form>
  );
}

/** The safety copies of a save: restore one (the current save is copied first). */
export function Backups({ title, list, onRestore, onClose }: { title: string; list: Backup[] | null; onRestore: (b: Backup) => void; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const box = useRef<HTMLDivElement>(null);
  useModalClose(onClose);
  useDialogFocus(box, true);
  const timeFmt = useMemo(() => new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }), [i18n.language]);
  const when = (b: Backup) => {
    const d = new Date(b.taken);
    return `${ago(t, d.toISOString(), i18n.language)} · ${timeFmt.format(d)}`;
  };
  return (
    <div ref={box} tabIndex={-1} className="vp modal confirm backups" role="dialog" aria-modal="true" aria-labelledby={titleId}>
      <div className="hd"><h2 id={titleId}>{title}</h2></div>
      <div className="bd">
        {list === null ? null : list.length === 0 ? <p>{t("backups.none")}</p> : (
          <div className="blist">
            {list.map((b, i) => (
              <div key={b.id} className="brow">
                <Icon name="clock" />
                <div className="tx"><b>{when(b)}</b><small>{i === 0 ? `${t("backups.latest")} · ` : ""}{size(t, b.size, i18n.language)}</small></div>
                <Sk size="sm" icon="refresh" onClick={() => onRestore(b)}>{t("backups.restore")}</Sk>
              </div>
            ))}
          </div>
        )}
        <p className="hint">{t("backups.explanation")}</p>
      </div>
      <div className="ft"><Sk size="lg" onClick={onClose}>{t("app.close")}</Sk></div>
    </div>
  );
}

export interface Note { text: string; error?: boolean }

/** The result of an action ("Save imported"), which disappears on its own. */
export function Toast({ note, onDone }: { note: Note; onDone: () => void }) {
  // The timer starts with the note only: onDone is a new function at each render of the app,
  // which re-renders often (preparation progress, gamepad), and must not restart it.
  const done = useRef(onDone);
  done.current = onDone;
  useEffect(() => { const id = setTimeout(() => done.current(), note.error ? 7000 : 3500); return () => clearTimeout(id); }, [note]);
  return (
    <div className={`toast${note.error ? " error" : ""}`} role="status" aria-live={note.error ? "assertive" : "polite"} aria-atomic="true">
      <Icon name={note.error ? "info" : "check"} /> {note.text}
    </div>
  );
}

// ---------- the game's logs and the bug report (decision 0008, roadmap 2.3.h) ----------

/** A log's start, in the player's language: "10 Dec, 14:03". The name is in UTC. */
function logDate(l: LogFile, lang: string): string {
  const m = /^(\d{4})-(\d\d)-(\d\d)_(\d\d)-(\d\d)-(\d\d)$/.exec(l.started);
  const d = m ? new Date(Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6])) : new Date(l.modified);
  return new Intl.DateTimeFormat(lang, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(d);
}

/** The game a log is of, by its files' stem (ie2firestorm, ie1…). */
function logGame(t: TFunction, l: LogFile, games: Game[]): string {
  const g = games.find((x) => x.stem === l.game) ?? games.find((x) => l.game.startsWith(x.stem ?? "\0"));
  return g ? [gameName(t, g), g.region].filter(Boolean).join(" · ") : l.game;
}

/** The game's logs: one per game started (the last 10 of each game), to read, copy, save or
 *  join to a bug report. */
export function Logs({ games, start, onAttach, onClose, onNote }: {
  games: Game[]; start?: string; onAttach: (l: LogFile) => void; onClose: () => void; onNote: (n: Note) => void;
}) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const box = useRef<HTMLDivElement>(null);
  useModalClose(onClose);
  useDialogFocus(box, true);
  const [list, setList] = useState<LogFile[] | null>(null);
  const [sel, setSel] = useState<string | undefined>(start);
  const [text, setText] = useState<LogText | null>(null);
  const view = useRef<HTMLPreElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { listLogs().then((l) => { setList(l); setSel((s) => (s && l.some((x) => x.name === s) ? s : l[0]?.name)); }).catch(fail); }, [fail]);
  useEffect(() => { setText(null); if (sel) readLog(sel).then(setText).catch(fail); }, [sel, fail]);
  // The end first: that is where a crash is.
  useEffect(() => { if (view.current) view.current.scrollTop = view.current.scrollHeight; }, [text]);
  const log = list?.find((l) => l.name === sel);
  const onListKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!list?.length || (e.key !== "ArrowUp" && e.key !== "ArrowDown" && e.key !== "Home" && e.key !== "End")) return;
    e.preventDefault();
    e.stopPropagation();
    const cur = list.findIndex((l) => l.name === sel);
    const nextIdx = e.key === "Home" ? 0
      : e.key === "End" ? list.length - 1
      : Math.min(list.length - 1, Math.max(0, (cur < 0 ? 0 : cur) + (e.key === "ArrowDown" ? 1 : -1)));
    setSel(list[nextIdx].name);
    const btn = listRef.current?.querySelectorAll<HTMLButtonElement>("button.brow")[nextIdx];
    btn?.focus();
    btn?.scrollIntoView({ block: "nearest" });
  };
  return (
    <div ref={box} tabIndex={-1} className="vp modal confirm logs" role="dialog" aria-modal="true" aria-labelledby={titleId}>
      <div className="hd"><h2 id={titleId}>{t("logs.title")}</h2><span>{t("logs.subtitle")}</span></div>
      <div className="bd">
        {list?.length === 0 ? <p>{t("logs.none")}</p> : (
          <div className="logs-body">
            <div ref={listRef} className="blist" onKeyDown={onListKeyDown}>
              {list?.map((l) => (
                <button key={l.name} type="button" className={`brow${l.name === sel ? " on" : ""}`} aria-pressed={l.name === sel} onClick={() => setSel(l.name)}>
                  <Icon name="news" />
                  <div className="tx"><b>{logGame(t, l, games)}</b><small>{logDate(l, i18n.language)} · {size(t, l.size, i18n.language)}</small></div>
                </button>
              ))}
            </div>
            <pre ref={view} className="log-view" tabIndex={0}>{text?.truncated ? t("logs.truncated") + "\n" : ""}{text?.text}</pre>
          </div>
        )}
        <p className="hint">{t("logs.hint")}</p>
      </div>
      <div className="ft">
        <Sk size="sm" icon="copy" disabled={!log} onClick={() => log && copyLog(log.name).then(() => onNote({ text: t("logs.copied") })).catch(fail)}>{t("logs.copy")}</Sk>
        <Sk size="sm" icon="save" disabled={!log} onClick={() => log && exportLog(log).then((done) => { if (done) onNote({ text: t("logs.saved") }); }).catch(fail)}>{t("logs.save")}</Sk>
        <Sk size="sm" icon="bug" on disabled={!log} onClick={() => log && onAttach(log)}>{t("logs.attach")}</Sk>
        <Sk size="sm" icon="folder" className="push" onClick={() => openFolder("logs").catch(fail)}>{t("logs.folder")}</Sk>
        <Sk size="sm" onClick={onClose}>{t("app.close")}</Sk>
      </div>
    </div>
  );
}

const pictureMime: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp" };
const mimeOf = (name: string) => pictureMime[name.split(".").pop()?.toLowerCase() ?? ""] ?? "image/png";

/** A picture of the browser (paste, file input) read as base64. */
function readPicture(f: File): Promise<ReportShot> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve({ name: f.name || "screenshot.png", data: String(r.result).replace(/^data:[^,]*,/, "") });
    r.onerror = () => reject(r.error ?? new Error(`Could not read ${f.name || "screenshot"}`));
    r.readAsDataURL(f);
  });
}

/** What the form starts with (the browser preview's `?bug=filled`). */
export interface ReportDraft { title?: string; description?: string; discordUser?: string; shots?: ReportShot[] }

/** « Report a bug »: title, description, screenshots, the versions and the platform filled in,
 *  the game's latest log joined. Sent to the project's Discord bot; saved as a .zip when it
 *  cannot be sent. */
export function BugReport({ hidden, game, games, log: given, draft, onLogs, onClose, onNote }: {
  /** Kept (with what is typed) while the logs window is open over it. */
  hidden?: boolean;
  game: Game; games: Game[];
  /** The log chosen in the logs window (otherwise the latest of the game). */
  log?: LogFile | null;
  draft?: ReportDraft;
  onLogs: (current?: string) => void; onClose: () => void; onNote: (n: Note) => void;
}) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const box = useRef<HTMLDivElement>(null);
  const titleRef = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  useEffect(() => {
    opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => {
      if (opener.current?.isConnected && !opener.current.hasAttribute("disabled")) {
        opener.current.focus({ preventScroll: true });
      }
    };
  }, []);
  useModalClose(onClose, !hidden);
  useDialogFocus(box, !hidden, { initialFocus: titleRef, returnFocus: false });
  const [title, setTitle] = useState(draft?.title ?? "");
  const [description, setDescription] = useState(draft?.description ?? "");
  const [shots, setShots] = useState<ReportShot[]>(draft?.shots ?? []);
  const [gameText, setGameText] = useState([gameName(t, game), game.region].filter(Boolean).join(" · "));
  const [gameVersion, setGameVersion] = useState("");
  const [launcherVersion, setLauncherVersion] = useState("");
  const [platform, setPlatform] = useState("");
  const [discordUser, setDiscordUser] = useState(draft?.discordUser ?? "");
  const [info, setInfo] = useState<ReportInfo | null>(null);
  const [latest, setLatest] = useState<LogFile | null>(null);
  const [withLog, setWithLog] = useState(true);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const [over, setOver] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => {
    let alive = true;
    reportInfo().then((i) => { if (!alive) return; setInfo(i); setLauncherVersion(i.launcherVersion); setPlatform(i.platform); }).catch(fail);
    getUpdateStatus({ localOnly: true }).then((s) => { if (alive) setGameVersion([game.id, s.kit.current && `kit ${s.kit.current}`].filter(Boolean).join(" · ")); }).catch(() => { if (alive) setGameVersion(game.id); });
    listLogs().then((l) => { if (alive) setLatest(l.find((x) => x.game === game.stem) ?? l[0] ?? null); }).catch(() => {});
    return () => { alive = false; };
  }, [fail, game]);
  const log = given ?? latest;

  const add = useCallback((more: ReportShot[]) => setShots((old) => {
    const ok = more.filter((s) => {
      const bytes = Math.floor(s.data.length * 3 / 4);
      if (!shotTypes.includes(s.name.split(".").pop()?.toLowerCase() ?? "") && !/^(iVBOR|\/9j\/|UklGR)/.test(s.data)) { onNote({ text: t("errors.report.badShot", { name: s.name }), error: true }); return false; }
      if (bytes > maxShotBytes) { onNote({ text: t("errors.report.shotTooBig", { name: s.name, max: maxShotBytes / 1024 / 1024 }), error: true }); return false; }
      return true;
    });
    if (old.length + ok.length > maxShots) onNote({ text: t("errors.report.tooManyShots", { max: maxShots }), error: true });
    return [...old, ...ok].slice(0, maxShots);
  }), [onNote, t]);
  const addFiles = useCallback((files: FileList | File[] | null | undefined) => {
    const list = Array.from(files ?? []).filter((f) => f.type.startsWith("image/"));
    if (list.length) Promise.all(list.map(readPicture)).then(add).catch(fail);
  }, [add, fail]);
  // A picture pasted anywhere in the form (Ctrl+V after a screenshot).
  useEffect(() => {
    if (hidden) return;
    const paste = (e: ClipboardEvent) => { const files = e.clipboardData?.files; if (files?.length) { e.preventDefault(); addFiles(files); } };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  }, [hidden, addFiles]);
  // In the window, a dropped file arrives as a path (Tauri); in the browser, as a file.
  useEffect(() => {
    if (!inTauri || hidden) return;
    let alive = true;
    let off: (() => void) | undefined;
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) => {
        if (!alive) return undefined;
        return getCurrentWebview().onDragDropEvent((e) => {
          if (!alive) return;
          const p = e.payload;
          if (p.type === "over" || p.type === "enter") setOver(true);
          else if (p.type === "leave") setOver(false);
          else if (p.type === "drop") { setOver(false); Promise.all(p.paths.map(loadPicture)).then(add).catch(fail); }
        });
      })
      .then((f) => {
        if (!f) return;
        if (alive) off = f;
        else f();
      })
      .catch(() => {});
    return () => { alive = false; off?.(); };
  }, [add, fail, hidden]);
  const browse = () => pickPictures().then((l) => { if (l === null) input.current?.click(); else add(l); }).catch(fail);

  const report = (): Report => ({
    title: title.trim(), description: description.trim(), game: gameText, gameVersion, launcherVersion, platform,
    discordUser: discordUser.trim() || undefined, shots, log: withLog && log ? log.name : undefined, gameCode: game.id,
  });
  const save = () => saveReport(report()).then((done) => { if (done) { onNote({ text: t("report.savedZip") }); onClose(); } }).catch(fail);
  const send = () => {
    if (!title.trim()) { onNote({ text: t("errors.report.noTitle"), error: true }); titleRef.current?.focus(); return; }
    setBusy(true); setFailed(null);
    sendReport(report()).then(() => { onNote({ text: t("report.sent") }); onClose(); })
      .catch((e) => { setFailed(errorText(e, t)); onNote({ text: t("report.failed"), error: true }); })
      .finally(() => setBusy(false));
  };
  const offline = info && !info.canSend;
  const field = (label: string, value: string, set: (v: string) => void, placeholder: string) => (
    <label className="rf"><small>{label}</small><input className="field sm" value={value} placeholder={placeholder} onChange={(e) => set(e.target.value)} /></label>
  );
  return (
    <div ref={box} tabIndex={-1} className="vp modal confirm report" role="dialog" aria-modal="true" aria-labelledby={titleId} hidden={hidden}>
      <div className="hd"><h2 id={titleId}>{t("report.title")}</h2><span>{t("report.subtitle")}</span></div>
      <div className="bd">
        <label className="rf"><small>{t("report.titleField")}</small>
          <input ref={titleRef} className="field" value={title} maxLength={100} placeholder={t("report.titlePlaceholder")} onChange={(e) => setTitle(e.target.value)} autoFocus /></label>
        <label className="rf"><small>{t("report.description")}</small>
          <textarea className="field area" value={description} maxLength={3500} placeholder={t("report.descriptionPlaceholder")} onChange={(e) => setDescription(e.target.value)} /></label>
        <div className="rf"><small>{t("report.shots", { max: maxShots })}</small>
          <div className="shots-row">
            {shots.map((s, i) => (
              <div key={i} className="shot-thumb" title={s.name}>
                <img src={`data:${mimeOf(s.name)};base64,${s.data}`} alt={s.name} />
                <button type="button" className="x" title={t("report.removeShot")} aria-label={t("report.removeShot")} onClick={() => setShots((l) => l.filter((_, j) => j !== i))}>×</button>
              </div>
            ))}
            {shots.length < maxShots && (
              <div className={`drop shot-drop${over ? " over" : ""}`} role="button" tabIndex={0} onClick={browse}
                onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); browse(); } }}
                onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
                onDrop={(e) => { e.preventDefault(); setOver(false); addFiles(e.dataTransfer.files); }}>
                <Icon name="image" /> {t("report.dropShots")}
              </div>
            )}
            <input ref={input} type="file" hidden multiple accept="image/png,image/jpeg,image/webp" onChange={(e) => { addFiles(e.target.files); e.target.value = ""; }} />
          </div>
        </div>
        <div className="rf-grid four">
          {field(t("report.game"), gameText, setGameText, t("report.gamePlaceholder"))}
          {field(t("report.gameVersion"), gameVersion, setGameVersion, t("report.gameVersionPlaceholder"))}
          {field(t("report.launcherVersion"), launcherVersion, setLauncherVersion, t("report.launcherVersionPlaceholder"))}
          {field(t("report.platform"), platform, setPlatform, t("report.platformPlaceholder"))}
        </div>
        <div className="rf-grid">
          <label className="rf"><small>{t("report.discordUser")}</small>
            <input className="field sm" value={discordUser} maxLength={40} placeholder={t("report.discordPlaceholder")} onChange={(e) => setDiscordUser(e.target.value)} /></label>
          <div className="rf rf-log">
            <small>{t("report.logs")}</small>
            <div className="rf-log-row">
              <Toggle on={withLog && !!log} onChange={log ? setWithLog : undefined} />
              <span className="log-name" title={log ? `${logGame(t, log, games)} · ${log.name}` : undefined}>{log ? t("report.logOf", { date: logDate(log, i18n.language) }) : t("report.noLog")}</span>
              <Sk size="sm" icon="news" onClick={() => onLogs(log?.name)}>{t("report.seeLogs")}</Sk>
            </div>
          </div>
        </div>
        {failed || offline
          ? <div className="report-off"><p>{failed ? t("report.failedText", { error: failed }) : t("report.offline")}</p></div>
          : <>
              <div className="report-notice"><p>{t("report.publicNotice")}</p></div>
              <p className="hint">{t("report.privacy")}</p>
            </>}
      </div>
      <div className="ft">
        {!offline && <Sk size="sm" on={!failed} icon="bug" disabled={busy} onClick={send}>{busy ? t("report.sending") : t(failed ? "report.retry" : "report.send")}</Sk>}
        <Sk size="sm" on={!!(offline || failed)} icon="save" disabled={busy} onClick={save}>{t("report.save")}</Sk>
        <Sk size="sm" icon="discord" onClick={() => openLink("discord").catch(fail)}>{t("report.discord")}</Sk>
        <Sk size="sm" className="push" onClick={onClose}>{t("app.cancel")}</Sk>
      </div>
    </div>
  );
}
