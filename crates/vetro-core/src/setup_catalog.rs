//! The first-run installer: the apps that make CP-Desktop complete.
//!
//! Each slot is one job the desktop needs (a browser, a terminal, a file
//! manager…), with a recommended app and **alternatives**. The list below is
//! curated here on purpose: it is what the installer offers, and every choice
//! can be changed or extended when the window opens.
//!
//! The selection is saved in the state directory, so the installer can be
//! reopened and edited later; installing is one command per app, run in order.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::store_catalog::Format;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    /// Flatpak id, snap name or distribution package.
    pub id: String,
    pub name: String,
    pub format: Format,
    /// Why this one, in a few words.
    pub note: String,
}

impl Candidate {
    pub fn new(id: &str, name: &str, format: Format, note: &str) -> Candidate {
        Candidate {
            id: id.to_string(),
            name: name.to_string(),
            format,
            note: note.to_string(),
        }
    }

    /// The command that installs it. Invalid ids (leading `-`, shell
    /// metacharacters) yield a harmless `false` instead of flag injection
    /// into a privileged package manager.
    pub fn install_command(&self) -> (&'static str, Vec<String>) {
        if !crate::store_catalog::valid_package_id(&self.id) {
            return ("false", Vec::new());
        }
        match self.format {
            Format::Flatpak => (
                "flatpak",
                vec![
                    "install".into(),
                    "--noninteractive".into(),
                    "-y".into(),
                    "flathub".into(),
                    "--".into(),
                    self.id.clone(),
                ],
            ),
            Format::Snap => ("snap", vec!["install".into(), "--".into(), self.id.clone()]),
            Format::Native | Format::AppImage => (
                "pkexec",
                vec![
                    "apt-get".into(),
                    "install".into(),
                    "-y".into(),
                    "--".into(),
                    self.id.clone(),
                ],
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Slot {
    pub id: &'static str,
    pub title: &'static str,
    pub title_it: &'static str,
    pub why: &'static str,
    pub why_it: &'static str,
    pub candidates: Vec<Candidate>,
}

impl Slot {
    pub fn title_for(&self, italian: bool) -> &'static str {
        if italian {
            self.title_it
        } else {
            self.title
        }
    }

    pub fn why_for(&self, italian: bool) -> &'static str {
        if italian {
            self.why_it
        } else {
            self.why
        }
    }
}

/// What the desktop needs, with a recommendation and two alternatives each.
pub fn recommended() -> Vec<Slot> {
    vec![
        Slot {
            id: "browser",
            title: "Web browser",
            title_it: "Browser",
            why: "Nothing opens a link without one.",
            why_it: "Senza, nessun link si apre.",
            candidates: vec![
                Candidate::new(
                    "org.mozilla.firefox",
                    "Firefox",
                    Format::Flatpak,
                    "Complete, private, works everywhere",
                ),
                Candidate::new(
                    "org.chromium.Chromium",
                    "Chromium",
                    Format::Flatpak,
                    "The engine behind most of the web",
                ),
                Candidate::new(
                    "epiphany-browser",
                    "Web",
                    Format::Native,
                    "Tiny GNOME browser, no extra runtime",
                ),
            ],
        },
        Slot {
            id: "terminal",
            title: "Terminal",
            title_it: "Terminale",
            why: "The start menu launches commands from it.",
            why_it: "Il menù Start avvia i comandi da qui.",
            candidates: vec![
                Candidate::new(
                    "foot",
                    "foot",
                    Format::Native,
                    "Wayland native, a few hundred KB, instant",
                ),
                Candidate::new(
                    "alacritty",
                    "Alacritty",
                    Format::Native,
                    "GPU accelerated, config in TOML",
                ),
                Candidate::new(
                    "kitty",
                    "kitty",
                    Format::Native,
                    "Tabs and images in the terminal",
                ),
            ],
        },
        Slot {
            id: "files",
            title: "Files",
            title_it: "File",
            why: "The desktop icons and folders need a browser of files.",
            why_it: "Le cartelle hanno bisogno di un gestore di file.",
            candidates: vec![
                Candidate::new(
                    "nautilus",
                    "Files",
                    Format::Native,
                    "GTK file manager, search and thumbnails",
                ),
                Candidate::new(
                    "thunar",
                    "Thunar",
                    Format::Native,
                    "The light XFCE one, starts instantly",
                ),
                Candidate::new(
                    "dolphin",
                    "Dolphin",
                    Format::Native,
                    "KDE one, many panes and services",
                ),
            ],
        },
        Slot {
            id: "editor",
            title: "Text editor",
            title_it: "Editor di testo",
            why: "Notes, configs and the settings file itself.",
            why_it: "Note, configurazioni e il file delle impostazioni.",
            candidates: vec![
                Candidate::new(
                    "org.gnome.TextEditor",
                    "Text Editor",
                    Format::Flatpak,
                    "Simple, autosaves, no plugins",
                ),
                Candidate::new(
                    "kate",
                    "Kate",
                    Format::Native,
                    "Tabs, sessions, terminal panel",
                ),
                Candidate::new(
                    "com.visualstudio.code",
                    "VS Code",
                    Format::Flatpak,
                    "If you also write code here",
                ),
            ],
        },
        Slot {
            id: "screenshot",
            title: "Screenshots",
            title_it: "Screenshot",
            why: "The print key needs somewhere to go.",
            why_it: "Il tasto stamp ha bisogno di un programma.",
            candidates: vec![
                Candidate::new(
                    "flameshot",
                    "Flameshot",
                    Format::Native,
                    "Annotate before saving",
                ),
                Candidate::new(
                    "spectacle",
                    "Spectacle",
                    Format::Native,
                    "KDE one, exports to PDF",
                ),
                Candidate::new(
                    "gnome-screenshot",
                    "Screenshot",
                    Format::Native,
                    "Two buttons, nothing else",
                ),
            ],
        },
        Slot {
            id: "media",
            title: "Media player",
            title_it: "Lettore multimediale",
            why: "Video and music from the file manager.",
            why_it: "Video e musica dal gestore di file.",
            candidates: vec![
                Candidate::new(
                    "io.github.celluloid_player.Celluloid",
                    "Celluloid",
                    Format::Flatpak,
                    "mpv with a window and a remote",
                ),
                Candidate::new(
                    "org.videolan.VLC",
                    "VLC",
                    Format::Flatpak,
                    "Plays absolutely everything",
                ),
                Candidate::new("mpv", "mpv", Format::Native, "Keyboard only, the lightest"),
            ],
        },
        Slot {
            id: "images",
            title: "Image viewer",
            title_it: "Visualizzatore immagini",
            why: "Double clicking a photo should show it.",
            why_it: "Un doppio clic su una foto deve aprirla.",
            candidates: vec![
                Candidate::new(
                    "org.gnome.Loupe",
                    "Loupe",
                    Format::Flatpak,
                    "Fast, sandboxed, EXIF aware",
                ),
                Candidate::new("eog", "Eye of GNOME", Format::Native, "No runtime needed"),
                Candidate::new(
                    "gthumb",
                    "gThumb",
                    Format::Native,
                    "Viewer plus a small library",
                ),
            ],
        },
        Slot {
            id: "archive",
            title: "Archive manager",
            title_it: "Gestore archivi",
            why: "Double clicking a .zip should open it.",
            why_it: "Un doppio clic su uno .zip deve aprirlo.",
            candidates: vec![
                Candidate::new(
                    "file-roller",
                    "Archive Manager",
                    Format::Native,
                    "GTK, integrates with Files",
                ),
                Candidate::new(
                    "ark",
                    "Ark",
                    Format::Native,
                    "KDE one, previews inside archives",
                ),
                Candidate::new(
                    "xarchiver",
                    "Xarchiver",
                    Format::Native,
                    "The smallest of the three",
                ),
            ],
        },
        Slot {
            id: "calculator",
            title: "Calculator",
            title_it: "Calcolatrice",
            why: "The assistant answers sums; this shows the steps.",
            why_it: "L'assistente fa i conti; questa mostra i passaggi.",
            candidates: vec![
                Candidate::new(
                    "gnome-calculator",
                    "Calculator",
                    Format::Native,
                    "Units, currencies, programming mode",
                ),
                Candidate::new(
                    "kcalc",
                    "KCalc",
                    Format::Native,
                    "KDE one, scientific by default",
                ),
                Candidate::new(
                    "qalculate-gtk",
                    "Qalculate!",
                    Format::Native,
                    "The most capable parser",
                ),
            ],
        },
    ]
}

/// What the user picked: one candidate per slot, which slots to install, and
/// any extra app id typed in the window.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Selection {
    /// slot id -> candidate id
    #[serde(default)]
    pub chosen: BTreeMap<String, String>,
    /// Slots that are ticked for installation.
    #[serde(default)]
    pub included: Vec<String>,
    /// Extra candidates the user added, by slot id.
    #[serde(default)]
    pub extra: BTreeMap<String, Vec<Candidate>>,
    /// True once a selection has been created/saved. Distinguishes "never
    /// saved" (tick everything) from "saved with every slot unticked"
    /// (install nothing), which used to be re-ticked on the next load.
    #[serde(default)]
    pub initialized: bool,
}

impl Selection {
    /// The saved selection, or the recommended one the first time. A corrupt
    /// file is renamed aside (`*.broken-<ts>`) instead of being silently
    /// replaced on the next save.
    pub fn load(path: &std::path::Path, slots: &[Slot]) -> Selection {
        let mut selection = match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Selection>(&text) {
                Ok(mut selection) => {
                    // The file exists: even an empty `included` was a choice.
                    selection.initialized = true;
                    selection
                }
                Err(_) => {
                    let _ = crate::backup_broken_file(path);
                    Selection::default()
                }
            },
            Err(_) => Selection::default(),
        };
        selection.fill_defaults(slots);
        selection
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err.to_string()))?;
        crate::write_atomic(path, &text)
    }

    /// Every slot starts ticked with its recommendation, unless a saved
    /// selection already says otherwise. A `chosen` id that no longer exists
    /// is repaired to the recommendation instead of silently dropping the
    /// slot from the plan.
    pub fn fill_defaults(&mut self, slots: &[Slot]) {
        let fresh = !self.initialized && self.included.is_empty();
        for slot in slots {
            let valid = self
                .chosen
                .get(slot.id)
                .map(|wanted| {
                    self.candidates(slot)
                        .iter()
                        .any(|candidate| candidate_matches(candidate, wanted))
                })
                .unwrap_or(false);
            if !valid {
                if let Some(first) = slot.candidates.first() {
                    self.chosen.insert(slot.id.to_string(), first.id.clone());
                }
            }
            if fresh && !self.included.iter().any(|id| id == slot.id) {
                self.included.push(slot.id.to_string());
            }
        }
        self.initialized = true;
    }

    pub fn is_included(&self, slot: &Slot) -> bool {
        self.included.iter().any(|id| id == slot.id)
    }

    pub fn toggle(&mut self, slot: &Slot) {
        if self.is_included(slot) {
            self.included.retain(|id| id != slot.id);
        } else {
            self.included.push(slot.id.to_string());
        }
    }

    /// The candidates of a slot: the curated ones plus anything the user added.
    pub fn candidates(&self, slot: &Slot) -> Vec<Candidate> {
        let mut all = slot.candidates.clone();
        if let Some(extra) = self.extra.get(slot.id) {
            all.extend(extra.iter().cloned());
        }
        all
    }

    pub fn chosen(&self, slot: &Slot) -> Option<Candidate> {
        let wanted = self.chosen.get(slot.id)?;
        self.candidates(slot)
            .into_iter()
            .find(|candidate| candidate_matches(candidate, wanted))
    }

    /// Pick the next candidate of a slot, wrapping around.
    pub fn cycle(&mut self, slot: &Slot) {
        let candidates = self.candidates(slot);
        if candidates.is_empty() {
            return;
        }
        let current = self
            .chosen
            .get(slot.id)
            .and_then(|id| {
                candidates
                    .iter()
                    .position(|candidate| candidate_matches(candidate, id))
            })
            .map(|at| (at + 1) % candidates.len())
            .unwrap_or(0);
        self.chosen
            .insert(slot.id.to_string(), candidate_key(&candidates[current]));
    }

    /// Add a candidate the user typed, e.g. `flathub:md.obsidian.Obsidian`.
    pub fn add_candidate(&mut self, slot: &Slot, text: &str, note: &str) -> Option<Candidate> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let (format, id) = if let Some(rest) = text.strip_prefix("flathub:") {
            (Format::Flatpak, rest.to_string())
        } else if let Some(rest) = text.strip_prefix("snap:") {
            (Format::Snap, rest.to_string())
        } else if let Some(rest) = text.strip_prefix("apt:") {
            (Format::Native, rest.to_string())
        } else if text.contains('.') {
            (Format::Flatpak, text.to_string())
        } else {
            (Format::Native, text.to_string())
        };
        if !crate::store_catalog::valid_package_id(&id) {
            return None;
        }
        if let Some(existing) = self
            .candidates(slot)
            .into_iter()
            .find(|candidate| candidate.id == id && candidate.format == format)
        {
            // Already there (same format *and* id): just select it.
            self.chosen
                .insert(slot.id.to_string(), candidate_key(&existing));
            return None;
        }
        let candidate = Candidate {
            name: id.rsplit('.').next().unwrap_or(&id).to_string(),
            id,
            format,
            note: note.to_string(),
        };
        self.extra
            .entry(slot.id.to_string())
            .or_default()
            .push(candidate.clone());
        self.chosen
            .insert(slot.id.to_string(), candidate_key(&candidate));
        Some(candidate)
    }

    /// Everything to install, in slot order: the chosen candidate of every
    /// included slot.
    pub fn plan(&self, slots: &[Slot]) -> Vec<Candidate> {
        slots
            .iter()
            .filter(|slot| self.is_included(slot))
            .filter_map(|slot| self.chosen(slot))
            .collect()
    }
}

/// `chosen` values are `format:id` so the same id in two formats (an apt
/// `org.mozilla.firefox` vs the Flatpak) stays distinguishable. Plain ids
/// from older saved files still match by id alone.
fn candidate_key(candidate: &Candidate) -> String {
    format!("{}:{}", candidate.format.id(), candidate.id)
}

fn candidate_matches(candidate: &Candidate, wanted: &str) -> bool {
    match wanted.split_once(':') {
        Some((format, id)) if matches!(format, "flatpak" | "snap" | "native" | "appimage") => {
            candidate.format.id() == format && candidate.id == id
        }
        _ => candidate.id == wanted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_choose_the_recommendation() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection.fill_defaults(&slots);
        assert_eq!(selection.plan(&slots).len(), slots.len());
        let browser = selection.chosen(&slots[0]).unwrap();
        assert_eq!(browser.id, "org.mozilla.firefox");
        assert_eq!(browser.format, Format::Flatpak);
    }

    #[test]
    fn cycling_walks_the_alternatives() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection.fill_defaults(&slots);
        selection.cycle(&slots[0]);
        assert_eq!(
            selection.chosen(&slots[0]).unwrap().id,
            "org.chromium.Chromium"
        );
        selection.cycle(&slots[0]);
        selection.cycle(&slots[0]);
        assert_eq!(
            selection.chosen(&slots[0]).unwrap().id,
            "org.mozilla.firefox"
        );
    }

    #[test]
    fn a_typed_candidate_is_added_and_selected() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection.fill_defaults(&slots);
        let added = selection.add_candidate(&slots[0], "flathub:org.gnome.Epiphany", "custom");
        let added = added.expect("added");
        assert_eq!(added.format, Format::Flatpak);
        assert_eq!(added.id, "org.gnome.Epiphany");
        assert_eq!(
            selection.chosen(&slots[0]).unwrap().id,
            "org.gnome.Epiphany"
        );
        // A second time it is only selected, not duplicated.
        assert!(selection
            .add_candidate(&slots[0], "org.gnome.Epiphany", "")
            .is_none());
        assert_eq!(selection.candidates(&slots[0]).len(), 4);
    }

    #[test]
    fn unticking_a_slot_removes_it_from_the_plan() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection.fill_defaults(&slots);
        selection.toggle(&slots[0]);
        assert_eq!(selection.plan(&slots).len(), slots.len() - 1);
    }

    #[test]
    fn install_commands_are_one_per_format() {
        let flatpak = Candidate::new("org.mozilla.firefox", "Firefox", Format::Flatpak, "");
        assert_eq!(flatpak.install_command().0, "flatpak");
        let native = Candidate::new("foot", "foot", Format::Native, "");
        assert_eq!(native.install_command().0, "pkexec");
        let snap = Candidate::new("hello", "hello", Format::Snap, "");
        assert_eq!(snap.install_command().1, vec!["install", "--", "hello"]);
    }

    #[test]
    fn saved_empty_selection_stays_empty() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection.fill_defaults(&slots);
        for slot in &slots {
            selection.toggle(slot);
        }
        assert!(selection.plan(&slots).is_empty());
        // Simulate save + reload through JSON.
        let text = serde_json::to_string(&selection).unwrap();
        let mut reloaded: Selection = serde_json::from_str(&text).unwrap();
        reloaded.fill_defaults(&slots);
        assert!(reloaded.plan(&slots).is_empty());
    }

    #[test]
    fn stale_chosen_is_repaired_and_formats_are_distinct() {
        let slots = recommended();
        let mut selection = Selection::default();
        selection
            .chosen
            .insert("browser".into(), "no.such.app".into());
        selection.fill_defaults(&slots);
        assert_eq!(
            selection.chosen(&slots[0]).unwrap().id,
            "org.mozilla.firefox"
        );
        // Same id, different format: a new candidate, not a duplicate.
        let added = selection.add_candidate(&slots[0], "apt:org.mozilla.firefox", "");
        assert!(added.is_some());
        let chosen = selection.chosen(&slots[0]).unwrap();
        assert_eq!(chosen.format, Format::Native);
        assert_eq!(chosen.id, "org.mozilla.firefox");
        // Option injection is refused.
        assert!(selection
            .add_candidate(&slots[0], "apt:--allow-unauthenticated", "")
            .is_none());
    }
}
