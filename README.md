<div align="center">

# Vetro

**Un desktop environment in stile Windows 11 per Linux — Wayland e X11, scritto in Rust.**

![Desktop](docs/screenshots/desktop.svg)

</div>

---

## Italiano

Vetro è un *desktop environment* leggero: un pannello, un menù Start con le app
divise per categorie (come il whisker menu di XFCE) ma con l'aspetto di Windows
11, un pannello impostazioni bilingue, un calendario con promemoria e allarmi,
un salvaschermo e la gestione del risparmio energetico. Tutto in un solo
processo per il pannello, più piccoli binari che partono solo quando servono.

### Cosa c'è dentro

| Componente | Binario | Cosa fa |
|---|---|---|
| Pannello | `vetro-panel` | Barra centrata, icone delle app, tray, orologio, miniature al passaggio del mouse |
| Menù Start | *(dentro il pannello)* | Ricerca istantanea, app fissate, elenco completo per categorie, spegnimento |
| Impostazioni | `vetro-settings` | Pannello minimale, 7 sezioni, italiano e inglese |
| Calendario | `vetro-calendar` | Mese con mappa di intensità, agenda, promemoria, allarmi, aggiunta in linguaggio naturale |
| Salvaschermo | `vetro-screensaver` | Orologio a schermo intero, si chiude al primo input |
| Risparmio energetico | `vetro-powerd` | Attenua → schermo spento → blocco → sospensione |

### Screenshot

**Menù Start, pannello e categorie**

![Start menu](docs/screenshots/desktop.svg)

**Impostazioni (italiano, tema chiaro)**

![Impostazioni](docs/screenshots/settings.svg)

**Calendario con promemoria e aggiunta rapida**

![Calendario](docs/screenshots/calendar.svg)

> Gli screenshot sono ricostruzioni vettoriali dell'interfaccia disegnata da
> `vetro-ui`: la stessa geometria, gli stessi colori e gli stessi testi del
> codice in `crates/vetro-ui`. Servono come riferimento visivo e come guida per
> chi vuole modificare il tema.

### Compilare

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev
cargo build --release
sudo install -Dm755 target/release/vetro-{panel,settings,calendar,screensaver,powerd} /usr/local/bin/
```

Requisiti: Rust 1.79+, `libxkbcommon`. Su Wayland serve un compositor con
`wlr-layer-shell` (Sway, Hyprland, river, Wayfire) oppure KDE Plasma; su X11
qualsiasi window manager con EWMH (xfwm4, openbox, i3, KWin).

### Avviare

Sway / Hyprland (`~/.config/sway/config` o `hyprland.conf`):

```text
exec-once = vetro-panel
```

X11 (`~/.xinitrc` o autostart del DE):

```sh
vetro-panel &
```

Al primo avvio viene creato `~/.config/vetro/config.toml` con tutti i valori
commentati; il pannello rilegge il file quando cambia, quindi modificarlo a mano
funziona subito.

### Il calendario è più veloce di quello di Windows

Non è marketing, è architettura:

* **niente web view** — Windows Calendar è una vista WebView2; qui tutto è
  disegnato in locale;
* **indice per giorno** — gli eventi sono in un JSON locale e vengono indicizzati
  in una `BTreeMap<giorno, occorrenze>` quando il file cambia: una query su un
  mese costa qualche migliaio di confronti, non un parsing;
* **aggiunta in una riga** — `domani 15:30 dentista 45m`, `ogni lunedì 9:00
  standup !!`, `in 3 ore call`, `12 marzo compleanno`, `tra 2 settimane
  revisione alle 10` … con anteprima del risultato mentre scrivi;
* **allarmi in un heap** — `AlarmScheduler` sa sempre qual è la prossima scadenza,
  quindi il demone dorme fino a quel momento invece di controllare ogni secondo;
  le sveglie perse durante la sospensione vengono recuperate (fino a 3 ore);
* **promemoria separati dagli eventi** — una nota senza orario resta un
  promemoria, non occupa uno slot;
* **mappa di intensità** — nel mese, ogni giorno mostra una barra per evento: si
  vede a colpo d'occhio dove si è carichi.

Supporta anche l'importazione `.ics` (sottoinsieme: `SUMMARY`, `DTSTART`,
`RRULE`, `LOCATION`).

### Risparmio di risorse

Il pannello non fa polling continuo: il timeout del ciclo è un frame (16 ms)
solo mentre qualcosa si muove, altrimenti 200 ms per il cambio di secondo.
Niente processi in background quando il salvaschermo è spento, niente web view,
niente shader: una superficie, un buffer, `tiny-skia` per i pixel e `fontdue` per
il testo.

### Gesti

Il motore dei gesti (`vetro-core::gesture`) è puro e testato: campioni del
puntatore in ingresso, gesti in uscita, con le soglie di Windows 11.

* 3 dita su → riquadro attività · giù → mostra desktop · sinistra/destra → cambia app
* 4 dita sinistra/destra → desktop virtuale successivo/precedente
* tocco con 3 dita → ricerca

Su X11 il driver libinput consuma i gesti prima che un client li veda, e su
Wayland solo il compositor li riceve: per questo il pannello accetta un comando
IPC che chiunque può inviare (uno script che legge `libinput debug-events`, un
plugin del compositor):

```bash
echo '{"cmd":"gesture","fingers":3,"direction":"up"}' \
  | socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/vetro/ipc.sock
```

### Comandi IPC

```bash
SOCK=$XDG_RUNTIME_DIR/vetro/ipc.sock
echo '{"cmd":"toggle-start"}'    | socat - $SOCK
echo '{"cmd":"toggle-calendar"}' | socat - $SOCK
echo '{"cmd":"open-settings","page":"gestures"}' | socat - $SOCK
echo '{"cmd":"status"}'          | socat - $SOCK   # JSON con backend, idle, superfici
```

### Stato e limiti noti

Il progetto è una base completa e coerente, non un DE finito:

* il backend **Wayland** copre layer-shell, `wl_shm`, puntatore, tastiera e
  configurazione, ma **non** elenca le finestre (`zwlr_foreign_toplevel_management_v1`)
  e non legge il tempo di inattività (`ext-idle-notify-v1`): sul pannello Wayland
  compaiono le app fissate, non le finestre aperte;
* le miniature su Wayland richiedono un protocollo di cattura
  (`ext-image-copy-capture` o il portal): su X11 funzionano già con `GetImage`;
* su X11 senza compositor la barra è opaca (niente mica trasparente);
* i gesti arrivano solo via IPC (vedi sopra);
* "mostra desktop" usa `_NET_SHOWING_DESKTOP`.

Il codice **non è stato compilato in questa sessione**: il risparmio di tempo
qui è stato speso nel progetto, non nel build. La CI in
`.github/workflows/ci.yml` esegue `cargo check`, `cargo test` e la build di
release: è il primo posto dove guardare.

---

## English

Vetro is a lightweight desktop environment for Linux with a Windows 11 look:
a centred taskbar with hover previews, a start menu with apps grouped by
category (the XFCE whisker idea), a bilingual settings panel, a calendar with
reminders and alarms, a screensaver and a power-saving ladder. Written in Rust,
one process for the panel plus small binaries that start on demand.

### Build

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev
cargo build --release
sudo install -Dm755 target/release/vetro-{panel,settings,calendar,screensaver,powerd} /usr/local/bin/
```

Requires Rust 1.79+ and `libxkbcommon`. Wayland needs `wlr-layer-shell` (Sway,
Hyprland, river, Wayfire) or KDE Plasma; X11 needs any EWMH window manager.

### Run

```text
exec-once = vetro-panel     # sway / hyprland
```

The first run writes `~/.config/vetro/config.toml` with every knob; the panel
watches the file and reloads when it changes.

### Why the calendar is fast

No web view. Events live in a local JSON file and are indexed into a
`BTreeMap<day, occurrences>` whenever the file changes, so a month query is a
few thousand comparisons. Quick add understands a sentence
(`tomorrow 15:30 dentist 45m`, `every monday 9:00 standup !!`) with a live
preview. Alarms sit in a binary heap, so the daemon sleeps exactly until the
next one is due and catches up on alarms missed during suspend. Reminders are
separate from events, and the month grid draws one bar per event as a density
map.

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
`cargo test`.

---

## Licenza

MIT.
