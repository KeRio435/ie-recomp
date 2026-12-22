// What the search (Ctrl K) can reach: actions, pages, settings, saves, mods, languages, cartridges.
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { SearchItem } from "../components/Search";
import { pageLabel, pagesOf, type PageId } from "../components/Nav";
import { gameName, openFolder, type LauncherMode } from "../data/source";
import type { Game, Language, Mod, Save } from "../data/types";
import { setLanguage } from "../i18n";
import { cartridgeSearchText, cartridgeSubtitle, cartridgeTitle, families, family, is3ds, isPreview, regionInUse, regionKey, sideOf, type AddFor } from "../lib/cartridges";
import { cartridgeLanguages, saveName } from "../lib/format";
import { multiOnlySettings, searchableSettings, soloOnlySettings } from "../pages/settings/sections";

export interface SearchContext {
  mode: LauncherMode; online: boolean; game: Game; games: Game[]; saves: Save[] | null; mods: Mod[]; langs: Language[];
  /** Changes when starting the game would do something else (preparation, game running). */
  canStart: string;
  go: (page: PageId) => void; goSettings: (section: string) => void;
  play: () => void; newGame: () => void; importSave: () => void; installMod: () => void; openNews: () => void;
  setMode: (m: LauncherMode) => void; pickSave: (id: string) => void; pickGame: (id: string) => void; addCartridge: (what: AddFor) => void;
}

export function useSearchItems(c: SearchContext): SearchItem[] {
  const { t } = useTranslation();
  const { mode, online, game, games, saves, mods, langs, canStart } = c;
  const ctr = is3ds(game);
  const versionLabel = (v: Game) => [gameName(t, v), v.region, cartridgeLanguages(v.languages)].filter(Boolean).join(" · ");
  /** The Solo side's own actions (saves, mods, screenshots): never shown on the Multiplayer side. */
  const soloSearch = (): SearchItem[] => {
    const g = (k: string) => t(`search.groups.${k}`);
    return [
      ...(!ctr && saves?.length ? [{ id: "action:newGame", group: g("actions"), label: t("home.newFile"), icon: "ball", run: () => c.newGame() } as SearchItem] : []),
      { id: "action:importSave", group: g("actions"), label: t("search.importSave"), icon: "import", run: c.importSave },
      { id: "action:installMod", group: g("actions"), label: t("search.installMod"), icon: "mods", run: () => { c.go("mods"); c.installMod(); } },
      { id: "action:shots", group: g("actions"), label: t("search.openShots"), icon: "image", run: () => void openFolder("shots") },
      { id: "action:data", group: g("actions"), label: t("search.openData"), icon: "folder", run: () => void openFolder("data") },
    ];
  };
  // What the search can reach: actions, pages, settings, saves, mods, languages.
  return useMemo((): SearchItem[] => {
    const g = (k: string) => t(`search.groups.${k}`);
    const solo = mode === "solo";
    return [
      solo ? { id: "action:play", group: g("actions"), label: t("search.play"), icon: "ball", run: () => { c.go("home"); c.play(); } } as SearchItem
        : { id: "action:playOnline", group: g("actions"), label: t("multi.play.search"), icon: "bolt", run: () => c.go("online") } as SearchItem,
      ...(online ? [{ id: "action:mode", group: g("actions"), label: t(solo ? "multi.switch.toMulti" : "multi.switch.toSolo"), icon: "globe", run: () => c.setMode(solo ? "multi" : "solo") } as SearchItem] : []),
      ...(solo ? soloSearch() : []),
      { id: "action:updates", group: g("actions"), label: t("search.updates"), icon: "refresh", run: () => c.openNews() },
      ...pagesOf(mode).map(([id, icon]): SearchItem => ({ id: `page:${id}`, group: g("pages"), label: t(pageLabel(id, mode)), icon, run: () => c.go(id),
        // The editor is found by what it changes too ("players", "growth"…), for IE3 as for the DS games.
        keywords: id === "editor" ? (ctr ? ["players", "name", "short", "position", "element", "curve", "techniques", "items", "curves"] : ["players", "techniques", "teams", "matches", "items", "shops"]).map((k) => t(`editor.${k}`)).join(" ") : undefined })),
      ...searchableSettings.filter(([section]) => (solo ? !multiOnlySettings.includes(section) : !soloOnlySettings.includes(section))).map(([section, k, icon]): SearchItem => ({ id: `setting:${k}`, group: g("settings"), label: t(`settings.${k}.name`),
        hint: [t(`settings.sections.${section}`), t(`settings.${k}.desc`, { defaultValue: "" })].filter(Boolean).join(" · "), icon, run: () => c.goSettings(section) })),
      ...(solo ? (saves ?? []).filter((sv) => !sv.empty).map((sv): SearchItem => ({ id: `save:${sv.id}`, group: g("saves"), label: saveName(t, sv), hint: sv.id, icon: "save",
        run: () => { c.pickSave(sv.id); c.go("saves"); } })) : []),
      ...(solo ? mods.map((m): SearchItem => ({ id: `mod:${m.id}`, group: g("mods"), label: m.name,
        hint: m.description, icon: "mods", run: () => c.go("mods") })) : []),
      ...langs.map((l): SearchItem => ({ id: `lang:${l.code}`, group: g("languages"), label: l.name, icon: "globe", run: () => setLanguage(l.code) })),
      // Each game's owned cartridges across all regions (plus unowned ones of its region in use),
      // searchable by BOTH original cartridge title and UI-translated edition name, region, or code.
      ...families(games).flatMap((f): SearchItem[] => {
        const region = regionInUse(games, f);
        const shown = games.filter((v) => family(v) === f && v.supported !== false && (v.ready || regionKey(v) === region));
        return shown.map((v): SearchItem => ({
          id: `game:${v.id}`,
          group: g("games"),
          label: versionLabel(v),
          hint: [
            cartridgeSubtitle(t, v),
            cartridgeTitle(v, "full", t),
            t(`regions.${v.region}`, { defaultValue: v.region }),
            v.id,
            isPreview(v) ? t("games.preview") : "",
            t(v.ready ? "games.ready" : "games.toAdd"),
          ].filter(Boolean).join(" · "),
          keywords: cartridgeSearchText(t, v, cartridgeLanguages(v.languages)),
          icon: "cart",
          run: () => (v.ready ? c.pickGame(v.id) : c.addCartridge({ family: f, side: sideOf(v), from: v.id })),
        }));
      }),
      // One way to add a cartridge, the dialog of the game menu (any game, any region).
      { id: "action:addCartridge", group: g("games"), label: t("cartridges.title"), icon: "import", run: () => c.addCartridge({}) },
    ];
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [t, saves, mods, langs, canStart, games, mode, online]);
}
