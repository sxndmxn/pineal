# Circadian+ Contributor Instructions

Circadian+ is written in Blood 0.0.23. It decides the brightness and the red,
green and blue gain of a monitor from the time, the settings and what a person
asks for. `ddcutil` sends the values over DDC/CI. The user service manager
starts and stops the daemon. The README has a table of the files.

## Behavior to keep

- Write only VCP `10`, `16`, `18` and `1A`, all four in one `ddcutil setvcp`,
  and read them back.
- The day and night pictures are exactly the configured ones.
- Derive the automatic state from the clock each time. Do not save progress.
- `set`, `day`, `night` and `pause` last until `resume` or the end of the daemon.
- A failed write stays visible in the status and is tried again soon.
- `status` and `refresh` requests do not wait for a monitor write of their own.
- A missing, malformed or unknown setting is an error, never a silent default.
- Refuse transitions that overlap, and days without a sunrise or a sunset.
- Write the status file in one move. The status file and the socket are `0600`.
- One daemon for each socket. Replace a stale socket, never another file.
- Usil reads the status file and `config --json`, and runs
  `~/.cargo/bin/circadian-plus`. Raise `schema_version` when a field changes
  its meaning.

## Checks

Run `just check` before you hand off a change. It needs no monitor: `trial.blood`
plays `ddcutil`. The schedule takes the time as a value, and `Panel` is the seam
to the monitor, so tests need neither a clock nor a screen.

## Limits

- Do not place real monitor serials or locations in source, tests, logs or documentation.
- Preserve unrelated and pre-existing working-tree changes.
- Never create a tag or a GitHub release without explicit user authorization.
- Do not run a real `ddcutil setvcp`, change monitor settings or restart the
  graphical session without explicit approval.
