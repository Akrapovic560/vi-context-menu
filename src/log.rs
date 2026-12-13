//! Journal dans %APPDATA%\mod_menu_vi\menu.log, pour comprendre les problemes.
use std::io::Write;
use std::path::PathBuf;

pub fn folder() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let folder = base.join(crate::product::FOLDER);
    let _ = std::fs::create_dir_all(&folder);
    folder
}

pub fn write(message: &str) {
    let path = folder().join("menu.log");
    // Au-dela de 200 ko, on repart de zero.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 200_000) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(file, "{time} {message}");
    }
}
