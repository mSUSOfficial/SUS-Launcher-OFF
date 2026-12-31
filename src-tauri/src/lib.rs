use serde::Serialize;
use std::{fs, path::PathBuf};

#[derive(Serialize)]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    platform: &'static str,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "SUS Launcher",
        version: env!("CARGO_PKG_VERSION"),
        platform: "Windows",
    }
}

#[tauri::command]
fn get_instances_dir() -> Result<String, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?;
    let path = base.join("SUS Launcher").join("instances");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

fn dirs_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_info, get_instances_dir])
        .run(tauri::generate_context!())
        .expect("Błąd podczas uruchamiania SUS Launcher");
}