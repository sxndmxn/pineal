# Circadian+ Contributor Instructions

## Purpose

Circadian+ is a small solar scheduler for `hyprsunset`. Keep the boundary sharp:

- Circadian+ decides the desired display state from time, configuration, and
  explicit user overrides.
- `hyprsunset` applies that state.
- The user service manager owns both processes and their lifecycle.

Prefer small, composable interfaces, truthful exit statuses, plain files,
local Unix sockets, and deterministic functions. Do not add a framework when
the standard library is sufficient.

## Behavioral Invariants

- Stable daylight is exact `hyprsunset identity`, not an approximate Kelvin
  value. `temperature.day` is only the numeric endpoint for interpolation.
- Automatic state is derived from the current wall clock. Do not persist or
  resume automatic transition progress.
- Re-evaluate after startup, suspend, clock jumps, and missed events. Stable
  polling must remain bounded.
- Morning and evening transition anchors are independent. Defaults are
  morning `end` and evening `start`.
- Manual `set`, `identity`, and `pause` overrides last for the daemon session
  until `resume`; never pretend they are permanent.
- Circadian+ must not spawn, kill, or detect `hyprsunset` by process name. Apply
  through verified IPC and retry bounded failures. Systemd owns lifecycle.
- A failed display write must remain visible in status and retry promptly; it
  must not wait for the next solar event.
- Control requests must remain responsive during stable phases and
  transitions. Read-only status polling must not postpone display updates.
- Explicit missing, unreadable, malformed, unknown, or invalid configuration
  is an error. Never silently fall back to defaults.
- Validate only fields relevant to the selected scheduling mode.
- Refuse overlapping transition windows and solar dates without real
  sunrise/sunset events.
- Publish status atomically. Keep the control socket private and enforce a
  single daemon instance.
- Keep `~/.config/hypr/hyprsunset.conf` profile-free when documenting Circadian+;
  native profiles can override Circadian+ IPC writes.

## Architecture

- `src/config.rs`: strict parsing, environment overrides, validation, and
  private path expansion.
- `src/scheduler.rs`: pure wall-clock-to-display-state calculation.
- `src/transition.rs`: easing validation and interpolation only.
- `src/hyprctl.rs`: display driver boundary; no scheduling or lifecycle.
- `src/controller.rs`: automatic/manual state selection and apply retries.
- `src/protocol.rs`: minimal one-line Unix-socket request protocol.
- `src/daemon.rs`: socket/status I/O and bounded event-loop timing.
- `src/status.rs`: stable machine-readable status contract.
- `src/main.rs`: thin CLI; keep business logic in the library.

When behavior needs time or display I/O, preserve the pure scheduler and the
`DisplayDriver` seam so tests do not depend on a live Hyprland session.

## Rust Standards

- Preserve the strict lint policy in `Cargo.toml`.
- Avoid `unwrap`, `expect`, panics, ignored I/O errors, and silent fallback in
  production code.
- Use typed domain states such as `DisplayState::Identity`; do not encode
  semantic states as magic numbers.
- Keep public APIs documented, especially error behavior.
- Add dependencies only when they materially simplify the program. Prefer
  `std` for local IPC, files, timing, and process execution.
- Keep status and protocol changes backward-conscious by versioning the
  status schema.
- Preserve unrelated and pre-existing working-tree changes.

## Required Checks

Run all of these before handing off a change:

```bash
cargo fmt --all -- --check
cargo test --all-targets --all-features --locked
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo build --release --locked
cargo audit
git diff --check
```

## Releases

- Release only a clean commit already merged to `master`.
- Update `CHANGELOG.md` and make the Cargo version match the immutable
  `vMAJOR.MINOR.PATCH` tag.
- Run every required check plus `cargo package --locked` before tagging.
- The tag-driven release workflow must publish crates.io successfully before
  it creates the GitHub release.
- Never create a tag, publish a crate, or create a GitHub release without
  explicit user authorization.

For daemon, protocol, or driver changes, also verify:

- exact identity during stable daylight;
- absolute-time recovery after jumping across a transition;
- prompt retry after a failed display write;
- `set`/`identity`/`pause` followed by `resume` over the real Unix socket;
- atomic status JSON and `0600` socket permissions;
- duplicate-daemon rejection and stale-socket recovery;
- the packaged user unit orders Circadian+ after `hyprsunset.service`.

Live validation may restart `circadian-plus.service` and `hyprsunset.service`, but
must not restart Hyprland or the graphical session without explicit approval.
