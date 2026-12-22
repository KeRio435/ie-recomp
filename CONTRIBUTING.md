# Contributing to IE Recomp

Thank you for helping. There are several ways to take part, and most need no programming.

## Report a bug

[Open an issue](https://github.com/NassCT/ie-recomp/issues/new) and say:

- what you were doing, and where in the game (chapter, place, match);
- what you expected, and what happened instead;
- your system (Windows 10 or 11, Linux, macOS) and the launcher and game versions (Settings, About);
- if you can, a screenshot, and the log of the game (Settings, Folders, `logs/`).

Look first at the [troubleshooting](docs/player-guide.md#troubleshooting): many problems have a quick fix.

## Translate the launcher

Anyone can add a language, without programming: see [Translate the launcher](docs/adding-a-language.md).

## Change the code

1. Read [Development](docs/development.md): how to run the launcher and check it.
2. Make one change per pull request, small enough to review.
3. Run `npm test` and `cd src-tauri && cargo test --lib` before you open it.
4. Describe what changes for the player, with a screenshot when the window changes.

## One firm rule: no game data

Never add a ROM (`.nds`), a save (`.sav`, `.dsv`), a file extracted from the game, or a picture or recording of the game to this repository, not even with `git add -f`. The game is built on each player's PC from their own cartridge, and must stay that way.

## Be kind

Be respectful and patient with everyone. Players of every level are welcome here.
