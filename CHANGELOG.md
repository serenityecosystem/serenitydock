# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/), versions follow [SemVer](https://semver.org/).

## [Unreleased]

### Added
- Cargo workspace with shared lint rules (`sd-core`, `sd-log`, `sd-app`).
- Settings file `config.toml`: schema v1, migration runner, value clamping, atomic save, corrupt-file quarantine, read-only mode for files from newer versions.
- Save debouncer for settings changes.
- Size-capped rotating log file (2 MB × 4 at most).
- `serenitydock --check-config`, `--paths`, `--version`.
- Portable mode via `serenitydock.portable` next to the executable.
- CI for Windows x64, Windows ARM64 and Linux (core crates); tag-triggered release workflow.
