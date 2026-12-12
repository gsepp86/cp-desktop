# CP-Desktop

**Un desktop environment in stile Windows 11 per Linux — Wayland e X11, scritto in Rust.**

![Desktop](docs/screenshots/desktop.svg)

> Il nome del prodotto è **CP-Desktop**: binari `cpdesktop-*`, configurazione in
> `~/.config/cpdesktop/`. I crate interni si chiamano ancora `vetro-*` (nome di
> lavoro del prototipo): è un dettaglio del codice, non dell'interfaccia.

---

## Italiano

CP-Desktop è un *desktop environment* leggero: un pannello, **due** menù Start
(quello di Windows 11 e una versione minimale in stile whisker), un pannello
impostazioni bilingue, un calendario con promemoria e allarmi, un salvaschermo e
la gestione del risparmio energetico.

### Installazione in tre passi

```bash
tar xzf cpdesktop-*.tar.gz && cd cpdesktop-*/
sudo ./install.sh            # binari + dipendenze
exec-once = cpdesktop-panel  # oppure: cpdesktop-panel &
```

`sudo ./install.sh --with-sway` installa anche **Sway**, il compositor
consigliato: è il più leggero fra quelli che supportano `wlr-layer-shell`
(nessun demone grafico, nessun JavaScript, ~1 MB di RAM a riposo), e il pannello
si aggancia alla sua barra. Con X11 basta un window manager EWMH (xfwm4,
openbox, i3).

Dettagli in [docs/INSTALL.md](docs/INSTALL.md).

### Cosa c'è dentro

| Componente | Binario | Cosa fa |
|---|---|---|
| Pannello | `cpdesktop-panel` | Barra centrata, icone delle app, striscia dei desktop, orologio, miniature al passaggio |
| Menù Start | *(dentro il pannello)* | Due stili: griglia Windows 11 oppure minimale con categorie, app e preferite in basso |
| Impostazioni | `cpdesktop-settings` | 10 sezioni: sistema, aspetto, gesti, dispositivi, suono, schermo, energia, salvaschermo, calendario, informazioni |
| Calendario | `cpdesktop-calendar` | Mese con mappa di intensità, agenda, promemoria, allarmi, aggiunta in linguaggio naturale |
| Salvaschermo | `cpdesktop-screensaver` | Orologio a schermo intero, si chiude al primo input |
| Risparmio energetico | `cpdesktop-powerd` | Attenua → schermo spento → blocco → sospensione |

### Screenshot

**Menù Start, pannello e categorie**

![Start menu](docs/screenshots/desktop.svg)

**Impostazioni (italiano, tema chiaro)**

![Impostazioni](docs/screenshots/settings.svg)

**Calendario con promemoria e aggiunta rapida**

![Calendario](docs/screenshots/calendar.svg)

> Gli screenshot sono ricostruzioni vettoriali dell'interfaccia disegnata da
> `vetro-ui`: la stessa geometria, gli stessi colori e gli stessi testi del
> codice.

### Impostazioni

Tutto quello che serve a un DE, in italiano e inglese (lingua scelta dalla
sezione Sistema, o da `$LANG`):

* **Sistema** — posizione e altezza della barra, etichette, orologio, miniature,
  stile del menù Start, lingua.
* **Aspetto** — tema chiaro/scuro/automatico, colore principale, trasparenza,
  angoli, animazioni e loro velocità, **stile icone** (Fluent, Contorno, Pieno).
* **Gesti** — tre e quattro dita come Windows 11, soglie, associazioni, **angoli
  attivi** e numero di **desktop virtuali** con la striscia nel pannello.
* **Dispositivi** — stampanti da CUPS e dispositivi Bluetooth da BlueZ.
* **Suono** — volume, silenzioso, suoni di sistema, quale mixer pilotare
  (`wpctl`/`pactl`).
* **Schermo** — modo attuale, scala dell'interfaccia, barra su ogni monitor.
* **Energia, Salvaschermo, Calendario, Informazioni**.

### Il calendario è più veloce di quello di Windows

* **niente web view** — Windows Calendar è una vista WebView2; qui tutto è
  disegnato in locale;
* **indice per giorno** — gli eventi sono in un JSON locale indicizzato in una
  `BTreeMap<giorno, occorrenze>`: una query su un mese costa qualche migliaio di
  confronti;
* **aggiunta in una riga** — `domani 15:30 dentista 45m`, `ogni lunedì 9:00
  standup !!`, `in 3 ore call`, `12 marzo compleanno`, con anteprima dal vivo;
* **allarmi in un heap** — il demone dorme fino alla prossima scadenza e
  recupera quelle perse durante la sospensione;
* **promemoria separati** dagli eventi, e **mappa di intensità** nel mese.

### Risparmio di risorse

Il pannello non fa polling: il timeout del ciclo è un frame (16 ms) solo mentre
qualcosa si muove, altrimenti 200 ms per il cambio di secondo. Nessun processo
in background quando il salvaschermo è spento, nessuna web view, nessuno shader:
una superficie, un buffer, `tiny-skia` per i pixel e `fontdue` per il testo.

### Comandi IPC

```bash
SOCK=$XDG_RUNTIME_DIR/cpdesktop/ipc.sock
echo '{"cmd":"toggle-start"}'    | socat - $SOCK
echo '{"cmd":"toggle-calendar"}' | socat - $SOCK
echo '{"cmd":"open-settings","page":"gestures"}' | socat - $SOCK
echo '{"cmd":"status"}'          | socat - $SOCK
echo '{"cmd":"gesture","fingers":3,"direction":"up"}' | socat - $SOCK
```

### Stato e limiti noti

Il progetto compila, i test passano e i binari si installano; non è un DE
finito:

* il backend **Wayland** copre layer-shell, `wl_shm`, puntatore, tastiera e
  configurazione, ma **non** elenca le finestre
  (`zwlr_foreign_toplevel_management_v1`) e non legge il tempo di inattività
  (`ext-idle-notify-v1`): sul pannello Wayland compaiono le app fissate, non le
  finestre aperte;
* le miniature su Wayland richiedono un protocollo di cattura: su X11
  funzionano già;
* su X11 senza compositor la barra è opaca;
* i gesti del touchpad arrivano via IPC (X11 e Wayland li consumano prima);
* "mostra desktop" usa `_NET_SHOWING_DESKTOP`.

---

## English

CP-Desktop is a lightweight desktop environment for Linux with a Windows 11
look: a centred taskbar with hover previews, **two** start menu styles
(Windows 11 grid, or a minimal whisker menu with categories and a favourites
strip), a bilingual ten-page settings window, a calendar with reminders and
alarms, a screensaver and a power-saving ladder.

### Install

```bash
tar xzf cpdesktop-*.tar.gz && cd cpdesktop-*/
sudo ./install.sh              # binaries and dependencies
sudo ./install.sh --with-sway  # plus Sway, the recommended compositor
```

Then `exec-once = cpdesktop-panel` (Sway/Hyprland) or `cpdesktop-panel &` on
X11. See [docs/INSTALL.md](docs/INSTALL.md).

### Build from source

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
cargo build --release
sudo ./install.sh
```

### Why the calendar is fast

No web view. Events live in a local JSON file indexed into a
`BTreeMap<day, occurrences>`; quick add understands a sentence; alarms sit in a
binary heap so the daemon sleeps until the next one is due and catches up after
suspend.

### Layout

```
crates/
  vetro-core/      config, theme tokens, XDG app catalog, gestures, i18n, IPC
  vetro-ui/        canvas (tiny-skia + fontdue), icons, panel, start menu,
                   calendar, settings, screensaver — all pure drawing code
  vetro-calendar/  store, recurrence, natural language, alarm heap
  vetro-shell/     Wayland and X11 backends, the shell loop, the binaries
```

Everything above the backends is platform independent and unit tested with
`cargo test`. The build and the tests are green on CI.

---

## Licenza

MIT.
