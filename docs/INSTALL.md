# Installare CP-Desktop

CP-Desktop è un pannello + menù + impostazioni + calendario. Non è un compositor:
si appoggia a quello che hai già. Il percorso consigliato è **Sway**, perché è
il più leggero che offra `wlr-layer-shell` (il protocollo con cui il pannello si
aggancia alla barra).

## 0. Il compositor consigliato: Sway

| Compositor | RAM a riposo | Layer shell | Note |
|---|---|---|---|
| **Sway** | qualche decina di MB | sì | consigliato, solo Wayland, config testuale |
| Hyprland | ~100 MB e oltre | sì | effetti e animazioni, più pesante |
| river | ~10 MB | sì | minimalissimo, gestione finestre a tag |
| KWin (Plasma) | centinaia di MB | sì | se hai già Plasma |
| xfwm4 / openbox / i3 | qualche decina di MB | no (X11) | funziona via EWMH, niente trasparenza |

I valori sono ordini di grandezza a riposo, non misure: contano finestre
aperte, driver e risoluzione. Il pannello CP-Desktop da solo usa pochi MB;
è l'intera sessione (compositor + pannello) a stare in qualche decina di MB
con Sway.

```bash
sudo ./install.sh --with-sway     # installa Sway + una config minima per CP-Desktop
```

L'installazione scrive `/etc/cpdesktop/sway.conf` (con backup `.bak` di
quella precedente) e una sessione `CP-Desktop` per il display manager che
avvia `sway -c /etc/cpdesktop/sway.conf`: quella config avvia pannello e
risparmio energetico. Se hai già una tua config Sway e preferisci partire
da lì, aggiungi invece a `~/.config/sway/config`:

```
include /etc/cpdesktop/sway.conf
```

e riavvia la sessione.

## 1. Binari

```bash
tar xzf cp-desktop-*.tar.gz
cd cp-desktop-*/
sudo ./install.sh
```

Verifica facoltativa: `sha256sum -c cp-desktop-*.tar.gz.sha256` prima di
estrarre. I binari precompilati sono per **x86_64**; su altre architetture
compila dai sorgenti.

Installa in `/usr/local/bin` (o in `$PREFIX/bin`):

| Binario | A cosa serve | Quando parte |
|---|---|---|
| `cpdesktop-panel` | pannello, menù Start, calendario a scomparsa, impostazioni rapide | all'avvio della sessione |
| `cpdesktop-settings` | impostazioni | su richiesta |
| `cpdesktop-calendar` | calendario in finestra | su richiesta |
| `cpdesktop-screensaver` | orologio a schermo intero | quando la sessione è inattiva |
| `cpdesktop-powerd` | risparmio energetico | all'avvio della sessione (dalla config Sway) |
| `cpdesktop-store` | App Store (Flatpak/Snap/nativo) | su richiesta |
| `cpdesktop-setup` | installer di primo avvio con le app consigliate | su richiesta / primo avvio |

Opzioni di `install.sh`:

* `./install.sh` — dipendenze essenziali + binari + sessione + voci menù;
* `./install.sh --deps` — solo le dipendenze di sistema (richiede root);
* `./install.sh --with-sway` — come sopra, più Sway;
* `PREFIX=$HOME/.local ./install.sh` — binari in casa, senza root (le
  dipendenze di sistema vanno installate a parte con `sudo ./install.sh
  --deps`; il display manager potrebbe non vedere la sessione utente).

## 2. Avvio

Il modo semplice: scegli la sessione **CP-Desktop** al login.

A mano, a seconda del compositor:

Sway (`~/.config/sway/config`):

```
exec cpdesktop-panel
```

Hyprland (`~/.config/hypr/hyprland.conf`):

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

Essenziali (senza, i binari non partono; `install.sh` si ferma se non
riesce a installarle):

* `libxkbcommon` — tastiera;
* `libwayland-client` (Wayland) e `libxcb` (X11);
* `libnotify` (`notify-send`) per gli allarmi.

Opzionali (se mancano, `install.sh` avvisa e continua):

* un font: Inter se c'è, altrimenti Noto Sans o DejaVu Sans;
* opzionali: `wpctl` o `pactl` per il volume, `lpstat` per le stampanti,
  `bluetoothctl` per il Bluetooth, `xrandr` o `wlr-randr` per il modo video.

## Disinstallare

```bash
sudo ./install.sh --uninstall
rm -rf ~/.config/cpdesktop ~/.local/state/cpdesktop
```

`--uninstall` rimuove i sette binari, le voci menù in
`share/applications`, la sessione in `share/wayland-sessions` e
`/etc/cpdesktop/sway.conf` (rispettando `PREFIX`); lascia l'eventuale
backup `sway.conf.bak` e la configurazione personale.
