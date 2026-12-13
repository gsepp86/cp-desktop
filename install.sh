#!/bin/sh
# CP-Desktop — installazione semplice.
#
#   ./install.sh              installa i binari in /usr/local/bin
#   ./install.sh --with-sway  installa anche il compositor leggero (Sway)
#   ./install.sh --uninstall  rimuove i binari
#
# Il compositor consigliato è Sway: ~1 MB in RAM a riposo, solo Wayland, e
# cpdesktop-panel si aggancia alla sua barra tramite wlr-layer-shell.

set -eu

PREFIX="${PREFIX:-/usr/local}"
BINDIR="$PREFIX/bin"
BINARIES="cpdesktop-panel cpdesktop-settings cpdesktop-calendar cpdesktop-screensaver cpdesktop-powerd cpdesktop-store cpdesktop-setup"
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

say() { printf '%s\n' "$*"; }
die() { printf 'errore: %s\n' "$*" >&2; exit 1; }

need_root() {
    [ "$(id -u)" -eq 0 ] || die "serve sudo: sudo ./install.sh"
}

uninstall() {
    need_root
    for binary in $BINARIES; do
        rm -f "$BINDIR/$binary"
        say "rimosso $BINDIR/$binary"
    done
    say "configurazione lasciata in ~/.config/cpdesktop"
    exit 0
}

install_deps() {
    # Le dipendenze cambiano con la distribuzione: si prova il gestore noto.
    if command -v apt-get >/dev/null 2>&1; then
        apt-get update -qq
        apt-get install -y libxkbcommon0 libwayland-client0 libxcb1 libnotify-bin \
            fonts-inter || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y libxkbcommon wayland-libxkbcommon libnotify google-noto-sans-fonts || true
    elif command -v pacman >/dev/null 2>&1; then
        pacman -S --needed --noconfirm libxkbcommon wayland libnotify ttf-inter || true
    else
        say "avviso: gestore di pacchetti sconosciuto; installa libxkbcommon e libnotify a mano"
    fi
}

install_sway() {
    say "installo Sway (compositor leggero, solo Wayland)"
    if command -v apt-get >/dev/null 2>&1; then
        apt-get install -y sway swaybg swayidle seatd || true
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y sway swaybg swayidle || true
    elif command -v pacman >/dev/null 2>&1; then
        pacman -S --needed --noconfirm sway swaybg swayidle || true
    fi
    mkdir -p /etc/cpdesktop
    cat > /etc/cpdesktop/sway.conf <<'EOF'
# Sway + CP-Desktop: configurazione minima.
# Inclusa da ~/.config/sway/config con: include /etc/cpdesktop/sway.conf
exec cpdesktop-panel
exec cpdesktop-powerd
bindsym $mod+Return exec foot
bindsym $mod+d exec wofi --show drun
bindsym $mod+Shift+q kill
bindsym $mod+Shift+e exec swaynag -t warning -m 'Uscire?' -B 'Sì' 'swaymsg exit'
output * bg #10161f solid_color
EOF
    say "scritto /etc/cpdesktop/sway.conf"
    say "aggiungi questa riga a ~/.config/sway/config:"
    say "    include /etc/cpdesktop/sway.conf"
}

start_session() {
    # Un file .desktop per entrare in sessione dal display manager.
    cat > "$PREFIX/share/wayland-sessions/cpdesktop.desktop" 2>/dev/null <<EOF || true
[Desktop Entry]
Name=CP-Desktop
Comment=CP-Desktop su Sway
Exec=sway
Type=Application
EOF
}

case "${1:-}" in
    --uninstall)
        uninstall
        ;;
    --with-sway)
        need_root
        install_deps
        install_sway
        ;;
    ""|--deps)
        need_root
        install_deps
        ;;
    *)
        die "opzione sconosciuta: $1"
        ;;
esac

need_root
mkdir -p "$BINDIR"
for binary in $BINARIES; do
    if [ -x "$HERE/$binary" ]; then
        install -Dm755 "$HERE/$binary" "$BINDIR/$binary"
        say "installato $BINDIR/$binary"
    elif [ -x "$HERE/target/release/$binary" ]; then
        install -Dm755 "$HERE/target/release/$binary" "$BINDIR/$binary"
        say "installato $BINDIR/$binary"
    else
        say "avviso: $binary non trovato (compila con: cargo build --release)"
    fi
done
start_session

mkdir -p "$PREFIX/share/applications"
cat > "$PREFIX/share/applications/cpdesktop-settings.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=CP-Desktop Settings
Comment=Configure the panel, gestures, power and calendar
Exec=cpdesktop-settings
Icon=preferences-system
Categories=Settings;DesktopSettings;
EOF
cat > "$PREFIX/share/applications/cpdesktop-calendar.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=CP-Desktop Calendar
Comment=Events, reminders and alarms
Exec=cpdesktop-calendar
Icon=office-calendar
Categories=Office;Calendar;
EOF

cat > "$PREFIX/share/applications/cpdesktop-store.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=CP-Desktop App Store
Comment=Install Flatpak, Snap and native apps
Exec=cpdesktop-store
Icon=system-software-install
Categories=System;PackageManager;
EOF

say ""
say "Fatto."
say "  · Wayland:  exec-once = cpdesktop-panel   (Sway/Hyprland)"
say "  · X11:      cpdesktop-panel &"
say "  · Config:   ~/.config/cpdesktop/config.toml"
say "  · Comandi:  cpdesktop-panel --help"
