import { createContext, useCallback, useContext, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "../lib/backend";
import { useTranslation } from "react-i18next";
import { Bar, Sk, Tag, Toggle, ToggleLabel } from "../components/ui";
import type { FilledName } from "../icons/Icon";
import { getPadChoice, padChoices, setPadChoice, takeGameChoice } from "../lib/pad";
import { Binder } from "../components/Binder";
import { languageName, size } from "../lib/format";
import type { Note } from "../components/Dialogs";
import { errorText } from "../lib/errors";
import { languages, setLanguage } from "../i18n";
import { newer, openLink, type UpdateStatus, backupSettings, folders, importInstall, openFolder, setBackupSettings, type BackupSettings, type BackupUsage, type Folders, gameSettings, setGameSettings, type GameSettings, loadMods, setTranslation, currentGame, gameName } from "../data/source";
import type { Game, Mod } from "../data/types";
import { Confirm } from "../components/Dialogs";
import { Credits } from "../components/Credits";
import { AndroidSection } from "../components/AndroidExport";
import { AccountSettingsSection } from "../components/AccountCloud";
import { CHAT_CHANNEL_CHOICES, CLOUD_CHANGED, FRIEND_REQUEST_CHOICES, accountStatus, onlinePreferences, onlineSetPreferences, type AccountStatus, type OnlinePreferences, type OnlinePreferencesPatch } from "../lib/cloud";
import { autoWide, displayScreenControls, effectiveRendererApi, hasGpuShaders, rendererApis, scales, scales3ds, wides, wides3ds } from "../lib/scale";
import { is3ds } from "../lib/cartridges";
import { usePageKeys } from "../lib/nav";
import { getUpdateStatus, getUpdateStatusForSettings, peekUpdateStatus } from "../lib/updates";
import { launcherSettings, setLauncherSettings, type LauncherSettings, type OnPlay } from "../data/source";
import { uiScales } from "../lib/accessibility";
import "../styles/comfort.css";

/** Resolves keyboard ArrowUp/ArrowDown/Home/End navigation across Settings sidebar sections. */
export function nextSettingsSection(ids: readonly string[], current: string, key: string): string | null {
  if (!ids.length) return null;
  if (key === "Home") return ids[0];
  if (key === "End") return ids[ids.length - 1];
  const idx = ids.indexOf(current);
  const base = idx >= 0 ? idx : 0;
  if (key === "ArrowDown") return ids[(base + 1) % ids.length];
  if (key === "ArrowUp") return ids[(base - 1 + ids.length) % ids.length];
  return null;
}

// The game's sound, fast-forward, rewind and notifications are set in its pause menu, where they
// apply right away. The display and the controls are in both: this page and the pause menu read
// and write the same [video], [keyboard] and [gamepad] of the game's settings file, with the same
// names and the same one-sentence explanations.
// The Android page stays hidden while the Android app is private (the owner's choice, 2026-12-11):
// set to true to show it again.
const ANDROID_PAGE = false;

const sections: [string, FilledName][] = ([
  ["online", "jersey"], ["display", "monitor"], ["controls", "pad"], ["play", "ball"], ["saves", "save"], ["language", "globe"], ["launcher", "sliders"], ["accessibility", "eye"], ["updates", "refresh"], ["folders", "folder"], ["android", "phone"], ["advanced", "bolt"], ["about", "info"], ["credits", "medal"],
] as [string, FilledName][]).filter(([id]) => ANDROID_PAGE || id !== "android");

/** A setting: its name, one plain sentence (`desc` replaces settings.<k>.desc), its control. */
/** A setting: its name and help sentence, then its control beside them, or under them when `wide`
 *  (a row of many choices, as the 3D resolution's sizes). */
/** The game whose settings are shown (« Inazuma Eleven 2 »), for the tags of the game's own settings. */
const GameScope = createContext("");

/** Where a game setting goes (owner's rule of 2026-12-21, game_settings.rs `for_all_games`):
 *  « All games » for the player's preferences, the game's name for what depends on the PC or the
 *  game (every version of that game). */
function ScopeTag({ scope }: { scope: "all" | "game" }) {
  const { t } = useTranslation();
  const game = useContext(GameScope);
  // Only the exceptions are marked: a small dot on what a game keeps for itself; the rest is shared.
  // The Display page groups settings under « All games » and the game's own heading instead.
  void scope; void game; void t;
  return null;
}

function Opt({ k, desc, dim, wide, scope, children }: { k: string; desc?: string; dim?: boolean; wide?: boolean; scope?: "all" | "game"; children: ReactNode }) {
  const { t } = useTranslation();
  const name = t(`settings.${k}.name`);
  return (
    <div className={`opt${dim ? " dim" : ""}${wide ? " wide" : ""}`} role="group" aria-label={name}>
      <div className="tx"><b>{name}{scope && <ScopeTag scope={scope} />}</b><small>{desc ?? t(`settings.${k}.desc`)}</small></div>
      <ToggleLabel.Provider value={name}>{children}</ToggleLabel.Provider>
    </div>
  );
}
function Seg({ items, value, onChange, disabled }: { items: ReactNode[]; value: number; onChange: (i: number) => void; disabled?: boolean }) {
  return <div className="seg">{items.map((label, i) => <Sk key={i} size="sm" on={i === value} disabled={disabled} onClick={() => onChange(i)}>{label}</Sk>)}</div>;
}
/** A choice among values of the game's settings, shown with these labels. */
function Pick({ values, labels, value, onChange, disabled }: { values: string[]; labels: ReactNode[]; value: string | undefined; onChange: (v: string) => void; disabled?: boolean }) {
  return <Seg items={labels} value={disabled ? -1 : values.indexOf(value ?? "")} disabled={disabled} onChange={(i) => onChange(values[i])} />;
}

const userAgent = typeof navigator !== "undefined" ? (navigator.userAgent ?? "") : "";
/** The controller's stylus cursor (the pause menu's Controls page, "Touch screen"): the stick
 *  that moves it over the bottom screen, its speed and its acceleration. */
function StylusSection({ g, save }: { g: GameSettings; save: (c: GameSettings) => void }) {
  const { t } = useTranslation();
  const sticks = ["right", "left", "off"];
  const off = g["gamepad.cursor_stick"] === "off";
  return (
    <>
      <div className="vt binder-vt">{t("settings.stylus.title")}</div>
      <Opt k="stylus.stick" scope="all"><Pick values={sticks} labels={sticks.map((s) => t(`settings.stylus.stick.choices.${s}`))} value={g["gamepad.cursor_stick"]} onChange={(v) => save({ "gamepad.cursor_stick": v })} /></Opt>
      <Opt k="stylus.speed" scope="all" dim={off}><Pick values={["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]} labels={["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]} disabled={off}
        value={g["gamepad.cursor_speed"]} onChange={(v) => save({ "gamepad.cursor_speed": v })} /></Opt>
      <Opt k="stylus.acceleration" scope="all" dim={off}><Toggle on={g["gamepad.cursor_acceleration"] === "true" && !off} onChange={off ? undefined : (v) => save({ "gamepad.cursor_acceleration": String(v) })} /></Opt>
    </>
  );
}

const layouts = ["hybrid", "stacked", "side-by-side", "single"];
export { autoWide };

/** Settings > Display: the pause menu's Display page, in the same order and words; read by the
 *  game when it starts (the pause menu changes them during the game, at once). */
function DisplaySection({ g, save, ctr = false, family }: { g: GameSettings; save: (c: GameSettings) => void; ctr?: boolean; family: string }) {
  const { t } = useTranslation();
  const set = (id: string) => (v: string) => save({ [id]: v });
  const on = (id: string) => g[id] === "true";
  const toggle = (id: string, disabled?: boolean) => <Toggle on={on(id) && !disabled} onChange={disabled ? undefined : (v) => save({ [id]: String(v) })} />;
  // Second window and widescreen override the layout, on DS and 3DS. Auto follows the display shape.
  const picked = autoWide(window.screen.width, window.screen.height);
  const activeWides = ctr ? wides3ds : wides;
  const widescreen = g["video.widescreen"] ?? "auto";
  const wide = (widescreen === "auto" ? picked : widescreen) !== "off";
  const secondWin = on("video.second_window");
  const { showLayout, showPip, effectiveLayout } = displayScreenControls(ctr, wide, secondWin);
  const layout = effectiveLayout(g["video.layout"]);
  const ds3d = !ctr && g["video.resolution_3d"] !== "auto" && +(g["video.resolution_3d"] ?? 2) <= 1;
  const cap30 = g["video.fps_cap"] === "30";
  const interpOff = ds3d || cap30;
  const apis = rendererApis(userAgent, ctr);
  const apiValue = effectiveRendererApi(g["video.api"], ctr);
  // Anti-aliasing and FSR 1 are passes of Direct3D 12, Vulkan and Metal (Auto picks one of them).
  const gpu = hasGpuShaders(g["video.api"]);
  const fsr = gpu && g["video.upscaler"] === "fsr1";
  const needs = t("settings.antialiasing.needs");
  const activeScales = ctr ? scales3ds : scales;
  const resValue = ctr && g["video.resolution_3d"] !== "auto" && +(g["video.resolution_3d"] ?? 2) > 4 ? "2" : g["video.resolution_3d"];
  return (
    <>
      <div className="vt binder-vt">{t("settings.scopeAll")}</div>
      <Opt k="mode"><Pick values={["false", "true"]} labels={[t("settings.mode.window"), t("settings.mode.fullscreen")]} value={g["video.fullscreen"]} onChange={set("video.fullscreen")} /></Opt>
      <Opt k="widescreen"><Pick values={activeWides} labels={activeWides.map((w) => (w === "off" ? t("settings.off") : w === "auto" ? <>{t("settings.widescreen.auto")}<em className="times">{picked === "off" ? t("settings.off") : picked}</em></> : w))} value={widescreen} onChange={set("video.widescreen")} /></Opt>
      {(layout === "stacked" || layout === "side-by-side") && <>
        <Opt k="windowScale" desc={ctr ? t("settings.windowScale.desc3ds") : undefined}><Pick values={["1", "2", "3", "4"]} labels={["×1", "×2", "×3", "×4"]} value={g["video.window_scale"]} onChange={set("video.window_scale")} /></Opt>
        <Opt k="integerScale">{toggle("video.integer_scale")}</Opt>
      </>}
      <Opt k="filter" dim={fsr} desc={fsr ? t("settings.filter.fsr") : undefined}><Pick values={["nearest", "linear", "sharp", "lcd"]} disabled={fsr}
        labels={["nearest", "linear", "sharp", "lcd"].map((f) => t(`settings.filter.choices.${f}`))} value={g["video.filter"]} onChange={set("video.filter")} /></Opt>
      <Opt k="vsync"><Pick values={["auto", "on", "off"]} labels={[t("settings.vsync.auto"), t("settings.vsync.on"), t("settings.vsync.off")]} value={g["video.vsync"]} onChange={set("video.vsync")} /></Opt>
      <div className="vt binder-vt">{t("settings.scopeGame", { game: family })}</div>
      <Opt k="resolution3d" wide><Pick values={activeScales.map((s) => s.value)} value={resValue} onChange={set("video.resolution_3d")}
        labels={activeScales.map((s) => <>{s.key ? t(s.name) : s.name}{s.n && <em className="times">×{s.n}</em>}</>)} /></Opt>
      <Opt k="secondWindow">{toggle("video.second_window")}</Opt>
      {showLayout && <Opt k="layout" desc={ctr ? t("settings.layout.desc3ds") : undefined}><Pick values={layouts}
        labels={layouts.map((l) => (ctr && l === "stacked" ? t("settings.layout.stacked3ds") : t(`settings.layout.choices.${l}`)))} value={layout} onChange={set("video.layout")} /></Opt>}
      <Opt k="swap">{toggle("video.swap_screens")}</Opt>
      {showPip(g["video.layout"]) && <Opt k="pip">{toggle("video.pip")}</Opt>}
      {layout === "hybrid" && <Opt k={ctr ? "wideSide3ds" : "wideSide"}><Pick values={["left", "right"]} labels={[t("settings.wideSide.left"), t("settings.wideSide.right")]} value={g["video.wide_side"]} onChange={set("video.wide_side")} /></Opt>}
      <Opt k="fpsCap"><Pick values={["60", "30"]} labels={[t("settings.fpsCap.fps60"), t("settings.fpsCap.fps30")]} value={g["video.fps_cap"] ?? "60"} onChange={set("video.fps_cap")} /></Opt>
      <Opt k="interpolate" dim={interpOff} desc={cap30 ? t("settings.interpolate.cap30") : ctr ? t("settings.interpolate.desc3ds") : undefined}>{toggle("video.interpolate_3d", interpOff)}</Opt>
      <Opt k="textures" dim={!ctr && ds3d} desc={ctr ? t("settings.textures.desc3ds") : undefined}>{toggle("video.smooth_textures", !ctr && ds3d)}</Opt>
      <Opt k="renderer" desc={ctr ? t("settings.renderer.desc3ds") : undefined}><Pick values={apis} labels={apis.map((a) => t(`settings.renderer.choices.${a}`))} value={apiValue} onChange={set("video.api")} /></Opt>
      <Opt k="antialiasing" dim={!gpu} desc={gpu ? undefined : needs}><Pick values={["off", "fxaa", "smaa"]} labels={[t("settings.off"), "FXAA", "SMAA"]} disabled={!gpu}
          value={g["video.post_aa"]} onChange={set("video.post_aa")} /></Opt>
      <Opt k="upscaler" dim={!gpu} desc={gpu ? undefined : needs}><Pick values={["off", "fsr1"]} labels={[t("settings.off"), "FSR 1"]} disabled={!gpu}
          value={g["video.upscaler"]} onChange={set("video.upscaler")} /></Opt>
      <p className="opt-note">{t("settings.display.note")}</p>
    </>
  );
}

/** The possible spaces for safety copies, in MB; 0 = unlimited (decision 0005). */
const spaces = [50, 100, 250, 500, 1024, 0];

function BackupsSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t, i18n } = useTranslation();
  const [conf, setConf] = useState<BackupSettings | null>(null);
  const [usage, setUsage] = useState<BackupUsage | null>(null);
  useEffect(() => {
    let alive = true;
    backupSettings().then(([c, u]) => { if (alive) { setConf(c); setUsage(u); } }).catch((e) => { if (alive) onNote({ text: errorText(e, t), error: true }); });
    return () => { alive = false; };
  }, [onNote, t]);
  if (!conf || !usage) return null;
  const change = (c: BackupSettings) => { setConf(c); setBackupSettings(c).then(setUsage).catch((e) => onNote({ text: errorText(e, t), error: true })); };
  const label = (mb: number) => (mb === 0 ? t("settings.space.unlimited") : size(t, mb * 1024 * 1024, i18n.language));
  const max = usage.maxMb * 1024 * 1024;
  return (
    <>
      <Opt k="backups"><Toggle on={conf.enabled} onChange={(v) => change({ ...conf, enabled: v })} /></Opt>
      <Opt k="space"><Seg items={spaces.map(label)} value={Math.max(0, spaces.indexOf(conf.maxMb))} onChange={(i) => change({ ...conf, maxMb: spaces[i] })} /></Opt>
      <div className="opt usage">
        <div className="tx"><b>{t("settings.used.name")}</b><small>{t("settings.used.backups", { count: usage.copies })}</small></div>
        <div className="usage-bar">
          <Bar value={max ? Math.min(1, usage.bytes / max) : 0} />
          <em>{max ? t("settings.used.ofMax", { used: size(t, usage.bytes, i18n.language), max: label(usage.maxMb) }) : t("settings.used.total", { used: size(t, usage.bytes, i18n.language) })}</em>
        </div>
      </div>
      <Opt k="states"><Toggle on={conf.states} onChange={(v) => change({ ...conf, states: v })} /></Opt>
      <Opt k="backupsFolder"><Sk size="sm" icon="folder" onClick={() => openFolder("backups").catch((e) => onNote({ text: errorText(e, t), error: true }))}>{t("app.open")}</Sk></Opt>
    </>
  );
}

const onPlayChoices: OnPlay[] = ["stay", "minimize", "close"];

/** The launcher's own behaviour: when the game starts, the update check, preparing the game again. */
function LauncherSection({ onNote, onRebuild }: { onNote: (n: Note) => void; onRebuild: () => Promise<void> }) {
  const { t } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const [asking, setAsking] = useState(false);
  usePageKeys({ back: () => { if (!asking) return false; setAsking(false); return true; } });
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  const change = (c: LauncherSettings) => { setConf(c); setLauncherSettings(c).catch(fail); };
  return (
    <>
      <Opt k="onPlay"><Seg items={onPlayChoices.map((c) => t(`settings.onPlay.choices.${c}`))} value={onPlayChoices.indexOf(conf.onPlay)}
        onChange={(i) => change({ ...conf, onPlay: onPlayChoices[i] })} /></Opt>
      <Opt k="checkUpdates"><Toggle on={conf.checkUpdates} onChange={(v) => change({ ...conf, checkUpdates: v })} /></Opt>
      <Opt k="rebuild"><Sk size="sm" icon="refresh" onClick={() => setAsking(true)}>{t("settings.rebuild.button")}</Sk></Opt>
      {asking && <>
        <div className="veil" onClick={() => setAsking(false)} />
        <Confirm title={t("settings.rebuild.title")} text={t("settings.rebuild.text")} ok={t("settings.rebuild.ok")} onCancel={() => setAsking(false)}
          onOk={() => { setAsking(false); onRebuild().catch(fail); }} />
      </>}
    </>
  );
}

/** Accessibility (roadmap 2.3.e): the interface's size, less motion, high contrast. Applied at
 *  once to the whole launcher (lib/accessibility.ts); the game has its own in its pause menu. */
function AccessibilitySection({ onNote, g, save, multi }: { onNote: (n: Note) => void; g: GameSettings | null; save: (c: GameSettings) => void; multi: boolean }) {
  const { t } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  const change = (c: LauncherSettings) => { setConf(c); setLauncherSettings(c).catch(fail); };
  const scale = conf.uiScale ?? 100;
  return (
    <>
      {g?.["has.accessibility"] === "true" && <div className="vt binder-vt">{t("settings.sections.launcher")}</div>}
      <Opt k="uiScale"><Seg items={uiScales.map((s) => `${s} %`)} value={uiScales.indexOf(scale)}
        onChange={(i) => change({ ...conf, uiScale: uiScales[i] })} /></Opt>
      <Opt k="reduceMotion"><Toggle on={!!conf.reduceMotion} onChange={(v) => change({ ...conf, reduceMotion: v })} /></Opt>
      <Opt k="highContrast"><Toggle on={!!conf.highContrast} onChange={(v) => change({ ...conf, highContrast: v })} /></Opt>
      {g && <GameAccessibility g={g} save={save} multi={multi} />}
      <p className="opt-note">{t(g?.["has.accessibility"] === "true" ? "settings.gameA11y.note" : "settings.accessibilityNote")}</p>
    </>
  );
}

/** The game's accessibility (the pause menu's General page, [accessibility] of every game's
 *  settings file: a player's preference, common to every game). Shown on both sides; « Press
 *  instead of hold » only in Solo, as in the pause menu (fast forward and Auto-A are off online).
 *  Only for a game whose engine has them (`has.accessibility`). */
export function GameAccessibility({ g, save, multi = false }: { g: GameSettings; save: (c: GameSettings) => void; multi?: boolean }) {
  const { t } = useTranslation();
  if (g["has.accessibility"] !== "true") return null;
  const set = (id: string) => (v: string) => save({ [id]: v });
  const toggle = (id: string) => <Toggle on={g[id] === "true"} onChange={(v) => save({ [id]: String(v) })} />;
  const filters = ["off", "protanopia", "deuteranopia", "tritanopia"];
  const strengths = ["25", "50", "75", "100"];
  const sizes = ["75", "100", "125", "150", "175", "200"];
  return (
    <>
      <div className="vt binder-vt">{t("settings.gameA11y.title")}</div>
      <Opt k="gameA11y.colorFilter"><Pick values={filters} labels={filters.map((f) => (f === "off" ? t("settings.off") : t(`settings.gameA11y.colorFilter.choices.${f}`)))}
        value={g["accessibility.color_filter"]} onChange={set("accessibility.color_filter")} /></Opt>
      {g["accessibility.color_filter"] !== "off" && <Opt k="gameA11y.colorStrength"><Pick values={strengths} labels={strengths.map((v) => `${v} %`)}
        value={g["accessibility.color_strength"]} onChange={set("accessibility.color_strength")} /></Opt>}
      <Opt k="gameA11y.menuSize"><Pick values={sizes} labels={sizes.map((v) => `${v} %`)} value={g["accessibility.ui_scale"]} onChange={set("accessibility.ui_scale")} /></Opt>
      <Opt k="gameA11y.highContrast">{toggle("accessibility.high_contrast")}</Opt>
      <Opt k="gameA11y.reduceFlashes">{toggle("accessibility.reduce_flashes")}</Opt>
      {!multi && <Opt k="gameA11y.holdToggles">{toggle("accessibility.hold_toggles")}</Opt>}
    </>
  );
}

/** Whether the game has any of the In game page's features (the 3DS engine gets them one by one). */
export function hasPlayFeatures(g: GameSettings | null): boolean {
  return !!g && ["photo", "speedrun", "match_stats", "match_difficulty"].some((f) => g[`has.${f}`] === "true");
}

/** Settings › In game (Solo only): the pause menu's Photo page (photo mode and goal replays), its
 *  Speedrun page and the match statistics, and the match difficulty of its General page. Per
 *  game (every version of the game); nothing here applies online. */
function PlaySection({ g, save, game }: { g: GameSettings; save: (c: GameSettings) => void; game?: Game }) {
  const { t } = useTranslation();
  const set = (id: string) => (v: string) => save({ [id]: v });
  const toggle = (id: string) => <Toggle on={g[id] === "true"} onChange={(v) => save({ [id]: String(v) })} />;
  const has = (f: string) => g[`has.${f}`] === "true";
  // The rivals' orders need the match addresses of the cartridge (the engine's match_ai_supported):
  // every IE1 and IE2 one but the Japanese IE1.
  const difficulty = has("match_difficulty") && game?.id !== "YEEJ";
  const levels = ["normal", "hard", "expert"];
  const corners = ["top_left", "top_right", "bottom_left", "bottom_right"];
  return (
    <>
      {(difficulty || has("match_stats")) && <div className="vt binder-vt">{t("settings.play.match")}</div>}
      {difficulty && <Opt k="play.difficulty"><Pick values={levels} labels={levels.map((l) => t(`settings.play.difficulty.choices.${l}`))}
        value={g["game.match_difficulty"]} onChange={set("game.match_difficulty")} /></Opt>}
      {has("match_stats") && <Opt k="play.matchStats">{toggle("ui.match_stats")}</Opt>}
      {has("photo") && <>
        <div className="vt binder-vt">{t("settings.play.photo")}</div>
        <Opt k="play.photoSize"><Pick values={["1", "2", "3", "4"]} labels={["×1", "×2", "×3", "×4"]} value={g["photo.size"]} onChange={set("photo.size")} /></Opt>
        <div className="vt binder-vt">{t("settings.play.replay")}</div>
        <Opt k="play.replayOffer">{toggle("photo.replay_offer")}</Opt>
        <Opt k="play.replaySpeed"><Pick values={["100", "50", "25"]} labels={["100 %", "50 %", "25 %"]}
          value={g["photo.replay_speed"]} onChange={set("photo.replay_speed")} /></Opt>
        <Opt k="play.replaySeconds"><Pick values={["6", "10", "15"]} labels={["6 s", "10 s", "15 s"]}
          value={g["photo.replay_seconds"]} onChange={set("photo.replay_seconds")} /></Opt>
        <p className="opt-note">{t("settings.play.photoNote")}</p>
      </>}
      {has("speedrun") && <>
        <div className="vt binder-vt">{t("settings.play.speedrun")}</div>
        <Opt k="play.speedrunTimer">{toggle("ui.speedrun_timer")}</Opt>
        {g["ui.speedrun_timer"] === "true" && <Opt k="play.speedrunCorner"><Pick values={corners} labels={corners.map((c) => t(`settings.play.speedrunCorner.choices.${c}`))}
          value={g["ui.speedrun_corner"]} onChange={set("ui.speedrun_corner")} /></Opt>}
        <p className="opt-note">{t("settings.play.speedrunNote")}</p>
      </>}
    </>
  );
}

/** Advanced: the diagnostic mode, the game's logs and the bug report (decision 0008). */
function AdvancedSection({ onNote, onTool, multi = false }: { onNote: (n: Note) => void; onTool: (tool: "logs" | "report") => void; multi?: boolean }) {
  const { t } = useTranslation();
  const [conf, setConf] = useState<LauncherSettings | null>(null);
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  useEffect(() => { launcherSettings().then(setConf).catch(fail); }, [fail]);
  if (!conf) return null;
  return (
    <>
      {!multi && <Opt k="warnOtherVersion"><Toggle on={conf.warnOtherVersion !== false} onChange={(v) => { const c = { ...conf, warnOtherVersion: v }; setConf(c); setLauncherSettings(c).catch(fail); }} /></Opt>}
      <Opt k="diagnostic"><Toggle on={conf.diagnostic} onChange={(v) => { const c = { ...conf, diagnostic: v }; setConf(c); setLauncherSettings(c).catch(fail); }} /></Opt>
      <Opt k="gameLogs"><Sk size="sm" icon="news" onClick={() => onTool("logs")}>{t("settings.gameLogs.button")}</Sk></Opt>
      <Opt k="report"><Sk size="sm" icon="bug" onClick={() => onTool("report")}>{t("settings.report.button")}</Sk></Opt>
      <p className="opt-note">{t("settings.advancedNote")}</p>
    </>
  );
}

/** Updates: the installed and published versions. */
/** The kit comes from IE_RECOMP_DEV_KIT (a kit built by hand, docs/development.md). */
function DevKitBadge({ version }: { version?: string | null }) {
  const { t } = useTranslation();
  return <Tag tone="solid" title={t("settings.updates.devKitHint")}>{t("settings.updates.devKit", { version: version ?? "—" })}</Tag>;
}

function UpdatesSection({ onNews }: { onNews: () => void }) {
  const { t } = useTranslation();
  const [st, setSt] = useState<UpdateStatus | null>(() => peekUpdateStatus());
  const [checking, setChecking] = useState(false);
  const [checkedAt, setCheckedAt] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; clearTimeout(timer.current); };
  }, []);
  useEffect(() => {
    let alive = true;
    const cached = peekUpdateStatus();
    if (cached) {
      setSt(cached);
      return () => { alive = false; };
    }
    launcherSettings()
      .catch(() => null)
      .then((conf) => getUpdateStatusForSettings(conf))
      .then((s) => { if (alive) setSt(s); })
      .catch(() => {});
    return () => { alive = false; };
  }, []);
  // The check gives visible feedback: a busy label, then the time of the last check.
  const check = () => {
    setChecking(true);
    const start = Date.now();
    getUpdateStatus({ force: true }).then((s) => { if (mounted.current) setSt(s); }).catch(() => {}).finally(() => {
      if (!mounted.current) return;
      clearTimeout(timer.current);
      timer.current = setTimeout(() => {
        if (!mounted.current) return;
        setChecking(false);
        setCheckedAt(new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
      }, Math.max(0, 600 - (Date.now() - start)));
    });
  };
  if (!st) return null;
  // Installed by a game catalog: it brings the updates, the launcher checks nothing.
  if (st.managed != null) return (
    <>
      <div className="opt"><div className="tx"><b>{st.managed ? t("settings.updates.managedBy", { name: st.managed }) : t("settings.updates.managed")}</b>
        <small>{t("settings.updates.managedHint")}</small></div></div>
      {(["launcher", "kit"] as const).map((k) => (
        <div className="opt" key={k}><div className="tx"><b>{t(`update.target.${k}`)}{st[k].dev && <DevKitBadge version={st[k].current} />}</b>
          <small>{t("settings.updates.installed", { version: st[k].current ?? "—" })}</small></div></div>
      ))}
    </>
  );
  // A portable copy: it never updates itself; new versions come from the releases page.
  if (st.portable) return (
    <>
      <div className="opt"><div className="tx"><b>{t("settings.updates.portable")}</b>
        <small>{t("settings.updates.portableHint")}</small></div>
        <Sk size="sm" icon="globe" onClick={() => openLink("releases").catch(() => {})}>{t("settings.updates.releases")}</Sk></div>
      {(["launcher", "kit"] as const).map((k) => (
        <div className="opt" key={k}><div className="tx"><b>{t(`update.target.${k}`)}{st[k].dev && <DevKitBadge version={st[k].current} />}</b>
          <small>{t("settings.updates.installed", { version: st[k].current ?? "—" })}</small></div></div>
      ))}
    </>
  );
  const line = (k: "launcher" | "kit") => {
    const v = st[k];
    return (
      <div className="opt"><div className="tx"><b>{t(`update.target.${k}`)}{v.dev && <DevKitBadge version={v.current} />}</b>
        <small>{t("settings.updates.installed", { version: v.current ?? "—" })}{v.latest ? " · " + t(newer(v) ? "settings.updates.ready" : "settings.updates.latest", { version: v.latest }) : ""}</small></div>
        {newer(v) && <Sk size="sm" icon="refresh" on onClick={onNews}>{t("news.update")}</Sk>}
      </div>
    );
  };
  return (
    <>
      {line("launcher")}
      {line("kit")}
      {st.error && <p className="msg-err">{errorText(st.error, t)}</p>}
      <div className="opt"><div className="tx"><b>{t("settings.updates.check")}</b><small>{checkedAt ? t("settings.updates.checked", { time: checkedAt }) : t("settings.updates.source")}</small></div>
        <Sk size="sm" icon="refresh" disabled={checking} onClick={check}>{checking ? t("settings.updates.checking") : t("update.check")}</Sk></div>
    </>
  );
}

function FoldersSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t } = useTranslation();
  const [f, setF] = useState<Folders | null>(null);
  useEffect(() => {
    let alive = true;
    folders().then((x) => { if (alive) setF(x); }).catch(() => {});
    return () => { alive = false; };
  }, []);
  const row = (k: string, path: string | undefined, name: "data" | "shots" | "game") => (
    <div className="opt"><div className="tx"><b>{t(`settings.${k}.name`)}</b><small className="path" title={path}>{path}</small></div>
      <Sk size="sm" icon="folder" onClick={() => openFolder(name).catch((e) => onNote({ text: errorText(e, t), error: true }))}>{t("app.open")}</Sk></div>
  );
  const importOld = () => importInstall().then((r) => {
    if (r) onNote({ text: t("settings.importInstall.done", { saves: r.saves, mods: r.mods, shots: r.shots }) });
  }).catch((e) => onNote({ text: errorText(e, t), error: true }));
  return (
    <>
      {row("data", f?.data, "data")}
      {row("shots", f?.shots, "shots")}
      {row("game", f?.game, "game")}
      <Opt k="logs"><Sk size="sm" icon="folder" onClick={() => openFolder("logs").catch((e) => onNote({ text: errorText(e, t), error: true }))}>{t("app.open")}</Sk></Opt>
      <Opt k="importInstall"><Sk size="sm" icon="import" onClick={importOld}>{t("settings.importInstall.button")}</Sk></Opt>
    </>
  );
}

/** Settings › Online (Multiplayer side only): the player's preferences, saved on the account by
 *  the server. Appear offline and friend requests are applied by the server at once; the names,
 *  the chat and the friend notices go to the game at its next launch. The chat filter is shown,
 *  never settable (a strict filter that cannot be turned off). */
export function OnlinePrefsSection({ onNote }: { onNote: (n: Note) => void }) {
  const { t } = useTranslation();
  const [p, setP] = useState<OnlinePreferences | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    onlinePreferences().then((v) => { if (alive) setP(v); }).catch(() => { if (alive) setFailed(true); });
    return () => { alive = false; };
  }, []);
  const change = (patch: OnlinePreferencesPatch) => {
    if (!p) return;
    const before = p;
    setP({ ...p, ...patch });
    onlineSetPreferences(patch).then(setP).catch((e) => { setP(before); onNote({ text: errorText(e, t), error: true }); });
  };
  if (failed) return <p className="opt-note">{t("settings.online.unavailable")}</p>;
  if (!p) return null;
  const channels = CHAT_CHANNEL_CHOICES.filter((c) => c !== "global" || !p.chatRestrictedByAge);
  return (
    <>
      <div className="vt binder-vt">{t("settings.online.privacy")}</div>
      <Opt k="online.appearOffline"><Toggle on={p.appearOffline} onChange={(v) => change({ appearOffline: v })} /></Opt>
      <Opt k="online.friendRequests"><Pick values={[...FRIEND_REQUEST_CHOICES]} labels={FRIEND_REQUEST_CHOICES.map((c) => t(`settings.online.friendRequests.choices.${c}`))}
        value={p.friendRequests} onChange={(v) => change({ friendRequests: v as OnlinePreferences["friendRequests"] })} /></Opt>
      <Opt k="online.friendOnlineNotify"><Toggle on={p.friendOnlineNotify} onChange={(v) => change({ friendOnlineNotify: v })} /></Opt>
      <div className="vt binder-vt">{t("settings.online.inGame")}</div>
      <Opt k="online.showNames"><Toggle on={p.showNames} onChange={(v) => change({ showNames: v })} /></Opt>
      <Opt k="online.chatBubbles"><Toggle on={p.chatBubbles} onChange={(v) => change({ chatBubbles: v })} /></Opt>
      <Opt k="online.chatChannel" desc={p.chatRestrictedByAge ? t("settings.online.chatChannel.descYoung") : undefined}>
        <Pick values={[...channels]} labels={channels.map((c) => t(`settings.online.chatChannel.choices.${c}`))}
          value={p.defaultChatChannel === "global" && p.chatRestrictedByAge ? "local" : p.defaultChatChannel}
          onChange={(v) => change({ defaultChatChannel: v as OnlinePreferences["defaultChatChannel"] })} /></Opt>
      <Opt k="online.chatFilter"><Tag>{t("settings.online.chatFilter.always")}</Tag></Opt>
      <p className="opt-note">{t("settings.online.note")}</p>
    </>
  );
}

/** The Settings pages of the Solo side only: the Multiplayer side has no solo saves, folders or
 *  Android export, and its account is a page of its own. */
export const soloOnlySettings = ["saves", "folders", "android", "account", "play"];
/** Pages of the Multiplayer side only. */
export const multiOnlySettings = ["online"];
/** Launcher-wide pages kept on the Solo side only: the Multiplayer side shows what applies to the game played online. */
export const multiHiddenSettings = ["updates", "about", "credits"];

/** The settings the search finds: page, translation key (settings.<key>.name), icon. */
export const searchableSettings: [string, string, FilledName][] = [
  ...["mode", "widescreen", "secondWindow", "layout", "swap", "resolution3d", "filter", "fpsCap", "interpolate", "textures", "vsync", "renderer", "antialiasing", "upscaler"].map((k): [string, string, FilledName] => ["display", k, "monitor"]),
  ...["appearOffline", "friendRequests", "friendOnlineNotify", "showNames", "chatBubbles", "chatChannel"].map((k): [string, string, FilledName] => ["online", `online.${k}`, "jersey"]),
  ["controls", "buttonIcons", "pad"],
  ["controls", "binder", "pad"],
  ...["backups", "space", "states", "backupsFolder"].map((k): [string, string, FilledName] => ["saves", k, "save"]),
  ["language", "language", "globe"],
  ["language", "gameText", "globe"],
  ["language", "gameLanguage", "globe"],
  ...["onPlay", "checkUpdates", "rebuild"].map((k): [string, string, FilledName] => ["launcher", k, "sliders"]),
  ...["data", "shots", "game", "logs", "importInstall"].map((k): [string, string, FilledName] => ["folders", k, "folder"]),
  ...(ANDROID_PAGE ? [["android", "android", "phone"] as [string, string, FilledName]] : []),
  ...["uiScale", "reduceMotion", "highContrast"].map((k): [string, string, FilledName] => ["accessibility", k, "eye"]),
  ...["colorFilter", "menuSize", "reduceFlashes", "holdToggles"].map((k): [string, string, FilledName] => ["accessibility", `gameA11y.${k}`, "eye"]),
  ...["difficulty", "matchStats", "photoSize", "replayOffer", "replaySpeed", "replaySeconds", "speedrunTimer"].map((k): [string, string, FilledName] => ["play", `play.${k}`, "ball"]),
  ...["warnOtherVersion", "diagnostic", "gameLogs", "report"].map((k): [string, string, FilledName] => ["advanced", k, "bolt"]),
  ["credits", "licences", "medal"],
];

export function Settings({ game, open, multi = false, onNote, onNews, onRebuild, onTool }: {
  /** The Multiplayer side: only what applies online (no solo saves, folders, cheat shortcuts). */
  multi?: boolean;
  /** The version played: the game's settings shown and changed are its own (its settings file,
   *  one per region's engine game); read again when another one is played. */
  game?: Game; open?: string; onNote: (n: Note) => void; onNews: () => void;
  /** Prepares the game again (the home page shows the preparation). */
  onRebuild: () => Promise<void>;
  /** Opens the game's logs or the bug report (App.tsx). */
  onTool: (tool: "logs" | "report") => void }) {
  const { t, i18n } = useTranslation();
  // The section may come from the address (#settings/controls), handy for screenshots.
  const [section, setSection] = useState(() => { const h = open ?? location.hash.split("/")[1]; return sections.some(([id]) => id === h) ? h : "display"; });
  const [accountSt, setAccountSt] = useState<AccountStatus | null>(null);
  const [pad, setPad] = useState(getPadChoice);
  const [g, setG] = useState<GameSettings | null>(null);
  const [ver, setVer] = useState<{ launcher?: string | null; kit?: string | null; dev?: boolean }>({});
  const fail = useCallback((e: unknown) => onNote({ text: errorText(e, t), error: true }), [onNote, t]);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const refreshAccount = useCallback(() => {
    accountStatus()
      .then((st) => { if (mounted.current) setAccountSt(st); })
      .catch(() => { if (mounted.current) setAccountSt(null); });
  }, []);
  useEffect(() => {
    refreshAccount();
    window.addEventListener(CLOUD_CHANGED, refreshAccount);
    return () => window.removeEventListener(CLOUD_CHANGED, refreshAccount);
  }, [refreshAccount]);
  useEffect(() => {
    const requested = open ?? location.hash.split("/")[1];
    if (requested === "account" && accountSt?.configured) setSection("account");
  }, [open, accountSt?.configured]);
  useEffect(() => {
    let alive = true;
    gameSettings().then((s) => { if (!alive) return; setG(s); takeGameChoice(s["ui.button_icons"]); setPad(getPadChoice()); }).catch(fail);
    getUpdateStatus({ localOnly: true }).then((s) => { if (alive) setVer({ launcher: s.launcher.current, kit: s.kit.current, dev: s.kit.dev }); }).catch(() => {});
    // The pause menu may have changed the display, the sound or the controls: read again when the
    // game closes, so the page open behind it shows what the game wrote.
    let off: (() => void) | undefined;
    if (inTauri) {
      void listen("game-exited", () => { gameSettings().then((s) => { if (alive) setG(s); }).catch(() => {}); })
        .then((f) => { if (alive) off = f; else f(); }).catch(() => {});
    }
    return () => { alive = false; off?.(); };
  }, [fail, game?.id]);
  const save = (changes: GameSettings) => {
    setG((old) => old && { ...old, ...changes });
    setGameSettings(changes).then(setG).catch((e) => { fail(e); gameSettings().then(setG).catch(() => {}); });
  };
  const langs = languages();
  // The translation mods (4.2.b): the game's text in one of them, or the cartridge's.
  const [mods, setMods] = useState<Mod[]>([]);
  useEffect(() => {
    if (section !== "language") return;
    let alive = true;
    loadMods().then((list) => { if (alive) setMods(list); }).catch((e) => { if (alive) fail(e); });
    return () => { alive = false; };
  }, [section, fail, game?.id]);
  const translations = mods.filter((m) => m.language);
  const textIndex = translations.findIndex((m) => m.enabled) + 1;
  const pickText = (i: number) => {
    const id = i ? translations[i - 1].id : null;
    setMods((all) => all.map((m) => (m.language ? { ...m, enabled: m.id === id } : m)));
    setTranslation(id).catch((e) => { fail(e); loadMods().then(setMods).catch(() => {}); });
  };

  const ctr = is3ds(game);
  const ctrLanguages = ["auto", "en", "fr", "de", "it", "es"];
  const visibleSections: [string, FilledName][] = multi
    ? sections.filter(([id]) => !soloOnlySettings.includes(id) && !multiHiddenSettings.includes(id))
    : (() => {
        const solo = sections.filter(([id]) => !multiOnlySettings.includes(id) && (id !== "play" || hasPlayFeatures(g)));
        if (!accountSt?.configured) return solo;
        const at = solo.findIndex(([id]) => id === "advanced");
        return [...solo.slice(0, at), ["account", "lock"] as [string, FilledName], ...solo.slice(at)];
      })();
  const activeSection = visibleSections.some(([id]) => id === section) ? section : "display";
  const optsRef = useRef<HTMLDivElement>(null);
  const sideMenuRef = useRef<HTMLDivElement>(null);
  const sectionIds = visibleSections.map(([id]) => id);

  // Reset options scroll and keep the active sidebar item visible whenever switching section.
  useEffect(() => {
    if (optsRef.current) optsRef.current.scrollTop = 0;
    const activeBtn = sideMenuRef.current?.querySelector<HTMLElement>(".sk.on");
    if (activeBtn && typeof activeBtn.scrollIntoView === "function") activeBtn.scrollIntoView({ block: "nearest" });
  }, [activeSection]);

  // Jumping straight to a section from Search (Ctrl+K) moves focus cleanly into its options panel.
  useEffect(() => {
    if (!open) return;
    optsRef.current?.focus({ preventScroll: true });
  }, [open]);

  const onSideKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "ArrowRight") {
      const firstControl = optsRef.current?.querySelector<HTMLElement>("button:not([disabled]), [role='switch'][tabindex='0'], input:not([disabled]), select:not([disabled])");
      if (firstControl) {
        e.preventDefault();
        e.stopPropagation();
        firstControl.focus();
      }
      return;
    }
    const next = nextSettingsSection(sectionIds, activeSection, e.key);
    if (!next) return;
    e.preventDefault();
    e.stopPropagation();
    setSection(next);
    const idx = sectionIds.indexOf(next);
    const btn = sideMenuRef.current?.querySelectorAll<HTMLButtonElement>("button")[idx];
    btn?.focus();
    btn?.scrollIntoView({ block: "nearest" });
  };

  const onSettingsKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!optsRef.current) return;
    const target = e.target;
    if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return;
    if (e.key === "PageDown") {
      e.preventDefault();
      optsRef.current.scrollBy({ top: Math.max(180, optsRef.current.clientHeight * 0.75), behavior: "smooth" });
    } else if (e.key === "PageUp") {
      e.preventDefault();
      optsRef.current.scrollBy({ top: -Math.max(180, optsRef.current.clientHeight * 0.75), behavior: "smooth" });
    }
  };

  let body: ReactNode = null;
  // Which file a setting goes to: the display is the version's own, the controls the whole game's.
  const family = game ? t(`games.family.${game.game}`, { defaultValue: gameName(t, game) }) : "";
  if (activeSection === "online") body = <OnlinePrefsSection onNote={onNote} />;
  else if (activeSection === "display") body = g && <DisplaySection g={g} save={save} ctr={ctr} family={family} />;
  else if (activeSection === "saves") body = <BackupsSection onNote={onNote} />;
  else if (activeSection === "folders") body = <FoldersSection onNote={onNote} />;
  else if (activeSection === "updates") body = <UpdatesSection onNews={onNews} />;
  else if (activeSection === "account" && accountSt?.configured) body = <AccountSettingsSection status={accountSt} game={game} onRefresh={refreshAccount} />;
  else if (activeSection === "advanced") body = <AdvancedSection onNote={onNote} onTool={onTool} multi={multi} />;
  else if (activeSection === "android") body = <AndroidSection onNote={onNote} />;
  else if (activeSection === "launcher") body = <LauncherSection onNote={onNote} onRebuild={onRebuild} />;
  else if (activeSection === "accessibility") body = <AccessibilitySection onNote={onNote} g={g} save={save} multi={multi} />;
  else if (activeSection === "play") body = g && <PlaySection g={g} save={save} game={game} />;
  else if (activeSection === "credits") body = <Credits />;
  else if (activeSection === "language") body = (
    <>
      <Opt k="language"><Seg items={langs.map((l) => (l.done < 100 ? `${l.name} ${l.done} %` : l.name))}
        value={langs.findIndex((l) => l.code === i18n.language)} onChange={(i) => setLanguage(langs[i].code)} /></Opt>
      <p className="opt-note">{t("settings.language.note")}</p>
      {ctr ? (
        <>
          {g && <Opt k="gameLanguage" scope="game">
            <Pick values={ctrLanguages} labels={ctrLanguages.map((l) => (l === "auto" ? t("settings.gameLanguage.auto") : languageName(l)))}
              value={g["game.language"] ?? "auto"} onChange={(v) => save({ "game.language": v })} />
          </Opt>}
          <p className="opt-note">{t("settings.gameLanguage.note")}</p>
        </>
      ) : (
        <>
          <Opt k="gameText"><Seg items={[t("settings.gameText.cartridge", { region: currentGame()?.region ?? "FR" }), ...translations.map((m) => `${m.name} (${m.language})`)]} value={textIndex} onChange={pickText} /></Opt>
          <p className="opt-note">{translations.length ? t("settings.gameText.note") : t("settings.gameText.none")}</p>
        </>
      )}
    </>
  );
  else if (activeSection === "controls") body = (
    <>
      <Opt k="buttonIcons" scope="all"><Seg items={padChoices.map((c) => t(`settings.buttonIcons.choices.${c}`))} value={padChoices.indexOf(pad)}
        onChange={(i) => { setPad(padChoices[i]); setPadChoice(padChoices[i]); }} /></Opt>
      <p className="opt-note">{t("settings.inGameNote")}</p>
      {g && <Binder settings={g} onChange={save} is3ds={ctr} online={multi} />}
      {!multi && g?.["has.speedrun"] === "true" && <p className="opt-note">{t("settings.play.speedrunCombo")}</p>}
      {g && <StylusSection g={g} save={save} />}
    </>
  );
  else if (activeSection === "about") body = (
    <>
      <div className="opt"><div className="tx"><b>{t("settings.about.versions")}{ver.dev && <DevKitBadge version={ver.kit} />}</b><small>{t("settings.about.versionsValue", { launcher: ver.launcher ?? "—", kit: ver.kit ?? "—" })}</small></div></div>
      <div className="opt"><div className="tx"><b>{t("settings.about.source")}</b><small className="path">github.com/NassCT/ie-recomp</small></div></div>
      <p className="opt-note">{t("settings.about.legal")}</p>
    </>
  );

  return (
    <>
      <div className="ttl settings-ttl"><h1>{t("settings.title")}</h1>
        {game ? <span className="set-for">{t("settings.forGame", { game: family })}</span> : <span>{t("settings.subtitle")}</span>}</div>
      <div className="tools" />
      <GameScope.Provider value={family}>
      <div className="page settings" onKeyDown={onSettingsKeyDown}>
        <div ref={sideMenuRef} className="side-menu" role="tablist" aria-orientation="vertical" aria-label={t("settings.title")} onKeyDown={onSideKeyDown}>
          {visibleSections.map(([id, icon]) => <Sk key={id} role="tab" icon={icon} on={activeSection === id} onClick={() => setSection(id)}>{t(`settings.sections.${id}`)}</Sk>)}
        </div>
        <div ref={optsRef} className="vp opts" role="region" aria-label={t(`settings.sections.${activeSection}`)} tabIndex={-1}>
          <div className="vt">{t(`settings.sections.${activeSection}`)}</div>
          {body}
        </div>
      </div>
      </GameScope.Provider>
    </>
  );
}
