# Changelog

## v0.2.0 — CP-Desktop

* **Tema macOS** selezionabile accanto a quello Windows 11: vibrancy traslucida,
  blu di sistema, raggi da 10 px. Lo stesso renderer, due palette.
* **Assistente gratuito in stile Siri**, nel pannello (pulsante ✦):
  * prima gli **intenti sul dispositivo** — apri app, ora e data, aggiungi evento
    o promemoria, volume, mute, blocco, salvaschermo, impostazioni, ricerca;
  * poi il modello, solo per le domande, **scelto dalla domanda** (coder,
    reasoning o veloce);
  * **gratis**: Ollama locale se risponde, altrimenti i modelli gratuiti di
    OpenRouter con la chiave che incolli in Impostazioni → Assistente;
  * **massimo 3 righe** per risposta, salvo «approfondisci»;
  * lettura ad alta voce opzionale (`spd-say`/`espeak-ng`);
  * `ureq` (rustls) è l'unica dipendenza nuova, usata solo dall'assistente.
* **App Store** (`cpdesktop-store`): catalogo da Flatpak, Snap e menù XDG,
  categorie, ricerca, anteprima con descrizione, **formato preferito**
  selezionabile, filtro «solo installate», un comando di installazione per app.
* **Installer** (`cpdesktop-setup`): le app che completano il desktop, una riga
  per esigenza con **raccomandazione e alternative**, tick per includerla, campo
  per **aggiungere un'altra app**; scelta salvata in
  `~/.local/state/cpdesktop/setup.json` e modificabile a ogni apertura.
* **Sfondi a rotazione**: cartella, intervallo in minuti, adattamento, casuale,
  e un pulsante che apre una **galleria di sfondi gratuiti**; il cambio passa da
  `swaybg` (o `feh` su X11).
* Impostazioni: 12 sezioni, sempre italiano e inglese.
* Screenshot nuovi: tema macOS, App Store; README e CHANGELOG aggiornati.

## v0.1.1 — CP-Desktop

* Il desktop si chiama **CP-Desktop**: binari `cpdesktop-*`, configurazione in
  `~/.config/cpdesktop/`, socket IPC in `$XDG_RUNTIME_DIR/cpdesktop/ipc.sock`.
* `install.sh`: binari, voci di menù, dipendenze e, con `--with-sway`, Sway con
  una configurazione minima. `docs/INSTALL.md` spiega i passi.
* Menù Start: due stili selezionabili — griglia Windows 11 oppure minimale
  (categorie a sinistra, app a destra, preferite in basso). Entrambi si aprono
  agganciati alla barra, senza spazio e con gli angoli inferiori squadrati.
* Impostazioni: dispositivi (CUPS, BlueZ), suono, schermo, stile icone, angoli
  attivi, desktop virtuali.
* Pannello: striscia dei desktop; il clic chiede il cambio a `swaymsg`,
  `hyprctl` o `wmctrl`.

## v0.1.0 — Vetro (prima release)

* Pannello con menù Start a categorie, tray, orologio e miniature al passaggio.
* Calendario con indice per giorno, ricorrenze, aggiunta in linguaggio naturale,
  promemoria e allarme in un heap con recupero dopo la sospensione.
* Salvaschermo e risparmio energetico (attenua, spegni, blocca, sospendi).
* Backend Wayland (`wlr-layer-shell`, `wl_shm`) e X11 (dock EWMH, struts).
* Stringhe in italiano e inglese, tema Windows 11, gesti a tre e quattro dita.

