# Security

## Report a vulnerability

Please **do not open a public issue** for a security problem. Use GitHub's private report instead: the **Security** tab of this repository, then **Report a vulnerability**. Only the maintainers see it.

Say what the problem is, how to reproduce it, and what it could allow. You will get an answer as soon as possible, and credit in the release notes if you wish.

## What counts

- the launcher (this repository) and its installer;
- updates: the download and the SHA-256 check of the launcher and the game kit;
- mods: what a mod file can do when it is installed.

## Supported versions

Only the latest launcher and game kit are fixed. The **Update** button installs them.

## Code signing and release verification

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (once the project's open-source application is approved; until then, Windows binaries are unsigned).

- Full code signing policy, roles (committers, reviewers, approvers), and privacy statement: [CODE_SIGNING.md](CODE_SIGNING.md).
- Every release includes `IE-Recomp-Launcher-<version>-SHA256.txt`, verified automatically by the built-in updater.
- Every published release artifact is scanned automatically on [VirusTotal](https://www.virustotal.com) once `VIRUSTOTAL_API_KEY` is configured, with SHA-256 hashes and report permalinks added to the release notes and attached as `IE-Recomp-Launcher-<version>-VIRUSTOTAL.txt`.
