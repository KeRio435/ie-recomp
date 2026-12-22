# Player guide

How to play **Inazuma Eleven Recomp** once it is installed (installation: see the [README](../README.md#how-to-play)). Also in [French](player-guide.fr.md), [Italian](player-guide.it.md), [Japanese](player-guide.ja.md), [Spanish](player-guide.es.md) and [German](player-guide.de.md).

## Controls

Every key and button can be changed in the launcher (Settings › Controls: click a button of the drawn DS or 3DS, then press the key or controller button to give it) or in the game's pause menu (Controls page, which in the next release shows the same interactive DS / 3DS console diagram directly in-game). Both read and write the same file (`ie2firestorm.ini`, `ie2blizzard.ini`, `ie1.ini`, etc.); the launcher writes every version's file of the game. Esc cancels the wait; a key already used by another action moves to the new one (that action gets the replaced key). The **Button icons** choice (Auto, Xbox, PlayStation, Nintendo, Keyboard) also sets the pause menu's icons; Auto switches live to the last device you used.

### Keyboard

Keys are bound by their **place** on the keyboard: the table gives the letters of a French AZERTY keyboard; on a QWERTY keyboard the same places are W A S D, Q E and Z X C V. The launcher and the pause menu show the names of your own keyboard.

| DS | Key (AZERTY) | Same place on QWERTY |
|---|---|---|
| D-pad | Z Q S D, or the arrow keys | W A S D |
| A | V | V |
| B | C | C |
| X | X | X |
| Y | W | Z |
| L | A | Q |
| R | E | E |
| Start | Enter | Enter |
| Select | Shift (left or right) or Backspace | the same |

The **left mouse button** touches the bottom screen (the stylus).

| Shortcut | Key |
|---|---|
| Pause menu (settings, quick saves, achievements) | Escape |
| Pause without the menu (press twice quickly: freeze the picture) | P |
| Fast-forward (held / toggle) | Tab / F2 |
| Auto-A, to go through messages (held / toggle) | F / F3 |
| Rewind (held) | R |
| Quick save: save / load | F5 / F9 |
| Quick save: previous / next slot (1 to 5) | F6 / F7 |
| Screenshot | F12 |
| Fullscreen | F11 |
| Swap screens | F4 |

### Controller

The buttons follow their **position**, as on a Nintendo controller: DS A = right button, B = bottom, X = top, Y = left. L and R are the shoulder buttons, Start and Select the Start and Back buttons, the D-pad and the left stick move. The **right stick** moves a stylus cursor over the bottom screen (click the left stick to hold and drag, click the right stick for a short tap; stick, **Cursor speed** and acceleration can be changed in Settings › Controls). The **right trigger** fast-forwards (held), the **left trigger** rewinds (held), the Guide (Home) button opens the pause menu.

## Regions

The game menu at the top shows one entry per game: *Inazuma Eleven*, *Inazuma Eleven 2* with Firestorm and Blizzard side by side, and (coming in the next release) *Inazuma Eleven 3* for Nintendo 3DS. Each entry shows the region and language of the cartridge you gave (`FR`, `EU · English`, `IT`, `ES`, `JP`…), recognised from the file itself. "Add a cartridge", at the bottom of the menu (choosing a version that has no cartridge yet does the same), lists the cartridges each game takes (19 retail dumps in total once the next release lands), then recognises the file you choose and files it under the right version: a European Firestorm chosen from Blizzard's half is added as Firestorm, and the launcher says so. If you gave a game in several regions, small badges (`FR`, `EU·EN`, `IT`, `ES`, `JP`, or `EU·EN/FR/DE` and `EU·EN/ES/IT` for IE3) next to its name switch between them, in the menu and on the home page. The game is then prepared on the home page, with its progress and a Cancel button, exactly as for your first cartridge; Cancel stops at once and adds nothing. Settings › Display and Controls always change the version you play.

Each region of a game is its own version: the French *Tempête de Feu* (`BEEF`), European English *Firestorm* (`BEEP`), Italian *Tempesta di Fuoco* (`BEEI`, next release) and Spanish *Tormenta de Fuego* (`BEES`, next release) can sit side by side, each with its own settings, saves, mods and pictures. Every cartridge keeps its original title in large text with the translated edition name underneath when it differs (and `Ctrl K` searches both), alongside a `Region · Language` badge (`FR`, `EU`, `IT`, `ES`, `JP`) in the title bar, on the home page and in the Saves, Gallery, Mods and Music tabs. The European cartridges of a DS game read one another's saves (the Saves tab lists them with their region); Japanese *Inazuma Eleven* (`YEEJ`, 2008 — coming in the next release in **Preview**) uses its own 3-slot save group. The Save Editor and Game Editor work across the verified European DS cartridges: French *Inazuma Eleven 2* (`BEEF`, `BEBF`) and, in the next release, all 8 European *Inazuma Eleven 2* cartridges (`BEEF`, `BEBF`, `BEEP`, `BEBP`, `BEEI`, `BEBI`, `BEES`, `BEBS`) and all 4 European *Inazuma Eleven* cartridges (`YEEF`, `YEEP`, `YEEI`, `YEES`); Japanese `YEEJ` and unverified regions stay read-only.

## Inazuma Eleven 3 (Nintendo 3DS, Europe — coming in the next release, Preview)

> **In progress**: *Inazuma Eleven 3* support is being prepared for the next release (**Preview**) and is not published yet.

The launcher prepares and launches all **6 European Nintendo 3DS editions** under a single **Inazuma Eleven 3** entry: *Inazuma Eleven 3: Team Ogre Attacks!* (`AXGP` EN/FR/DE, `AXGZ` EN/ES/IT), *Inazuma Eleven 3: Bomb Blast* (`AXBP` EN/FR/DE, `AXBZ` EN/ES/IT) and *Inazuma Eleven 3: Lightning Bolt* (`AXSP` EN/FR/DE, `AXSZ` EN/ES/IT).

- **Cartridge dump, icons, art and soundtrack**: give a decrypted `.3ds` or `.cci` dump of your own European cartridge. The launcher checks its header without loading the whole file into memory, remembers its path without duplicating the 1.6 GB dump, and locally extracts the native **48 × 48 cartridge icon**, **26 illustrations** for the home page, and the streamed **soundtrack** (Title, localized Opening and Ending) directly from your dump.
- **Preparation and play**: once the upcoming 3DS game kit is installed, the launcher builds each edition cleanly from your dump on the home page (with a Cancel button) and launches it with automatic save backups (`saves/<version>/`).
- **3DS settings and features**: Settings › Display offers 3DS-specific **3D resolution** (`Auto`, 3DS original 400 × 240 up to 1600 × 960 `×4`), **Frame rate** (`60 fps` / `30 fps`), **Texture filtering** (off by default), **Widescreen** (`Auto`, `16:9`, `16:10`, `21:9`, `Off`), **Screen layout**, **Picture-in-picture**, **Second window** mode, **Renderer** (`Auto`, Vulkan, Direct3D 11 on Windows, OpenGL and native Metal on macOS — Auto picks Vulkan or Metal; Direct3D 12 is not used on 3DS) and an integrated **3D benchmark** in the pause menu; Settings › Launcher picks the **Console language** (`Auto` follows the launcher language); Settings › Controls (and the interactive 3DS diagram in the in-game pause menu) adds `ZL`, `ZR`, the Circle Pad and **Fast-forward** (`Tab` / `F2`, right trigger); async `F12` screenshots save straight to the Gallery; and the Mods tab installs and orders HD texture packs (`hd/textures/` or `textures/`) across all 6 editions. Starter achievements are tracked in the launcher; full story achievements and save editing for *Inazuma Eleven 3* will follow in a later update.

## Saves and quick saves

- **The game's save** is the one you make in the game, as on a DS. It is kept in your data folder (`saves/`) and survives updates. The launcher makes a **Backup** of your saves in `backups/` before each game.
- **A new game** without losing your saves: "New game" on the home page or in the Saves tab starts the game from the beginning in a new save file; your other saves stay as they are.
- **Quick saves** (F5 / F9, or the pause menu) freeze the game at any moment. They only work with the version of the game that made them: after an update, the game says a slot comes "from another build" and you start again from your in-game save. Use them as a convenience, not as your only save.
- **In the Saves tab**: "Saves folder" opens the folder; importing a `.sav` (or DeSmuME `.dsv`) validates it against the active game, rejects empty, damaged or wrong-game saves, and normalizes 512 KiB / `.dsv` dumps to 64 KiB; "Deleted saves" lists the saves you deleted (they are kept in `saves/deleted/`) and puts one back with its name and achievements, never over another save; "Quick saves" lists the version's quick saves, grouped by set of mods (each set of mods that changes the game's files has its own slots), with their picture, date and place, and deletes them (for good, after a confirmation).
- **Editing a save** (*Inazuma Eleven 2* FR and, in the next release, all 8 European *Inazuma Eleven 2* cartridges — FR / EU / IT / ES — and all 4 European *Inazuma Eleven* cartridges — FR / EU / IT / ES; Japanese `YEEJ` stays read-only): the sliders button of a save in the Saves tab changes its prestige points, friendship points, item counts (0 to 99; story items and keys are shown but locked), the level of each player (1 to 99, setting experience to the start of that level and recalculating team level), each player's **6 learnt special techniques** (2 × 3 slot grid with a searchable, kind-filterable picker, empty-slot clearing and per-player reset), and — for *Inazuma Eleven* — the in-game **System** settings (sound output: Speakers / Headphones, and B button: Run / Walk). Close the game first. A safety backup goes to `backups/` before each change, and "Restore previous version" puts it back. Edited saves are permanently marked **Modified** and imported saves are permanently marked **Imported** (restoring a backup keeps the mark). Names, levels and techniques need the prepared game (the copied cartridge). Regions whose layout is not checked yet open read only, with a note.
- **Rewind** (R held, or the left trigger on a controller) goes back up to 30 seconds (pause menu: General).

## Achievements

The launcher tracks **Achievements** per save (Achievements tab) and the game shows unlock pop-ups while you play (**Achievement notifications**, on by default in the pause menu).

When you launch the game through **RecompLauncher** (coming with the next game kit and launcher release), **Recomp Achievements** syncs unlocks and live status directly with RecompLauncher (without duplicate pop-ups):
- **Normal / Hardcore (Ranked)**: achievements unlocked live during normal play count as ranked.
- **Casual**: achievements already unlocked on a loaded save sync as Casual, and using a **Quick save** or **Rewind** during a session switches that session to Casual so ranked runs stay fair.

## Gallery

The Gallery tab shows your screenshots (F12 in the game). With several versions, filter them by version. A double click (or Enter, A) shows one large: the arrows, ← → or LB / RB go to the previous and next. "Copy" (Space, X) puts the picture on the clipboard, to paste it in a message; "Delete" sets it aside, and "Deleted" puts it back.

## Picture

In the launcher (Settings › Display, used at the next start) or in the pause menu (Esc during the game, Display page, applied at once): both show the same settings, each with one sentence that says what it does.

- **3D resolution**: named by the size it draws each screen at: **Original DS** (256 × 192, ×1), then 512 × 384 (×2, default), 768 × 576 (×3), 1024 × 768 (×4), 1536 × 1152 (×6), 2048 × 1536 (×8) and 2560 × 1920 (×10), plus an optional **Auto** choice that picks, while you play, the highest resolution your processor keeps at full speed (up to ×8). Higher is sharper; in the next game kit, high-resolution 3D (×2 and above) uses multi-core CPU rendering in parallel to speed up higher scales (above 1024 × 768 it still benefits from a processor with several cores). **If the game slows down, lower it first or try Auto.**
- **Frame rate** (coming in the next release): **60 fps** (default) or **30 fps**. At 30 fps, the window shows every second frame while the game logic, sound and controls keep running at full speed — useful with frame generation tools (such as Lossless Scaling) to double 30 to 60 fps. While set to 30 fps, **3D at 60 fps** is automatically disabled.
- **3D at 60 fps** (in-between frames, prototype): the 3D moves at 60 frames per second instead of 30, one frame later. Only above Original DS and at 60 fps frame rate.
- **Texture filtering**: blends the pixels of the pictures on the 3D, which the DS did not do. Only above Original DS.
- **Widescreen**: **Auto** (default), **16:9**, **16:10** (coming in the next release), **21:9** or **Off**. Auto picks from your screen's shape: **21:9** on an ultrawide screen, **16:9** on a 16:9 screen, **16:10** on a 16:10 or 3:2 screen (such as a Steam Deck or Legion Go), and **Off** on a 4:3 screen. When on, the window is wide: one screen large, the other small over it (**Picture-in-picture**), and the 3D widened to fill it (experimental, see the limits below). Drag the small screen with the right mouse button, resize it with the wheel, and double-click it with the right button to put it back at its default place and size. The mouse touches the whole widened bottom screen.
- **Second window** (coming in the next release, for both DS and *Inazuma Eleven 3* 3DS): opens the bottom screen in a separate resizable window that you can move onto a second monitor, while the main window displays the top screen large (including in widescreen without the small screen overlaid on top). `F4` swaps the two windows, `F11` toggles fullscreen on the active window, and mouse/controller stylus touches follow the bottom screen into its window. Closing the second window returns cleanly to one window.
- **Screen layout** (when Widescreen and Second window are off): Hybrid (the bottom screen large beside both small ones), Stacked as on the DS, Side by side, Single screen. F4 swaps the two screens.
- **Screen filter**: Pixels (hard square pixels), Soft, Sharp (crisp and even at any size) or LCD (the DS screen's grid).
- **Renderer**: Auto is the right choice (picks Direct3D 12 for DS on Windows, Vulkan, or — in the next release — native Metal on macOS Apple silicon when available; 3DS uses Vulkan, Direct3D 11, OpenGL or Metal, not Direct3D 12). Direct3D 12 (DS), Vulkan and Metal add **Anti-aliasing** (edge smoothing: SMAA is sharper, FXAA lighter on the GPU) and **Upscaling (FSR 1)** (upscales a lower resolution to your window, faster and slightly softer).

**HD text** ("HD text (choose a font)" in the Mods tab) is a mod that comes with *Inazuma Eleven 2*. By default it replaces nothing: its option stays on "The game's letters (unchanged)", the DS's text as it is. To have sharp text, pick a font in its options (the pause menu, Settings › Mods), Atkinson Hyperlegible or Rubik: the game's text is then drawn again with that font at the window's resolution, in the same place, with a 3D resolution above 1. Letters the font does not have (kana, kanji) stay as the game draws them.

### Limits

- **The 3D is drawn by the processor**, not the graphics card, whatever the API. Its cost grows with the square of the resolution: ×4 draws 16 times the pixels of ×1, ×8 64 times. With multi-core 3D rendering in the next game kit, high resolutions (×2 and above) split work across multiple CPU cores for a large speedup on multi-core processors, though near 4K (×10, 100 times ×1) still requires a fast CPU.
- **On the graphics card**: SMAA, FXAA and FSR 1 run there and cost little, with Vulkan, Direct3D 12 (DS on Windows) or (in the next release) native Metal on macOS (the Auto renderer picks one when the system has it; with Direct3D 11 or OpenGL they stay off). They smooth the 3D only: the HUD and the text do not change. FXAA and FSR 1 also soften the pixel-art textures (faces, kits); SMAA touches them less. FSR 1 replaces the filter.
- **Above ×1 only**: texture filtering, 3D at 60 fps, HD text and HD textures do nothing at ×1, the DS's resolution.
- **Widescreen 3D is experimental.** Only the 3D widens; the 2D (menus, dialogue boxes, the HUD, the top screen's map) stays 4:3 in the middle. In the next game kit, widened 3D visibility (`BOX_TEST`) lets more objects load into the side bands and keeps 2D dialogue boxes from smearing across the sides, though characters or objects culled directly by the game's own code outside its 4:3 view can still pop in at the edges and scenery can end early (for instance a black corner in a street at 21:9). Screens without 3D stay 4:3. The wider picture also costs more processor (about a fifth more 3D at 16:10, a third more at 16:9, three quarters more at 21:9).

## Home page background

The launcher's pictures and music come from your own cartridge (DS or 3DS): the game menu shows each DS version's menu icon and, in the next release, each 3DS dump's native 48 × 48 cartridge icon, while the home page displays an illustration extracted from your cartridge (and the music menu plays its soundtrack). To put your own picture behind the home page, copy it into the `backgrounds` folder of the launcher's data folder (Settings › Saves and files › Player data; on Windows `%APPDATA%\IE Recomp\backgrounds`), named after the version: `ie2firestorm` for Firestorm, `ie2blizzard` for Blizzard (the other regions: `ie2firestorm-en`, `ie2blizzard-en`, `ie2firestorm-it`, `ie2blizzard-it`, `ie2firestorm-es`, `ie2blizzard-es`, `ie1`, `ie1en`, `ie1it`, `ie1es`, `ie1jp`, and for IE3 `ie3ogre`, `ie3ogre-esit`, `ie3bomb`, `ie3bomb-esit`, `ie3spark`, `ie3spark-esit`), in `.png`, `.jpg` or `.webp` (for example `%APPDATA%\IE Recomp\backgrounds\ie2blizzard.webp`). It shows at the next start of the launcher, or when you switch version. Remove the file to get the still back. The picture stays on your PC.

## Discord

With the Discord app open on the same PC, your profile can show that you are playing: the chapter, your team's level, where you are (the region, such as Tokyo, and the place), whether you are exploring, in a match (with the score) or watching a cutscene. Nothing goes on the Internet apart from what Discord itself shows. It is always on; without the Discord app open, nothing is shown.

## Mods

The Mods tab installs mods (the "Drop a mod here" area, or drag a folder or a `.zip` onto the window), turns them on and off and orders them; a mod you install starts turned off. A mod's options, when it has some, are in the game's pause menu (Settings › Mods). Mods that come with the game (such as HD text) are marked "Comes with the game": they can be turned off, not uninstalled, and the launcher puts their folder back if it is deleted. To make one, [your first mod in 5 minutes](https://github.com/NassCT/ie-recomp-engine/blob/main/docs/modding/MODS.md#your-first-mod-in-5-minutes) (in English) goes from an empty folder to a mod installed and checked.

The enabled mods are numbered in their load order: when two mods replace the same file, the game takes the later one. Both then show "Conflict", and the mod's page lists the files and says which mod's version is used; "Earlier" and "Later" change the order. "Uninstalled" puts back a mod you uninstalled (or the older version an update replaced), turned off.

A translation of the game's text is a mod too: once installed, pick it in Settings, Launcher, "Game text" (one translation at a time).

## Editor

The Editor tab changes the players (names, nickname in the player search, position, element, FP, TP, stats, special techniques), the special techniques (TP, power, element), the teams (name, captain, formation, kits, boots and gloves, players and shirt numbers), the opponent of each match of the story, the items (price, what a drink or food gives back) and what each shop sells, from your own cartridge; prepare the game first. "Save" keeps your changes as the "Editor" mod and turns it on: turn it off in the Mods tab to play the game as it was. The mod holds only your changes, so you can share it. Changes show at the next start of the game (existing saves keep already-learnt techniques — player learnset changes apply to new games, new recruits and future level-ups; use the Save Editor to change techniques directly in an existing save). The editor supports French *Inazuma Eleven 2* cartridges (`BEEF`, `BEBF`) and, in the next release, all 8 European *Inazuma Eleven 2* cartridges (FR / EU / IT / ES) and all 4 European *Inazuma Eleven* cartridges (FR / EU / IT / ES); Japanese `YEEJ` and other unverified regions stay read-only. For *Inazuma Eleven 3* (3DS, next release), the Editor changes the players: name and short name in one language of the cartridge (picked beside the search), and growth curve, position, element and "Girl" in all its languages. Its "Editor" mod holds the game's own tables, made from your cartridge: keep it for yourself and don't share it. Stats and special techniques stay read-only for now.

## Launcher settings

Settings › Launcher chooses what the launcher does when the game starts: stay open, minimise (it comes back when the game closes) or close. It also turns off the automatic look for updates (the launcher then only looks when you ask, in News or Settings › Launcher). In Settings › Advanced, "Prepare the game again" rebuilds the prepared game from your cartridge copy, as the first time, if the game misbehaves: saves, mods and settings stay as they are. Settings › About lists the projects IE Recomp is built on and their licences.

## On Linux

> Tested on Fedora (KDE).

The launcher runs on 64-bit PCs (x86-64). It is built on Ubuntu 22.04, so it also runs on older systems and on the Steam Deck (SteamOS).

1. **Download**: on the [releases page](https://github.com/NassCT/ie-recomp/releases/latest), take `IE-Recomp-X.Y.Z-Linux-x64.AppImage` (one file) or `IE-Recomp-X.Y.Z-Linux-x64.tar.xz` (the same as a folder). Both have the game kit inside.
2. **Start**: make the AppImage executable (file manager: Properties › Permissions › "Allow executing file as program", or `chmod +x IE-Recomp-*.AppImage` in a terminal), then open it. The tar.xz: unpack it anywhere and start `AppRun`.
3. **The C++ compiler**: the game is prepared on your computer with the system's C++ compiler (`c++`, which comes with g++); SDL3 comes with the game kit, nothing else is needed. If it is missing, the launcher says so: install it, then "Try again". Fedora: `sudo dnf install gcc-c++`; Debian, Ubuntu, Mint: `sudo apt install g++`; Arch: `sudo pacman -S gcc`.
4. **Updates**: the Linux files are portable, so they never update themselves (Settings › Launcher has a button to the releases page). Download the new version and start it instead of the old one: your saves and settings stay.

If the AppImage does not open and says "No suitable fusermount binary found", install FUSE 3 (the `fuse3` package of your distribution), or take the tar.xz, which needs no FUSE.

Your saves, settings, mods and logs, the cartridge copy and the prepared game are in `~/.local/share/ie-recomp`, the screenshots in the `IE Recomp` folder of your pictures folder (`~/Pictures/IE Recomp`). The Discord presence works with the Discord app, also in its Flatpak and Snap versions.

## On a Mac

> Tested on a MacBook Air M1 (Apple silicon). Intel Macs have not been tried yet, but should work.

The launcher runs on Apple silicon (M1 and later) and Intel Macs, with macOS 11 (Big Sur) or later.

1. **Install**: open `IE-Recomp-Launcher-X.Y.Z-macOS-universal.dmg` (releases page), then drag **Inazuma Eleven Recomp** onto the **Applications** folder.
2. **First launch**: the app is not signed by Apple, so macOS blocks it the first time ("Apple could not verify…"). Click **Done**, open **System Settings › Privacy & Security**, scroll to the message about Inazuma Eleven Recomp and click **Open Anyway**, then confirm with your password. On macOS 14 and earlier, right-clicking the app, then **Open**, also works. After that it opens normally.
3. **Apple's compiler**: the game is prepared on your Mac with Apple's "Command Line Tools" (free, about 1 GB). If they are missing, macOS opens a window to install them: click **Install**, wait until it ends, then "Try again" in the launcher. You can also install them beforehand: in Terminal, type `xcode-select --install`.
4. **Updates**: the game updates as everywhere else. For the launcher, "Update" downloads the new disk image and opens it: drag the app onto Applications and replace the old one.

If macOS says the app "is damaged", it is the same block: in Terminal, `xattr -dr com.apple.quarantine "/Applications/Inazuma Eleven Recomp.app"`, then open it again.

Your saves and settings are in `~/Library/Application Support/IE Recomp`, the screenshots in `Pictures/IE Recomp`. In the next release, the native **Metal** renderer unlocks FXAA, SMAA and AMD FSR 1 on Apple silicon Macs automatically via the `Auto` renderer. On a Mac, a quick save only lasts while the game runs: save in the game before quitting.

## Troubleshooting

| Problem | What to do |
|---|---|
| Windows says "Windows protected your PC" | The installer is not signed. Click "More info", then "Run anyway". |
| The cartridge is refused | IE Recomp takes the cartridges listed in the [README](../README.md#how-to-play): DS `.nds` dumps (*Inazuma Eleven* FR / EU / IT, plus ES and Japanese `YEEJ` Preview in the next release; *Inazuma Eleven 2* FR / EU, plus IT and ES in the next release) and, in the next release (Preview), decrypted European *Inazuma Eleven 3* (`.3ds` / `.cci`, all 6 editions). The launcher says which game and region it recognised. A modified, encrypted or damaged file is refused. |
| "Waits for its game kit" | The cartridge is recognised and kept, but the game kit does not build its region yet. Your other versions stay playable; the launcher builds this one by itself once an update brings it. |
| The preparation fails | Click "Try again". The "Log" button opens `logs/`: send `preparation.log` with your bug report. |
| The game is slow | Lower the 3D resolution (or switch it to Auto in the pause menu › Display), turn off 3D at 60 fps, close other programs. |
| No sound | Check the volume (pause menu: Sound) and the Windows sound output. |
| A quick save does not load after an update | Normal: quick saves belong to one version. Load your in-game save. |
| Linux: the AppImage does not open | Make it executable ("Allow executing file as program", or `chmod +x`). If it says "No suitable fusermount binary found", install the `fuse3` package or take the tar.xz. |
| Linux: "No C++ compiler on this computer" | Install g++ ([On Linux](#on-linux), step 3), then "Try again". |
| The game does not start at all | In the launcher, Settings, Saves and files, Logs opens the logs folder: it has a file per session. Send the latest one with your report. If it keeps failing, try Settings, Advanced, "Prepare the game again". |

**Report a bug**: "Report a bug" at the bottom right of the launcher (or Settings › Advanced) sends a title, what happened, up to 3 screenshots (drop, paste or browse) and the latest log of the game to the bug forum of the Discord server; the game, versions and system are filled in for you. If it cannot be sent, "Save the report" makes a .zip to post on Discord yourself. If someone asks you on Discord, turn on **Diagnostic mode** (Settings › Advanced) and play until the bug comes back: the game then writes detailed logs. Settings › Advanced › Game logs shows the logs (the last 10 per game) to copy, save or attach to a report. **Never send your cartridge or a copy of the game.**

## Credits

- The recompilation engine started from [ie3ogre-nds-recomp](https://github.com/matheus2x/ie3ogre-nds-recomp) by matheus2x (MIT licence).
- [SDL 3](https://libsdl.org) (zlib licence), [Dear ImGui](https://github.com/ocornut/imgui) (MIT), [ds-decomp](https://github.com/AetiasHax/ds-decomp) (`dsd`), AMD FidelityFX FSR 1, SMAA, the Kanit and Barlow Semi Condensed fonts (SIL Open Font Licence), [Tauri](https://tauri.app) and React for the launcher. The full licences are in the game kit's `licenses/` folder; the launcher lists every library it ships, with its licence, in Settings › About.
- *Inazuma Eleven* is a series by LEVEL-5. IE Recomp is an unofficial fan project, not affiliated with LEVEL-5 or Nintendo. It provides no game data: you need your own cartridge.
