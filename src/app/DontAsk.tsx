import { useTranslation } from "react-i18next";

/** « Don't show this message again » under the other-version question (import and play). */
export function DontAsk({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const { t } = useTranslation();
  return (
    <label className="dont-ask">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      <span>{t("saves.dontAskAgain")}</span>
    </label>
  );
}
