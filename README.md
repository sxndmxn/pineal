# Candela

Candela is a small solar scheduler for
[`hyprsunset`](https://wiki.hypr.land/Hypr-Ecosystem/hyprsunset/).
Hyprsunset applies display color transforms; Candela decides *when* to use
identity or a color temperature.

## Behavior

- Stable daylight uses exact `hyprsunset identity`.
- Sunrise and sunset are calculated locally from latitude and longitude.
- Morning and evening transitions can start, center, or end at their event.
- The default morning transition ends at sunrise.
- The default evening transition starts at sunset.
- Automatic state is derived from the wall clock, so restart, suspend, and
  missed-event recovery do not depend on saved transition state.
- Display updates retry after IPC failure without blocking control commands.

Candela and hyprsunset must not define competing schedules. Keep
`~/.config/hypr/hyprsunset.conf` profile-free while Candela controls it.

## Install

The `candela` name on crates.io belongs to an unrelated project. Install this
repository directly:

```bash
git clone https://github.com/sxndmxn/candela
cd candela
cargo install --path . --locked
install -Dm644 systemd/candela.service \
  ~/.config/systemd/user/candela.service
install -Dm600 candela.toml ~/.config/candela/config.toml
systemctl --user daemon-reload
systemctl --user enable --now hyprsunset.service candela.service
```

The Cargo package is named `candela-hyprland`; the installed command remains
`candela`.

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
status_file = "$XDG_RUNTIME_DIR/candela/status.json"
```

`mode = "fixed"` uses `[schedule].wakeup` and `[schedule].bedtime` instead of
`[location]`. Irrelevant fields are not validated. Unknown fields, malformed
environment overrides, invalid temperatures, and unreadable explicit config
paths are errors.

Supported easing values are `linear`, `ease_in`, `ease_out`, `ease_in_out`,
`sine`, `smooth`, `smoother`, and `cubic_bezier(x1,y1,x2,y2)`.

Environment overrides use the `CANDELA_` prefix. Run `candela config` to print
the validated effective configuration.

## Use

```bash
candela preview          # calculate current automatic state; change nothing
candela now              # state successfully applied by the daemon
candela status           # schedule, solar events, state, and last IPC error
candela set 3000         # hold 3000K until resume or daemon restart
candela identity         # hold identity until resume or daemon restart
candela pause            # freeze the currently applied state
candela resume           # return to the automatic schedule
```

Add `--json` for machine-readable output. `--verbose` enables informational
daemon logs; `--quiet` suppresses them. Commands use a private Unix socket in
`$XDG_RUNTIME_DIR/candela`; the daemon also atomically publishes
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
