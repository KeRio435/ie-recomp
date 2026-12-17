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

/** Graphics APIs offered in Settings > Display for the current host OS. */
export function rendererApis(userAgent: string): string[] {
  if (isWindowsAgent(userAgent)) return ["auto", "d3d11", "d3d12", "vulkan", "opengl"];
  if (isMacAgent(userAgent)) return ["auto", "metal", "vulkan", "opengl"];
  return ["auto", "vulkan", "opengl"];
}

/** Whether SDL_GPU post-processing shaders (FXAA, SMAA, AMD FSR 1) run on this graphics API. */
export function hasGpuShaders(api: string | undefined): boolean {
  return ["auto", "d3d12", "vulkan", "metal"].includes(api ?? "");
}

/** Screen layout and picture-in-picture visibility for DS and 3DS Display settings.
 *  Second window moves the bottom screen to its own window on both DS and 3DS, overriding layout
 *  and (on 3DS) picture-in-picture; widescreen overrides layout on DS only. */
export function displayScreenControls(ctr: boolean, wide: boolean, secondWin: boolean): {
  showLayout: boolean;
  showPip: boolean;
  effectiveLayout: (savedLayout: string | undefined) => string;
} {
  return {
    showLayout: !secondWin && (ctr || !wide),
    showPip: ctr && !secondWin,
    effectiveLayout: (savedLayout) => (secondWin || (!ctr && wide) ? "" : (savedLayout ?? "")),
  };
}
