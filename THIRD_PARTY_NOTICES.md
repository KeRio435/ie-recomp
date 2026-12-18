# Third-Party Notices

This document summarizes the third-party open-source components, fonts, and companion engine ecosystems used by **Inazuma Eleven Recomp (IE Recomp) Launcher**, together with license compliance notes for [SignPath Foundation](https://signpath.org) open-source code signing.

## Project license & SignPath Foundation compliance

- **Launcher license:** All source code and shipped assets in this repository are licensed under the [MIT License](LICENSE) (`Copyright (c) 2026 NassCT`).
- **No game data or proprietary assets:** This repository and its binary releases contain **no ROMs, no saves, no encryption keys, and no copyrighted LEVEL-5 or Nintendo assets**. Game icons, artwork, and music displayed in the launcher are extracted locally at runtime from the player's own cartridge. Documentation comparison screenshots in `docs/media/` are not bundled into the application.
- **License compatibility:** Every shipped runtime dependency in the launcher uses an OSI-approved permissive license (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, ISC, Zlib, BSL-1.0, CC0-1.0, Unlicense, Unicode-3.0), weak file-level copyleft (MPL-2.0, unmodified upstream crates), or the SIL Open Font License 1.1. The launcher ships **zero GPL/LGPL/AGPL dependencies**.
- **Code signing policy:** See [CODE_SIGNING.md](CODE_SIGNING.md) and [SECURITY.md](SECURITY.md) for SignPath Foundation signing scope, maintainer roles, VirusTotal verification, and privacy commitments.

## Complete launcher dependency inventory

The machine-readable list of every runtime dependency built into the launcher is maintained in:

- [`src/data/licenses.json`](src/data/licenses.json) — **333 Rust crates** (resolved from `src-tauri/Cargo.lock` for the Windows `x86_64-pc-windows-msvc` target, with platform-specific direct crates listed in `direct.rust`) and **10 JavaScript runtime packages** (resolved from `package.json` / `node_modules`).

This inventory is regenerated directly from lockfiles via `node scripts/licenses.mjs` (`npm run licenses`) and displayed inside the application under **Settings › Credits**.

## Core launcher frameworks

### Tauri 2 ecosystem (Apache-2.0 OR MIT)

- `tauri`, `tauri-plugin-dialog`, `@tauri-apps/api`, `@tauri-apps/plugin-dialog` — Copyright The Tauri Programme within The Commons Conservancy ([tauri.app](https://tauri.app)).

### React & frontend ecosystem (MIT)

- `react`, `react-dom`, `scheduler` — Copyright Meta Platforms, Inc. and affiliates ([react.dev](https://react.dev)).
- `i18next`, `react-i18next` — Internationalization framework (MIT).

### Notable Rust runtime crates

- Direct runtime crates include `arboard`, `crc32fast`, `dirs`, `encoding_rs`, `image`, `p256`, `png`, `rand_core`, `reqwest`, `semver`, `serde`, `serde_json`, `sha1_smol`, `sha2`, `zip`, `windows-sys` (Windows), and `rodio` / `webkit2gtk` (Linux). Full versions and SPDX expressions are listed in [`src/data/licenses.json`](src/data/licenses.json).
- Unmodified transitive MPL-2.0 crates (`cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`) are linked as upstream Cargo packages from crates.io; their upstream source repositories remain publicly available under the Mozilla Public License 2.0.

## Bundled fonts (SIL Open Font License 1.1)

The launcher bundles two open-source font families in `src/assets/fonts/`, each accompanied by its full SIL OFL 1.1 license text:

- **Kanit** — Copyright 2020 The Kanit Project Authors ([github.com/cadsondemak/kanit](https://github.com/cadsondemak/kanit)) — [`src/assets/fonts/OFL-Kanit.txt`](src/assets/fonts/OFL-Kanit.txt)
- **Barlow Semi Condensed** — Copyright 2017 The Barlow Project Authors ([github.com/jpt/barlow](https://github.com/jpt/barlow)) — [`src/assets/fonts/OFL-BarlowSemiCondensed.txt`](src/assets/fonts/OFL-BarlowSemiCondensed.txt)

## Companion game engine & kit ecosystem

The launcher downloads open-source game kits built from the companion engine repositories [`NassCT/ie-recomp-engine`](https://github.com/NassCT/ie-recomp-engine) (Nintendo DS) and [`NassCT/ie-recomp-engine-3ds`](https://github.com/NassCT/ie-recomp-engine-3ds) (Nintendo 3DS). Each kit ships its own full license texts in its `licenses/` directory / `THIRD_PARTY.md`, covering:

- **SDL3** — zlib License, Copyright Sam Lantinga ([libsdl.org](https://libsdl.org)).
- **Dear ImGui** — MIT License, Copyright Omar Cornut ([github.com/ocornut/imgui](https://github.com/ocornut/imgui)).
- **AMD FidelityFX FSR 1** and **SMAA** — MIT License.
- **Nintendo DS recompilation base:** [ie3ogre-nds-recomp](https://github.com/matheus2x/ie3ogre-nds-recomp) (MIT License, matheus2x) and [ds-decomp (`dsd`)](https://github.com/AetiasHax/ds-decomp).
- **Nintendo 3DS recompilation base:** [Clockwork](https://github.com/watchmakerers/clockwork), [Zakuro](https://github.com/fearkov/zakuro), and [ctrnative](https://github.com/zeranemesis/ctrnative) (MIT License).
- **Pause-menu & HD text mod fonts:** Atkinson Hyperlegible, Rubik, and Noto Sans JP (SIL Open Font License 1.1).

## Related documentation

- [LICENSE](LICENSE)
- [CODE_SIGNING.md](CODE_SIGNING.md)
- [SECURITY.md](SECURITY.md)
- [src/data/licenses.json](src/data/licenses.json)
