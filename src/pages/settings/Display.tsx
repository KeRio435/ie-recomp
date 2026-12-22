// Settings › Display.
import { useTranslation } from "react-i18next";
import { More, Toggle } from "../../components/ui";
import type { GameSettings } from "../../data/source";
import { autoWide, displayScreenControls, effectiveRendererApi, hasGpuShaders, rendererApis, scales, scales3ds, wides, wides3ds } from "../../lib/scale";
import { Group, Opt, Pick } from "./rows";

const userAgent = typeof navigator !== "undefined" ? (navigator.userAgent ?? "") : "";

const layouts = ["hybrid", "stacked", "side-by-side", "single"];

/** Settings > Display: the pause menu's Display page, in the same order and words; read by the
 *  game when it starts (the pause menu changes them during the game, at once). */
export function DisplaySection({ g, save, ctr = false, family }: { g: GameSettings; save: (c: GameSettings) => void; ctr?: boolean; family: string }) {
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
  // Something in « More picture settings » was changed: it opens on it.
  const changed = (id: string, base: string) => (g[id] ?? base) !== base;
  const tuned = apiValue !== "auto" || changed("video.smooth_textures", "false") || changed("video.fps_cap", "60")
    || changed("video.post_aa", "off") || changed("video.upscaler", "off") || changed("video.integer_scale", "false");
  return (
    <>
      <Group>{t("settings.scopeAll")}</Group>
      <Opt k="mode"><Pick values={["false", "true"]} labels={[t("settings.mode.window"), t("settings.mode.fullscreen")]} value={g["video.fullscreen"]} onChange={set("video.fullscreen")} /></Opt>
      <Opt k="widescreen"><Pick values={activeWides} labels={activeWides.map((w) => (w === "off" ? t("settings.off") : w === "auto" ? <>{t("settings.widescreen.auto")}<em className="times">{picked === "off" ? t("settings.off") : picked}</em></> : w))} value={widescreen} onChange={set("video.widescreen")} /></Opt>
      <Opt k="filter" dim={fsr} desc={fsr ? t("settings.filter.fsr") : ctr ? t("settings.filter.desc3ds") : undefined}><Pick values={["nearest", "linear", "sharp", "lcd"]} disabled={fsr}
        labels={["nearest", "linear", "sharp", "lcd"].map((f) => t(`settings.filter.choices.${f}`))} value={g["video.filter"]} onChange={set("video.filter")} /></Opt>
      <Opt k="vsync" desc={ctr ? t("settings.vsync.desc3ds") : undefined}><Pick values={["auto", "on", "off"]} labels={[t("settings.vsync.auto"), t("settings.vsync.on"), t("settings.vsync.off")]} value={g["video.vsync"]} onChange={set("video.vsync")} /></Opt>
      <Group>{t("settings.scopeGame", { game: family })}</Group>
      <Opt k="resolution3d" wide desc={ctr ? t("settings.resolution3d.desc3ds") : undefined}><Pick values={activeScales.map((s) => s.value)} value={resValue} onChange={set("video.resolution_3d")}
        labels={activeScales.map((s) => <>{s.key ? t(s.name) : s.name}{s.n && <em className="times">×{s.n}</em>}</>)} /></Opt>
      <Opt k="secondWindow">{toggle("video.second_window")}</Opt>
      {showLayout && <Opt k="layout" desc={ctr ? t("settings.layout.desc3ds") : undefined}><Pick values={layouts}
        labels={layouts.map((l) => (ctr && l === "stacked" ? t("settings.layout.stacked3ds") : t(`settings.layout.choices.${l}`)))} value={layout} onChange={set("video.layout")} /></Opt>}
      <Opt k="swap">{toggle("video.swap_screens")}</Opt>
      {showPip(g["video.layout"]) && <Opt k="pip">{toggle("video.pip")}</Opt>}
      {layout === "hybrid" && <Opt k={ctr ? "wideSide3ds" : "wideSide"}><Pick values={["left", "right"]} labels={[t("settings.wideSide.left"), t("settings.wideSide.right")]} value={g["video.wide_side"]} onChange={set("video.wide_side")} /></Opt>}
      <Opt k="interpolate" dim={interpOff} desc={cap30 ? t("settings.interpolate.cap30") : ctr ? t("settings.interpolate.desc3ds") : undefined}>{toggle("video.interpolate_3d", interpOff)}</Opt>
      <More label={t("settings.display.more")} open={tuned}>
        <Opt k="textures" dim={!ctr && ds3d} desc={ctr ? t("settings.textures.desc3ds") : undefined}>{toggle("video.smooth_textures", !ctr && ds3d)}</Opt>
        <Opt k="renderer" desc={ctr ? t("settings.renderer.desc3ds") : undefined}><Pick values={apis} labels={apis.map((a) => t(`settings.renderer.choices.${a}`))} value={apiValue} onChange={set("video.api")} /></Opt>
        <Opt k="antialiasing" dim={!gpu} desc={gpu ? undefined : needs}><Pick values={["off", "fxaa", "smaa"]} labels={[t("settings.off"), "FXAA", "SMAA"]} disabled={!gpu}
          value={g["video.post_aa"]} onChange={set("video.post_aa")} /></Opt>
        <Opt k="upscaler" dim={!gpu} desc={gpu ? undefined : needs}><Pick values={["off", "fsr1"]} labels={[t("settings.off"), "FSR 1"]} disabled={!gpu}
          value={g["video.upscaler"]} onChange={set("video.upscaler")} /></Opt>
        <Opt k="fpsCap"><Pick values={["60", "30"]} labels={[t("settings.fpsCap.fps60"), t("settings.fpsCap.fps30")]} value={g["video.fps_cap"] ?? "60"} onChange={set("video.fps_cap")} /></Opt>
        {(layout === "stacked" || layout === "side-by-side") && <Opt k="integerScale">{toggle("video.integer_scale")}</Opt>}
      </More>
      <p className="opt-note">{t("settings.display.note")}</p>
    </>
  );
}
