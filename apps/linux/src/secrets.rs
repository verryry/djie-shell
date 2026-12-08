//! Rahasia lokal di keyring desktop (Secret Service: GNOME Keyring / KWallet, lewat oo7).
//! Bila keyring tidak tersedia, cadangan ke file 0600 di folder data app.

use crate::{config, rt};

fn file(kind: &str) -> std::path::PathBuf {
    config::data_dir().join(kind)
}

fn attrs(kind: &'static str) -> std::collections::HashMap<&'static str, &'static str> {
    [("application", "djie-shell"), ("kind", kind)].into_iter().collect()
}

/// Simpan `secret` (mis. "google-token", "vault-key"). Keyring dulu, file 0600 bila gagal.
pub async fn store(kind: &'static str, label: &'static str, secret: Vec<u8>) {
    let s = secret.clone();
    let ok = rt::run(async move {
        let Ok(k) = oo7::Keyring::new().await else { return false };
        k.create_item(label, &attrs(kind), s.as_slice(), true).await.is_ok()
    })
    .await;
    if ok {
        let _ = std::fs::remove_file(file(kind));
    } else {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(file(kind)) {
            let _ = f.write_all(&secret);
        }
    }
}

pub async fn load(kind: &'static str) -> Option<Vec<u8>> {
    let from_keyring = rt::run(async move {
        let k = oo7::Keyring::new().await.ok()?;
        let items = k.search_items(&attrs(kind)).await.ok()?;
        let s = items.first()?.secret().await.ok()?;
        Some(s.as_bytes().to_vec())
    })
    .await;
    from_keyring.or_else(|| std::fs::read(file(kind)).ok().filter(|b| !b.is_empty()))
}

pub async fn delete(kind: &'static str) {
    let _ = std::fs::remove_file(file(kind));
    rt::run(async move {
        if let Ok(k) = oo7::Keyring::new().await {
            let _ = k.delete(&attrs(kind)).await;
        }
    })
    .await;
}
