//! The app catalog behind the store: Flatpak, Snap and the XDG menu.
//!
//! The store is a **front end to the tools that already exist** on the system:
//! `flatpak search`, `flatpak remote-ls`, `snap find` and the `.desktop` files.
//! Nothing is reimplemented and nothing runs in the background: the catalog is
//! read when the window opens or a search is typed, and installing is one
//! `flatpak install`/`snap install` in a terminal-free child process.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Flatpak,
    Snap,
    Native,
    AppImage,
}

impl Format {
    pub fn id(self) -> &'static str {
        match self {
            Format::Flatpak => "flatpak",
            Format::Snap => "snap",
            Format::Native => "native",
            Format::AppImage => "appimage",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Flatpak => "Flatpak",
            Format::Snap => "Snap",
            Format::Native => "Native",
            Format::AppImage => "AppImage",
        }
    }

    pub fn from_id(id: &str) -> Format {
        match id.to_lowercase().as_str() {
            "snap" => Format::Snap,
            "native" | "deb" | "rpm" => Format::Native,
            "appimage" => Format::AppImage,
            _ => Format::Flatpak,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StoreApp {
    /// `flatpak` id (`org.mozilla.firefox`), snap name, or desktop file id.
    pub id: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub category: String,
    pub format: Format,
    pub installed: bool,
    /// Is there an icon name we can resolve?
    pub icon: Option<String>,
}

impl StoreApp {
    /// What the store runs to install it.
    pub fn install_command(&self) -> (&'static str, Vec<String>) {
        let parts: Vec<String> = self
            .id
            .split('/')
            .map(|part| part.to_string())
            .collect();
        match self.format {
            Format::Flatpak => {
                let mut args = vec!["install".to_string(), "--noninteractive".to_string(), "-y".to_string()];
                if parts.len() >= 3 {
                    args.push(parts[0].clone());
                    args.push(parts[1].clone());
                    args.push(parts[2].clone());
                } else {
                    args.push(self.id.clone());
                }
                ("flatpak", args)
            }
            Format::Snap => (
                "snap",
                vec!["install".to_string(), self.id.clone()],
            ),
            // Native and AppImage packages belong to the distribution.
            Format::Native | Format::AppImage => (
                "xdg-open",
                vec![format!("https://flathub.org/apps/search?q={}", self.name)],
            ),
        }
    }
}

/// The categories the store shows, in display order.
pub const CATEGORIES: [&str; 9] = [
    "All",
    "Internet",
    "Sound & Video",
    "Office",
    "Graphics",
    "Development",
    "Games",
    "Utilities",
    "System",
];

/// Which formats the store may show, from the settings.
pub fn enabled(formats: &[Format], format: Format) -> bool {
    formats.contains(&format)
}

/// Read the catalog: installed Desktop entries first (always available), then
/// Flatpak if installed, then Snap if installed.
pub fn load(preferred: Format) -> Vec<StoreApp> {
    let mut apps = native_apps();
    if command_works("flatpak", &["--version"]) {
        apps.extend(flatpak_apps());
    }
    if command_works("snap", &["version"]) {
        apps.extend(snap_apps());
    }
    apps.sort_by(|a, b| {
        // The preferred format first, then by name.
        (a.format != preferred)
            .cmp(&(b.format != preferred))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    apps.dedup_by(|a, b| a.id == b.id && a.format == b.format);
    apps
}

fn command_works(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Installed applications, i.e. what the start menu already knows.
fn native_apps() -> Vec<StoreApp> {
    crate::apps::load_all()
        .into_iter()
        .map(|app| StoreApp {
            id: app.id.clone(),
            name: app.name.clone(),
            summary: app
                .comment
                .clone()
                .unwrap_or_else(|| app.generic_name.clone().unwrap_or_default()),
            description: app
                .comment
                .clone()
                .or_else(|| app.generic_name.clone())
                .unwrap_or_default(),
            category: format!(
                "{}",
                app.section().label()
            ),
            format: Format::Native,
            installed: true,
            icon: app.icon.clone(),
        })
        .collect()
}

/// Flatpak applications known to the remotes, installed or not.
fn flatpak_apps() -> Vec<StoreApp> {
    let output = match std::process::Command::new("flatpak")
        .args([
            "remote-ls",
            "--app",
            "--columns=application,name,summary,version",
        ])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    let installed = installed_flatpaks();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let id = parts.next()?.trim().to_string();
            let name = parts.next().unwrap_or(&id).trim().to_string();
            let summary = parts.next().unwrap_or("").trim().to_string();
            if id.is_empty() {
                return None;
            }
            Some(StoreApp {
                installed: installed.iter().any(|app| *app == id),
                category: category_for(&id, &name, &summary).to_string(),
                description: summary.clone(),
                icon: None,
                id,
                name,
                summary,
                format: Format::Flatpak,
            })
        })
        .collect()
}

fn installed_flatpaks() -> Vec<String> {
    let output = match std::process::Command::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Snap packages: the names from `snap find`, which is the curated store list.
fn snap_apps() -> Vec<StoreApp> {
    let output = match std::process::Command::new("snap")
        .args(["find", "--unicode=never"])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    let installed = installed_snaps();
    let text = String::from_utf8_lossy(&output.stdout);
    let mut apps = Vec::new();
    for line in text.lines().skip(1) {
        // "name  version  publisher  notes  summary"
        let columns: Vec<&str> = line.splitn(5, ' ').filter(|part| !part.is_empty()).collect();
        if columns.len() < 2 {
            continue;
        }
        let name = columns[0].to_string();
        let summary = columns.last().copied().unwrap_or("").trim().to_string();
        if name.is_empty() || name.starts_with('-') {
            continue;
        }
        apps.push(StoreApp {
            installed: installed.iter().any(|app| app == &name),
            category: category_for(&name, &name, &summary).to_string(),
            description: summary.clone(),
            icon: None,
            id: name.clone(),
            name: pretty_name(&name),
            summary,
            format: Format::Snap,
        });
    }
    apps
}

fn installed_snaps() -> Vec<String> {
    let output = match std::process::Command::new("snap").arg("list").output() {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next().map(|name| name.to_string()))
        .collect()
}

fn pretty_name(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut out = String::new();
    let mut new_word = true;
    for c in last.chars() {
        if c == '-' || c == '_' {
            out.push(' ');
            new_word = true;
        } else if new_word {
            out.extend(c.to_uppercase());
            new_word = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn category_for(id: &str, name: &str, summary: &str) -> &'static str {
    let haystack = format!("{id} {name} {summary}").to_lowercase();
    let table: [(&str, &[&str]); 8] = [
        (
            "Internet",
            &["browser", "firefox", "chrom", "mail", "chat", "torrent", "web", "signal", "telegram"],
        ),
        ("Sound & Video", &["video", "audio", "music", "player", "vlc", "spotify", "podcast", "camera"]),
        ("Office", &["office", "writer", "calc", "pdf", "note", "document", "calendar"]),
        ("Graphics", &["photo", "image", "draw", "paint", "gimp", "inkscape", "blender", "grap"]),
        ("Development", &["code", "editor", "git", "ide", "develop", "terminal", "python"]),
        ("Games", &["game", "steam", "lutris", "mangohud", "retro"]),
        ("Utilities", &["tool", "archiv", "compress", "calc", "clock", "font", "clip"]),
        ("System", &["system", "settings", "monitor", "disk", "backup", "driver"]),
    ];
    for (category, words) in table {
        if words.iter().any(|word| haystack.contains(word)) {
            return category;
        }
    }
    "Utilities"
}

/// Filter by category and by a query, the way the store's list does.
pub fn filter<'a>(
    apps: &'a [StoreApp],
    category: &str,
    query: &str,
    formats: &[Format],
    only_installed: bool,
) -> Vec<&'a StoreApp> {
    let needle = query.trim().to_lowercase();
    apps.iter()
        .filter(|app| formats.contains(&app.format))
        .filter(|app| !only_installed || app.installed)
        .filter(|app| category == "All" || app.category == category)
        .filter(|app| {
            needle.is_empty()
                || app.name.to_lowercase().contains(&needle)
                || app.summary.to_lowercase().contains(&needle)
                || app.id.to_lowercase().contains(&needle)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, category: &str, format: Format) -> StoreApp {
        StoreApp {
            id: id.into(),
            name: name.into(),
            summary: String::new(),
            description: String::new(),
            category: category.into(),
            format,
            installed: false,
            icon: None,
        }
    }

    #[test]
    fn flatpak_install_uses_the_id_parts() {
        let mut package = app("flathub/org.mozilla.firefox/x86_64/stable", "Firefox", "Internet", Format::Flatpak);
        package.id = "flathub/org.mozilla.firefox/x86_64/stable".into();
        let (program, args) = package.install_command();
        assert_eq!(program, "flatpak");
        assert!(args.contains(&"org.mozilla.firefox".to_string()));
        assert!(args.contains(&"flathub".to_string()));
    }

    #[test]
    fn filters_by_category_format_and_query() {
        let apps = vec![
            app("a", "Firefox", "Internet", Format::Flatpak),
            app("b", "Gimp", "Graphics", Format::Flatpak),
            app("c", "Gimp", "Graphics", Format::Snap),
        ];
        let all = filter(&apps, "Graphics", "gimp", &[Format::Flatpak, Format::Snap], false);
        assert_eq!(all.len(), 2);
        let flatpak_only = filter(&apps, "Graphics", "", &[Format::Flatpak], false);
        assert_eq!(flatpak_only.len(), 1);
        assert_eq!(flatpak_only[0].id, "b");
        assert!(filter(&apps, "Internet", "gimp", &[Format::Flatpak], false).is_empty());
    }

    #[test]
    fn categories_are_guessed_from_the_text() {
        assert_eq!(category_for("org.mozilla.firefox", "Firefox", "web browser"), "Internet");
        assert_eq!(category_for("org.gimp.GIMP", "GIMP", "image editor"), "Graphics");
        assert_eq!(category_for("steam", "Steam", "game store"), "Games");
    }
}
