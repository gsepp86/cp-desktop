//! Find a font that looks like Segoe UI Variable: Inter if it is installed
//! (metrically close, open source), then Selawik (Microsoft's metric-compatible
//! Segoe substitute), then whatever sans the distribution ships.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FontPick {
    pub path: PathBuf,
    pub family: String,
}

/// Families in order of preference; a match scores by position in this list.
const PREFERRED: [&str; 10] = [
    "Inter",
    "Selawik",
    "Segoe UI",
    "SF Pro",
    "Noto Sans Display",
    "Noto Sans",
    "Cantarell",
    "Ubuntu",
    "DejaVu Sans",
    "Liberation Sans",
];

pub fn discover(preferred: &str) -> Option<FontPick> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(xdg).join("fonts"));
    } else {
        roots.push(crate::home_dir().join(".local/share/fonts"));
    }
    roots.push(crate::home_dir().join(".fonts"));
    roots.push(PathBuf::from("/usr/local/share/fonts"));
    roots.push(PathBuf::from("/usr/share/fonts"));
    roots.push(PathBuf::from("/usr/share/fonts/truetype"));
    for root in &roots {
        walk(root, &mut files, 0);
    }
    if files.is_empty() {
        return None;
    }

    let preferred = preferred.trim().to_lowercase();
    let mut best: Option<(i32, FontPick)> = None;
    for path in files {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let family = family_of(&stem);
        let mut score = 0;
        if !preferred.is_empty() && family.to_lowercase().contains(&preferred) {
            score += 500;
        }
        if let Some(index) = PREFERRED
            .iter()
            .position(|name| family.eq_ignore_ascii_case(name))
        {
            score += 200 - index as i32 * 10;
        } else if PREFERRED
            .iter()
            .any(|name| family.to_lowercase().starts_with(&name.to_lowercase()))
        {
            score += 120;
        }
        let lower = stem.to_lowercase();
        if lower.contains("regular") || lower.contains("book") || lower.contains("roman") {
            score += 40;
        }
        for bad in ["bold", "italic", "oblique", "light", "thin", "black", "mono", "condensed"] {
            if lower.contains(bad) {
                score -= 60;
            }
        }
        if path.extension().map(|e| e == "ttf").unwrap_or(false) {
            score += 5;
        }
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((
                score,
                FontPick {
                    path,
                    family,
                },
            ));
        }
    }
    best.map(|(_, pick)| pick)
}

/// `Inter-Regular` → `Inter`, `NotoSansDisplay-SemiBold` → `NotoSansDisplay`.
fn family_of(stem: &str) -> String {
    let mut name = stem.to_string();
    for separator in ['-', '_'] {
        if let Some((head, _)) = name.split_once(separator) {
            if !head.is_empty() && head.chars().any(|c| c.is_alphabetic()) {
                name = head.to_string();
            }
        }
    }
    // Camel-case families read better with spaces for the settings label.
    let mut out = String::with_capacity(name.len() + 4);
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_uppercase() && previous_lower {
            out.push(' ');
        }
        previous_lower = c.is_lowercase() || c.is_numeric();
        out.push(c);
    }
    out.replace("Noto Sans", "Noto Sans")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out, depth + 1);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("ttf") | Some("otf") | Some("ttc")
        ) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_names_are_humanised() {
        assert_eq!(family_of("Inter-Regular"), "Inter");
        assert_eq!(family_of("NotoSansDisplay-SemiBold"), "Noto Sans Display");
        assert_eq!(family_of("DejaVuSans"), "Deja Vu Sans");
    }
}
