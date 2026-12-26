# Circadian+

Circadian+ sets the brightness and the color of a monitor with the sun. In the evening it goes slowly from the day picture to the night picture, and in the morning back. It talks to the monitor itself over DDC/CI, so it needs no color filter on the screen. It is written in Blood.

```sh
blood pkg fetch
just install
```

You need Blood 0.0.23, Clang, `just` and [`ddcutil`](https://www.ddcutil.com/).

`just install` puts the program at `~/.cargo/bin/circadian-plus`, where the services and Usil look for it, and restarts the daemons that run. The Rust version stays beside it as `circadian-plus-rust`, and `just uninstall` puts it back.

## Use it

| Command | What it does |
| --- | --- |
| `circadian-plus status` | What the daemon does now |
| `circadian-plus day`, `night` | Hold that picture until `resume` |
| `circadian-plus set --brightness 10 --red 80 --green 0 --blue 0` | Hold this picture until `resume` |
| `circadian-plus pause` | Hold what the monitor shows now |
| `circadian-plus resume` | Follow the schedule again |
| `circadian-plus refresh` | Check the monitor now, such as after sleep |
| `circadian-plus preview` | What the schedule wants now, without the daemon |
| `circadian-plus now` | What the monitor last said it shows |
| `circadian-plus config` | The settings in use |
| `circadian-plus daemon` | The program that follows the schedule |

With `--json`, a program gets JSON. `--config PATH` picks a settings file, on either side of the command.

## Settings

Copy `circadian-plus.toml` to `~/.config/circadian-plus/config.toml` and change it. `ddcutil detect` shows the manufacturer and the model of the monitor. A variable such as `CIRCADIAN_PLUS_NIGHT_BRIGHTNESS` goes over the file.

To start the daemon with the desktop:

```sh
cp circadian-plus.service ~/.config/systemd/user/
systemctl --user enable --now circadian-plus.service
```

A second monitor needs a second settings file with its own `status_file` folder, and a second service.

## How it behaves

- After each write it reads the monitor back. A different answer is an error, and it tries again.
- Every 15 minutes it checks the monitor and corrects a change that something else made.
- When the monitor does not answer, it waits 5 seconds, then 10, up to a minute. Then it returns to the right picture.
- Bedtime ends the evening: from then on it is night, also in the middle of a change.
- Between changes it sleeps. It wakes only for a tick, a command or a signal.
- `status.json` and `control.sock` are in `$XDG_RUNTIME_DIR/circadian-plus`. Only you can read them.

## Work on it

`just check` runs everything. It also tries the real program with a pretend monitor, so no screen changes.

| File | What it has |
| --- | --- |
| `config.blood` | The settings and their checks |
| `sun.blood` | Sunrise and sunset |
| `easing.blood`, `schedule.blood` | What to show at a moment |
| `ddc.blood` | The monitor, through `ddcutil` |
| `keeper.blood` | The schedule, a pause, or a person's choice |
| `status.blood`, `protocol.blood` | What the daemon says, and how to ask |
| `daemon.blood`, `main.blood` | The daemon and the command line |
| `trial.blood` | The trial with a pretend monitor |

The formula for the sun comes from the MIT-licensed `sunrise` crate by Nathan Osman.
