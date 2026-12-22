// Settings › Accessibility (roadmap 2.3.e), applied to the whole launcher: the interface's size
// (the webview's zoom, like Ctrl + in a browser, so the compact layouts follow), less motion
// (class `reduce-motion`, as the system's « reduce motion » already does) and high contrast (class `high-contrast`). Styles: base.css, tokens.css.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { launcherSettings, type LauncherSettings } from "../data/source";
import { inTauri } from "./backend";

/** The sizes offered, in percent (the same list as src-tauri/src/settings.rs UI_SCALES). */
export const uiScales = [90, 100, 110, 125, 150];

/** The page's zoom for a size in percent: a size not offered gives 1. */
export function zoomOf(scale: number | undefined): number {
  return uiScales.includes(scale ?? 100) ? (scale ?? 100) / 100 : 1;
}

/** The size the launcher takes by itself: the pages are drawn for a window of 1280 × 720; in a larger
 *  one, half of the extra room goes to the text and the other half to the content (125 % in a full
 *  screen window at 1920 × 1080), up to 150 %. `width` and `height` are the window's, at zoom 1. */
export function windowZoom(width: number, height: number): number {
  const room = Math.min(width / 1280, height / 720);
  if (!(room > 1)) return 1;
  return Math.min(1.5, Math.round((1 + (room - 1) / 2) * 20) / 20);
}

/** The zoom applied: the window's size, times the player's choice, up to 175 %. */
export function launcherZoom(scale: number | undefined, width: number, height: number): number {
  return Math.min(1.75, Math.round(windowZoom(width, height) * zoomOf(scale) * 100) / 100);
}

/** Whether animations are to be left out: the switch, or the system's setting. */
export function motionReduced(conf?: Pick<LauncherSettings, "reduceMotion"> | null): boolean {
  if (conf?.reduceMotion) return true;
  if (typeof document !== "undefined" && document.documentElement.classList.contains("reduce-motion")) return true;
  return typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

let chosen: number | undefined;
let zoom: number | undefined;
/** Follows the window. Its size is asked of the system, not of the page: the page's own shrinks as
 *  the zoom grows, and a reloaded page does not know the zoom the webview kept. */
async function applyZoom() {
  const w = getCurrentWindow();
  const [size, scale] = await Promise.all([w.innerSize(), w.scaleFactor()]);
  const next = launcherZoom(chosen, size.width / scale, size.height / scale);
  if (zoom !== undefined && Math.abs(next - zoom) < 0.04) return;
  zoom = next;
  await getCurrentWebview().setZoom(next);
}
const followZoom = () => { applyZoom().catch(() => {}); };

export function applyAccessibility(conf: Pick<LauncherSettings, "uiScale" | "reduceMotion" | "highContrast">) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  chosen = conf.uiScale;
  // The browser preview leaves the size to the browser's own zoom (Ctrl +): CSS zoom would not
  // bring the compact layouts the way the webview's zoom does.
  if (inTauri) followZoom();
  root.classList.toggle("reduce-motion", !!conf.reduceMotion);
  root.classList.toggle("high-contrast", !!conf.highContrast);
}

/** Reads the settings once and follows their changes (setLauncherSettings sends
 *  « launcher-settings »). */
export function followAccessibility(): () => void {
  launcherSettings().then(applyAccessibility).catch(() => {});
  const on = (e: Event) => applyAccessibility((e as CustomEvent<LauncherSettings>).detail ?? {});
  window.addEventListener("launcher-settings", on);
  let timer: number | undefined;
  const onResize = () => { window.clearTimeout(timer); timer = window.setTimeout(followZoom, 150); };
  if (inTauri) window.addEventListener("resize", onResize);
  return () => { window.removeEventListener("launcher-settings", on); window.removeEventListener("resize", onResize); window.clearTimeout(timer); };
}
