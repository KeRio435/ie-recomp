import { useTranslation } from "react-i18next";
import { Icon, LineIcon } from "../icons/Icon";
import { GameThumb } from "../lib/art";
import { win } from "../lib/backend";
import { openLink } from "../data/source";
import { Region, Tag } from "./ui";
import { cartridgeSubtitle, cartridgeTitle, isPreview } from "../lib/cartridges";
import { cartridgeLanguages, cartridgeLanguagesCompact } from "../lib/format";
import type { Game } from "../data/types";
import { AccountBadge } from "./AccountCloud";
import { ModeSwitch } from "./Nav";
import type { LauncherMode } from "../data/source";

type Props = {
  game: Game;
  /** No cartridge given yet: "No game yet" instead of the version picked by default. */
  noGame?: boolean;
  langName: string; menu: string | null; hasUpdate: boolean; music: boolean;
  onMenu: (m: "game" | "lang") => void; onUpdate: () => void; onMusic: () => void; onSearch: () => void;
  /** The side shown, and the switch between Solo and Multiplayer (absent: no online server). */
  mode?: LauncherMode; onMode?: (m: LauncherMode) => void;
};

/** The bar moves the window from anywhere that is not a button (logo and text included);
 *  a double click maximizes it. */
function dragWindow(e: React.MouseEvent) {
  if (e.button !== 0 || (e.target as HTMLElement).closest("button, input, a")) return;
  if (e.detail === 2) win.toggleMaximize();
  else win.startDragging();
}

/** Top bar: name, game, search, update, Discord, music, language, window. */
export function TitleBar({ game, noGame = false, langName, menu, hasUpdate, music, onMenu, onUpdate, onMusic, onSearch, mode = "solo", onMode }: Props) {
  const { t } = useTranslation();
  const fullLangs = cartridgeLanguages(game.languages);
  const regionTitle = [t(`regions.${game.region}`, { defaultValue: game.region }), fullLangs].filter(Boolean).join(" · ");
  const title = cartridgeTitle(game, "short", t);
  const sub = cartridgeSubtitle(t, game);
  const preview = isPreview(game);
  const buttonTip = noGame
    ? t("games.none")
    : [cartridgeTitle(game, "full", t), sub, regionTitle, preview ? t("games.preview") : ""].filter(Boolean).join(" · ");
  return (
    <header className="tbar" onMouseDown={dragWindow}>
      <div className="brand">IE <span>RECOMP</span></div>
      {onMode && <ModeSwitch mode={mode} onMode={onMode} />}
      <button className={`sk gsel${menu === "game" ? " on" : ""}${!noGame && sub ? " has-sub" : ""}`} title={buttonTip} onClick={() => onMenu("game")}>
        {noGame ? <><i className="thumb none"><Icon name="cart" /></i><small>{t("app.game").toUpperCase()}</small>{t("games.none")} <LineIcon name="down" /></>
          : <><GameThumb game={game} className="thumb" /><small>{t("app.game").toUpperCase()}</small>
            <span className="gsel-tx"><span className="gsel-main">{title}</span>{sub && <span className="gsel-sub">{sub}</span>}</span>
            <Region code={game.region} title={regionTitle} lang={cartridgeLanguagesCompact(game.languages)} />
            {preview && <Tag tone="preview" title={t("games.previewHint")}>{t("games.preview")}</Tag>}
            <LineIcon name="down" /></>}
      </button>
      <button className="sk search" onClick={onSearch}><LineIcon name="search" /> {t("app.search")}<i className="key">{t("keys.ctrlK")}</i></button>
      <button className={`sk icb${hasUpdate ? " has-update" : ""}`} title={t("app.update")} onClick={onUpdate}><Icon name="refresh" /></button>
      <button className="sk icb discord" title={t("app.discord")} onClick={() => { openLink("discord").catch(() => {}); }}><Icon name="discord" /></button>
      <button className={`sk icb${music ? "" : " muted"}${menu === "music" ? " on" : ""}`} title={t("app.music")} aria-expanded={menu === "music"} onClick={onMusic}><Icon name="music" /></button>
      {mode === "solo" && <AccountBadge game={game} />}
      <button className={`sk gsel${menu === "lang" ? " on" : ""}`} style={{ padding: "0 12px" }} onClick={() => onMenu("lang")}>
        <Icon name="globe" /><small>{t("app.language").toUpperCase()}</small>{langName} <LineIcon name="down" />
      </button>
      <div className="wc">
        <button title={t("app.minimize")} onClick={win.minimize}><LineIcon name="min" /></button>
        <button title={t("app.maximize")} onClick={win.toggleMaximize}><LineIcon name="max" /></button>
        <button className="close" title={t("app.close")} onClick={win.close}><LineIcon name="x" /></button>
      </div>
    </header>
  );
}
