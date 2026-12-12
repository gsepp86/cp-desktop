# Installare CP-Desktop

CP-Desktop è un pannello + menù + impostazioni + calendario. Non è un compositor:
si appoggia a quello che hai già. Il percorso consigliato è **Sway**, perché è
il più leggero che offra `wlr-layer-shell` (il protocollo con cui il pannello si
aggancia alla barra).

## 0. Il compositor consigliato: Sway

| Compositor | RAM a riposo | Layer shell | Note |
|---|---|---|---|
| **Sway** | ~40 MB con 3 finestre | sì | consigliato, solo Wayland, config testuale |
| Hyprland | ~120 MB | sì | effetti e animazioni, più pesante |
| river | ~10 MB | sì | minimalissimo, gestione finestre a tag |
| KWin (Plasma) | ~250 MB | sì | se hai già Plasma |
| xfwm4 / openbox / i3 | ~20 MB | no (X11) | funziona via EWMH, niente trasparenza |

```bash
sudo ./install.sh --with-sway     # installa Sway + una config minima per CP-Desktop
```

Poi aggiungi a `~/.config/sway/config`:

```
include /etc/cpdesktop/sway.conf
```

e riavvia la sessione.

## 1. Binari

```bash
tar xzf cpdesktop-*.tar.gz
cd cpdesktop-*/
sudo ./install.sh
```

Installa in `/usr/local/bin`:

| Binario | A cosa serve | Quando parte |
|---|---|---|
| `cpdesktop-panel` | pannello, menù Start, calendario a scomparsa | all'avvio della sessione |
| `cpdesktop-settings` | impostazioni | su richiesta |
| `cpdesktop-calendar` | calendario in finestra | su richiesta |
| `cpdesktop-screensaver` | orologio a schermo intero | quando la sessione è inattiva |
| `cpdesktop-powerd` | risparmio energetico senza pannello | opzionale |

## 2. Avvio

Sway / Hyprland:

```
exec-once = cpdesktop-panel
```

X11 (`~/.xinitrc` o autostart del DE):

```sh
cpdesktop-panel &
```

## 3. Configurazione

Al primo avvio nasce `~/.config/cpdesktop/config.toml` con tutti i valori. Il
pannello lo rilegge quando cambia, quindi si può modificare a mano senza
riavviare. Gli eventi del calendario stanno in
`~/.local/state/cpdesktop/calendar.json`.

Le impostazioni si trovano anche nell'interfaccia: `cpdesktop-settings`
(sezione **Sistema** per la lingua, **Aspetto** per tema e stile icone,
**Gesti** per angoli attivi e desktop virtuali, **Dispositivi** per stampanti e
Bluetooth, **Suono**, **Schermo**).

## Dipendenze

* `libxkbcommon` — tastiera;
* `libwayland-client` (Wayland) e `libxcb` (X11);
* `libnotify` (`notify-send`) per gli allarmi;
* un font: Inter se c'è, altrimenti Noto Sans o DejaVu Sans;
* opzionali: `wpctl` o `pactl` per il volume, `lpstat` per le stampanti,
  `bluetoothctl` per il Bluetooth, `xrandr` o `wlr-randr` per il modo video.

## Disinstallare

```bash
sudo ./install.sh --uninstall
rm -rf ~/.config/cpdesktop ~/.local/state/cpdesktop
```
