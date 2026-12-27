# Pineal

Pineal changes the brightness and the color of your screens with the sun, through Hyprland. In the evening it goes slowly from the day picture to the night picture, and in the morning back. The night has no blue and no green light, and everything stays readable in red. It is written in Blood. The *pineal* gland senses day and night, and lets melatonin into the blood when it gets dark.

| Day | Evening, halfway |
| --- | --- |
| ![A desktop in its normal colors](docs/day.png) | ![The same desktop, darker and redder](docs/evening.png) |
| **Night, 10 % brightness** | **Night colors, without the dimming** |
| ![The same desktop in dark red](docs/night.png) | ![The same desktop in bright shades of red](docs/night-bright.png) |

A screenshot can't show this, because Hyprland changes the colors after everything is drawn. These pictures are an example desktop with the color matrix that Pineal sends.

Pineal was called Circadian+ before.

```sh
blood pkg fetch
just install
```

You need Hyprland, Blood 0.0.25, Clang and `just`.

`just install` puts the program at `~/.local/bin/pineal`, where the services and Usil look for it, and restarts the daemon if it runs.

## Use it

| Command | What it does |
| --- | --- |
| `pineal status` | What the daemon does now |
| `pineal day`, `night` | Hold that picture until `resume` |
| `pineal set --brightness 10 --red 100 --green 0 --blue 0 --gray 100` | Hold this picture until `resume` |
| `pineal pause` | Hold what the screens show now |
| `pineal resume` | Follow the schedule again |
| `pineal refresh` | Give the picture to Hyprland again |
| `pineal preview` | What the schedule wants now, without the daemon |
| `pineal now` | The picture that the screens have |
| `pineal config` | The settings in use |
| `pineal daemon` | The program that follows the schedule |

With `--json`, a program gets JSON. `--config PATH` picks a settings file, on either side of the command.

## Settings

Copy `pineal.toml` to `~/.config/pineal/config.toml` and change it. A variable such as `PINEAL_NIGHT_BRIGHTNESS` goes over the file.

To start the daemon with the desktop:

```sh
cp pineal.service ~/.config/systemd/user/
systemctl --user enable --now pineal.service
```

One daemon does all screens. Stop hyprsunset first, because Hyprland lets only one program set the colors.

### Pictures

A picture has five values in percent. `brightness`, `red`, `green` and `blue` are parts of the light that the screen gives, so 50 is half the light. `gray` mixes the colors: at 0 they stay apart, and at 100 each color becomes a shade of the one that `red`, `green` and `blue` make. A red night without `gray` would make green and blue text black.

The day is 100 for all four and `gray` 0, which changes nothing.

## How it behaves

- Hyprland puts a color matrix into the graphics card, after everything is drawn. Pineal never changes a setting of the monitor, so another computer on the same monitor gets normal colors.
- A 0 for green or blue is exactly 0 in the signal. An OLED then gives none of that light. An LCD still lets a little of its backlight through, also where the picture is black, and dimming here does not dim that backlight.
- During a change it takes the smallest steps that Hyprland can take, 1/256 of the signal.
- A new screen gets the picture at once.
- When Pineal ends, for any reason, Hyprland gives back the normal colors. When Hyprland is away, Pineal waits 5 seconds, then 10, up to a minute, and tries again.
- Bedtime ends the evening: from then on it is night, also in the middle of a change.
- Between changes it sleeps. It wakes only for a tick, a command, a signal or Hyprland.
- `status.json` and `control.sock` are in `$XDG_RUNTIME_DIR/pineal`. Only you can read them.

## Work on it

`just check` runs everything. It also tries the real program with a pretend Hyprland, so no screen changes.

| File | What it has |
| --- | --- |
| `config.blood` | The settings and their checks |
| `sun.blood` | Sunrise and sunset |
| `easing.blood`, `schedule.blood` | What to show at a moment |
| `color.blood` | A picture as a color matrix |
| `wayland.blood` | The connection to Hyprland |
| `keeper.blood` | The schedule, a pause, or a person's choice |
| `status.blood`, `protocol.blood` | What the daemon says, and how to ask |
| `daemon.blood`, `main.blood` | The daemon and the command line |
| `pictures.blood` | Makes the pictures above |
| `trial.blood` | The trial with a pretend Hyprland |

The formula for the sun comes from the MIT-licensed `sunrise` crate by Nathan Osman.
