# Translate the launcher

You can translate the launcher into your language, or improve a translation, **without programming**. A text editor is enough (Notepad works).

This covers the launcher: its pages, buttons and messages. The game's pause menu is another file, in the engine: [translate the pause menu](https://github.com/NassCT/ie-recomp-engine/blob/dev/docs/development/ADDING_A_LANGUAGE.md). The game's own dialogue stays in the cartridge's language.

## How it works

- Each language is one file in [`src/i18n/locales/`](../src/i18n/locales): `en.json` is the English original, `pl.json` is Polish, `pt-BR.json` is Brazilian Portuguese…
- **Your file does not have to be complete.** A text you leave out shows in English, so a new version of the launcher never waits for a translation.
- Your language appears in the Language menu as a community language. You are named in Settings › About, with its percentage.

English, French, Italian, Japanese, Spanish and German are the project's own languages: we keep them complete. Corrections to them are welcome too.

## Add a language

1. Copy `en.json` and name the copy after your [language code](https://en.wikipedia.org/wiki/List_of_ISO_639_language_codes): `nl.json`, `ko.json`, `pt-BR.json`…
2. Put your GitHub name at the top of the file, right after the first `{`:

   ```json
   "_meta": { "authors": ["your-github-name"] },
   ```

3. Translate the text on the **right** of each colon. Never change the left side.

   ```json
   "continue": "Continue",      →      "continue": "Kontynuuj",
   ```

4. Delete the lines you have not translated, so that they are not counted as done.

That file is all there is to add.

## Rules for the texts

- **Words between `{{ }}`** (`{{count}}`, `{{name}}`…) are replaced by a value. Keep them exactly as they are; you may move them in the sentence. A text where one is missing or renamed shows in English.
- **Plurals**: `_one` is for 1, `_other` for the rest. If your language has more forms, add them: Polish uses `_one`, `_few`, `_many` and `_other` ([list of forms](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html)). A form you leave out uses your `_other` text.
- **Length**: buttons are small, so stay close to the length of the English.
- **Commas and quotes**: keep the straight quotes `"` around each text and the comma at the end of the line. The last line before a `}` has no comma. Inside a text, use your language's own quotation marks.

## Update a language

After a new version, some texts are missing and some have a new English text. With [Node.js](https://nodejs.org) 22.18 or later, this lists both, with the English beside yours:

```bash
npm run check-i18n -- pl
```

Without Node.js, ask for the list in an issue or on [Discord](https://discord.gg/wWQhqh8KJU). Change your file, then send it. If you worked on a file someone else started, add your name to `authors`.

## Send it

On GitHub, open the folder [`src/i18n/locales`](https://github.com/NassCT/ie-recomp/tree/dev/src/i18n/locales) on the `dev` branch, then **Add file › Upload files**: GitHub makes the pull request for you. You can also attach the file to an issue. Send only your language's file, nothing else is needed.

To see your translation first: `npm install`, `npm run dev`, then choose your language in the Language menu.

Thank you!

## For the maintainers

- **After merging a translation**: `npm run i18n:record -- pl`, and commit `src/i18n/sources/pl.json`. It keeps a fingerprint of the English each text was translated from; that is how a changed English text is noticed. If the translation was made from an older English: `npm run i18n:record -- pl --from <commit>`. If a translation is still right after a change of the English: `npm run i18n:record -- pl <key>`.
- **At each version**: nothing to do. `npm test` prints one line per community language and never fails because of one, except for a file that is not valid JSON.
- **A new text**: add it to `en.json` and to the project's five other languages, never to the community's.
- **The pause menu** is in the engine, with its own community languages (`runtime/ui/lang/pt-BR.tsv`). The launcher sends it its language as it is: the menu shows in English what it lacks, or everything when it has no file for that language. Nothing to change here.
- **Making a language one of the project's own**: complete its file, then add its release notes (`src/i18n/notes/`), its README, player guide and FAQ, its pause menu in the engine (`LANGUAGES` in its `tools/ui_lang.py`), and its code to `fullLanguages` in `src/i18n/index.ts`.
- `src/i18n/catalog.ts` reads the files, for the launcher and for the check. The errors of the Rust side are the `errors` section; `src-tauri/src/error.rs` and `en.json` must agree.
