# Pineal Contributor Instructions

Pineal is written in Blood 0.0.25. It decides the brightness and the color of
all screens from the time, the settings and what a person asks for. It speaks
Wayland to Hyprland, which puts a color matrix into the graphics card. The user
service manager starts and stops the daemon. The README has a table of the files.

## Behavior to keep

- Never change a setting of a monitor. It would stay there for other computers.
- A 0 for red, green or blue is 0 in the matrix. White gets its color with no
  rounding error.
- Set all screens in one commit, and count it as done only after a `sync`.
- The day and night pictures are exactly the configured ones.
- Derive the automatic state from the clock each time. Do not save progress.
- `set`, `day`, `night` and `pause` last until `resume` or the end of the daemon.
- A lost Hyprland stays visible in the status and is tried again soon.
- `status` and `refresh` requests do not wait for Hyprland.
- A missing, malformed or unknown setting is an error, never a silent default.
- Refuse transitions that overlap, and days without a sunrise or a sunset.
- Write the status file in one move. The status file and the socket are `0600`.
- One daemon for each socket. Replace a stale socket, never another file.
- Usil reads the status file and `config --json`, and runs
  `~/.local/bin/pineal`. Raise `schema_version` when a field changes
  its meaning.

## Checks

Run `just check` before you hand off a change. It needs no screen: `trial.blood`
plays Hyprland. The schedule takes the time as a value, and `Keeper` decides
without Hyprland, so tests need neither a clock nor a screen.

## Limits

- Do not place real monitor serials or locations in source, tests, logs or documentation.
- Preserve unrelated and pre-existing working-tree changes.
- Never create a tag or a GitHub release without explicit user authorization.
- Do not change the colors of real screens, monitor settings or restart the
  graphical session without explicit approval.
