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
    url: String,
}

#[derive(Deserialize)]
struct VersionDetails {
    downloads: VersionDownloads,
}

#[derive(Deserialize)]
struct VersionDownloads {
    client: ClientDownload,
}

#[derive(Deserialize)]
struct ClientDownload {
    url: String,
}

#[derive(Serialize, Deserialize)]
struct InstalledProfile {
    name: String,
    version: String,
    loader: String,
    created_at: String,
    client_jar: String,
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
fn get_installed_profiles() -> Result<Vec<InstalledProfile>, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    if !base.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))?;
    let mut profiles = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().join("profile.json");
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(path).map_err(|e| format!("Nie można odczytać profilu: {e}"))?;
        if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
            profiles.push(profile);
        }
    }
    profiles.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(profiles)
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

#[tauri::command]
async fn install_vanilla_profile(version_id: String, profile_name: String) -> Result<String, String> {
    let safe_version = safe_component(&version_id)
        .ok_or("Nieprawidłowy identyfikator wersji Minecrafta")?;
    let clean_name = profile_name.trim();
    if clean_name.is_empty() || clean_name.len() > 48 {
        return Err("Nazwa instalacji musi mieć od 1 do 48 znaków".into());
    }
    let folder_name = safe_component(clean_name)
        .ok_or("Nazwa instalacji zawiera niedozwolone znaki")?;

    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?;
    let profile_dir = base.join("SUS Launcher").join("instances").join(&folder_name);
    if profile_dir.exists() {
        return Err("Instalacja o takiej nazwie już istnieje. Wybierz inną nazwę.".into());
    }

    let client = reqwest::Client::new();
    let manifest = client.get(MINECRAFT_VERSION_MANIFEST).send().await
        .map_err(|e| format!("Nie udało się pobrać manifestu Mojang: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd serwera Mojang: {e}"))?
        .json::<VersionManifest>().await
        .map_err(|e| format!("Nie udało się odczytać manifestu: {e}"))?;

    let version = manifest.versions.into_iter()
        .find(|v| v.id == safe_version)
        .ok_or("Nie znaleziono takiej wersji w oficjalnym manifeście Mojang")?;

    let details = client.get(&version.url).send().await
        .map_err(|e| format!("Nie udało się pobrać danych wersji: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd serwera Mojang: {e}"))?
        .json::<VersionDetails>().await
        .map_err(|e| format!("Nie udało się odczytać danych wersji: {e}"))?;

    let version_dir = profile_dir.join("versions").join(&safe_version);
    fs::create_dir_all(&version_dir).map_err(|e| format!("Nie można utworzyć katalogu instalacji: {e}"))?;

    let metadata_path = version_dir.join(format!("{safe_version}.json"));
    let metadata_response = client.get(&version.url).send().await
        .map_err(|e| format!("Nie udało się pobrać metadanych wersji: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd serwera Mojang: {e}"))?;
    let metadata_bytes = metadata_response.bytes().await
        .map_err(|e| format!("Nie udało się pobrać metadanych: {e}"))?;
    fs::write(&metadata_path, &metadata_bytes)
        .map_err(|e| format!("Nie można zapisać metadanych wersji: {e}"))?;

    let jar_path = version_dir.join(format!("{safe_version}.jar"));
    let jar_response = client.get(&details.downloads.client.url).send().await
        .map_err(|e| format!("Nie udało się pobrać pliku gry: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd pobierania pliku gry: {e}"))?;
    let jar_bytes = jar_response.bytes().await
        .map_err(|e| format!("Nie udało się pobrać pliku gry: {e}"))?;
    fs::write(&jar_path, &jar_bytes)
        .map_err(|e| format!("Nie można zapisać pliku gry: {e}"))?;

    let profile = InstalledProfile {
        name: clean_name.to_string(),
        version: safe_version,
        loader: "Vanilla".into(),
        created_at: chrono_free_timestamp(),
        client_jar: jar_path.to_string_lossy().to_string(),
    };
    let profile_json = serde_json::to_vec_pretty(&profile)
        .map_err(|e| format!("Nie udało się przygotować profilu: {e}"))?;
    fs::write(profile_dir.join("profile.json"), profile_json)
        .map_err(|e| format!("Nie można zapisać profilu: {e}"))?;

    Ok(format!("Pobrano plik klienta i metadane. Profil zapisano w: {}", profile_dir.display()))
}

fn safe_component(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let cleaned: String = trimmed.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .collect();
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

fn chrono_free_timestamp() -> String {
    // ISO-like timestamp without an extra date/time dependency.
    format!("unix-{}", std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_secs())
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
            get_installed_profiles,
            get_minecraft_versions,
            install_vanilla_profile
        ])
        .run(tauri::generate_context!())
        .expect("Błąd podczas uruchamiania SUS Launcher");
}
