# FAQ

<sub><b>English</b> · <a href="faq.fr.md">Français</a> · <a href="faq.it.md">Italiano</a> · <a href="faq.ja.md">日本語</a> · <a href="faq.es.md">Español</a> · <a href="faq.de.md">Deutsch</a></sub>

### Is it an emulator?
No. The game's code is translated once into code for your PC (static recompilation), then built on your computer. Only the parts of the DS the game talks to (screens, sound, touch screen, saves) are rebuilt in the engine.

### Is it free? Do I need an account?
Free, with no account. Nothing is sent anywhere, apart from what Discord shows on your profile while its app is open.

### Where do I get the game?
From your own cartridge: IE Recomp provides no game data and never downloads the game. You need the `.nds` file of a supported cartridge (see the next question), made from a cartridge you own.

### Which versions work?
Playable from start to finish: the French *Inazuma Eleven 2* (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) and the French *Inazuma Eleven* (`YEEF`), story and post-game. Playable and tested (the same program, checked with a save: loading, walking around, menus, saving): the European *Inazuma Eleven 2: Firestorm* and *Blizzard* (`BEEP`, `BEBP`) and the European and Italian *Inazuma Eleven* (`YEEP`, `YEEI`). The Japanese *Inazuma Eleven* (`YEEJ`) is recognised but not supported yet. The launcher checks the file and tells you which game and region it is. Progress of each version: the README's [Status](../README.md#status). *Inazuma Eleven 3* (3DS) is started; other games come later.

### In which languages is the launcher?
English, French, Italian, Japanese, Spanish and German: at first start it opens in English, and Settings › Language changes it. The Italian, Japanese, Spanish and German translations welcome corrections from native speakers.

### Can I keep my save from the DS or an emulator?
Yes: import your `.sav` in the Saves tab (or on the home screen). The launcher keeps a backup of your saves before each game.

### My savestates stopped working after an update.
Savestates only work with the version of the game that made them. Your in-game save is never affected: load it and save again in the game. Use savestates as a convenience, not as your only save.

### Windows says "Windows protected your PC".
The installer is not signed yet. Click "More info", then "Run anyway".

### The game is slow.
Lower the 3D resolution first (the game's pause menu, Display): ×2 is the default; ×4 and above need a processor with several cores.

### Does it work on Linux or macOS?
Yes, both are tested. Linux: AppImage or tar.xz on the releases page, with the system's C++ compiler (tested on Fedora): see [On Linux](player-guide.md#on-linux). macOS: the .dmg on the releases page (macOS 11 or later), tested on Apple silicon; Intel Macs should work too: see [On Mac](player-guide.md#on-a-mac). Android: no public version for now.

### Will there be an iOS version (iPhone / iPad)?
Not on the App Store: Apple's rules prevent static recompilation without distributing game code (which IE Recomp never does). An iOS version will only be considered via sideloading, after Android and *Inazuma Eleven 3* (3DS).

### How do I report a bug?
[Open an issue](https://github.com/NassCT/ie-recomp/issues/new) or ask on [Discord](https://discord.gg/wWQhqh8KJU). See [Contributing](../CONTRIBUTING.md#report-a-bug) for what to include.
