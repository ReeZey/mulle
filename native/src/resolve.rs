//! Windows-style file lookup for the 1997 Lingo, the native twin of
//! `tools/serve.py`: case-insensitive path components, `.cst`/`.cct`→`.cxt`
//! and `.dir`/`.dcr`→`.dxr` fallbacks, and a basename search in the game's
//! `Movies/`, `Data/` and `Plugins/` folders (DirPlayer asks for linked casts
//! next to the movie, e.g. `Movies/data.cct`).
//!
//! On a 3DS the SD card's FAT driver is case-insensitive already, but the
//! extension fallbacks and the folder search are still needed.

use std::path::{Component, Path, PathBuf};

const SEARCH_DIRS: [&str; 3] = ["Movies", "Data", "Plugins"];

fn fallback_exts(ext: &str) -> &'static [&'static str] {
    match ext {
        "cst" => &["cxt"],
        "cxt" => &["cst"],
        "cct" => &["cxt", "cst"],
        "dir" => &["dxr"],
        "dxr" => &["dir"],
        "dcr" => &["dxr", "dir"],
        "" => &["dxr", "dir", "cxt", "cst"],
        _ => &[],
    }
}

fn ci_child(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(name);
    if exact.exists() {
        return Some(exact);
    }
    let low = name.to_lowercase();
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().to_lowercase() == low)
        .map(|e| e.path())
}

fn resolve_in(root: &Path, parts: &[String]) -> Option<PathBuf> {
    let mut cur = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        let mut next = ci_child(&cur, part);
        if next.is_none() && last {
            let p = Path::new(part);
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let ext = p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            next = fallback_exts(&ext)
                .iter()
                .find_map(|alt| ci_child(&cur, &format!("{stem}.{alt}")));
        }
        cur = next?;
    }
    Some(cur)
}

pub struct GameFiles {
    pub root: PathBuf,
}

impl GameFiles {
    pub fn resolve(&self, asked: &Path) -> Option<PathBuf> {
        if asked.is_file() {
            return Some(asked.to_path_buf());
        }
        // Lingo builds Windows paths: treat `\` as a separator too.
        let asked_str = asked.to_string_lossy().replace('\\', "/");
        let asked = Path::new(&asked_str);
        let rel = asked.strip_prefix(&self.root).ok()?;
        let parts: Vec<String> = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().to_string()),
                _ => None,
            })
            .collect();
        if parts.is_empty() {
            return None;
        }
        if let Some(hit) = resolve_in(&self.root, &parts) {
            return Some(hit);
        }
        let name = parts.last().unwrap().clone();
        SEARCH_DIRS
            .iter()
            .find_map(|d| resolve_in(&self.root.join(d), std::slice::from_ref(&name)))
    }
}
