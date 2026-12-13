# Changelog

## v0.1.1 — CP-Desktop

* Il desktop si chiama **CP-Desktop**: binari `cpdesktop-*`, configurazione in
  `~/.config/cpdesktop/`, socket IPC in `$XDG_RUNTIME_DIR/cpdesktop/ipc.sock`.
* `install.sh`: binari, voci di menù, dipendenze e, con `--with-sway`, Sway con
  una configurazione minima per CP-Desktop. `docs/INSTALL.md` spiega i passi.
* Menù Start: due stili selezionabili — griglia in stile Windows 11 oppure
  minimale (categorie a sinistra, app a destra, preferite in basso). Entrambi si
  aprono agganciati alla barra, senza spazio e con gli angoli inferiori squadrati.
* Impostazioni: dieci sezioni, italiano e inglese.
  * **Dispositivi** — stampanti da CUPS, dispositivi Bluetooth da BlueZ.
  * **Suono** — volume, silenzioso, suoni di sistema, mixer (`wpctl`/`pactl`).
  * **Schermo** — modo attuale, scala dell'interfaccia, barra su ogni monitor.
  * **Aspetto** — stile icone (Fluent, Contorno, Pieno), che cambia davvero il
    peso dei glifi in tutta la shell.
  * **Gesti** — angoli attivi configurabili e striscia dei desktop virtuali.
* Pannello: striscia dei desktop con un trattino per desktop; il clic chiede il
  cambio a `swaymsg`, `hyprctl` o `wmctrl`.
* README riscritto attorno al nuovo nome, con gli screenshot del desktop, delle
  impostazioni e del calendario.

## v0.1.0 — Vetro (prima release)

* Pannello con menù Start a categorie, tray, orologio e miniature al passaggio.
* Calendario con indice per giorno, ricorrenze, aggiunta in linguaggio naturale,
  promemoria e allarme in un heap con recupero dopo la sospensione.
* Salvaschermo e risparmio energetico (attenua, spegni, blocca, sospendi).
* Backend Wayland (`wlr-layer-shell`, `wl_shm`) e X11 (dock EWMH, struts).
* Stringhe in italiano e inglese, tema Windows 11, gesti a tre e quattro dita.
