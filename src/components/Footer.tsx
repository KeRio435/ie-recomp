import { useTranslation } from "react-i18next";
import { Icon, LineIcon } from "../icons/Icon";
import { Glyph, type Button } from "../icons/Glyph";
import { inTauri } from "../lib/backend";
import { usePadStyle } from "../lib/pad";
import { Tag } from "./ui";

export type Hint = Button;

/** Help line: the useful keys on the page, the bug report, and the version ready to install. */
export function Footer({ hints, update, onNews, onReport }: { hints: [Hint, string][]; update?: string; onNews: () => void; onReport: () => void }) {
  const { t } = useTranslation();
  const style = usePadStyle();
  return (
    <footer className="foot">
      {hints.map(([k, label]) => <span key={label}><Glyph b={k} style={style} /> {t(label)}</span>)}
      {!inTauri && <span className="foot-preview"><Tag tone="warn">{t("app.preview")}</Tag></span>}
      <button className="report-bug" title={t("report.title")} onClick={onReport}><Icon name="bug" /> {t("report.short")}</button>
      {update && <button className="news" onClick={onNews}><span><Icon name="refresh" /> {t("hints.versionReady", { version: update })} <LineIcon name="chev" /></span></button>}
    </footer>
  );
}
