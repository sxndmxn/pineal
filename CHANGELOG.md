# Changelog

All notable changes to Circadian+ are documented here.

## [Unreleased]

### Changed

- Replaced Hyprsunset color-temperature control with direct `ddcutil` writes
  for brightness, green gain, and blue gain.
- Added configurable day and night light levels, defaulting to `50/100/100`
  and `5/0/0`, while deliberately leaving red gain untouched.
- Replaced temperature and identity overrides with explicit `set`, `day`, and
  `night` controls and advanced the status schema to version 2.
- Removed Hyprland and Hyprsunset requirements from the systemd user service.
- Kept disconnected duplicate-daemon probes from terminating the active
  daemon on platforms that reject timeout configuration for closed sockets.
- Replaced the broad module-level library API with a documented root facade,
  and decoupled application control commands from the Unix-socket protocol.
- Reduced the dependency footprint by using explicit Linux XDG/HOME path
  resolution and enabling only the required Chrono, Clap, TOML, and logger
  features.

## [0.3.0] - 2026-08-01

### Added

- Automatic sunrise and sunset scheduling from geographic coordinates.
- Fixed wakeup and bedtime scheduling for deterministic daily routines.
- Independent morning and evening transition anchors with named and custom
  cubic-Bezier easing curves.
- Exact daylight identity, manual temperature and identity overrides, pause,
  resume, preview, status, and machine-readable JSON output.
- A private Unix control socket, atomic status publication, duplicate-daemon
  protection, stale-socket recovery, and prompt display-write retries.
- A hardened systemd user service ordered after `hyprsunset.service`.
- Unit and process-level integration coverage for scheduling, configuration,
  control commands, driver failures, protocol errors, permissions, and daemon
  exclusivity.

### Changed

- Adopted the Circadian+ project identity and the consistent `circadian-plus`
  crate, command, service, configuration, environment, and runtime namespaces.

[0.3.0]: https://github.com/sxndmxn/circadian-plus/releases/tag/v0.3.0
