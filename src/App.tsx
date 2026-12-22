import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { music as musicPlayer, useMusicPause, useMusicState } from "./lib/music";
import { MusicMenu } from "./components/MusicMenu";
import { useTranslation } from "react-i18next";
import { TitleBar } from "./components/TitleBar";
import { Nav, multiPages, pageLabel, pages, pagesOf, type MultiPageId, type PageId } from "./components/Nav";
import { Footer, type Hint } from "./components/Footer";
import { GameMenu, LangMenu, SaveMenu } from "./components/Menus";
import { News } from "./components/News";
import { Act, Empty, Sk } from "./components/ui";
import { Home, Home3ds } from "./pages/Home";
import { Saves, Saves3ds } from "./pages/Saves";
import { Mods } from "./pages/Mods";
import { isIe3, randomizerFor } from "./lib/randomizer";
import { Achievements } from "./pages/Achievements";
import { Gallery } from "./pages/Gallery";
import { Settings } from "./pages/Settings";
import { Multiplayer } from "./pages/Multiplayer";
import { Editor } from "./pages/Editor";
import { Editor3ds } from "./pages/Editor3ds";
import { useUpdates } from "./lib/updates";
import { followAccessibility } from "./lib/accessibility";
import { needsTrustPrompt, trustNative } from "./lib/nativeMods";
import { blockingDialogOpen, modalOpen, navigationPaused, pageSide, useNavigation, usePageKeys } from "./lib/nav";
import { gameSettings, setGameSettings, currentSave, discordText, loadGames, setGame, pickCartridge, currentGame, importInstall, readiness, kit3dsStatus, type Kit3dsStatus, gameName, type Readiness, deleteSave, duplicateSave, exportSave, renameSave, listBackups, restoreBackup, type Backup, pickSaveFile, importSaveFrom, launcherSettings, setLauncherSettings, loadDeletedSaves, restoreSave, rebuildGame, loadStates, deleteState, type QuickSave, installMod, uninstallMod, loadMods, moveMod, loadDeletedMods, restoreMod, loadSaves, loadShots, openFolder, play as startGame, setModEnabled } from "./data/source";
import { Backups, BugReport, Confirm, Logs, Prompt, Toast, type Note, type ReportDraft } from "./components/Dialogs";
import { DeletedMods, DeletedSaves, QuickSaves } from "./components/SaveFiles";
import { Preparation } from "./components/Preparation";
import { AddCartridge } from "./components/Cartridges";
import { cartridgeSearchText, cartridgeSubtitle, cartridgeTitle, family, families, is3ds, isComingSoon, isPreview, ownedRegions, regionInUse, regionKey, rememberRegion, sideOf, switchTo, versionPicker, type AddFor } from "./lib/cartridges";
import { Search, type SearchItem } from "./components/Search";
import { multiHiddenSettings, multiOnlySettings, searchableSettings, soloOnlySettings } from "./pages/Settings";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "./lib/backend";
import { CLOUD_CHANGED, GAME_STARTED, accountStatus, type AccountStatus } from "./lib/cloud";
import { achievementsFor } from "./data/achievements";
import type { Game, Mod, Save, Shot } from "./data/types";
import { Backdrop, reloadArt } from "./lib/art";
import { cartridgeLanguages, isOtherVersion, saveName, versionText } from "./lib/format";
import { errorCode, errorParams, errorText } from "./lib/errors";
import { usePreparation, type Prep } from "./lib/preparation";
import i18nInstance, { gameLanguages, languages, setLanguage } from "./i18n";
import { takeGameChoice } from "./lib/pad";
import type { LauncherMode, LogFile } from "./data/source";
import { mockReportDraft } from "./data/mock";

/** In the browser, "?logs" opens the logs window, "?bug" the bug report ("?bug=filled": filled
 *  in, with a screenshot), for screenshots. */
const toolParams = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
const startTool = inTauri ? null : toolParams.has("logs") ? "logs" : toolParams.has("bug") ? "report" : null;

type Menu = "save" | "lang" | "game" | "music" | null;

/** Before the versions are read (Rust `versions`): IE2 Tempête de Feu. */
const defaultGame: Game = { id: "BEEF", nameKey: "games.fire", region: "FR", art: "a18", ready: true, current: true };

const multiHints: [Hint, string][] = [["UD", "hints.select"], ["A", "hints.edit"], ["B", "hints.back"], ["LR", "hints.tabs"]];
const hints: Record<PageId, [Hint, string][]> = {
  online: [["A", "hints.play"], ["B", "hints.back"], ["LR", "hints.tabs"], ["K", "hints.search"]],
  character: multiHints, friends: multiHints, account: multiHints,
  home: [["A", "hints.play"], ["B", "hints.back"], ["LR", "hints.tabs"], ["K", "hints.search"]],
  saves: [["A", "hints.play"], ["UD", "hints.select"], ["X", "hints.duplicate"], ["B", "hints.back"], ["LR", "hints.tabs"]],
  mods: [["A", "hints.toggle"], ["UD", "hints.select"], ["B", "hints.back"], ["LR", "hints.tabs"]],
  achievements: [["UD", "hints.browse"], ["X", "hints.filter"], ["B", "hints.back"], ["LR", "hints.tabs"]],
  gallery: [["A", "hints.enlarge"], ["X", "hints.copy"], ["Y", "hints.delete"], ["B", "hints.back"], ["LR", "hints.tabs"]],
  editor: [["B", "hints.back"], ["LR", "hints.tabs"]],
  settings: [["UD", "hints.select"], ["A", "hints.edit"], ["B", "hints.back"], ["LR", "hints.tabs"]],
};
/** A 3DS edition has one game save: nothing to pick or duplicate on its Saves page. */
const hints3dsSaves: [Hint, string][] = [["A", "hints.play"], ["B", "hints.back"], ["LR", "hints.tabs"]];
/** A list page with nothing in it: only the keys that still do something. */
const hintsEmpty: [Hint, string][] = [["B", "hints.back"], ["LR", "hints.tabs"]];
/** Home while the game is being prepared: there is nothing to play yet. */
const hintsPrep: [Hint, string][] = [["LR", "hints.tabs"], ["K", "hints.search"]];

/** Reads the initial state from the address (#page/menu), handy for screenshots and development. */
function fromHash(): { page: PageId; menu: Menu; news: boolean } {
  const [p, m] = location.hash.slice(1).split("/");
  const page = ([...pages, ...multiPages].some(([id]) => id === p) ? p : "home") as PageId;
  return { page, menu: (["save", "lang", "game"].includes(m) ? m : null) as Menu, news: m === "news" };
}

/** No save: start a game, or import one (or put back a deleted one). */
/** « Don't show this message again » under the other-version question (import and play). */
function DontAsk({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const { t } = useTranslation();
  return (
    <label className="dont-ask">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      <span>{t("saves.dontAskAgain")}</span>
    </label>
  );
}

function NoSave({ running, error, deleted, onNew, onImport, onDeleted }: { running: boolean; error: unknown; deleted: number; onNew: () => void; onImport: () => void; onDeleted: () => void }) {
  const { t } = useTranslation();
  usePageKeys({ a: onNew });
  return (
    <div className="page nosave">
      <Act label={t(running ? "home.playing" : "home.newGame")} busy={running} onClick={onNew} />
      {error != null && <div className="play-error">{errorText(error, t)}</div>}
      <Empty icon="save" title={t("empty.savesTitle")} text={t("empty.saves")}
        action={<div className="empty-actions">
          <Sk size="sm" icon="import" onClick={onImport}>{t("saves.import")}</Sk>
          {deleted > 0 && <Sk size="sm" icon="refresh" onClick={onDeleted}>{t("saves.deletedButton", { count: deleted })}</Sk>}
        </div>} />
    </div>
  );
}

/** The pause menu of the version played speaks the launcher's language (Settings › Language),
 *  even when that version's settings file was made before, or by the game itself. */
function syncGameLanguage() {
  const lang = i18nInstance.language;
  if (!gameLanguages.includes(lang)) return;
  gameSettings().then((g) => { if (g["ui.language"] !== lang) return setGameSettings({ "ui.language": lang }); }).catch(() => {});
}

export default function App() {
  const { t, i18n } = useTranslation();
  const init = useMemo(fromHash, []);
  const [page, setPage] = useState<PageId>(init.page);
  useEffect(followAccessibility, []);
  // The side shown (Solo or Multiplayer), the last one used (launcher settings). The switch is
  // there only when the launcher has an online server (the account is configured).
  const [mode, setModeState] = useState<LauncherMode>("solo");
  const modeRef = useRef<LauncherMode>("solo");
  modeRef.current = mode;
  const [account, setAccount] = useState<AccountStatus | null>(null);
  const refreshAccount = useCallback(() => { accountStatus().then(setAccount).catch(() => setAccount({ configured: false, signedIn: false, profile: null, policy: null, offline: true })); }, []);
  useEffect(() => {
    refreshAccount();
    window.addEventListener(CLOUD_CHANGED, refreshAccount);
    return () => window.removeEventListener(CLOUD_CHANGED, refreshAccount);
  }, [refreshAccount]);
  const online = !!account?.configured;
  useEffect(() => {
    launcherSettings().then((c) => {
      if (c.mode !== "multi") return;
      setModeState("multi");
      setPage((p) => (multiPages.some(([id]) => id === p) ? p : "online"));
    }).catch(() => {});
  }, []);
  // No online server: the Solo side only.
  useEffect(() => { if (account && !account.configured && mode === "multi") { setModeState("solo"); setPage("home"); } }, [account, mode]);
  // Switching sides plays a short transition (styles: account.css, « Solo / Multiplayer »).
  const [modeAnim, setModeAnim] = useState<LauncherMode | null>(null);
  const modeAnimTimer = useRef<number | null>(null);
  const setMode = useCallback((m: LauncherMode) => {
    if (m === modeRef.current) return;
    setModeState(m);
    setModeAnim(m);
    if (modeAnimTimer.current !== null) window.clearTimeout(modeAnimTimer.current);
    modeAnimTimer.current = window.setTimeout(() => setModeAnim(null), 650);
    setMenu(null);
    // Settings is on both sides; any other page goes to the side's home.
    setPage((p) => (p === "settings" ? p : m === "multi" ? "online" : "home"));
    launcherSettings().then((c) => setLauncherSettings({ ...c, mode: m })).catch(() => {});
  }, []);
  const [menu, setMenu] = useState<Menu>(init.menu);
  const [news, setNews] = useState(init.news);
  const [saves, setSaves] = useState<Save[] | null>(null);
  const [saveId, setSaveId] = useState("");
  // The versions of the game (Tempête de Feu, Tempête de Glace) and the one played (cartridge.rs).
  const [games, setGames] = useState<Game[]>([]);
  // Choosing a version shows it at once; a slow read of the versions started before a later
  // choice is dropped, so it can never put back the version chosen before (cartridges.ts).
  const [picker] = useState(() => versionPicker({ load: loadGames, set: setGame, show: setGames }));
  const reloadGames = useCallback(() => picker.reload().catch((e) => console.error("Could not read the versions", e)), [picker]);
  useEffect(() => { void reloadGames(); }, [reloadGames]);
  const music = useMusicState().playing;
  // The mods, read again each time the page opens (one may have been dropped into the folder).
  const [mods, setMods] = useState<Mod[]>([]);
  const langs = useMemo(languages, []);
  const [search, setSearch] = useState(false);
  // A settings page asked from outside (search): Settings opens on it.
  const [settingsAt, setSettingsAt] = useState<{ section: string; n: number } | null>(null);

  useEffect(syncGameLanguage, []);
  // The saves in the game folder (Rust side): the one in the version's settings file if listed,
  // otherwise the most recent of the version's own cartridge, otherwise the most recent.
  const firstSave = (list: Save[], cur: string | null | undefined) => {
    if (cur && list.some((s) => s.id === cur)) return cur;
    const id = currentGame()?.id;
    return (list.find((s) => !id || !isOtherVersion(s, id)) ?? list[0])?.id ?? "";
  };
  useEffect(() => {
    // The save from ie2firestorm.ini (the game's) if it is in the list, otherwise the most recent.
    Promise.all([loadSaves(), currentSave()]).then(([list, cur]) => {
      setSaves(list);
      setSaveId((id) => id || firstSave(list, cur));
    })
      .catch((e) => { console.error("Could not read the saves", e); setSaves([]); });
  }, []);
  const save = saves?.find((s) => s.id === saveId) ?? saves?.[0];
  const game = games.find((g) => g.current) ?? games[0] ?? defaultGame;
  const ctr = is3ds(game);
  // Where an IE3 edition keeps the saves set aside (saves.rs `remove_3ds`, the 3DS engine's own place).
  const setAside3ds = `saves/${game.stem ?? "ie3"}/save-backups/`;
  // No cartridge given yet (the first run): the game picker and the home page stay neutral
  // instead of showing the version picked by default.
  const noGame = !games.some((g) => g.ready);
  const toggleMenu = (m: Exclude<Menu, null>) => setMenu((cur) => (cur === m ? null : m));
  // The screenshots, read again each time the Gallery opens (the game may have taken some).
  const [shots, setShots] = useState<Shot[]>([]);
  useEffect(() => { if (page === "gallery") loadShots().then(setShots).catch((e) => console.error("Could not read the screenshots", e)); }, [page]);
  useEffect(() => { if (page === "mods") loadMods().then(setMods).catch((e) => console.error("Could not read the mods", e)); }, [page]);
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
  // Managing saves: each action reads the list again, picks the new save, and says what happened.
  const [note, setNote] = useState<Note | null>(null);
  // The game's logs and the bug report (Settings › Advanced, the footer): the logs window opened
  // from the report joins the log chosen to it.
  const [report, setReport] = useState<{ log?: LogFile | null; draft?: ReportDraft } | null>(startTool === "report" && toolParams.get("bug") !== "filled" ? {} : null);
  useEffect(() => { if (startTool === "report" && toolParams.get("bug") === "filled") void mockReportDraft().then((draft) => setReport({ draft })); }, []);
  const [logs, setLogs] = useState<{ start?: string } | null>(startTool === "logs" ? {} : null);
  const openTool = (tool: "logs" | "report") => (tool === "logs" ? setLogs({}) : setReport({}));
  const [confirmDelete, setConfirmDelete] = useState<Save | null>(null);
  const [uninstalling, setUninstalling] = useState<Mod | null>(null);
  const [renaming, setRenaming] = useState<Save | null>(null);
  const [backups, setBackups] = useState<{ save: Save; list: Backup[] | null } | null>(null);
  const [restoring, setRestoring] = useState<Backup | null>(null);
  const fail = (e: unknown) => setNote({ text: errorText(e, t), error: true });
  // The deleted saves and the quick saves, read when the Saves page opens and after each change.
  const [files, setFiles] = useState<"deleted" | "states" | null>(null);
  const [deletedSaves, setDeletedSaves] = useState<Save[] | null>(null);
  const [states, setStates] = useState<QuickSave[] | null>(null);
  const reloadFiles = useCallback(() => {
    loadDeletedSaves().then(setDeletedSaves).catch((e) => { console.error("Could not read the deleted saves", e); setDeletedSaves([]); });
    loadStates().then(setStates).catch((e) => { console.error("Could not read the quick saves", e); setStates([]); });
  }, []);
  useEffect(() => { if (page === "saves" || page === "home") reloadFiles(); }, [page, reloadFiles]);
  const reload = (pick?: string) => loadSaves().then((list) => { setSaves(list); if (pick) setSaveId(pick); });
  // The save editor (components/SaveEditor.tsx) changed a save: its summary is read again.
  useEffect(() => {
    const f = () => { loadSaves().then(setSaves).catch(fail); };
    window.addEventListener("ie-saves-changed", f);
    return () => window.removeEventListener("ie-saves-changed", f);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // A save of another version (Ventisca Eterna while Tempête de Feu is played) asks first, on import
  // as on play, unless the player ticked « Don't show this message again » (Settings › Advanced
  // turns it back on). The Rust side checks the same setting.
  const [warnOther, setWarnOther] = useState(true);
  const [dontAsk, setDontAsk] = useState(false);
  useEffect(() => {
    launcherSettings().then((c) => setWarnOther(c.warnOtherVersion !== false)).catch(() => {});
    const f = (e: Event) => setWarnOther((e as CustomEvent<{ warnOtherVersion?: boolean }>).detail?.warnOtherVersion !== false);
    window.addEventListener("launcher-settings", f);
    return () => window.removeEventListener("launcher-settings", f);
  }, []);
  const stopAsking = () => { setWarnOther(false); launcherSettings().then((c) => setLauncherSettings({ ...c, warnOtherVersion: false })).catch(fail); };
  const [otherImport, setOtherImport] = useState<{ path: string; code: string } | null>(null);
  const importFrom = (path: string, force = false) => {
    importSaveFrom(path, force || !warnOther)
      .then((id) => reload(id).then(() => setNote({ text: t("saves.imported") })))
      .catch((e) => { if (errorCode(e) === "saves.otherVersion") { setDontAsk(false); setOtherImport({ path, code: errorParams(e).code ?? "" }); } else fail(e); });
  };
  const saveActions = {
    onImport: () => { setMenu(null); pickSaveFile().then((path) => { if (path) importFrom(path); }).catch(fail); },
    onDuplicate: (id: string) => duplicateSave(id).then((nid) => reload(nid).then(() => setNote({ text: t("saves.duplicated") }))).catch(fail),
    onRename: (id: string) => setRenaming(saves?.find((s) => s.id === id) ?? null),
    onBackups: (id: string) => {
      const save = saves?.find((s) => s.id === id);
      if (!save) return;
      setBackups({ save, list: null });
      listBackups(id).then((list) => setBackups({ save, list })).catch((e) => { setBackups(null); fail(e); });
    },
    onExport: (id: string) => exportSave(id, saves?.find((x) => x.id === id)?.code).then((done) => { if (done) setNote({ text: t("saves.exported") }); }).catch(fail),
    onDelete: (id: string) => setConfirmDelete(saves?.find((s) => s.id === id) ?? null),
  };
  const reloadMods = () => loadMods().then(setMods);
  // The uninstalled mods (mods/.deleted/), read when the Mods page opens and after each change.
  const [deletedMods, setDeletedMods] = useState<Mod[] | null>(null);
  const [modBin, setModBin] = useState(false);
  const reloadDeletedMods = () => loadDeletedMods().then(setDeletedMods).catch(() => setDeletedMods([]));
  useEffect(() => { if (page === "mods") void reloadDeletedMods(); }, [page, game.id]);
  const onMoveMod = (id: string, step: 1 | -1) => moveMod(id, step).then(reloadMods).catch(fail);
  const onRestoreMod = (m: Mod) => restoreMod(m.id).then(reloadMods).then(() => { setNote({ text: t("mods.restored", { name: m.name }) }); return reloadDeletedMods(); }).catch(fail);
  const onInstallMod = useCallback((path?: string) => {
    installMod(path).then((r) => {
      if (!r) return;
      return loadMods().then(setMods).then(() => setNote({ text: t(r.replaced ? "mods.replacedDone" : "mods.installDone", { name: r.name }) }));
    }).catch((e) => setNote({ text: errorText(e, t), error: true }));
  }, [t]);
  const doUninstall = (m: Mod) => {
    setUninstalling(null);
    uninstallMod(m.id).then(reloadMods).then(() => { setNote({ text: t("mods.uninstalled", { name: m.name }) }); return reloadDeletedMods(); }).catch(fail);
  };
  const doDelete = (s: Save) => {
    setConfirmDelete(null);
    deleteSave(s.id).then(() => reload().then(() => { setSaveId(""); setNote({ text: t("saves.deleted") }); reloadFiles(); })).catch(fail);
  };
  const doRestore = (s: Save) => {
    restoreSave(s.id).then((id) => reload(id)).then(() => { setNote({ text: t("saves.restored", { name: saveName(t, s) }) }); reloadFiles(); }).catch(fail);
  };
  const doDeleteStates = (ids: string[]) => {
    ids.reduce((p, id) => p.then(() => deleteState(id)), Promise.resolve())
      .then(() => setNote({ text: t("saves.states.deleted", { count: ids.length }) })).catch(fail).finally(reloadFiles);
  };
  // Is the game ready? Otherwise the home page shows the first launch or the preparation.
  const [ready, setReady] = useState<Readiness | null>(null);
  // The version's full title, in its region's language ("Inazuma Eleven 2: Firestorm"), and its region.
  const fullTitle = `${cartridgeTitle(game, "full", t)} · ${game.region}`;
  useEffect(() => { discordText(t("discord.inLauncher"), fullTitle, [t("discord.buttonServer"), t("discord.buttonGet")]).catch(() => {}); }, [t, i18n.language, fullTitle]);
  useEffect(() => { readiness().then(setReady).catch((e) => { console.error("Could not read the game state", e); setReady("ready"); }); }, []);
  // The add-cartridge dialog (open: what it was opened for). In the browser, "?add" (or
  // "?add=ie2") opens it (screenshots).
  const [addFor, setAddFor] = useState<AddFor | null>(() => { const a = new URLSearchParams(location.search).get("add"); return a === null ? null : { family: a || undefined }; });
  // Another version: its saves, mods, pictures and state (the preparation may have chosen it too).
  const savesRead = useRef(0);
  const versionChanged = useCallback(() => {
    void reloadGames();
    syncGameLanguage();
    reloadArt();
    void musicPlayer.load();
    // Only the latest read: the saves of the version chosen before never replace the new one's.
    const mine = ++savesRead.current;
    Promise.all([loadSaves(), currentSave()]).then(([list, cur]) => {
      if (mine !== savesRead.current) return;
      setSaves(list);
      setSaveId(firstSave(list, cur));
    }).catch(() => {});
    loadMods().then(setMods).catch(() => {});
  }, [reloadGames]);
  // Ready, unless the cartridge was another game's than the kit's (noGameKit): the Rust side says.
  const onReady = (p: Prep) => {
    versionChanged();
    // A cartridge just added: the version it was recognised as (the Rust side chose it).
    Promise.all([readiness(), loadGames()]).then(([r]) => {
      setReady(r);
      const g = currentGame();
      if (r === "ready") setNote({ text: p.adding && g ? t("cartridges.ready", { game: versionLabel(g) }) : t("prep.ready") });
    }).catch(() => setReady("ready"));
  };
  const onRefresh = useCallback(() => { readiness().then(setReady).catch(() => {}); versionChanged(); }, [versionChanged]);
  // The preparation, whatever started it (the drop zone, the « Add a cartridge » dialog, a
  // rebuild): one progress and one Cancel, on the home page.
  const prep = usePreparation({
    ready: onReady,
    // A failure: the preparation page says it, unless the version shown is still ready (a
    // cartridge added beside it): then a message says it and the home page stays.
    failed: (error) => {
      versionChanged();
      readiness().then((r) => {
        setReady(r);
        if (r === "ready") { setNote({ text: errorText(error, t), error: true }); prep.clearError(); }
      }).catch(() => {});
    },
    // Cancelled: the Rust side put everything back as before (a cartridge being added is gone).
    cancelled: (p) => { onRefresh(); setNote({ text: t(p.adding ? "cartridges.cancelled" : "prep.cancelled") }); },
  });
  // The preparation page shows while the game is not ready, and during any preparation.
  const prepping = ready !== null && (ready !== "ready" || prep.busy);
  /** "Firestorm · EU · English": a version's name, region and language. */
  const versionLabel = (v: Game) => [gameName(t, v), v.region, cartridgeLanguages(v.languages)].filter(Boolean).join(" · ");
  const pickGame = (id: string) => {
    setMenu(null);
    // Compared with the version last chosen, not with this render's (it may be older).
    const chosen = picker.choose(id);
    if (!chosen) return;
    chosen.then((latest) => {
      versionChanged();
      return readiness().then((r) => { if (latest && picker.shown() === id) { setReady(r); setPage(modeRef.current === "multi" ? "online" : "home"); } });
    }).catch(fail);
  };
  const pickOnline = pickGame;
  // The region in use of each game is the one played last.
  useEffect(() => { if (game.ready && games.length) rememberRegion(game); }, [game, games.length]);
  /** Another region of the game played (the compact switch): that region's cartridge. */
  const pickRegion = (f: string, region: string) => { const v = switchTo(games, f, region); if (v) pickGame(v.id); };
  /** Opens the dialog that lists the cartridges taken; the file chosen is recognised and filed
   *  under its own version, whatever it was added for. */
  const addCartridge = (what: AddFor = {}) => {
    setMenu(null);
    // One preparation at a time: the home page shows the one running.
    if (prep.busy) { setPage("home"); setNote({ text: t("cartridges.busy") }); return; }
    setAddFor(what);
  };
  /** The file chosen in the dialog: the same preparation as a cartridge dropped on the home
   *  page, which shows its progress; any version is welcome, filed under its own. */
  const chooseCartridge = () => {
    const what = addFor;
    setAddFor(null);
    pickCartridge().then((p) => { if (!p) return; setPage("home"); prep.start(p, { any: true, asked: what ?? {} }); }).catch(fail);
  };
  // Updates: the downloaded kit rebuilds the game (the home page shows the preparation).
  const upd = useUpdates();
  const updateAll = () => upd.runAll(() => { onRefresh(); void upd.refresh(true); });
  // What's new opened before any check (the automatic check may be off): it checks now.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (news && !upd.status && !upd.checking) upd.refresh(false).catch(() => {}); }, [news]);
  const kitSetup = {
    running: upd.running, error: upd.error,
    onDownload: () => { upd.run("kit").then((ok) => { if (ok) { onRefresh(); void upd.refresh(true); } }); },
  };
  // Inazuma Eleven 3 without its kit: is the 3DS kit published? Asked when that page shows; its
  // download is offered, never started on its own (updates.rs, update_kit_3ds).
  const [kit3ds, setKit3ds] = useState<Kit3dsStatus | null>(null);
  const k3Page = ready === "noGameKit" && isComingSoon(game);
  useEffect(() => {
    if (!k3Page) return;
    let alive = true;
    kit3dsStatus().then((s) => { if (alive) setKit3ds(s); }).catch(() => {});
    return () => { alive = false; };
  }, [k3Page]);
  // The last update asked from that page was the 3DS kit's: its error is shown there.
  const [k3Asked, setK3Asked] = useState(false);
  const kit3dsSetup = {
    status: kit3ds,
    running: upd.running?.target === "kit3ds" ? upd.running : null,
    error: k3Asked && !upd.running ? upd.error : null,
    onDownload: () => {
      setK3Asked(true);
      upd.run("kit3ds").then((ok) => { if (ok) { setK3Asked(false); onRefresh(); } });
    },
  };
  const onImportInstall = () => importInstall().then((r) => {
    if (!r) return;
    setNote({ text: t("settings.importInstall.done", { saves: r.saves, mods: r.mods, shots: r.shots }) });
    return reload();
  }).catch(fail);

  const [running, setRunning] = useState(false);
  // The game's music in the launcher, silent while the game runs.
  useMusicPause(running);
  const [playError, setPlayError] = useState<unknown>(null);
  // A new game asked while saves exist: the game gets a new save file (Rust `game::new_save`),
  // which is chosen once the game closes.
  const [confirmNew, setConfirmNew] = useState(false);
  const newGameFile = useRef<string | null>(null);
  // Online play starts the game from its own window: the Play button shows it running too.
  useEffect(() => {
    const on = () => setRunning(inTauri);
    window.addEventListener(GAME_STARTED, on);
    return () => window.removeEventListener(GAME_STARTED, on);
  }, []);
  // A save made by another cartridge (another region, the other half of IE2) is never started
  // silently: it asks first, and « Play anyway » forces it (the Rust side checks it too).
  const [otherSave, setOtherSave] = useState<Save | null>(null);
  const start = (id?: string, force = false) => {
    if (prepping) { setPage("home"); return; }
    if (running) return;
    // A 3DS edition plays its one save: the one another edition made asks first too.
    const chosen = ctr ? (save && !save.empty ? save : undefined) : id ? saves?.find((x) => x.id === id) : undefined;
    if (!force && warnOther && chosen && isOtherVersion(chosen, game.id)) { setDontAsk(false); setOtherSave(chosen); return; }
    setPlayError(null);
    startGame(id, force).then((used) => { if (!id) newGameFile.current = used; setRunning(inTauri); })
      .catch((e) => { if (chosen && errorCode(e) === "saves.otherVersion") { setDontAsk(false); setOtherSave(chosen); } else setPlayError(e ?? "?"); });
  };
  const versionOf = (code: string) => { const v = versionText(t, code); return `${[v.game, v.region].filter(Boolean).join(" — ")} (${code})`; };
  const play = () => start(ctr ? undefined : save?.id);
  const newGame = () => { setConfirmNew(false); setMenu(null); setPage("home"); start(); };
  // Game closed: the button comes back, and the saves are read again (the game just wrote).
  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    let off: (() => void) | undefined;
    // After a new game, the save it created is chosen.
    void listen("game-exited", () => {
      if (!alive) return;
      setRunning(false);
      Promise.all([loadSaves(), currentSave()]).then(([list, cur]) => {
        if (!alive) return;
        setSaves(list);
        const fresh = newGameFile.current;
        newGameFile.current = null;
        setSaveId((id) => (fresh && list.some((s) => s.id === fresh) ? fresh : list.some((s) => s.id === id) ? id : firstSave(list, cur)));
      }).catch(() => {});
    }).then((f) => { if (alive) off = f; else f(); }).catch(() => {});
    return () => { alive = false; off?.(); };
  }, []);

  // The button icons are also the game's setting: its pause menu may have changed them. Read at
  // startup and when the game closes.
  useEffect(() => {
    let alive = true;
    let off: (() => void) | undefined;
    const read = () => { gameSettings().then((g) => { if (alive) takeGameChoice(g["ui.button_icons"]); }).catch(() => {}); };
    read();
    if (!inTauri) return () => { alive = false; };
    void listen("game-exited", () => { if (alive) read(); }).then((f) => { if (alive) off = f; else f(); }).catch(() => {});
    return () => { alive = false; off?.(); };
  }, []);

  // The cartridges' icons read in the background at startup (art.rs): the game menu shows them.
  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    let off: (() => void) | undefined;
    void listen("art-ready", () => { if (alive) void reloadGames(); }).then((f) => { if (alive) off = f; else f(); }).catch(() => {});
    return () => { alive = false; off?.(); };
  }, [reloadGames]);

  // A friend clicked "Join" on this player's Discord presence: no multiplayer yet (discord.rs).
  useEffect(() => {
    if (!inTauri) return;
    let alive = true;
    let off: (() => void) | undefined;
    void listen("discord-join", () => { if (alive) setNote({ text: t("discord.join") }); }).then((f) => { if (alive) off = f; else f(); }).catch(() => {});
    return () => { alive = false; off?.(); };
  }, [t]);

  // Esc (B) closes what is open (Logs before Report, Restore confirm before Backups), Q / E
  // (LB / RB) change tab when no dialog or menu is open (lib/nav.ts); Ctrl K searches.
  const logsOpen = useRef(false);
  logsOpen.current = !!logs;
  const restoringOpen = useRef(false);
  restoringOpen.current = !!restoring;
  // Something drawn over the page (a menu, a dialog, the search): Back closes it first.
  const overlayOpen = useRef(false);
  overlayOpen.current = !!(report || addFor || search || menu || news || confirmDelete || uninstalling || trustAsk || renaming || backups || confirmNew || files || modBin);
  const back = useCallback(() => {
    if (logsOpen.current) { setLogs(null); return; }
    if (restoringOpen.current) { setRestoring(null); return; }
    if (overlayOpen.current) {
      setReport(null); setAddFor(null); setSearch(false); setMenu(null); setNews(false); setConfirmDelete(null); setUninstalling(null); setTrustAsk(null); setRenaming(null); setBackups(null); setConfirmNew(false); setFiles(null); setModBin(false);
      return;
    }
    // Nothing open: Back leaves a text field, then a settings panel for its list of sections,
    // then goes back to the side's home page, like the hint at the bottom promises.
    const at = document.activeElement;
    if (at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement || at instanceof HTMLSelectElement) { at.blur(); return; }
    if (at instanceof HTMLElement && at.closest(".page.settings .opts")) {
      document.querySelector<HTMLElement>(".page.settings .side-menu .sk.on")?.focus();
      return;
    }
    const home: PageId = modeRef.current === "multi" ? "online" : "home";
    setPage(home);
  }, []);
  const tab = useCallback((step: 1 | -1) => {
    setMenu(null);
    const list = pagesOf(modeRef.current);
    setPage((p) => list[(list.findIndex(([id]) => id === p) + step + list.length) % list.length][0]);
  }, []);
  const toggleMode = useCallback(() => { if (online) setMode(modeRef.current === "solo" ? "multi" : "solo"); }, [online, setMode]);
  useNavigation(back, tab, toggleMode);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (navigationPaused()) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        if (blockingDialogOpen()) return;
        e.preventDefault();
        setMenu(null);
        setSearch((v) => !v);
        return;
      }
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement) return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.code === "KeyQ" || e.code === "KeyE") { const step = e.code === "KeyE" ? 1 : -1; if (!pageSide(step) && !modalOpen()) tab(step); }
      // M switches between Solo and Multiplayer.
      if (e.code === "KeyM" && !modalOpen()) toggleMode();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [back, tab, toggleMode]);

  /** The Solo side's own actions (saves, mods, screenshots): never shown on the Multiplayer side. */
  const soloSearch = (): SearchItem[] => {
    const g = (k: string) => t(`search.groups.${k}`);
    return [
      ...(!ctr && saves?.length ? [{ id: "action:newGame", group: g("actions"), label: t("home.newFile"), icon: "ball", run: () => setConfirmNew(true) } as SearchItem] : []),
      { id: "action:importSave", group: g("actions"), label: t("search.importSave"), icon: "import", run: saveActions.onImport },
      { id: "action:installMod", group: g("actions"), label: t("search.installMod"), icon: "mods", run: () => { setPage("mods"); onInstallMod(); } },
      { id: "action:shots", group: g("actions"), label: t("search.openShots"), icon: "image", run: () => void openFolder("shots") },
      { id: "action:data", group: g("actions"), label: t("search.openData"), icon: "folder", run: () => void openFolder("data") },
    ];
  };
  // What the search can reach: actions, pages, settings, saves, mods, languages.
  const searchItems = useMemo((): SearchItem[] => {
    const g = (k: string) => t(`search.groups.${k}`);
    const goSettings = (section: string) => { setPage("settings"); setSettingsAt((a) => ({ section, n: (a?.n ?? 0) + 1 })); };
    const solo = mode === "solo";
    return [
      solo ? { id: "action:play", group: g("actions"), label: t("search.play"), icon: "ball", run: () => { setPage("home"); play(); } } as SearchItem
        : { id: "action:playOnline", group: g("actions"), label: t("multi.play.search"), icon: "bolt", run: () => setPage("online") } as SearchItem,
      ...(online ? [{ id: "action:mode", group: g("actions"), label: t(solo ? "multi.switch.toMulti" : "multi.switch.toSolo"), icon: "globe", run: () => setMode(solo ? "multi" : "solo") } as SearchItem] : []),
      ...(solo ? soloSearch() : []),
      { id: "action:updates", group: g("actions"), label: t("search.updates"), icon: "refresh", run: () => setNews(true) },
      ...pagesOf(mode).map(([id, icon]): SearchItem => ({ id: `page:${id}`, group: g("pages"), label: t(pageLabel(id, mode)), icon, run: () => setPage(id),
        // The editor is found by what it changes too ("players", "growth"…), for IE3 as for the DS games.
        keywords: id === "editor" ? (ctr ? ["players", "name", "short", "position", "element", "curve", "techniques", "items", "curves"] : ["players", "techniques", "teams", "matches", "items", "shops"]).map((k) => t(`editor.${k}`)).join(" ") : undefined })),
      ...searchableSettings.filter(([section]) => (solo ? !multiOnlySettings.includes(section) : !soloOnlySettings.includes(section) && !multiHiddenSettings.includes(section))).map(([section, k, icon]): SearchItem => ({ id: `setting:${k}`, group: g("settings"), label: t(`settings.${k}.name`),
        hint: [t(`settings.sections.${section}`), t(`settings.${k}.desc`, { defaultValue: "" })].filter(Boolean).join(" · "), icon, run: () => goSettings(section) })),
      ...(solo ? (saves ?? []).filter((sv) => !sv.empty).map((sv): SearchItem => ({ id: `save:${sv.id}`, group: g("saves"), label: saveName(t, sv), hint: sv.id, icon: "save",
        run: () => { setSaveId(sv.id); setPage("saves"); } })) : []),
      ...(solo ? mods.map((m): SearchItem => ({ id: `mod:${m.id}`, group: g("mods"), label: m.example ? t(m.name) : m.name,
        hint: m.example ? t(m.description) : m.description, icon: "mods", run: () => setPage("mods") })) : []),
      ...langs.map((l): SearchItem => ({ id: `lang:${l.code}`, group: g("languages"), label: l.name, icon: "globe", run: () => setLanguage(l.code) })),
      // Each game's owned cartridges across all regions (plus unowned ones of its region in use),
      // searchable by BOTH original cartridge title and UI-translated edition name, region, or code.
      ...families(games).flatMap((f): SearchItem[] => {
        const region = regionInUse(games, f);
        const shown = games.filter((v) => family(v) === f && v.supported !== false && (v.ready || regionKey(v) === region));
        return shown.map((v): SearchItem => ({
          id: `game:${v.id}`,
          group: g("games"),
          label: versionLabel(v),
          hint: [
            cartridgeSubtitle(t, v),
            cartridgeTitle(v, "full", t),
            t(`regions.${v.region}`, { defaultValue: v.region }),
            v.id,
            isPreview(v) ? t("games.preview") : "",
            t(v.ready ? "games.ready" : "games.toAdd"),
          ].filter(Boolean).join(" · "),
          keywords: cartridgeSearchText(t, v, cartridgeLanguages(v.languages)),
          icon: "cart",
          run: () => (v.ready ? pickGame(v.id) : addCartridge({ family: f, side: sideOf(v), from: v.id })),
        }));
      }),
      // One way to add a cartridge, the dialog of the game menu (any game, any region).
      { id: "action:addCartridge", group: g("games"), label: t("cartridges.title"), icon: "import", run: () => addCartridge({}) },
    ];
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [t, saves, mods, langs, ready, running, games, mode, online]);

  const solo = mode === "solo";
  const home = solo && page === "home";
  return (
    <div className={`app${solo ? "" : " mode-multi"}${modeAnim ? ` mode-anim to-${modeAnim}` : ""}`}>
      <Backdrop className={`backdrop${home ? "" : " banner"}`} neutral={noGame} />
      <div className={`speed${home ? "" : " banner"}`} />
      <TitleBar game={game} noGame={noGame} langName={langs.find((l) => l.code === i18n.language)?.name ?? i18n.language} menu={menu}
        hasUpdate={!!upd.available} music={music} onMenu={toggleMenu} onUpdate={() => setNews(true)} onMusic={() => toggleMenu("music")} onSearch={() => { setMenu(null); setSearch(true); }}
        mode={mode} onMode={online ? setMode : undefined} />
      <Nav page={page} mode={mode} onPage={(p) => { setPage(p); setMenu(null); }} />

      <main className="main" aria-label={t(pageLabel(page, mode))}>
      {prepping && <Preparation visible={home} state={ready!} game={game} asks={games.some((g) => g.ready && g.id !== game.id)} cartridges={games} prep={prep} returning={!!saves?.length} onImportInstall={onImportInstall} kit={kitSetup} kit3ds={kit3dsSetup} />}
      {!solo && <Multiplayer page={page as MultiPageId} game={game} games={games} status={account} onPage={setPage}
        onPick={pickOnline} onAdd={addCartridge} onRefresh={refreshAccount} />}
      {!solo ? null : ctr ? (<>
        {home && !prepping && <Home3ds game={game} regions={ownedRegions(games, family(game))} onRegion={(r) => pickRegion(family(game), r)} save={save} running={running} error={playError} onPlay={play} onImport={saveActions.onImport} onBackups={saveActions.onBackups} />}
        {page === "saves" && <Saves3ds game={game} save={save} running={running} onPlay={play} onImport={saveActions.onImport} onBackups={saveActions.onBackups}
          onExport={saveActions.onExport} states={states?.length ?? 0} onStates={() => setFiles("states")}
          onDelete={saveActions.onDelete} deleted={deletedSaves?.length ?? 0} onDeleted={() => setFiles("deleted")} />}
        {page === "achievements" && <Achievements game={game} list={achievementsFor(save, game.game)} menuOpen={false} />}
      </>) : save ? (<>
        {home && !prepping && <Home game={game} regions={ownedRegions(games, family(game))} onRegion={(r) => pickRegion(family(game), r)} save={save} count={saves!.length} running={running} error={playError} menuOpen={menu === "save"} onChange={() => toggleMenu("save")} onPlay={play} onNew={() => setConfirmNew(true)} onImport={saveActions.onImport} />}
        {page === "saves" && <Saves game={game} saves={saves!} current={save.id} running={running} onPick={setSaveId} onPlay={play} onNew={() => setConfirmNew(true)} actions={saveActions}
          deleted={deletedSaves?.length ?? 0} states={states?.length ?? 0} onFiles={setFiles} />}
        {page === "achievements" && <Achievements game={game} list={achievementsFor(save, game.game)} save={save} menuOpen={menu === "save"} onSave={() => toggleMenu("save")} />}
      </>) : saves && !(home && prepping) && ["home", "saves", "achievements"].includes(page) &&
        <NoSave running={running} error={playError} deleted={deletedSaves?.length ?? 0} onNew={play} onImport={saveActions.onImport} onDeleted={() => setFiles("deleted")} />}
      {page === "gallery" && <Gallery shots={shots} onNote={setNote} onChanged={() => loadShots().then(setShots).catch(fail)} />}
      {page === "mods" && <Mods mods={mods} onToggle={toggleMod} onInstall={onInstallMod} onUninstall={setUninstalling} onMove={onMoveMod}
        deleted={deletedMods?.length ?? 0} onDeleted={() => setModBin(true)}
        randomizer={solo && randomizerFor(game)} ie3={isIe3(game)} onError={fail}
        onRandomized={(r) => { void reloadMods().catch(() => {}); setNote({ text: t("randomizer.done", { name: r.name }) }); }} />}
      {page === "editor" && (ctr ? <Editor3ds game={game} onNote={setNote} /> : <Editor game={game} chosenSave={save} running={running} onNote={setNote} />)}
      {page === "settings" && <Settings key={`${mode}-${settingsAt?.n ?? 0}`} multi={!solo} game={game} open={settingsAt?.section} onNote={setNote} onNews={() => setNews(true)}
        onRebuild={() => rebuildGame().then(() => { setPage("home"); onRefresh(); })} onTool={openTool} />}
      </main>

      <Footer hints={page === "home" && prepping ? hintsPrep
        : ctr && page === "saves" ? hints3dsSaves
        : page === "saves" && saves?.length === 0 ? hints3dsSaves
          : (page === "gallery" && shots.length === 0) || (page === "mods" && mods.length === 0) ? hintsEmpty
            : hints[page]} update={upd.available ?? undefined} onNews={() => setNews(true)} onReport={() => setReport({})} />

      {(menu || news) && <div className="veil" onClick={() => { setMenu(null); setNews(false); }} />}
      {search && <><div className="veil" onClick={() => setSearch(false)} /><Search items={searchItems} onClose={() => setSearch(false)} /></>}
      {menu === "save" && saves && save && <SaveMenu saves={saves} current={save.id} game={game.id} at={page === "achievements" ? { right: 44, top: 176 } : undefined} onPick={(id) => { setSaveId(id); setMenu(null); }} onManage={() => { setPage("saves"); setMenu(null); }} onImport={saveActions.onImport} />}
      {menu === "lang" && <LangMenu langs={langs} current={i18n.language} onPick={(c) => { setLanguage(c); setMenu(null); }} />}
      {menu === "music" && <MusicMenu />}
      {menu === "game" && <GameMenu games={games} current={noGame ? "" : game.id} onPick={pickGame} onAdd={addCartridge} />}
      {addFor && <>
        <div className="veil" onClick={() => setAddFor(null)} />
        <AddCartridge games={games} asked={addFor} onChoose={chooseCartridge} onClose={() => setAddFor(null)} />
      </>}
      {confirmDelete && <>
        <div className="veil" onClick={() => setConfirmDelete(null)} />
        <Confirm danger title={t("saves.deleteTitle")} ok={t("saves.delete")} onOk={() => doDelete(confirmDelete)} onCancel={() => setConfirmDelete(null)}
          text={ctr ? t("saves.deleteText3ds", { name: saveName(t, confirmDelete), folder: setAside3ds })
            : t("saves.deleteText", { name: saveName(t, confirmDelete) })} />
      </>}
      {otherSave && <>
        <div className="veil" onClick={() => setOtherSave(null)} />
        <Confirm safe title={t("saves.otherVersionTitle")} ok={t("saves.playAnyway")}
          onOk={() => { const id = otherSave.id; setOtherSave(null); if (dontAsk) stopAsking(); start(ctr ? undefined : id, true); }} onCancel={() => setOtherSave(null)}
          text={t(ctr ? "saves.otherVersionText3ds" : "saves.otherVersionText", { save: versionOf(otherSave.code ?? ""), game: versionOf(game.id) })}>
          <DontAsk on={dontAsk} onChange={setDontAsk} />
        </Confirm>
      </>}
      {otherImport && <>
        <div className="veil" onClick={() => setOtherImport(null)} />
        <Confirm safe title={t("saves.otherImportTitle")} ok={t("saves.importAnyway")}
          onOk={() => { const { path } = otherImport; setOtherImport(null); if (dontAsk) stopAsking(); importFrom(path, true); }} onCancel={() => setOtherImport(null)}
          text={t("saves.otherImportText", { save: versionOf(otherImport.code), game: versionOf(game.id) })}>
          <DontAsk on={dontAsk} onChange={setDontAsk} />
        </Confirm>
      </>}
      {confirmNew && <>
        <div className="veil" onClick={() => setConfirmNew(false)} />
        <Confirm title={t("home.newFileTitle")} ok={t("home.newFileOk")} onOk={newGame} onCancel={() => setConfirmNew(false)}
          text={t("home.newFileText", { count: saves?.length ?? 0 })} />
      </>}
      {files === "deleted" && <>
        <div className="veil" onClick={() => setFiles(null)} />
        <DeletedSaves list={deletedSaves} onRestore={doRestore} onClose={() => setFiles(null)} folder3ds={ctr ? setAside3ds : undefined} />
      </>}
      {files === "states" && <>
        <div className="veil" onClick={() => setFiles(null)} />
        <QuickSaves list={states} ctr={ctr} onDelete={doDeleteStates} onClose={() => setFiles(null)} />
      </>}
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
      {renaming && <>
        <div className="veil" onClick={() => setRenaming(null)} />
        <Prompt title={t("saves.renameTitle")} text={t("saves.renameText")} value={renaming.name ?? ""}
          placeholder={saveName(t, { ...renaming, name: undefined, copy: undefined })} onCancel={() => setRenaming(null)}
          onOk={(v) => { const id = renaming.id; setRenaming(null); renameSave(id, v).then(() => reload(id)).then(() => setNote({ text: t("saves.renamed") })).catch(fail); }} />
      </>}
      {backups && !restoring && <>
        <div className="veil" onClick={() => setBackups(null)} />
        <Backups title={t("backups.titleOf", { name: saveName(t, backups.save) })} list={backups.list} onRestore={setRestoring} onClose={() => setBackups(null)} />
      </>}
      {restoring && <>
        <div className="veil" onClick={() => setRestoring(null)} />
        <Confirm title={t("backups.restoreTitle")} ok={t("backups.restore")} onCancel={() => setRestoring(null)}
          text={t("backups.restoreText", { name: backups ? saveName(t, backups.save) : "" })}
          onOk={() => { const b = restoring; setRestoring(null); setBackups(null);
            restoreBackup(b.id).then((id) => reload(id)).then(() => setNote({ text: t("backups.restored") })).catch(fail); }} />
      </>}
      {report && <>
        {!logs && <div className="veil" onClick={() => setReport(null)} />}
        <BugReport hidden={!!logs} game={game} games={games} log={report.log} draft={report.draft} onNote={setNote} onClose={() => setReport(null)} onLogs={(start) => setLogs({ start })} />
      </>}
      {logs && <>
        <div className="veil" onClick={() => setLogs(null)} />
        <Logs games={games} start={logs.start} onNote={setNote} onClose={() => setLogs(null)}
          onAttach={(l) => { setLogs(null); setReport((r) => ({ ...r, log: l })); setNote({ text: t("logs.attached") }); }} />
      </>}
      {note && <Toast note={note} onDone={() => setNote(null)} />}
      {news && <News status={upd.status} checking={upd.checking} running={upd.running} error={upd.error}
        onUpdate={updateAll} onCheck={() => upd.refresh(true)} onClose={() => { setNews(false); upd.setError(null); }} />}
    </div>
  );
}
