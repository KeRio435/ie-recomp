import type React from "react";
import { useEffect, useState, type CSSProperties } from "react";
import type { ArtId, Game } from "../data/types";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "./backend";
import { cssUrl } from "./format";
import fireBackground from "../assets/backgrounds/fire.webp";
import iceBackground from "../assets/backgrounds/ice.webp";

export { cssUrl };

// The illustrations come from the player's cartridge: the launcher reads them when it prepares
// the game (src-tauri/src/art.rs), into its local folder, and shows them through the asset
// protocol. In the browser (development), some can be put in public/art/ (ignored by Git).
// Without an image, a neutral gradient shows.
const tints: Record<string, [string, string]> = {
  a02: ["#1b2f6e", "#3a7bd5"], a04: ["#2b1d5e", "#7a4fd0"], a05: ["#0d3a6e", "#2fb0e0"], a12: ["#5a2a0e", "#e08a2a"],
  a13: ["#123c54", "#3aa0b0"], a16: ["#3a2a12", "#c0903a"], a18: ["#14453a", "#4fc08a"], a25: ["#1c2a5a", "#e06a3a"],
};

// Loading state of each image, shared by all components.
const status = new Map<ArtId, "ok" | "missing">();
const waiting = new Map<ArtId, Set<() => void>>();
// Every mounted illustration, to show the pictures once they are read from the cartridge.
const mounted = new Set<() => void>();

// Where the pictures are: the art folder (Tauri), or public/art/ in the browser.
let base: string | null = inTauri ? null : "/art";
const url = (id: ArtId) => (base === "/art" ? `/art/${id}.png` : convertFileSrc(`${base}/${id}.png`));

// The home page's picture chosen by the player for the version (Rust `background`:
// `backgrounds/<stem>.png|.jpg|.webp` in the data folder), if there is one.
let background: string | null = null;
let gen = 0;

function locate(retryMissing = false) {
  invoke<string | null>("art_dir").then((dir) => {
    // Another version: its own pictures (none yet until its cartridge is given).
    if (dir === base) {
      if (!retryMissing) return;
      let cleared = false;
      for (const [k, v] of status) {
        if (v === "missing") {
          status.delete(k);
          cleared = true;
        }
      }
      if (cleared) mounted.forEach((f) => f());
      return;
    }
    base = dir;
    gen++;
    status.clear();
    waiting.clear();
    mounted.forEach((f) => f());
  }).catch(() => {});
  invoke<string | null>("background").then((file) => {
    if (file === background) return;
    background = file;
    mounted.forEach((f) => f());
  }).catch(() => {});
}
/** The version changed (cartridge.rs): its pictures. */
export function reloadArt() {
  if (inTauri) locate(true);
}

if (inTauri) {
  locate();
  // Read in the background at startup, or when the game is prepared.
  void listen("art-ready", () => locate(true));
  void listen("prepare-done", () => locate(true));
}

function load(id: ArtId) {
  if (!id || !base || status.has(id) || waiting.has(id)) return;
  const g = gen;
  const callbacks = new Set<() => void>();
  waiting.set(id, callbacks);
  const img = new Image();
  const done = (s: "ok" | "missing") => {
    if (g !== gen) return;
    status.set(id, s);
    callbacks.forEach((f) => f());
    waiting.delete(id);
  };
  img.onload = () => done("ok");
  img.onerror = () => done("missing");
  img.src = url(id);
}

/** Background style of an illustration: the image if it exists, otherwise a neutral gradient. */
export function useArt(id: ArtId): CSSProperties {
  const [, refresh] = useState(0);
  useEffect(() => {
    const cb = () => refresh((n) => n + 1);
    const again = () => { load(id); waiting.get(id)?.add(cb); cb(); };
    mounted.add(again);
    load(id);
    waiting.get(id)?.add(cb);
    return () => { mounted.delete(again); waiting.get(id)?.delete(cb); };
  }, [id]);
  if (status.get(id) === "ok") return { backgroundImage: cssUrl(url(id)), backgroundColor: "#0a1430" };
  const [a, b] = tints[id] ?? ["#14306e", "#2a7bd5"];
  return { backgroundImage: `linear-gradient(135deg, ${a}, ${b})` };
}

/** A block that shows an illustration. */
export function Art({ id, className = "", children, ...rest }: { id: ArtId; className?: string; children?: React.ReactNode } & React.HTMLAttributes<HTMLElement>) {
  const style = useArt(id);
  return <i className={`art ${className}`} style={style} {...rest}>{children}</i>;
}

/** The launcher's own background for each version (artwork made for the project). */
const versionBackgrounds: Record<string, string> = { BEEF: fireBackground, BEBF: iceBackground, BEEP: fireBackground, BEBP: iceBackground };

/** The home page's background: the picture the player chose for the version, otherwise the
 *  launcher's own for that version, otherwise the still. */
export function Backdrop({ className, version, neutral = false }: { className: string; version?: string;
  /** No cartridge given yet: a plain gradient, no version's picture. */
  neutral?: boolean }) {
  const [, refresh] = useState(0);
  useEffect(() => {
    const cb = () => refresh((n) => n + 1);
    mounted.add(cb);
    return () => { mounted.delete(cb); };
  }, []);
  if (neutral) return <i className={`art art-neutral ${className}`} />;
  const own = version ? versionBackgrounds[version] : undefined;
  if (!background && own) return <i className={`art ${className}`} style={{ backgroundImage: cssUrl(own), backgroundColor: "#0a1430" }} />;
  if (!background) return <Art id="a05" className={className} />;
  return <i className={`art ${className}`} style={{ backgroundImage: cssUrl(convertFileSrc(background)), backgroundColor: "#0a1430" }} />;
}

/** A version's thumbnail: its cartridge's icon (pixel art, kept crisp), otherwise its illustration. */
export function GameThumb({ game, className }: { game: Game; className: string }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!game.icon || failed === game.icon) return <Art id={game.art} className={className} />;
  const src = inTauri ? convertFileSrc(game.icon) : game.icon;
  return <i className={`${className} dsicon`}><img src={src} alt="" draggable={false} onError={() => setFailed(game.icon!)} /></i>;
}
