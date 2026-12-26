default:
    @just --list

# Build ./circadian-plus.
build:
    blood build circadian_plus.main -o circadian-plus

# Check the types and the style, run all tests, and try the program with a pretend monitor.
check: trial
    blood check
    blood lint
    blood test

# Try the program with a pretend monitor. No real screen changes.
trial: build
    blood build circadian_plus.trial.main -o trial
    ./trial ./circadian-plus

# Install for this user, and restart the daemons that run. The Rust version stays as circadian-plus-rust.
install: build
    #!/usr/bin/env bash
    set -euo pipefail
    # Stop here when a settings file does not work with this version.
    for file in ~/.config/circadian-plus/*.toml; do
        if [ -e "$file" ]; then ./circadian-plus --config "$file" config > /dev/null; fi
    done
    old=~/.cargo/bin/circadian-plus
    if [ -e "$old" ] && [ ! -e "$old-rust" ]; then cp "$old" "$old-rust"; fi
    install -Dm755 circadian-plus "$old"
    systemctl --user try-restart 'circadian-plus*.service'

# Go back to the Rust version.
uninstall:
    test -e ~/.cargo/bin/circadian-plus-rust
    mv ~/.cargo/bin/circadian-plus-rust ~/.cargo/bin/circadian-plus
    systemctl --user try-restart 'circadian-plus*.service'
