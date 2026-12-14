#!/bin/sh
# CP-Desktop — installazione semplice.
#
#   ./install.sh              dipendenze + binari in $PREFIX/bin (/usr/local)
#   ./install.sh --deps       solo le dipendenze di sistema, niente binari
#   ./install.sh --with-sway  come sopra, più il compositor Sway
#   ./install.sh --uninstall  rimuove binari, voci .desktop e config Sway
#   ./install.sh --help       questo aiuto
#
# Variabili d'ambiente:
#   PREFIX=/percorso          dove installare (default /usr/local).
#                             Se PREFIX è sotto $HOME (o scrivibile) non
#                             serve root per i binari; le dipendenze di
#                             sistema richiedono comunque sudo.
#   CPDESKTOP_ALLOW_ANY_ARCH=1
#                             installa i binari precompilati anche se
#                             l'architettura non è x86_64 (a tuo rischio).
#
# Il compositor consigliato è Sway: solo Wayland, leggero (l'intera sessione
# Sway + pannello sta in qualche decina di MB di RAM), e cpdesktop-panel si
# aggancia alla sua barra tramite wlr-layer-shell.

set -eu

PREFIX="${PREFIX:-/usr/local}"
BINDIR="$PREFIX/bin"
BINARIES="cpdesktop-panel cpdesktop-settings cpdesktop-calendar cpdesktop-screensaver cpdesktop-powerd cpdesktop-store cpdesktop-setup"
DESKTOP_FILES="cpdesktop-settings.desktop cpdesktop-calendar.desktop cpdesktop-store.desktop"
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

# La config Sway di sistema sta in /etc/cpdesktop per l'installazione
# standard; con un PREFIX diverso resta dentro il PREFIX.
if [ "$PREFIX" = "/usr/local" ]; then
    ETCDIR="/etc/cpdesktop"
else
    ETCDIR="$PREFIX/etc/cpdesktop"
fi
SWAY_CONF="$ETCDIR/sway.conf"
SESSION_FILE="$PREFIX/share/wayland-sessions/cpdesktop.desktop"

say() { printf '%s\n' "$*"; }
warn() { printf 'avviso: %s\n' "$*" >&2; }
die() { printf 'errore: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<EOF
uso: $0 [--deps | --with-sway | --uninstall | --help]

  (nessuna opzione)  installa dipendenze e binari in $BINDIR
  --deps             installa solo le dipendenze di sistema
  --with-sway        installa anche Sway, il compositor consigliato
  --uninstall        rimuove binari, voci .desktop, sessione e $SWAY_CONF
  --help             mostra questo aiuto

PREFIX=/percorso     dove installare (default /usr/local; sotto \$HOME
                     non serve root per i binari)
EOF
}

is_root() { [ "$(id -u)" -eq 0 ]; }

# Root serve solo per scrivere fuori da casa propria: un PREFIX sotto $HOME
# (o comunque scrivibile) si installa da utente normale.
need_write_access() {
    is_root && return 0
    case "$PREFIX" in
        "$HOME"|"$HOME"/*) return 0 ;;
    esac
    # PREFIX scrivibile, o il primo antenato esistente lo è.
    dir="$PREFIX"
    while [ ! -e "$dir" ] && [ "$dir" != "/" ]; do
        dir=$(dirname -- "$dir")
    done
    [ -w "$dir" ] && return 0
    die "PREFIX=$PREFIX non è scrivibile senza root: usa sudo ./install.sh oppure PREFIX=\$HOME/.local ./install.sh"
}

# I binari precompilati del tarball sono x86_64: su un'altra architettura
# non partirebbero. Quelli compilati in locale (target/release) vanno bene.
check_arch() {
    [ "${CPDESKTOP_ALLOW_ANY_ARCH:-}" = "1" ] && return 0
    arch=$(uname -m)
    [ "$arch" = "x86_64" ] && return 0
    for binary in $BINARIES; do
        if [ -x "$HERE/$binary" ]; then
            die "i binari precompilati sono per x86_64, questa macchina è $arch: compila dai sorgenti (cargo build --release) oppure forza con CPDESKTOP_ALLOW_ANY_ARCH=1"
        fi
    done
}

uninstall() {
    need_write_access
    for binary in $BINARIES; do
        rm -f "$BINDIR/$binary"
        say "rimosso $BINDIR/$binary"
    done
    for desktop in $DESKTOP_FILES; do
        rm -f "$PREFIX/share/applications/$desktop"
        say "rimosso $PREFIX/share/applications/$desktop"
    done
    rm -f "$SESSION_FILE"
    say "rimosso $SESSION_FILE"
    rm -f "$SWAY_CONF"
    say "rimosso $SWAY_CONF (eventuale backup .bak lasciato)"
    rmdir "$ETCDIR" 2>/dev/null || true
    say "configurazione personale lasciata in ~/.config/cpdesktop"
    exit 0
}

# Dipendenze essenziali (senza, i binari non partono) separate da quelle
# opzionali (font): se le essenziali falliscono ci si ferma, per le
# opzionali si avvisa e si continua.
# Con argomento "strict" (--deps esplicito) senza root è un errore;
# nell'installazione normale si avvisa e si continua con i binari.
install_deps() {
    if ! is_root; then
        if [ "${1:-}" = "strict" ]; then
            die "--deps richiede root: sudo ./install.sh --deps"
        fi
        warn "senza root non posso installare le dipendenze di sistema."
        warn "se mancano, installale con: sudo ./install.sh --deps"
        warn "servono: libxkbcommon, libwayland-client, libxcb, libnotify (notify-send)"
        return 0
    fi
    if command -v apt-get >/dev/null 2>&1; then
        apt-get update -qq || warn "apt-get update fallito, provo comunque"
        apt-get install -y libxkbcommon0 libwayland-client0 libxcb1 libnotify-bin \
            || die "installazione delle dipendenze essenziali fallita (libxkbcommon0 libwayland-client0 libxcb1 libnotify-bin)"
        apt-get install -y fonts-inter \
            || warn "font Inter non installato (opzionale: va bene anche Noto Sans o DejaVu Sans)"
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y libxkbcommon wayland libxcb libnotify \
            || die "installazione delle dipendenze essenziali fallita (libxkbcommon wayland libxcb libnotify)"
        dnf install -y google-noto-sans-fonts \
            || warn "font Noto Sans non installato (opzionale)"
    elif command -v pacman >/dev/null 2>&1; then
        pacman -S --needed --noconfirm libxkbcommon wayland libxcb libnotify \
            || die "installazione delle dipendenze essenziali fallita (libxkbcommon wayland libxcb libnotify)"
        pacman -S --needed --noconfirm ttf-inter \
            || warn "font Inter non installato (opzionale: va bene anche Noto Sans o DejaVu Sans)"
    else
        warn "gestore di pacchetti sconosciuto: installa a mano le dipendenze essenziali (libxkbcommon, libwayland-client, libxcb, libnotify) se mancano"
    fi
}

# La config Sway da cui parte la sessione CP-Desktop: definisce $mod,
# avvia pannello e risparmio energetico, e lega terminale/launcher solo
# se esistono davvero (niente foot/wofi dati per scontati).
write_sway_conf() {
    mkdir -p "$ETCDIR"
    if [ -f "$SWAY_CONF" ]; then
        cp -p "$SWAY_CONF" "$SWAY_CONF.bak"
        say "config Sway esistente salvata in $SWAY_CONF.bak"
    fi

    terminal=""
    for candidate in foot alacritty kitty wezterm gnome-terminal konsole xterm; do
        if command -v "$candidate" >/dev/null 2>&1; then
            terminal="$candidate"
            break
        fi
    done
    launcher=""
    for candidate in "wofi --show drun" "fuzzel" "rofi -show drun" "dmenu_run"; do
        if command -v "${candidate%% *}" >/dev/null 2>&1; then
            launcher="$candidate"
            break
        fi
    done

    {
        cat <<EOF
# Sway + CP-Desktop: configurazione minima della sessione CP-Desktop.
# La sessione la avvia con: sway -c $SWAY_CONF
# Per usarla nella tua config Sway personale aggiungi invece:
#     include $SWAY_CONF
set \$mod Mod4
exec $BINDIR/cpdesktop-panel
exec $BINDIR/cpdesktop-powerd
EOF
        if [ -n "$terminal" ]; then
            say "bindsym \$mod+Return exec $terminal"
        else
            say "# nessun terminale trovato: installa foot (o alacritty/kitty) e decommenta"
            say "#bindsym \$mod+Return exec foot"
        fi
        if [ -n "$launcher" ]; then
            say "bindsym \$mod+d exec $launcher"
        else
            say "# nessun launcher trovato: installa wofi (o fuzzel/rofi) e decommenta"
            say "#bindsym \$mod+d exec wofi --show drun"
        fi
        cat <<'EOF'
bindsym $mod+Shift+q kill
bindsym $mod+Shift+e exec swaynag -t warning -m 'Uscire?' -B 'Sì' 'swaymsg exit'
output * bg #10161f solid_color
EOF
    } > "$SWAY_CONF"
    say "scritto $SWAY_CONF"
}

install_sway() {
    say "installo Sway (compositor leggero, solo Wayland)"
    if ! is_root; then
        die "--with-sway richiede root per installare Sway: sudo ./install.sh --with-sway"
    fi
    if command -v apt-get >/dev/null 2>&1; then
        apt-get install -y sway swaybg swayidle seatd \
            || die "installazione di Sway fallita"
    elif command -v dnf >/dev/null 2>&1; then
        dnf install -y sway swaybg swayidle \
            || die "installazione di Sway fallita"
    elif command -v pacman >/dev/null 2>&1; then
        pacman -S --needed --noconfirm sway swaybg swayidle \
            || die "installazione di Sway fallita"
    else
        die "gestore di pacchetti sconosciuto: installa Sway a mano, poi rilancia ./install.sh"
    fi
}

# Un file .desktop per entrare in sessione dal display manager. Exec punta
# alla config che avvia davvero il pannello, non a un Sway nudo.
write_session() {
    mkdir -p "$PREFIX/share/wayland-sessions"
    cat > "$SESSION_FILE" <<EOF
[Desktop Entry]
Name=CP-Desktop
Comment=CP-Desktop su Sway
Exec=sway -c $SWAY_CONF
Type=Application
DesktopNames=CP-Desktop
EOF
    say "scritto $SESSION_FILE"
    case "$PREFIX" in
        "$HOME"|"$HOME"/*)
            warn "con PREFIX sotto \$HOME il display manager potrebbe non vedere la sessione (cerca in /usr/share/wayland-sessions e /usr/local/share/wayland-sessions)"
            ;;
    esac
}

write_desktop_entries() {
    mkdir -p "$PREFIX/share/applications"
    cat > "$PREFIX/share/applications/cpdesktop-settings.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=CP-Desktop Settings
Comment=Configure the panel, gestures, power and calendar
Exec=$BINDIR/cpdesktop-settings
Icon=preferences-system
Categories=Settings;DesktopSettings;
EOF
    cat > "$PREFIX/share/applications/cpdesktop-calendar.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=CP-Desktop Calendar
Comment=Events, reminders and alarms
Exec=$BINDIR/cpdesktop-calendar
Icon=office-calendar
Categories=Office;Calendar;
EOF
    cat > "$PREFIX/share/applications/cpdesktop-store.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=CP-Desktop App Store
Comment=Install Flatpak, Snap and native apps
Exec=$BINDIR/cpdesktop-store
Icon=system-software-install
Categories=System;PackageManager;
EOF
}

install_binaries() {
    mkdir -p "$BINDIR"
    installed=0
    panel_installed=0
    for binary in $BINARIES; do
        if [ -x "$HERE/$binary" ]; then
            install -Dm755 "$HERE/$binary" "$BINDIR/$binary"
            say "installato $BINDIR/$binary"
            installed=$((installed + 1))
            [ "$binary" = "cpdesktop-panel" ] && panel_installed=1
        elif [ -x "$HERE/target/release/$binary" ]; then
            install -Dm755 "$HERE/target/release/$binary" "$BINDIR/$binary"
            say "installato $BINDIR/$binary"
            installed=$((installed + 1))
            [ "$binary" = "cpdesktop-panel" ] && panel_installed=1
        else
            warn "$binary non trovato (compila con: cargo build --release)"
        fi
    done
    if [ "$panel_installed" -ne 1 ]; then
        die "cpdesktop-panel non trovato: installazione incompleta ($installed binari installati). Scarica il tarball della release o compila con: cargo build --release"
    fi
    say "binari installati: $installed su 7"
}

if [ $# -gt 1 ]; then
    printf 'errore: troppe opzioni\n' >&2
    usage >&2
    exit 2
fi

case "${1:-}" in
    --uninstall)
        uninstall
        ;;
    --with-sway)
        need_write_access
        check_arch
        install_deps
        install_sway
        ;;
    --deps)
        install_deps strict
        say "dipendenze installate (nessun binario toccato: ./install.sh per installare CP-Desktop)"
        exit 0
        ;;
    "")
        need_write_access
        check_arch
        install_deps
        ;;
    -h|--help)
        usage
        exit 0
        ;;
    *)
        printf 'errore: opzione sconosciuta: %s\n' "$1" >&2
        usage >&2
        exit 2
        ;;
esac

install_binaries
write_sway_conf
write_session
write_desktop_entries

say ""
say "Fatto."
say "  · Sessione: scegli CP-Desktop al login (avvia Sway con $SWAY_CONF)"
say "  · Sway:     exec cpdesktop-panel          (in ~/.config/sway/config)"
say "  · Hyprland: exec-once = cpdesktop-panel"
say "  · X11:      cpdesktop-panel &"
say "  · Config:   ~/.config/cpdesktop/config.toml"
say "  · Comandi:  cpdesktop-panel --help"
