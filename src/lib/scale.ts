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
