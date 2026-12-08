//! Login Google (OAuth 2.0 + PKCE) dan akses `vault.djie` di appDataFolder Google Drive.
//!
//! Sama dengan versi Windows: client ID tipe iOS milik Djie Shell, redirect lewat skema URL
//! `com.googleusercontent.apps.<id>:/oauth2redirect`. Di Linux skema itu didaftarkan sebagai
//! `x-scheme-handler` (file .desktop), browser membuka Djie Shell dengan URL tersebut, lalu
//! GApplication meneruskannya ke instance yang sedang jalan (sinyal `open`).
//!
//! Refresh token disimpan di keyring desktop (Secret Service: GNOME Keyring / KWallet) lewat oo7;
//! bila keyring tidak tersedia, ke file 0600 di folder data app. Access token hanya di memori.

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use sha2::Digest;

use crate::{config, rt};

pub const CLIENT_ID: &str = "311371837872-fj25ea2esclbv4kt79beo4edjsutaig2.apps.googleusercontent.com";
const SCOPES: &str = "openid email profile https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/drive.file";
pub const VAULT_FILE: &str = "vault.djie";

pub fn scheme() -> String {
    CLIENT_ID.split('.').rev().collect::<Vec<_>>().join(".")
}

fn redirect() -> String {
    format!("{}:/oauth2redirect", scheme())
}

#[derive(Debug)]
pub enum GError {
    Cancelled,
    NotSignedIn,
    Other(String),
}

impl std::fmt::Display for GError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GError::Cancelled => write!(f, "{}", tr!("Login dibatalkan")),
            GError::NotSignedIn => write!(f, "{}", tr!("Sesi Google berakhir. Masuk lagi untuk melanjutkan sync.")),
            GError::Other(m) => write!(f, "{m}"),
        }
    }
}

fn other(e: impl std::fmt::Display) -> GError {
    GError::Other(e.to_string())
}

fn b64url(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn random(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    let _ = getrandom::fill(&mut v);
    v
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn dec(s: &str) -> String {
    let s = s.replace('+', " ");
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

fn query(url: &str) -> std::collections::HashMap<String, String> {
    url.split_once('?')
        .map(|(_, q)| q)
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (dec(k), dec(v))
        })
        .collect()
}

// ---- Pendaftaran skema URL ----

/// Daftarkan skema redirect ke Djie Shell (file .desktop pengguna + xdg-mime), tanpa hak admin.
pub fn register_scheme() {
    let exec = if config::in_flatpak() {
        format!("flatpak run {} %u", config::APP_ID)
    } else {
        let exe = std::env::var("APPIMAGE").ok().or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())).unwrap_or_else(|| "djie-shell".into());
        format!("\"{exe}\" %u")
    };
    let dir = config::home().join(".local/share/applications");
    let _ = std::fs::create_dir_all(&dir);
    let name = "com.djieshell.app-oauth.desktop";
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=Djie Shell\nExec={exec}\nNoDisplay=true\nTerminal=false\nMimeType=x-scheme-handler/{};\n",
        scheme()
    );
    let _ = std::fs::write(dir.join(name), body);
    let _ = std::process::Command::new("xdg-mime").args(["default", name, &format!("x-scheme-handler/{}", scheme())]).status();
    let _ = std::process::Command::new("update-desktop-database").arg(&dir).status();
}

// ---- Login ----

struct Pending {
    state: String,
    tx: tokio::sync::oneshot::Sender<String>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// URL redirect dari browser (lewat sinyal `open` GApplication). `true` = dipakai login.
pub fn handle_redirect(url: &str) -> bool {
    if !url.starts_with(&scheme()) {
        return false;
    }
    let q = query(url);
    if std::env::var_os("DJIE_DEBUG_OAUTH").is_some() {
        eprintln!("oauth redirect diterima (state cocok: {})", PENDING.with(|p| p.borrow().as_ref().is_some_and(|x| q.get("state") == Some(&x.state))));
    }
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if p.as_ref().is_some_and(|x| q.get("state") == Some(&x.state))
            && let Some(x) = p.take() {
                let _ = x.tx.send(url.to_string());
            }
    });
    true
}

pub struct Account {
    pub email: String,
}

/// Buka halaman login Google di browser dan tunggu redirect kembali ke app.
pub async fn sign_in(window: &gtk::Window) -> Result<Account, GError> {
    register_scheme();
    let verifier = b64url(&random(32));
    let challenge = b64url(&sha2::Sha256::digest(verifier.as_bytes()));
    let state = b64url(&random(16));
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?{}",
        form(&[
            ("client_id", CLIENT_ID),
            ("redirect_uri", &redirect()),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", &state),
        ])
    );
    let (tx, rx) = tokio::sync::oneshot::channel();
    PENDING.with(|p| *p.borrow_mut() = Some(Pending { state: state.clone(), tx }));
    gtk::UriLauncher::new(&url).launch(Some(window), gtk::gio::Cancellable::NONE, |_| {});
    let callback = rx.await.map_err(|_| GError::Cancelled)?;
    let q = query(&callback);
    if let Some(e) = q.get("error") {
        return Err(if e == "access_denied" { GError::Cancelled } else { GError::Other(tr!("Login gagal: {}", e)) });
    }
    let code = q.get("code").cloned().ok_or_else(|| GError::Other(tr!("Kode otorisasi tidak diterima")))?;
    let body = form(&[("code", &code), ("client_id", CLIENT_ID), ("redirect_uri", &redirect()), ("grant_type", "authorization_code"), ("code_verifier", &verifier)]);
    let json = rt::run(async move { post_form("https://oauth2.googleapis.com/token", body).await }).await?;
    let id_token = json["id_token"].as_str().unwrap_or("");
    let claims = id_token.split('.').nth(1).and_then(|p| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p.trim_end_matches('=')).ok()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let email = claims.as_ref().and_then(|c| c["email"].as_str()).map(str::to_string).ok_or_else(|| GError::Other(tr!("Tidak bisa membaca email akun Google")))?;
    if let Some(r) = json["refresh_token"].as_str() {
        store_refresh(r).await;
    }
    if let Some(a) = json["access_token"].as_str() {
        set_access(a, json["expires_in"].as_f64().unwrap_or(3600.0));
    }
    Ok(Account { email })
}

async fn post_form(url: &'static str, body: String) -> Result<serde_json::Value, GError> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map_err(other)?;
    let resp = client.post(url).header("Content-Type", "application/x-www-form-urlencoded").body(body).send().await.map_err(other)?;
    let status = resp.status();
    let text = resp.text().await.map_err(other)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(other)?;
    if !status.is_success() {
        if status.as_u16() == 400 && v["error"] == "invalid_grant" {
            return Err(GError::NotSignedIn);
        }
        return Err(GError::Other(format!("Google: {}", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or(status.as_str()))));
    }
    Ok(v)
}

// ---- Token ----

static ACCESS: Mutex<Option<(String, Instant)>> = Mutex::new(None);

fn set_access(token: &str, expires_in: f64) {
    if let Ok(mut a) = ACCESS.lock() {
        *a = Some((token.to_string(), Instant::now() + Duration::from_secs_f64((expires_in - 60.0).max(60.0))));
    }
}

/// Simpan refresh token di keyring (cadangan file 0600).
async fn store_refresh(token: &str) {
    crate::secrets::store("google-token", "Djie Shell — Google", token.as_bytes().to_vec()).await;
}

async fn load_refresh() -> Option<String> {
    crate::secrets::load("google-token").await.and_then(|b| String::from_utf8(b).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Lupakan login Google di perangkat ini.
pub async fn forget() {
    if let Ok(mut a) = ACCESS.lock() {
        *a = None;
    }
    crate::secrets::delete("google-token").await;
}

/// Alamat Google Drive; `DJIE_DRIVE_BASE` (hanya alamat lokal) untuk tes dengan scripts/mock-drive.py.
fn drive_base() -> String {
    match std::env::var("DJIE_DRIVE_BASE") {
        Ok(b) if b.starts_with("http://127.0.0.1:") => b,
        _ => "https://www.googleapis.com".into(),
    }
}

pub async fn access_token() -> Result<String, GError> {
    // Build debug saja: token tiruan untuk mock-drive ("tok-<email>")
    #[cfg(debug_assertions)]
    if let Ok(t) = std::env::var("DJIE_TEST_GOOGLE_TOKEN") {
        return Ok(t);
    }
    if let Some((t, exp)) = ACCESS.lock().ok().and_then(|a| a.clone())
        && Instant::now() < exp {
            return Ok(t);
        }
    let refresh = load_refresh().await.ok_or(GError::NotSignedIn)?;
    let body = form(&[("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", &refresh)]);
    let json = rt::run(async move { post_form("https://oauth2.googleapis.com/token", body).await }).await?;
    let token = json["access_token"].as_str().ok_or(GError::NotSignedIn)?.to_string();
    set_access(&token, json["expires_in"].as_f64().unwrap_or(3600.0));
    Ok(token)
}

// ---- Drive (appDataFolder) ----

async fn send(req: reqwest::RequestBuilder) -> Result<Vec<u8>, GError> {
    let resp = req.send().await.map_err(other)?;
    let status = resp.status();
    let data = resp.bytes().await.map_err(other)?.to_vec();
    if status.as_u16() == 401 {
        return Err(GError::NotSignedIn);
    }
    if !status.is_success() {
        let msg = String::from_utf8_lossy(&data);
        return Err(GError::Other(format!("Google Drive error {}: {}", status.as_u16(), msg.chars().take(200).collect::<String>())));
    }
    Ok(data)
}

fn http() -> Result<reqwest::Client, GError> {
    reqwest::Client::builder().timeout(Duration::from_secs(120)).build().map_err(other)
}

/// ID file vault.djie di Drive (terbaru), bila ada.
pub async fn find_vault() -> Result<Option<String>, GError> {
    let token = access_token().await?;
    rt::run(async move {
        let q = enc(&format!("name = '{VAULT_FILE}' and trashed = false"));
        let url = format!("{}/drive/v3/files?spaces=appDataFolder&q={q}&fields=files(id,name,modifiedTime)&orderBy=modifiedTime%20desc", drive_base());
        let data = send(http()?.get(url).bearer_auth(token)).await?;
        let v: serde_json::Value = serde_json::from_slice(&data).map_err(other)?;
        // Hanya file vault.djie (jaga-jaga bila daftar memuat file lain, mis. file Tim)
        Ok(v["files"].as_array().and_then(|a| a.iter().find(|f| f["name"].as_str().is_none_or(|n| n == VAULT_FILE))).and_then(|f| f["id"].as_str()).map(str::to_string))
    })
    .await
}

pub async fn download(id: String) -> Result<Vec<u8>, GError> {
    let token = access_token().await?;
    rt::run(async move { send(http()?.get(format!("{}/drive/v3/files/{id}?alt=media", drive_base())).bearer_auth(token)).await }).await
}

pub async fn upload(blob: Vec<u8>, replacing: Option<String>) -> Result<(), GError> {
    let token = access_token().await?;
    rt::run(async move {
        let c = http()?;
        match replacing {
            Some(id) => {
                send(c.patch(format!("{}/upload/drive/v3/files/{id}?uploadType=media", drive_base())).bearer_auth(token).header("Content-Type", "application/octet-stream").body(blob)).await?;
            }
            None => {
                let boundary = format!("djie-{}", uuid::Uuid::new_v4().simple());
                let mut body = Vec::new();
                body.extend_from_slice(format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{{\"name\":\"{VAULT_FILE}\",\"parents\":[\"appDataFolder\"]}}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
                body.extend_from_slice(&blob);
                body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
                send(c.post(format!("{}/upload/drive/v3/files?uploadType=multipart", drive_base())).bearer_auth(token).header("Content-Type", format!("multipart/related; boundary={boundary}")).body(body)).await?;
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_and_query() {
        assert_eq!(scheme(), "com.googleusercontent.apps.311371837872-fj25ea2esclbv4kt79beo4edjsutaig2");
        let q = query("com.googleusercontent.apps.x:/oauth2redirect?state=a%2Bb&code=4%2F0Ab&scope=email%20openid");
        assert_eq!(q["state"], "a+b");
        assert_eq!(q["code"], "4/0Ab");
        assert_eq!(q["scope"], "email openid");
        assert_eq!(enc("a b/c"), "a%20b%2Fc");
    }
}
