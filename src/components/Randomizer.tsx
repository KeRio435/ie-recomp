// Mods › Randomizer: a seed and options make a data mod from the player's cartridge (Rust:
// randomizer.rs), installed and enabled for the version played. Solo only: the Mods page is not
// part of the Multiplayer side.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk, Tag, Toggle } from "./ui";
import { Icon } from "../icons/Icon";
import type { Mod } from "../data/types";
import { randomizerGenerate, randomizerSpoiler, type RandomizerResult } from "../data/source";
import { OPTIONS, SEED_MAX, defaultOptions, isChaos, needs, randomSeed, seedOk, type OptionName, type Options } from "../lib/randomizer";

type Props = {
  /** The mods of the version played: the randomizer mod turned on, if any, is shown. */
  mods: Mod[];
  /** A mod was made: the list is read again. */
  onGenerated: (r: RandomizerResult) => void;
  onError: (e: unknown) => void;
};

export function Randomizer({ mods, onGenerated, onError }: Props) {
  const { t } = useTranslation();
  const current = mods.find((m) => m.enabled && m.randomizer);
  const [seed, setSeed] = useState(() => current?.randomizer ?? randomSeed());
  const [opt, setOpt] = useState<Options>(defaultOptions);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<RandomizerResult | null>(null);
  const [spoiler, setSpoiler] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const ok = seedOk(seed);

  const set = (o: OptionName, v: boolean) => setOpt((x) => ({ ...x, [o]: v }));
  const generate = () => {
    if (!ok || busy) return;
    setBusy(true);
    setSpoiler(null);
    randomizerGenerate(seed.trim(), opt)
      .then((r) => { setDone(r); onGenerated(r); })
      .catch(onError)
      .finally(() => setBusy(false));
  };
  const spoilerOf = done?.id ?? current?.id;
  const toggleSpoiler = () => {
    if (spoiler !== null) { setSpoiler(null); return; }
    if (spoilerOf) randomizerSpoiler(spoilerOf).then(setSpoiler).catch(onError);
  };
  const copy = () => { void navigator.clipboard?.writeText(seed.trim()).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500); }).catch(() => {}); };

  const row = (o: OptionName) => {
    const need = needs(o);
    const off = !!need && !opt[need];
    return (
      <label key={o} className={`rando-opt${off ? " off" : ""}`}>
        <Toggle on={opt[o]} onChange={(v) => set(o, v)} />
        <span><b>{t(`randomizer.opt.${o}.name`)}</b><small>{t(`randomizer.opt.${o}.help`)}</small></span>
      </label>
    );
  };

  return (
    <div className="page rando-page">
      <div className="rando-main">
        <p className="rando-intro">{t("randomizer.intro")}</p>
        <div className="rando-seed">
          <label htmlFor="rando-seed"><b>{t("randomizer.seed")}</b></label>
          <div className="rando-seed-line">
            <input id="rando-seed" className={`field${ok ? "" : " bad"}`} value={seed} maxLength={SEED_MAX * 2} spellCheck={false} autoComplete="off"
              aria-invalid={!ok} onChange={(e) => { setSeed(e.target.value); setDone(null); }} onKeyDown={(e) => { if (e.key === "Enter") generate(); }} />
            <Sk className="rando-dice" title={t("randomizer.dice")} onClick={() => { setSeed(randomSeed()); setDone(null); }}><span aria-hidden="true">🎲</span></Sk>
            <Sk icon="copy" title={t("randomizer.copy")} disabled={!ok} onClick={copy}>{copied ? t("randomizer.copied") : ""}</Sk>
          </div>
          <small className={ok ? "" : "bad"}>{ok ? t("randomizer.seedHelp", { max: SEED_MAX }) : t("randomizer.badSeed", { max: SEED_MAX })}</small>
        </div>
        <h3>{t("randomizer.options")}</h3>
        <div className="rando-opts">{OPTIONS.filter((o) => !isChaos(o)).map(row)}</div>
        <details className="rando-chaos">
          <summary><Icon name="bolt" /> {t("randomizer.chaos")}{OPTIONS.some((o) => isChaos(o) && opt[o]) && <Tag tone="warn" size="sm">{OPTIONS.filter((o) => isChaos(o) && opt[o]).length}</Tag>}</summary>
          <div className="warn rando-chaos-warn"><Icon name="bolt" /> {t("randomizer.chaosWarn")}</div>
          <div className="rando-opts">{OPTIONS.filter(isChaos).map(row)}</div>
        </details>
      </div>
      <aside className="rando-side">
        {current && <div className="rando-current"><Icon name="check" /> {t("randomizer.current", { seed: current.randomizer })}</div>}
        <Sk size="lg" className="rando-go" disabled={!ok || busy} onClick={generate}><span aria-hidden="true">🎲</span> {busy ? t("randomizer.generating") : t("randomizer.generate")}</Sk>
        <p className="rando-note"><Icon name="info" /> {t("randomizer.newGame")}</p>
        <p className="rando-note"><Icon name="mods" /> {t("randomizer.othersOff")}</p>
        {done && (
          <div className="rando-done" role="status">
            <b>{t("randomizer.done", { name: done.name })}</b>
            <small>{t("randomizer.changed", { players: done.changed.players ?? 0, teams: done.changed.teams ?? 0, shops: done.changed.shops ?? 0 })}</small>
          </div>
        )}
        {spoilerOf && (
          <div className="rando-spoiler">
            <Sk size="sm" icon="news" on={spoiler !== null} onClick={toggleSpoiler}>{spoiler !== null ? t("randomizer.spoilerHide") : t("randomizer.spoilerShow")}</Sk>
            <small>{t("randomizer.spoilerWarn")}</small>
            {spoiler !== null && <pre className="rando-spoiler-text" tabIndex={0} aria-label={t("randomizer.spoiler")}>{spoiler}</pre>}
          </div>
        )}
      </aside>
    </div>
  );
}
