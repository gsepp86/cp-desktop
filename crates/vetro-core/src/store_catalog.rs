//! The app catalog behind the store: Flatpak, Snap and the XDG menu.
//!
//! The store is a **front end to the tools that already exist** on the system:
//! `flatpak search`, `flatpak remote-ls`, `snap find` and the `.desktop` files.
//! Nothing is reimplemented and nothing runs in the background: the catalog is
//! read when the window opens or a search is typed, and installing is one
//! `flatpak install`/`snap install` in a terminal-free child process.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

/// A package id that is safe to pass as a single argv element: no leading
/// `-` (option injection: `--classic`, `--allow-unauthenticated`, apt's
/// `pkg-` removal syntax), no whitespace or shell metacharacters. Flatpak
/// refs may contain `/` between segments, each segment checked the same way.
pub fn valid_package_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && id.split('/').all(|segment| {
            !segment.is_empty()
                && !segment.starts_with('-')
                && !segment.starts_with('.')
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ':'))
        })
}

/// Percent-encode a query value for a URL.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

impl StoreApp {
    /// What the store runs to install it. An id that fails validation yields
    /// a harmless `false` command instead of a package-manager invocation
    /// with attacker-controlled flags.
    pub fn install_command(&self) -> (&'static str, Vec<String>) {
        match self.format {
            Format::Flatpak => {
                if !valid_package_id(&self.id) {
                    return ("false", Vec::new());
                }
                (
                    "flatpak",
                    vec![
                        "install".to_string(),
                        "--noninteractive".to_string(),
                        "-y".to_string(),
                        "--".to_string(),
                        // One ref argument, not remote/app/arch split apart.
                        self.id.clone(),
                    ],
                )
            }
            Format::Snap => {
                if !valid_package_id(&self.id) {
                    return ("false", Vec::new());
                }
                (
                    "snap",
                    vec!["install".to_string(), "--".to_string(), self.id.clone()],
                )
            }
            // Native and AppImage packages belong to the distribution.
            Format::Native | Format::AppImage => (
                "xdg-open",
                vec![format!(
                    "https://flathub.org/apps/search?q={}",
                    percent_encode(&self.name)
                )],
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
    // Dedupe by (format, id) across the whole list: the same app can come
    // from several remotes/arches and `dedup_by` only removes neighbours.
    let mut seen = std::collections::HashSet::new();
    apps.retain(|app| seen.insert((app.format, app.id.clone())));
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
            category: app.section().label().to_string(),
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
                installed: installed.contains(&id),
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

fn installed_flatpaks() -> std::collections::HashSet<String> {
    let output = match std::process::Command::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return std::collections::HashSet::new(),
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
        let Some((name, summary)) = parse_snap_line(line) else {
            continue;
        };
        if name.is_empty() || !valid_package_id(&name) {
            continue;
        }
        apps.push(StoreApp {
            installed: installed.contains(&name),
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

/// Parse one `snap find` line: `name  version  publisher  notes  summary`.
/// Columns are separated by runs of 2+ spaces while the summary itself
/// contains single spaces, so split on wide gaps only.
fn parse_snap_line(line: &str) -> Option<(String, String)> {
    let mut columns: Vec<&str> = Vec::new();
    let mut start: Option<usize> = None;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b' ' || bytes[i] == b'\t' {
            let mut j = i;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if j - i >= 2 {
                if let Some(begin) = start.take() {
                    columns.push(line[begin..i].trim());
                }
            }
            i = j;
        } else {
            if start.is_none() {
                start = Some(i);
            }
            i += 1;
        }
    }
    if let Some(begin) = start {
        columns.push(line[begin..].trim());
    }
    if columns.len() < 2 {
        return None;
    }
    let name = columns[0].to_string();
    let summary = if columns.len() >= 5 {
        columns[4..].join(" ")
    } else {
        columns[columns.len() - 1].to_string()
    };
    Some((name, summary))
}

fn installed_snaps() -> std::collections::HashSet<String> {
    let output = match std::process::Command::new("snap").arg("list").output() {
        Ok(output) if output.status.success() => output,
        _ => return std::collections::HashSet::new(),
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
            &[
                "browser", "firefox", "chrom", "mail", "chat", "torrent", "web", "signal",
                "telegram",
            ],
        ),
        (
            "Sound & Video",
            &[
                "video", "audio", "music", "player", "vlc", "spotify", "podcast", "camera",
            ],
        ),
        (
            "Office",
            &[
                "office", "writer", "calc", "pdf", "note", "document", "calendar",
            ],
        ),
        (
            "Graphics",
            &[
                "photo", "image", "draw", "paint", "gimp", "inkscape", "blender", "grap",
            ],
        ),
        (
            "Development",
            &[
                "code", "editor", "git", "ide", "develop", "terminal", "python",
            ],
        ),
        ("Games", &["game", "steam", "lutris", "mangohud", "retro"]),
        (
            "Utilities",
            &[
                "tool", "archiv", "compress", "calc", "clock", "font", "clip",
            ],
        ),
        (
            "System",
            &["system", "settings", "monitor", "disk", "backup", "driver"],
        ),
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
        let mut package = app(
            "flathub/org.mozilla.firefox/x86_64/stable",
            "Firefox",
            "Internet",
            Format::Flatpak,
        );
        package.id = "flathub/org.mozilla.firefox/x86_64/stable".into();
        let (program, args) = package.install_command();
        assert_eq!(program, "flatpak");
        // The ref travels as one argument after `--`.
        assert!(args.contains(&"flathub/org.mozilla.firefox/x86_64/stable".to_string()));
        assert!(args.contains(&"--".to_string()));
    }

    #[test]
    fn filters_by_category_format_and_query() {
        let apps = vec![
            app("a", "Firefox", "Internet", Format::Flatpak),
            app("b", "Gimp", "Graphics", Format::Flatpak),
            app("c", "Gimp", "Graphics", Format::Snap),
        ];
        let all = filter(
            &apps,
            "Graphics",
            "gimp",
            &[Format::Flatpak, Format::Snap],
            false,
        );
        assert_eq!(all.len(), 2);
        let flatpak_only = filter(&apps, "Graphics", "", &[Format::Flatpak], false);
        assert_eq!(flatpak_only.len(), 1);
        assert_eq!(flatpak_only[0].id, "b");
        assert!(filter(&apps, "Internet", "gimp", &[Format::Flatpak], false).is_empty());
    }

    #[test]
    fn categories_are_guessed_from_the_text() {
        assert_eq!(
            category_for("org.mozilla.firefox", "Firefox", "web browser"),
            "Internet"
        );
        assert_eq!(
            category_for("org.gimp.GIMP", "GIMP", "image editor"),
            "Graphics"
        );
        assert_eq!(category_for("steam", "Steam", "game store"), "Games");
    }

    #[test]
    fn package_ids_cannot_inject_options() {
        for bad in [
            "--classic",
            "-y",
            "foo;rm",
            "foo bar",
            "",
            ".hidden",
            "a//b",
            "$(x)",
        ] {
            assert!(!valid_package_id(bad), "{bad}");
        }
        for good in [
            "org.mozilla.firefox",
            "firefox",
            "g++",
            "libfoo:amd64",
            "app/org.x.Y/x86_64/stable",
        ] {
            assert!(valid_package_id(good), "{good}");
        }
        let evil = app("--allow-unauthenticated", "x", "System", Format::Snap);
        assert_eq!(evil.install_command().0, "false");
        let native = app("x", "Foo & Bar #1", "System", Format::Native);
        assert!(native.install_command().1[0].ends_with("q=Foo%20%26%20Bar%20%231"));
    }

    #[test]
    fn snap_lines_parse_summary_only() {
        let (name, summary) =
            parse_snap_line("firefox  123.0  mozilla**  -  Fast and private browser").unwrap();
        assert_eq!(name, "firefox");
        assert_eq!(summary, "Fast and private browser");
    }
}
