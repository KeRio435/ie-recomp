# Code Signing Policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

> **Current status:** This policy and the CI signing pipeline are in place in preparation for SignPath Foundation open-source approval. Until the application is approved and the SignPath credentials are enabled by the maintainer, Windows release files remain unsigned.

## Team roles

| Role | Members | Responsibilities |
| --- | --- | --- |
| **Committers** | [NassCT](https://github.com/NassCT) | Author changes to the launcher source code and CI workflows in this repository. |
| **Reviewers** | [NassCT](https://github.com/NassCT) | Review code, dependencies, and release changes prior to publication. |
| **Approvers** | [NassCT](https://github.com/NassCT) | Manually review and approve every code signing request in SignPath for each official release. |

All committers, reviewers, and approvers enforce multi-factor authentication (2FA) on both GitHub and SignPath.

## Signed artifacts and build integrity

- **Scope:** Only official Windows release binaries built from this repository — the launcher executable (`ie2-launcher.exe`, published as `-Windows-x64-Portable.exe` and `IE-Recomp.exe` in the catalog archive), the Windows NSIS installer (`-Windows-x64-Setup.exe`), and any `.msi` installer if enabled — are submitted to SignPath for Authenticode signing.
- **Automated build provenance:** All signed binaries are built exclusively from source on GitHub-hosted runners by [`.github/workflows/version.yml`](.github/workflows/version.yml) on pushes to `main` that publish a new version tag (`launcher-vX.Y.Z`).
- **Exclusions:** Binaries built on developer machines, pull requests, forks, third-party executables, and game data (the project contains and distributes no ROMs or proprietary game files) are never signed.
- **Verification:** CI verifies the Authenticode signature (`Get-AuthenticodeSignature`) of every file returned by SignPath before creating release archives and SHA-256 checksums.

## Privacy policy

The IE Recomp launcher collects **no telemetry**, contains **no analytics or tracking**, and transmits **no personal data** to the project or third parties.

The program only performs network activity in the following cases:

1. **Updates and game kit downloads:** Connects to GitHub (`api.github.com` / `github.com/NassCT/ie-recomp`) to check for launcher and open-source game kit updates and download them with SHA-256 verification. Automatic update checks can be disabled in **Settings › Launcher**, and portable / catalog-managed copies never check for updates.
2. **Discord Rich Presence:** Communicates over local IPC with the Discord desktop application already running on the user's machine to display game status while playing. When Discord is not running, nothing is sent.
3. **Bug reports (opt-in only):** Sends a bug report payload (description, optional logs/screenshots, and version metadata) to the project's Discord bot **only** when the user explicitly fills out and submits the **Report a bug** form.

4. **IE Recomp account (optional, off by default):** Only when the user signs in (Discord, Google or e-mail), the launcher talks to the project's server (`api.ierecomp.com`) for that account: sign-in, cloud copies of saves the user chooses to sync, and online play. The data kept and the user's rights (export, deletion) are described in the server's privacy page (`https://api.ierecomp.com/privacy`). Without an account, nothing is sent.

For GitHub, Discord and Google, please refer to their respective privacy policies.

## Release verification and VirusTotal

Every official release published on [GitHub Releases](https://github.com/NassCT/ie-recomp/releases) includes:

- **SHA-256 checksums:** `IE-Recomp-Launcher-<version>-SHA256.txt`, verified automatically by the launcher's updater before installing any update or game kit.
- **Automated VirusTotal scans:** Every published release artifact is submitted automatically to [VirusTotal](https://www.virustotal.com) by [`scripts/virustotal_scan.py`](scripts/virustotal_scan.py) once the `VIRUSTOTAL_API_KEY` secret is configured. Each artifact's SHA-256 hash, engine summary, and public VirusTotal permalink are appended to the release notes and attached as `IE-Recomp-Launcher-<version>-VIRUSTOTAL.txt`.

## Related documentation

- [README — Code signing policy](README.md#code-signing-policy)
- [Security policy](SECURITY.md)
- [Maintainer setup guide for SignPath and VirusTotal](docs/signing.md)
- [License](LICENSE)
