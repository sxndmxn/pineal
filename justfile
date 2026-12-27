default:
    @just --list

# Build ./pineal.
build:
    blood build pineal.main -o pineal

# Check the types and the style, run all tests, and try the program with a pretend Hyprland.
check: trial
    blood check
    blood lint
    blood test

# Try the program with a pretend Hyprland. No real screen changes.
trial: build
    blood build pineal.trial.main -o trial
    ./trial ./pineal

# Make the pictures of the README from docs/day.png.
pictures:
    blood build pineal.pictures.main -o pictures
    ./pictures docs/day.png docs

# Install for this user, and restart the daemon if it runs.
install: build
    #!/usr/bin/env bash
    set -euo pipefail
    # Stop here when a settings file does not work with this version.
    for file in ~/.config/pineal/*.toml; do
        if [ -e "$file" ]; then ./pineal --config "$file" config > /dev/null; fi
    done
    install -Dm755 pineal ~/.local/bin/pineal
    systemctl --user try-restart 'pineal*.service'

# Stop the daemon and remove the program. The settings stay.
uninstall:
    -systemctl --user disable --now pineal.service
    rm -f ~/.local/bin/pineal
