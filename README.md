# G502 Configurator - Linux

G HUB doesn't run on Linux, so I made my own app for one mouse: the wired Logitech G502 HERO.

![The app with the DPI down button chosen](docs/screenshots/buttons.png)

## Install

Paste this into a terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/xuefeng1331/G502-Configurator-Linux/main/install.sh | sh
```

Then open **G502 Configurator** from your app menu. That's all.

It asks for your password once, because Linux doesn't let normal apps change a mouse's settings. Everything else goes into your home folder. Run the same line again to update.

Rather not paste it? Download `g502-linux-x86_64.tar.gz` from [Releases](https://github.com/xuefeng1331/G502-Configurator-Linux/releases/latest), unpack it and run `./install.sh`. You can read [what it does](install.sh) first.

To take it off again:

```sh
curl -fsSL https://raw.githubusercontent.com/xuefeng1331/G502-Configurator-Linux/main/install.sh | sh -s -- --remove
```

## What it does

- **Buttons:** change what all 11 buttons do, on the normal layer and the G-Shift layer. Any key or shortcut works, and a button can also open an app or run a command.
- **DPI:** up to five levels, the DPI Shift level, and 125 to 1000 reports per second.
- **Lights:** the logo and the DPI lights, each off, fixed, breathing, cycling, or following your screen or your music.
- **Macros:** record keys or build them step by step, then put them on a button.
- **Profiles:** all five on the mouse, and one for each game on Hyprland. Save one to a file to share it or keep it.
- **In the background:** an icon in the bar to switch profiles, and a small popup when the profile or the DPI changes.

Changes save by themselves. Almost everything is stored on the mouse, so it works on any computer. Games, commands, and lights that follow the screen or music need the app to keep running: turn that on in **Settings > Menus**.

![The Lights and DPI menus open together](docs/screenshots/lights.png)

## Good to know

- It needs a PC with a normal 64-bit Intel or AMD processor and Linux from 2018 or later.
- Only the wired G502 HERO (`046d:c08b`) works, not the Lightspeed or the G502 X. I tested it with firmware U127.03.10.
- Before the first change, the app keeps what was on the mouse in `~/.local/share/g502/original-memory.bin`. **Settings > Mouse** puts it back.
- Macro names, games and commands are in `~/.config/g502/state.json`, because the mouse has no room for them.
- Switching profiles by game works only on Hyprland. Lights that follow the screen need `grim`, which works on Hyprland, Sway and similar desktops. Music needs `parec` (from `libpulse`), and popups need `notify-send` (from `libnotify`).
- `g502 --demo` opens the app with a make-believe mouse, and `g502 --watch` runs only the background part.

## Build it yourself

You need a recent [Rust](https://rustup.rs).

```sh
git clone https://github.com/xuefeng1331/G502-Configurator-Linux
cd G502-Configurator-Linux
cargo run --release
```

If the mouse is locked, the app shows the command that lets it in.

The mouse in the app is a drawing made for it. To use another picture, put your own `mouse.png`, `light-logo.png` and `light-dpi.png` (1180×660, the buttons in the same places) in `assets/mouse/` and build again. A square `tray.png` in there changes the tray icon too.

[docs/bots.md](docs/bots.md) is about the two bots that test the window.

This is a fan project. It is not made by Logitech, so use it at your own risk.

## License

MIT, see [LICENSE](LICENSE). The font is Chakra Petch, under the [SIL Open Font License](assets/fonts/OFL.txt).
