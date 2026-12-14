# Changelog

## v0.3.0 — CP-Desktop

* **Stabilità**: niente più crash cliccando un'app nel menu Start; tastiera dei
  flyout funzionante su Wayland e X11; colori corretti su Wayland; finestre
  Impostazioni/Calendario/Store/Setup con mouse e tastiera su X11; app fissate
  sulla barra apribili; anteprime dalla finestra in hover con ✕ funzionante.
* **Dati al sicuro**: una configurazione o un calendario corrotti non vengono
  più sovrascritti dai valori predefiniti (l'originale è conservato in un file
  `*.broken-*`); salvataggi atomici con permessi privati; socket IPC privato
  per utente con controllo dell'identità e limiti anti-blocco.
* **Efficienza**: il pannello non ridisegna più di continuo a riposo (niente
  20/60 fps a vuoto), icone dello Store in cache, assistente su thread separato
  senza congelare la barra, processi figli ripuliti (niente zombie).
* **Funzioni nuove**: chiave API dell'assistente e cartella sfondi modificabili
  dalle Impostazioni; icone tray come accesso rapido alle impostazioni audio;
  TaskView dalle anteprime; esportazione calendario in formato ICS;
  disinstallazione completa con `install.sh --uninstall` e checksum SHA-256
  nella release.
* **Calendario e assistente**: import ICS con fusi orari, durate ed eccezioni;
  aggiunta rapida più precisa («per 2 ore», «tra 30 minuti»); «sblocca» non
  blocca più lo schermo; provider assistente esplicito, mai invii a sorpresa.
* Salvaschermo che non si chiude subito e può ripartire; risparmio energetico
  che si ripristina cambiando le impostazioni.

## v0.2.1 — CP-Desktop

* **Tema macOS**: il menù Start non tocca più la barra — si apre con un piccolo
  spazio, con gli angoli arrotondati su tutti i lati e un'ombra.
* **Terzo stile di Start: Launchpad** — icone a pagine in stile macOS, ricerca in
  alto, puntini di pagina e un **cestino dentro la finestra**: in *Modifica* ogni
  icona ha una ✕, il cestino mostra le app in attesa e *Svuota il cestino* le
  rimuove. Flatpak e Snap vengono disinstallati; le app di sistema vengono
  nascoste dal menù con un override in `~/.local/share/applications`.
* **Impostazioni → Applicazioni**: elenco delle app installate con **Disinstalla**
  su ogni riga e il risultato dell'ultima rimozione.
* **Dispositivi**: lista stampanti con stato (inattiva, in stampa, disabilitata) e
  predefinita, pulsante *Aggiungi stampante* (pagina CUPS) e *Aggiorna*.
* Anteprima del desktop rifatta: tema macOS, Launchpad staccato dalla barra e
  cestino visibile.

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

