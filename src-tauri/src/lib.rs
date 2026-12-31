use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

const MINECRAFT_VERSION_MANIFEST: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Serialize)]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    platform: &'static str,
}

#[derive(Deserialize)]
struct VersionManifest {
    versions: Vec<MinecraftVersion>,
}

#[derive(Serialize, Deserialize)]
struct MinecraftVersion {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "releaseTime")]
    release_time: String,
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

#[tauri::command]
async fn get_minecraft_versions() -> Result<Vec<MinecraftVersion>, String> {
    let response = reqwest::get(MINECRAFT_VERSION_MANIFEST)
        .await
        .map_err(|e| format!("Nie udało się połączyć z serwerami Mojang: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "Serwer Mojang zwrócił błąd HTTP: {}",
            response.status()
        ));
    }

    let manifest = response
        .json::<VersionManifest>()
        .await
        .map_err(|e| format!("Nie udało się odczytać listy wersji Minecrafta: {e}"))?;

    Ok(manifest.versions)
}

fn dirs_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_instances_dir,
            get_minecraft_versions
        ])
        .run(tauri::generate_context!())
        .expect("Błąd podczas uruchamiania SUS Launcher");
}
