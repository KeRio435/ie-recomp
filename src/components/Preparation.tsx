// First launch and game preparation (roadmap 2.3.e-6): drop the cartridge, then follow the
// building of the game (Rust side: src-tauri/src/prepare.rs).
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Act, Bar, Sk } from "./ui";
import { Icon, LineIcon } from "../icons/Icon";
import { UpdateProgress } from "./News";
import type { Running } from "../lib/updates";
import { inTauri } from "../lib/backend";
import { errorText } from "../lib/errors";
import type { Game } from "../data/types";
import { Region } from "./ui";
import { cartridgeLanguages } from "../lib/format";
import { Compatible } from "./Cartridges";
import { cartridgeTitle, isComingSoon, otherThanAsked } from "../lib/cartridges";
import type { Prep, PrepActions } from "../lib/preparation";
import { gameName, gameOfCode, openFolder, pickCartridge, type Kit3dsStatus, type PrepStep, type Readiness } from "../data/source";

/** The four phases of the preparation, and the share of each in the bar. */
const phases = [
  { id: "cartridge", steps: ["read", "verify", "copy", "pack", "extract"], from: 0, to: 0.12 },
  { id: "translate", steps: ["download", "verifyDownload", "installCompiler", "recompile"], from: 0.12, to: 0.2 },
  { id: "compile", steps: ["compile"], from: 0.2, to: 0.96 },
  { id: "link", steps: ["link", "done"], from: 0.96, to: 1 },
] as const;

/** The share of each step within its phase: the longest ones count more. The compiler
 *  download only happens on Windows, and only once. */
const share: Record<string, [number, number]> = {
  read: [0, 0.1], verify: [0.1, 0.4], copy: [0.4, 0.5], pack: [0.5, 0.85], extract: [0.85, 1],
  download: [0, 0.8], verifyDownload: [0.8, 0.85], installCompiler: [0.85, 0.9], recompile: [0.9, 1],
};

function overall(s: PrepStep | null): { phase: number; value: number } {
  if (!s) return { phase: 0, value: 0 };
  const phase = Math.max(0, phases.findIndex((p) => (p.steps as readonly string[]).includes(s.step)));
  const p = phases[phase];
  let inside = Math.max(0, s.progress);
  const range = share[s.step];
  if (range) inside = range[0] + (range[1] - range[0]) * Math.max(0, s.progress);
  if (s.step === "done") inside = 1;
  return { phase, value: p.from + (p.to - p.from) * inside };
}

type Props = {
  /** Away from the home page, the preparation stays mounted but hidden: it keeps its state and
   *  follows the work in progress (otherwise, on return, it would think it started nothing). */
  visible: boolean;
  state: Readiness; returning: boolean;
  /** The version shown: the one whose cartridge is kept, or asked for when `asks` (another
   *  version is installed: only this one's cartridge is taken). */
  game?: Game; asks?: boolean;
  /** Every version the launcher knows: the first run lists the cartridges it takes, with their
   *  region and language. */
  cartridges?: Game[];
  /** The preparation in progress, whatever started it (lib/preparation.ts): the drop zone here,
   *  the « Add a cartridge » dialog, a rebuild. Its `asked` says what a cartridge was added for:
   *  the screen says when the launcher recognised another version and filed it there. */
  prep: Prep & PrepActions;
  onImportInstall: () => void;
  /** Without a kit: the kit download (updates, updates.rs). */
  kit: { running: Running | null; error: string | null; onDownload: () => void };
  /** Inazuma Eleven 3 without its kit: the 3DS kit, once published (updates.rs, `kit3ds_status`).
   *  Offered, never downloaded on its own. */
  kit3ds?: { status: Kit3dsStatus | null; running: Running | null; error: string | null; onDownload: () => void };
};

export function Preparation({ visible, state, game, asks, cartridges = [], prep, returning, onImportInstall, kit, kit3ds }: Props) {
  const { t } = useTranslation();
  const { busy, step, error, detected, asked, cancelling } = prep;
  const [over, setOver] = useState(false);
  // The list of the cartridges taken, on the first run: closed until the player opens it.
  const [showAccepted, setShowAccepted] = useState(false);
  /** A cartridge given here is for the version shown (once another one is installed). */
  const start = (cartridge?: string) => prep.start(cartridge);

  // The cartridge dropped on the window.
  useEffect(() => {
    if (!inTauri || state !== "needsCartridge" || !visible) return;
    let alive = true;
    let off: (() => void) | undefined;
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) => {
        if (!alive) return undefined;
        return getCurrentWebview().onDragDropEvent((e) => {
          if (!alive) return;
          if (document.querySelector(".modal.report:not([hidden])")) return; // the bug report takes the pictures
          const p = e.payload;
          if (p.type === "over" || p.type === "enter") setOver(true);
          else if (p.type === "leave") setOver(false);
          else if (p.type === "drop") { setOver(false); if (p.paths[0]) start(p.paths[0]); }
        });
      })
      .then((f) => {
        if (!f) return;
        if (alive) off = f;
        else f();
      })
      .catch(() => {});
    return () => { alive = false; off?.(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state, busy, visible]);

  // The game must be rebuilt (kit update): start right away, the cartridge is already there.
  // Only once: after a failure, the player starts it again.
  const auto = useRef(false);
  useEffect(() => {
    if (state === "needsBuild" && inTauri && !auto.current && !error) { auto.current = true; start(); }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state]);

  // No kit yet: download it right away (only once on its own).
  const autoKit = useRef(false);
  useEffect(() => {
    if (state === "noSdk" && !kit.running && !kit.error && !autoKit.current) { autoKit.current = true; kit.onDownload(); }
  }, [state, kit]);
  if (state === "noSdk") {
    return (
      <div className="page prep" hidden={!visible}>
        <h2 className="prep-h">{t("prep.welcome")}</h2>
        <p className="prep-sub">{t("prep.kitDownloading")}</p>
        {kit.error && (
          <div className="prep-card err">
            <Icon name="info" />
            <div className="tx"><b>{t("prep.kitError")}</b><p>{errorText(kit.error, t)}</p></div>
          </div>
        )}
        {kit.running ? <div className="prep-run"><UpdateProgress running={kit.running} /></div>
          : <Act label={t(kit.error ? "prep.retry" : "prep.download")} icon={kit.error ? "refresh" : "import"} onClick={kit.onDownload} />}
      </div>
    );
  }

  // Inazuma Eleven 3 without a 3DS kit (decision of 2026-12-19): its cartridge is recognised and
  // kept, the game comes in its own release. The action stays visible, disabled. Once the 3DS kit
  // is published (game3ds-vX.Y.Z), its download is offered here; the game then prepares itself.
  if (state === "noGameKit" && !busy && game && isComingSoon(game)) {
    const k3 = kit3ds;
    const offer = !!k3 && (k3.status?.offer || !!k3.running || !!k3.error);
    return (
      <div className="page prep soon" hidden={!visible}>
        <h2 className="prep-h">{cartridgeTitle(game, "full", t)} <Region code={game.region} lang={cartridgeLanguages(game.languages)} /></h2>
        <div className="prep-tags">
          <span className="preview-tag" title={t("games.previewHint")}>{t("games.preview")}</span>
          <span className="preview-tag soon-tag" title={t("games.comingSoonHint")}>{t("games.comingSoon")}</span>
        </div>
        <p className="prep-sub">{t("prep.comingSoonText")}</p>
        {offer && k3 && (<>
          {k3.status?.latest && <p className="prep-sub">{t("prep.kit3dsAvailable", { version: k3.status.latest })}</p>}
          {k3.error && (
            <div className="prep-card err">
              <Icon name="info" />
              <div className="tx"><b>{t("prep.kitError")}</b><p>{errorText(k3.error, t)}</p></div>
            </div>
          )}
          {k3.running ? <div className="prep-run"><UpdateProgress running={k3.running} /></div>
            : <Act label={t(k3.error ? "prep.retry" : "prep.kit3dsDownload")} icon={k3.error ? "refresh" : "import"} onClick={k3.onDownload} />}
        </>)}
        <Act label={t("saves.play")} disabled />
      </div>
    );
  }

  // A cartridge the kit does not build yet (a region, or IE1, the kit has no game for): kept,
  // waits for a kit that builds it.
  if (state === "noGameKit" && !busy) {
    const name = game ? gameName(t, game) : "";
    return (
      <div className="page prep" hidden={!visible}>
        <h2 className="prep-h">{t("prep.gameKitTitle", { game: name })} {game && <Region code={game.region} lang={cartridgeLanguages(game.languages)} />}</h2>
        <p className="prep-sub">{t("prep.gameKitText", { game: name, region: game?.region ?? "" })}</p>
      </div>
    );
  }

  const found = detected ? gameOfCode(detected) : undefined;
  // What the player chose it for: a half of Inazuma Eleven 2 ("Blizzard"), else the game.
  const from = asked?.from ? gameOfCode(asked.from) : undefined;
  const askedName = from ? gameName(t, from) : asked?.family ? t(`games.family.${asked.family}`, { defaultValue: asked.family }) : "";
  const { phase, value } = overall(step);
  const [total, threads] = step?.step === "compile" ? step.detail.split("|").map(Number) : [0, 0];
  const done = Math.round(Math.max(0, step?.progress ?? 0) * total);

  if (busy) {
    return (
      <div className="page prep" hidden={!visible}>
        <h2 className="prep-h">{t(state === "needsBuild" && !prep.adding && !step?.step.match(/read|verify|copy|pack|extract/) ? "prep.rebuildTitle" : "prep.title")}</h2>
        <p className="prep-sub">{t("prep.wait")}</p>
        {found && (
          <div className={`prep-found${otherThanAsked(asked, found) ? " other" : ""}`}>
            <Icon name={otherThanAsked(asked, found) ? "info" : "check"} />
            <div className="tx">
              <b>{t("cartridges.recognised", { game: cartridgeTitle(found, "full", t) })} <Region code={found.region} lang={cartridgeLanguages(found.languages)} /></b>
              {otherThanAsked(asked, found) && <p>{t("cartridges.filedAs", { asked: askedName, game: gameName(t, found) })}</p>}
            </div>
          </div>
        )}
        <div className="prep-run">
          <div className="prep-total"><Bar value={value} /><em>{Math.round(value * 100)} %</em></div>
          <ol className="prep-steps">
            {phases.map((p, i) => (
              <li key={p.id} className={i < phase ? "done" : i === phase ? "now" : ""}>
                <i>{i < phase ? <Icon name="check" /> : i + 1}</i>
                <span>
                  <b>{t(`prep.phase.${p.id}`)}</b>
                  {i === phase && <small>{p.id === "compile" && total ? t("prep.files", { done, total, threads })
                    : step ? t(`prep.step.${step.step}`) + (step.progress >= 0 && step.progress < 1 ? ` ${Math.round(step.progress * 100)} %` : "") : t("prep.step.start")}</small>}
                </span>
              </li>
            ))}
          </ol>
          <div className="prep-ft"><Sk size="sm" disabled={cancelling} onClick={prep.cancel}>{t(cancelling ? "prep.cancelling" : "app.cancel")}</Sk></div>
        </div>
      </div>
    );
  }

  return (
    <div className="page prep" hidden={!visible}>
      {/* Saves already exist: the cartridge copy is gone (local folder erased…). */}
      <h2 className="prep-h">{t(state !== "needsCartridge" ? "prep.title" : returning ? "prep.missingTitle" : "prep.welcome")}</h2>
      {/* Once a version is installed, the cartridge asked for is the version shown's. */}
      {state === "needsCartridge" && game && asks && <p className="prep-for">{t("prep.forVersion", { game: gameName(t, game) })} <Region code={game.region} lang={cartridgeLanguages(game.languages)} /></p>}
      <p className="prep-sub">{t(state !== "needsCartridge" ? "prep.wait" : returning ? "prep.missing" : "prep.intro")}</p>
      {error && (
        <div className="prep-card err">
          <Icon name="info" />
          <div className="tx"><b>{t("prep.errorTitle")}</b><p>{errorText(error, t)}</p></div>
          <Sk size="sm" icon="folder" onClick={() => openFolder("logs").catch(() => {})}>{t("prep.log")}</Sk>
        </div>
      )}
      {state === "needsCartridge" ? (
        <div className={`prep-drop${over ? " over" : ""}`} onClick={() => pickCartridge().then((p) => { if (p) start(p); }).catch(() => {})}>
          <Icon name="cart" />
          <div className="tx">
            <b>{t("prep.drop")}</b>
            <p>{t("prep.dropText")}</p>
          </div>
          <Sk size="lg" on icon="import">{t("prep.choose")}</Sk>
        </div>
      ) : (
        <Act label={t("prep.retry")} icon="refresh" onClick={() => start()} />
      )}
      {state === "needsCartridge" && !returning && cartridges.length > 0 && (
        <div className="prep-carts">
          {/* Closed at first: the essentials of the first run fit without scrolling. */}
          <button className="prep-carts-b" aria-expanded={showAccepted} aria-controls="prep-accepted" onClick={() => setShowAccepted((v) => !v)}>
            <LineIcon name={showAccepted ? "down" : "chev"} /> {t(showAccepted ? "prep.hideAccepted" : "prep.showAccepted")}
          </button>
          {showAccepted && <div id="prep-accepted">
            <Compatible games={cartridges} />
            <p>{t("cartridges.detect")}</p>
          </div>}
        </div>
      )}
      {state === "needsCartridge" && !returning && (
        <div className="prep-more">
          <p>{t("prep.oldInstall")}</p>
          <Sk size="sm" icon="folder" onClick={onImportInstall}>{t("settings.importInstall.button")}</Sk>
        </div>
      )}
    </div>
  );
}
