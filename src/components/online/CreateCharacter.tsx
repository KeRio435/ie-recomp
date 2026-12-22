import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "../ui";
import { LookPicker } from "./OnlineLook";
import type { Game } from "../../data/types";
import { DEFAULT_LOOK, onlineCreateCharacter, type OnlineCharacter } from "../../lib/cloud";
import { Said } from "../account/parts";
import { useRequest } from "../account/useRequest";

/** The first step online: a name, a team and a look. */
export function CreateCharacter({ game, looks, oneLook, onCreated }: { game: Game; looks?: number[]; oneLook: boolean; onCreated: (c: OnlineCharacter) => void }) {
  const { t } = useTranslation();
  const req = useRequest();
  const [name, setName] = useState("");
  const [team, setTeam] = useState("");
  const [look, setLook] = useState<number>(DEFAULT_LOOK);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    return req.run(async () => onCreated(await onlineCreateCharacter(game.id, name, team, oneLook ? DEFAULT_LOOK : look)));
  };
  return (
    <form className="card mp-create" onSubmit={(e) => void submit(e)}>
      <Said req={req} />
      <h2>{t("online.createCharacterTitle")}</h2>
      <p>{t("online.createCharacterDesc")}</p>
      <div className="cloud-form-row">
        <label className="cloud-field-label">
          <span>{t("online.characterName")}</span>
          <input className="field sm" required maxLength={24} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="cloud-field-label">
          <span>{t("online.teamName")}</span>
          <input className="field sm" required maxLength={24} value={team} onChange={(e) => setTeam(e.target.value)} />
        </label>
      </div>
      {oneLook ? (
        <p className="cloud-muted">{t("online.ie2.oneLook")}</p>
      ) : (
        <div className="mp-look">
          <span className="cloud-field-label"><span>{t("online.look.title")}</span></span>
          <LookPicker value={look} looks={looks} disabled={req.busy} onPick={setLook} />
          <p className="cloud-muted">{t("online.look.hint")}</p>
        </div>
      )}
      <div>
        <Sk size="lg" on icon="jersey" type="submit" disabled={req.busy || !name.trim() || !team.trim()}>
          {t("online.createCharacterButton")}
        </Sk>
      </div>
    </form>
  );
}
