//! The application catalog: `.desktop` files, the category tree the start menu
//! shows (the same idea as the XFCE whisker menu) and launching.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Development,
    Education,
    Games,
    Graphics,
    Internet,
    Multimedia,
    Office,
    Settings,
    System,
    Utilities,
    Other,
}

impl Section {
    pub const ALL: [Section; 11] = [
        Section::Internet,
        Section::Multimedia,
        Section::Office,
        Section::Graphics,
        Section::Development,
        Section::Games,
        Section::Education,
        Section::Utilities,
        Section::System,
        Section::Settings,
        Section::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Development => "Development",
            Section::Education => "Education",
            Section::Games => "Games",
            Section::Graphics => "Graphics",
            Section::Internet => "Internet",
            Section::Multimedia => "Sound & Video",
            Section::Office => "Office",
            Section::Settings => "Settings",
            Section::System => "System",
            Section::Utilities => "Accessories",
            Section::Other => "Other",
        }
    }

    /// Which section a freedesktop main category belongs to.
    pub fn from_category(category: &str) -> Option<Section> {
        let section = match category {
            "AudioVideo" | "Audio" | "Video" | "Player" | "Recorder" | "Mixer" => {
                Section::Multimedia
            }
            "Development" | "IDE" | "Debugger" | "GUIDesigner" | "Profiling" | "RevisionControl"
            | "Translation" | "Building" => Section::Development,
            "Education" | "Science" | "Math" | "Languages" | "Teaching" => Section::Education,
            "Game" | "ActionGame" | "AdventureGame" | "ArcadeGame" | "BoardGame" | "BlocksGame"
            | "CardGame" | "KidsGame" | "LogicGame" | "RolePlaying" | "Shooter" | "Simulation"
            | "SportsGame" | "StrategyGame" => Section::Games,
            "Graphics" | "2DGraphics" | "3DGraphics" | "VectorGraphics" | "RasterGraphics"
            | "Photography" | "Publishing" | "Viewer" | "Scanning" => Section::Graphics,
            "Network" | "WebBrowser" | "Email" | "Chat" | "InstantMessaging" | "FileTransfer"
            | "P2P" | "News" | "RemoteAccess" | "Telephony" | "VideoConference" => {
                Section::Internet
            }
            "Office" | "WordProcessor" | "Spreadsheet" | "Presentation" | "Calendar"
            | "ContactManagement" | "Database" | "Dictionary" | "Chart" | "FlowChart"
            | "ProjectManagement" => Section::Office,
            "Settings" | "DesktopSettings" | "HardwareSettings" | "PackageManager"
            | "Security" | "Accessibility" => Section::Settings,
            "System" | "FileManager" | "TerminalEmulator" | "FileTools" | "Monitor" => {
                Section::System
            }
            "Utility" | "TextEditor" | "Archiving" | "Compression" | "Calculator"
            | "Clock" | "Documentation" | "Core" | "Amusement" => Section::Utilities,
            _ => return None,
        };
        Some(section)
    }
}

#[derive(Debug, Clone)]
pub struct AppEntry {
    /// Desktop file id, e.g. `firefox.desktop` (or `kde/foo.desktop`).
    pub id: String,
    pub name: String,
    pub generic_name: Option<String>,
    pub comment: Option<String>,
    pub exec: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub terminal: bool,
    pub hidden: bool,
    pub startup_wm_class: Option<String>,
}

impl AppEntry {
    pub fn section(&self) -> Section {
        for category in &self.categories {
            if let Some(section) = Section::from_category(category) {
                return section;
            }
        }
        Section::Other
    }

    /// Resolve the `Icon=` key to a raster file we can paint.
    pub fn icon_path(&self) -> Option<PathBuf> {
        self.icon.as_deref().and_then(resolve_icon)
    }

    pub fn launch(&self) -> Result<(), String> {
        let argv = parse_exec(&self.exec);
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| format!("{}: empty Exec", self.id))?;
        let mut command = if self.terminal {
            let mut cmd = std::process::Command::new("x-terminal-emulator");
            cmd.arg("-e").arg(program).args(args);
            cmd
        } else {
            let mut cmd = std::process::Command::new(program);
            cmd.args(args);
            cmd
        };
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", program))
    }
}

/// One parsed `[Desktop Entry]` group.
#[derive(Debug, Default, Clone)]
pub struct RawEntry {
    pub keys: Vec<(String, String)>,
}

impl RawEntry {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn locale_suffixes() -> Vec<String> {
    let lang = std::env::var("LC_MESSAGES")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    let base = lang.split('.').next().unwrap_or("").to_string();
    let mut out = Vec::new();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return out;
    }
    out.push(base.clone());
    if let Some((short, _)) = base.split_once('_') {
        out.push(short.to_string());
    }
    out
}

impl RawEntry {
    /// Look up a key, preferring a translated variant (`Name[it]`).
    pub fn localized(&self, key: &str) -> Option<String> {
        for suffix in locale_suffixes() {
            let wanted = format!("{key}[{suffix}]");
            if let Some((_, value)) = self.keys.iter().find(|(k, _)| *k == wanted) {
                return Some(value.clone());
            }
        }
        self.get(key).map(|s| s.to_string())
    }
}

/// Parse a desktop file body; returns `None` when it is not an application.
pub fn parse_desktop(text: &str) -> Option<RawEntry> {
    let mut entry = RawEntry::default();
    let mut in_main = false;
    let mut saw_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            saw_group = true;
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            entry
                .keys
                .push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    if !saw_group || entry.keys.is_empty() {
        return None;
    }
    match entry.get("Type") {
        Some("Application") | None => {}
        Some(_) => return None,
    }
    Some(entry)
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Turn a parsed group into an entry, dropping hidden and non-executable ones.
pub fn to_app_entry(id: &str, raw: &RawEntry) -> Option<AppEntry> {
    if raw.get("Hidden") == Some("true") || raw.get("NoDisplay") == Some("true") {
        return None;
    }
    let name = raw.localized("Name")?;
    let exec = raw.get("Exec")?.to_string();
    if raw
        .get("OnlyShowIn")
        .map(|v| !split_list(v).iter().any(|d| is_our_desktop(d)))
        .unwrap_or(false)
    {
        return None;
    }
    if raw
        .get("NotShowIn")
        .map(|v| split_list(v).iter().any(|d| is_our_desktop(d)))
        .unwrap_or(false)
    {
        return None;
    }
    Some(AppEntry {
        id: id.to_string(),
        name,
        generic_name: raw.localized("GenericName"),
        comment: raw.localized("Comment"),
        exec,
        icon: raw.get("Icon").map(|s| s.to_string()),
        categories: raw
            .get("Categories")
            .map(split_list)
            .unwrap_or_default(),
        keywords: raw
            .localized("Keywords")
            .map(|v| split_list(&v))
            .unwrap_or_default(),
        terminal: raw.get("Terminal") == Some("true"),
        hidden: false,
        startup_wm_class: raw.get("StartupWMClass").map(|s| s.to_string()),
    })
}

/// Desktop names Vetro registers itself as, so `OnlyShowIn=XFCE` apps show up.
fn is_our_desktop(name: &str) -> bool {
    matches!(
        name,
        "XDG" | "XFCE" | "GNOME" | "KDE" | "MATE" | "LXDE" | "vetro" | "Vetro"
    )
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(xdg));
    } else {
        dirs.push(crate::home_dir().join(".local/share"));
    }
    let list = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in list.split(':') {
        if !dir.is_empty() {
            dirs.push(PathBuf::from(dir));
        }
    }
    dirs
}

fn walk_desktop_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_desktop_files(&path, out, depth + 1);
        } else if path.extension().map(|e| e == "desktop").unwrap_or(false) {
            out.push(path);
        }
    }
}

/// Every application visible in the start menu, sorted by display name.
pub fn load_all() -> Vec<AppEntry> {
    let mut seen: BTreeMap<String, AppEntry> = BTreeMap::new();
    // Entries the user hid with `uninstall`: the user data dir comes first, so
    // its override keeps the system copy from coming back.
    let mut hidden: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for data_dir in data_dirs() {
        let applications = data_dir.join("applications");
        let mut files = Vec::new();
        walk_desktop_files(&applications, &mut files, 0);
        files.sort();
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Some(raw) = parse_desktop(&text) else {
                continue;
            };
            let relative = file
                .strip_prefix(&applications)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('/', "-");
            if seen.contains_key(&relative) || hidden.contains(&relative) {
                continue;
            }
            if raw.get("Hidden") == Some("true") || raw.get("NoDisplay") == Some("true") {
                hidden.insert(relative);
                continue;
            }
            if let Some(entry) = to_app_entry(&relative, &raw) {
                seen.insert(relative, entry);
            }
        }
    }
    let mut apps: Vec<AppEntry> = seen
        .into_values()
        .filter(|app| !hidden.contains(&app.id))
        .collect();
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    apps
}

/// Group indices by section, preserving the canonical section order.
pub fn categorize(apps: &[AppEntry]) -> Vec<(Section, Vec<usize>)> {
    let mut buckets: BTreeMap<Section, Vec<usize>> = BTreeMap::new();
    for (index, app) in apps.iter().enumerate() {
        buckets.entry(app.section()).or_default().push(index);
    }
    Section::ALL
        .iter()
        .filter_map(|section| {
            buckets
                .remove(section)
                .map(|indices| (*section, indices))
        })
        .collect()
}

/// Rank matches for the search box: prefix beats substring beats keywords
/// beats comment text, with a light subsequence bonus so "ffx" finds Firefox.
pub fn search(apps: &[AppEntry], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        let score = if query.is_empty() {
            0
        } else {
            score_app(app, &query)
        };
        if score > 0 {
            scored.push((score, index));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}

fn score_app(app: &AppEntry, query: &str) -> i32 {
    let name = app.name.to_lowercase();
    if name == *query {
        return 1000;
    }
    if name.starts_with(query) {
        return 900 - name.len() as i32;
    }
    if name.contains(query) {
        return 700 - name.len() as i32;
    }
    for keyword in &app.keywords {
        let keyword = keyword.to_lowercase();
        if keyword.starts_with(query) || keyword.contains(query) {
            return 600;
        }
    }
    if app
        .generic_name
        .as_deref()
        .map(|g| g.to_lowercase().contains(query))
        .unwrap_or(false)
    {
        return 400;
    }
    if let Some(score) = subsequence(&name, query) {
        return 200 + score;
    }
    if app
        .comment
        .as_deref()
        .map(|c| c.to_lowercase().contains(query))
        .unwrap_or(false)
    {
        return 100;
    }
    0
}

/// Score a subsequence match: consecutive runs and early starts score higher.
fn subsequence(haystack: &str, needle: &str) -> Option<i32> {
    let mut hay = haystack.chars().enumerate();
    let mut score = 0;
    let mut last_index: Option<usize> = None;
    for want in needle.chars() {
        let mut found = None;
        for (index, have) in hay.by_ref() {
            if have == want {
                found = Some(index);
                break;
            }
        }
        let index = found?;
        if let Some(previous) = last_index {
            if index == previous + 1 {
                score += 8;
            }
        }
        if index == 0 {
            score += 4;
        }
        score += 1;
        last_index = Some(index);
    }
    Some(score)
}

/// Split `Exec=` into argv, dropping `%f`-style field codes.
pub fn parse_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            '%' => {
                // Field codes: %f %F %u %U %d %D %n %N %i %c %k %v %m
                if let Some(code) = chars.next() {
                    if code == '%' {
                        current.push('%');
                    }
                    // Everything else is a substitution we cannot fill in.
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args.retain(|arg| !arg.is_empty());
    args
}

/// Find a PNG for an icon name or path. SVG icons are skipped: the renderer
/// paints raster images only (SVG support is on the roadmap).
pub fn resolve_icon(icon: &str) -> Option<PathBuf> {
    if icon.is_empty() {
        return None;
    }
    if icon.contains('/') {
        let path = PathBuf::from(icon);
        return if path.is_file() { Some(path) } else { None };
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(xdg).join("icons"));
    } else {
        roots.push(crate::home_dir().join(".local/share/icons"));
    }
    roots.push(crate::home_dir().join(".icons"));
    roots.push(PathBuf::from("/usr/local/share/icons"));
    roots.push(PathBuf::from("/usr/share/icons"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));

    const THEMES: [&str; 6] = ["", "hicolor", "Adwaita", "Yaru", "Papirus", "breeze"];
    const SIZES: [u32; 6] = [128, 96, 64, 256, 48, 512];

    for root in &roots {
        if root.ends_with("pixmaps") {
            let candidate = root.join(format!("{icon}.png"));
            if candidate.is_file() {
                return Some(candidate);
            }
            continue;
        }
        for theme in THEMES {
            for size in SIZES {
                let dir = if theme.is_empty() {
                    root.join(format!("{size}x{size}/apps"))
                } else {
                    root.join(theme).join(format!("{size}x{size}/apps"))
                };
                let candidate = dir.join(format!("{icon}.png"));
                if candidate.is_file() {
                    return Some(candidate);
                }
                // Elementary/older layouts keep the size after the context.
                let candidate = if theme.is_empty() {
                    root.join("apps").join(size.to_string()).join(format!("{icon}.png"))
                } else {
                    root.join(theme)
                        .join("apps")
                        .join(size.to_string())
                        .join(format!("{icon}.png"))
                };
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// How the desktop removes an application: a package-manager command when
/// Flatpak or Snap owns it, otherwise an override that hides the menu entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uninstall {
    Package { program: String, args: Vec<String> },
    Hide(PathBuf),
}

fn stem(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

fn package_list(program: &str, args: &[&str]) -> Vec<String> {
    let Ok(output) = std::process::Command::new(program).args(args).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The override that hides a menu entry, in the user's data directory.
pub fn hide_path(id: &str) -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::home_dir().join(".local/share"));
    base.join("applications").join(id)
}

/// Decide how to uninstall: a Flatpak or Snap package when the desktop id
/// names one, a hidden entry otherwise.
pub fn uninstall_plan(app: &AppEntry) -> Uninstall {
    let stem = stem(&app.id);
    if package_list("flatpak", &["list", "--app", "--columns=application"])
        .iter()
        .any(|id| id == stem)
    {
        return Uninstall::Package {
            program: "flatpak".into(),
            args: vec![
                "uninstall".into(),
                "--noninteractive".into(),
                "-y".into(),
                stem.to_string(),
            ],
        };
    }
    // Snap desktop files are named `<snap>_<app>.desktop`.
    let snap_name = stem.split('_').next().unwrap_or(stem);
    if package_list("snap", &["list"])
        .iter()
        .any(|name| name == snap_name)
    {
        return Uninstall::Package {
            program: "snap".into(),
            args: vec!["remove".into(), snap_name.to_string()],
        };
    }
    Uninstall::Hide(hide_path(&app.id))
}

/// Run the plan. Returns a short message the settings window can show.
pub fn uninstall(app: &AppEntry) -> Result<String, String> {
    match uninstall_plan(app) {
        Uninstall::Package { program, args } => {
            let status = std::process::Command::new(&program)
                .args(&args)
                .status()
                .map_err(|e| format!("{program}: {e}"))?;
            if status.success() {
                Ok(app.name.clone())
            } else {
                Err(format!("{program}: {status}"))
            }
        }
        Uninstall::Hide(path) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            let body = format!(
                "[Desktop Entry]\nType=Application\nName={}\nExec=true\nHidden=true\nNoDisplay=true\nX-CP-Desktop-Hidden=true\n",
                app.name.replace(['\n', '\r'], " ")
            );
            std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(app.name.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nName[it]=Firefox Web\nGenericName=Web Browser\nComment=Browse the web\nExec=firefox %u\nIcon=firefox\nCategories=Network;WebBrowser;\nKeywords=internet;browser;\n";

    #[test]
    fn parses_application() {
        let raw = parse_desktop(FIREFOX).unwrap();
        let entry = to_app_entry("firefox.desktop", &raw).unwrap();
        assert_eq!(entry.name, "Firefox");
        assert_eq!(entry.section(), Section::Internet);
        assert!(!entry.terminal);
    }

    #[test]
    fn skips_non_applications() {
        let link = "[Desktop Entry]\nType=Link\nName=x\nURL=https://example.com\n";
        assert!(parse_desktop(link).is_none());
        let hidden = "[Desktop Entry]\nType=Application\nName=x\nExec=x\nNoDisplay=true\n";
        assert!(to_app_entry("x.desktop", &parse_desktop(hidden).unwrap()).is_none());
    }

    #[test]
    fn exec_field_codes_are_dropped() {
        assert_eq!(parse_exec("firefox %u"), vec!["firefox"]);
        assert_eq!(
            parse_exec("gimp --new-instance %F"),
            vec!["gimp", "--new-instance"]
        );
        assert_eq!(
            parse_exec("\"my app\" --flag=\"a b\""),
            vec!["my app", "--flag=a b"]
        );
        assert_eq!(parse_exec("sh -c \"printf 100%%\""), vec!["sh", "-c", "printf 100%"]);
    }

    #[test]
    fn hiding_writes_into_the_data_dir() {
        let path = hide_path("firefox.desktop");
        assert!(path.ends_with("applications/firefox.desktop"));
        assert_eq!(stem("org.mozilla.firefox.desktop"), "org.mozilla.firefox");
        assert_eq!("firefox_firefox_".split('_').next(), Some("firefox"));
    }

    #[test]
    fn search_ranks_prefix_first() {
        let apps = vec![
            AppEntry {
                id: "a.desktop".into(),
                name: "Text Editor".into(),
                generic_name: None,
                comment: None,
                exec: "a".into(),
                icon: None,
                categories: vec![],
                keywords: vec![],
                terminal: false,
                hidden: false,
                startup_wm_class: None,
            },
            AppEntry {
                id: "b.desktop".into(),
                name: "Firefox".into(),
                generic_name: Some("Web Browser".into()),
                comment: None,
                exec: "b".into(),
                icon: None,
                categories: vec![],
                keywords: vec!["internet".into()],
                terminal: false,
                hidden: false,
                startup_wm_class: None,
            },
        ];
        assert_eq!(search(&apps, "fir"), vec![1]);
        assert_eq!(search(&apps, "ffx"), vec![1]);
        assert!(search(&apps, "zzz").is_empty());
    }
}
