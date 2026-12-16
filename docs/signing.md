# Code signing and VirusTotal

Windows warns that the launcher is « potentially dangerous » because it is not signed. Two things
answer that (decision 0008, roadmap 2.6 / 2.7), both in the release workflow
[`.github/workflows/version.yml`](../.github/workflows/version.yml) and both **off until the owner
adds the keys below**: without them a release is published exactly as before.

| What | Where in the workflow | Needs |
| --- | --- | --- |
| Each published file is sent to VirusTotal; a `IE-Recomp-Launcher-X.Y.Z-VIRUSTOTAL.txt` summary file is uploaded and a « VirusTotal » section with each file's SHA-256 and report link is added at the end of the release notes | job `virustotal`, script [`scripts/virustotal_scan.py`](../scripts/virustotal_scan.py) | secret `VIRUSTOTAL_API_KEY` |
| The Windows launcher (`ie2-launcher.exe`, which becomes `-Portable.exe` and `IE-Recomp.exe` in the catalog zip), its NSIS installer (`-Setup.exe`), and any `.msi` installer are signed by SignPath Foundation before packaging and checksumming | job `windows`, steps « Prepare Windows files for SignPath signing » to « Put the signed files in place and verify signatures » | secret `SIGNPATH_API_TOKEN`, variables (or secrets) `SIGNPATH_ORG_ID`, `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_SIGNING_POLICY_SLUG` |

Secrets and variables are added in the repository on GitHub: **Settings › Secrets and variables ›
Actions**, tab **Secrets** (hidden values) or **Variables** (visible values), **New repository
secret / variable**.

> Legacy variable names `SIGNPATH_ORGANIZATION_ID` and `SIGNPATH_POLICY_SLUG` remain accepted as
> fallbacks in `version.yml`, and `SIGNPATH_ORG_ID` / `SIGNPATH_PROJECT_SLUG` /
> `SIGNPATH_SIGNING_POLICY_SLUG` work whether stored as repository **Variables** or **Secrets**.
> Signing runs only when all four values are present; partial or missing configuration logs a
> notice/warning and skips signing without failing the build.

## VirusTotal (5 minutes)

1. Create a free account at <https://www.virustotal.com/gui/join-us> and confirm the e-mail.
2. Open your profile menu (top right) › **API key** and copy the key.
3. In the launcher repository: **Settings › Secrets and variables › Actions › New repository
   secret**, name `VIRUSTOTAL_API_KEY`, value: the key.

That is all: the next release runs the `virustotal` job after the Windows, Linux and macOS jobs.
It downloads the release's files (excluding `*.txt` checksums/summaries), checks `GET /api/v3/files/{sha256}`
first to reuse existing reports when available, submits unseen files (up to 32 MiB directly to
`/api/v3/files`, larger ones up to 650 MiB through a one-time `/api/v3/files/upload_url`), handles
HTTP 409 concurrent submissions by polling `GET /api/v3/files/{sha256}`, stops polling immediately
on permanent 4xx errors, waits up to 20 minutes for pending analyses, uploads
`IE-Recomp-Launcher-<version>-VIRUSTOTAL.txt` (containing `<sha256>  <filename>  <permalink>  (<result>)`),
and appends or replaces the section starting with `<!-- virustotal -->` in the release notes (and
job summary). The step that rewrites release notes from `src/i18n/notes/` normalizes line endings
and keeps that section intact.

- **Free key limits:** 4 requests a minute, 500 a day (and a monthly quota). `scripts/virustotal_scan.py`
  enforces a minimum 16-second interval between API requests (`--interval` / `VT_INTERVAL`) and
  respects HTTP 429 `Retry-After` (default fallback 60 seconds, `--retry-429-wait`). A release with
  6 files uses roughly 12 to 60 requests. The free key is for non-commercial use, which this
  project is.
- **Never blocks a release:** the job runs after the release is published, has
  `continue-on-error: true`, a 45-minute timeout, and `scripts/virustotal_scan.py` exits 0 on
  VirusTotal API or network errors (listing unchecked files with their SHA-256 and permalink).
- **By hand, without a key:**
  ```bash
  python3 scripts/virustotal_scan.py --dry-run --markdown out.md --summary-file out.txt <files...>
  ```
  writes both the Markdown section and the plain-text SHA-256 + permalink summary with zero network
  calls. With `VIRUSTOTAL_API_KEY` set, run the same command without `--dry-run`.
- **Unit tests:**
  ```bash
  python3 -m unittest discover -s scripts/tests -p 'test_*.py' -v
  ```
- A few engines flagging a new unsigned program is common (« false positives »); signing and time
  reduce them. A file can be submitted as a false positive to each engine's vendor from its report.

## SignPath Foundation (free code signing for open source)

SignPath Foundation gives open-source projects a code signing certificate and the SignPath.io
service for free. Their conditions (<https://signpath.org/terms>, read in December 2026):

- OSI-approved licence for all components (MIT here), no proprietary code, no malware or
  unwanted software; the project is maintained and already released in the form to be signed.
- A public **« Code signing policy »** on the project home page and on the download / release
  pages, with the line « Free code signing provided by SignPath.io, certificate by SignPath Foundation »,
  the team roles (committers, reviewers, approvers) and a privacy statement. Done:
  [`CODE_SIGNING.md`](../CODE_SIGNING.md), the
  [README's « Code signing policy »](../README.md#code-signing-policy) (with localized summaries in
  `docs/lang/`), and [`SECURITY.md`](../SECURITY.md), linked from « Downloads » and from the
  VirusTotal section of each release.
- Binaries built from source automatically (GitHub Actions, GitHub-hosted runners: SignPath checks
  that every job leading to the signing request ran on them, and `version.yml` grants `actions: read`
  so SignPath's connector can download the unsigned artifact) and **each release approved by hand**
  by an approver in SignPath.
- File metadata: the product name must match the project name and the product version must be
  consistent. Tauri writes `productName` (« Inazuma Eleven Recomp ») and `version` from
  `src-tauri/tauri.conf.json` and `Cargo.toml` into the `.exe`: name the SignPath project the same
  way, or mention it in the application.
- Multi-factor authentication (2FA) on GitHub and on SignPath for everyone in the team.
- Points to check before applying: the launcher ships the fire and ice backgrounds of
  `src/assets/backgrounds/` (LEVEL-5's characters and logo, not under the MIT licence, see the
  README's « License »), and the game kit is downloaded separately, not built into the signed files.
  SignPath may ask about the backgrounds: mention it transparently in the application, or be ready
  to replace/remove them from the signed build.

### Scope across IE Recomp repositories

- **`NassCT/ie-recomp` (this repository):** primary entry point distributed to players (Windows
  `.exe` launcher & NSIS installer, plus `.msi` if enabled). Both SignPath code signing and
  automatic VirusTotal scanning live in `.github/workflows/version.yml`.
- **`NassCT/ie-recomp-engine` & `NassCT/ie-recomp-engine-3ds`:** build the open-source game kits
  (`ie-recomp-kit-*.zip` containing `ntr-recomp`, runtime sources, SDL3) and publish them to
  `NassCT/ie-recomp` releases (`game-vX.Y.Z`). Signing the launcher first eliminates the Windows
  SmartScreen warning players see on download and install; engine kit tools can be added to a
  second SignPath project later once the launcher project is approved.

### Steps for the owner

1. **Apply** at <https://signpath.org/apply> (check the exact fields on their form):
   - project name: IE Recomp (Inazuma Eleven Recomp launcher);
   - repository / project URL: <https://github.com/NassCT/ie-recomp>;
   - home page and download page: <https://github.com/NassCT/ie-recomp> and
     <https://github.com/NassCT/ie-recomp/releases>;
   - licence: MIT;
   - short description: an open-source launcher for a PC recompilation of the Nintendo DS game
     Inazuma Eleven; the player provides their own cartridge, the project ships no game data;
   - build system: GitHub Actions on GitHub-hosted runners, workflow `.github/workflows/version.yml`;
   - files to sign: Windows PE files (`.exe`: the launcher and its NSIS installer; optional `.msi`);
   - code signing policy URL: <https://github.com/NassCT/ie-recomp/blob/main/CODE_SIGNING.md>
     (also summarized at <https://github.com/NassCT/ie-recomp#code-signing-policy>);
   - maintainer and contact: NassCT, an e-mail address you read.
2. **Wait for their answer.** Once accepted, SignPath creates the organization and the project;
   in SignPath:
   - add the predefined **GitHub.com trusted build system** to the organization and link it to
     the project;
   - in the signing policy (e.g. `release-signing`): add yourself as **approver** (manual
     approval);
   - configure the project's default **artifact configuration**: because the workflow uses two-step
     signing (first signing `ie2-launcher.exe`, then bundling the signed binary into the NSIS
     installer with `--no-binary-patching`, then signing `*-setup.exe`), each signing request
     receives a zip containing one `.exe` file. A single `*.exe` wildcard rule covers both requests:

     ```xml
     <?xml version="1.0" encoding="utf-8"?>
     <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
       <zip-file>
         <pe-file path="*.exe">
           <authenticode-sign/>
         </pe-file>
       </zip-file>
     </artifact-configuration>
     ```

     *(If `.msi` bundling is enabled later in `tauri.conf.json`, add a separate MSI artifact
     configuration or matching `<msi-file>` rule.)*
   - create an **API token** for a CI user (submitter role on the project).
3. **In the GitHub repository** (`NassCT/ie-recomp` › **Settings › Secrets and variables › Actions**):
   - **Secret** `SIGNPATH_API_TOKEN`: the SignPath CI submitter API token;
   - **Variable** `SIGNPATH_ORG_ID`: the SignPath Organization ID (UUID);
   - **Variable** `SIGNPATH_PROJECT_SLUG`: the SignPath project slug (e.g. `ie-recomp`);
   - **Variable** `SIGNPATH_SIGNING_POLICY_SLUG`: the SignPath signing policy slug (e.g. `release-signing`).
   - Verify multi-factor authentication (2FA) is enabled on both GitHub and SignPath.
4. **Next release:** the Windows job performs **two-step signing** so both the installed
   `ie2-launcher.exe` (packed inside the NSIS installer) and the NSIS installer itself are signed:
   1. Builds `ie2-launcher.exe` (`tauri build --no-bundle`) and submits Signing Request #1 to
      SignPath (waits up to 1 hour for your manual approval, then verifies its Authenticode
      signature).
   2. Bundles the already-signed `ie2-launcher.exe` into the NSIS installer
      (`tauri bundle --bundles nsis --no-binary-patching`, preserving the inner signature) and
      submits Signing Request #2 for `*-setup.exe` (waits up to 1 hour for your manual approval,
      removes the unsigned setup binary, verifies the signed installer's Authenticode signature,
      and publishes the release).
   Signing runs only on release pushes (`publish == 'true'`), never on non-release pushes;
   removing `SIGNPATH_ORG_ID` (or `SIGNPATH_API_TOKEN`) cleanly disables signing again.

### Notes and limits

- Two-step signing ensures the installed `ie2-launcher.exe` inside the NSIS installer has a valid
  Authenticode signature (avoiding SmartScreen prompts when launching the installed app), at the
  cost of approving two SignPath signing requests per release (one for `ie2-launcher.exe`, one for
  `*-setup.exe`). The `windows` job timeout is set to 150 minutes to accommodate both approvals.
- The SignPath action is pinned to the commit SHA of its release v3.2
  (`a2c5b60d9c75f073142b653c354b632eedce097b`); update the SHA when upgrading to a newer release.
- Untested end-to-end against SignPath.io until the SignPath Foundation application is approved
  (artifact configuration matching and signed zip filenames).
