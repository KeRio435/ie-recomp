import type React from "react";
import { useEffect, useState, type CSSProperties } from "react";
import type { ArtId, Game } from "../data/types";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inTauri } from "./backend";
import { cssUrl } from "./format";

export { cssUrl };

// The illustrations come from the player's cartridge: the launcher reads them when it prepares
// the game (src-tauri/src/art.rs), into its local folder, and shows them through the asset
// protocol. In the browser (development), some can be put in public/art/ (ignored by Git).
// Without an image, a neutral gradient shows.
const tints: Record<string, [string, string]> = {
  // style-ok: stand-ins for the cartridge's pictures, in the browser preview only
  a02: ["#1b2f6e", "#3a7bd5"], a04: ["#2b1d5e", "#7a4fd0"], a05: ["#0d3a6e", "#2fb0e0"], a12: ["#5a2a0e", "#e08a2a"],
  // style-ok: the same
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
  if (status.get(id) === "ok") return { backgroundImage: cssUrl(url(id)), backgroundColor: "var(--bg)" };
  const [a, b] = tints[id] ?? tints.a02;
  return { backgroundImage: `linear-gradient(135deg, ${a}, ${b})` };
}

/** An illustration redrawn four times larger by the launcher (Rust art_large.rs, once, kept on this
 *  computer) and where its faces are: the place of the band shown, from 0 (top) to 1 (bottom), in a
 *  save's details (`focus`) and behind the pages' tabs (`banner`). */
interface LargeArt { path: string; focus: number; banner: number }
const large = new Map<string, LargeArt | null>();
const largeWaiting = new Map<string, Promise<void>>();

function useLargeArt(id: ArtId): LargeArt | null {
  const [, refresh] = useState(0);
  // The folder in the key: another version has its own pictures under the same names.
  const key = `${base}/${id}`;
  const ready = inTauri && !!base && status.get(id) === "ok";
  useEffect(() => {
    if (!ready || large.has(key)) return;
    let alive = true;
    const of = gen;
    let p = largeWaiting.get(key);
    if (!p) {
      p = invoke<LargeArt | null>("art_large", { id })
        .then(async (l) => {
          // Loaded before it takes the small one's place: no empty frame in between.
          if (l) { const img = new Image(); img.src = convertFileSrc(l.path); await img.decode(); }
          if (of === gen) large.set(key, l);
        }).catch(() => {}).finally(() => largeWaiting.delete(key));
      largeWaiting.set(key, p);
    }
    void p.then(() => { if (alive) refresh((n) => n + 1); });
    return () => { alive = false; };
  }, [key, ready, id]);
  return ready ? large.get(key) ?? null : null;
}

const place = (at: number) => `center ${Math.round(at * 100)}%`;

/** A block that shows an illustration. `sharp`: shown large, its redrawn version, framed on the faces. */
export function Art({ id, className = "", sharp, children, ...rest }: { id: ArtId; className?: string; sharp?: "focus" | "banner" | "whole"; children?: React.ReactNode } & React.HTMLAttributes<HTMLElement>) {
  const style = useArt(id);
  return sharp ? <SharpArt id={id} className={className} style={style} frame={sharp} {...rest}>{children}</SharpArt>
    : <i className={`art ${className}`} style={style} {...rest}>{children}</i>;
}

function SharpArt({ id, className, style, frame, children, ...rest }: { id: ArtId; className: string; style: CSSProperties; frame: "focus" | "banner" | "whole"; children?: React.ReactNode } & React.HTMLAttributes<HTMLElement>) {
  const l = useLargeArt(id);
  const drawn = l ? { ...style, backgroundImage: cssUrl(convertFileSrc(l.path)), ...(frame === "whole" ? {} : { backgroundPosition: place(l[frame]) }) } : style;
  return <i className={`art ${className}`} style={drawn} {...rest}>{children}</i>;
}

/** The home page's background: the picture the player chose for the version
 *  (`backgrounds/<stem>.*`), otherwise the cartridge-extracted still (or clean CSS gradient). */
export function Backdrop({ className, neutral = false, banner = false }: { className: string;
  /** The band behind the title and the tabs of a page (the home page shows the whole picture). */
  banner?: boolean;
  /** No cartridge given yet: a plain gradient, no version's picture. */
  neutral?: boolean }) {
  const [, refresh] = useState(0);
  useEffect(() => {
    const cb = () => refresh((n) => n + 1);
    mounted.add(cb);
    return () => { mounted.delete(cb); };
  }, []);
  if (neutral) return <i className={`art art-neutral ${className}`} />;
  if (!background) return <Art id="a05" className={className} sharp={banner ? "banner" : "whole"} />;
  return <i className={`art ${className}`} style={{ backgroundImage: cssUrl(convertFileSrc(background)), backgroundColor: "var(--bg)" }} />;
}

/** A version's thumbnail: its cartridge's icon (DS 32 × 32 pixel art or 3DS 48 × 48 SMDH), otherwise its illustration. */
export function GameThumb({ game, className }: { game: Game; className: string }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!game.icon || failed === game.icon) return <Art id={game.art} className={className} />;
  const src = inTauri ? convertFileSrc(game.icon) : game.icon;
  const kind = game.platform === "3ds" ? "dsicon icon3ds" : "dsicon";
  return <i className={`${className} ${kind}`}><img src={src} alt="" draggable={false} onError={() => setFailed(game.icon!)} /></i>;
}
