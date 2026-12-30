//! Finding an app's identity and the files it left behind.
use std::fs;
use std::path::{Path, PathBuf};

/// Folders under ~/Library that hold per-app data.
const DIRS: &[&str] = &[
    "Application Support", "Caches", "Preferences", "Logs", "Containers",
    "Saved Application State", "HTTPStorages", "WebKit", "LaunchAgents",
    "Application Scripts",
];
/// Only here is a bare app name (not a bundle ID) worth suggesting.
const NAME_DIRS: &[&str] = &["Application Support", "Caches", "Logs"];

pub struct App {
    pub path: PathBuf,
    pub name: String,
    pub id: String,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Match {
    /// Matched on bundle ID: reliable.
    Id,
    /// Matched on app name only: could belong to something else.
    Name,
}

pub fn read_app(path: &Path) -> Option<App> {
    let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let id = info.as_dictionary()?.get("CFBundleIdentifier")?.as_string()?;
    Some(App {
        name: path.file_stem()?.to_str()?.to_string(),
        id: id.to_string(),
        path: path.to_path_buf(),
    })
}

pub fn installed(dirs: &[PathBuf]) -> Vec<App> {
    let mut apps: Vec<App> = dirs
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "app"))
        .filter_map(|e| read_app(&e.path()))
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Reasons to never touch an app.
pub fn refusal(id: &str) -> Option<&'static str> {
    let valid = id.split('.').count() >= 2
        && id.split('.').all(|p| !p.is_empty())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    if !valid {
        Some("bundle ID looks invalid")
    } else if id.to_ascii_lowercase().starts_with("com.apple.") {
        Some("Apple apps are protected")
    } else {
        None
    }
}

/// `entry` belongs to `id` if it is the ID itself or the ID followed by a dot.
fn owned_by(entry: &str, id: &str) -> bool {
    let (entry, id) = (entry.to_ascii_lowercase(), id.to_ascii_lowercase());
    entry == id || entry.strip_prefix(&id).is_some_and(|r| r.starts_with('.'))
}

pub fn classify(dir: &str, entry: &str, app: &App, others: &[String]) -> Option<Match> {
    if owned_by(entry, &app.id) {
        // e.g. removing com.google.Chrome must not take com.google.Chrome.canary
        let claimed = others
            .iter()
            .any(|o| o.len() > app.id.len() && owned_by(o, &app.id) && owned_by(entry, o));
        return (!claimed).then_some(Match::Id);
    }
    (NAME_DIRS.contains(&dir) && entry.eq_ignore_ascii_case(&app.name)).then_some(Match::Name)
}

pub fn leftovers(library: &Path, app: &App, others: &[String]) -> Vec<(PathBuf, Match)> {
    let mut found = Vec::new();
    for dir in DIRS {
        let root = library.join(dir);
        // Never follow a redirected folder or a symlinked entry.
        if root.is_symlink() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            if e.file_type().map_or(true, |t| t.is_symlink()) {
                continue;
            }
            let file = e.file_name();
            if let Some(m) = file.to_str().and_then(|f| classify(dir, f, app, others)) {
                found.push((e.path(), m));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// Size in bytes, not following symlinks.
pub fn size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path).map_or(0, |d| d.flatten().map(|e| size(&e.path())).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chrome() -> App {
        App {
            path: "/Applications/Google Chrome.app".into(),
            name: "Google Chrome".into(),
            id: "com.google.Chrome".into(),
        }
    }

    #[test]
    fn matches_id_and_suffixes_only() {
        let a = chrome();
        for e in ["com.google.Chrome", "com.google.Chrome.plist"] {
            assert_eq!(classify("Preferences", e, &a, &[]), Some(Match::Id));
        }
        assert_eq!(classify("Preferences", "com.google.ChromeOther", &a, &[]), None);
    }

    #[test]
    fn leaves_sibling_apps_alone() {
        let others = vec!["com.google.Chrome.canary".to_string()];
        let entry = "com.google.Chrome.canary.plist";
        assert_eq!(classify("Preferences", entry, &chrome(), &others), None);
    }

    #[test]
    fn name_matches_are_limited() {
        let a = chrome();
        assert_eq!(classify("Caches", "Google Chrome", &a, &[]), Some(Match::Name));
        assert_eq!(classify("Preferences", "Google Chrome", &a, &[]), None);
    }

    #[test]
    fn refuses_apple_and_bad_ids() {
        for id in ["com.apple.Safari", "", "chrome", "a..b", "a./b"] {
            assert!(refusal(id).is_some(), "{id}");
        }
        assert!(refusal("com.google.Chrome").is_none());
    }
}
