// The randomizer page (Mods › Randomizer): its options, seeds, and which cartridges it serves.
// Rust side: src-tauri/src/randomizer.rs (a port of the engine's tools/ie_randomizer.py).
import type { Game } from "../data/types";

/** The options, in the tool's order; chaos ones are folded under « Chaos ». */
export const OPTIONS = [
  "techniques", "same_element", "raimon_techniques", "opponents", "keep_captains", "formations", "kits", "shops", "recruits", "recruit_costs",
  "chaos_techniques", "chaos_opponents", "chaos_elements", "chaos_levels", "chaos_kits",
] as const;

export type OptionName = (typeof OPTIONS)[number];
export type Options = Record<OptionName, boolean>;

/** The tool's defaults: everything but `same_element` and the chaos options. */
export function defaultOptions(): Options {
  return Object.fromEntries(OPTIONS.map((o) => [o, !o.startsWith("chaos_") && o !== "same_element"])) as Options;
}

export const isChaos = (o: OptionName) => o.startsWith("chaos_");

/** An option that only means something with another one on (greyed out without it). */
export function needs(o: OptionName): OptionName | null {
  if (o === "same_element" || o === "raimon_techniques") return "techniques";
  if (o === "keep_captains") return "opponents";
  return null;
}

/** The longest seed (randomizer.rs SEED_MAX). */
export const SEED_MAX = 32;

/** A new random seed: 8 hexadecimal digits, like the tool's `secrets.token_hex(4)`. */
export function randomSeed(bytes: (n: number) => Uint8Array = (n) => crypto.getRandomValues(new Uint8Array(n))): string {
  return [...bytes(4)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** Whether a seed is taken as it is typed (after trimming): 1 to SEED_MAX characters on one line. */
export function seedOk(seed: string): boolean {
  const s = seed.trim();
  // eslint-disable-next-line no-control-regex
  return s.length > 0 && [...s].length <= SEED_MAX && !/[\u0000-\u001f\u007f-\u009f]/.test(s);
}

/** Inazuma Eleven 3's options (Rust randomizer_3ds.rs, the 3DS engine's `ie3_data.py randomize`): all on. */
export const OPTIONS_3DS = ["elements", "techniques", "stats", "power"] as const;
export type Option3dsName = (typeof OPTIONS_3DS)[number];
export type Options3ds = Record<Option3dsName, boolean>;
export const defaultOptions3ds = (): Options3ds => ({ elements: true, techniques: true, stats: true, power: true });

/** Whether a game is Inazuma Eleven 3 (its own randomizer and options). */
export const isIe3 = (game: Game | undefined): boolean => !!game && (game.platform === "3ds" || game.game === "ie3");

/** The randomizer serves the DS games whose tables the editor knows (IE2 and IE1), and IE3. */
export function randomizerFor(game: Game | undefined): boolean {
  if (!game) return false;
  if (isIe3(game)) return true;
  return !!game.editor;
}

/** The options that differ from the defaults, as the mod's description says them. */
export function changedOptions(opt: Options): OptionName[] {
  const base = defaultOptions();
  return OPTIONS.filter((o) => opt[o] !== base[o]);
}
