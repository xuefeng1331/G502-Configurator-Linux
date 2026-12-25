# G502 Configurator - Linux

G HUB doesn't run on Linux, so I'm making my own app for one mouse: the wired Logitech G502 HERO.

**This is still being built.** Don't rely on it yet.

## What it does

- **Buttons:** change what all 11 buttons do, on the normal layer and the G-Shift layer.
- **DPI:** up to five levels, the DPI Shift level, and 125 to 1000 reports per second.
- **Lights:** the logo and the DPI lights, each off, fixed, breathing or cycling.
- **Macros:** record keys or build them step by step, then put them on a button.
- **Profiles:** all five on the mouse.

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

This is a fan project. It is not made by Logitech, so use it at your own risk.

## License

MIT, see [LICENSE](LICENSE). The font is Chakra Petch, under the [SIL Open Font License](assets/fonts/OFL.txt).
