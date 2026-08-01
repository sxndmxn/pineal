# Circadian+

[![CI](https://github.com/sxndmxn/circadian-plus/actions/workflows/ci.yml/badge.svg)](https://github.com/sxndmxn/circadian-plus/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/circadian-plus.svg)](https://crates.io/crates/circadian-plus)

Circadian+ is a small solar scheduler for
[`hyprsunset`](https://wiki.hypr.land/Hypr-Ecosystem/hyprsunset/).
Hyprsunset applies display color transforms; Circadian+ decides *when* to use
identity or a color temperature.

Circadian+ is an independent project and is not affiliated with Hyprland
Development.

## Behavior

- Stable daylight uses exact `hyprsunset identity`.
- Sunrise and sunset are calculated locally from latitude and longitude.
- Morning and evening transitions can start, center, or end at their event.
- The default morning transition ends at sunrise.
- The default evening transition starts at sunset.
- Automatic state is derived from the wall clock, so restart, suspend, and
  missed-event recovery do not depend on saved transition state.
- Display updates retry after IPC failure without blocking control commands.

Circadian+ and hyprsunset must not define competing schedules. Keep
`~/.config/hypr/hyprsunset.conf` profile-free while Circadian+ controls it.

## Install

Install the command from crates.io:

```bash
cargo install circadian-plus --locked
```

Install the user service and example configuration from the matching release:

```bash
git clone --depth 1 --branch v0.3.0 https://github.com/sxndmxn/circadian-plus
cd circadian-plus
install -Dm644 systemd/circadian-plus.service \
  ~/.config/systemd/user/circadian-plus.service
install -Dm600 circadian-plus.toml ~/.config/circadian-plus/config.toml
systemctl --user daemon-reload
systemctl --user enable --now hyprsunset.service circadian-plus.service
```

The Cargo package and installed command are both named `circadian-plus`.

[Crate](https://crates.io/crates/circadian-plus) ·
[API documentation](https://docs.rs/circadian-plus) ·
[Releases](https://github.com/sxndmxn/circadian-plus/releases) ·
[Changelog](CHANGELOG.md)

## Configure

```toml
mode = "auto"

[location]
latitude = 34.05
longitude = -118.24

[transition]
duration_minutes = 120
morning_anchor = "end"
evening_anchor = "start"
easing = "smooth"

[temperature]
day = 6500
night = 1500

[daemon]
transition_tick_seconds = 5
idle_tick_seconds = 30
retry_seconds = 5
status_file = "$XDG_RUNTIME_DIR/circadian-plus/status.json"
```

`mode = "fixed"` uses `[schedule].wakeup` and `[schedule].bedtime` instead of
`[location]`. Irrelevant fields are not validated. Unknown fields, malformed
environment overrides, invalid temperatures, and unreadable explicit config
paths are errors.

Supported easing values are `linear`, `ease_in`, `ease_out`, `ease_in_out`,
`sine`, `smooth`, `smoother`, and `cubic_bezier(x1,y1,x2,y2)`.

Environment overrides use the `CIRCADIAN_PLUS_` prefix. Run
`circadian-plus config` to print the validated effective configuration.

## Use

```bash
circadian-plus preview          # calculate current automatic state; change nothing
circadian-plus now              # state successfully applied by the daemon
circadian-plus status           # schedule, solar events, state, and last IPC error
circadian-plus set 3000         # hold 3000K until resume or daemon restart
circadian-plus identity         # hold identity until resume or daemon restart
circadian-plus pause            # freeze the currently applied state
circadian-plus resume           # return to the automatic schedule
```

Add `--json` for machine-readable output. `--verbose` enables informational
daemon logs; `--quiet` suppresses them. Commands use a private Unix socket in
`$XDG_RUNTIME_DIR/circadian-plus`; the daemon also atomically publishes
`status.json` there for bars and scripts.

## Develop

```bash
cargo fmt --all -- --check
cargo test --all-targets --all-features --locked
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo build --release --locked
cargo audit
git diff --check
```

## License

MIT
