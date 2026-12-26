//! Non-recursive natural-sorted folder listing for supported reader files (R01).

use reader_core::natural_cmp;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

pub fn list_folder_entries(dir: &Path) -> Vec<FolderEntry> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for item in rd.flatten() {
        let path = item.path();
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let name = item.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            dirs.push(FolderEntry {
                name,
                path,
                is_dir: true,
                size: 0,
            });
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            e.eq_ignore_ascii_case("txt")
                || e.eq_ignore_ascii_case("epub")
                || e.eq_ignore_ascii_case("zip")
                || e.eq_ignore_ascii_case("7z")
        }) {
            files.push(FolderEntry {
                name,
                path,
                is_dir: false,
                size: meta.len(),
            });
        }
    }

    dirs.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    files.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    dirs.extend(files);
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_txt_epub_and_zip_naturally_sorted_and_non_recursive() {
        let dir = std::env::temp_dir().join(format!("k-viewer-folder-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).expect("mkdir");
        fs::write(dir.join("10화.txt"), b"10").expect("w");
        fs::write(dir.join("2화.txt"), b"2").expect("w");
        fs::write(dir.join("3권.epub"), b"e").expect("w");
        fs::write(dir.join("5권.zip"), b"z").expect("w");
        fs::write(dir.join("6권.7z"), b"7").expect("w");
        fs::write(dir.join("ignore.log"), b"x").expect("w");
        fs::write(dir.join("sub").join("deep.txt"), b"d").expect("w");

        let entries = list_folder_entries(&dir);
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "sub",
                "2화.txt",
                "3권.epub",
                "5권.zip",
                "6권.7z",
                "10화.txt"
            ]
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
