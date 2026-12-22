# Development

How the launcher is made, how to run it and how to check it.

## How it is made

The launcher uses [Tauri 2](https://tauri.app) (Rust) and React + TypeScript. The project is split across focused repositories:

| Repository | Role |
|---|---|
| [`NassCT/ie-recomp`](https://github.com/NassCT/ie-recomp) (this repo, MIT) | Desktop launcher, game catalog archives, releases (the website lives in [`NassCT/ie-recomp-site`](https://github.com/NassCT/ie-recomp-site)) |
| [`NassCT/ie-recomp-engine`](https://github.com/NassCT/ie-recomp-engine) (public, MIT) | Nintendo DS recompilation engine and runtime (*Inazuma Eleven* and *Inazuma Eleven 2*) |
| [`NassCT/ie-recomp-engine-3ds`](https://github.com/NassCT/ie-recomp-engine-3ds) (public, MIT) | Nintendo 3DS engine (*Inazuma Eleven 3* Europe, all 6 editions `AXGP`/`AXGZ`, `AXBP`/`AXBZ`, `AXSP`/`AXSZ`, in progress for the next release) |
| [`NassCT/ie-recomp-bot`](https://github.com/NassCT/ie-recomp-bot) | Discord bot (TypeScript) receiving launcher bug reports (`IE_REPORT_URL`) |
| [`NassCT/ie-recomp-projet`](https://github.com/NassCT/ie-recomp-projet) | Project roadmap, engineering journal, architecture decisions, and i18n glossary |

The releases of this repository:
- `launcher-vX.Y.Z`: `IE-Recomp-Launcher-X.Y.Z-Windows-x64-Setup.exe` (the installer), `IE-Recomp-Launcher-X.Y.Z-Windows-x64-Portable.exe` (the launcher alone), the catalog archives (`IE-Recomp-X.Y.Z-Windows-x64.zip`, `IE-Recomp-X.Y.Z-Linux-x64.AppImage`, `IE-Recomp-X.Y.Z-Linux-x64.tar.xz`, `IE-Recomp-X.Y.Z-macOS-universal.zip`), `IE-Recomp-Launcher-X.Y.Z-macOS-universal.dmg`, `IE-Recomp-Launcher-X.Y.Z-SHA256.txt`, and `IE-Recomp-Launcher-X.Y.Z-VIRUSTOTAL.txt` (when `VIRUSTOTAL_API_KEY` is configured); launchers up to 0.1.27 looked for older names (`ie-recomp-setup.exe`, `ie-recomp-windows.exe`, `sha256sums.txt`) and must be downloaded again;
- `game-vX.Y.Z`: the game kit for Windows, Linux and macOS (built when `MACOS_KIT` is enabled), and its SHA-256 checksums.

To publish the launcher, change the version in `src-tauri/Cargo.toml` (the only source of the number) and push to `main`: `.github/workflows/version.yml` builds, signs (when SignPath is configured; see [`CODE_SIGNING.md`](../CODE_SIGNING.md) and [`docs/signing.md`](signing.md)), scans with `scripts/virustotal_scan.py`, and publishes if that version does not exist yet.

## Run in development

You need [Node.js](https://nodejs.org) 20 or later and [Rust](https://rustup.rs). On Linux, you also need Tauri's libraries (`libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `librsvg2-dev`), ALSA's (`libasound2-dev`, for the launcher's music) and, to build the AppImage, `patchelf` and GStreamer's plugins (`gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-pulseaudio`, `gstreamer1.0-alsa`; see [Linux AppImage: the media framework](#linux-appimage-the-media-framework)).

```bash
npm install
npm run tauri dev     # the real launcher window
npm run dev           # only the interface, in the browser (http://localhost:1420)
IE_RECOMP_DIR=/path/to/game npm run tauri dev   # everything in a single folder (game, saves, mods)
IE_SDK_DIR=/path/to/kit npm run tauri dev       # a kit folder read in place, nothing else changes
IE_RECOMP_DEV_KIT=/path/to/ie-recomp-kit-0.1.58-windows.zip npm run tauri dev   # a dev kit (below), in the Dev folders
IE_RECOMP_DEV=1 npm run tauri dev                 # the development launcher's folders, published kits
```

### A kit you built: `IE_RECOMP_DEV_KIT`

To test a game kit before publishing it, build it with the game's `tools/release.py` and point `IE_RECOMP_DEV_KIT` at the `.zip` (or at an unpacked kit folder). At startup the launcher installs it into its `kit/` folder when it differs from the one installed (size and date of the `.zip`, or of every file of the folder, kept in `kit.dev` next to `kit/`), then rebuilds the game as after a kit update, even if the version number did not change. While the variable is set, it never downloads a kit from GitHub, and Settings › Updates and Settings › About show a **Dev kit** badge, in the portable copies (AppImage, tarball, zip) and the catalogs' copies too. The launcher's own updates are unchanged. Restart the launcher after rebuilding the kit.

`IE_SDK_DIR` is older and simpler: it reads a kit folder where it is, does not take a `.zip`, still offers the published kit updates, and only rebuilds the game when the version number changes. If both are set, `IE_SDK_DIR` wins.

### The development launcher's folders

With `IE_RECOMP_DEV_KIT` set, or `IE_RECOMP_DEV=1` (to work on the launcher with a published kit), the launcher runs as the **development launcher**: the same layout as the player's, under its own names, so it never touches the installed launcher's files.

| What | Player | Development launcher |
|---|---|---|
| settings, saves, mods, savestates, logs, safety copies | `%APPDATA%\IE Recomp` | `%APPDATA%\IE Recomp Dev` |
| cartridge copy, prepared game, kit | `%LOCALAPPDATA%\IE Recomp` | `%LOCALAPPDATA%\IE Recomp Dev` |
| screenshots | `Pictures\IE Recomp` | `Pictures\IE Recomp Dev` |
| web view data (the interface's language, music, gamepad in local storage) | `%LOCALAPPDATA%\fr.ierecomp.launcher` | `%LOCALAPPDATA%\IE Recomp Dev\webview` |

On Linux the folders are `~/.local/share/ie-recomp-dev` and `~/Pictures/IE Recomp Dev`; on macOS `~/Library/Application Support/IE Recomp Dev`. To play your real saves there, **copy** them (do not move them) from `%APPDATA%\IE Recomp\saves` to `%APPDATA%\IE Recomp Dev\saves`. `IE_RECOMP_DIR` still puts everything in one folder and wins over the rest (tests, a throwaway folder).

On Windows, `scripts/dev.ps1` sets `IE_RECOMP_DEV_KIT` (newest kit in `..\ie-recomp-engine\build\release`, `..\kits` or `..\ie2-recomp\build\release`) and `IE_RECOMP_DEV=1`, and runs `npm run tauri dev`; `-Kit <path>` picks the kit, `-Dir <folder>` puts everything in that single folder (`IE_RECOMP_DIR`), `-Built` runs the exe of `npm run tauri build` instead. Up to now the script used `%LOCALAPPDATA%\IE Recomp Dev` as a single folder: its saves, settings and mods are at the root of that folder; copy the saves to `%APPDATA%\IE Recomp Dev\saves`, and the game is prepared again in `game\`.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1 -Kit C:\kits\ie-recomp-kit-0.1.58-windows.zip
```

In the browser, the address picks the screen: `#saves`, `#achievements`, `#home/lang`, `#home/news`, `#settings/controls`…; `?empty` shows the screens without data and no cartridge given (`?prep=cartridge&empty` is the first run), `?prep=cartridge|compile|error|kit` the preparation, `?update=1` updates, `?devkit=1` a development kit. `?logs` opens the game's logs, `?bug` the bug report (`?bug=filled` filled in with two pictures), `?report=fail` makes sending fail and `?report=off` is a build without `IE_REPORT_URL`; `?diag` turns the diagnostic mode on (`#settings/advanced`).

### Bug reports: `IE_REPORT_URL`

The "Report a bug" form sends to the project's Discord bot (`NassCT/ie-recomp-bot`), and only to it: `POST {IE_REPORT_URL}/report`, multipart, with an `X-Install-Id` header (a random id kept in `launcher.json`) and these fields:

- the texts the player can change: `title`, `description`, `game` (its name, "Tempête de Feu · FR"), `game_version`, `launcher_version`, `platform`, `discord_user` (optional);
- what the bot reads to pick the forum tags: `game_id` (`ie1`, `ie2-firestorm`, `ie2-blizzard`, `ie3`), `region` (the cartridge's game code: `BEEF`, `BEBP`, `BEEI`, `BEES`, `YEEI`, `YEES`, `YEEJ`, `AXGP`…), `language` (the cartridge's primary text language: `fr`, `en`, `it`, `es`, `ja`), `os` (`windows`, `linux`, `macos`) and `diagnostic` (`1` when the diagnostic mode is on, absent otherwise);
- `files[]`: the screenshots, then the log (its last 4 MB).

The bot limits the reports and picks the tags; the launcher also allows only 3 reports in 10 minutes and 10 a day per install (`reportsSent` in `launcher.json`). A 429 answer shows "too many reports".

`IE_REPORT_URL` is the bot's public base address, read at build time (`option_env!` in `src-tauri/src/report.rs`): `IE_REPORT_URL=https://bot.example.org npm run tauri build`. It is not a secret; the release workflow takes the repository variable `IE_REPORT_URL`. A Discord webhook address is refused: the build stops (a `const` assertion), since anyone could read it in the launcher and post through it. Without the address the form only saves the report as a .zip (`report.json`, with the same fields, and the files).

Illustrations: without an image, the launcher shows a neutral gradient. To see real illustrations in development, put your own images extracted from **your** cartridge in `public/art/` (`a05.png`, `a18.png`…). This folder is ignored by Git. The game menu's icons (each DS cartridge's 32 × 32 menu icon, or each 3DS dump's native 48 × 48 SMDH icon extracted via `cartridge_3ds.rs` / `art.rs::extract_icon_3ds`, saved as `icon.png` in `<local>/art-<stem>/`) are `public/art/icon-BEEF.png` and `icon-BEBF.png` in browser dev mode; without them, the stills stand in. The real-cartridge tests write them: `IE_TEST_ROM=…/your.nds IE_TEST_ICON_OUT=public/art/icon-BEEF.png cargo test --lib real_cartridge_icon -- --ignored` (from `src-tauri/`, with an absolute output path).

Home page background: `backgrounds/<stem>.png`, `.jpg` or `.webp` in the data folder (`%APPDATA%\IE Recomp\backgrounds\ie2blizzard.webp`; `%APPDATA%\IE Recomp Dev\backgrounds\` for the development launcher) replaces the version's still on the home page (lib.rs `background`). Nothing of it ships: the folder is the player's or the owner's, on their PC only. Read at startup and when the version changes.

## Player file names

Each version of IE2 names the player's files after its English name; the executable (`ie2`, `ie2.exe`) is shared by both and keeps its name:

| | Firestorm (Tempête de Feu, `BEEF`) | Blizzard (Tempête de Glace, `BEBF`) |
|---|---|---|
| settings | `ie2firestorm.ini` | `ie2blizzard.ini` |
| game save | `saves/ie2firestorm.sav` (`ie2firestorm-1.sav`…) | `saves/ie2blizzard.sav` |
| savestates | `savestates/ie2firestorm-slotN.state`, `savestates/mods-*/…` | `savestates/ie2blizzard-slotN.state` |
| safety copies | `backups/ie2firestorm/` | `backups/ie2blizzard/` |
| cartridge copy, data pack | `cartridge/ie2firestorm.nds`, `game/ie2firestorm.pak` | `cartridge/ie2blizzard.nds`, `game/ie2blizzard.pak` |
| pictures (stills `aNN.png`, icon `icon.png`) | `art-ie2firestorm/` | `art-ie2blizzard/` |
| home page background (optional, yours) | `backgrounds/ie2firestorm.png\|.jpg\|.webp` | `backgrounds/ie2blizzard.png\|.jpg\|.webp` |
| screenshots | `ie2firestorm-<date>.png` | `ie2blizzard-<date>.png` |

Every region is its own version with its own stem across all **19 built-in retail cartridges** (`cartridge::BUILTIN`, `cartridge::KNOWN`, `cartridge_3ds::KNOWN_3DS`):
- **Inazuma Eleven 2 (DS, 8 editions)**: `ie2firestorm` (`BEEF`), `ie2blizzard` (`BEBF`), `ie2firestorm-en` (`BEEP`), `ie2blizzard-en` (`BEBP`), `ie2firestorm-es` (`BEES`), `ie2blizzard-es` (`BEBS`), `ie2firestorm-it` (`BEEI`), `ie2blizzard-it` (`BEBI`). All 8 share the `"ie2"` save group and have `editor: true` (including direct 6-technique Save Editor editing at `+0x38`). A save group only decides which saves a version can read: the Saves page and the save menu list the cartridge's own saves first (the game code at `0x14` of the save) and the others under « Other versions », and the game starts another version's save only after « Play anyway » (`play(save, force)`; without `force` the Rust side answers `saves.otherVersion`, `saves::other_version`).
- **Inazuma Eleven 1 (DS, 5 editions)**: `ie1` (`YEEF`), `ie1en` (`YEEP`), `ie1it` (`YEEI`), `ie1es` (`YEES`) (all 4 share `"ie1"` saves with `editor: true`, including direct 6-technique Save Editor editing), and Japanese `ie1jp` (`YEEJ`, 2008, labeled **Preview** across all 6 locales, full 3-slot `0x0040`/`0x5580`/`0xAAC0` save reader in `saves.rs`, own `"ie1jp"` save group, and `editor: false` returning `saveEdit.regionNotChecked` on real `INAZUMA_ELEVEN\0` saves). Imported `.sav` and DeSmuME `.dsv` saves are validated in `saves::import_for()` against the active game layout (rejecting empty, damaged, or wrong-game saves in 6 languages) and normalized to 64 KiB.
- **Inazuma Eleven 3 (Nintendo 3DS, Europe, 6 editions — coming in the next release, Preview)**: `ie3ogre` (`AXGP`, EN/FR/DE), `ie3ogre-esit` (`AXGZ`, EN/ES/IT), `ie3bomb` (`AXBP`, EN/FR/DE), `ie3bomb-esit` (`AXBZ`, EN/ES/IT), `ie3spark` (`AXSP`, EN/FR/DE), and `ie3spark-esit` (`AXSZ`, EN/ES/IT). Each edition references its decrypted `.3ds` / `.cci` dump via `<data>/cartridge/<stem>.3ds.path` without duplicating 1.6 GiB files (`cartridge_3ds.rs`, `prepare_3ds.rs`), isolates its compiled module in `<local>/game/3ds-<stem>/ie3_eur.{dll,so,dylib}`, extracted code in `<local>/modules-<stem>/`, build stamp in `<local>/game-<stem>.version`, staged `achievements/achievements.json` beside `clockwork`, native 48 × 48 SMDH icon in `<local>/art-<stem>/icon.png`, and saves + `achievements.json` under `<data>/saves/<stem>/`. In Settings › Display, 3DS exposes `[video] smooth_textures` (default `false`) and omits `Direct3D 12` (`rendererApis(userAgent, true)` in `src/lib/scale.ts`; legacy `video.api = d3d12` values route cleanly to `auto` in `effectiveRendererApi()` and `src-tauri/src/game_settings.rs`) to match `ie-recomp-engine-3ds` (SPIR-V and Metal MSL shaders without DXIL).

Identified DS and 3DS cartridge metadata is cached in `<local>/meta.json` keyed by canonical path, size, and mtime, and NDS ROM extraction streams NitroFS/banner ranges on demand (`nds.rs`). These are the engine's names (the `stem` of each dump in its `config/<game>/dumps.json`). Each engine game builds its own executable (`ie2`, `ie2en`, `ie2es`, `ie2it`, `ie1`, `ie1en`, `ie1it`, `ie1es`, `ie1jp`…: the `stem` of its `game.txt`; its game id when two games of the kit share one, `prepare::Sdk::exe`). The table is built in (`cartridge::BUILTIN`, `KNOWN`) and the kit can change or extend it: `game.txt` `versions=CODE:stem,…` and `games/<game>/dumps.json` (`game_code`, `sha1`, `size`, `variant`, `region` as `FRA`, `EUR`, `ITA`, `ESP`, `JPN`, `stem`, `old_stem`, `title`; `cartridge::merge_kit`). A version the kit names otherwise takes the kit's name and its old files are renamed at startup; a code the launcher does not know becomes a new version of the series with the same first three letters, without the editors.

Older launchers and games used `ie2.*` (and `art/`) and `ie2glace.*`. At each start, `src-tauri/src/rename.rs` renames what it finds under an old name, in the system folders or the `IE_RECOMP_DIR` folder: it never overwrites a file (an old file whose new name is taken stays as it is), never deletes one, makes `[game] save` follow a renamed save, and writes what it did to `logs/rename.log`. Old screenshots keep their names. The game itself, which can be started without the launcher, reads a file under its old name while the new one is missing. A kit whose game still reads `ie2.ini` (its `game.txt` has no `versions=` line) is given `NTR_CONFIG` pointing at the version's settings file.

## Game catalogs (Quiver Launcher, RecompLauncher)

Both catalogs install a **portable archive** from the public releases and read `recomplauncher.json` beside the program ([RecompLauncher's format](https://github.com/elripalda/RecompLauncher/blob/main/docs/DEVELOPERS.md), which Quiver Launcher reads too). The repository's copy, at its root, is put in every archive by the release workflow; `cargo test --lib` (`cli::tests::manifest_matches`) checks it against the program, and it validates against the official schema:

```bash
python3 -c "import json, jsonschema, urllib.request; s = json.load(urllib.request.urlopen('https://recomplauncher.com/schema/recomplauncher.json')); jsonschema.validate(json.load(open('recomplauncher.json')), s); print('ok')"
```

**Settings on the catalog's page**: `recomplauncher.json` declares the game's most useful settings (`settings`, RecompLauncher's "Settings in the launcher", which Quiver Launcher shows too), with the engine's defaults, in plain words matching Settings › Display:

| Group | Setting | Key | Choices (default first in bold) |
|---|---|---|---|
| Screens | Display mode | `video/fullscreen` | **Fullscreen**, Window |
| Screens | Widescreen | `video/widescreen` | **Auto**, 16:9, 16:10, 21:9, Off |
| Screens | Second window | `video/second_window` | **Off**, On |
| Picture | 3D resolution | `video/resolution_3d` | Auto, DS original, **512 × 384 (×2)**, 768 × 576 (×3), 1024 × 768 (×4), 1536 × 1152 (×6), 2048 × 1536 (×8), 2560 × 1920 (×10) |
| Picture | Screen filter | `video/filter` | **Pixels**, Soft, Sharp, LCD |
| Picture | Frame rate | `video/fps_cap` | **60 fps**, 30 fps |
| Picture | 3D at 60 fps | `video/interpolate_3d` | **Off**, On |
| Picture | Texture smoothing | `video/smooth_textures` | **Off**, On |
| Graphics card | Vsync | `video/vsync` | **Auto**, On, Off |
| Graphics card | Renderer | `video/api` | **Auto**, Vulkan, Metal, Direct3D 12 *(DS on Windows)*, Direct3D 11, OpenGL |
| Graphics card | Edge smoothing (anti-aliasing) | `video/post_aa` | **Off**, FXAA, SMAA |
| Graphics card | Upscaling (FSR 1) | `video/upscaler` | **Off**, FSR 1 |
| Sound | Volume | `audio/volume` | slider 0 to 100, step 5, **35** |
| Fast-forward and rewind | Fast-forward speed | `game/fast_forward_speed` | ×2, ×3, **×4**, ×6, ×8, ×10 |
| Fast-forward and rewind | Rewind length | `game/rewind_seconds` | 10, 15, **30**, 60, 90, 120 seconds |

The format has one list of settings per release, but each version reads its own file (`ie2firestorm.ini`, `ie2blizzard.ini`, `ie2firestorm-en.ini`, `ie2blizzard-en.ini`, `ie2firestorm-es.ini`, `ie2blizzard-es.ini`, `ie2firestorm-it.ini`, `ie2blizzard-it.ini`, `ie1.ini`, `ie1en.ini`, `ie1it.ini`, `ie1es.ini`, `ie1jp.ini`, and `ie3*.ini` in `{data}`). So the catalogs write one file, `{data}/catalog-settings.ini` (`config`), and `--play` carries it over (`catalog.rs`): before the game starts, the keys it holds go to the played version's file (`settings_to_game`; a value the game would not accept is skipped); once the game closes, that file's values as the game reads them, pause-menu changes included, go back to `catalog-settings.ini` (`settings_from_game`), so the page shows them after the game and the next version played, of either game, gets them too. Until the player changes a setting on the page or plays once, the file does not exist and nothing is written. The controls, the layout and the other display settings stay in the window and the pause menu. `cli::tests::manifest_matches` checks that the declared keys are exactly `catalog::SETTINGS_KEYS`, that every choice is a value `game_settings.rs` accepts and that every default is the engine's.

**Catalog art**: the cover (600×900), header (920×430) and background (1920×620) images are in `packaging/catalog/`. They hold **no official art** (no LEVEL-5 key art, characters, logo or game screenshots): `scripts/catalog-art.py` draws them from the project's own pieces only, a football pitch, fire-orange and ice-blue gradients in the launcher's colours, a lightning seam and speed streaks, plus the launcher's icon (`packaging/icon-512.png`) and the title "Inazuma Eleven Recomp" in Kanit (`src/assets/fonts/`, SIL OFL). To make them again: `python3 scripts/catalog-art.py` (Pillow and NumPy; same output on every run).

**The archives** (`.github/workflows/version.yml`, `scripts/catalog-package.sh`), in each `launcher-vX.Y.Z` release beside the installer and the single file, which older launchers still update from:

| File | Contents |
|---|---|
| `IE-Recomp-X.Y.Z-Windows-x64.zip` | `IE-Recomp.exe` (the launcher), `sdk/` (the Windows game kit of the latest `game-v*` release), `recomplauncher.json` |
| `IE-Recomp-X.Y.Z-Linux-x64.AppImage` | Tauri's AppImage, built on Ubuntu 22.04, packed again with `sdk/` (the Linux kit) and `recomplauncher.json` at its root (Tauri's `appimage.files` setting copied nothing with tauri-cli 2.13) |
| `IE-Recomp-X.Y.Z-Linux-x64.tar.xz` | The same AppImage, unpacked (`AppRun`, `usr/`, `sdk/`, `recomplauncher.json`) |
| `IE-Recomp-X.Y.Z-macOS-universal.zip` | `IE-Recomp.app` (the universal app), `sdk/` (the macOS game kit beside the app, keeping the app's ad-hoc signature intact) and `recomplauncher.json` |

### Linux AppImage: the media framework

WebKitGTK, the Linux web view, plays audio and video with GStreamer. Up to 0.1.31 the AppImage carried GStreamer's libraries but none of its plugins and no environment to find them: the bundled GStreamer then looked for its plugins in Ubuntu's folder (`/usr/lib/x86_64-linux-gnu/gstreamer-1.0`). On Debian and Ubuntu it found the host's, by luck; on Fedora (`/usr/lib64`), Arch and SteamOS it found nothing, and as soon as the interface played the launcher's music, `autoaudiosink` was missing and the web process aborted (`GStreamer element autoaudiosink not found`, then `g_signal_connect_data: assertion 'G_TYPE_CHECK_INSTANCE (instance)' failed`, SIGABRT in `libwebkit2gtk-4.1.so.0`): a grey window that no longer answered, 1 to 4 seconds after the start. Three things now prevent it:

1. **The plugins are in the AppImage.** `tauri.conf.json` sets `bundle.linux.appimage.bundleMediaFramework`: Tauri's bundler runs linuxdeploy's GStreamer plugin, which copies every plugin of the build machine (`usr/lib/gstreamer-1.0/`, with Tauri's `libgsttauriasset.so` for `asset://`), the plugin scanner (`usr/lib/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner`) and an AppRun hook (`apprun-hooks/linuxdeploy-plugin-gstreamer.sh`) that sets `GST_PLUGIN_SYSTEM_PATH_1_0`, `GST_PLUGIN_PATH_1_0`, `GST_PLUGIN_SCANNER_1_0` and `GST_PTP_HELPER_1_0` inside the AppImage, never on the host. The Linux job installs `gstreamer1.0-plugins-base`, `-good`, `-pulseaudio` and `-alsa` first (`playbin`, `typefind`, `autoaudiosink`, `pulsesink` and `alsasink`, `wavparse`, `audioconvert`, `audioresample`, `volume`, `appsink`). The hook runs before GTK's, which is the one that sets `APPDIR` for an unpacked AppImage (the tarball, the catalogs): the job adds the same fallback at the top of GStreamer's hook when it packs the AppDir again, else GStreamer would look in `/usr/lib/gstreamer-1.0` on the host. The PipeWire plugin is not bundled: PipeWire answers through `pulsesink` (`pipewire-pulse`) and its own plugin needs the host's SPA modules.
2. **The job checks it.** `scripts/check-media-framework.sh` refuses an AppDir, an AppImage (unpacked by `scripts/catalog-package.sh linux`) or a tarball without `coreelements`, `typefindfunctions`, `playback`, `autodetect`, `app`, `audioconvert`, `audioresample`, `volume`, `wavparse` and `pulseaudio`, the plugin scanner, the hook (with its `APPDIR` fallback, pointing inside the AppImage) or AppRun's line that runs it.
3. **The web view does not play audio on Linux.** The launcher plays its music itself (`src-tauri/src/player.rs`: rodio, through ALSA, so PulseAudio and PipeWire through their ALSA plugins; `libasound.so.2` is the host's, linuxdeploy never bundles it). `music_native` tells the interface (`src/lib/music.ts`), which keeps the queue, the loop, the volume (35 by default) and the `music` setting as before and asks for the position twice a second (`player_load`, `player_set`, `player_seek`, `player_status`). Without an audio output, the music is silent and `logs/startup.log` says so once. On Windows the interface still plays it.

And if the web process still ends on its own (a crash, the system taking its memory back), `src-tauri/src/webview_guard.rs` listens to WebKitGTK's `web-process-terminated`: the page is loaded again twice at most, then a plain page says what happened and where the log is; each time is written in `logs/startup.log` (`web view: its process crashed (1); page loaded again`).

**Try it** on a system that has GStreamer's plugins where the bundled GStreamer would look (Debian, Ubuntu), by hiding them:

```bash
./IE-Recomp-X.Y.Z-Linux-x64.AppImage --appimage-extract >/dev/null
bwrap --dev-bind / / --tmpfs /usr/lib/x86_64-linux-gnu/gstreamer-1.0 --tmpfs /usr/lib/x86_64-linux-gnu/gstreamer1.0 \
  env GST_DEBUG=GST_PLUGIN_LOADING:4 squashfs-root/AppRun 2>&1 | grep -o 'squashfs-root/usr/lib/gstreamer-1.0/[a-z0-9]*\.so' | sort -u
```

The window must stay alive (no `autoaudiosink not found`), and the plugins loaded must all come from `squashfs-root/`. On Fedora: `coredumpctl list WebKitWebProcess` shows nothing new after a few minutes with the music on.

The names never contain "Launcher" (the catalogs' pattern is `IE-Recomp-*-Windows-x64.zip`, which must not take `IE-Recomp-Launcher-…-Setup.exe`) and only the version changes. The kit inside is the one published when the launcher release is built: a new kit alone reaches catalog players with the next launcher release. To make an archive by hand: `scripts/catalog-package.sh kit windows build-kit`, then `scripts/catalog-package.sh windows 0.1.31 <ie2-launcher.exe> build-kit/sdk out`.

**The command line** (`src-tauri/src/cli.rs`): one program, as the catalogs ask.

```bash
IE-Recomp --prepare --data <dir> --ie2firestorm=<.nds or .zip> [--ie2blizzard=…] [--ie1=…] [--ie3ogre=<.3ds or .cci>] [--dry-run]
IE-Recomp --play --data <dir> [--game=ie2firestorm|ie2blizzard|ie1|ie3ogre|ie3bomb|ie3spark|<version>]
IE-Recomp --help
```

- **Regions**: `--ie2firestorm`, `--ie2blizzard`, `--ie1`, `--ie3ogre`, `--ie3bomb` and `--ie3spark` take that game's cartridge of any supported region (`cli::accepted_by`: the versions sharing the game's family): Firestorm `BEEF`, `BEEP`, `BEES` or `BEEI`; Blizzard `BEBF`, `BEBP`, `BEBS` or `BEBI`; Inazuma Eleven `YEEF`, `YEEP`, `YEEI`, `YEES` or `YEEJ`; and Inazuma Eleven 3 `AXGP`/`AXGZ`, `AXBP`/`AXBZ` or `AXSP`/`AXSZ`. The header picks the version, so the catalogs keep one input per game. Each version also has its own option, named after its files' stem (`--ie2firestorm-en`, `--ie2firestorm-es`, `--ie2firestorm-it`, `--ie2blizzard-en`, `--ie2blizzard-es`, `--ie2blizzard-it`, `--ie1en`, `--ie1it`, `--ie1es`, `--ie1jp`, `--ie3ogre-esit`, `--ie3bomb-esit`, `--ie3spark-esit`), for a player who keeps several regions; `--game=<stem>` plays that one, `--game=ie2firestorm` the Firestorm that is built (the one played last first). `wrong-input` lines name the option given and the cartridges it takes ("Choose your Inazuma Eleven 2: Fire Storm (France, Europe, Spain or Italy) cartridge (BEEF, BEEP, BEES or BEEI)"); a region the launcher does not know says so ("This cartridge's region (Germany, BEED) is not supported yet"). A recognised cartridge whose region the kit does not build yet stops `--prepare` with exit code 1 ("does not build Inazuma Eleven 2: Firestorm (Europe) yet"); without options, the kept copies waiting for such a kit are skipped.
- `--prepare` builds the versions given (none: those whose cartridge copy is kept) exactly like the window's first launch (`prepare.rs`), without a window and with the kit in the archive. It prints `progress <0..1> <text>` lines (`progress 1 Already built` when the same cartridge is already built with this kit), `wrong-input <id> <reason>` for a cartridge that is not the one asked for (exit code 2: the catalog asks for that file again), and on any other failure the log's path then the reason on stderr (exit code 1; 3: a mistake on the command line). It removes `game/prepared.txt` before it builds and writes it at the end: the manifest's `done`. `--dry-run` checks the kit, the cartridges' headers and their SHA-1 (`recognised <title> (<code>, <stem>): SHA-1 …`), and says what it would build and with which game of the kit (`would build … with the kit's ie2en`).
- `--play` starts the version's game with the save played last (or a new one), like the window's Play, waits for it and exits with its code. A game not built yet: under RecompLauncher (`RECOMPLAUNCHER_VERSION` set), exit code 4, explained by `exit_codes`; anywhere else (Quiver Launcher, which never runs `--prepare`), the window opens instead, on the same data folder, and its first launch asks for the cartridge.
- Without `--prepare` or `--play`, the window opens (Quiver's "open the game's own launcher"), on the same data folder when `--data` is given.
- On Windows the launcher is a GUI program: the catalogs read its output through the pipes it inherits; started from a terminal, it attaches to that terminal's console.

**Managed mode** (`src-tauri/src/catalog.rs`): with `RECOMPLAUNCHER=1`, `RECOMPLAUNCHER_DATA` or `--data`, the launcher never asks GitHub for updates nor downloads a kit (`updates.managed`), takes the kit in the archive (`sdk/` beside the program or at the AppImage's root), writes everything in the data folder (`Paths::catalog`: settings, saves, mods, screenshots, logs, `cartridge/`, `game/`, the web view's `webview/`), and Settings › Updates says "Managed by RecompLauncher" (or "by your game launcher" for Quiver, which does not say its name). In the browser, `?managed=1` shows that page. The one download left is the Windows compiler (`toolchain.txt` of the kit, about 190 MB, once, into the data folder), with `progress` lines.

**Portable copies** (`src-tauri/src/updates.rs`, `portable`): only the installer's copy updates itself. A portable copy never asks GitHub (`update_status` answers `portable` with no request) and refuses the launcher and kit updates (`updates.portable`); the first kit download, which prepares the game, stays. Settings › Updates and What's new say "Portable version: updates are off" with a button to the releases page (`open_link("releases")`); in the browser, `?portable=1` shows it. A copy is portable, from the most explicit sign to the least (`is_portable_exe`, read once at startup and logged as `[updates] portable copy`):

1. its file name contains `-Portable` (any case: `IE-Recomp-Launcher-X.Y.Z-Windows-x64-Portable.exe`), or is one of the single file's names up to 0.1.27 (`ie-recomp-windows.exe`, `ie-recomp-linux`); an update keeps the file's name, so this stays true;
2. a file named `portable` or `portable.txt` sits beside the program (a renamed file, a packager);
3. it is a catalogs' archive run outside its catalog: `recomplauncher.json` or `sdk/version.txt` beside it, or the kit at the AppImage's root (inside a catalog, managed mode wins);
4. on Windows, in a release build: no `uninstall.exe` beside the program. The NSIS installer always writes it next to the program it registers in "Add or remove programs", so this is the installer's registry entry, read without the registry. Development builds skip this rule.

To check by hand: rename the built program `…-Portable` (or put a `portable` file beside it), start it, and see `[updates] portable copy` in its output and no `[updates] asking GitHub` line.

**Try it as a catalog does** (Linux, with a kit and your cartridge):

```bash
mkdir -p /tmp/ie && cd /tmp/ie && cp <ie2-launcher> ie-recomp && cp -R <kit> sdk && cp <repo>/recomplauncher.json .
RECOMPLAUNCHER=1 ./ie-recomp --prepare --data /tmp/ie/recompdata --ie2firestorm=<cartridge.nds>
RECOMPLAUNCHER=1 ./ie-recomp --play --data /tmp/ie/recompdata --game=ie2firestorm
```

Then try the release in the catalogs themselves before submitting: RecompLauncher, Settings › Developers › Developer tools › "Add a build"; Quiver Launcher, "From a git repository". The catalog icon is `packaging/icon-512.png` (the launcher's own icon, 512×512).

## macOS (roadmap 2.7.c, published and tested on Apple silicon)

The macOS launcher is built at each push by the `macos` job of `.github/workflows/version.yml` (free: this repository is public) as both the disk image `IE-Recomp-Launcher-X.Y.Z-macOS-universal.dmg` and the catalog archive `IE-Recomp-X.Y.Z-macOS-universal.zip` (`IE-Recomp.app`, `sdk/` beside it and `recomplauncher.json`). Tested on a MacBook Air M1 (Apple silicon); Intel Macs should work too. Both join a release when the repository variable `MACOS_RELEASE` is `true` (with the published macOS game kit, `IE-Recomp-Game-Kit-X.Y.Z-macOS-universal.zip` / `ie-recomp-kit-X.Y.Z-macos.zip`, gated by `MACOS_KIT` in the engine repository).

- **One universal app** (Apple silicon and Intel, macOS 11 or later): `npx tauri build --target universal-apple-darwin --bundles app,dmg`, with both Rust targets (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`). `src-tauri/tauri.macos.conf.json` adds the macOS settings to `tauri.conf.json` (Tauri merges it on macOS only): the `app` and `dmg` bundles, `minimumSystemVersion` 11.0 and an **ad hoc** signature (`signingIdentity: "-"`). Without an Apple Developer ID (99 $ a year) the app is not notarized: Gatekeeper asks once, at the first launch (player guide, "On a Mac"). Without any signature, Apple silicon would call the app "damaged".
- **The game is compiled on the player's Mac** with Apple's `c++` from the Command Line Tools (prepare.rs: `c++ --version` first; without the tools, macOS opens its install window by itself and the launcher shows `prepare.compilerMissing`, which names `xcode-select --install`). The kit's SDL3 (`libSDL3.0.dylib`) is copied next to the game, found through `-rpath @executable_path`; no `-no-pie` (Apple silicon only runs position-independent programs, so a savestate lasts as long as the game runs).
- **Native Metal GPU shaders (next release)**: `video/api = metal` (also picked automatically by `auto` on macOS) unlocks FXAA, SMAA and AMD FSR 1 natively on Apple silicon without requiring Vulkan / MoltenVK.
- **Updates**: the kit updates as elsewhere. The launcher cannot replace a running app: the update downloads the new `.dmg` (checked against the release's SHA-256), opens it in the Finder (`open`), and closes; the player drags the app onto Applications (updates.rs, `Placed::DiskImage`).
- **Folders**: `~/Library/Application Support/IE Recomp` (data and local folder), `~/Pictures/IE Recomp` (screenshots). WKWebView has no per-window data folder: the development launcher shares the web view's local storage (language, music, gamepad) with an installed one on the same Mac.
- **Music**: the launcher's music is WAV played by WKWebView through Tauri's asset protocol (no GStreamer, unlike the Linux AppImage). **Discord**: the socket `discord-ipc-N` is looked for in every candidate folder, `TMPDIR` (macOS's per-user folder) included.
- **Checked on Apple silicon (MacBook Air M1)**: Gatekeeper's first launch, the music, the gamepad in the web view, the compile with the Command Line Tools, the game's window, sound and controllers (SDL3), Discord's presence. Intel Macs remain untested on hardware.

To check the macOS code from Linux without a Mac: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, then `cargo check --target aarch64-apple-darwin --all-targets` in `src-tauri` (a crate compiles a small Objective-C file in its build script: point `CC_aarch64_apple_darwin` and `AR_aarch64_apple_darwin` at a stand-in that writes empty files, as only the Rust code is checked).

## Android (roadmap 2.7.e, private)

The Android app is private for now (the owner's choice, 2026-12-11): the page is hidden (`ANDROID_PAGE = false` in `src/pages/settings/sections.ts`), and the player docs and release notes do not offer it. The code stays and is tested. When shown, Settings › Android makes the Android app of the version played, on the player's PC, from the game they prepared (`src-tauri/src/android.rs`, `apk.rs`; the engine's `docs/development/ANDROID.md`). Nothing of the game is downloaded:

1. **The kit's Android add-on**, `ie-recomp-kit-X.Y.Z-android.zip` of the same `game-vX.Y.Z` release (`Release::android_asset`, checked against `sha256sums.txt`), unpacked into `<local>/android/kit/`: `android/runtime.apk` (the app without the game), `android/sdl3/` (headers, `libSDL3.so`), `android/ndk.txt` (the pinned NDK: revision, folder, API level, then `<host>=<url> <size> <sha1>`), `android/ndk-license.txt`. `IE_RECOMP_ANDROID_KIT` names an unpacked add-on to use in place (development).
2. **The NDK's licence**: the page shows its whole text; only the player's "I accept" writes `<local>/android/accepted` (the NDK revision and the SHA-256 of the text). Nothing of the NDK is downloaded before; a new text asks again.
3. **The NDK** (r29, about 830 MB) is downloaded from Google, checked by size and SHA-1, and only the compiler of this PC and the ARM64 sysroot are unpacked into `<local>/android/ndk/` (`keep_ndk_entry`; links made again on Linux and macOS).
4. **The game**: `ntr-recomp` again from the code modules, then every source compiled by the NDK's `clang++ --target=aarch64-linux-android24 -fPIC` (same flags as the PC build otherwise, `prepare::compile_jobs`), linked into `libmain.so` (`-shared -lSDL3 -landroid -llog -static-libstdc++ -Wl,-z,max-page-size=16384`).
5. **The `.iemod` game module**: instead of a standalone per-game APK, the launcher packages a signed dynamic game module (`<data>/android/<stem>.iemod`, decision 0010) holding `module.json` (ABI v1, `host_only = true`, SHA-256 digests), `lib/arm64-v8a/lib<stem>.so`, `game/<stem>.pak`, and `game/achievements/`, signed with the PC's ECDSA P-256 key (`<data>/android/signing-key.txt`, `0o600` permissions) for import into the single IE Recomp Android host app.

## Check

Run all checks from the repository root (also executed by `.github/workflows/ci.yml`):

```bash
npm test                                                       # i18n + log hygiene + Node 22 frontend & comfort tests + tsc -b + release notes
node scripts/check-i18n.mjs --strict-orphans                   # 3-way i18n check (locale parity, error.rs bijection, static t() keys, 0 orphans)
node scripts/check-version-notes.mjs                           # release notes presence and cross-language bullet/subsection parity
node scripts/check-log-hygiene.mjs                             # blocks RecompLauncher Troubleshoot trigger words in normal log lines
python3 -m unittest discover -s scripts/tests -p 'test_*.py'   # Python helper tests (VirusTotal scanner)
cargo test --manifest-path src-tauri/Cargo.toml --lib          # Rust unit tests (saves, save editor, DS/3DS prep, updates, CLI, cloud)
npm run build                                                  # production interface (dist/)
npm run tauri build                                            # full application and installer (NSIS on Windows, .app/.dmg on macOS)
```

## Layout

| Folder / file | Contents |
|---|---|
| `src/styles/` | Stylesheets, loaded in order by `index.css`. Every colour, text size, corner and duration comes from `tokens.css`; `npm test` fails on a value written elsewhere (`scripts/check-style.mjs`) |
| `src/icons/` | Icons drawn for the project |
| `src/app/` | What `App.tsx` is made of: the saves, the mods, the search |
| `src/components/` | Top bar, tabs, footer, menus, dialogs (`useDialogFocus`), `SaveEditor.tsx`, `VirtualList.tsx`, building blocks (`ui.tsx`); `account/` (account, cloud saves) and `online/` (Multiplayer side) |
| `src/pages/` | One page per tab (`Home`, `Saves`, `Mods`, `Achievements`, `Gallery`, `Editor`, `Settings` with one file per section in `settings/`) |
| `src/lib/` | Cartridge/title helpers (`cartridges.ts`), dual-name search (`search.ts`), display/renderer rules (`scale.ts`), formatting, errors, music playback, update cache, gamepad/modal navigation, virtual list math |
| `src/i18n/` | Translations (`locales/{en,fr,it,ja,es,de}.json`, plus the community's; `sources/` is written by `npm run i18n:record`) and release notes (`notes/{en,fr,it,ja,es,de}.md`) |
| `src/data/` | Data types, Tauri IPC wrappers (`source.ts`, `saveEdit.ts`), license inventory (`licenses.json`), browser mocks |
| `src/comfort.test.mjs` | Automated unit tests for comfort/UX helpers, 6-technique Save Editor state, and 3DS renderer fallback (run by `npm test`) |
| `src-tauri/` | Rust backend: the commands the interface calls (`commands/`, by subject), folders, streaming NDS reader (`nds.rs`), DS & 3DS cartridges/prep (`cartridge.rs`, `cartridge_3ds.rs`, `prepare.rs`, `prepare_3ds.rs`), saves & save editor (`saves.rs`, `save_edit.rs`), updates (`updates.rs`), catalog CLI (`cli.rs`, `catalog.rs`), bug reports (`report.rs`) |
| `recomplauncher.json`, `packaging/`, `scripts/catalog-package.sh` | Game catalog manifest, original catalog art, and portable archive scripts |
| `scripts/check-i18n.mjs`, `scripts/check-style.mjs`, `scripts/check-version-notes.mjs`, `scripts/check-log-hygiene.mjs` | Automated i18n, style, release-notes parity, and log-hygiene checks |
| `scripts/test-frontend.mjs`, `scripts/virustotal_scan.py`, `scripts/tests/` | Zero-dependency Node 22 frontend test suite, Python VirusTotal CI scanner |
| `scripts/licenses.mjs`, `THIRD_PARTY_NOTICES.md` | `npm run licenses`: rewrites `src/data/licenses.json` (Settings › About) from `cargo metadata` and `node_modules`; root third-party notices summary |
| `CODE_SIGNING.md`, `docs/signing.md` | Public SignPath Foundation code signing policy and setup checklist |

## Translate the launcher

Anyone can add their language, without knowing how to program: see [docs/adding-a-language.md](adding-a-language.md).

## Fonts

Kanit and Barlow Semi Condensed, under the free SIL OFL 1.1 licence (`src/assets/fonts/`).
