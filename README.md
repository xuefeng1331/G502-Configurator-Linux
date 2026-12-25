# G502 Configurator - Linux

G HUB doesn't run on Linux, so I'm making my own app for one mouse: the wired Logitech G502 HERO.

**This is still being built.** It reads and saves the mouse, but I haven't tried every part on the real one yet.

## What it does

- **Buttons:** change what all 11 buttons do, on the normal layer and the G-Shift layer. Any key or shortcut works, and a button can also open an app or run a command.
- **DPI:** up to five levels, the DPI Shift level, and 125 to 1000 reports per second.
- **Lights:** the logo and the DPI lights, each off, fixed, breathing, cycling, or following your screen or your music.
- **Macros:** record keys or build them step by step, then put them on a button.
- **Profiles:** all five on the mouse, and one for each game on Hyprland. Save one to a file to share it or keep it.
- **In the background:** an icon in the bar to switch profiles, and a small popup when the profile or the DPI changes.

Changes save by themselves. Almost everything is stored on the mouse, so it works on any computer. Games, commands, and lights that follow the screen or music need the app to keep running: turn that on in **Settings > Menus**.

## Build it

You need [Rust](https://rustup.rs) (a recent version).

```sh
git clone https://github.com/xuefeng1331/G502-Configurator-Linux
cd G502-Configurator-Linux
cargo build --release
```

The picture of the mouse belongs to Logitech, so it isn't in this repo. Without `mouse.png`, `light-logo.png` and `light-dpi.png` in `assets/mouse/` it doesn't build yet.

Linux doesn't let normal apps talk to the mouse, so run this once:

```sh
sudo cp assets/70-g502.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
```

Then start it:

```sh
./target/release/g502
```

## Good to know

- Only the wired G502 HERO (`046d:c08b`) works, not the Lightspeed or the G502 X. I tested it with firmware U127.03.10.
- Before the first change, the app keeps what was on the mouse in `~/.local/share/g502/original-memory.bin`. **Settings > Mouse** puts it back.
- Macro names, games and commands are in `~/.config/g502/state.json`, because the mouse has no room for them.
- Lights that follow the screen need `grim`, music needs `parec` (from `libpulse`), and popups need `notify-send` (from `libnotify`).
- `g502 --demo` opens the app with a make-believe mouse, and `g502 --watch` runs only the background part.

This is a fan project. It is not made by Logitech, so use it at your own risk.

## License

MIT, see [LICENSE](LICENSE). The font is Chakra Petch, under the [SIL Open Font License](assets/fonts/OFL.txt).
