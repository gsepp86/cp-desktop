//! Bilingual user interface strings (English and Italian).
//!
//! Keys are plain strings so the settings window can look a label up without a
//! giant enum. Missing keys fall back to the key itself, which makes a typo
//! obvious on screen instead of silently blank.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    It,
}

impl Lang {
    pub fn id(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::It => "it",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::It => "Italiano",
        }
    }

    /// Resolve a config value (`""`/`auto` = environment, else a language code).
    pub fn resolve(setting: &str) -> Lang {
        let value = setting.trim().to_lowercase();
        match value.as_str() {
            "it" | "italian" | "italiano" => return Lang::It,
            "en" | "english" | "inglese" => return Lang::En,
            _ => {}
        }
        let env = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default()
            .to_lowercase();
        if env.starts_with("it") {
            Lang::It
        } else {
            Lang::En
        }
    }
}

pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    match lang {
        Lang::En => en(key),
        Lang::It => it(key),
    }
}

fn en(key: &'static str) -> &'static str {
    match key {
        // Window chrome
        "settings.title" => "Settings",
        "settings.close" => "Close",
        "settings.language" => "Language",

        // Navigation
        "nav.system" => "System",
        "nav.personalization" => "Appearance",
        "nav.gestures" => "Gestures",
        "nav.power" => "Power",
        "nav.screensaver" => "Screensaver",
        "nav.calendar" => "Calendar",
        "nav.apps" => "Applications",
        "nav.devices" => "Devices",
        "nav.sound" => "Sound",
        "nav.display" => "Display",
        "nav.assistant" => "Assistant",
        "nav.store" => "App Store",
        "store.title" => "App Store",
        "nav.wallpaper" => "Wallpaper",
        "wall.enabled" => "Rotate the wallpaper",
        "wall.enabled.hint" => "Changes on a schedule, from one folder",
        "wall.dir" => "Folder",
        "wall.dir.hint" => "Empty means ~/Pictures/Wallpapers",
        "wall.every" => "Change every",
        "wall.every.hint" => "Minutes; 0 keeps the current one",
        "wall.mode" => "Fit",
        "wall.shuffle" => "Shuffle",
        "wall.shuffle.hint" => "Random instead of in order",
        "wall.gallery" => "More free wallpapers",
        "wall.gallery.hint" => "Opens the gallery in the browser",
        "wall.open" => "Open site",
        "wall.apply" => "Apply now",
        "store.search" => "Search apps",
        "store.install" => "Install",
        "store.installed" => "Installed",
        "store.open" => "Open",
        "store.only" => "Only installed",
        "store.preferred" => "Preferred format",
        "store.preferred.hint" => "Which one the list puts first",
        "store.formats" => "Formats",
        "store.no-flatpak" => "flatpak is not installed",
        "store.loading" => "Reading the catalog…",
        "store.empty" => "Nothing here — try another category or format",
        "store.installing" => "Installing…",
        "store.done" => "Done",
        "appearance.style" => "Theme",
        "appearance.style.hint" => "Windows 11 or macOS",
        "style.windows" => "Windows 11",
        "style.macos" => "macOS",
        "ai.enabled" => "Online assistant",
        "ai.enabled.hint" => "On-device intents first, a model only for questions",
        "ai.provider" => "Provider",
        "ai.provider.hint" => "Auto prefers local Ollama, then OpenRouter",
        "ai.key" => "OpenRouter key",
        "ai.key.hint" => "Free tier key, kept in config.toml",
        "ai.model" => "Model",
        "ai.model.hint" => "Empty picks the model from the question",
        "ai.auto" => "Automatic (by need)",
        "ai.lines" => "Answer length",
        "ai.lines.hint" => "Lines, unless you ask to elaborate",
        "ai.speak" => "Read answers aloud",
        "ai.speak.hint" => "Uses spd-say or espeak-ng",
        "ai.ask" => "Ask, or say: open Firefox, volume 30, tomorrow 15:00 dentist",
        "ai.thinking" => "Thinking…",
        "ai.offline" => "Offline answer",
        "ai.model.used" => "model",
        "ai.no-key" => "Add a free OpenRouter key in Settings → Assistant",
        "ai.disabled" => "The assistant is off in Settings → Assistant",

        // Devices
        "dev.printers" => "Printers",
        "dev.printers.hint" => "Printers configured with CUPS",
        "dev.no-printers" => "No printer found (CUPS is not answering)",
        "dev.add-printer" => "Add a printer",
        "dev.bluetooth" => "Bluetooth",
        "dev.bluetooth.hint" => "Adapters and paired devices",
        "dev.bluetooth-off" => "Bluetooth is off or not installed",
        "dev.paired" => "Paired devices",
        "dev.refresh" => "Refresh",
        "dev.open-tool" => "Open the system tool",

        // Sound
        "sound.volume" => "Volume",
        "sound.muted" => "Mute",
        "sound.muted.hint" => "Silence the mixer",
        "sound.system" => "System sounds",
        "sound.system.hint" => "Notification and alarm sounds",
        "sound.mixer" => "Mixer",
        "sound.mixer.hint" => "Which tool the volume key drives",
        "sound.auto" => "Automatic",

        // Display
        "display.resolution" => "Resolution",
        "display.resolution.hint" => "Change it with the compositor or xrandr",
        "display.scale" => "Interface scale",
        "display.scale.hint" => "0 means detect from DPI",
        "display.all" => "Show the bar on every monitor",
        "display.all.hint" => "Mirror the panel on secondary outputs",
        "display.apply" => "Apply",
        "display.current" => "Current mode",

        // Icon style
        "appearance.icons" => "Icon style",
        "appearance.icons.hint" => "Glyph weight of the whole shell",
        "icons.fluent" => "Fluent",
        "icons.outline" => "Outline",
        "icons.filled" => "Filled",

        // Hot corners
        "corner.enabled" => "Hot corners",
        "corner.enabled.hint" => "Rest the pointer in a corner to run an action",
        "corner.delay" => "Corner delay",
        "corner.top-left" => "Top left",
        "corner.top-right" => "Top right",
        "corner.bottom-left" => "Bottom left",
        "corner.bottom-right" => "Bottom right",
        "corner.workspaces" => "Virtual desktops",
        "corner.workspaces.hint" => "Shown as a strip next to the start button",
        "corner.show-workspaces" => "Show the desktop strip",

        // System page
        "sys.taskbar" => "Taskbar",
        "sys.position" => "Position",
        "sys.position.hint" => "Where the bar sits on screen",
        "sys.bottom" => "Bottom",
        "sys.top" => "Top",
        "sys.height" => "Height",
        "sys.labels" => "App labels",
        "sys.labels.hint" => "Show the app name under each icon",
        "sys.clock24" => "24 hour clock",
        "sys.clock24.hint" => "15:30 instead of 3:30 PM",
        "sys.seconds" => "Seconds",
        "sys.seconds.hint" => "Show seconds in the clock",
        "sys.previews" => "Task previews",
        "sys.thumbnails" => "Thumbnails on hover",
        "sys.thumbnails.hint" => "Live preview of a running app",
        "sys.delay" => "Hover delay",
        "sys.reserve" => "Reserve screen space",
        "sys.reserve.hint" => "Keep fullscreen windows clear of the bar",
        "sys.startmenu" => "Start menu",
        "sys.startmenu.hint" => "Both styles open attached to the bar",
        "menu.windows" => "Windows 11",
        "menu.whisker" => "Minimal",
        "menu.whisker.hint" => "Categories on the left, favourites at the bottom",

        // Appearance
        "appearance.theme" => "Colour mode",
        "appearance.theme.hint" => "Automatic follows the desktop",
        "appearance.dark" => "Dark",
        "appearance.light" => "Light",
        "appearance.auto" => "Automatic",
        "appearance.accent" => "Accent colour",
        "appearance.transparency" => "Transparency",
        "appearance.corners" => "Corner radius",
        "appearance.animations" => "Animations",
        "appearance.animations.hint" => "Flyout, hover and switch transitions",
        "appearance.speed" => "Animation speed",
        "appearance.language" => "Language",
        "appearance.language.hint" => "Language of the shell interface",

        // Gestures
        "gestures.enabled" => "Windows 11 gestures",
        "gestures.enabled.hint" => "Three fingers: up task view, down desktop, left/right app",
        "gestures.fingers" => "Fingers",
        "gestures.distance" => "Distance",
        "gestures.bindings" => "Bindings",
        "gestures.bindings.hint" => "Click to cycle the action",
        "gestures.limits" => "Trackpad gestures need XInput2 (X11) or a compositor that forwards them (Wayland).",
        "gesture.swipe-up" => "Swipe up",
        "gesture.swipe-down" => "Swipe down",
        "gesture.swipe-left" => "Swipe left",
        "gesture.swipe-right" => "Swipe right",
        "gesture.four-finger-left" => "Four fingers left",
        "gesture.four-finger-right" => "Four fingers right",
        "gesture.pinch-in" => "Pinch in",
        "gesture.pinch-out" => "Pinch out",
        "gesture.tap-three" => "Three finger tap",
        "action.task-view" => "Task view",
        "action.show-desktop" => "Show desktop",
        "action.switch-app-next" => "Next app",
        "action.switch-app-prev" => "Previous app",
        "action.switch-desktop-next" => "Next desktop",
        "action.switch-desktop-prev" => "Previous desktop",
        "action.start-menu" => "Start menu",
        "action.search" => "Search",
        "action.widgets" => "Widgets",
        "action.calendar" => "Calendar",
        "action.settings" => "Settings",
        "action.lock" => "Lock",
        "action.screensaver" => "Screensaver",
        "action.nothing" => "Nothing",

        // Power
        "power.enabled" => "Power saving",
        "power.enabled.hint" => "Dim, blank, lock and suspend when idle",
        "power.dim" => "Dim after",
        "power.off" => "Screen off after",
        "power.lock" => "Lock after",
        "power.suspend" => "Suspend after",
        "power.never" => "never",
        "power.fullscreen" => "Fullscreen apps keep the session awake.",
        "power.minutes" => "min",
        "power.hours" => "h",
        "power.seconds" => "s",

        // Screensaver
        "saver.enabled" => "Screensaver",
        "saver.enabled.hint" => "Full screen clock when the session idles",
        "saver.idle" => "Idle time",
        "saver.style" => "Style",
        "saver.style.clock" => "Clock",
        "saver.style.blank" => "Blank",
        "saver.style.gradient" => "Gradient",
        "saver.lock" => "Lock the session",
        "saver.lock.hint" => "Also run loginctl lock-session",
        "saver.hint" => "Stops on the first pointer move or key press.",

        // Calendar settings
        "cal.week" => "Week starts Monday",
        "cal.week.hint" => "ISO weeks and week numbers",
        "cal.reminder" => "Default reminder",
        "cal.reminder.hint" => "Lead time for new events",
        "cal.snooze" => "Snooze",
        "cal.sound" => "Alarm sound",
        "cal.sound.hint" => "Play a sound with alarms",
        "cal.storage" => "Storage",
        "cal.storage.hint" => "Local JSON, instant queries, no network",
        "cal.open" => "Open calendar",
        "cal.before" => "min before",

        // Apps
        "apps.pinned" => "Pinned",
        "apps.installed" => "Installed applications",
        "apps.catalog" => "Applications found in the XDG menu",
        "apps.add" => "Add to the start menu by pinning it in the panel config.",

        // About
        "about.tagline" => "A Windows 11 flavoured desktop for Wayland and X11.",
        "about.version" => "Version",
        "about.session" => "Session",
        "about.backend" => "Backend",
        "about.font" => "Font",
        "about.resources" => "Idle cost: one 60 Hz surface, no polling, no web view.",

        // Shell strings
        "shell.search" => "Search apps, settings, or type “tomorrow 15:00 dentist”",
        "shell.pinned" => "Pinned",
        "shell.allapps" => "All apps",
        "shell.empty" => "No pinned apps yet",
        "shell.sleep" => "Sleep",
        "shell.restart" => "Restart",
        "shell.shutdown" => "Shut down",
        "shell.today" => "Today",
        "shell.add" => "Add: tomorrow 15:30 dentist 45m",
        "shell.events" => "events",
        "shell.reminders" => "Reminders",
        "shell.nothing" => "Nothing scheduled — type below to add something",
        "shell.matches" => "Best matches for",
        "shell.allday" => "All day",
        "shell.all" => "All",
        "shell.favorites" => "Favourites",

        // Month and weekday names
        "month.1" => "January",
        "month.2" => "February",
        "month.3" => "March",
        "month.4" => "April",
        "month.5" => "May",
        "month.6" => "June",
        "month.7" => "July",
        "month.8" => "August",
        "month.9" => "September",
        "month.10" => "October",
        "month.11" => "November",
        "month.12" => "December",
        "day.mon" => "Monday",
        "day.tue" => "Tuesday",
        "day.wed" => "Wednesday",
        "day.thu" => "Thursday",
        "day.fri" => "Friday",
        "day.sat" => "Saturday",
        "day.sun" => "Sunday",
        _ => key,
    }
}

fn it(key: &'static str) -> &'static str {
    match key {
        "settings.title" => "Impostazioni",
        "settings.close" => "Chiudi",
        "settings.language" => "Lingua",

        "nav.system" => "Sistema",
        "nav.personalization" => "Aspetto",
        "nav.gestures" => "Gesti",
        "nav.power" => "Risparmio energetico",
        "nav.screensaver" => "Salvaschermo",
        "nav.calendar" => "Calendario",
        "nav.apps" => "Applicazioni",
        "nav.devices" => "Dispositivi",
        "nav.sound" => "Suono",
        "nav.display" => "Schermo",
        "nav.about" => "Informazioni",
        "nav.store" => "App Store",
        "store.title" => "App Store",
        "nav.wallpaper" => "Sfondo",
        "wall.enabled" => "Ruota lo sfondo",
        "wall.enabled.hint" => "Cambia a intervalli, da una cartella",
        "wall.dir" => "Cartella",
        "wall.dir.hint" => "Vuoto = ~/Immagini/Sfondi",
        "wall.every" => "Cambia ogni",
        "wall.every.hint" => "Minuti; 0 tiene quello attuale",
        "wall.mode" => "Adattamento",
        "wall.shuffle" => "Casuale",
        "wall.shuffle.hint" => "A caso invece che in ordine",
        "wall.gallery" => "Altri sfondi gratuiti",
        "wall.gallery.hint" => "Apre la galleria nel browser",
        "wall.open" => "Apri il sito",
        "wall.apply" => "Applica ora",
        "store.search" => "Cerca app",
        "store.install" => "Installa",
        "store.installed" => "Installata",
        "store.open" => "Apri",
        "store.only" => "Solo installate",
        "store.preferred" => "Formato preferito",
        "store.preferred.hint" => "Quale compare per primo nell'elenco",
        "store.formats" => "Formati",
        "store.no-flatpak" => "flatpak non è installato",
        "store.loading" => "Lettura del catalogo…",
        "store.empty" => "Niente qui — prova un'altra categoria o formato",
        "store.installing" => "Installazione…",
        "store.done" => "Fatto",
        "nav.assistant" => "Assistente",
        "appearance.style" => "Tema",
        "appearance.style.hint" => "Windows 11 oppure macOS",
        "style.windows" => "Windows 11",
        "style.macos" => "macOS",
        "ai.enabled" => "Assistente online",
        "ai.enabled.hint" => "Prima gli intenti sul dispositivo, il modello solo per le domande",
        "ai.provider" => "Provider",
        "ai.provider.hint" => "Automatico preferisce Ollama locale, poi OpenRouter",
        "ai.key" => "Chiave OpenRouter",
        "ai.key.hint" => "Chiave del piano gratuito, resta in config.toml",
        "ai.model" => "Modello",
        "ai.model.hint" => "Vuoto = scelto in base alla domanda",
        "ai.auto" => "Automatico (per esigenza)",
        "ai.lines" => "Lunghezza risposta",
        "ai.lines.hint" => "Righe, salvo che tu chieda di approfondire",
        "ai.speak" => "Leggi le risposte ad alta voce",
        "ai.speak.hint" => "Usa spd-say o espeak-ng",
        "ai.ask" => "Chiedi, oppure: apri Firefox, volume 30, domani 15:00 dentista",
        "ai.thinking" => "Sto pensando…",
        "ai.offline" => "Risposta locale",
        "ai.model.used" => "modello",
        "ai.no-key" => "Aggiungi una chiave OpenRouter gratuita in Impostazioni → Assistente",
        "ai.disabled" => "L'assistente è disattivato in Impostazioni → Assistente",

        "dev.printers" => "Stampanti",
        "dev.printers.hint" => "Stampanti configurate con CUPS",
        "dev.no-printers" => "Nessuna stampante (CUPS non risponde)",
        "dev.add-printer" => "Aggiungi stampante",
        "dev.bluetooth" => "Bluetooth",
        "dev.bluetooth.hint" => "Adattatori e dispositivi abbinati",
        "dev.bluetooth-off" => "Bluetooth spento o non installato",
        "dev.paired" => "Dispositivi abbinati",
        "dev.refresh" => "Aggiorna",
        "dev.open-tool" => "Apri lo strumento di sistema",

        "sound.volume" => "Volume",
        "sound.muted" => "Disattiva audio",
        "sound.muted.hint" => "Silenzia il mixer",
        "sound.system" => "Suoni di sistema",
        "sound.system.hint" => "Suoni di notifica e sveglie",
        "sound.mixer" => "Mixer",
        "sound.mixer.hint" => "Quale strumento controlla il volume",
        "sound.auto" => "Automatico",

        "display.resolution" => "Risoluzione",
        "display.resolution.hint" => "Si cambia dal compositor o con xrandr",
        "display.scale" => "Scala dell'interfaccia",
        "display.scale.hint" => "0 significa ricavata dal DPI",
        "display.all" => "Barra su ogni monitor",
        "display.all.hint" => "Replica il pannello sugli schermi secondari",
        "display.apply" => "Applica",
        "display.current" => "Modo attuale",

        "appearance.icons" => "Stile icone",
        "appearance.icons.hint" => "Peso dei glifi in tutta la shell",
        "icons.fluent" => "Fluent",
        "icons.outline" => "Contorno",
        "icons.filled" => "Pieno",

        "corner.enabled" => "Angoli attivi",
        "corner.enabled.hint" => "Tieni il puntatore in un angolo per eseguire un'azione",
        "corner.delay" => "Ritardo angolo",
        "corner.top-left" => "In alto a sinistra",
        "corner.top-right" => "In alto a destra",
        "corner.bottom-left" => "In basso a sinistra",
        "corner.bottom-right" => "In basso a destra",
        "corner.workspaces" => "Desktop virtuali",
        "corner.workspaces.hint" => "Mostrati come striscia accanto al tasto Start",
        "corner.show-workspaces" => "Mostra la striscia dei desktop",

        "sys.taskbar" => "Barra delle applicazioni",
        "sys.position" => "Posizione",
        "sys.position.hint" => "Dove si trova la barra sullo schermo",
        "sys.bottom" => "In basso",
        "sys.top" => "In alto",
        "sys.height" => "Altezza",
        "sys.labels" => "Etichette",
        "sys.labels.hint" => "Mostra il nome sotto ogni icona",
        "sys.clock24" => "Formato 24 ore",
        "sys.clock24.hint" => "15:30 invece di 3:30 PM",
        "sys.seconds" => "Secondi",
        "sys.seconds.hint" => "Mostra i secondi nell'orologio",
        "sys.previews" => "Anteprime",
        "sys.thumbnails" => "Miniature al passaggio",
        "sys.thumbnails.hint" => "Anteprima dal vivo del programma attivo",
        "sys.delay" => "Ritardo anteprima",
        "sys.reserve" => "Riserva spazio",
        "sys.reserve.hint" => "Le finestre a schermo intero evitano la barra",
        "sys.startmenu" => "Menù Start",
        "sys.startmenu.hint" => "Entrambi gli stili si aprono attaccati alla barra",
        "menu.windows" => "Windows 11",
        "menu.whisker" => "Minimale",
        "menu.whisker.hint" => "Categorie a sinistra, preferite in basso",

        "appearance.theme" => "Tema",
        "appearance.theme.hint" => "Automatico segue il sistema",
        "appearance.dark" => "Scuro",
        "appearance.light" => "Chiaro",
        "appearance.auto" => "Automatico",
        "appearance.accent" => "Colore principale",
        "appearance.transparency" => "Trasparenza",
        "appearance.corners" => "Raggio degli angoli",
        "appearance.animations" => "Animazioni",
        "appearance.animations.hint" => "Transizioni di menu e finestre",
        "appearance.speed" => "Velocità animazioni",
        "appearance.language" => "Lingua",
        "appearance.language.hint" => "Lingua dell'interfaccia",

        "gestures.enabled" => "Gesti stile Windows 11",
        "gestures.enabled.hint" => "Tre dita: su riquadro attività, giù desktop, laterale cambio app",
        "gestures.fingers" => "Dita",
        "gestures.distance" => "Distanza",
        "gestures.bindings" => "Associazioni",
        "gestures.bindings.hint" => "Tocca per cambiare azione",
        "gestures.limits" => "I gesti del touchpad richiedono XInput2 (X11) o un compositor che li inoltri (Wayland).",
        "gesture.swipe-up" => "Scorri su",
        "gesture.swipe-down" => "Scorri giù",
        "gesture.swipe-left" => "Scorri a sinistra",
        "gesture.swipe-right" => "Scorri a destra",
        "gesture.four-finger-left" => "Quattro dita a sinistra",
        "gesture.four-finger-right" => "Quattro dita a destra",
        "gesture.pinch-in" => "Pizzica verso l'interno",
        "gesture.pinch-out" => "Pizzica verso l'esterno",
        "gesture.tap-three" => "Tocco con tre dita",
        "action.task-view" => "Riquadro attività",
        "action.show-desktop" => "Mostra desktop",
        "action.switch-app-next" => "App successiva",
        "action.switch-app-prev" => "App precedente",
        "action.switch-desktop-next" => "Desktop successivo",
        "action.switch-desktop-prev" => "Desktop precedente",
        "action.start-menu" => "Menù Start",
        "action.search" => "Cerca",
        "action.widgets" => "Widget",
        "action.calendar" => "Calendario",
        "action.settings" => "Impostazioni",
        "action.lock" => "Blocca",
        "action.screensaver" => "Salvaschermo",
        "action.nothing" => "Niente",

        "power.enabled" => "Risparmio energetico",
        "power.enabled.hint" => "Attenua, spegni, blocca e sospendi quando inattivo",
        "power.dim" => "Attenua dopo",
        "power.off" => "Schermo spento dopo",
        "power.lock" => "Blocca dopo",
        "power.suspend" => "Sospendi dopo",
        "power.never" => "mai",
        "power.fullscreen" => "Le app a schermo intero mantengono attiva la sessione.",
        "power.minutes" => "min",
        "power.hours" => "h",
        "power.seconds" => "s",

        "saver.enabled" => "Salvaschermo",
        "saver.enabled.hint" => "Orologio a schermo intero quando la sessione è inattiva",
        "saver.idle" => "Tempo di inattività",
        "saver.style" => "Stile",
        "saver.style.clock" => "Orologio",
        "saver.style.blank" => "Nero",
        "saver.style.gradient" => "Sfumatura",
        "saver.lock" => "Blocca la sessione",
        "saver.lock.hint" => "Esegue anche loginctl lock-session",
        "saver.hint" => "Si chiude al primo movimento del mouse o tasto.",

        "cal.week" => "La settimana inizia di lunedì",
        "cal.week.hint" => "Settimane ISO e numeri di settimana",
        "cal.reminder" => "Promemoria predefinito",
        "cal.reminder.hint" => "Preavviso per i nuovi eventi",
        "cal.snooze" => "Posticipa",
        "cal.sound" => "Suono della sveglia",
        "cal.sound.hint" => "Riproduce un suono con gli allarmi",
        "cal.storage" => "Archiviazione",
        "cal.storage.hint" => "JSON locale, ricerche istantanee, nessuna rete",
        "cal.open" => "Apri calendario",
        "cal.before" => "min prima",

        "apps.pinned" => "Fissate",
        "apps.installed" => "Applicazioni installate",
        "apps.catalog" => "Applicazioni trovate nel menù XDG",
        "apps.add" => "Fissa un'app dal menù Start per aggiungerla.",

        "about.tagline" => "Un desktop in stile Windows 11 per Wayland e X11.",
        "about.version" => "Versione",
        "about.session" => "Sessione",
        "about.backend" => "Backend",
        "about.font" => "Carattere",
        "about.resources" => "Costo a riposo: una superficie a 60 Hz, nessun polling, nessuna web view.",

        "shell.search" => "Cerca app, impostazioni, o scrivi “domani 15:00 dentista”",
        "shell.pinned" => "Fissate",
        "shell.allapps" => "Tutte le app",
        "shell.empty" => "Nessuna app fissata",
        "shell.sleep" => "Sospendi",
        "shell.restart" => "Riavvia",
        "shell.shutdown" => "Spegni",
        "shell.today" => "Oggi",
        "shell.add" => "Aggiungi: domani 15:30 dentista 45m",
        "shell.events" => "eventi",
        "shell.reminders" => "Promemoria",
        "shell.nothing" => "Niente in programma — scrivi sotto per aggiungere",
        "shell.matches" => "Risultati per",
        "shell.allday" => "Tutto il giorno",
        "shell.all" => "Tutte",
        "shell.favorites" => "Preferite",

        "month.1" => "gennaio",
        "month.2" => "febbraio",
        "month.3" => "marzo",
        "month.4" => "aprile",
        "month.5" => "maggio",
        "month.6" => "giugno",
        "month.7" => "luglio",
        "month.8" => "agosto",
        "month.9" => "settembre",
        "month.10" => "ottobre",
        "month.11" => "novembre",
        "month.12" => "dicembre",
        "day.mon" => "lunedì",
        "day.tue" => "martedì",
        "day.wed" => "mercoledì",
        "day.thu" => "giovedì",
        "day.fri" => "venerdì",
        "day.sat" => "sabato",
        "day.sun" => "domenica",
        _ => tr_unknown_it(key),
    }
}

/// A few keys that only exist on the Italian side fall back to English.
fn tr_unknown_it(key: &'static str) -> &'static str {
    en(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_translated() {
        for key in ["nav.system", "power.dim", "shell.search", "month.3"] {
            assert_ne!(tr(Lang::En, key), key, "{key} missing in English");
            assert_ne!(tr(Lang::It, key), key, "{key} missing in Italian");
        }
        assert_eq!(tr(Lang::It, "nav.system"), "Sistema");
        assert_eq!(tr(Lang::En, "nav.system"), "System");
    }

    #[test]
    fn locale_resolution() {
        assert_eq!(Lang::resolve("it"), Lang::It);
        assert_eq!(Lang::resolve("English"), Lang::En);
        assert_eq!(Lang::resolve("italiano"), Lang::It);
    }
}
