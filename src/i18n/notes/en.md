# Release notes for players

One section per version, newest first: `## X.Y.Z`, then `### Added`, `### Changed`, `### Fixed`.
Each entry: `- **Short title**: one or two plain sentences on what changes for the player.`
Translations: one file per language next to this one (fr.md…), same versions and entries.

## 0.1.33

### Added
- **Five new cartridges**: Inazuma Eleven (Spain), Inazuma Eleven 2 Tempesta di Fuoco and Bufera di Neve (Italy), and Inazuma Eleven 2 Tormenta de Fuego and Ventisca Eterna (Spain) can now be played, each with its HD text mod.
- **Inazuma Eleven (Japan) as a preview**: the Japanese cartridge can now be played. It stays labelled "Preview" until it has been tested further; its saves are listed but cannot be edited yet.
- **Inazuma Eleven 3 (3DS) on its way**: your cartridge is recognised and shown as a preview; the game arrives in its own release soon.
- **Spanish and German**: the launcher and the pause menu are now in Spanish and German too, six languages in all.
- **Bottom screen in a second window**: the "Second window" setting opens the bottom screen in its own window, to place on another monitor. F4 swaps the two screens.
- **30 fps cap**: the game shows one picture in two while the game, its sound and its controls keep their full speed. Useful with frame generation tools such as Lossless Scaling.
- **16:10 widescreen**: a new choice next to 16:9 and 21:9. Auto picks it on screens of that shape, like the Steam Deck.
- **Performance test**: a button in the pause menu's Display page measures the 3D resolutions from ×1 to ×4 for about a minute and recommends the highest one your PC keeps smooth.
- **Controls diagram**: the pause menu's Controls page shows a DS. Click a button on it, then press the key or button to bind.
- **Achievements in RecompLauncher**: the game now sends its achievements to RecompLauncher.
- **Discord for Inazuma Eleven**: on every Inazuma Eleven cartridge, Discord shows where you are, your match and its live score, as for Inazuma Eleven 2.
- **Save editor for Inazuma Eleven**: European Inazuma Eleven saves can now be edited too: points, items, levels and settings.
- **Techniques in the save editor**: change the six techniques each player has learnt, in Inazuma Eleven and Inazuma Eleven 2.
- **Game editor on more cartridges**: the English, Italian and Spanish cartridges of Inazuma Eleven and Inazuma Eleven 2 now have the game editor.
- **Edited and imported saves are marked**: a save changed in the save editor shows "Modified", an imported one "Imported". The mark stays for good, even after restoring a backup.
- **Mac in RecompLauncher and Quiver**: these catalogs can now install the game on a Mac.
- **Sharper picture on Mac**: FXAA, SMAA and AMD FSR 1 now work on Mac too.
- **Small screens**: the launcher fits screens down to 1024 × 640, handheld PCs included.
- **Reporting a bug**: the window now says that reports are public in the #bugs channel on Discord, and that your user name is hidden in the logs sent.

### Changed
- **Simpler settings**: eight pages instead of thirteen, nothing asked twice, and the rarely used picture settings folded away. Backups now always include quick saves, within the space you choose. Text and buttons grow with the window.
- **Cartridge titles**: each game shows its cartridge's original title in large type, with the name of that edition in your language in small type below when it differs. The region · language label is always exact, Ctrl K finds both names, and changing region never swaps Firestorm and Blizzard.
- **Wider widescreen**: 3D characters at the sides of the picture no longer disappear too early, and the European Inazuma Eleven cartridges get the wide touch screen and the bag in the side bands.
- **Faster 3D at a high resolution**: from 3D ×2, the 3D is drawn on up to four processor cores; about 2.6 times faster at ×4.
- **A lighter launcher**: it reads only the parts of a cartridge it needs and remembers what it found, and long tasks no longer freeze its window.
- **First start in English**: the launcher opens in English until you choose your language in Settings.
- **Backgrounds from your cartridge**: the launcher no longer has built-in backgrounds; it uses a picture from your cartridge, or your own image.
- **Easier with a keyboard and a gamepad**: the gallery zooms and moves with the arrow keys, mods can be reordered with the keyboard and show their conflicts more clearly, and the achievements page shows your points.
- **Save imports are checked**: an empty or broken save, or one from another game, is refused. DeSmuME saves (.dsv) and flash card saves are accepted.
- **Saves of each version**: the saves of the cartridge played come first. Those made with another cartridge (another region, or Firestorm under Blizzard) are listed under "Other versions" and only start after a warning, with a "Play anyway" button. Importing a save of another game names its exact version. Importing one asks first too, with “Import anyway”. Both questions have a “Don't show this message again” box; Settings › Advanced turns the question back on.
- **Settings for every game, or for one game**: your preferences (controls, button icons, language, volume, fullscreen, vsync, widescreen, screen filter, window size) are now the same in every game. What depends on your PC or the game (3D resolution, anti-aliasing, FSR, texture smoothing, frames in between, renderer, frame cap, screen layout) is kept per game, the same in all its versions, so a heavier game can keep a lower 3D resolution. Each setting says which: “All games” or the game's name.

### Fixed
- **Game editor and techniques**: the editor's note “it changes the game for every save” is now at the top of the page, and a player's techniques there are the ones he learns by levelling up. To change the techniques he already knows in your save, a button opens the save editor on that player.
- **Region chips** such as “Tormenta de Fuego · ES” are no longer cut in the saves list and the save menu.
- **Choosing a cartridge**: switching quickly between cartridges, for example Tempête de Feu → Tempête de Glace → Tempête de Feu, sometimes ended on the wrong one. The cartridge you choose is now always the one shown and played.
- **Clicks in the sound** when the game caught up after a busy moment, and a longer sound delay at start.
- **A thin line beside dialogue boxes** in widescreen.
- **Pause menu with a gamepad**: B goes back to the list of pages instead of closing the menu; press it again to resume.
- **False "missing file"** on RecompLauncher's Troubleshoot page.
- **Accented names in saves**: names with letters such as ñ, é or ü in European saves are shown correctly.
- **Importing emulator saves**: the import window now also lists .dsv saves (DeSmuME); before, only .sav files could be picked.
- **Folders with accents** (Windows): the game works when its folder name has accented or Japanese letters.
- **Screens at 120 to 240 Hz**: the picture stays smooth, without tearing.
- **Exported logs**: your user name is now hidden in the paths of exported game logs too.
- **A game log that could fill the disk** when something went wrong in the game.
- **Settings files** are written safely: closing the game while it saves no longer leaves a broken file.
- **Windows over windows**: Esc and B close only the top window, and shortcuts no longer act on the page behind it.
- **Game editor**: long lists show every row, not only the first 300.
- **Many stability fixes** in the game and the launcher: memory, sound, background tasks and picture.

## 0.1.32

### Added
- **Technique names in HD**: with an HD font chosen in the "HD text" mod, the name shown over a technique's 3D animation in a match is drawn sharp at the 3D resolution, like the rest of the text.
- **Game settings on RecompLauncher and Quiver**: the game's page in these catalogs now shows its most useful settings.
- **macOS**: a launcher for Mac (macOS 11 or later), tested on Apple silicon; Intel Macs should work too. The player guide explains the first launch.
- **Linux tested**: the Linux files are no longer a beta: tested on Fedora.
- **Linux guide**: the player guide has a Linux part: which file to download, how to start it and the compiler to install.
- **Automatic 3D resolution**: a new "Auto" choice raises or lowers the 3D resolution to what your PC can keep smooth. ×2 stays the default.

### Changed
- **Inazuma Eleven is no longer a preview**: its whole story was played to the end credits.
- **European and Italian versions tested**: Inazuma Eleven 2 Firestorm and Blizzard (Europe) and Inazuma Eleven (Europe, Italy) were checked: loading a save, walking, menus, saving.
- **A lighter game**: with the game's own letters (the default), the game asks a little less of the processor.
- **A clearer name for the HD text mod**: "HD text (choose a font)". By default it changes nothing; pick a font in its options to redraw the text.
- **Each version gets its own built-in mods**: the European Inazuma Eleven 2 now gets its HD text mod too.
- **Savestate cards** in the pause menu have slightly rounded corners.

### Fixed
- **Slowdowns at a high 3D resolution**: when the PC cannot keep up (3D ×4 and above), a few frames are skipped on screen so the game and its sound keep their speed.
- **Small skips in the sound**: after a tiny gap, up to 55 ms of silence was added; only the real gap is filled now.
- **Widescreen**: the stylus works in the side bands (French and European cartridges); the bag placed on the right comes back into view when widescreen is turned off; taps outside the picture no longer touch anything.
- **Crash when loading a quick save at 3D ×2 or more**.
- **The game could hang after a crash** instead of closing with its report.
- **Unreadable game data**: the game now says so instead of closing silently.
- **Settings file saved by Notepad**: an invisible mark at the start of the file made the game skip its first line.
- **Linux: grey window** a few seconds after the launcher started (Fedora, Arch, SteamOS).
- **Your HD font choice is kept** after the mod's new name.
- **Pause menu with a gamepad**: the D-pad now moves through the settings, left and right change them, and the confirm and back buttons work.
- **3D that flickered between sharp and blocky** at 3D ×2 and above when the PC was busy.
- **In-between frames** (smoother 3D) pause by themselves when the PC cannot keep up, instead of slowing the game.
- **Thin dark lines on the ground** along the edges of the 3D floor at a high resolution (river pitch and other places).
- **Widescreen: walking with the stylus** no longer turns the other way when the stylus goes past the 4:3 picture.
- **Thin slanted outlines** looked dashed in the pause menu and the launcher on some screens (Linux especially).
- **Linux: keyboard errors in the game log**: the game now starts with your system's libraries, not the launcher's.
- **Restart from the pause menu**: the launcher's music no longer starts again while you play, and the game log goes on after the restart.
- **Pause menu with a gamepad**: right from the list of pages always goes back into the page, and the yellow highlight is drawn without a break.
- **Linux: the selected tab** shows its light outline all around again.
- **Messages at the bottom of the launcher** ("… is ready") disappear again after a few seconds instead of staying over the shortcut bar.

## 0.1.31

### Added
- **Smooth scrolling**: the new Vsync setting (Settings › Display, Auto by default) stops the picture from juddering or tearing while it scrolls in fullscreen.
- **Widescreen in one setting**: Settings › Display now has one Widescreen choice, Auto, 16:9, 21:9 or Off, which widens the window and the 3D together, as in the pause menu; Auto picks from your screen's shape.
- **Touch screen with a controller**: Settings › Controls sets the controller's stylus cursor: which stick moves it, its speed and its acceleration, and the buttons that touch.
- **Every region of your cartridge**: the European Inazuma Eleven 2 Firestorm and Blizzard, and the European and Italian Inazuma Eleven are now recognised and kept, each as its own version beside the French ones. They become playable as soon as the game kit builds their region; the game menu says when one is waiting. The Japanese Inazuma Eleven is recognised but not supported yet.
- **Region badges**: a small FR, EU, IT or JP badge next to the game's name says which cartridge you are playing, on the home page, in the saves, gallery, mods, music and search.
- **Italian and Japanese**: the launcher now speaks Italian and Japanese too, and starts in your system's language when it is English, French, Italian or Japanese.
- **What differs between Fire Storm and Blizzard**: the (i) beside the game's name now lists each version's own players, special moves, opponents and kits, and keeps the story's differences behind a "Show spoilers" button.
- **Report a bug from the launcher**: "Report a bug" (bottom right, or Settings › Advanced) sends a title, a description, up to 3 screenshots and the game's latest log to the bug forum of the Discord server, with the game, versions and system filled in. If it cannot be sent, save it as a .zip to post yourself.
- **Diagnostic mode and game logs** (Settings › Advanced): each game you play keeps its log (the last 10 per game), to read, copy, save or attach to a report; with Diagnostic mode on, the game writes detailed logs that help find a bug.

### Changed
- **New defaults**: a new install starts in English, in fullscreen and with widescreen on Auto, and backups keep up to 250 MB, quick saves included. Backups still at the old 100 MB go to 250 MB once; other settings you already chose are kept.
- **Rewind on the controller**: holding L2 now rewinds and holding R2 still fast-forwards (Settings › Controls).
- **Discord always on**: your Discord profile shows that you are playing whenever the Discord app is open; the switch in Settings › About is gone.
- **One entry per game**: the game menu is back to one entry per game, Inazuma Eleven and Inazuma Eleven 2 (Fire Storm | Blizzard), with the region and language of the cartridge you gave. "Add a cartridge" lists the compatible regions, recognises the file and files it under the right version by itself; a game you have in two regions gets a small FR / EU·EN switch.
- **3D resolution by its size**: the choices now say the size each screen is drawn at, from DS original (256 × 192) to 2560 × 1920, with the multiple in small text, instead of names like 720p that meant something else for videos.
- **Editors on checked cartridges only**: the save editor and the editor change the French cartridges; for the other regions they show the data read only until their layout is checked.

### Fixed
- **Adding a cartridge from the game menu**: after choosing the file, the game's preparation now shows on the home page with its progress, as for your first cartridge, instead of running unseen behind an error; Cancel works at every step and leaves nothing half copied; the launcher no longer asks you to close a game that is already closed; and the game menu has a single "Add a cartridge".
- **A bigger window and a clearer welcome**: the launcher opens larger (about three quarters of the screen), the bottom shortcut bar no longer lets text show through, the welcome page fits without scrolling (the list of accepted cartridges opens on request), and before your first cartridge the game menu says "No game yet" instead of naming a game.
- **Quick saves with mods**: the quick saves list now names the mods each set of slots goes with, and the same mods find their quick saves again after the editor saves its mod again or a mod is put back under another name.

## 0.1.30

### Added
- **Inazuma Eleven 1**: your French Inazuma Eleven cartridge is now recognised and prepared like IE2. Choose it in the game menu at the top; it has its own saves, settings, mods, pictures and editor. It needs game kit 0.1.60, which the launcher downloads by itself.
- **Keyboard and controller navigation**: the arrows or the D-pad move between buttons, Enter (A) presses, Esc (B) closes, Q / E (LB / RB) change tab, as the hints at the bottom of the screen say.
- **Gallery: large view and delete**: a double click (or Enter, A) shows a screenshot large, and Delete (Y) sets it aside after a confirmation.
- **Editor: more about matches**: the opponent's level, the field, the rule, the music, the half the match starts in, the VS screen, and whether the opponent keeps the players you recruited.
- **Editor: recruitment prices**: a player's page shows and changes the level they join at and their cost in friendship points.

### Changed
- **Each game setting in one place**: display, sound, fast forward, rewind and achievement notifications are now set only in the game's pause menu, which applies them right away. The launcher keeps the language, button icons, backups, updates, folders and Discord.
- **Saves and mods by game**: IE1's saves and mods show only under IE1, IE2's only under IE2.

### Fixed
- **Saves from other regions**: a save made by a Spanish, European or other cartridge is now listed under both IE2 versions, with a small tag that names its cartridge.
- **Xbox controller over Bluetooth**: it now shows Xbox buttons instead of PlayStation ones.
- **Buttons that did nothing**: they are gone, and the save button above the achievements opens the list of saves.

## 0.1.29

### Added
- **Inazuma Eleven 2 Blizzard**: the French Blizzard cartridge (Tempête de Glace) is now recognised and prepared like Fire Storm's. Pick the version in the game menu at the top; each one has its own saves, settings, mods and pictures. Blizzard needs game kit 0.1.59, which the launcher downloads by itself.
- **A background for each version**: the home page shows a fire artwork for Fire Storm and an ice one for Blizzard. Your own picture in the backgrounds folder still comes first.
- **Each version's icon**: the game menu and the top bar show the icon of each cartridge, the one the DS shows in its menu.
- **Music in the launcher**: the game's main theme, opening and ending credits, read from your cartridge, with a small player (shuffle, loop, queue, volume). It goes quiet while the game runs.
- **Discord button**: a new button in the top bar opens the IE Recomp server.

### Changed
- **Discord presence**: in the launcher, your friends see two buttons under your status, "Discord" (the IE Recomp server) and "Get IE Recomp" (the download page). In the game, they can "Ask to Join" and you can invite them from a chat; multiplayer itself comes later.
- **File names after each version's English name**: Fire Storm's files are now called ie2firestorm, Blizzard's ie2blizzard. Your saves, settings and quick saves are renamed by themselves at start-up.
- **Scrollbars in the launcher's style**: thin and rounded, everywhere something scrolls.
- **Checking for updates shows that it worked**: Settings › Updates › Check says "Checking…", then the time of the check.
- **Updating from an old launcher**: a launcher of version 0.1.27 or older cannot update by itself any more; download the new one from the releases page once.

### Fixed
- **Wrong version's cartridge**: a Fire Storm cartridge given for Blizzard, or the reverse, is refused before anything is copied, with a message naming both versions.
- **"IE RECOMP" on one line**: the logo in the top bar no longer breaks onto two lines when the window is narrow.
- **Quick saves and mods**: with game kit 0.1.59, each set of mods keeps its own quick-save slots, so turning mods on and off no longer overwrites them. The automatic safety copies include them too.

## 0.1.28

### Changed
- **Clearer file names**: the downloads are now called IE-Recomp-Launcher-0.1.28-Windows-x64-Setup.exe (the installer), IE-Recomp-Launcher-0.1.28-Windows-x64-Portable.exe (the launcher alone) and IE-Recomp-Launcher-0.1.28-SHA256.txt (the checksums). Updates find both the new and the old names.
- **New repository name**: the launcher's page is now github.com/NassCT/ie-recomp. The old address still leads there.

### Fixed
- **No browser menu**: right-clicking no longer opens a web browser menu (Back, Reload, Print…), and the browser shortcuts (Ctrl+R, F5, Ctrl+P, zoom) do nothing. Text fields keep cut, copy and paste.

## 0.1.27

### Added
- **Earlier versions**: the What's new window now lists every published version of the game and of the launcher; pick one to read its notes.

## 0.1.26

### Added
- **Nicknames**: in the Editor's Players tab, change the nickname the game's player search shows.

### Fixed
- **Renamed players in the player search**: a player renamed in the Editor now has the new name in the game's player search too, and the same element and position.

## 0.1.25

### Added
- **All as the game**: a new button in the Editor puts every change back to the game's values at once; nothing is lost until you save.
- **Partners of the special techniques**: a technique played by several players now says what its partner needs: another technique, or an element.

## 0.1.24

### Added
- **Formation on a field**: in the Editor's Teams tab, the team's formation is drawn on a small field, its goalkeeper, defenders, midfielders and forwards in their colours, and follows the formation you pick.

## 0.1.23

### Added
- **Team kits in the editor**: in the Editor's Teams tab, give a team the kits of any other team: its players, on the field and in the portraits, then wear them.

## 0.1.22

### Added
- **Team equipment in the editor**: in the Editor's Teams tab, each team now shows the boots and gloves its players wear, which you can change for any boots or gloves of the game.

## 0.1.21

### Added
- **Items and shops in the editor**: two new tabs in the Editor. Items changes the price of every item, and how much a drink or food gives back. Shops changes what each shop sells: add, remove or swap items, up to 32 a shop.

## 0.1.20

### Added
- **Matches in the editor**: a new Matches tab in the Editor changes the opponent of the story's matches: pick any team, and it plays that match in place of the game's. The place and the story around the match stay the same.

## 0.1.19

### Added
- **Formations in the editor**: in the Editor's Teams tab, each team now has its formation ("4-4-2", "3-5-2"…), which you can change. The special techniques played by two or three players say so.

## 0.1.18

### Added
- **Language of the game's text**: Settings, Language has a new "Game text" choice: the cartridge's French text, or one of the translation mods you installed. Picking a translation turns it on and the other translations off; it shows at the next start of the game.

## 0.1.17

### Added
- **Teams in the editor**: the Editor tab now changes the teams too: their name, their captain and their players with their shirt numbers (type a player's name to pick them). Your own team is kept in your save, so the changes show for the teams you meet, and for yours in a new game.

## 0.1.16

### Added
- **Editor**: a new Editor tab changes the players (names, position, element, FP, TP, stats, special techniques and the level they are learnt at) and the special techniques (TP, power, element), read from your own cartridge. Your changes are kept as the "Editor" mod, which you can turn off at any time or share: it holds only the changes, not the game. Prepare the game first; the changes show at the next start of the game.

## 0.1.15

### Added
- **Smooth textures**: a new switch in Settings, Display filters the pictures on the 3D instead of showing their pixels. Off by default, as on a DS; it needs game 0.1.54 or later and a 3D resolution above ×1.
- **Player guide**: a guide to the controls, saves, picture settings, Discord, mods and what to do when something goes wrong, in English and in French, linked from the launcher's GitHub page.

## 0.1.14

### Changed
- **HD text on from the start**: the mods that come with the game (for now, the HD text) are installed and turned on by themselves. You can turn them off in the Mods page, but not uninstall them; if you turn one off, it stays off.

## 0.1.13

### Added
- **"Join" button on Discord**: your friends see a "Join" button on your Discord presence. Multiplayer is not there yet: for now, it opens their launcher and tells them it is coming soon.

## 0.1.12

### Added
- **Discord from the launcher**: as soon as the launcher is open, your Discord profile shows "Playing Inazuma Eleven Recomp", "In the launcher". When you start the game, it switches to your chapter and your team's level, and comes back when you quit.

## 0.1.11

### Changed
- **Discord shows Inazuma Eleven Recomp**: while you play, your Discord profile shows "Playing Inazuma Eleven Recomp" with the launcher's logo and the game's badge, your chapter and your team's level. It is on by default; turn it off in Settings, About.

## 0.1.10

### Added
- **Illustrations from your cartridge**: the pictures of the launcher (home, saves, game menu) are now the game's own artwork, read from your cartridge on your PC. Nothing is downloaded. If your game is already prepared, they appear a few seconds after the launcher opens.

## 0.1.9

### Added
- **Search (Ctrl K)**: click the search box or press Ctrl K to reach any page, setting, save, mod or language, or to play, check for updates, import a save, install a mod or open a folder. Type a few letters, choose with the arrows, Enter to go.

## 0.1.8

### Added
- **Real settings**: the Settings pages now change the game itself. Display: window or fullscreen, wide or stacked screens, 3D resolution, image scaling, smoother 3D at 60 fps, achievement notifications, and advanced settings (graphics API, anti-aliasing, FSR 1 upscaling). Sound: the volume. Controls: fast-forward speed and rewind. The game uses them the next time it starts.
- **Reset**: puts the settings of the page back to the game's defaults.
- **About**: the versions of the launcher and the game, and Discord profile display.

### Changed
- **One language for everything**: choosing the launcher's language also sets the language of the game's pause menu (English, French or Portuguese).

### Removed
- **Settings that did nothing**: brightness and vertical sync, which the game does not have, are gone.

## 0.1.7

### Changed
- **Release notes in your language**: this window shows the notes in English or in French, depending on your language.
- **Installer in English**: the installer speaks English first, like the launcher.

### Fixed
- **Release notes are back**: versions 0.1.5 and 0.1.6 showed "No details for this version". Every version now comes with its notes.
- **No more old "IE Recomp" in Windows**: updating removes the old copy of the launcher left from version 0.1.1 and before: its Start menu entry, its old icon and its entry in the app list. Your game, saves and settings stay.

## 0.1.6

### Changed
- **Error messages in your language**: when something goes wrong (a file that is not a mod, a cartridge for another game, a download that fails…), the message is now in the language you chose, like the rest of the launcher.

## 0.1.5

### Added
- **Automatic update check**: the launcher looks for a new version every 30 minutes, and when you come back to its window. The update button lights up on its own.
- **Notes of your version**: this window still shows what your version brought once everything is up to date.

### Changed
- **English by default**: the launcher starts in English; pick French (or another language) in the Language menu, and your choice is kept. Key names (Enter, Esc…) follow the language.
- **Clearer windows**: the title of a window (What's new, confirmations) now stands out from its content.

### Fixed
- **Game preparation keeps going when you change tab**: going to another tab and back no longer resets the progress bar, and no longer says a preparation is already running.
- **Move the window from the whole top bar**: grab the logo or any empty spot to move it; double-click to maximize.
- **The logo is no longer cut off** on the last letter.

## 0.1.4

### Added
- **Install and uninstall mods**: click "Install a mod" (a .zip), or drag a mod folder or .zip onto the window. "Uninstall" asks first and keeps the mod aside in mods/.deleted, just in case.

### Changed
- **New icon**: the ball and lightning bolt, on the installer, the Start menu, the desktop shortcut and the taskbar.

## 0.1.3

### Changed
- **Tidier folders**: the launcher's folders on your PC now have English names (game, backups, cartridge, downloads…). Your existing folders are renamed automatically at launch; nothing is lost.

## 0.1.2

### Fixed
- **Updating no longer loops**: version 0.1.1 kept offering itself as an update. Update once and it stops.

### Changed
- **Find it by typing "Inazuma"**: the launcher is now called "Inazuma Eleven Recomp" in Windows (Start menu, search, installed apps). After updating, you can uninstall the old "IE Recomp" entry; your saves stay.

## 0.1.1

### Added
- **A real installer**: install the launcher with ie-recomp-setup.exe. It appears in the Start menu and on the desktop, and can be uninstalled from Windows settings. No administrator rights needed.
- **Updates through the installer**: one click on "Update", a short progress bar, and the launcher restarts.

## 0.1.0

### Added
- **First version of the launcher**: give it your Inazuma Eleven 2 cartridge, it builds the game for your PC, then play, manage your saves, mods and screenshots, and get updates with one click.
