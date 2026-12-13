# CP-Desktop

**Un desktop environment in stile Windows 11 e macOS per Linux — Wayland e X11, scritto in Rust.**

![Desktop](docs/screenshots/desktop.svg)

> Il nome del prodotto è **CP-Desktop**: binari `cpdesktop-*`, configurazione in
> `~/.config/cpdesktop/`. I crate interni si chiamano ancora `vetro-*` (nome di
> lavoro del prototipo): è un dettaglio del codice, non dell'interfaccia.

---

## Italiano

CP-Desktop è un *desktop environment* leggero: un pannello, **due** menù Start
(Windows 11 e minimale in stile whisker), **due temi** (Windows 11 e macOS), un
pannello impostazioni bilingue con 12 sezioni, un **assistente online gratuito**
in stile Siri, un **App Store** minimale, un'**installer** che consiglia le app che
completano il desktop, sfondi che ruotano, un calendario con promemoria e allarmi,
un salvaschermo e il risparmio energetico.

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
openbox, i3). Dettagli in [docs/INSTALL.md](docs/INSTALL.md).

### Cosa c'è dentro

| Componente | Binario | Cosa fa |
|---|---|---|
| Pannello | `cpdesktop-panel` | Barra centrata, icone delle app, striscia dei desktop, orologio, miniature al passaggio, pulsante assistente |
| Menù Start | *(dentro il pannello)* | Due stili: griglia Windows 11 oppure minimale con categorie, app e preferite in basso |
| Impostazioni | `cpdesktop-settings` | 12 sezioni, italiano e inglese |
| Assistente | *(dentro il pannello)* | Siri-like: intenti sul dispositivo, poi il modello scelto in base alla domanda |
| App Store | `cpdesktop-store` | Catalogo Flatpak/Snap/nativo, categorie, anteprima, formato preferito |
| Installer | `cpdesktop-setup` | Le app che completano il desktop, con alternative selezionabili e modificabili |
| Calendario | `cpdesktop-calendar` | Mese con mappa di intensità, agenda, promemoria, allarmi, aggiunta in linguaggio naturale |
| Salvaschermo | `cpdesktop-screensaver` | Orologio a schermo intero, si chiude al primo input |
| Risparmio energetico | `cpdesktop-powerd` | Attenua → schermo spento → blocco → sospensione |

### Screenshot

**Menù Start, pannello e categorie (tema Windows 11)**

![Start menu](docs/screenshots/desktop.svg)

**Tema macOS: vibrancy, dock e assistente**

![Tema macOS](docs/screenshots/macos.svg)

**App Store: categorie, formati, anteprima**

![App Store](docs/screenshots/store.svg)

**Impostazioni (italiano, tema chiaro)**

![Impostazioni](docs/screenshots/settings.svg)

**Calendario con promemoria e aggiunta rapida**

![Calendario](docs/screenshots/calendar.svg)

> Gli screenshot sono ricostruzioni vettoriali dell'interfaccia disegnata da
> `vetro-ui`: la stessa geometria, gli stessi colori e gli stessi testi del codice.

### Tema macOS

In **Aspetto → Tema** si sceglie Windows 11 o **macOS**: cambiano palette
(vibrancy traslucida, blu di sistema `#0a84ff`), raggi (10 px), pesi e colori di
tutti i controlli. Lo stesso renderer disegna entrambi: non c'è una seconda
interfaccia da mantenere.

### Assistente (gratis, Siri-like)

* **Prima il dispositivo** — «apri Firefox», «che ore sono», «aggiungi domani
  15:00 dentista», «volume 30», «blocca», «impostazioni gesti» girano in locale,
  senza rete.
* **Poi il modello**, solo per le domande. `ModelRouter` sceglie in base alla
  domanda: codice → coder, «perché/dimostra/confronta» → reasoning, altrimenti il
  modello veloce.
* **Gratis di default**: Ollama locale se risponde (`llama3.2`), altrimenti i
  modelli gratuiti di OpenRouter (`…:free`) con una chiave che incolli tu in
  **Impostazioni → Assistente**. La chiave resta in `config.toml` e non viene mai
  mostrata (solo le ultime 4 cifre).
* **Massimo 3 righe** per risposta, come richiesto; «approfondisci», «spiegami
  meglio», «explain more» tolgono il limite.
* **Lettura ad alta voce** opzionale con `spd-say`/`espeak-ng`.

```bash
echo '{"cmd":"gesture","fingers":3,"direction":"up"}' | socat - $XDG_RUNTIME_DIR/cpdesktop/ipc.sock
```

### App Store e installer

* `cpdesktop-store` legge il catalogo dai tool già presenti: `flatpak remote-ls`,
  `snap find` e il menù XDG. Categorie, ricerca, **formato preferito** (Flatpak,
  Snap, Native, AppImage) e filtro «solo installate»; l'installazione è un solo
  comando per app.
* `cpdesktop-setup` è il primo avvio: una riga per ogni cosa che serve al
  desktop (browser, terminale, file, editor, screenshot, media, immagini, archivi,
  calcolatrice), con la **raccomandazione e due alternative**, il tick per
  includerla, un campo per **aggiungere un'altra app**. La scelta è salvata in
  `~/.local/state/cpdesktop/setup.json` e si può riaprire e modificare quando
  vuoi.

### Sfondi a rotazione

In **Impostazioni → Sfondo**: cartella, intervallo in minuti, adattamento
(fill/fit/stretch/center), casuale, e un pulsante che apre una galleria di sfondi
gratuiti. Il desktop non può impostare lo sfondo da solo (su Wayland appartiene
al compositor): il pannello chiede a `swaybg`, o a `feh` su X11, quindi nessun
processo in più resta acceso.

### Il calendario è più veloce di quello di Windows

* **niente web view** — Windows Calendar è una vista WebView2; qui tutto è
  disegnato in locale;
* **indice per giorno** — gli eventi sono in un JSON locale indicizzato in una
  `BTreeMap<giorno, occorrenze>`;
* **aggiunta in una riga** — `domani 15:30 dentista 45m`, `ogni lunedì 9:00
  standup !!`, `in 3 ore call`, con anteprima dal vivo;
* **allarmi in un heap** — il demone dorme fino alla prossima scadenza e recupera
  quelle perse durante la sospensione;
* **promemoria separati** dagli eventi, e **mappa di intensità** nel mese.

### Risparmio di risorse

Il pannello non fa polling: un frame (16 ms) solo mentre qualcosa si muove,
altrimenti 200 ms per il cambio di secondo. Nessun processo in background quando
il salvaschermo è spento, nessuna web view, nessuno shader: una superficie, un
buffer, `tiny-skia` per i pixel e `fontdue` per il testo.

### Comandi IPC

```bash
SOCK=$XDG_RUNTIME_DIR/cpdesktop/ipc.sock
echo '{"cmd":"toggle-start"}'    | socat - $SOCK
echo '{"cmd":"toggle-calendar"}' | socat - $SOCK
echo '{"cmd":"open-settings","page":"assistant"}' | socat - $SOCK
echo '{"cmd":"status"}'          | socat - $SOCK
echo '{"cmd":"gesture","fingers":3,"direction":"up"}' | socat - $SOCK
```

### Stato e limiti noti

Il progetto compila, i test passano e i binari si installano; non è un DE
finito:

* il backend **Wayland** non elenca le finestre
  (`zwlr_foreign_toplevel_management_v1`) e non legge l'inattività
  (`ext-idle-notify-v1`): sul pannello Wayland compaiono le app fissate;
* le miniature su Wayland richiedono un protocollo di cattura: su X11 funzionano;
* su X11 senza compositor la barra è opaca;
* i gesti del touchpad arrivano via IPC;
* gli **angoli attivi** hanno le impostazioni; l'azione richiede di leggere il
  puntatore globale (su X11 è fattibile, su Wayland non c'è protocollo);
* i desktop virtuali si cambiano con `swaymsg`, `hyprctl` o `wmctrl`;
* la **risoluzione** la decide il compositor: la pagina Schermo la mostra e
  imposta scala e barra su ogni monitor.

---

## English

CP-Desktop is a lightweight desktop environment for Linux with a Windows 11 and
macOS look: a centred taskbar with hover previews, **two** start menu styles,
**two** themes, a bilingual twelve-page settings window, a **free Siri-like
assistant**, a minimal **App Store**, a first-run **installer** that suggests the
apps that complete the desktop, rotating wallpapers, a calendar with reminders and
alarms, a screensaver and a power-saving ladder.

### Install

```bash
tar xzf cpdesktop-*.tar.gz && cd cpdesktop-*/
sudo ./install.sh              # binaries and dependencies
sudo ./install.sh --with-sway  # plus Sway, the recommended compositor
```

Then `exec-once = cpdesktop-panel` (Sway/Hyprland) or `cpdesktop-panel &` on
X11. See [docs/INSTALL.md](docs/INSTALL.md).

### In the box

* **Panel** — centred bar, app icons, desktop strip, clock, hover previews, and
  the assistant button.
* **Start menu** — Windows 11 grid, or the minimal whisker style with categories
  and a favourites strip; both attached to the bar.
* **Settings** — system, appearance (Windows 11 or macOS theme, icon style),
  gestures, hot corners, devices (CUPS, BlueZ), sound, display, assistant,
  wallpaper, power, screensaver, calendar, about — English and Italian.
* **Assistant** — on-device intents first (apps, time, calendar, volume, lock,
  settings), then a model picked from the question (code / reasoning / fast).
  Free by default: local Ollama, else OpenRouter's free models with a key you
  paste in the settings. Answers are clamped to three lines unless you ask to
  elaborate; optional read-aloud with `spd-say`.
* **App Store** — reads Flatpak, Snap and the XDG menu, with categories, a
  preview, a preferred format and an install command per app.
* **Setup** — one row per job the desktop needs, with alternatives, a tick, and
  room to add your own app; saved and editable.
* **Wallpapers** — rotate a folder on a schedule through `swaybg`/`feh`, with a
  button to a free gallery.
* **Calendar** — no web view, day index, one-line quick add, alarms in a heap.
* **Screensaver, power ladder, gestures** as above.

### Build from source

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
cargo build --release
sudo ./install.sh
```

Everything above the Wayland/X11 backends is platform independent and unit tested
with `cargo test`. The build, the tests and the release are green on CI.

### Layout

```
crates/
  vetro-core/      config, theme tokens (Windows 11 + macOS), XDG catalog,
                   gestures, i18n, IPC, assistant, store and setup catalogs
  vetro-ui/        canvas, icons, panel, start menu, calendar, settings,
                   assistant, store, setup, screensaver — pure drawing
  vetro-calendar/  store, recurrence, natural language, alarm heap
  vetro-shell/     Wayland and X11 backends, the shell loop, the binaries
```

---

## Licenza

MIT.

