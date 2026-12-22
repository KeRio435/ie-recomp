// The 3D resolution (`[video] resolution_3d` of the game's settings), shown by the size it draws
// each screen at: the engine draws the 3D at a whole multiple of the DS's 256 x 192 per screen
// (gpu3d_set_scale, 1 to 10), so ×4 is 1024 × 768. The first choice is the DS's own size, named
// so; the multiple follows in small text. The game's pause menu uses the same names
// (runtime/ui/ui.cpp of the engine, resolution_names).

// Auto (`resolution_3d = auto`, first) lets the game pick, while it runs, the highest multiple the
// processor keeps at full speed, up to ×8 (runtime/src/res_auto.h of the engine); the default
// stays ×2.

/** The choices offered: the value written, its name (a translation key for Auto and the DS's own
 *  size) and the multiple shown in small (none for Auto, which the game picks). */
export const scales: { value: string; n?: number; name: string; key?: boolean }[] = [
  { value: "auto", name: "settings.resolution3d.auto", key: true },
  ...[1, 2, 3, 4, 6, 8, 10].map((n) =>
    n === 1 ? { value: "1", n, name: "settings.resolution3d.ds", key: true } : { value: String(n), n, name: `${256 * n} × ${192 * n}` }),
];

/** Nintendo 3DS 3D resolution choices: Auto plus multiples of the top screen's 400 × 240 (1 to 4). */
export const scales3ds: { value: string; n?: number; name: string; key?: boolean }[] = [
  { value: "auto", name: "settings.resolution3d.auto", key: true },
  ...[1, 2, 3, 4].map((n) =>
    n === 1 ? { value: "1", n, name: "settings.resolution3d.ctr", key: true } : { value: String(n), n, name: `${400 * n} × ${240 * n}` }),
];

/** Widescreen choices supported by the DS and 3DS engines (`[video] widescreen`). */
export const wides = ["auto", "16:9", "16:10", "21:9", "off"];
export const wides3ds = ["auto", "16:9", "16:10", "21:9", "off"];

/** What widescreen Auto picks, matching the DS (`widescreen.h`) and 3DS (`ie_config.cpp`) rules:
 *  width over height >= 2.05 gives 21:9, >= 1.68 gives 16:9, >= 1.50 gives 16:10, narrower off. */
export function autoWide(width: number, height: number): string {
  const r = width > 0 && height > 0 ? width / height : 0;
  return r >= 2.05 ? "21:9" : r >= 1.68 ? "16:9" : r >= 1.5 ? "16:10" : "off";
}

export function isWindowsAgent(userAgent: string): boolean {
  return userAgent.includes("Windows");
}

export function isMacAgent(userAgent: string): boolean {
  return userAgent.includes("Macintosh") || (userAgent.includes("Mac OS X") && !/iPhone|iPad|iPod/.test(userAgent));
}

/** Graphics APIs offered in Settings > Display for the current host OS and platform.
 *  The 3DS engine ships SPIR-V and Metal MSL shaders (no DXIL), so Direct3D 12 is excluded on 3DS
 *  to match the 3DS pause menu (`pause_menu.cpp`). */
export function rendererApis(userAgent: string, ctr = false): string[] {
  if (isWindowsAgent(userAgent)) {
    return ctr ? ["auto", "d3d11", "vulkan", "opengl"] : ["auto", "d3d11", "d3d12", "vulkan", "opengl"];
  }
  if (isMacAgent(userAgent)) return ["auto", "metal", "vulkan", "opengl"];
  return ["auto", "vulkan", "opengl"];
}

/** Displayed renderer API value: on 3DS, legacy `d3d12` configs route cleanly to `auto`
 *  (matching the 3DS engine's Vulkan/Metal auto fallback in `sdl.cpp`). */
export function effectiveRendererApi(api: string | undefined, ctr = false): string {
  const value = (api ?? "").trim().toLowerCase();
  if (!value) return "auto";
  if (ctr && value === "d3d12") return "auto";
  return value;
}

/** Whether SDL_GPU post-processing shaders (FXAA, SMAA, AMD FSR 1) run on this graphics API. */
export function hasGpuShaders(api: string | undefined): boolean {
  return ["auto", "d3d12", "vulkan", "metal"].includes(api ?? "");
}

/** Screen layout and picture-in-picture visibility for DS and 3DS Display settings.
 *  Second window moves the bottom screen to its own window, and widescreen shows one screen large
 *  with the other small over it: both override the layout, on DS and 3DS (`Settings::layout_in_use`).
 *  IE3's small screen can be turned off in the Single screen layout only, as in its pause menu. */
export function displayScreenControls(ctr: boolean, wide: boolean, secondWin: boolean): {
  showLayout: boolean;
  showPip: (savedLayout: string | undefined) => boolean;
  effectiveLayout: (savedLayout: string | undefined) => string;
} {
  return {
    showLayout: !secondWin && !wide,
    showPip: (savedLayout) => ctr && !secondWin && !wide && savedLayout === "single",
    effectiveLayout: (savedLayout) => (secondWin || wide ? "" : (savedLayout ?? "")),
  };
}
