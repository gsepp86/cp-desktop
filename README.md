# CP-Desktop

**Un desktop environment leggero per Linux — Wayland e X11, scritto in Rust.**

![Desktop](docs/screenshots/desktop.svg)

> Il progetto si chiama **CP-Desktop**: binari `cpdesktop-*`, configurazione in
> `~/.config/cpdesktop/`, socket IPC in `$XDG_RUNTIME_DIR/cpdesktop/`.

---

## Italiano

CP-Desktop è un *desktop environment* leggero: un pannello, **tre** menù Start
(a griglia, minimale e Launchpad), **due temi** (Windows 11 e macOS), un pannello impostazioni
bilingue con 13 sezioni, un **assistente online gratuito**, un **App Store**
minimale, un'**installer** che consiglia le app che completano il desktop, sfondi
che ruotano, un calendario con promemoria e allarmi, un salvaschermo e il
risparmio energetico.

### Installazione in tre passi

```bash
tar xzf cp-desktop-*.tar.gz && cd cp-desktop-*/
sudo ./install.sh            # binari + dipendenze
# poi scegli la sessione CP-Desktop al login, oppure avvia il pannello:
#   Sway:     exec cpdesktop-panel        (in ~/.config/sway/config)
#   Hyprland: exec-once = cpdesktop-panel
#   X11:      cpdesktop-panel &
```

`sudo ./install.sh --with-sway` installa anche **Sway**, il compositor
consigliato: è fra i più leggeri che supportano `wlr-layer-shell` (nessun
demone grafico, nessun JavaScript; l'intera sessione Sway + pannello sta in
qualche decina di MB di RAM, il pannello da solo ne usa pochi), e il pannello
si aggancia alla sua barra. Con X11 basta un window manager EWMH (xfwm4,
openbox, i3). `./install.sh --deps` installa solo le dipendenze di sistema;
con `PREFIX=$HOME/.local` i binari si installano senza root. Dettagli in
[docs/INSTALL.md](docs/INSTALL.md).

### Cosa c'è dentro

| Componente | Binario | Cosa fa |
|---|---|---|
| Pannello | `cpdesktop-panel` | Barra centrata, icone delle app, striscia dei desktop, orologio, miniature al passaggio (X11), pulsante assistente, area di sistema con flyout delle impostazioni rapide |
| Menù Start | *(dentro il pannello)* | Tre stili: **griglia**, **minimale** e **Launchpad** (icone a pagine e cestino per disinstallare); il tema macOS li stacca dalla barra |
| Impostazioni | `cpdesktop-settings` | 13 sezioni (con **Applicazioni** per disinstallare e **Stampanti**), italiano e inglese |
| Assistente | *(dentro il pannello)* | Intent sul dispositivo, poi il modello scelto in base alla domanda |
| App Store | `cpdesktop-store` | Catalogo Flatpak/Snap/nativo, categorie, anteprima, formato preferito |
| Installer | `cpdesktop-setup` | Le app che completano il desktop, con alternative selezionabili e modificabili |
| Calendario | `cpdesktop-calendar` | Mese con mappa di intensità, agenda, promemoria, allarmi, aggiunta in linguaggio naturale |
| Salvaschermo | `cpdesktop-screensaver` | Orologio a schermo intero, si chiude al primo input |
| Risparmio energetico | `cpdesktop-powerd` | Attenua → schermo spento → blocco → sospensione |

### Menù Start: screenshot

**Tema Windows 11 — griglia**

![Start Windows 11](docs/screenshots/start-windows.svg)

**Tema Windows 11 — minimale**

![Start Windows 11 minimale](docs/screenshots/start-windows-minimal.svg)

**Tema macOS — griglia**, staccato dalla barra da uno spazio di 10 px

![Start macOS](docs/screenshots/start-macos.svg)

**Tema macOS — minimale**, con lo stesso spazio sotto il menù

![Start macOS minimale](docs/screenshots/start-macos-minimal.svg)

**Launchpad** — lo stile nuovo, con il cestino: è l'anteprima in alto.

> Gli screenshot sono ricostruzioni vettoriali dell'interfaccia disegnata da
> `vetro-ui`: la stessa geometria, gli stessi colori e gli stessi testi del codice.

### Altre schermate

**Impostazioni (italiano, tema chiaro)**

![Impostazioni](docs/screenshots/settings.svg)

**App Store: categorie, formati, anteprima**

![App Store](docs/screenshots/store.svg)

**Calendario con promemoria e aggiunta rapida**

![Calendario](docs/screenshots/calendar.svg)

### I due temi

In **Aspetto → Tema** si sceglie **Windows 11** o **macOS**: cambiano palette
(superfici piene o traslucide), raggi, pesi e colori di tutti i controlli. Con
macOS i menù si staccano dalla barra di 10 px. Lo stesso renderer disegna
entrambi: non c'è una seconda interfaccia da mantenere.

### Assistente (gratis)

* **Prima il dispositivo** — «apri Firefox», «che ore sono», «aggiungi domani
  15:00 dentista», «volume 30», «blocca», «impostazioni gesti» girano in locale,
  senza rete.
* **Poi il modello**, solo per le domande: `ModelRouter` sceglie in base alla
  domanda (codice → coder, «perché/dimostra/confronta» → reasoning, altrimenti
  il modello veloce).
* **Gratis di default**: Ollama locale se risponde, altrimenti i modelli gratuiti
  di OpenRouter (`…:free`) con una chiave che incolli tu in **Impostazioni →
  Assistente**, dove si può modificare. La chiave resta in `config.toml` e non
  viene mai mostrata per intero (solo le ultime 4 cifre).
* **Righe di risposta**: 3 di default, regolabili in **Impostazioni →
  Assistente**; «approfondisci», «spiegami meglio», «explain more» alzano il
  limite per quella risposta.
* **Lettura ad alta voce** opzionale con `spd-say`/`espeak-ng`.

### App Store e installer

* `cpdesktop-store` legge il catalogo dai tool già presenti: `flatpak remote-ls`,
  `snap find` e il menù XDG. Categorie, ricerca, **formato preferito** (Flatpak,
  Snap, Native, AppImage) e filtro «solo installate»; l'installazione è un solo
  comando per app.
* `cpdesktop-setup` è il primo avvio: una riga per ogni cosa che serve al
  desktop (browser, terminale, file, editor, screenshot, media, immagini, archivi,
  calcolatrice), con **raccomandazione e due alternative**, il tick per includerla,
  un campo per **aggiungere un'altra app**. La scelta è salvata in
  `~/.local/state/cpdesktop/setup.json` e si può riaprire e modificare.

### Sfondi a rotazione

In **Impostazioni → Sfondo**: cartella (modificabile lì, default
`~/Pictures/Wallpapers`), intervallo in minuti, adattamento, casuale, e un
pulsante che apre una galleria di sfondi gratuiti. Il desktop non
può impostare lo sfondo da solo (su Wayland appartiene al compositor): il pannello
chiede a `swaybg`, o a `feh` su X11.

### Il calendario è veloce

* **niente web view** — tutto è disegnato in locale;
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

* il backend **Wayland** può restare limitato dove il compositor non offre i
  protocolli giusti: l'elenco finestre richiede
  `zwlr_foreign_toplevel_management_v1` e l'inattività `ext-idle-notify-v1`;
  dove mancano, sul pannello compaiono le app fissate e il risparmio
  energetico non si attiva da solo;
* le miniature delle finestre funzionano su **X11**; su Wayland richiedono un
  protocollo di cattura che il pannello non usa ancora;
* su X11 senza compositor la barra è opaca;
* i gesti del touchpad arrivano via IPC;
* gli **angoli attivi** hanno le impostazioni; l'azione richiede di leggere il
  puntatore globale (su X11 è fattibile, su Wayland non c'è protocollo);
* i desktop virtuali si cambiano con `swaymsg`, `hyprctl` o `wmctrl`;
* la **risoluzione** la decide il compositor: la pagina Schermo la mostra e
  imposta scala e barra su ogni monitor.

---

## English

CP-Desktop is a lightweight desktop environment for Linux: a centred taskbar with
hover previews, **three** start menu styles (a grid, a minimal menu with
categories and a favourites strip, and the macOS Launchpad with a trash that
uninstalls apps), **two** themes (Windows 11 and macOS), a bilingual thirteenth-page
settings window, a **free assistant**, a minimal **App Store**, a
first-run **installer** that suggests the apps that complete the desktop, rotating
wallpapers, a calendar with reminders and alarms, a screensaver and a power-saving
ladder.

### Install

```bash
tar xzf cp-desktop-*.tar.gz && cd cp-desktop-*/
sudo ./install.sh              # binaries and dependencies
sudo ./install.sh --with-sway  # plus Sway, the recommended compositor
```

Then pick the CP-Desktop session at login, or start the panel yourself:
`exec cpdesktop-panel` on Sway, `exec-once = cpdesktop-panel` on Hyprland,
`cpdesktop-panel &` on X11. See [docs/INSTALL.md](docs/INSTALL.md).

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
  vetro-core/      config, theme tokens, XDG catalog, gestures, i18n, IPC,
                   assistant, store and setup catalogs
  vetro-ui/        canvas, icons, panel, start menu, calendar, settings,
                   assistant, store, setup, screensaver — pure drawing
  vetro-calendar/  store, recurrence, natural language, alarm heap
  vetro-shell/     Wayland and X11 backends, the shell loop, the binaries
```

---

## Licenza

MIT.
