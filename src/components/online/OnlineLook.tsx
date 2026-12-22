// The online character's look (roadmap 5.2): which IE1 character other players see walking on the
// map. Names only: the game draws the sprite from each player's own cartridge, the launcher holds
// no game art.
import { useTranslation } from "react-i18next";
import { Sk, Region } from "../ui";
import { ONLINE_LOOKS } from "../../lib/cloud";
import { gameOfCode, regionOfCode } from "../../data/source";
import { cartridgeLanguages } from "../../lib/format";

/** A look's name in the launcher's language (`online.looks.<id>`). */
export function useLookName() {
  const { t } = useTranslation();
  return (id: number) => t(`online.looks.${id}`, { defaultValue: t("online.looks.1") });
}

/** The looks, as slanted buttons; the chosen one is `on`. Arrow keys move between them. */
export function LookPicker({ value, looks, disabled, onPick }: {
  value: number; looks?: number[]; disabled?: boolean; onPick: (id: number) => void;
}) {
  const { t } = useTranslation();
  const name = useLookName();
  const list = (looks && looks.length ? looks : [...ONLINE_LOOKS]).filter((id) => (ONLINE_LOOKS as readonly number[]).includes(id));
  return (
    <div className="look-grid" role="group" aria-label={t("online.look.title")}>
      {list.map((id) => (
        <Sk key={id} size="sm" on={id === value} disabled={disabled} onClick={() => onPick(id)}>
          {name(id)}
        </Sk>
      ))}
    </div>
  );
}

/** A cartridge by its region and language (« FR Français »), never by its raw code. */
export function CartLabel({ code }: { code: string }) {
  if (!code) return null;
  const g = gameOfCode(code);
  return <Region code={g?.region ?? regionOfCode(code)} lang={cartridgeLanguages(g?.languages) || undefined} />;
}
