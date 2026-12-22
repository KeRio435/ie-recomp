// The made-to-measure online character (roadmap 5.2): head, outfit and colours picked one by one.
// Every picture is drawn by the launcher from the player's own cartridge (src-tauri/src/avatar.rs):
// the launcher holds no game art. Without a prepared cartridge, a neutral silhouette stands in.
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sk } from "../ui";
import {
  avatarCatalog, avatarPreview, avatarInRange, bgr555ToHex, hexToBgr555,
  type AvatarCatalog, type AvatarPreview, type OnlineAvatar,
} from "../../lib/cloud";

type ColourKey = "hair" | "skin" | "kit1" | "kit2";
const COLOUR_KEYS: ColourKey[] = ["hair", "skin", "kit1", "kit2"];

/** Ready-made colours (#rrggbb, stored as BGR555). */
const SWATCHES: Record<ColourKey, string[]> = {
  hair: ["#202020", "#5a3a22", "#8a5a30", "#e8c860", "#d05828", "#3058c0", "#f070b0", "#f0f0f0", "#40a060", "#8040c0"], // style-ok: a character colour
  skin: ["#fce0c8", "#f8c8a0", "#e0a070", "#b87848", "#8a5030", "#5a3420"], // style-ok: a character colour
  kit1: ["#f8d800", "#2050c0", "#d02020", "#f0f0f0", "#202020", "#20a040", "#f08020", "#8040c0", "#40c0e0", "#e060a0"], // style-ok: a character colour
  kit2: ["#f8d800", "#2050c0", "#d02020", "#f0f0f0", "#202020", "#20a040", "#f08020", "#8040c0", "#40c0e0", "#e060a0"], // style-ok: a character colour
};

/** How many thumbnails a grid shows before « Show more ». */
const PAGE = 96;

/** The catalog of each cartridge, read once per launch. */
const catalogs = new Map<string, Promise<AvatarCatalog | null>>();
function loadCatalog(cartridge: string) {
  let p = catalogs.get(cartridge);
  if (!p) {
    p = avatarCatalog(cartridge).catch(() => null);
    catalogs.set(cartridge, p);
  }
  return p;
}

/** The catalog of `cartridge`: undefined while reading, null without a cartridge. */
export function useAvatarCatalog(cartridge: string) {
  const [catalog, setCatalog] = useState<AvatarCatalog | null | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    setCatalog(undefined);
    void loadCatalog(cartridge).then((c) => { if (alive) setCatalog(c); });
    return () => { alive = false; };
  }, [cartridge]);
  return catalog;
}

/** The pictures of `avatar`, redrawn shortly after each change; null when it cannot be drawn. */
function useAvatarPreview(cartridge: string, avatar: OnlineAvatar | null, enabled: boolean) {
  const [preview, setPreview] = useState<AvatarPreview | null | undefined>(undefined);
  const key = avatar ? JSON.stringify(avatar) : "";
  useEffect(() => {
    if (!enabled || !avatar) { setPreview(null); return; }
    let alive = true;
    const id = window.setTimeout(() => {
      void avatarPreview(cartridge, avatar).then((p) => { if (alive) setPreview(p); }).catch(() => { if (alive) setPreview(null); });
    }, 120);
    return () => { alive = false; window.clearTimeout(id); };
  }, [cartridge, key, enabled]);
  return preview;
}

/** A neutral figure, drawn when the cartridge cannot be read (no game art). */
export function AvatarSilhouette({ size = 128 }: { size?: number }) {
  return (
    <svg className="avatar-silhouette" width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      <ellipse cx="16" cy="30" rx="8" ry="1.6" fill="var(--well)" />
      <circle cx="16" cy="9" r="5.5" fill="var(--faint)" />
      <path d="M8 26 V18 a8 6 0 0 1 16 0 V26 Z" fill="var(--faint)" opacity=".8" />
      <rect x="11" y="25" width="4" height="4.5" rx="1" fill="var(--faint)" opacity=".6" />
      <rect x="17" y="25" width="4" height="4.5" rx="1" fill="var(--faint)" opacity=".6" />
    </svg>
  );
}

/** One 32x32 cell of a catalog sheet, enlarged twice. */
function Cell({ sheet, index, columns, label, on, onClick }: {
  sheet: string; index: number; columns: number; label: string; on: boolean; onClick: () => void;
}) {
  const x = (index % columns) * 64;
  const y = Math.floor(index / columns) * 64;
  return (
    <button type="button" className={`avatar-cell${on ? " on" : ""}`} title={label} aria-label={label} aria-pressed={on} onClick={onClick}>
      <span style={{ backgroundImage: `url(${sheet})`, backgroundPosition: `-${x}px -${y}px`, backgroundSize: `${columns * 64}px auto` }} />
    </button>
  );
}

/** The picture of an avatar, turnable, walking or standing. */
function AvatarStage({ preview, onTurn }: { preview: AvatarPreview | null | undefined; onTurn?: boolean }) {
  const { t } = useTranslation();
  const [facing, setFacing] = useState(4);
  const [walking, setWalking] = useState(false);
  const [frame, setFrame] = useState(0);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    window.clearTimeout(timer.current);
    if (!walking || !preview || preview.walking.length === 0) { setFrame(0); return; }
    const n = preview.walking.length;
    const step = (i: number) => {
      setFrame(i);
      timer.current = window.setTimeout(() => step((i + 1) % n), Math.max(50, (preview.walking_lengths[i] ?? 8) * 1000 / 60));
    };
    step(0);
    return () => window.clearTimeout(timer.current);
  }, [walking, preview]);
  const src = preview ? (walking && preview.walking.length ? preview.walking[frame % preview.walking.length] : preview.standing[facing]) : null;
  return (
    <div className="avatar-stage">
      <div className="avatar-picture">
        {src ? <img src={src} width={128} height={128} alt="" /> : <AvatarSilhouette />}
      </div>
      {onTurn !== false && preview && (
        <div className="avatar-stage-actions">
          <Sk size="sm" title={t("online.avatar.turnLeft")} disabled={walking} onClick={() => setFacing((f) => (f + 7) % 8)}>◀</Sk>
          <Sk size="sm" on={walking} onClick={() => setWalking((w) => !w)}>{walking ? t("online.avatar.stand") : t("online.avatar.walk")}</Sk>
          <Sk size="sm" title={t("online.avatar.turnRight")} disabled={walking} onClick={() => setFacing((f) => (f + 1) % 8)}>▶</Sk>
        </div>
      )}
    </div>
  );
}

/** The character as others see it: the avatar when there is one, else a silhouette. */
export function AvatarBadge({ cartridge, avatar }: { cartridge: string; avatar: OnlineAvatar | null | undefined }) {
  const preview = useAvatarPreview(cartridge, avatar ?? null, Boolean(avatar));
  return <AvatarStage preview={preview} onTurn={Boolean(avatar)} />;
}

/** The editor. `value`: the saved avatar (null: none yet, it starts from the look's character). */
export function AvatarEditor({ cartridge, look, value, busy, onSave, onRemove, onCancel }: {
  cartridge: string;
  look: number;
  value: OnlineAvatar | null | undefined;
  busy?: boolean;
  onSave: (a: OnlineAvatar) => void;
  onRemove?: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const catalog = useAvatarCatalog(cartridge);
  const [draft, setDraft] = useState<OnlineAvatar | null>(value ?? null);
  const [tab, setTab] = useState<"head" | "outfit" | "colours">("head");
  const [query, setQuery] = useState("");
  const [shown, setShown] = useState(PAGE);
  // Without a saved avatar, start from the look's own character.
  useEffect(() => {
    if (draft || !catalog) return;
    const fromLook = catalog.looks.find((l) => l.look === look) ?? catalog.looks[0];
    if (fromLook) setDraft({ ...fromLook.avatar });
  }, [catalog, draft, look]);
  const preview = useAvatarPreview(cartridge, draft, Boolean(catalog));

  const heads = useMemo(() => {
    if (!catalog) return [];
    const q = query.trim().toLowerCase();
    return catalog.heads.map((h, i) => ({ ...h, index: i })).filter((h) => !q || h.name.toLowerCase().includes(q));
  }, [catalog, query]);
  const head = catalog?.heads.find((h) => h.head === draft?.head);
  const outfit = catalog?.outfits.find((o) => o.outfit === draft?.outfit);

  const set = (patch: Partial<OnlineAvatar>) => setDraft((d) => (d ? { ...d, ...patch } : d));
  const setColour = (k: ColourKey, c: number | undefined) => setDraft((d) => {
    if (!d) return d;
    const next = { ...d };
    if (c === undefined) delete next[k]; else next[k] = c;
    return next;
  });

  if (catalog === undefined) {
    return <div className="avatar-editor"><AvatarStage preview={undefined} onTurn={false} /><p className="cloud-muted">{t("online.avatar.loading")}</p></div>;
  }
  if (catalog === null) {
    return (
      <div className="avatar-editor">
        <AvatarStage preview={null} onTurn={false} />
        <p className="cloud-muted">{t("online.avatar.noCartridge")}</p>
        <div className="mp-look-actions"><Sk size="sm" onClick={onCancel}>{t("online.avatar.cancel")}</Sk></div>
      </div>
    );
  }
  const changed = JSON.stringify(draft) !== JSON.stringify(value ?? null);
  const valid = Boolean(draft && avatarInRange(draft) && preview !== null);
  return (
    <div className="avatar-editor">
      <div className="avatar-layout">
        <div className="avatar-side">
          <AvatarStage preview={preview} />
          {preview === null && <p className="cloud-bar-err">{t("online.avatar.unavailable")}</p>}
        </div>
        <div className="avatar-main">
          <div className="avatar-tabs" role="tablist">
            {(["head", "outfit", "colours"] as const).map((k) => (
              <Sk key={k} size="sm" on={tab === k} onClick={() => { setTab(k); setShown(PAGE); }}>{t(`online.avatar.tabs.${k}`)}</Sk>
            ))}
          </div>

          {tab === "head" && (
            <>
              <input className="field sm avatar-search" value={query} placeholder={t("online.avatar.search")} aria-label={t("online.avatar.search")}
                onChange={(e) => { setQuery(e.target.value); setShown(PAGE); }} />
              <div className="avatar-grid">
                {heads.slice(0, shown).map((h) => (
                  <Cell key={h.head} sheet={catalog.heads_sheet} index={h.index} columns={catalog.columns} label={h.name || `#${h.head}`}
                    on={h.head === draft?.head} onClick={() => set({ head: h.head, head_palette: h.palettes[0] })} />
                ))}
              </div>
              {heads.length > shown && <Sk size="sm" onClick={() => setShown((n) => n + PAGE)}>{t("online.avatar.more")}</Sk>}
              {head && head.palettes.length > 1 && (
                <div className="avatar-row">
                  <span>{t("online.avatar.headVariant")}</span>
                  {head.palettes.map((p, i) => (
                    <Sk key={p} size="sm" on={draft?.head_palette === p} onClick={() => set({ head_palette: p })}>{i + 1}</Sk>
                  ))}
                </div>
              )}
            </>
          )}

          {tab === "outfit" && (
            <>
              <div className="avatar-grid">
                {catalog.outfits.slice(0, shown).map((o, i) => (
                  <Cell key={o.outfit} sheet={catalog.outfits_sheet} index={i} columns={catalog.columns} label={`${t("online.avatar.tabs.outfit")} ${o.outfit}`}
                    on={o.outfit === draft?.outfit}
                    onClick={() => set({ outfit: o.outfit, body_palette: 0, body_type: o.body_types.includes(draft?.body_type ?? 0) ? (draft?.body_type ?? 0) : o.body_types[0] })} />
                ))}
              </div>
              {catalog.outfits.length > shown && <Sk size="sm" onClick={() => setShown((n) => n + PAGE)}>{t("online.avatar.more")}</Sk>}
              {outfit && outfit.body_types.length > 1 && (
                <div className="avatar-row">
                  <span>{t("online.avatar.bodyType")}</span>
                  {outfit.body_types.map((b) => (
                    <Sk key={b} size="sm" on={draft?.body_type === b} onClick={() => set({ body_type: b })}>{t("online.avatar.bodyTypeN", { n: b + 1 })}</Sk>
                  ))}
                </div>
              )}
              {outfit && outfit.variants.length > 1 && (
                <div className="avatar-row">
                  <span>{t("online.avatar.outfitVariant")}</span>
                  {outfit.variants.map((p, i) => {
                    const on = (draft?.body_palette || outfit.palette) === p;
                    return <Sk key={p} size="sm" on={on} onClick={() => set({ body_palette: p === outfit.palette ? 0 : p })}>{i + 1}</Sk>;
                  })}
                </div>
              )}
            </>
          )}

          {tab === "colours" && (
            <div className="avatar-colours">
              {COLOUR_KEYS.map((k) => {
                const current = draft?.[k];
                const shownColour = current ?? preview?.colours[k] ?? null;
                return (
                  <div key={k} className="avatar-colour">
                    <span className="avatar-colour-name">{t(`online.avatar.${k}`)}</span>
                    <Sk size="sm" on={current === undefined} onClick={() => setColour(k, undefined)}>{t("online.avatar.original")}</Sk>
                    <div className="avatar-swatches">
                      {SWATCHES[k].map((hex) => {
                        const c = hexToBgr555(hex);
                        return (
                          <button key={hex} type="button" className={`avatar-swatch${current === c ? " on" : ""}`} style={{ background: hex }}
                            aria-label={hex} aria-pressed={current === c} onClick={() => setColour(k, c)} />
                        );
                      })}
                      <label className="avatar-swatch avatar-swatch-free" title={t("online.avatar.custom")}>
                        <input type="color" aria-label={t("online.avatar.custom")} value={shownColour !== null ? bgr555ToHex(shownColour) : SWATCHES.hair[0]}
                          onChange={(e) => setColour(k, hexToBgr555(e.target.value))} />
                      </label>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
      <div className="mp-look-actions">
        <Sk size="sm" on icon="check" disabled={busy || !valid || !changed} onClick={() => draft && onSave(draft)}>{t("online.avatar.save")}</Sk>
        <Sk size="sm" disabled={busy} onClick={onCancel}>{t("online.avatar.cancel")}</Sk>
        {value && onRemove && <Sk size="sm" disabled={busy} onClick={onRemove}>{t("online.avatar.remove")}</Sk>}
      </div>
      <p className="cloud-muted">{t("online.avatar.hint")}</p>
    </div>
  );
}
