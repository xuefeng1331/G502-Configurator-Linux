#!/bin/sh
# Installs G502 Configurator for you: the app, its place in the app menu, and the rule that lets it talk to the mouse.
#
#   curl -fsSL https://raw.githubusercontent.com/xuefeng1331/G502-Configurator-Linux/main/install.sh | sh
#
# Run it again to update. To take it off again, put "-s -- --remove" at the end.
set -eu

URL=https://github.com/xuefeng1331/G502-Configurator-Linux/releases/latest/download/g502-linux-x86_64.tar.gz
BIN=$HOME/.local/bin/g502
SHARE=${XDG_DATA_HOME:-$HOME/.local/share}
MENU=$SHARE/applications/g502.desktop
ICON=$SHARE/icons/hicolor/scalable/apps/g502.svg
RULE=/etc/udev/rules.d/70-g502.rules

stop() { echo "$*" >&2; exit 1; }

as_root() {
    if [ "$(id -u)" = 0 ]; then "$@"
    elif command -v sudo >/dev/null; then sudo "$@"
    elif command -v doas >/dev/null; then doas "$@"
    else return 1; fi
}

remove() {
    systemctl --user disable --now g502.service 2>/dev/null || true
    rm -f "$BIN" "$MENU" "$ICON" "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/g502.service"
    if [ -e "$RULE" ]; then
        echo "Taking off the mouse's rule needs your password."
        as_root rm -f "$RULE" || echo "Still there: $RULE"
    fi
    echo "G502 Configurator is gone. Your settings are still in ~/.config/g502, and the mouse's backup in ~/.local/share/g502."
}

main() {
    [ "$(uname -s)" = Linux ] || stop "This app is only for Linux."
    if [ "${1:-}" = --remove ]; then remove; return; fi
    [ "$(uname -m)" = x86_64 ] || stop "There's no ready-made app for $(uname -m) yet. The README says how to build it."

    # From an unpacked download it takes what's beside it, or else it downloads the newest release.
    from=$(dirname "$0")
    if [ ! -f "$from/g502" ] || [ ! -f "$from/70-g502.rules" ]; then
        from=$(mktemp -d)
        trap 'rm -rf "$from"' EXIT
        echo "Downloading..."
        if command -v curl >/dev/null; then curl -fsSL "$URL" -o "$from/g502.tar.gz"; else wget -qO "$from/g502.tar.gz" "$URL"; fi || stop "The download didn't work. Is there a connection?"
        tar -xzf "$from/g502.tar.gz" -C "$from" --strip-components=1
    fi

    mkdir -p "$(dirname "$BIN")" "$(dirname "$MENU")" "$(dirname "$ICON")"
    install -m 755 "$from/g502" "$BIN"
    install -m 644 "$from/g502.svg" "$ICON"
    # The whole path, because some desktops don't look in ~/.local/bin.
    sed "s|^Exec=.*|Exec=\"$BIN\"|" "$from/g502.desktop" >"$MENU"

    if ! cmp -s "$from/70-g502.rules" "$RULE"; then
        echo "Linux keeps apps away from the mouse's settings. Letting this one in needs your password once."
        if as_root install -m 644 "$from/70-g502.rules" "$RULE"; then
            as_root udevadm control --reload || true
            as_root udevadm trigger --subsystem-match=hidraw || true
        else
            echo "That didn't work. The app will show you the command for it."
        fi
    fi
    echo "Done. Open \"G502 Configurator\" from your app menu, or run: $BIN"
}

main "$@"
