# Changelog

All notable changes to Pineal, which was called Circadian+ before, are documented here.

## [Unreleased]

### Colors through Hyprland (0.7.0)

- Pineal sets brightness and color with the color matrix of Hyprland, and no
  longer with `ddcutil`. The settings of the monitor stay as they are, so
  another computer on the same monitor gets normal colors.
- One daemon does all screens, also new ones.
- A picture is in percent of light, and 100 is the screen as it is. The new
  value `gray` turns colors into shades of one, so that a red night stays
  readable. The night default is brightness 10, red 100, green 0, blue 0, gray 100.
- An evening goes in steps of 1/256 of the signal, not one step every 5 minutes.
- The settings `[monitor]` and `daemon.audit_seconds` are gone, with their
  variables. An old settings file needs new `[day]` and `[night]` values.
- The status JSON has `schema_version` 3, with `gray` in each picture and the
  names of the `screens`.

### Renamed to Pineal (0.6.0)

- The program is `pineal` now, in `~/.local/bin`. The settings are in
  `~/.config/pineal`, the status file and the socket in
  `$XDG_RUNTIME_DIR/pineal`, the service is `pineal.service`, and the variables
  start with `PINEAL_`. A `status_file` in an old settings file can keep its path.

### Rewritten in Blood (0.5.0)

- Replaced the Rust program with one in Blood. The commands, the settings, the
  status JSON and the control socket are the same as in the last Rust version
  on the author's computer. Compared with the code that was here, that adds the
  red gain, `refresh`, the regular check of the monitor and `monitor.maximum`.
- A command now waits as long as a slow monitor can need. It gave up after 2
  seconds before, while the change still went on.
- The daemon ends cleanly on SIGTERM, and sleeps between changes. It woke 5
  times a second before.
- A wakeup or bedtime that a clock change skips is no longer an error.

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
