# Changelog

All notable changes to Circadian+ are documented here.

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
