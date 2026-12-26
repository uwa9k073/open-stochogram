//! Persistence and ordering for the recent-projects list.

use std::fs;
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 10;

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("open-stochogram").join("recent.json"))
}

/// Loads recent paths from the user's config directory, dropping missing files.
pub(crate) fn load() -> Vec<PathBuf> {
    let Some(path) = config_path() else {
        return Vec::new();
    };
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = serde_json::from_slice::<Vec<String>>(&bytes)
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    paths.retain(|path| path.is_file());
    paths.truncate(MAX_RECENT);
    paths
}

pub(crate) fn save(paths: &[PathBuf]) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return;
    }
    let serialized: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&serialized) {
        let _ = fs::write(path, text);
    }
}

/// Moves `path` to the front, removing duplicates and keeping the list bounded.
pub(crate) fn remember_list(paths: &mut Vec<PathBuf>, path: &Path) {
    let path = path.to_path_buf();
    paths.retain(|candidate| candidate != &path);
    paths.insert(0, path);
    paths.truncate(MAX_RECENT);
}

/// Remembers a path and persists the updated list.
pub(crate) fn remember(paths: &mut Vec<PathBuf>, path: &Path) {
    remember_list(paths, path);
    save(paths);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remember_list_deduplicates_and_limits() {
        let mut paths = Vec::new();
        for index in 0..12 {
            remember_list(&mut paths, Path::new(&format!("/tmp/p{index}.stochogram")));
        }
        assert_eq!(paths.len(), MAX_RECENT);
        assert_eq!(paths[0], PathBuf::from("/tmp/p11.stochogram"));
        remember_list(&mut paths, Path::new("/tmp/p5.stochogram"));
        assert_eq!(paths[0], PathBuf::from("/tmp/p5.stochogram"));
        assert_eq!(paths.len(), MAX_RECENT);
        assert_eq!(
            paths
                .iter()
                .filter(|path| path.ends_with("p5.stochogram"))
                .count(),
            1
        );
    }
}
