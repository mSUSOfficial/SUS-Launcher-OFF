use serde::{Deserialize, Serialize};
use std::{fs, io::Cursor, path::PathBuf, process::Command};

 
const MICROSOFT_CLIENT_ID: &str = "00000000402b5328";
const MICROSOFT_DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

#[derive(Serialize, Deserialize, Clone)]
struct MinecraftAccount {
    id: String,
    username: String,
    uuid: String,
}

#[derive(Serialize)]
struct DeviceLogin {
    device_code: String,
    user_code: String,
    verification_uri: String,
    message: String,
    expires_in: u64,
    interval: u64,
}

fn accounts_file() -> Result<PathBuf, String> {
    let path = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("accounts.json");
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    Ok(path)
}

fn read_accounts() -> Result<Vec<MinecraftAccount>, String> {
    let path = accounts_file()?;
    if !path.exists() { return Ok(Vec::new()); }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Nie można odczytać listy kont: {e}"))
}

fn save_accounts(accounts: &[MinecraftAccount]) -> Result<(), String> {
    let path = accounts_file()?;
    let bytes = serde_json::to_vec_pretty(accounts).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| format!("Nie można zapisać listy kont: {e}"))
}

#[tauri::command]
fn get_minecraft_accounts() -> Result<Vec<MinecraftAccount>, String> { read_accounts() }

struct MinecraftSession { username: String, uuid: String, access_token: String }

async fn refresh_minecraft_session(account_id: &str) -> Result<MinecraftSession, String> {
    let entry = keyring::Entry::new("SUS Launcher Microsoft", account_id)
        .map_err(|e| format!("Nie można odczytać bezpiecznej sesji konta: {e}"))?;
    let refresh_token = entry.get_password()
        .map_err(|_| "Sesja Microsoft wygasła lub nie istnieje. Zaloguj konto ponownie.".to_string())?;
    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build().map_err(|e| e.to_string())?;
    let token_response = client.post(MICROSOFT_TOKEN_URL).form(&[
        ("client_id", MICROSOFT_CLIENT_ID),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.as_str()),
        ("scope", "XboxLive.signin offline_access"),
    ]).send().await.map_err(|e| format!("Odświeżanie konta Microsoft nie powiodło się: {e}"))?;
    let token_status = token_response.status();
    let token: serde_json::Value = token_response.json().await.map_err(|e| e.to_string())?;
    if !token_status.is_success() {
        return Err("Nie można odświeżyć sesji Microsoft. Usuń konto i zaloguj je ponownie.".into());
    }
    let microsoft_access = token["access_token"].as_str().ok_or("Brak tokenu Microsoft")?;
    if let Some(rotated) = token["refresh_token"].as_str() { let _ = entry.set_password(rotated); }

    let xbl_body = serde_json::json!({
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={microsoft_access}") },
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"
    });
    let xbl: serde_json::Value = client.post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&xbl_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| format!("Xbox Live: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let xbl_token = xbl["Token"].as_str().ok_or("Brak tokenu Xbox Live")?;
    let user_hash = xbl.pointer("/DisplayClaims/xui/0/uhs").and_then(|v| v.as_str()).ok_or("Brak identyfikatora Xbox")?;
    let xsts_body = serde_json::json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"
    });
    let xsts_response = client.post("https://xsts.auth.xboxlive.com/xsts/authorize").json(&xsts_body)
        .send().await.map_err(|e| e.to_string())?;
    let xsts_status = xsts_response.status();
    let xsts: serde_json::Value = xsts_response.json().await.map_err(|e| e.to_string())?;
    if !xsts_status.is_success() { return Err(format!("Xbox XSTS odrzucił konto (kod {}).", xsts["XErr"].as_u64().unwrap_or(0))); }
    let xsts_token = xsts["Token"].as_str().ok_or("Brak tokenu XSTS")?;
    let mc_body = serde_json::json!({ "identityToken": format!("XBL3.0 x={user_hash};{xsts_token}") });
    let mc: serde_json::Value = client.post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&mc_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| format!("Minecraft auth: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let access_token = mc["access_token"].as_str().ok_or("Brak tokenu Minecraft")?.to_string();
    let profile: serde_json::Value = client.get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&access_token).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|_| "Konto nie ma profilu Minecraft Java Edition.".to_string())?
        .json().await.map_err(|e| e.to_string())?;
    Ok(MinecraftSession {
        username: profile["name"].as_str().ok_or("Brak nazwy gracza")?.to_string(),
        uuid: profile["id"].as_str().ok_or("Brak UUID gracza")?.to_string(),
        access_token,
    })
}

#[tauri::command]
async fn begin_microsoft_login() -> Result<DeviceLogin, String> {
    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build().map_err(|e| e.to_string())?;
    let response = client.post(MICROSOFT_DEVICE_CODE_URL)
        .form(&[("client_id", MICROSOFT_CLIENT_ID), ("scope", "XboxLive.signin offline_access")])
        .send().await.map_err(|e| format!("Nie udało się rozpocząć logowania Microsoft: {e}"))?
        .error_for_status().map_err(|e| format!("Microsoft odrzucił logowanie: {e}"))?;
    let value: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(DeviceLogin {
        device_code: value["device_code"].as_str().ok_or("Brak device_code")?.to_string(),
        user_code: value["user_code"].as_str().ok_or("Brak kodu logowania")?.to_string(),
        verification_uri: value["verification_uri"].as_str().unwrap_or("https://microsoft.com/devicelogin").to_string(),
        message: value["message"].as_str().unwrap_or("Otwórz stronę logowania Microsoft i wpisz kod.").to_string(),
        expires_in: value["expires_in"].as_u64().unwrap_or(900),
        interval: value["interval"].as_u64().unwrap_or(5),
    })
}

#[tauri::command]
async fn finish_microsoft_login(device_code: String, interval: u64, expires_in: u64) -> Result<MinecraftAccount, String> {
    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build().map_err(|e| e.to_string())?;
    let started = std::time::Instant::now();
    let mut refresh_token = String::new();
    let mut microsoft_access = String::new();
    loop {
        if started.elapsed().as_secs() > expires_in { return Err("Kod logowania wygasł. Rozpocznij logowanie ponownie.".into()); }
        tokio::time::sleep(std::time::Duration::from_secs(interval.max(2))).await;
        let response = client.post(MICROSOFT_TOKEN_URL)
            .form(&[
                ("client_id", MICROSOFT_CLIENT_ID),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", device_code.as_str()),
            ]).send().await.map_err(|e| format!("Błąd połączenia z Microsoft: {e}"))?;
        let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
        if let Some(token) = body["access_token"].as_str() {
            microsoft_access = token.to_string();
            refresh_token = body["refresh_token"].as_str().unwrap_or("").to_string();
            break;
        }
        match body["error"].as_str().unwrap_or("") {
            "authorization_pending" => continue,
            "slow_down" => tokio::time::sleep(std::time::Duration::from_secs(5)).await,
            "authorization_declined" => return Err("Logowanie zostało anulowane.".into()),
            "expired_token" => return Err("Kod logowania wygasł. Rozpocznij ponownie.".into()),
            other => return Err(format!("Logowanie Microsoft nie powiodło się: {other} — {}", body["error_description"].as_str().unwrap_or(""))),
        }
    }

    let xbl_body = serde_json::json!({
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={microsoft_access}") },
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"
    });
    let xbl: serde_json::Value = client.post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&xbl_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| format!("Xbox Live: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let xbl_token = xbl["Token"].as_str().ok_or("Xbox Live nie zwrócił tokenu")?;
    let user_hash = xbl.pointer("/DisplayClaims/xui/0/uhs").and_then(|v| v.as_str()).ok_or("Xbox Live nie zwrócił identyfikatora użytkownika")?;

    let xsts_body = serde_json::json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"
    });
    let xsts_response = client.post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&xsts_body).send().await.map_err(|e| e.to_string())?;
    let xsts_status = xsts_response.status();
    let xsts: serde_json::Value = xsts_response.json().await.map_err(|e| e.to_string())?;
    if !xsts_status.is_success() {
        let code = xsts["XErr"].as_u64().unwrap_or(0);
        return Err(format!("Xbox nie zezwolił na logowanie (kod {code}). Sprawdź ustawienia konta Xbox i ograniczenia rodzinne."));
    }
    let xsts_token = xsts["Token"].as_str().ok_or("Brak tokenu XSTS")?;
    let mc_body = serde_json::json!({ "identityToken": format!("XBL3.0 x={user_hash};{xsts_token}") });
    let mc: serde_json::Value = client.post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&mc_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| format!("Logowanie Minecraft: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let mc_token = mc["access_token"].as_str().ok_or("Minecraft nie zwrócił tokenu")?;
    let ownership = client.get("https://api.minecraftservices.com/entitlements/mcstore")
        .bearer_auth(mc_token).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|_| "To konto Microsoft nie ma uprawnień do Minecraft: Java Edition.".to_string())?
        .json::<serde_json::Value>().await.map_err(|e| e.to_string())?;
    if ownership.get("items").and_then(|v| v.as_array()).map(|v| v.is_empty()).unwrap_or(true) {
        return Err("To konto nie ma licencji Minecraft: Java Edition.".into());
    }
    let profile: serde_json::Value = client.get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(mc_token).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|_| "Konto nie ma dostępnego profilu Minecraft Java Edition.".to_string())?
        .json().await.map_err(|e| e.to_string())?;
    let account = MinecraftAccount {
        id: profile["id"].as_str().ok_or("Brak UUID profilu Minecraft")?.to_string(),
        username: profile["name"].as_str().ok_or("Brak nazwy profilu Minecraft")?.to_string(),
        uuid: profile["id"].as_str().ok_or("Brak UUID profilu Minecraft")?.to_string(),
    };

    // Refresh tokens are stored in Windows Credential Manager, not in the JSON account list.
    let entry = keyring::Entry::new("SUS Launcher Microsoft", &account.id).map_err(|e| format!("Nie można utworzyć bezpiecznego wpisu konta: {e}"))?;
    entry.set_password(&refresh_token).map_err(|e| format!("Nie można bezpiecznie zapisać sesji konta: {e}"))?;
    let mut accounts = read_accounts()?;
    accounts.retain(|a| a.id != account.id);
    accounts.push(account.clone());
    save_accounts(&accounts)?;
    Ok(account)
}

#[tauri::command]
fn remove_minecraft_account(account_id: String) -> Result<String, String> {
    let mut accounts = read_accounts()?;
    let before = accounts.len();
    accounts.retain(|a| a.id != account_id);
    if accounts.len() == before { return Err("Nie znaleziono takiego konta.".into()); }
    if let Ok(entry) = keyring::Entry::new("SUS Launcher Microsoft", &account_id) { let _ = entry.delete_credential(); }
    save_accounts(&accounts)?;
    Ok("Usunięto konto z launchera.".into())
}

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

#[derive(Serialize)]
struct JavaStatus {
    found: bool,
    executable: Option<String>,
    source: Option<String>,
    version: Option<String>,
}

#[tauri::command]
fn detect_java() -> JavaStatus {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        candidates.push((PathBuf::from(home).join("bin").join("java.exe"), "JAVA_HOME".into()));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&path) {
            candidates.push((entry.join("java.exe"), "PATH".into()));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(local).join("Programs");
        for vendor in ["Eclipse Adoptium", "Microsoft", "Zulu"] {
            let dir = root.join(vendor);
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    candidates.push((entry.path().join("bin").join("java.exe"), vendor.into()));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (path, source) in candidates {
        if !seen.insert(path.clone()) || !path.is_file() { continue; }
        if let Ok(output) = Command::new(&path).arg("-version").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stderr);
                let text = if text.trim().is_empty() { String::from_utf8_lossy(&output.stdout) } else { text };
                let version = text.lines().next().unwrap_or("").trim().to_string();
                return JavaStatus {
                    found: true,
                    executable: Some(path.to_string_lossy().to_string()),
                    source: Some(source),
                    version: if version.is_empty() { None } else { Some(version) },
                };
            }
        }
    }
    JavaStatus { found: false, executable: None, source: None, version: None }
}


#[tauri::command]
fn import_addon(profile_name: String, addon_type: String, source_path: String) -> Result<String, String> {
    let folder = match addon_type.as_str() {
        "mods" => "mods",
        "shaderpacks" => "shaderpacks",
        "resourcepacks" => "resourcepacks",
        _ => return Err("Nieprawidłowy typ dodatku".into()),
    };
    let source = PathBuf::from(&source_path);
    if !source.is_file() { return Err("Wybrany plik nie istnieje".into()); }
    let extension = source.extension().and_then(|v| v.to_str()).unwrap_or("").to_ascii_lowercase();
    let valid = match folder {
        "mods" => extension == "jar",
        "shaderpacks" | "resourcepacks" => extension == "zip",
        _ => false,
    };
    if !valid {
        return Err(match folder {
            "mods" => "Mody muszą być plikami .jar".into(),
            "shaderpacks" | "resourcepacks" => "Paczki muszą być plikami .zip".into(),
            _ => "Nieobsługiwany format".into(),
        });
    }
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    let mut target_profile = None;
    for entry in fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { target_profile = Some(path); break; }
            }
        }
    }
    let target_profile = target_profile.ok_or("Nie znaleziono wybranej instalacji")?;
    let file_name = source.file_name().ok_or("Nieprawidłowa nazwa pliku")?;
    let target_dir = target_profile.join(folder);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let target = target_dir.join(file_name);
    if target.exists() { return Err("Ten plik jest już dodany do instalacji".into()); }
    fs::copy(&source, &target).map_err(|e| format!("Nie udało się skopiować pliku: {e}"))?;
    Ok(format!("Dodano {} do instalacji „{}”.", file_name.to_string_lossy(), profile_name))
}


#[derive(Serialize)]
struct AddonEntry {
    name: String,
    kind: String,
    size: u64,
}

#[tauri::command]
fn get_profile_addons(profile_name: String) -> Result<Vec<AddonEntry>, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    let mut profile_dir = None;
    for entry in fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { profile_dir = Some(path); break; }
            }
        }
    }
    let profile_dir = profile_dir.ok_or("Nie znaleziono wybranej instalacji")?;
    let mut result = Vec::new();
    for (folder, kind) in [("mods", "Mod"), ("shaderpacks", "Shaderpack"), ("resourcepacks", "Resource pack")] {
        let dir = profile_dir.join(folder);
        if !dir.exists() { continue; }
        for entry in fs::read_dir(dir).map_err(|e| format!("Nie można odczytać dodatków: {e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.path().is_file() { continue; }
            let metadata = entry.metadata().map_err(|e| e.to_string())?;
            result.push(AddonEntry {
                name: entry.file_name().to_string_lossy().to_string(),
                kind: kind.to_string(),
                size: metadata.len(),
            });
        }
    }
    result.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(result)
}

#[tauri::command]
fn remove_profile_addon(profile_name: String, addon_name: String) -> Result<String, String> {
    if addon_name.is_empty() || addon_name.contains('/') || addon_name.contains('\\') || addon_name == "." || addon_name == ".." {
        return Err("Nieprawidłowa nazwa dodatku".into());
    }
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    let mut profile_dir = None;
    for entry in fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { profile_dir = Some(path); break; }
            }
        }
    }
    let profile_dir = profile_dir.ok_or("Nie znaleziono wybranej instalacji")?;
    for folder in ["mods", "shaderpacks", "resourcepacks"] {
        let candidate = profile_dir.join(folder).join(&addon_name);
        if candidate.is_file() {
            fs::remove_file(&candidate).map_err(|e| format!("Nie udało się usunąć dodatku: {e}"))?;
            return Ok(format!("Usunięto dodatek: {addon_name}"));
        }
    }
    Err("Nie znaleziono takiego dodatku w wybranej instalacji".into())
}


#[tauri::command]
fn delete_profile(profile_name: String) -> Result<String, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    if !base.exists() { return Err("Nie znaleziono katalogu instalacji".into()); }
    let mut target = None;
    for entry in fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { target = Some(path); break; }
            }
        }
    }
    let target = target.ok_or("Nie znaleziono wybranej instalacji")?;
    if !target.starts_with(&base) { return Err("Nieprawidłowa ścieżka instalacji".into()); }
    fs::remove_dir_all(&target).map_err(|e| format!("Nie udało się usunąć instalacji: {e}"))?;
    Ok(format!("Usunięto instalację „{}”.", profile_name))
}


#[derive(Serialize)]
struct ForgeVersion {
    version: String,
    recommended: bool,
}

#[tauri::command]
async fn get_forge_versions(minecraft_version: String) -> Result<Vec<ForgeVersion>, String> {
    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build()
        .map_err(|e| e.to_string())?;
    let promotions: serde_json::Value = client
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .send().await.map_err(|e| format!("Nie udało się pobrać wersji Forge: {e}"))?
        .error_for_status().map_err(|e| format!("Serwer Forge zwrócił błąd: {e}"))?
        .json().await.map_err(|e| format!("Nieprawidłowa lista Forge: {e}"))?;
    let promos = promotions.get("promos").and_then(|v| v.as_object())
        .ok_or("Brak listy wydań Forge")?;
    let prefix = format!("{minecraft_version}-");
    let mut versions: Vec<ForgeVersion> = promos.iter().filter_map(|(key, value)| {
        let version = key.strip_prefix(&prefix)?;
        if !(key.ends_with("-recommended") || key.ends_with("-latest")) { return None; }
        Some(ForgeVersion {
            version: value.as_str()?.to_string(),
            recommended: key.ends_with("-recommended"),
        })
    }).collect();
    versions.sort_by(|a,b| b.recommended.cmp(&a.recommended).then_with(|| b.version.cmp(&a.version)));
    versions.dedup_by(|a,b| a.version == b.version);
    Ok(versions)
}

#[tauri::command]
async fn install_forge(profile_name: String, forge_version: String) -> Result<String, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    let mut profile_path = None;
    for entry in fs::read_dir(&base).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { profile_path = Some(path); break; }
            }
        }
    }
    let profile_path = profile_path.ok_or("Nie znaleziono instalacji")?;
    let bytes = fs::read(profile_path.join("profile.json")).map_err(|e| e.to_string())?;
    let mut profile: InstalledProfile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let mc_version = profile.version.clone();
    if mc_version.contains("-forge-") || profile.loader != "Vanilla" {
        return Err("Forge można dodać do profilu Vanilla. Utwórz nową instalację Vanilla dla tej wersji.".into());
    }
    if forge_version.is_empty() || !forge_version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("Nieprawidłowy numer wersji Forge".into());
    }
    let java = detect_java();
    let java_exe = java.executable.ok_or("Nie znaleziono Javy. Forge wymaga zainstalowanej Javy.")?;
    let installer_name = format!("forge-{mc_version}-{forge_version}-installer.jar");
    let installer_path = profile_path.join(&installer_name);
    let url = format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{mc_version}-{forge_version}/{installer_name}");
    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build().map_err(|e| e.to_string())?;
    download_to(&client, &url, &installer_path).await.map_err(|e| format!("Nie udało się pobrać instalatora Forge: {e}"))?;
    let output = Command::new(&java_exe).arg("-jar").arg(&installer_path)
        .arg("--installClient").arg(&profile_path).current_dir(&profile_path)
        .output().map_err(|e| format!("Nie udało się uruchomić instalatora Forge: {e}"))?;
    let _ = fs::remove_file(&installer_path);
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        let tail: String = details.chars().rev().take(1200).collect::<String>().chars().rev().collect();
        return Err(format!("Instalator Forge zakończył się błędem. {tail}"));
    }
    let forge_id = format!("{mc_version}-forge-{forge_version}");
    let forge_json = profile_path.join("versions").join(&forge_id).join(format!("{forge_id}.json"));
    if !forge_json.is_file() {
        return Err("Instalator zakończył się bez utworzenia profilu Forge. Sprawdź log instalatora.".into());
    }
    profile.version = forge_id.clone();
    profile.loader = "Forge".into();
    let updated = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    fs::write(profile_path.join("profile.json"), updated).map_err(|e| e.to_string())?;
    Ok(format!("Zainstalowano Forge {forge_version} dla Minecraft {mc_version}. Profil: {forge_id}"))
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

    let client = reqwest::Client::builder().user_agent("SUS-Launcher/0.1.0").build()
        .map_err(|e| format!("Nie można uruchomić klienta pobierania: {e}"))?;
    let manifest = client.get(MINECRAFT_VERSION_MANIFEST).send().await
        .map_err(|e| format!("Nie udało się pobrać manifestu Mojang: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd serwera Mojang: {e}"))?
        .json::<VersionManifest>().await
        .map_err(|e| format!("Nie udało się odczytać manifestu: {e}"))?;

    let version = manifest.versions.into_iter()
        .find(|v| v.id == safe_version)
        .ok_or("Nie znaleziono takiej wersji w oficjalnym manifeście Mojang")?;

    let metadata_response = client.get(&version.url).send().await
        .map_err(|e| format!("Nie udało się pobrać metadanych wersji: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd serwera Mojang: {e}"))?;
    let metadata_bytes = metadata_response.bytes().await
        .map_err(|e| format!("Nie udało się pobrać metadanych: {e}"))?;
    let metadata: serde_json::Value = serde_json::from_slice(&metadata_bytes)
        .map_err(|e| format!("Nieprawidłowe metadane wersji: {e}"))?;

    let version_dir = profile_dir.join("versions").join(&safe_version);
    let libraries_dir = profile_dir.join("libraries");
    let assets_dir = profile_dir.join("assets");
    fs::create_dir_all(&version_dir).map_err(|e| format!("Nie można utworzyć katalogu wersji: {e}"))?;
    for folder in ["mods", "resourcepacks", "shaderpacks", "saves", "screenshots"] {
        fs::create_dir_all(profile_dir.join(folder))
            .map_err(|e| format!("Nie można utworzyć katalogu {folder}: {e}"))?;
    }
    fs::create_dir_all(&libraries_dir).map_err(|e| format!("Nie można utworzyć katalogu bibliotek: {e}"))?;
    fs::create_dir_all(assets_dir.join("objects")).map_err(|e| format!("Nie można utworzyć katalogu assetów: {e}"))?;

    fs::write(version_dir.join(format!("{safe_version}.json")), &metadata_bytes)
        .map_err(|e| format!("Nie można zapisać metadanych wersji: {e}"))?;

    let client_url = metadata.pointer("/downloads/client/url").and_then(|v| v.as_str())
        .ok_or("Ta wersja nie udostępnia pliku klienta do pobrania")?;
    let jar_path = version_dir.join(format!("{safe_version}.jar"));
    download_to(&client, client_url, &jar_path).await
        .map_err(|e| format!("Nie udało się pobrać pliku gry: {e}"))?;

    // Pobierz biblioteki i rozpakuj natywne pliki dla Windows x64.
    let natives_dir = profile_dir.join("natives");
    fs::create_dir_all(&natives_dir).map_err(|e| format!("Nie można utworzyć katalogu natives: {e}"))?;
    let mut libraries_downloaded = 0usize;
    let mut natives_downloaded = 0usize;
    if let Some(libraries) = metadata.get("libraries").and_then(|v| v.as_array()) {
        for library in libraries {
            if !library_allowed_on_windows(library) { continue; }
            if let Some(artifact) = library.pointer("/downloads/artifact") {
                if let (Some(url), Some(path)) = (
                    artifact.get("url").and_then(|v| v.as_str()),
                    artifact.get("path").and_then(|v| v.as_str())
                ) {
                    if path.split('/').any(|part| part == "..") || path.starts_with('/') {
                        return Err("Metadane zawierają nieprawidłową ścieżkę biblioteki".into());
                    }
                    download_to(&client, url, &libraries_dir.join(path)).await
                        .map_err(|e| format!("Błąd pobierania biblioteki {path}: {e}"))?;
                    libraries_downloaded += 1;
                }
            }

            let native_key = library.pointer("/natives/windows").and_then(|v| v.as_str())
                .map(|v| v.replace("${arch}", "64"));
            if let Some(classifier_key) = native_key {
                if let Some(native) = library.pointer("/downloads/classifiers")
                    .and_then(|v| v.get(&classifier_key)) {
                    if let (Some(url), Some(path)) = (
                        native.get("url").and_then(|v| v.as_str()),
                        native.get("path").and_then(|v| v.as_str())
                    ) {
                        if path.split('/').any(|part| part == "..") || path.starts_with('/') {
                            return Err("Metadane zawierają nieprawidłową ścieżkę biblioteki natywnej".into());
                        }
                        let archive_path = libraries_dir.join(path);
                        download_to(&client, url, &archive_path).await
                            .map_err(|e| format!("Błąd pobierania biblioteki natywnej: {e}"))?;
                        let archive = fs::read(&archive_path)
                            .map_err(|e| format!("Nie można odczytać biblioteki natywnej: {e}"))?;
                        let mut zip = zip::ZipArchive::new(Cursor::new(archive))
                            .map_err(|e| format!("Nieprawidłowe archiwum natives: {e}"))?;
                        for index in 0..zip.len() {
                            let mut entry = zip.by_index(index)
                                .map_err(|e| format!("Nie można odczytać pliku natives: {e}"))?;
                            let Some(relative) = entry.enclosed_name().map(|p| p.to_path_buf()) else { continue };
                            if relative.components().any(|c| matches!(c, std::path::Component::ParentDir)) { continue; }
                            if relative.extension().and_then(|v| v.to_str()) == Some("dll") {
                                let target = natives_dir.join(relative.file_name().unwrap_or_default());
                                let mut output = fs::File::create(&target)
                                    .map_err(|e| format!("Nie można zapisać natives: {e}"))?;
                                std::io::copy(&mut entry, &mut output)
                                    .map_err(|e| format!("Nie można rozpakować natives: {e}"))?;
                                natives_downloaded += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    // Pobierz indeks assetów i wszystkie obiekty wskazane przez indeks.
    let mut assets_downloaded = 0usize;
    if let Some(asset_index) = metadata.get("assetIndex") {
        let index_url = asset_index.get("url").and_then(|v| v.as_str())
            .ok_or("Metadane nie zawierają adresu indeksu assetów")?;
        let index_id = asset_index.get("id").and_then(|v| v.as_str())
            .ok_or("Metadane nie zawierają identyfikatora indeksu assetów")?;
        let index_bytes = client.get(index_url).send().await
            .map_err(|e| format!("Nie udało się pobrać indeksu assetów: {e}"))?
            .error_for_status().map_err(|e| format!("Błąd indeksu assetów: {e}"))?
            .bytes().await.map_err(|e| format!("Nie udało się odczytać indeksu assetów: {e}"))?;
        let index: serde_json::Value = serde_json::from_slice(&index_bytes)
            .map_err(|e| format!("Nieprawidłowy indeks assetów: {e}"))?;
        fs::create_dir_all(assets_dir.join("indexes"))
            .map_err(|e| format!("Nie można utworzyć katalogu indeksów: {e}"))?;
        fs::write(assets_dir.join("indexes").join(format!("{index_id}.json")), &index_bytes)
            .map_err(|e| format!("Nie można zapisać indeksu assetów: {e}"))?;

        if let Some(objects) = index.get("objects").and_then(|v| v.as_object()) {
            for object in objects.values() {
                let Some(hash) = object.get("hash").and_then(|v| v.as_str()) else { continue };
                if hash.len() < 2 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Indeks assetów zawiera nieprawidłowy hash".into());
                }
                let object_path = assets_dir.join("objects").join(&hash[..2]).join(hash);
                if object_path.exists() { continue; }
                let object_url = format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash);
                download_to(&client, &object_url, &object_path).await
                    .map_err(|e| format!("Błąd pobierania assetu {hash}: {e}"))?;
                assets_downloaded += 1;
            }
        }
    }

    // Pobierz konfigurację logowania, jeśli dana wersja jej wymaga.
    if let Some(logging) = metadata.pointer("/logging/client") {
        if let (Some(url), Some(id)) = (
            logging.pointer("/file/url").and_then(|v| v.as_str()),
            logging.pointer("/file/id").and_then(|v| v.as_str())
        ) {
            if !id.contains('/') && !id.contains('\\') && id != "." && id != ".." {
                let logging_path = assets_dir.join("log_configs").join(id);
                download_to(&client, url, &logging_path).await
                    .map_err(|e| format!("Nie udało się pobrać konfiguracji logowania: {e}"))?;
            }
        }
    }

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

    Ok(format!(
        "Pobrano klienta, {libraries_downloaded} bibliotek, {natives_downloaded} plików natives i {assets_downloaded} assetów. Profil zapisano w: {}. Java i uruchamianie gry nie są jeszcze skonfigurowane.",
        profile_dir.display()
    ))
}

async fn download_to(client: &reqwest::Client, url: &str, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Nie można utworzyć katalogu: {e}"))?;
    }
    let response = client.get(url).send().await
        .map_err(|e| format!("Błąd połączenia: {e}"))?
        .error_for_status().map_err(|e| format!("Błąd HTTP: {e}"))?;
    let bytes = response.bytes().await.map_err(|e| format!("Błąd odczytu pobranych danych: {e}"))?;
    fs::write(path, bytes).map_err(|e| format!("Nie można zapisać pliku: {e}"))?;
    Ok(())
}

fn library_allowed_on_windows(library: &serde_json::Value) -> bool {
    let Some(rules) = library.get("rules").and_then(|v| v.as_array()) else { return true };
    let mut allowed = false;
    for rule in rules {
        let action = rule.get("action").and_then(|v| v.as_str()).unwrap_or("disallow");
        let os_name = rule.pointer("/os/name").and_then(|v| v.as_str());
        let os_matches = os_name.map(|name| name == "windows").unwrap_or(true);
        let arch_matches = rule.pointer("/os/arch").and_then(|v| v.as_str())
            .map(|arch| arch == std::env::consts::ARCH || (arch == "x86" && std::env::consts::ARCH == "x86"))
            .unwrap_or(true);
        if os_matches && arch_matches {
            allowed = action == "allow";
        }
    }
    allowed
}


fn find_profile_dir(profile_name: &str) -> Result<PathBuf, String> {
    let base = dirs_path().ok_or("Nie można znaleźć katalogu danych użytkownika")?
        .join("SUS Launcher").join("instances");
    for entry in fs::read_dir(&base).map_err(|e| format!("Nie można odczytać instalacji: {e}"))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if let Ok(bytes) = fs::read(path.join("profile.json")) {
            if let Ok(profile) = serde_json::from_slice::<InstalledProfile>(&bytes) {
                if profile.name == profile_name { return Ok(path); }
            }
        }
    }
    Err("Nie znaleziono wybranej instalacji".into())
}

fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    // Java's offline UUID uses nameUUIDFromBytes: UUID v3 with RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut hex = String::new();
    for b in bytes { hex.push_str(&format!("{b:02x}")); }
    format!("{}-{}-{}-{}-{}",
        &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn launch_arg_allowed(value: &serde_json::Value) -> bool {
    if value.is_string() { return true; }
    let Some(rules) = value.get("rules").and_then(|v| v.as_array()) else { return true };
    let mut allowed = false;
    for rule in rules {
        let action = rule.get("action").and_then(|v| v.as_str()).unwrap_or("disallow");
        let os_name = rule.pointer("/os/name").and_then(|v| v.as_str());
        let os_arch = rule.pointer("/os/arch").and_then(|v| v.as_str());
        let os_ok = os_name.map(|v| v == "windows").unwrap_or(true)
            && os_arch.map(|v| v == "x86_64" || v == "amd64" || v == "x86").unwrap_or(true);
        let features_ok = rule.get("features").and_then(|v| v.as_object()).map(|features| {
            features.iter().all(|(key, expected)| {
                let actual = match key.as_str() {
                    "is_demo_user" | "has_custom_resolution" | "has_quick_plays_support" | "is_quick_play_singleplayer" | "is_quick_play_multiplayer" | "is_quick_play_realms" => Some(false),
                    _ => None,
                };
                actual.map(|v| expected.as_bool() == Some(v)).unwrap_or(false)
            })
        }).unwrap_or(true);
        if os_ok && features_ok { allowed = action == "allow"; }
    }
    allowed
}

fn regexless_version_match(pattern: &str) -> bool {
    // Mojang currently uses simple version-prefix expressions for Windows rules.
    pattern.trim_start_matches('^').split('

#[tauri::command]
async fn launch_profile(profile_name: String, player_name: String, account_id: Option<String>) -> Result<String, String> {
    let (nick, uuid, access_token, user_type) = if let Some(id) = account_id {
        let account = read_accounts()?.into_iter().find(|a| a.id == id)
            .ok_or("Wybrane konto nie znajduje się na liście kont launchera.")?;
        let session = refresh_minecraft_session(&account.id).await?;
        (session.username, session.uuid, session.access_token, "msa".to_string())
    } else {
        let nick = player_name.trim();
        if nick.is_empty() || nick.len() > 16 || !nick.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("Nick offline musi mieć 1–16 znaków i zawierać tylko litery, cyfry lub _.".into());
        }
        (nick.to_string(), offline_uuid(nick), "0".to_string(), "legacy".to_string())
    };
    let profile_dir = find_profile_dir(&profile_name)?;
    let bytes = fs::read(profile_dir.join("profile.json")).map_err(|e| e.to_string())?;
    let profile: InstalledProfile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let version_dir = profile_dir.join("versions").join(&profile.version);
    let metadata_path = version_dir.join(format!("{}.json", profile.version));
    let metadata_bytes = fs::read(&metadata_path).map_err(|_| "Brakuje metadanych wersji. Usuń profil i zainstaluj go ponownie.".to_string())?;
    let mut metadata: serde_json::Value = serde_json::from_slice(&metadata_bytes).map_err(|e| format!("Nieprawidłowe metadane Minecrafta: {e}"))?;

    // Forge stores its own version JSON with inheritsFrom pointing to the base Minecraft version.
    if profile.loader == "Forge" {
        let parent_id = metadata.get("inheritsFrom").and_then(|v| v.as_str())
            .ok_or("Metadane Forge nie wskazują wersji bazowej Minecrafta")?.to_string();
        let parent_path = profile_dir.join("versions").join(&parent_id).join(format!("{parent_id}.json"));
        let parent_bytes = fs::read(&parent_path)
            .map_err(|_| format!("Brakuje metadanych bazowej wersji Minecrafta {parent_id}"))?;
        let parent: serde_json::Value = serde_json::from_slice(&parent_bytes)
            .map_err(|e| format!("Nieprawidłowe metadane bazowej wersji: {e}"))?;

        // Parent libraries first, then Forge libraries; keep both argument sets.
        let mut libraries = parent.get("libraries").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if let Some(extra) = metadata.get("libraries").and_then(|v| v.as_array()) {
            for item in extra {
                if !libraries.iter().any(|existing| existing == item) { libraries.push(item.clone()); }
            }
        }
        metadata["libraries"] = serde_json::Value::Array(libraries);

        for key in ["game", "jvm"] {
            let mut args = parent.pointer(&format!("/arguments/{key}"))
                .and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if let Some(extra) = metadata.pointer(&format!("/arguments/{key}")).and_then(|v| v.as_array()) {
                args.extend(extra.iter().cloned());
            }
            if !args.is_empty() {
                if metadata.get("arguments").is_none() || !metadata["arguments"].is_object() {
                    metadata["arguments"] = serde_json::json!({});
                }
                metadata["arguments"][key] = serde_json::Value::Array(args);
            }
        }
        if metadata.get("assetIndex").is_none() { metadata["assetIndex"] = parent["assetIndex"].clone(); }
        if metadata.get("assets").is_none() { metadata["assets"] = parent["assets"].clone(); }
        if metadata.get("mainClass").is_none() { metadata["mainClass"] = parent["mainClass"].clone(); }
    }
    let java = detect_java().executable.ok_or("Nie wykryto Javy. Zainstaluj odpowiednią wersję Javy i spróbuj ponownie.")?;
    let main_class = metadata.get("mainClass").and_then(|v| v.as_str()).ok_or("Metadane nie zawierają mainClass")?;
    let libraries_dir = profile_dir.join("libraries");
    let mut classpath = Vec::new();
    if let Some(libraries) = metadata.get("libraries").and_then(|v| v.as_array()) {
        for lib in libraries {
            if !library_allowed_on_windows(lib) { continue; }
            if let Some(path) = lib.pointer("/downloads/artifact/path").and_then(|v| v.as_str()) {
                if !path.split('/').any(|p| p == "..") {
                    let full = libraries_dir.join(path);
                    if !full.is_file() {
                        return Err(format!("Brakuje biblioteki wymaganej przez Minecraft/Forge: {path}. Spróbuj ponownie zainstalować profil."));
                    }
                    classpath.push(full.to_string_lossy().to_string());
                }
            }
        }
    }
    let client_jar = PathBuf::from(&profile.client_jar);
    if !client_jar.is_file() { return Err("Brakuje pliku klienta Minecrafta.".into()); }
    classpath.push(client_jar.to_string_lossy().to_string());
    let cp = classpath.join(";");
    let assets_root = profile_dir.join("assets");
    let asset_index = metadata.pointer("/assetIndex/id").and_then(|v| v.as_str()).unwrap_or(&profile.version);
    let mut command = Command::new(java);
    command.current_dir(&profile_dir);

    let substitutions = [
        ("${auth_player_name}", nick.clone()),
        ("${version_name}", profile.version.clone()),
        ("${game_directory}", profile_dir.to_string_lossy().to_string()),
        ("${assets_root}", assets_root.to_string_lossy().to_string()),
        ("${assets_index_name}", asset_index.to_string()),
        ("${auth_uuid}", uuid),
        ("${auth_access_token}", access_token),
        ("${auth_session}", "0".to_string()),
        ("${clientid}", "0".to_string()),
        ("${auth_xuid}", "0".to_string()),
        ("${user_type}", user_type),
        ("${user_properties}", "{}".to_string()),
        ("${resolution_width}", "854".to_string()),
        ("${resolution_height}", "480".to_string()),
        ("${version_type}", "release".to_string()),
        ("${natives_directory}", profile_dir.join("natives").to_string_lossy().to_string()),
        ("${library_directory}", libraries_dir.to_string_lossy().to_string()),
        ("${classpath}", cp.clone()),
        ("${classpath_separator}", ";".to_string()),
        ("${launcher_name}", "SUS Launcher".to_string()),
        ("${launcher_version}", env!("CARGO_PKG_VERSION").to_string()),
        ("${path}", metadata.pointer("/logging/client/file/id")
            .map(|v| assets_dir.join("log_configs").join(v.as_str().unwrap_or("")).to_string_lossy().to_string())
            .unwrap_or_default()),
    ];
    if let Some(args) = metadata.pointer("/arguments/jvm").and_then(|v| v.as_array()) {
        for arg in args {
            if !launch_arg_allowed(arg) { continue; }
            let values: Vec<String> = if let Some(s) = arg.as_str() {
                vec![s.to_string()]
            } else if let Some(arr) = arg.get("value").and_then(|v| v.as_array()) {
                arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
            } else if let Some(s) = arg.get("value").and_then(|v| v.as_str()) {
                vec![s.to_string()]
            } else { Vec::new() };
            for mut value in values {
                for (key, replacement) in &substitutions { value = value.replace(key, replacement); }
                command.arg(value);
            }
        }
    }
    command.arg("-Xmx2G")
        .arg(format!("-Djava.library.path={}", profile_dir.join("natives").display()))
        .arg("-cp").arg(cp)
        .arg(main_class);

    if let Some(args) = metadata.pointer("/arguments/game").and_then(|v| v.as_array()) {
        for arg in args {
            if !launch_arg_allowed(arg) { continue; }
            let values: Vec<String> = if let Some(s) = arg.as_str() {
                vec![s.to_string()]
            } else if let Some(arr) = arg.get("value").and_then(|v| v.as_array()) {
                arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
            } else if let Some(s) = arg.get("value").and_then(|v| v.as_str()) {
                vec![s.to_string()]
            } else { Vec::new() };
            for mut value in values {
                for (key, replacement) in &substitutions { value = value.replace(key, replacement); }
                command.arg(value);
            }
        }
    } else if let Some(args) = metadata.get("minecraftArguments").and_then(|v| v.as_str()) {
        for mut value in args.split_whitespace().map(str::to_string) {
            for (key, replacement) in &substitutions { value = value.replace(key, replacement); }
            command.arg(value);
        }
    } else {
        return Err("Nieobsługiwany format argumentów tej wersji Minecrafta.".into());
    }
    let child = command.spawn().map_err(|e| format!("Nie udało się uruchomić Minecrafta: {e}"))?;
    Ok(format!("Uruchomiono Minecraft {} jako {} (PID {}).", profile.version, nick, child.id()))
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
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_minecraft_accounts,
            begin_microsoft_login,
            finish_microsoft_login,
            remove_minecraft_account,
            detect_java,
            launch_profile,
            import_addon,
            get_profile_addons,
            remove_profile_addon,
            delete_profile,
            get_forge_versions,
            install_forge,
            get_instances_dir,
            get_installed_profiles,
            get_minecraft_versions,
            install_vanilla_profile
        ])
        .run(tauri::generate_context!())
        .expect("Błąd podczas uruchamiania SUS Launcher");
}
).next().map(|p| {
        let prefix = p.trim_end_matches(".*").trim_end_matches(".*");
        prefix.is_empty() || std::env::var("OS").map(|v| v.starts_with(prefix)).unwrap_or(false)
    }).unwrap_or(false)
}

#[tauri::command]
fn launch_profile(profile_name: String, player_name: String) -> Result<String, String> {
    let nick = player_name.trim();
    if nick.is_empty() || nick.len() > 16 || !nick.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Nick musi mieć 1–16 znaków i zawierać tylko litery, cyfry lub _.".into());
    }
    let profile_dir = find_profile_dir(&profile_name)?;
    let bytes = fs::read(profile_dir.join("profile.json")).map_err(|e| e.to_string())?;
    let profile: InstalledProfile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if profile.loader != "Vanilla" {
        return Err("Uruchamianie profili Forge nie jest jeszcze obsługiwane. Najpierw uruchamiamy stabilnie Vanilla.".into());
    }
    let version_dir = profile_dir.join("versions").join(&profile.version);
    let metadata_path = version_dir.join(format!("{}.json", profile.version));
    let metadata_bytes = fs::read(&metadata_path).map_err(|_| "Brakuje metadanych wersji. Usuń profil i zainstaluj go ponownie.".to_string())?;
    let metadata: serde_json::Value = serde_json::from_slice(&metadata_bytes).map_err(|e| format!("Nieprawidłowe metadane Minecrafta: {e}"))?;
    let java = detect_java().executable.ok_or("Nie wykryto Javy. Zainstaluj odpowiednią wersję Javy i spróbuj ponownie.")?;
    let main_class = metadata.get("mainClass").and_then(|v| v.as_str()).ok_or("Metadane nie zawierają mainClass")?;
    let libraries_dir = profile_dir.join("libraries");
    let mut classpath = Vec::new();
    if let Some(libraries) = metadata.get("libraries").and_then(|v| v.as_array()) {
        for lib in libraries {
            if !library_allowed_on_windows(lib) { continue; }
            if let Some(path) = lib.pointer("/downloads/artifact/path").and_then(|v| v.as_str()) {
                if !path.split('/').any(|p| p == "..") {
                    let full = libraries_dir.join(path);
                    if full.is_file() { classpath.push(full.to_string_lossy().to_string()); }
                }
            }
        }
    }
    let client_jar = PathBuf::from(&profile.client_jar);
    if !client_jar.is_file() { return Err("Brakuje pliku klienta Minecrafta.".into()); }
    classpath.push(client_jar.to_string_lossy().to_string());
    let cp = classpath.join(";");
    let assets_root = profile_dir.join("assets");
    let asset_index = metadata.pointer("/assetIndex/id").and_then(|v| v.as_str()).unwrap_or(&profile.version);
    let uuid = offline_uuid(nick);
    let mut command = Command::new(java);
    command.current_dir(&profile_dir)
        .arg("-Xmx2G")
        .arg(format!("-Djava.library.path={}", profile_dir.join("natives").display()))
        .arg("-cp").arg(cp)
        .arg(main_class);

    let substitutions = [
        ("${auth_player_name}", nick.to_string()),
        ("${version_name}", profile.version.clone()),
        ("${game_directory}", profile_dir.to_string_lossy().to_string()),
        ("${assets_root}", assets_root.to_string_lossy().to_string()),
        ("${assets_index_name}", asset_index.to_string()),
        ("${auth_uuid}", uuid),
        ("${auth_access_token}", "0".to_string()),
        ("${auth_session}", "0".to_string()),
        ("${clientid}", "0".to_string()),
        ("${auth_xuid}", "0".to_string()),
        ("${user_type}", "legacy".to_string()),
        ("${user_properties}", "{}".to_string()),
        ("${resolution_width}", "854".to_string()),
        ("${resolution_height}", "480".to_string()),
        ("${version_type}", "release".to_string()),
    ];
    if let Some(args) = metadata.pointer("/arguments/game").and_then(|v| v.as_array()) {
        for arg in args {
            if !launch_arg_allowed(arg) { continue; }
            let values: Vec<String> = if let Some(s) = arg.as_str() {
                vec![s.to_string()]
            } else if let Some(arr) = arg.get("value").and_then(|v| v.as_array()) {
                arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
            } else if let Some(s) = arg.get("value").and_then(|v| v.as_str()) {
                vec![s.to_string()]
            } else { Vec::new() };
            for mut value in values {
                for (key, replacement) in &substitutions { value = value.replace(key, replacement); }
                command.arg(value);
            }
        }
    } else if let Some(args) = metadata.get("minecraftArguments").and_then(|v| v.as_str()) {
        for mut value in args.split_whitespace().map(str::to_string) {
            for (key, replacement) in &substitutions { value = value.replace(key, replacement); }
            command.arg(value);
        }
    } else {
        return Err("Nieobsługiwany format argumentów tej wersji Minecrafta.".into());
    }
    let child = command.spawn().map_err(|e| format!("Nie udało się uruchomić Minecrafta: {e}"))?;
    Ok(format!("Uruchomiono Minecraft {} jako {} (tryb offline, PID {}). Logowanie Microsoft nie jest jeszcze dostępne.", profile.version, nick, child.id()))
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
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            detect_java,
            launch_profile,
            import_addon,
            get_profile_addons,
            remove_profile_addon,
            delete_profile,
            get_forge_versions,
            install_forge,
            get_instances_dir,
            get_installed_profiles,
            get_minecraft_versions,
            install_vanilla_profile
        ])
        .run(tauri::generate_context!())
        .expect("Błąd podczas uruchamiania SUS Launcher");
}
