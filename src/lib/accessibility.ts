// Settings › Accessibility (roadmap 2.3.e), applied to the whole launcher: the interface's size
// (the webview's zoom, like Ctrl + in a browser, so the compact layouts follow), less motion
// (class `reduce-motion`, as the system's « reduce motion » already does) and high contrast (class `high-contrast`). Styles: base.css, tokens.css.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { launcherSettings, type LauncherSettings } from "../data/source";
import { inTauri } from "./backend";

/** The sizes offered, in percent (the same list as src-tauri/src/settings.rs UI_SCALES). */
export const uiScales = [90, 100, 110, 125, 150];

/** The page's zoom for a size in percent: a size not offered gives 1. */
export function zoomOf(scale: number | undefined): number {
  return uiScales.includes(scale ?? 100) ? (scale ?? 100) / 100 : 1;
}

/** Whether animations are to be left out: the switch, or the system's setting. */
export function motionReduced(conf?: Pick<LauncherSettings, "reduceMotion"> | null): boolean {
  if (conf?.reduceMotion) return true;
  if (typeof document !== "undefined" && document.documentElement.classList.contains("reduce-motion")) return true;
  return typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function applyAccessibility(conf: Pick<LauncherSettings, "uiScale" | "reduceMotion" | "highContrast">) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const zoom = zoomOf(conf.uiScale);
  // The browser preview leaves the size to the browser's own zoom (Ctrl +): CSS zoom would not
  // bring the compact layouts the way the webview's zoom does.
  if (inTauri) getCurrentWebview().setZoom(zoom).catch(() => {});
  root.classList.toggle("reduce-motion", !!conf.reduceMotion);
  root.classList.toggle("high-contrast", !!conf.highContrast);
}

/** Reads the settings once and follows their changes (setLauncherSettings sends
 *  « launcher-settings »). */
export function followAccessibility(): () => void {
  launcherSettings().then(applyAccessibility).catch(() => {});
  const on = (e: Event) => applyAccessibility((e as CustomEvent<LauncherSettings>).detail ?? {});
  window.addEventListener("launcher-settings", on);
  return () => window.removeEventListener("launcher-settings", on);
}
