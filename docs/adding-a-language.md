# Adding a language to the launcher

This guide is for you if you want to translate the launcher into your language. **No need to know how to program.** All you need is a text editor (Notepad is enough; [VS Code](https://code.visualstudio.com) is more comfortable).

> This guide translates **the launcher** (the menus, the buttons). The game itself stays in the cartridge's language.

## 1. Copy the English file

The translations are in `src/i18n/locales/`. There is one file per language:

```
src/i18n/locales/
  en.json   ← English, the reference
  fr.json   ← French
  it.json   ← Italian
  ja.json   ← Japanese
```

English, French, Italian and Japanese are the project's **full languages**: every language of a supported cartridge is one (the Italian and Japanese *Inazuma Eleven*), so their catalogs cover every sentence and `npm test` fails if one is missing. The Italian and Japanese translations are new: if you speak one of them natively, corrections are very welcome (an issue or a pull request that changes `it.json` or `ja.json`, or `docs/lang/README.it.md`, `README.ja.md` and the guides).

Copy `en.json` and rename the copy with your **language code** (two lowercase letters):

| Language | File |
|---|---|
| Spanish | `es.json` |
| German | `de.json` |
| Portuguese (Brazil) | `pt-BR.json` |

That is all it takes to register it: the launcher finds the file on its own, and your language appears in the **Language** menu with its name written in your language.

## 2. Translate

The file looks like this:

```json
"home": {
  "continue": "Continue",
  "lastPlayed": "Last played · {{when}}"
}
```

**Only translate the text to the right of the colon.** On the left is the *key*: the launcher uses it to find the sentence, and it must never change.

```json
"home": {
  "continue": "Continuar",
  "lastPlayed": "Última partida · {{when}}"
}
```

### The words between `{{ }}`

`{{when}}`, `{{count}}`, `{{player}}`… are replaced by a value when the launcher shows the text ("2 h ago", "3", "Mark"). **Keep them exactly as they are**, without translating them. You may move them within the sentence if your language needs it.

### Plurals: `_one` and `_other`

Some keys exist in two versions:

```json
"count_one": "{{count}} save · {{game}}",
"count_other": "{{count}} saves · {{game}}"
```

- `_one`: for 1 ("1 save");
- `_other`: for the other numbers ("3 saves").

Some languages have other forms (`_few`, `_many` in Polish or Russian, for example). You may add them: the list of forms for each language is on [i18next's plurals page](https://www.i18next.com/translation-function/plurals). Others have fewer: Japanese uses `_other` only (`ja.json` has no `_one` keys).

### Error messages

The `errors` section holds the messages shown when something goes wrong (a file that cannot be copied, a cartridge that is not recognised…). `{{detail}}` is the system's own explanation: it is shown as is, in the system's language.

### If you do not know how to translate a sentence

Simply delete its line. The launcher will show the sentence in English instead, and the check (step 3) will remind you of it. An incomplete translation can be sent: it appears in the menu with its percentage ("Community · 86 %").

### A few tips

- Keep the straight quotes `"` around the texts. Inside a text, prefer the typographic apostrophe `’` and your language's quotation marks (« », “ ”…).
- Keep the commas at the end of the lines, as in the English file.
- The texts are short because the buttons are small: try to stay close to the English length.

## 3. Check

If you have installed [Node.js](https://nodejs.org), run in the launcher's folder:

```bash
npm run check-i18n
```

You get the progress of each language and the list of problems:

```
es.json     86 %  (148/172)
  ⚠ missing: mods.examples.wide.long
  ✗ different variables: home.lastPlayed (English: when)
```

- **⚠ missing**: the sentence will show in English. This does not block anything.
- **✗ extra**: a key that does not exist in English (often a typo in the key).
- **✗ different variables**: a `{{ }}` was translated, removed or copied wrongly.

The ✗ errors must be fixed before sending.

To see your translation in the launcher: `npm install`, then `npm run dev`, then choose your language in the **Language** menu.

Without Node.js, no problem: send your file, and the check will be done for you.

## 4. Send

- With GitHub: open a *pull request* that adds your file `src/i18n/locales/xx.json`.
- Without GitHub: send your file to the project maintainers.

Thank you for your translation!

## German and Spanish: the next languages

German and Spanish are the next candidates: *Inazuma Eleven* cartridges exist in both (`BEED`, `BEES`, `YEED`, `YEES`…), and the launcher already names their regions ("Germany", "Spain"). They have no catalog yet. To add one:

1. **The launcher's text**: `de.json` or `es.json` as above. It shows in the Language menu with its percentage at once, and becomes a full language once complete and checked (step 4).
2. **The release notes**: `src/i18n/notes/de.md` (or `es.md`), with at least the section of the current version (`npm test` checks every file of that folder has it). Older versions may stay in English.
3. **The docs**: `docs/lang/README.de.md`, `docs/player-guide.de.md` and `docs/faq.de.md`, linked from the language line at the top of `README.md` and of the other translations.
4. **A full language**: add its code to `fullLanguages` in `src/i18n/index.ts` (so `npm test` enforces 100 % key coverage) and its name to the Languages section of the READMEs.
5. **Its cartridges**: a German or Spanish cartridge is a new region of the game (`cartridge::BUILTIN`, or the kit's `dumps.json`), with the engine's game config; the launcher's side is described in [development.md](development.md#player-file-names).

The game's pause menu has its own languages, in the engine (English, French, Italian and Japanese from the game kit that adds the last two; `gameLanguages` in `src/i18n/index.ts` and `ui.language` in `src-tauri/src/game_settings.rs` list those the launcher writes). A new language goes there too once the engine has it; an engine without it shows its menu in English.

## For developers

- Library: [i18next](https://www.i18next.com) with [react-i18next](https://react.i18next.com); configuration in `src/i18n/index.ts`.
- Reference and default language: English (`fallbackLng: "en"`). At first start (when no saved choice exists in `localStorage`), the launcher defaults strictly to `"en"`; the player's choice is kept in `localStorage`.
- The files in `locales/` are loaded automatically (`import.meta.glob`): nothing to declare in the code.
- A new sentence: add the key to `en.json` **and** every full language (`fr.json`, `it.json`, `ja.json`), then use `t("section.key")` in the component. The keys (and the names of the `{{ }}`) are in English, grouped by screen (`home.*`, `saves.*`…), and do not depend on the text.
- Errors from the Rust side: `src-tauri/src/error.rs` lists each code with its English text (`fail("mods.notAMod")`); the interface shows `errors.<code>` through `errorText` (`src/lib/errors.ts`). A new code goes in `error.rs`, `en.json` and the full languages' files (a Rust test checks that `error.rs` and `en.json` agree).
- `npm test` runs the translation check: an extra key or a different variable makes the tests fail.
