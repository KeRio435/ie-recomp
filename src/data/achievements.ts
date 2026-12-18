// The achievements, computed from a save's summary (IE2's 23, IE1's 22) or combined from the 3DS
// engine's saves/<stem>/achievements.json and verified ina3*_save.dat metadata (IE3's 20).
// Same rules as the engines' config/*/achievements/achievements.json (roadmap 2.1.e, 6.2.f & 7.1):
// if those files change, change these lists too.
// IE1 has the same rules as IE2 except "story finished": its save has no such mark.
import type { Achievement, Save } from "./types";

type Field = "saved" | "chapter" | "finished" | "level" | "members" | "play_hours" | "unlocked";
interface Rule { id: string; icon: Achievement["icon"]; field: Field; value?: number }

const ie2: Rule[] = [
  { id: "first_save", icon: "save", field: "saved" },
  ...[2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => ({ id: `chapter_${String(n).padStart(2, "0")}`, icon: "flag" as const, field: "chapter" as const, value: n })),
  { id: "story_finished", icon: "trophy", field: "finished" },
  ...[10, 25, 50, 75, 99].map((n) => ({ id: `level_${n}`, icon: "bolt" as const, field: "level" as const, value: n })),
  ...[16, 30, 50, 100].map((n) => ({ id: `members_${n}`, icon: "jersey" as const, field: "members" as const, value: n })),
  ...[10, 50, 100].map((n) => ({ id: `play_${n}h`, icon: "clock" as const, field: "play_hours" as const, value: n })),
];

const ie1: Rule[] = ie2.filter((r) => r.id !== "story_finished");

const ie3: Rule[] = [
  { id: "first_launch", icon: "ball", field: "unlocked" },
  { id: "kickoff_story", icon: "flag", field: "unlocked" },
  { id: "first_save", icon: "save", field: "unlocked" },
  { id: "first_4v4_win", icon: "ball", field: "unlocked" },
  { id: "first_11v11_win", icon: "trophy", field: "unlocked" },
  ...[2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => ({ id: `chapter_${String(n).padStart(2, "0")}`, icon: "flag" as const, field: "chapter" as const, value: n })),
  { id: "story_finished", icon: "trophy", field: "finished" },
  { id: "widescreen_match", icon: "monitor", field: "unlocked" },
  { id: "second_window_pro", icon: "monitor", field: "unlocked" },
  { id: "speed_runner", icon: "bolt", field: "unlocked" },
  { id: "photographer", icon: "image", field: "unlocked" },
  { id: "benchmarker", icon: "medal", field: "unlocked" },
];

/** The rules of a game ("ie2", "ie1", "ie3"; none: IE2). */
export const rulesFor = (game?: string): Rule[] => (game === "ie3" ? ie3 : game === "ie1" ? ie1 : ie2);

function current(save: Save | undefined, rule: Rule): number {
  if (!save) return 0;
  if (save.unlockedAchievements?.includes(rule.id)) return rule.value ?? 1;
  switch (rule.field) {
    case "saved": return 1;
    case "finished": return save.finished ? 1 : 0;
    case "chapter": return save.finished ? 10 : save.chapter;
    case "level": return save.level;
    case "members": return save.members;
    case "play_hours": return save.playMinutes / 60;
    case "unlocked": return 0;
  }
}

/** Progress of each achievement: 1 unlocked, between 0 and 1 in progress, 0 locked. */
export function achievementsFor(save?: Save, game?: string): Achievement[] {
  return rulesFor(game).map((r) => {
    const v = current(save, r);
    const target = r.value ?? 1;
    // A chapter is reached or not: no "in progress" bar for the chapters, ending, or 3DS unlocks.
    const partial = r.field === "level" || r.field === "members" || r.field === "play_hours";
    const progress = v >= target ? 1 : partial ? Math.max(0, v / target) : 0;
    return { id: r.id, icon: r.icon, progress };
  });
}

export const unlockedCount = (save?: Save, game?: string) => achievementsFor(save, game).filter((a) => a.progress >= 1).length;
